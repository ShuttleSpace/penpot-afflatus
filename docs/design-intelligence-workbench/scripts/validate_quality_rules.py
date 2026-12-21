#!/usr/bin/env python3
"""Validate canonical quality standards and workspace-root Host adapters."""
from pathlib import Path
import sys
from workspace_paths import resolve_workspace_root
SPEC=Path(__file__).resolve().parents[1]
ROOT=resolve_workspace_root(Path(__file__).resolve())
errors=[]
required=['quality/AGENT-QUALITY-CONTRACT.md','quality/PRODUCT-UX-STYLE.md','quality/ANTI-AI-SLOP-DESIGN.md','quality/RUST-ENGINEERING-STYLE.md','quality/QUALITY-GATES.md','quality/VISUAL-REVIEW-CHECKLIST.md']
for rel in required:
    if not (SPEC/rel).is_file(): errors.append(f'missing quality standard: {rel}')
for rel in ['AGENTS.md','README.md','agent-kit/README.md']:
    p=SPEC/rel
    if not p.exists(): errors.append(f'missing spec entrypoint: {rel}'); continue
    if 'quality/' not in p.read_text(encoding='utf-8'): errors.append(f'{rel} does not point to canonical quality docs')
if (ROOT/'AGENTS.md').stat().st_size > 5000: errors.append('root AGENTS.md bootstrap should stay concise')
if 'docs/design-intelligence-workbench/AGENTS.md' not in (ROOT/'AGENTS.md').read_text(encoding='utf-8'):
    errors.append('root AGENTS.md does not point to canonical docs policy')
cursor=list((ROOT/'.cursor/rules').glob('*.mdc'))
if not cursor: errors.append('no workspace-root Cursor adapters found')
for p in cursor:
    s=p.read_text(encoding='utf-8')
    if not s.startswith('---\n') or '\n---\n' not in s[4:]: errors.append(f'{p.relative_to(ROOT)} missing frontmatter')
    if 'description:' not in s: errors.append(f'{p.relative_to(ROOT)} missing description')
    if 'alwaysApply:' not in s and 'globs:' not in s: errors.append(f'{p.relative_to(ROOT)} missing applicability')
    if 'docs/design-intelligence-workbench/quality/' not in s and p.name!='30-contract-and-docs.mdc': errors.append(f'{p.relative_to(ROOT)} does not reference canonical quality')
if not (ROOT/'CLAUDE.md').is_file(): errors.append('missing root CLAUDE.md adapter')
claude=list((ROOT/'.claude/rules').glob('*.md'))
if not claude: errors.append('no workspace-root Claude rules found')
for p in claude:
    s=p.read_text(encoding='utf-8')
    if p.name!='quality.md' and not s.startswith('---\n'): errors.append(f'{p.relative_to(ROOT)} missing paths frontmatter')
    if p.name!='quality.md' and 'docs/design-intelligence-workbench/quality/' not in s and p.name!='contracts.md': errors.append(f'{p.relative_to(ROOT)} does not reference canonical quality')
skills=list((SPEC/'agent-kit/skills').glob('*/SKILL.md'))
for p in skills:
    if 'docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md' not in p.read_text(encoding='utf-8'):
        errors.append(f'{p.relative_to(SPEC)} missing shared quality contract reference')
for name in ['quality-preflight','quality-review']:
    for ext in ['SKILL.md','skill.json']:
        if not (SPEC/'agent-kit/skills'/name/ext).is_file(): errors.append(f'missing {name}/{ext}')
print(f'Quality standards: {len(required)}; Cursor rules: {len(cursor)}; Claude rules: {len(claude)}; Skills: {len(skills)}')
if errors:
    print('FAIL'); [print(' - '+e) for e in errors]; sys.exit(1)
print('PASS: docs-first quality docs and workspace-root Host adapters')
