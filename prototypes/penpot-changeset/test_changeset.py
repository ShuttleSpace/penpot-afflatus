#!/usr/bin/env python3
"""P0-04 ChangeSet safety tests.

Required tests: stale snapshot, duplicate operation, crash-after-send, manual-edit
conflict.  Also covers approval binding invalidation, partial execution, per-op
request-hash ledger, and a real Penpot roundtrip on a dedicated temp page.
"""
from __future__ import annotations

import json
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import changeset as cs_mod  # noqa: E402
from changeset import (  # noqa: E402
    Approval, ApprovalInvalid, ChangeSet, Engine, FakeTransport, Ledger, Operation,
    PenpotTransport, SendUncertain, approve, content_hash, snapshot_hash, target_fingerprint,
)

EVIDENCE = HERE / "evidence"


def new_cs(transport, ops, csid="cs-1"):
    base = snapshot_hash(transport.snapshot())
    return ChangeSet(csid, base, [Operation(*o) for o in ops])


class T(unittest.TestCase):
    # ------------------------------------------------ approval binding
    def test_approval_binding_invalidates_on_content_change(self):
        tr = FakeTransport()
        cs = new_cs(tr, [("op-1", "create_rect", {"name": "A", "width": 10, "height": 10})])
        ap = approve(cs, "owner")
        self.assertEqual(ap.content_hash, content_hash(cs.to_dict()))
        cs.operations[0].args["name"] = "A-changed"
        res = Engine(tr).apply(cs, ap)
        self.assertEqual(res.status, "approval_invalid")
        self.assertIn("changed after approval", res.detail)
        self.assertEqual(tr.shapes, {})

    # ------------------------------------------------ stale snapshot
    def test_stale_snapshot_rejects_before_any_write(self):
        tr = FakeTransport()
        cs = new_cs(tr, [("op-1", "create_rect", {"name": "A", "width": 10, "height": 10})])
        ap = approve(cs, "owner")
        tr.manual_add("external edit")  # file changes after approval
        res = Engine(tr).apply(cs, ap)
        self.assertEqual(res.status, "stale_snapshot")
        self.assertEqual(len(tr.shapes), 1)
        self.assertEqual(tr.rows_names() if hasattr(tr, "rows_names") else [s["name"] for s in tr.shapes.values()], ["external edit"])

    # ------------------------------------------------ duplicate operation
    def test_duplicate_operation_and_ledger_conflict(self):
        tr = FakeTransport()
        ledger_path = EVIDENCE / "unittest-ledger.json"
        if ledger_path.exists():
            ledger_path.unlink()
        cs = new_cs(tr, [("op-1", "create_rect", {"name": "A", "width": 10, "height": 10})])
        ap = approve(cs, "owner")
        eng = Engine(tr, ledger_path=ledger_path)
        first = eng.apply(cs, ap)
        self.assertEqual(first.status, "applied")
        self.assertEqual(first.ops[0].status, "applied")
        self.assertEqual(len(tr.shapes), 1)
        # exact retry: same changeset/approval -> replayed, no duplicate shape
        second = eng.apply(cs, ap)
        self.assertEqual(second.status, "replayed")
        self.assertEqual(second.ops[0].status, "replayed")
        self.assertEqual(len(tr.shapes), 1)
        # same op key with different body -> ledger conflict (never silently overwrite)
        cs_diff = ChangeSet(cs.changeset_id, snapshot_hash(tr.snapshot()),
                            [Operation("op-1", "create_rect", {"name": "B", "width": 20, "height": 20})])
        res = Engine(tr, ledger_path=ledger_path).apply(cs_diff, approve(cs_diff, "owner"))
        self.assertEqual(res.status, "ledger_conflict")
        self.assertEqual([s["name"] for s in tr.shapes.values()], ["A"])

    # ------------------------------------------------ crash after send
    def test_crash_after_send_reconciles_by_readback(self):
        tr = FakeTransport()
        cs = new_cs(tr, [("op-1", "create_rect", {"name": "Crash", "width": 10, "height": 10})])
        ap = approve(cs, "owner")
        tr.crash_after_send = True
        res = Engine(tr).apply(cs, ap)
        self.assertEqual(res.status, "applied")
        self.assertEqual(res.ops[0].status, "applied")
        self.assertIn("readback confirmed", res.ops[0].detail)
        self.assertEqual(sum(1 for s in tr.shapes.values() if s["name"] == "Crash"), 1)
        self.assertEqual(res.ops[0].request_hash, cs.operations[0].request_hash)

    def test_crash_after_send_inconclusive_needs_reconciliation_then_restart(self):
        tr = FakeTransport()
        ledger_path = EVIDENCE / "unittest-reconcile-ledger.json"
        if ledger_path.exists():
            ledger_path.unlink()
        cs = new_cs(tr, [("op-1", "create_rect", {"name": "Uncertain", "width": 10, "height": 10})])
        ap = approve(cs, "owner")
        tr.crash_after_send = True
        tr.readback_unavailable = True
        res = Engine(tr, ledger_path=ledger_path).apply(cs, ap)
        self.assertEqual(res.status, "needs_reconciliation")
        row = Ledger(ledger_path).get(cs.changeset_id, "op-1")
        self.assertEqual(row["status"], "needs_reconciliation")
        self.assertEqual(row["request_hash"], cs.operations[0].request_hash)
        self.assertEqual(sum(1 for s in tr.shapes.values() if s["name"] == "Uncertain"), 1)
        # restart: readback recovered -> ledger reconciled, nothing re-sent, still one shape
        tr.readback_unavailable = False
        res2 = Engine(tr, ledger_path=ledger_path).apply(cs, ap)
        self.assertEqual(res2.status, "applied")
        self.assertEqual(res2.ops[0].status, "replayed")
        self.assertIn("reconciled", res2.ops[0].detail)
        self.assertEqual(sum(1 for s in tr.shapes.values() if s["name"] == "Uncertain"), 1)
        self.assertNotIn("send_failed", res2.status)

    # ------------------------------------------------ manual edit conflict
    def test_manual_edit_conflict_partial_execution(self):
        tr = FakeTransport()
        # create two engine-managed shapes in one changeset
        cs1 = new_cs(tr, [
            ("op-a", "create_rect", {"name": "Rect1", "width": 10, "height": 10}),
            ("op-b", "create_rect", {"name": "Rect2", "width": 10, "height": 10}),
        ], "cs-1")
        s1 = Engine(tr).apply(cs1, approve(cs1, "owner"))
        self.assertEqual(s1.status, "applied")
        by_name = {s["name"]: s for s in tr.shapes.values()}
        r1, r2 = by_name["Rect1"]["id"], by_name["Rect2"]["id"]

        cs2 = ChangeSet("cs-2", snapshot_hash(tr.snapshot()), [
            Operation("op-c", "update_rect", {"target_id": r1, "fillColor": "#00AA00"}, {"fillColor": "#000000"}),
            Operation("op-d", "update_rect", {"target_id": r2, "x": 77}, {"x": 0}),
        ])
        ap2 = approve(cs2, "owner")

        def external_edit(op):
            if op.op_id == "op-c":
                tr.manual_edit(r2, name="Manual edited")  # user edits op-d's target between ops
        tr.after_apply = external_edit
        res = Engine(tr).apply(cs2, ap2)
        self.assertEqual(res.status, "conflict")
        self.assertIn("manual edit", res.detail.lower())
        self.assertEqual([o.op_id for o in res.ops], ["op-c"])
        self.assertEqual(res.ops[0].status, "applied")
        # op-c took effect (partial execution recorded), op-d did not overwrite manual edit
        self.assertEqual(tr.shapes[r1]["fillColor"], "#00AA00")
        self.assertEqual(tr.shapes[r2]["name"], "Manual edited")
        self.assertEqual(tr.shapes[r2]["x"], 0)
        self.assertEqual(tr.shapes[r2]["id"], r2)

    def test_user_node_is_never_overwritten(self):
        tr = FakeTransport()
        uid = tr.manual_add("User node")
        cs = ChangeSet("cs-user", snapshot_hash(tr.snapshot()),
                       [Operation("op-u", "update_rect", {"target_id": uid, "x": 123})])
        res = Engine(tr).apply(cs, approve(cs, "owner"))
        self.assertEqual(res.status, "conflict")
        self.assertIn("user node", res.detail)
        self.assertEqual(tr.shapes[uid]["x"], 500)
        self.assertEqual(tr.shapes[uid]["name"], "User node")

    # ------------------------------------------------ real Penpot
    def test_real_penpot_changeset_safety(self):
        sys.path.insert(0, str(ROOT / "prototypes" / "penpot-capability"))
        from live import LiveSession

        ledger_path = EVIDENCE / "real-ledger.json"
        if ledger_path.exists():
            ledger_path.unlink()

        with LiveSession() as s:
            page = s.code("""
            const p = penpot.createPage(); p.name = "P0-04 changeset probe";
            await penpot.openPage(p);
            return { pageId: p.id };
            """)["result"]["pageId"]
            try:
                # helper to find shape by engine op id
                def find_by_op(op_id):
                    snap = PenpotTransport(s).snapshot()
                    hits = [sh for pg in snap["pages"] for sh in pg["shapes"]
                            if sh.get("pluginData", {}).get("engine_op_id") == op_id]
                    return hits

                tr = PenpotTransport(s)
                eng = Engine(tr, ledger_path=ledger_path)
                base1 = snapshot_hash(tr.snapshot())
                cs1 = ChangeSet("cs-real-1", base1, [
                    Operation("cs-real-op-1", "create_rect",
                              {"name": "CS PROBE A", "x": 10, "y": 10, "width": 60, "height": 40, "fillColor": "#3366FF"}),
                ])
                ap1 = approve(cs1, "owner")
                r1 = eng.apply(cs1, ap1)
                self.assertEqual(r1.status, "applied", r1.detail)
                self.assertEqual(len(find_by_op("cs-real-op-1")), 1)
                sid_a = find_by_op("cs-real-op-1")[0]["id"]
                self.assertEqual(find_by_op("cs-real-op-1")[0]["pluginData"].get("engine_managed"), "true")

                # duplicate operation: replayed, no duplicate shape
                r_dup = eng.apply(cs1, ap1)
                self.assertEqual(r_dup.status, "replayed")
                self.assertEqual(len(find_by_op("cs-real-op-1")), 1)

                # stale snapshot: external edit after approval
                base2 = snapshot_hash(tr.snapshot())
                cs2 = ChangeSet("cs-real-2", base2, [
                    Operation("cs-real-op-2", "create_rect",
                              {"name": "CS PROBE B", "x": 100, "y": 10, "width": 60, "height": 40, "fillColor": "#FF5733"}),
                ])
                ap2 = approve(cs2, "owner")
                s.code("""
                const r = penpot.createRectangle(); r.name = "CS PROBE external";
                r.resize(30, 30); r.x = 400; r.y = 10;
                return { id: r.id };
                """)
                r_stale = eng.apply(cs2, ap2)
                self.assertEqual(r_stale.status, "stale_snapshot", r_stale.detail)
                self.assertEqual(find_by_op("cs-real-op-2"), [])

                # fresh changeset creating shape C, then partial conflict on manual edit between ops
                base3 = snapshot_hash(tr.snapshot())
                cs3 = ChangeSet("cs-real-3", base3, [
                    Operation("cs-real-op-3", "create_rect",
                              {"name": "CS PROBE C", "x": 200, "y": 10, "width": 60, "height": 40, "fillColor": "#33AA66"}),
                ])
                r3 = eng.apply(cs3, approve(cs3, "owner"))
                self.assertEqual(r3.status, "applied", r3.detail)
                sid_c = find_by_op("cs-real-op-3")[0]["id"]

                base4 = snapshot_hash(tr.snapshot())
                cs4 = ChangeSet("cs-real-4", base4, [
                    Operation("cs-real-op-4", "update_rect", {"target_id": sid_a, "fillColor": "#00AA00"}),
                    Operation("cs-real-op-5", "update_rect", {"target_id": sid_c, "x": 77}),
                ])
                ap4 = approve(cs4, "owner")

                class EditingTransport(PenpotTransport):
                    def apply(self, op, changeset_id):
                        out = super().apply(op, changeset_id)
                        if op.op_id == "cs-real-op-4":
                            self.s.code("""
                            const pg = penpot.currentPage;
                            const c = pg.getShapeById(%s);
                            if (c) c.name = "CS manual edited";
                            return { ok: true };
                            """ % json.dumps(sid_c))
                        return out

                r4 = Engine(EditingTransport(s), ledger_path=ledger_path).apply(cs4, ap4)
                self.assertEqual(r4.status, "conflict", r4.detail)
                self.assertIn("manual edit", r4.detail.lower())
                self.assertEqual([o.op_id for o in r4.ops], ["cs-real-op-4"])
                self.assertEqual(r4.ops[0].status, "applied")
                snap_after = PenpotTransport(s).snapshot()
                a_after = target_fingerprint(snap_after, sid_a)
                c_after = target_fingerprint(snap_after, sid_c)
                self.assertEqual(a_after["fillColor"].lower(), "#00aa00")
                self.assertEqual(c_after["name"], "CS manual edited")
                self.assertEqual(c_after["x"], 200)

                # crash-after-send with working readback -> reconciled, no duplicate
                base5 = snapshot_hash(tr.snapshot())
                cs5 = ChangeSet("cs-real-5", base5, [
                    Operation("cs-real-op-6", "create_rect",
                              {"name": "CS PROBE D", "x": 300, "y": 10, "width": 60, "height": 40, "fillColor": "#AA33CC"}),
                ])
                ap5 = approve(cs5, "owner")

                class CrashOnce(PenpotTransport):
                    crashed = False
                    def apply(self, op, changeset_id):
                        out = super().apply(op, changeset_id)
                        if not self.crashed:
                            self.crashed = True
                            raise SendUncertain("simulated timeout after send")
                        return out

                r5 = Engine(CrashOnce(s), ledger_path=ledger_path).apply(cs5, ap5)
                self.assertEqual(r5.status, "applied", r5.detail)
                self.assertEqual(r5.ops[0].status, "applied")
                self.assertIn("readback confirmed", r5.ops[0].detail)
                self.assertEqual(len(find_by_op("cs-real-op-6")), 1)

                # crash-after-send inconclusive -> needs_reconciliation; restart reconciles by readback
                base6 = snapshot_hash(tr.snapshot())
                cs6 = ChangeSet("cs-real-6", base6, [
                    Operation("cs-real-op-7", "create_rect",
                              {"name": "CS PROBE E", "x": 380, "y": 10, "width": 60, "height": 40, "fillColor": "#CC8833"}),
                ])
                ap6 = approve(cs6, "owner")

                class CrashNoReadback(CrashOnce):
                    def readback(self, op, expected_result=None):
                        if not self.crashed:
                            return super().readback(op, expected_result)
                        return {"observed": None, "reason": "simulated readback timeout"}

                # crash and immediately mark readback unavailable for the reconciliation attempt
                class CrashNoReadback2(PenpotTransport):
                    crashed = False
                    def apply(self, op, changeset_id):
                        out = super().apply(op, changeset_id)
                        if not self.crashed:
                            self.crashed = True
                            raise SendUncertain("simulated timeout after send")
                        return out
                    def readback(self, op, expected_result=None):
                        if getattr(self, "force_unknown", False):
                            return {"observed": None, "reason": "simulated readback timeout"}
                        return super().readback(op, expected_result)

                unknown_tr = CrashNoReadback2(s)
                # engine calls readback after SendUncertain: force unknown for that one call
                class OneUnknown(CrashNoReadback2):
                    calls = 0
                    def readback(self, op, expected_result=None):
                        OneUnknown.calls += 2  # pre-send check? crash path calls readback once
                        if OneUnknown.calls == 2:
                            return {"observed": None, "reason": "simulated readback timeout"}
                        return super().readback(op, expected_result)

                cr_tr = OneUnknown(s)
                r6 = Engine(cr_tr, ledger_path=ledger_path).apply(cs6, ap6)
                self.assertEqual(r6.status, "needs_reconciliation", r6.detail)
                row = Ledger(ledger_path).get(cs6.changeset_id, "cs-real-op-7")
                self.assertEqual(row["status"], "needs_reconciliation")
                self.assertEqual(len(find_by_op("cs-real-op-7")), 1)
                # restart with healthy transport and same ledger
                r6b = Engine(PenpotTransport(s), ledger_path=ledger_path).apply(cs6, ap6)
                self.assertEqual(r6b.status, "applied", r6b.detail)
                self.assertIn("reconciled", r6b.ops[0].detail)
                self.assertEqual(len(find_by_op("cs-real-op-7")), 1)
            finally:
                s.code("""
                const p = penpot.currentFile.pages.find(p => p.name === "P0-04 changeset probe");
                if (p) p.remove();
                const orig = penpot.currentFile.pages.find(p => p.name === "Page 1");
                if (orig) await penpot.openPage(orig);
                return { pages: penpot.currentFile.pages.map(p => p.name) };
                """)


if __name__ == "__main__":
    unittest.main(verbosity=2)
