#!/usr/bin/env python3
"""Validate V6 JSON syntax, JSON Schema meta-schemas, refs, examples, skills and task DAG."""
from pathlib import Path
import json, sys
try:
    from jsonschema import Draft202012Validator
    from referencing import Registry, Resource
except Exception as exc:
    print(f"SKIP: install jsonschema>=4.18 to validate schemas: {exc}")
    sys.exit(2)
ROOT=Path(__file__).resolve().parents[1]
files=list(ROOT.rglob('*.json'))
errors=[]
for p in files:
    try: json.loads(p.read_text(encoding='utf-8'))
    except Exception as e: errors.append(f"JSON parse {p.relative_to(ROOT)}: {e}")

schema_paths=list((ROOT/'contracts/schemas').glob('*.schema.json'))+list((ROOT/'design-ir/schemas').glob('*.schema.json'))+[ROOT/'implementation/task.schema.json',ROOT/'agent-kit/skill.schema.json']
resources=[]; by_uri={}
for p in schema_paths:
    try:
        d=json.loads(p.read_text(encoding='utf-8'))
        Draft202012Validator.check_schema(d)
        uri=d.get('$id')
        if uri:
            resources.append((uri,Resource.from_contents(d))); by_uri[uri]=d
    except Exception as e: errors.append(f"Schema meta {p.relative_to(ROOT)}: {e}")
registry=Registry().with_resources(resources)
# Resolve every relative/absolute $ref in locally supplied schema files.
def walk_refs(x, base, owner):
    if isinstance(x,dict):
        if '$ref' in x:
            ref=x['$ref'].split('#')[0]
            if ref and not (ref.startswith('https://') or ref.startswith('http://')):
                target=(owner.parent/ref).resolve()
                if not target.exists(): errors.append(f"Missing ref from {owner.relative_to(ROOT)}: {x['$ref']}")
        for v in x.values(): walk_refs(v,base,owner)
    elif isinstance(x,list):
        for v in x: walk_refs(v,base,owner)
for p in schema_paths:
    try: walk_refs(json.loads(p.read_text(encoding='utf-8')),None,p)
    except Exception: pass

# Validate canonical examples and cross-schema references.
for schema_rel, example_rel in [
    ('design-ir/schemas/design-ir.schema.json','examples/design-ir-minimal.example.json'),
    ('contracts/schemas/error.schema.json','examples/api-error.example.json'),
    ('contracts/schemas/changeset.schema.json','examples/changeset.example.json'),
]:
    try:
        sch=json.loads((ROOT/schema_rel).read_text(encoding='utf-8'))
        ex=json.loads((ROOT/example_rel).read_text(encoding='utf-8'))
        errs=list(Draft202012Validator(sch,registry=registry).iter_errors(ex))
        if errs: errors.extend(f"{example_rel}: {e.message} at {list(e.absolute_path)}" for e in errs)
    except Exception as e: errors.append(f"{example_rel} validation: {e}")
# Validate preserved V4 bundle fixtures against their original schema.
try:
    v4=ROOT/'reference/v4'
    v4schema=json.loads((v4/'schemas/di-bundle.schema.json').read_text(encoding='utf-8'))
    for example_rel in ['di-bundle-example.json','learning-pack-manifest.example.json']:
        ex=json.loads((v4/'examples'/example_rel).read_text(encoding='utf-8'))
        errs=list(Draft202012Validator(v4schema).iter_errors(ex))
        if errs: errors.extend(f"V4 {example_rel}: {e.message}" for e in errs)
except Exception as e: errors.append(f"V4 bundle compatibility fixtures: {e}")

# Validate all ten skill manifests and task JSON descriptors.
for p in (ROOT/'agent-kit/skills').glob('*/skill.json'):
    try:
        d=json.loads(p.read_text(encoding='utf-8'))
        sch=json.loads((ROOT/'agent-kit/skill.schema.json').read_text(encoding='utf-8'))
        errs=list(Draft202012Validator(sch).iter_errors(d))
        if errs: errors.extend(f"Skill {p.parent.name}: {e.message}" for e in errs)
    except Exception as e: errors.append(f"Skill manifest {p}: {e}")
tasks={}
for p in (ROOT/'implementation').glob('phase-*/tasks/*.json'):
    try:
        d=json.loads(p.read_text(encoding='utf-8')); tasks[d['task_id']]=d
        sch=json.loads((ROOT/'implementation/task.schema.json').read_text(encoding='utf-8'))
        errs=list(Draft202012Validator(sch).iter_errors(d))
        if errs: errors.extend(f"Task {d.get('task_id')}: {e.message}" for e in errs)
    except Exception as e: errors.append(f"Task {p}: {e}")
for tid,d in tasks.items():
    for dep in d['dependencies']:
        if dep not in tasks: errors.append(f"Task {tid} depends on missing task {dep}")
# Cycle detection.
visiting=set(); visited=set()
def dfs(n):
    if n in visiting: errors.append(f"Task dependency cycle includes {n}"); return
    if n in visited: return
    visiting.add(n)
    for d in tasks[n]['dependencies']:
        if d in tasks: dfs(d)
    visiting.remove(n); visited.add(n)
for n in tasks: dfs(n)

print(f"JSON files: {len(files)}; schema snapshots: {len(schema_paths)}; V4 bundle fixtures: 2; V6 contract examples: 3; skill manifests: {len(list((ROOT/'agent-kit/skills').glob('*/skill.json')))}; task descriptors: {len(tasks)}")
if errors:
    print("FAIL")
    for e in errors: print(" - "+e)
    sys.exit(1)
print("PASS: JSON syntax, Schema meta-validation, refs, example, Skills and task DAG")
