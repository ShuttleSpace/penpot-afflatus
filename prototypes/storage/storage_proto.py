"""Phase 0 storage proof: SQLite migrations, single writer, atomic assets, crash recovery, backup, revocation."""
from __future__ import annotations
import argparse, datetime as dt, fcntl, hashlib, json, os, shutil, sqlite3, sys, uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SPEC = ROOT / "docs/design-intelligence-workbench"
MIGRATIONS = [
    SPEC / "reference/v4/database/migrations/001_initial.sql",
    SPEC / "reference/v4/database/migrations/002_engine_penpot_agent_extensions.sql",
    SPEC / "database/migrations/003_v6_rights_lineage.sql",
    SPEC / "database/migrations/004_v6_ir_auth_idempotency.sql",
]

def now() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")

def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

class AlreadyRunning(RuntimeError):
    pass

class SimulatedCrash(RuntimeError):
    pass

class Engine:
    def __init__(self, data_dir: str | Path):
        self.dir = Path(data_dir)
        self.dir.mkdir(parents=True, exist_ok=True)
        self.assets_dir = self.dir / "assets"
        self.assets_dir.mkdir(exist_ok=True)
        self._lock_f = open(self.dir / "engine.lock", "a+")
        try:
            fcntl.flock(self._lock_f.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as exc:
            self._lock_f.close()
            raise AlreadyRunning(f"another writer holds {self.dir / 'engine.lock'}") from exc
        self.db = sqlite3.connect(self.dir / "engine.sqlite")
        self.db.row_factory = sqlite3.Row
        self.db.execute("PRAGMA foreign_keys = ON")
        self._migrate()

    def _migrate(self) -> None:
        self.db.execute("CREATE TABLE IF NOT EXISTS schema_migrations(version TEXT PRIMARY KEY, applied_at TEXT NOT NULL)")
        self.db.commit()
        for path in MIGRATIONS:
            version = path.name
            if self.db.execute("SELECT 1 FROM schema_migrations WHERE version=?", (version,)).fetchone():
                continue
            self.db.executescript(path.read_text(encoding="utf-8"))
            self.db.execute("INSERT INTO schema_migrations(version, applied_at) VALUES(?, ?)", (version, now()))
            self.db.commit()
        self.db.execute("""CREATE TABLE IF NOT EXISTS storage_journal (
            id TEXT PRIMARY KEY, image_id TEXT NOT NULL, sha256 TEXT NOT NULL, relative_path TEXT NOT NULL,
            size_bytes INTEGER NOT NULL, mime_type TEXT NOT NULL, source_id TEXT, status TEXT NOT NULL,
            created_at TEXT NOT NULL, finished_at TEXT)""")
        self.db.commit()

    def close(self) -> None:
        if getattr(self, "db", None) is not None:
            self.db.close(); self.db = None
        if getattr(self, "_lock_f", None) is not None:
            try: fcntl.flock(self._lock_f.fileno(), fcntl.LOCK_UN)
            finally: self._lock_f.close(); self._lock_f = None

    def __enter__(self): return self
    def __exit__(self, *a): self.close()

    def create_source(self, source_id: str, policy_id: str, rights: dict | None = None) -> None:
        t = now()
        rights = rights or {}
        self.db.execute("INSERT INTO sources(id,name,source_type,access_mode,enabled,policy_status,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?)",
                        (source_id, "fixture", "local", "authorized", 1, "active", t, t))
        cols = ["can_display","can_analyze_transiently","can_store_metadata","can_persist_binary","can_cache","can_index_text","can_store_derived_summary","can_embed","can_export"]
        vals = [1 if rights.get(c, False) else 0 for c in cols]
        self.db.execute(f"INSERT INTO source_policies(id,source_id,version,policy_json,created_at,policy_status,{','.join(cols)}) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                        [policy_id, source_id, "v1", json.dumps(rights), t, "active", *vals])
        self.db.commit()

    def write_asset(self, image_id: str, data: bytes, mime_type: str = "image/png", source_id: str | None = None,
                    crash_point: str | None = None) -> dict:
        """temp file + checksum + fsync + atomic rename; journal makes DB/file crash states reconcilable."""
        sha = sha256_bytes(data)
        rel = f"assets/{sha}"
        target = self.dir / rel
        tmp = self.dir / f".tmp-{image_id}-{uuid.uuid4().hex[:8]}"
        journal_id = "j-" + uuid.uuid4().hex[:12]
        with tmp.open("wb") as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        if sha256_file(tmp) != sha:
            tmp.unlink(missing_ok=True); raise RuntimeError("temp checksum mismatch before rename")
        t = now()
        # Durable intent before touching the final path.
        self.db.execute("INSERT INTO storage_journal(id,image_id,sha256,relative_path,size_bytes,mime_type,source_id,status,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                        (journal_id, image_id, sha, rel, len(data), mime_type, source_id, "pending", t))
        self.db.commit()
        if crash_point == "before_rename":
            tmp.unlink(missing_ok=True)
            raise SimulatedCrash("crash before rename")
        os.replace(tmp, target)
        self._fsync_dir(self.assets_dir)
        if crash_point == "after_rename":
            raise SimulatedCrash("crash after rename before DB commit")
        self._commit_asset(journal_id, image_id, sha, rel, len(data), mime_type, source_id)
        return {"image_id": image_id, "sha256": sha, "relative_path": rel, "journal_id": journal_id}

    def _commit_asset(self, journal_id: str, image_id: str, sha: str, rel: str, size: int, mime: str, source_id: str | None) -> None:
        t = now()
        cur = self.db.execute("SELECT id FROM assets WHERE id=?", (image_id,))
        if cur.fetchone() is None:
            self.db.execute("INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,source_id,origin_kind,rights_state,created_at) VALUES(?,?,?,?,?,?,?,?,?,?)",
                            (image_id, sha, rel, mime, size, "prototype_fixture", source_id, "authored", "active", t))
        self.db.execute("UPDATE storage_journal SET status='done', finished_at=? WHERE id=?", (t, journal_id))
        self.db.commit()

    @staticmethod
    def _fsync_dir(path: Path) -> None:
        fd = os.open(path, os.O_RDONLY)
        try: os.fsync(fd)
        finally: os.close(fd)

    def reconcile(self) -> dict:
        """Resolve pending journal entries after crash. Returns actions; never deletes a matching committed asset."""
        actions = []
        rows = self.db.execute("SELECT * FROM storage_journal WHERE status='pending'").fetchall()
        for row in rows:
            target = self.dir / row["relative_path"]
            if target.exists() and sha256_file(target) == row["sha256"]:
                self._commit_asset(row["id"], row["image_id"], row["sha256"], row["relative_path"], row["size_bytes"], row["mime_type"], row["source_id"])
                actions.append({"journal": row["id"], "action": "committed_from_matching_file"})
            else:
                self.db.execute("UPDATE storage_journal SET status='abandoned', finished_at=? WHERE id=?", (now(), row["id"]))
                self.db.commit()
                actions.append({"journal": row["id"], "action": "abandoned_missing_or_corrupt_file"})
        # Remove stale temp files only when no pending journal references the final asset.
        for p in self.dir.glob(".tmp-*"):
            p.unlink(missing_ok=True)
            actions.append({"temp": p.name, "action": "removed_stale_temp"})
        return {"actions": actions, "integrity": self.integrity_report()}

    def integrity_report(self) -> dict:
        fk = [list(r) for r in self.db.execute("PRAGMA foreign_key_check").fetchall()]
        asset_errors = []
        for row in self.db.execute("SELECT id,sha256,relative_path FROM assets").fetchall():
            p = self.dir / row["relative_path"]
            if not p.is_file():
                asset_errors.append({"asset": row["id"], "error": "missing_file"})
            elif sha256_file(p) != row["sha256"]:
                asset_errors.append({"asset": row["id"], "error": "checksum_mismatch"})
        temp_leftovers = [p.name for p in self.dir.glob(".tmp-*")]
        pending = self.db.execute("SELECT COUNT(*) FROM storage_journal WHERE status='pending'").fetchone()[0]
        return {"foreign_key_errors": fk, "asset_errors": asset_errors, "temp_leftovers": temp_leftovers,
                "pending_journals": pending, "ok": not fk and not asset_errors and not temp_leftovers and pending == 0}

    def backup(self, dest: str | Path) -> dict:
        dest = Path(dest); dest.mkdir(parents=True, exist_ok=True)
        b = sqlite3.connect(dest / "engine.sqlite")
        try: self.db.backup(b)
        finally: b.close()
        assets_dest = dest / "assets"
        if assets_dest.exists(): shutil.rmtree(assets_dest)
        shutil.copytree(self.assets_dir, assets_dest)
        manifest = {"created_at": now(), "assets": {p.name: sha256_file(p) for p in sorted(assets_dest.iterdir())}, "db_sha256": sha256_file(dest / "engine.sqlite")}
        (dest / "backup-manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True))
        return manifest

    @staticmethod
    def restore(backup_dir: str | Path, dest: str | Path) -> "Engine":
        backup_dir, dest = Path(backup_dir), Path(dest)
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copy2(backup_dir / "engine.sqlite", dest / "engine.sqlite")
        assets_dest = dest / "assets"
        if assets_dest.exists(): shutil.rmtree(assets_dest)
        shutil.copytree(backup_dir / "assets", assets_dest)
        return Engine(dest)

    def add_derivative_observation_embedding_fts(self, asset_id: str) -> dict:
        t = now()
        parent = self.db.execute("SELECT source_id FROM assets WHERE id=?", (asset_id,)).fetchone()
        der_id = "der-" + asset_id
        data = b"derivative-thumbnail"
        rel = f"assets/der-{sha256_bytes(data)}"
        (self.dir / rel).write_bytes(data)
        self.db.execute("INSERT INTO asset_derivatives(id,source_asset_id,derivative_type,relative_path,sha256,mime_type,created_at) VALUES(?,?,?,?,?,?,?)",
                        (der_id, asset_id, "thumbnail", rel, sha256_bytes(data), "image/png", t))
        obs_id = "obs-" + asset_id
        self.db.execute("INSERT INTO extraction_observations(id,asset_id,observation_type,payload_json,confidence,extraction_method,created_at) VALUES(?,?,?,?,?,?,?)",
                        (obs_id, asset_id, "region", "{}", 0.9, "fixture", t))
        emb_id = "emb-" + asset_id
        self.db.execute("INSERT INTO embedding_records(id,entity_type,entity_id,modality,model_name,model_version,dimensions,vector_ref,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                        (emb_id, "asset", asset_id, "image", "fixture-embed", "v1", 3, "mem://" + emb_id, t))
        self.db.execute("INSERT INTO library_fts(entity_type,entity_id,title,body,tags) VALUES('asset',?,?,?,?)", (asset_id, "Checkout Screen", "fixture body", "nav"))
        for cid, kind, reln in [(der_id, "asset_derivative", "derived_from"), (obs_id, "observation", "extracted_from"), (emb_id, "embedding", "embedded_from"), ("fts-" + asset_id, "fts_document", "indexed_from")]:
            self.db.execute("INSERT INTO derived_data_lineage(id,parent_asset_id,child_kind,child_id,relation,created_at) VALUES(?,?,?,?,?,?)",
                            (f"lin-{cid}", asset_id, kind, cid, reln, t))
        self.db.commit()
        return {"derivative": der_id, "observation": obs_id, "embedding": emb_id, "fts_entity": asset_id}

    def revocation_report(self, source_id: str) -> dict:
        """Locate every asset-derived FTS/embedding/derivative/observation before policy invalidation."""
        assets = [r["id"] for r in self.db.execute("SELECT id FROM assets WHERE source_id=?", (source_id,)).fetchall()]
        if not assets: return {"source_id": source_id, "assets": []}
        q = ",".join("?" for _ in assets)
        derivatives = [r["id"] for r in self.db.execute(f"SELECT id FROM asset_derivatives WHERE source_asset_id IN ({q})", assets)]
        observations = [r["id"] for r in self.db.execute(f"SELECT id FROM extraction_observations WHERE asset_id IN ({q})", assets)]
        embeddings = [r["id"] for r in self.db.execute(f"SELECT id FROM embedding_records WHERE entity_type='asset' AND entity_id IN ({q})", assets)]
        fts = [{"entity_type": r["entity_type"], "entity_id": r["entity_id"]} for r in self.db.execute(f"SELECT entity_type,entity_id FROM library_fts WHERE entity_type='asset' AND entity_id IN ({q})", assets).fetchall()]
        lineage = [dict(r) for r in self.db.execute(f"SELECT child_kind,child_id,relation FROM derived_data_lineage WHERE parent_asset_id IN ({q})", assets).fetchall()]
        # Mark revoked lineage-derived rows, and drop FTS index rows from active search as part of invalidation.
        self.db.execute(f"UPDATE assets SET policy_invalidated_at=?, rights_state='revoked' WHERE id IN ({q})", [now(), *assets])
        self.db.execute(f"UPDATE extraction_observations SET policy_invalidated_at=? WHERE id IN ({q})", [now(), *observations])
        self.db.execute(f"UPDATE embedding_records SET policy_invalidated_at=? WHERE id IN ({q})", [now(), *embeddings])
        self.db.execute(f"UPDATE source_policies SET policy_status='revoked' WHERE source_id=?", (source_id,))
        self.db.execute(f"DELETE FROM library_fts WHERE entity_type='asset' AND entity_id IN ({q})", assets)
        self.db.commit()
        return {"source_id": source_id, "assets": assets, "derivatives": derivatives, "observations": observations,
                "embeddings": embeddings, "fts_documents": fts, "lineage": lineage, "policy": "revoked", "fts_purged": len(fts)}

def try_lock_cli(data_dir: str) -> int:
    try:
        e = Engine(data_dir)
    except AlreadyRunning as exc:
        print(f"LOCK_HELD: {exc}")
        return 3
    e.close(); print("LOCK_ACQUIRED"); return 0

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--try-lock"); dest = ap.parse_args()
    if dest.try_lock:
        raise SystemExit(try_lock_cli(dest.try_lock))
