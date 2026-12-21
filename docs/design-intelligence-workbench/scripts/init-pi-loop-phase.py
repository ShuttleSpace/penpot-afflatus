#!/usr/bin/env python3
"""Create a machine-readable Pi Loop result scaffold from a phase's V6 task manifests."""
from __future__ import annotations
import argparse, json, sys
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from workspace_paths import resolve_workspace_root, resolve_product_dir, resolve_spec_dir

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--phase', type=int, required=True, choices=range(0,8))
    ap.add_argument('--force', action='store_true', help='replace an existing result.json (destructive)')
    ap.add_argument('--workspace-root', default=None, help='override canonical penpot-afflatus root')
    ap.add_argument('--project-dir', default=None, help='override resolved product source directory (may be workspace root)')
    args = ap.parse_args()
    ROOT = resolve_workspace_root(Path(__file__).resolve(), args.workspace_root)
    SPEC = resolve_spec_dir(ROOT)
    project = resolve_product_dir(ROOT, args.project_dir, required=False)
    task_dir = SPEC / f'implementation/phase-{args.phase}/tasks'
    manifests = sorted(task_dir.glob(f'P{args.phase}-*.json'))
    if not manifests:
        raise SystemExit(f'No task manifests in {task_dir}')
    out_dir = ROOT / f'.pi/loop/phase-{args.phase}'
    out_dir.mkdir(parents=True, exist_ok=True)
    out = out_dir / 'result.json'
    if out.exists() and not args.force:
        raise SystemExit(f'{out.relative_to(ROOT)} already exists; refusing to overwrite (use --force only after backing it up)')
    tasks=[]
    for path in manifests:
        task=json.loads(path.read_text(encoding='utf-8'))
        tasks.append({
            'task_id':task['task_id'],
            'state':'in_progress',
            'acceptance':[{'index':i,'state':'not_run','evidence':[]} for i,_ in enumerate(task.get('acceptance_criteria',[]))],
            'tests':[{'name':name,'state':'not_run','output':None} for name in task.get('required_tests',[])],
            'evidence':[],
            'notes':''
        })
    result={
        'schema_version':'1.0',
        'phase':args.phase,
        'state':'in_progress',
        'updated_at':datetime.now(timezone.utc).isoformat(),
        'tasks':tasks,
        'blockers':[],
        'phase_report':f'.pi/loop/phase-{args.phase}/PHASE-REPORT.md'
    }
    out.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
    for name, content in {
        'PROGRESS.md':f'# Phase {args.phase} Progress\n\n- Current state: in_progress\n- Current task: not selected\n- Last successful command: none\n- Next action: inspect task DAG and start the first unblocked task.\n',
        'ASSUMPTIONS.md':'# Assumptions and Blockers\n\nOnly reversible, low-risk assumptions may be recorded here. User-owned approval, credentials, destructive operations, licensing, privacy, security and architecture decisions must become blockers in result.json.\n',
        'PHASE-REPORT.md':f'# Phase {args.phase} Report\n\nStatus: in_progress\n\nThis report is incomplete until all task evidence and test outputs are linked.\n'
    }.items():
        target=out_dir/name
        if not target.exists(): target.write_text(content,encoding='utf-8')
    print(f'Workspace root: {ROOT}')
    print(f'Spec root: {SPEC}')
    print(f'Product directory: {project if project else "NOT_FOUND"}')
    print(f'Created {out.relative_to(ROOT)} for {len(tasks)} tasks.')
    print(f'Next: bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase {args.phase} --self-test')
    return 0

if __name__ == '__main__':
    raise SystemExit(main())
