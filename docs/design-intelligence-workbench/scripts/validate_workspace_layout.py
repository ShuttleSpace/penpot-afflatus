#!/usr/bin/env python3
"""Validate fixed relative workspace layout, task paths and Pi runtime placement."""
from __future__ import annotations
import json, re, subprocess, sys, tempfile, shutil
from pathlib import Path
from workspace_paths import resolve_workspace_root, resolve_spec_dir
SPEC = Path(__file__).resolve().parents[1]
ROOT = resolve_workspace_root(Path(__file__).resolve())
errors=[]
for required in ['AGENTS.md','WORKSPACE-LAYOUT.md','workspace-layout.json','scripts/workspace_paths.py','scripts/diw-python','scripts/init-pi-loop-phase.py','scripts/pi-loop-phase-check.py','scripts/cargo-ohm.sh','implementation/phase-0/tasks']:
    if not (SPEC/required).exists(): errors.append(f'missing spec file: {required}')
if not (ROOT/'AGENTS.md').is_file(): errors.append('missing root AGENTS bootstrap')
if not (ROOT/'.cursor/rules/00-workbench-quality.mdc').is_file(): errors.append('missing root Cursor bootstrap rule')
layout=json.loads((SPEC/'workspace-layout.json').read_text())
if layout.get('project_root') != '.': errors.append('canonical workspace-layout.json project_root must be .')
if layout.get('spec_root') != 'docs/design-intelligence-workbench': errors.append('canonical spec_root mismatch')
for task_json in sorted((SPEC/'implementation').glob('phase-*/tasks/*.json')):
    try: data=json.loads(task_json.read_text(encoding='utf-8'))
    except Exception as exc: errors.append(f'cannot parse {task_json.relative_to(SPEC)}: {exc}'); continue
    allowed=data.get('allowed_paths',[])
    for item in allowed:
        if item.startswith(('apps/','crates/','prototypes/','tests/','benches/','packaging/')):
            errors.append(f"{data.get('task_id')}: source path must use {{PROJECT_ROOT}} placeholder: {item}")
        if item.startswith(('architecture/','contracts/','security/','database/','agent-kit/','acceptance/','performance/','quality/')):
            errors.append(f"{data.get('task_id')}: spec path must use docs/design-intelligence-workbench/: {item}")
    md=task_json.with_suffix('.md')
    if not md.is_file(): errors.append(f'missing task Markdown: {md.relative_to(SPEC)}'); continue
    text=md.read_text(encoding='utf-8')
    match=re.search(r'(?ms)^## Allowed paths\s*\n(.*?)(?=^## |\Z)',text,re.M)
    paths=re.findall(r'^\s*-\s+`([^`]+)`\s*$',match.group(1),re.M) if match else []
    if paths!=allowed: errors.append(f"{data.get('task_id')}: Markdown paths differ from JSON")
    for item in allowed:
        if item.startswith('{{PROJECT_ROOT}}/') and not item.split('/',1)[1]: errors.append(f"{data.get('task_id')}: invalid project-root placeholder")
for name in ['scripts/init-pi-loop-phase.py','scripts/pi-loop-phase-check.py']:
    if 'resolve_spec_dir' not in (SPEC/name).read_text(encoding='utf-8'): errors.append(f'{name} does not resolve docs spec root')
if 'diw-python' not in (SPEC/'scripts/cargo-ohm.sh').read_text(encoding='utf-8'): errors.append('cargo-ohm wrapper does not use Python launcher')
checks=[('.cursor/rules/10-rust-engineering.mdc','**/crates/**/*.rs'),('.cursor/rules/20-product-ui.mdc','**/apps/workbench/**'),('.claude/rules/rust.md','**/crates/**/*.rs'),('.claude/rules/product-ui.md','**/apps/workbench/**')]
for rel,needle in checks:
    if needle not in (ROOT/rel).read_text(encoding='utf-8'): errors.append(f'{rel} missing source glob {needle}')

