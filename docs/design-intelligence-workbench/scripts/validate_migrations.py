#!/usr/bin/env python3
"""SQLite smoke test with seeded V4 records; not a populated-user-DB upgrade test."""
from pathlib import Path
import sqlite3, sys
ROOT=Path(__file__).resolve().parents[1]
V4=ROOT/'reference/v4/database/migrations'
MIG1=V4/'001_initial.sql'; MIG2=V4/'002_engine_penpot_agent_extensions.sql'
MIG3=ROOT/'database/migrations/003_v6_rights_lineage.sql'; MIG4=ROOT/'database/migrations/004_v6_ir_auth_idempotency.sql'
con=sqlite3.connect(':memory:'); con.execute('PRAGMA foreign_keys=ON')
for p in [MIG1,MIG2]:
    try:
        con.executescript(p.read_text(encoding='utf-8')); print('PASS',p.name)
    except Exception as e: print('FAIL',p.name,e); sys.exit(1)
# Seed a minimal V4 source/policy/project and parent-child assets before applying V6 DDL.
con.execute("INSERT INTO sources(id,name,source_type,access_mode,enabled,policy_status,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?)",('src1','Local fixture','user_owned','local',1,'approved','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO source_policies(id,source_id,version,policy_json,created_at) VALUES(?,?,?,?,?)",('pol1','src1','legacy-v1','{\"can_display\":true,\"can_persist_binary\":false}','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO projects(id,name,status,platforms_json,created_at,updated_at) VALUES(?,?,?,?,?,?)",('p1','Fixture','draft','[]','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z'))
base=('application/octet-stream',1,'user supplied','eligible','src1','https://example.invalid/asset','{}','2026-01-01T00:00:00Z')
con.execute("INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,policy_status,source_id,source_url,metadata_json,created_at) VALUES(?,?,?,?,?,?,?,?,?,?,?)",('a1','a'*64,'assets/a1.bin',*base))
con.execute("INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,policy_status,source_id,source_url,derived_from_asset_id,metadata_json,created_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",('a2','b'*64,'assets/a2.bin','application/octet-stream',1,'derived','eligible','src1','https://example.invalid/asset','a1','{}','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO asset_derivatives(id,source_asset_id,derivative_type,relative_path,sha256,mime_type,metadata_json,created_at) VALUES(?,?,?,?,?,?,?,?)",('d1','a1','thumbnail','assets/d1.webp','c'*64,'image/webp','{}','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO extraction_observations(id,asset_id,observation_type,payload_json,confidence,extraction_method,verification_status,created_at) VALUES(?,?,?,?,?,?,?,?)",('o1','a1','ocr','{}',0.9,'fixture','machine_extracted','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO screens(id,name,platform,screen_type,created_at,updated_at) VALUES(?,?,?,?,?,?)",('sc1','Home','ios','dashboard','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO screen_regions(id,screen_id,observation_id,region_type,bbox_json,confidence,verification_status,attributes_json,created_at) VALUES(?,?,?,?,?,?,?,?,?)",('r1','sc1','o1','text','[0,0,1,1]',0.9,'machine_extracted','{}','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO embedding_records(id,entity_type,entity_id,modality,model_name,model_version,dimensions,vector_ref,created_at) VALUES(?,?,?,?,?,?,?,?,?)",('emb1','asset','a1','image','fixture-model','1',2,'vec/emb1','2026-01-01T00:00:00Z'))
con.execute("INSERT INTO evidence(id,claim,source_type,source_ref,captured_at,created_at) VALUES(?,?,?,?,?,?)",('ev1','Fixture evidence','asset','a1','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z'))
for p in [MIG3,MIG4]:
    try: con.executescript(p.read_text(encoding='utf-8')); print('PASS',p.name)
    except Exception as e: print('FAIL',p.name,e); sys.exit(1)
expected=['asset_lineage_edges','derived_data_lineage','design_ir_documents','design_baselines','capability_grants','idempotency_records','audit_events','outbox_events','workflow_tasks','workflow_task_edges']
objects={r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
missing=[x for x in expected if x not in objects]
if missing: print('Missing tables:',missing); sys.exit(1)
# Verify legacy relationship and derivative/observation ancestry copied.
edge=con.execute("SELECT COUNT(*) FROM asset_lineage_edges WHERE parent_asset_id='a1' AND child_asset_id='a2'").fetchone()[0]
deriv=con.execute("SELECT COUNT(*) FROM derived_data_lineage WHERE parent_asset_id='a1' AND child_kind='asset_derivative' AND child_id='d1'").fetchone()[0]
obs=con.execute("SELECT COUNT(*) FROM derived_data_lineage WHERE parent_asset_id='a1' AND child_kind='observation' AND child_id='o1'").fetchone()[0]
region=con.execute("SELECT COUNT(*) FROM derived_data_lineage WHERE parent_asset_id='a1' AND child_kind='screen_region' AND child_id='r1'").fetchone()[0]
embedding=con.execute("SELECT COUNT(*) FROM derived_data_lineage WHERE parent_asset_id='a1' AND child_kind='embedding' AND child_id='emb1'").fetchone()[0]
evidence=con.execute("SELECT COUNT(*) FROM derived_data_lineage WHERE parent_asset_id='a1' AND child_kind='evidence' AND child_id='ev1'").fetchone()[0]
if (edge,deriv,obs,region,embedding,evidence)!=(1,1,1,1,1,1): print('Lineage backfill counts mismatch:',edge,deriv,obs,region,embedding,evidence); sys.exit(1)
# Conservative migration defaults must deny until explicit V6 review/backfill.
rights=con.execute("SELECT can_display,can_persist_binary,can_embed,can_export,requires_attribution FROM source_policies WHERE id='pol1'").fetchone()
if rights != (0,0,0,0,1): print('Unexpected permission defaults:',rights); sys.exit(1)
legacy=con.execute("SELECT legacy_rights_declaration FROM assets WHERE id='a1'").fetchone()[0]
if legacy != 'user supplied': print('Legacy rights declaration not preserved:',legacy); sys.exit(1)
fk=list(con.execute('PRAGMA foreign_key_check'))
if fk: print('Foreign key errors:',fk); sys.exit(1)
print('PASS: seeded V4 records migrate through 003/004; asset/derivative/observation/region/embedding/evidence lineage preserved; permissions default-deny; FK check clean')
