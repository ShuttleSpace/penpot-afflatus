#!/usr/bin/env python3
"""P0-04 ChangeSet safety prototype: approval binding, preconditions, idempotency,
partial-execution ledger and timeout reconciliation.

The engine is transport-agnostic.  `PenpotTransport` compiles whitelisted operations
into Penpot Plugin API calls (never raw user JS); `FakeTransport` injects faults for
deterministic tests.  Created/updated shapes are tagged `engine_managed=true` +
`engine_op_id`/`engine_changeset_id`, so user nodes are never overwritten.
"""
from __future__ import annotations

import copy
import hashlib
import json
import os
import pathlib
import time
import uuid
from dataclasses import dataclass, field
from typing import Any


# ---------------------------------------------------------------- errors
class ChangeSetError(Exception):
    pass


class ApprovalInvalid(ChangeSetError):
    pass


class StaleSnapshot(ChangeSetError):
    pass


class ManualEditConflict(ChangeSetError):
    pass


class SendUncertain(ChangeSetError):
    """Transport sent (or may have sent) the operation but no response arrived."""


class NeedsReconciliation(ChangeSetError):
    pass


class LedgerConflict(ChangeSetError):
    pass


# ---------------------------------------------------------------- helpers
def canonical(obj: Any) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def sha256(obj: Any) -> str:
    return hashlib.sha256(canonical(obj).encode("utf-8")).hexdigest()


def snapshot_hash(snapshot: dict) -> str:
    """Deterministic hash of file revn + full shape tree + engine plugin data."""
    return sha256({"revn": snapshot.get("revn"), "pages": snapshot.get("pages", [])})


def content_hash(changeset: dict) -> str:
    """Hash of the executable content only (approval/id/created_at are excluded)."""
    return sha256({"operations": changeset.get("operations", [])})


def target_fingerprint(snapshot: dict, target_id: str) -> dict | None:
    for page in snapshot.get("pages", []):
        for shape in page.get("shapes", []):
            if shape.get("id") == target_id:
                return shape
    return None


# ---------------------------------------------------------------- change set model
@dataclass
class Operation:
    op_id: str                     # idempotency key
    kind: str                      # create_rect | update_rect | update_text | delete_shape
    args: dict = field(default_factory=dict)
    expected: dict = field(default_factory=dict)   # precondition values on the target

    def to_dict(self) -> dict:
        return {"op_id": self.op_id, "kind": self.kind, "args": self.args, "expected": self.expected}

    @staticmethod
    def from_dict(d: dict) -> "Operation":
        return Operation(d["op_id"], d["kind"], d.get("args", {}), d.get("expected", {}))

    @property
    def request_hash(self) -> str:
        return sha256(self.to_dict())


@dataclass
class ChangeSet:
    changeset_id: str
    base_snapshot_hash: str
    operations: list[Operation]
    created_at: str = field(default_factory=lambda: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))

    def to_dict(self) -> dict:
        return {
            "changeset_id": self.changeset_id,
            "base_snapshot_hash": self.base_snapshot_hash,
            "operations": [o.to_dict() for o in self.operations],
        }

    @staticmethod
    def from_dict(d: dict) -> "ChangeSet":
        return ChangeSet(d["changeset_id"], d["base_snapshot_hash"],
                         [Operation.from_dict(o) for o in d["operations"]], d.get("created_at", ""))


