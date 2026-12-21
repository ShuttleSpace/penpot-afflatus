# Agent Tool Permission Matrix

| Tool family | Skill(s) | Access | Approval / policy |
|---|---|---|---|
| `di_list_projects`, `di_get_project`, `di_get_design_brief` | intake, research, direction, review, handoff | read | project grant |
| `di_search_design`, `di_get_app/screen/flow/pattern/evidence` | research, direction, review, anti-ai | read | rights-filtered results only |
| `di_create_project`, `di_update_design_brief`, `di_update_workflow_checkpoint` | intake | write | human scope confirmation; idempotency |
| `di_import_user_assets` | intake/research request | write request | explicit user-selected assets; source policy gate |
| `di_create_analysis_task`, `di_submit_analysis_result` | screenshot-analysis | write | transient/persist permissions; task-scoped |
| `di_verify_observation` | human UI only | privileged write | Agent Host cannot verify own observations |
| `di_save_design_decision` | direction / anti-ai proposal | propose | final approval human |
| `di_lock_references` | research | propose | user approval; rights recheck |
| `dp_list_sessions`, `dp_get_capabilities`, `dp_inspect_*` | authoring / review loop | read | selected Penpot link/session |
| `dp_create_changeset` | authoring / review loop | propose | allowlisted operation schema |
| `dp_approve_changeset` | none | human only | authenticated human approval bound to exact hash |
| `dp_apply_changeset`, `dp_verify_changeset` | authoring request / gateway | apply/read | only approved immutable hash; gateway executes |
| `di_export_handoff` | handoff | write | baseline approved; export rights rechecked |
| `di_get_handoff_manifest` | design-to-code | read | handoff project grant |

No Skill receives `di_execute_shell`, `di_run_arbitrary_sql`, arbitrary path access, unrestricted network fetch, `di_scrape_site`, `di_bulk_download` or raw Penpot `execute_code`.
