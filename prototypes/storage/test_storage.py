from __future__ import annotations
import json, sqlite3, subprocess, sys, tempfile, unittest
from pathlib import Path
from storage_proto import Engine, AlreadyRunning, SimulatedCrash, sha256_file

HERE = Path(__file__).resolve().parent

class T(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(); self.dir = Path(self.tmp.name) / "data"
        self.e = Engine(self.dir)
        self.e.create_source("src1", "pol1", {"can_analyze_transiently": True, "can_store_metadata": True, "can_index_text": True})

    def tearDown(self):
        try: self.e.close()
        except Exception: pass
        self.tmp.cleanup()

    def test_concurrent_writer(self):
        with self.assertRaises(AlreadyRunning):
            Engine(self.dir)
        p = subprocess.run([sys.executable, str(HERE / "storage_proto.py"), "--try-lock", str(self.dir)], capture_output=True, text=True)
        self.assertEqual(p.returncode, 3, p.stdout + p.stderr)
        self.assertIn("LOCK_HELD", p.stdout)
        self.e.close()
        p2 = subprocess.run([sys.executable, str(HERE / "storage_proto.py"), "--try-lock", str(self.dir)], capture_output=True, text=True)
        self.assertEqual(p2.returncode, 0, p2.stdout + p2.stderr)
        self.assertIn("LOCK_ACQUIRED", p2.stdout)
        self.e = Engine(self.dir)

    def test_crash_injection(self):
        with self.assertRaises(SimulatedCrash):
            self.e.write_asset("img-crash", b"crash-safe-image", source_id="src1", crash_point="after_rename")
        self.assertFalse(self.e.integrity_report()["ok"])
        self.e.close(); self.e = Engine(self.dir)
        result = self.e.reconcile()
        self.assertTrue(any(a.get("action") == "committed_from_matching_file" for a in result["actions"]))
        self.assertTrue(result["integrity"]["ok"])
        row = self.e.db.execute("SELECT * FROM assets WHERE id='img-crash'").fetchone()
        self.assertIsNotNone(row)
        self.assertEqual(sha256_file(self.dir / row["relative_path"]), row["sha256"])

    def test_backup_restore_and_integrity(self):
        meta = self.e.write_asset("img1", b"backup-image", source_id="src1")
        self.e.add_derivative_observation_embedding_fts("img1")
        backup = Path(self.tmp.name) / "backup"
        manifest = self.e.backup(backup)
        restored_dir = Path(self.tmp.name) / "restored"
        restored = Engine.restore(backup, restored_dir)
        try:
            rep = restored.integrity_report()
            self.assertTrue(rep["ok"], rep)
            self.assertEqual(rep["foreign_key_errors"], [])
            self.assertEqual(len(restored.db.execute("SELECT id FROM assets").fetchall()), 1)
            self.assertEqual(sha256_file(restored_dir / "assets" / meta["sha256"]), meta["sha256"])
            self.assertEqual(manifest["assets"][meta["sha256"]], meta["sha256"])
            # Tamper detection on restored asset.
            (restored_dir / "assets" / meta["sha256"]).write_bytes(b"tampered")
            self.assertIn("checksum_mismatch", [e["error"] for e in restored.integrity_report()["asset_errors"]])
        finally:
            restored.close()

    def test_asset_integrity_and_fk(self):
        meta = self.e.write_asset("img2", b"integrity-image", source_id="src1")
        self.assertEqual(self.e.integrity_report()["ok"], True)
        self.assertFalse(list(self.dir.glob(".tmp-*")))
        with self.assertRaises(sqlite3.IntegrityError):
            self.e.db.execute("INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,source_id,created_at) VALUES('bad','x','x','x',1,'x','missing-source','2026-01-01')")
        self.e.db.rollback()
        (self.dir / meta["relative_path"]).write_bytes(b"corrupted")
        rep = self.e.integrity_report()
        self.assertFalse(rep["ok"]); self.assertEqual(rep["asset_errors"][0]["error"], "checksum_mismatch")

    def test_revocation_locates_derived_data(self):
        self.e.write_asset("img3", b"revoke-image", source_id="src1")
        ids = self.e.add_derivative_observation_embedding_fts("img3")
        rep = self.e.revocation_report("src1")
        self.assertIn("img3", rep["assets"])
        self.assertIn(ids["derivative"], rep["derivatives"])
        self.assertIn(ids["observation"], rep["observations"])
        self.assertIn(ids["embedding"], rep["embeddings"])
        self.assertEqual(rep["fts_documents"], [{"entity_type": "asset", "entity_id": "img3"}])
        self.assertGreaterEqual(len(rep["lineage"]), 4)
        self.assertEqual(rep["policy"], "revoked")
        self.assertEqual(self.e.db.execute("SELECT COUNT(*) FROM library_fts WHERE entity_id='img3'").fetchone()[0], 0)

if __name__ == "__main__": unittest.main(verbosity=2)