@dataclass
class Approval:
    changeset_id: str
    content_hash: str
    base_snapshot_hash: str
    approver: str
    approved_at: str = field(default_factory=lambda: time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
    approval_id: str = field(default_factory=lambda: uuid.uuid4().hex)

    def to_dict(self) -> dict:
        return {
            "approval_id": self.approval_id, "changeset_id": self.changeset_id,
            "content_hash": self.content_hash, "base_snapshot_hash": self.base_snapshot_hash,
            "approver": self.approver, "approved_at": self.approved_at,
        }


def approve(changeset: ChangeSet, approver: str) -> Approval:
    return Approval(changeset.changeset_id, content_hash(changeset.to_dict()),
                    changeset.base_snapshot_hash, approver)


# ---------------------------------------------------------------- ledger
class Ledger:
    """Per-(changeset, op) request/result ledger persisted atomically (temp + rename)."""

    def __init__(self, path: str | pathlib.Path | None = None):
        self.path = pathlib.Path(path) if path else None
        self.rows: dict[str, dict] = {}
        if self.path and self.path.is_file():
            self.rows = json.loads(self.path.read_text() or "{}")

    def _key(self, changeset_id: str, op_id: str) -> str:
        return f"{changeset_id}:{op_id}"

    def get(self, changeset_id: str, op_id: str) -> dict | None:
        return self.rows.get(self._key(changeset_id, op_id))

    def put(self, changeset_id: str, op_id: str, row: dict) -> None:
        row = dict(row, changeset_id=changeset_id, op_id=op_id,
                   updated_at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
        self.rows[self._key(changeset_id, op_id)] = row
        if self.path:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            tmp = self.path.with_suffix(self.path.suffix + ".tmp")
            tmp.write_text(json.dumps(self.rows, ensure_ascii=False, indent=2))
            os.replace(tmp, self.path)


# ---------------------------------------------------------------- transport interface
class Transport:
    name = "abstract"

    def snapshot(self) -> dict: ...
    def apply(self, op: Operation, changeset_id: str) -> dict: ...
    def readback(self, op: Operation, expected_result: dict | None = None) -> dict: ...


# ---------------------------------------------------------------- fake transport (tests)
class FakeTransport(Transport):
    name = "fake"

    def __init__(self):
        self.revn = 1
        self.shapes: dict[str, dict] = {}   # id -> flat shape with 'page' and 'parent'
        self.crash_after_send = False
        self.readback_unavailable = False
        self.refuse_user_edit = True
        self.after_apply = None

    # snapshot of the single page tree -------------------------------------------------
    def snapshot(self) -> dict:
        shapes = []
        for s in self.shapes.values():
            shapes.append({
                "id": s["id"], "type": s["type"], "name": s["name"],
                "parent_id": s.get("parent_id"), "x": s.get("x", 0), "y": s.get("y", 0),
                "width": s.get("width", 0), "height": s.get("height", 0),
                "fillColor": s.get("fillColor"), "characters": s.get("characters"),
                "pluginData": dict(s.get("pluginData", {})),
            })
        shapes.sort(key=lambda x: x["id"])
        return {"revn": self.revn, "pages": [{"id": "page-1", "name": "Page 1", "shapes": shapes}]}

    def _new_id(self) -> str:
        self.revn += 1
        return f"shape-{self.revn}"

    def apply(self, op: Operation, changeset_id: str) -> dict:
        result = self._apply_core(op, changeset_id)
        if self.after_apply:
            hook, self.after_apply = self.after_apply, None
            hook(op)
        if self.crash_after_send:
            self.crash_after_send = False
            raise SendUncertain(f"timeout after send for {op.op_id}")
        return result

    def _apply_core(self, op: Operation, changeset_id: str) -> dict:
        if op.kind == "create_rect":
            sid = self._new_id()
            self.shapes[sid] = {
                "id": sid, "type": "rectangle", "name": op.args.get("name", "rect"),
                "parent_id": op.args.get("parent_id"), "x": op.args.get("x", 0), "y": op.args.get("y", 0),
                "width": op.args.get("width", 10), "height": op.args.get("height", 10),
                "fillColor": op.args.get("fillColor", "#000000"), "characters": None,
                "pluginData": {"engine_managed": "true", "engine_op_id": op.op_id,
                               "engine_changeset_id": changeset_id},
            }
            return {"shape_id": sid}
        target = self.shapes.get(op.args.get("target_id"))
        if target is None:
            raise ManualEditConflict(f"target missing: {op.args.get('target_id')}")
        if self.refuse_user_edit and target.get("pluginData", {}).get("engine_managed") != "true":
            raise ManualEditConflict(f"refusing to modify non engine_managed shape {target['id']}")
        if op.kind == "update_rect":
            for k in ("name", "x", "y", "width", "height", "fillColor"):
                if k in op.args:
                    target[k] = op.args[k]
            self.revn += 1
            return {"shape_id": target["id"]}
        if op.kind == "update_text":
            target["characters"] = op.args.get("characters", target.get("characters"))
            self.revn += 1
            return {"shape_id": target["id"]}
        if op.kind == "delete_shape":
            del self.shapes[target["id"]]
            self.revn += 1
            return {"deleted": True, "shape_id": target["id"]}
        raise ChangeSetError(f"unsupported op kind {op.kind}")

    def readback(self, op: Operation, expected_result: dict | None = None) -> dict:
        if self.readback_unavailable:
            return {"observed": None, "reason": "readback_unavailable"}
        if op.kind == "create_rect":
            hits = [s for s in self.shapes.values()
                    if s.get("pluginData", {}).get("engine_op_id") == op.op_id]
            return {"observed": bool(hits), "shapes": hits}
        target = self.shapes.get(op.args.get("target_id"))
        if op.kind == "delete_shape":
            return {"observed": target is None}
        if target is None:
            return {"observed": None, "reason": "target missing"}
        ok = all(target.get(k) == v for k, v in op.args.items() if k != "target_id")
        return {"observed": ok, "shape": target}

    # test helpers ---------------------------------------------------------------------
    def manual_edit(self, shape_id: str, **changes):
        self.shapes[shape_id].update(changes)
        self.revn += 1

    def manual_add(self, name: str = "User node") -> str:
        sid = self._new_id()
        self.shapes[sid] = {"id": sid, "type": "rectangle", "name": name, "parent_id": None,
                            "x": 500, "y": 500, "width": 50, "height": 50, "fillColor": "#222222",
                            "characters": None, "pluginData": {}}
        return sid


# ---------------------------------------------------------------- real Penpot transport
SNAPSHOT_JS = """
const f = penpot.currentFile;
const pages = f.pages.map(p => {
  const out = [];
  const walk = (s, parentId) => {
    const pd = {};
    (s.getPluginDataKeys ? s.getPluginDataKeys() : []).forEach(k => {
      if (["engine_managed","engine_op_id","engine_changeset_id","engine_id"].indexOf(k) >= 0) {
        pd[k] = s.getPluginData(k);
      }
    });
    let fill = null;
    try { fill = (s.fills && s.fills[0] && s.fills[0].fillColor) || null; } catch (e) {}
    let chars = null;
    try { chars = s.characters !== undefined ? s.characters : null; } catch (e) {}
    out.push({ id: s.id, type: s.type, name: s.name, parent_id: parentId,
               x: s.x, y: s.y, width: s.width, height: s.height,
               fillColor: fill, characters: chars, pluginData: pd });
    if (s.children) s.children.forEach(c => walk(c, s.id));
  };
  (p.root.children || []).forEach(c => walk(c, null));
  return { id: p.id, name: p.name, shapes: out };
});
const live = {};
f.pages.forEach(p => { live[p.name] = p.id; });
return { revn: f.revn, pages: pages };
"""


def _js_find_engine_shape(shape_id: str) -> str:
    return (
        "const target = penpot.currentPage.getShapeById(" + json.dumps(shape_id) + ");"
    )


class PenpotTransport(Transport):
    """Applies compiled whitelist operations through the live Penpot MCP plugin."""

    name = "penpot"

    def __init__(self, session):
        self.s = session

    def snapshot(self) -> dict:
        r = self.s.code(SNAPSHOT_JS)
        return r.get("result") or {}

    def apply(self, op: Operation, changeset_id: str) -> dict:
        assert op.kind in {"create_rect", "update_rect", "update_text", "delete_shape"}
        if op.kind == "create_rect":
            a = op.args
            js = f"""
            const parent = {('penpot.currentPage.getShapeById(' + json.dumps(a['parent_id']) + ')') if a.get('parent_id') else 'penpot.currentPage.root'};
            if (!parent) throw new Error("parent not found");
            const s = penpot.createRectangle();
            s.name = {json.dumps(a.get('name', 'rect'))};
            s.resize({int(a.get('width', 10))}, {int(a.get('height', 10))});
            s.x = {a.get('x', 0)}; s.y = {a.get('y', 0)};
            s.fills = [{{ fillColor: {json.dumps(a.get('fillColor', '#000000'))}, fillOpacity: 1 }}];
            if (parent.type === "board" || parent.type === "group") parent.appendChild(s);
            s.setPluginData("engine_managed", "true");
            s.setPluginData("engine_op_id", {json.dumps(op.op_id)});
            s.setPluginData("engine_changeset_id", {json.dumps(changeset_id)});
            return {{ shape_id: s.id }};
            """
            return self.s.code(js).get("result") or {}
        sid = json.dumps(op.args.get("target_id"))
        js = _js_find_engine_shape(op.args.get("target_id")) + f"""
            if (!target) throw new Error("target missing");
            if (target.getPluginData("engine_managed") !== "true") throw new Error("refusing to modify non engine_managed shape");
            var op = {json.dumps(op.kind)};
            var a = {json.dumps(op.args)};
            if (op === "update_rect") {{
              if ("name" in a) target.name = a.name;
              if ("x" in a) target.x = a.x;
              if ("y" in a) target.y = a.y;
              var nw = ("width" in a) ? a.width : target.width;
              var nh = ("height" in a) ? a.height : target.height;
              if ("width" in a || "height" in a) target.resize(nw, nh);
              if (a.fillColor) target.fills = [{{ fillColor: a.fillColor, fillOpacity: 1 }}];
            }} else if (op === "update_text") {{
              if (a.characters !== undefined) target.characters = a.characters;
            }} else if (op === "delete_shape") {{
              const id = target.id; target.remove(); return {{ deleted: true, shape_id: id }};
            }}
            return {{ shape_id: target.id }};
        """
        return self.s.code(js).get("result") or {}

    def readback(self, op: Operation, expected_result: dict | None = None) -> dict:
        try:
            snap = self.snapshot()
        except Exception as e:  # noqa: BLE001
            return {"observed": None, "reason": f"snapshot failed: {e}"}
        if op.kind == "create_rect":
            hits = []
            for page in snap.get("pages", []):
                for shape in page.get("shapes", []):
                    if shape.get("pluginData", {}).get("engine_op_id") == op.op_id:
                        hits.append(shape)
            return {"observed": bool(hits), "shapes": hits}
        target = target_fingerprint(snap, op.args.get("target_id"))
        if op.kind == "delete_shape":
            return {"observed": target is None}
        if target is None:
            return {"observed": None, "reason": "target missing"}
        ok = True
        def _norm(k, v):
            return v.lower() if k == "fillColor" and isinstance(v, str) else v
        if op.kind == "update_rect":
            for k in ("name", "x", "y", "width", "height", "fillColor"):
                if k in op.args and _norm(k, target.get(k)) != _norm(k, op.args[k]):
                    ok = False
        if op.kind == "update_text" and "characters" in op.args:
            ok = target.get("characters") == op.args["characters"]
        return {"observed": ok, "shape": target}


# ---------------------------------------------------------------- engine
@dataclass
class OpResult:
    op_id: str
    request_hash: str
    status: str          # applied | replayed | denied_not_applied | needs_reconciliation
    result: dict = field(default_factory=dict)
    detail: str = ""

    def to_dict(self) -> dict:
        return {"op_id": self.op_id, "request_hash": self.request_hash, "status": self.status,
                "result": self.result, "detail": self.detail}


@dataclass
class ApplyResult:
    changeset_id: str
    status: str          # applied | replayed | approval_invalid | stale_snapshot | conflict | needs_reconciliation | ledger_conflict
    ops: list[OpResult] = field(default_factory=list)
    snapshot_hash_after: str | None = None
    detail: str = ""

    def to_dict(self) -> dict:
        return {"changeset_id": self.changeset_id, "status": self.status,
                "ops": [o.to_dict() for o in self.ops],
                "snapshot_hash_after": self.snapshot_hash_after, "detail": self.detail}


class Engine:
    def __init__(self, transport: Transport, ledger_path: str | pathlib.Path | None = None):
        self.transport = transport
        self.ledger = Ledger(ledger_path)

    def validate_approval(self, cs: ChangeSet, approval: Approval) -> None:
        if approval.changeset_id != cs.changeset_id:
            raise ApprovalInvalid("approval is for another ChangeSet")
        if approval.content_hash != content_hash(cs.to_dict()):
            raise ApprovalInvalid("ChangeSet content changed after approval; approval invalid")
        if approval.base_snapshot_hash != cs.base_snapshot_hash:
            raise ApprovalInvalid("approval base snapshot does not match ChangeSet base")

    # -- precondition helpers
    def _check_precondition(self, cs: ChangeSet, op: Operation, base_snap: dict, current_snap: dict) -> None:
        if op.kind == "create_rect":
            parent_id = op.args.get("parent_id")
            if parent_id and target_fingerprint(current_snap, parent_id) is None:
                raise ManualEditConflict(f"parent missing for {op.op_id}: {parent_id}")
            return
        target_id = op.args.get("target_id")
        base_target = target_fingerprint(base_snap, target_id)
        cur_target = target_fingerprint(current_snap, target_id)
        if cur_target is None:
            raise ManualEditConflict(f"target missing: {target_id}")
        if cur_target.get("pluginData", {}).get("engine_managed") != "true" and (base_target or {}).get("pluginData", {}).get("engine_managed") != "true":
            raise ManualEditConflict(f"refusing to modify user node {target_id}")
        if base_target is not None and canonical(base_target) != canonical(cur_target):
            raise ManualEditConflict(f"target changed outside ChangeSet (manual edit): {target_id}")
        for k, v in op.expected.items():
            if cur_target.get(k) != v:
                raise ManualEditConflict(f"precondition mismatch on {target_id}.{k}: expected {v!r} got {cur_target.get(k)!r}")

    def apply(self, cs: ChangeSet, approval: Approval) -> ApplyResult:
        try:
            self.validate_approval(cs, approval)
        except ApprovalInvalid as e:
            return ApplyResult(cs.changeset_id, "approval_invalid", detail=str(e))

        # idempotent replay: every op already applied under this content hash -> no re-send
        existing = [self.ledger.get(cs.changeset_id, op.op_id) for op in cs.operations]
        if cs.operations and all(
            row and row.get("status") == "applied" and row.get("request_hash") == op.request_hash
            for row, op in zip(existing, cs.operations)
        ):
            return ApplyResult(cs.changeset_id, "replayed",
                               [OpResult(op.op_id, op.request_hash, "replayed", row.get("result", {}), "already applied in ledger")
                                for op, row in zip(cs.operations, existing)],
                               detail="duplicate apply returned ledger result; no operation was sent")
        for op, row in zip(cs.operations, existing):
            if row and row.get("request_hash") not in (None, op.request_hash):
                return ApplyResult(cs.changeset_id, "ledger_conflict",
                                   detail=f"op {op.op_id} already has a different request hash; refusing")

        # crash recovery: resolve write-ahead "sent"/"needs_reconciliation" ledger rows by readback
        pending_reconciled = False
        for op in cs.operations:
            row = self.ledger.get(cs.changeset_id, op.op_id)
            if not row or row.get("request_hash") != op.request_hash:
                continue
            if row.get("status") in ("sent", "needs_reconciliation"):
                rb = self.transport.readback(op)
                if rb.get("observed") is True:
                    self.ledger.put(cs.changeset_id, op.op_id,
                                    {"request_hash": op.request_hash, "status": "applied", "result": rb.get("result", {})})
                    pending_reconciled = True
                elif rb.get("observed") is False:
                    self.ledger.put(cs.changeset_id, op.op_id,
                                    {"request_hash": op.request_hash, "status": "not_applied", "result": {}})
                    pending_reconciled = True
                else:
                    return ApplyResult(cs.changeset_id, "needs_reconciliation",
                                       detail=f"pending op {op.op_id} outcome still unknown: {rb.get('reason')}")
        rows_after = [self.ledger.get(cs.changeset_id, op.op_id) for op in cs.operations]
        if cs.operations and pending_reconciled and all(
            row and row.get("status") == "applied" and row.get("request_hash") == op.request_hash
            for row, op in zip(rows_after, cs.operations)
        ):
            return ApplyResult(cs.changeset_id, "applied",
                               [OpResult(op.op_id, op.request_hash, "replayed", row.get("result", {}),
                                         "reconciled from write-ahead ledger via readback")
                                for op, row in zip(cs.operations, rows_after)],
                               detail="crash recovery reconciled all pending operations; nothing re-sent")

        try:
            snapshot = self.transport.snapshot()
        except Exception as e:  # noqa: BLE001
            return ApplyResult(cs.changeset_id, "needs_reconciliation", detail=f"initial snapshot failed: {e}")
        if snapshot_hash(snapshot) != approval.base_snapshot_hash:
            return ApplyResult(cs.changeset_id, "stale_snapshot",
                               detail=f"current snapshot {snapshot_hash(snapshot)} != approved base {approval.base_snapshot_hash}")

        results: list[OpResult] = []
        base_snapshot = copy.deepcopy(snapshot)
        current_snapshot = snapshot

        for op in cs.operations:
            req_hash = op.request_hash
            row = self.ledger.get(cs.changeset_id, op.op_id)
            if row and row.get("request_hash") == req_hash:
                if row.get("status") == "applied":
                    results.append(OpResult(op.op_id, req_hash, "replayed", row.get("result", {}), "ledger says applied"))
                    continue
                if row.get("status") in ("sent", "needs_reconciliation"):
                    rb = self.transport.readback(op)
                    if rb.get("observed") is True:
                        self.ledger.put(cs.changeset_id, op.op_id,
                                        {"request_hash": req_hash, "status": "applied", "result": rb.get("result", {})})
                        results.append(OpResult(op.op_id, req_hash, "applied", rb.get("result", {}),
                                                "reconciled after uncertain send: readback confirmed effect"))
                        try:
                            current_snapshot = self.transport.snapshot()
                        except Exception:  # noqa: BLE001
                            pass
                        continue
                    if rb.get("observed") is False:
                        self.ledger.put(cs.changeset_id, op.op_id,
                                        {"request_hash": req_hash, "status": "not_applied", "result": {}})
                        results.append(OpResult(op.op_id, req_hash, "denied_not_applied", {},
                                                "reconciled: readback confirmed effect absent"))
                        continue
                    return ApplyResult(cs.changeset_id, "needs_reconciliation", results,
                                       detail=f"op {op.op_id} outcome unknown after crash/timeout: {rb.get('reason')}")

            try:
                self._check_precondition(cs, op, base_snapshot, current_snapshot)
            except ManualEditConflict as e:
                return ApplyResult(cs.changeset_id, "conflict", results, detail=str(e))

            # write-ahead ledger: record request hash + sent BEFORE calling the transport
            self.ledger.put(cs.changeset_id, op.op_id,
                            {"request_hash": req_hash, "status": "sent", "result": {}})
            try:
                applied = self.transport.apply(op, cs.changeset_id)
            except SendUncertain as e:
                # read back to reconcile; never blindly retry
                rb = self.transport.readback(op)
                if rb.get("observed") is True:
                    self.ledger.put(cs.changeset_id, op.op_id,
                                    {"request_hash": req_hash, "status": "applied", "result": rb.get("result", {})})
                    results.append(OpResult(op.op_id, req_hash, "applied", rb.get("result", {}),
                                            f"send uncertain ({e}); readback confirmed effect"))
                elif rb.get("observed") is False:
                    self.ledger.put(cs.changeset_id, op.op_id,
                                    {"request_hash": req_hash, "status": "not_applied", "result": {}})
                    results.append(OpResult(op.op_id, req_hash, "denied_not_applied", {},
                                            f"send uncertain ({e}); readback confirms effect absent"))
                    return ApplyResult(cs.changeset_id, "send_failed", results,
                                       detail=f"send uncertain ({e}); readback confirms effect absent")
                else:
                    self.ledger.put(cs.changeset_id, op.op_id,
                                    {"request_hash": req_hash, "status": "needs_reconciliation", "result": {}})
                    return ApplyResult(cs.changeset_id, "needs_reconciliation", results,
                                       detail=f"send uncertain ({e}); readback inconclusive: {rb.get('reason')}")
                try:
                    current_snapshot = self.transport.snapshot()
                except Exception:  # noqa: BLE001
                    pass
                continue
            except Exception as e:  # noqa: BLE001
                # transport reported a deterministic failure (e.g. refused user node)
                self.ledger.put(cs.changeset_id, op.op_id,
                                {"request_hash": req_hash, "status": "failed", "result": {}})
                return ApplyResult(cs.changeset_id, "conflict", results, detail=f"op {op.op_id} failed: {e}")

            # verify effect by readback before marking applied
            rb = self.transport.readback(op, applied)
            if rb.get("observed") is not True:
                self.ledger.put(cs.changeset_id, op.op_id,
                                {"request_hash": req_hash, "status": "needs_reconciliation", "result": applied})
                return ApplyResult(cs.changeset_id, "needs_reconciliation", results,
                                   detail=f"post-send readback not confirmed for {op.op_id}: {rb.get('reason')}")
            self.ledger.put(cs.changeset_id, op.op_id,
                            {"request_hash": req_hash, "status": "applied", "result": applied})
            results.append(OpResult(op.op_id, req_hash, "applied", applied))
            try:
                current_snapshot = self.transport.snapshot()
            except Exception:  # noqa: BLE001
                pass

        try:
            final_hash = snapshot_hash(self.transport.snapshot())
        except Exception:  # noqa: BLE001
            final_hash = None
        return ApplyResult(cs.changeset_id, "applied", results, final_hash)
