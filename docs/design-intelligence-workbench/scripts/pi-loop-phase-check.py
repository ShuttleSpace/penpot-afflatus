#!/usr/bin/env python3
"""Validate a Pi-loop phase result against the V6 task manifests and evidence files.

Exit 0 means the current loop slice has reached a valid terminal checkpoint:
  PASSED or NEEDS_USER_INPUT.
Exit 1 means incomplete/failed evidence and the loop should continue repairing.
This is a structural evidence gate, not a human visual review or external integration oracle.
"""
from __future__ import annotations
import argparse, json, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from workspace_paths import resolve_workspace_root, resolve_product_dir, resolve_spec_dir


def fail(message: str) -> None:
    print(f"ERROR: {message}", file=sys.stderr)
    raise SystemExit(1)


def safe_evidence(rel: str, root: Path) -> Path:
    p = (root / rel).resolve()
    try:
        p.relative_to(root.resolve())
    except ValueError:
        fail(f"evidence path escapes repository: {rel}")
    if not p.is_file() or p.stat().st_size <= 0:
        fail(f"evidence file missing or empty: {rel}")
    return p


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--phase", type=int, required=True, choices=range(0, 8))
    ap.add_argument("--result", default=None)
    ap.add_argument("--self-test", action="store_true")
    ap.add_argument("--workspace-root", default=None, help="override canonical penpot-afflatus root")
    ap.add_argument("--project-dir", default=None, help="override resolved product source directory (may be workspace root)")
    args = ap.parse_args()
    ROOT = resolve_workspace_root(Path(__file__).resolve(), args.workspace_root)
    SPEC = resolve_spec_dir(ROOT)
    project = resolve_product_dir(ROOT, args.project_dir, required=False)
    task_dir = SPEC / f"implementation/phase-{args.phase}/tasks"
    manifests = {}
    for path in sorted(task_dir.glob(f"P{args.phase}-*.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        manifests[data["task_id"]] = data
    if not manifests:
        fail(f"no task manifests found for phase {args.phase}")
    if args.self_test:
        print(f"SELF_TEST: PASS; phase={args.phase}; task_manifests={len(manifests)}")
        print(f"WORKSPACE_ROOT: {ROOT}")
        print(f"SPEC_ROOT: {SPEC}")
        print(f"PROJECT_ROOT: {project if project else 'NOT_FOUND'}")
        print("SCORE: 0")
        return 0

    result_path = Path(args.result) if args.result else ROOT / f".pi/loop/phase-{args.phase}/result.json"
    if not result_path.is_absolute():
        result_path = ROOT / result_path
    if not result_path.is_file():
        fail(f"result file not found: {result_path.relative_to(ROOT) if result_path.is_relative_to(ROOT) else result_path}")
    result = json.loads(result_path.read_text(encoding="utf-8"))
    if result.get("schema_version") != "1.0" or result.get("phase") != args.phase:
        fail("schema_version or phase does not match")

    task_rows = result.get("tasks")
    if not isinstance(task_rows, list):
        fail("tasks must be an array")
    by_id = {row.get("task_id"): row for row in task_rows if isinstance(row, dict)}
    if len(by_id) != len(task_rows):
        fail("duplicate or malformed task_id in result")
    if set(by_id) != set(manifests):
        fail(f"task coverage mismatch; expected={sorted(manifests)}; got={sorted(by_id)}")

    blockers = result.get("blockers", [])
    if not isinstance(blockers, list):
        fail("blockers must be an array")
    blockers_by_task: dict[str, list[dict]] = {}
    for b in blockers:
        if not isinstance(b, dict) or not all(b.get(k) for k in ("id", "task_id", "summary", "why_cannot_safely_assume", "required_from_user")):
            fail("each blocker needs id, task_id, summary, why_cannot_safely_assume and required_from_user")
        if b["task_id"] not in manifests:
            fail(f"blocker references unknown task: {b['task_id']}")
        blockers_by_task.setdefault(b["task_id"], []).append(b)
        if not b.get("evidence"):
            fail(f"blocker {b['id']} must include evidence")
        for ev in b.get("evidence", []): safe_evidence(ev, ROOT)

    total_criteria = 0
    passed_criteria = 0
    for task_id, manifest in manifests.items():
        row = by_id[task_id]
        expected_criteria = manifest.get("acceptance_criteria", [])
        actual_criteria = row.get("acceptance", [])
        if len(actual_criteria) != len(expected_criteria):
            fail(f"{task_id}: expected {len(expected_criteria)} acceptance records, got {len(actual_criteria)}")
        expected_tests = manifest.get("required_tests", [])
        test_rows = row.get("tests", [])
        test_names = [t.get("name") for t in test_rows if isinstance(t, dict)]
        if set(test_names) != set(expected_tests) or len(test_names) != len(expected_tests):
            fail(f"{task_id}: required test names mismatch; expected={expected_tests}; got={test_names}")

        tstate = row.get("state")
        if tstate not in ("passed", "needs_user_input", "in_progress", "failed"):
            fail(f"{task_id}: invalid task state {tstate!r}")
        if tstate == "needs_user_input" and not blockers_by_task.get(task_id):
            fail(f"{task_id}: needs_user_input requires a blocker record")
        if tstate != "needs_user_input" and blockers_by_task.get(task_id):
            fail(f"{task_id}: blocker record exists but task state is {tstate}")

        for i, criterion in enumerate(actual_criteria):
            total_criteria += 1
            if criterion.get("index") != i:
                fail(f"{task_id}: acceptance indexes must be contiguous from 0")
            cstate = criterion.get("state")
            if cstate == "passed":
                if not criterion.get("evidence"):
                    fail(f"{task_id} acceptance[{i}] passed without evidence")
                for ev in criterion["evidence"]: safe_evidence(ev, ROOT)
                passed_criteria += 1
            elif cstate == "blocked" and tstate == "needs_user_input":
                if not blockers_by_task.get(task_id):
                    fail(f"{task_id} acceptance[{i}] blocked without blocker")
            else:
                if result.get("state") in ("passed", "needs_user_input"):
                    fail(f"{task_id} acceptance[{i}] is {cstate}; terminal state not allowed")

        for test in test_rows:
            if test.get("state") == "passed":
                if not test.get("output"):
                    fail(f"{task_id} test {test.get('name')} passed without output log")
                safe_evidence(test["output"], ROOT)
            elif test.get("state") == "blocked" and tstate == "needs_user_input":
                pass
            elif result.get("state") in ("passed", "needs_user_input"):
                fail(f"{task_id} test {test.get('name')} is {test.get('state')}; terminal state not allowed")

        for ev in row.get("evidence", []): safe_evidence(ev, ROOT)
        if tstate == "passed":
            if any(c.get("state") != "passed" for c in actual_criteria):
                fail(f"{task_id}: passed task has non-passed criteria")
            if any(t.get("state") != "passed" for t in test_rows):
                fail(f"{task_id}: passed task has non-passed required tests")
        if tstate == "needs_user_input":
            # Safe independent work must be exhausted; no unresolved in-progress criterion is allowed.
            if any(c.get("state") == "not_run" for c in actual_criteria):
                fail(f"{task_id}: blocked task still has not_run criteria; finish safe independent work first")
            if any(t.get("state") == "not_run" for t in test_rows):
                fail(f"{task_id}: blocked task still has not_run tests; run all safe independent tests first")

    state = result.get("state")
    if not result.get("phase_report"):
        fail("phase_report is required for every terminal result")
    score = round((passed_criteria / total_criteria) * 100) if total_criteria else 0
    print(f"SCORE: {score}")
    if state == "passed":
        if blockers:
            fail("passed phase cannot contain blockers")
        if any(row.get("state") != "passed" for row in by_id.values()):
            fail("passed phase requires every task to be passed")
        if result.get("phase_report"):
            safe_evidence(result["phase_report"], ROOT)
        print("TERMINAL_STATE: PASSED")
        print("NOTE: This checker validates evidence structure; user phase approval remains required.")
        return 0
    if state == "needs_user_input":
        if not blockers:
            fail("needs_user_input phase requires at least one blocker")
        if any(row.get("state") not in ("passed", "needs_user_input") for row in by_id.values()):
            fail("needs_user_input requires all tasks to be passed or explicitly blocked")
        if result.get("phase_report"):
            safe_evidence(result["phase_report"], ROOT)
        print("TERMINAL_STATE: NEEDS_USER_INPUT")
        print("IMPORTANT: terminal handoff only; this is NOT a passed phase and MUST NOT authorize the next phase.")
        return 0
    if state in ("in_progress", "failed"):
        print(f"TERMINAL_STATE: {state.upper()}")
        return 1
    fail(f"invalid phase state: {state!r}")

if __name__ == "__main__":
    raise SystemExit(main())