# Exact regression fixture: workspace contains only docs/ (no Cargo.toml, crates/, apps/ or design-intell child).
try:
  with tempfile.TemporaryDirectory(prefix='diw-relative-root-') as tmp:
    # Resolve the temp root so assertions compare canonical paths on macOS
    # (/var -> /private/var) as well as Linux.
    base=(Path(tmp)/'penpot-afflatus').resolve(); spec=base/'docs/design-intelligence-workbench'
    (spec/'scripts').mkdir(parents=True); (spec/'implementation/phase-0/tasks').mkdir(parents=True)
    for script in ['workspace_paths.py','init-pi-loop-phase.py','pi-loop-phase-check.py']:
      shutil.copy2(SPEC/'scripts'/script,spec/'scripts'/script)
    for f in (SPEC/'implementation/phase-0/tasks').glob('*.json'): shutil.copy2(f,spec/'implementation/phase-0/tasks'/f.name)
    for f in (SPEC/'implementation/phase-0/tasks').glob('*.md'): shutil.copy2(f,spec/'implementation/phase-0/tasks'/f.name)
    (spec/'AGENTS.md').write_text('# canonical fixture')
    (spec/'tooling').mkdir(); (spec/'workspace-layout.json').write_text(json.dumps({'schema_version':'1.0','workspace_root':'.','spec_root':'docs/design-intelligence-workbench','project_root':'.','cargo_manifest':'Cargo.toml'}))
    (base/'AGENTS.md').write_text('# bootstrap')
    subprocess.run(['git','init','-q',str(base)],check=True)
    resolver=spec/'scripts/workspace_paths.py'
    r=subprocess.run([sys.executable,str(resolver),'--require-project'],cwd=base,capture_output=True,text=True,check=True)
    if f'PROJECT_ROOT={base}' not in r.stdout or 'PROJECT_ROOT_REL=.' not in r.stdout or 'PROJECT_ROOT_IS_WORKSPACE_ROOT=true' not in r.stdout: errors.append('root-relative project resolution failed: '+r.stdout)
    # Invoke from docs subtree to prove it is independent of current working directory.
    r_nested=subprocess.run([sys.executable,str(resolver),'--require-project'],cwd=spec/'scripts',capture_output=True,text=True,check=True)
    if f'PROJECT_ROOT={base}' not in r_nested.stdout: errors.append('resolver failed from nested cwd: '+r_nested.stdout)
    ri=subprocess.run([sys.executable,str(spec/'scripts/init-pi-loop-phase.py'),'--phase','0'],cwd=base,capture_output=True,text=True)
    if ri.returncode!=0 or not (base/'.pi/loop/phase-0/result.json').is_file(): errors.append('Pi initializer failed: '+ri.stderr)
    rc=subprocess.run([sys.executable,str(spec/'scripts/pi-loop-phase-check.py'),'--phase','0','--self-test'],cwd=base,capture_output=True,text=True)
    if rc.returncode!=0: errors.append('Pi checker failed: '+rc.stderr+rc.stdout)
    # Change only the relative JSON setting to validate a nested layout, without environment variables.
    (base/'nested-product/src').mkdir(parents=True)
    cfg=json.loads((spec/'workspace-layout.json').read_text()); cfg['project_root']='nested-product'; (spec/'workspace-layout.json').write_text(json.dumps(cfg))
    rn=subprocess.run([sys.executable,str(resolver),'--require-project'],cwd=base,capture_output=True,text=True,check=True)
    if f'PROJECT_ROOT={base}/nested-product' not in rn.stdout: errors.append('relative JSON nested project path failed: '+rn.stdout)
    # An unnormalized symlink passed as workspace root must resolve canonically.
    link=Path(tmp)/'workspace-link'; link.symlink_to(base,target_is_directory=True)
    rl=subprocess.run([sys.executable,str(resolver),'--workspace-root',str(link),'--require-project'],cwd=Path(tmp),capture_output=True,text=True,check=True)
    if f'WORKSPACE_ROOT={base}' not in rl.stdout or f'PROJECT_ROOT={base}/nested-product' not in rl.stdout: errors.append('symlinked workspace root was not canonicalized: '+rl.stdout)
except Exception as exc: errors.append(f'fixed-relative layout integration test failed: {exc}')
count=len(list((SPEC/'implementation').glob('phase-*/tasks/*.json')))
print(f'Docs-first layout: task_manifests={count}; canonical project_root=.; no environment variables or directory-name discovery')
if errors:
    print('FAIL'); [print(' - '+e) for e in errors]; raise SystemExit(1)
print('PASS: docs-only workspace root, nested cwd, Pi state, relative JSON override and host rules')
