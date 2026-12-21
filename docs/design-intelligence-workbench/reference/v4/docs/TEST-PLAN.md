# TEST PLAN — Rust Workbench / Engine / Integrations

## 1. Test Layers

- Domain unit tests：来源策略、项目状态、去重、检索评分、ChangeSet 状态机。
- Contract tests：Rust serde DTO、schemars JSON Schema、MCP Tool Schema 和 Bundle fixtures 一致性。
- Engine integration：SQLite migrations、FTS5、Asset Store、Job retry/cancel、备份恢复和单写者锁。
- Desktop integration：Engine Sidecar 启动、loopback 握手、SSE 重连、退出清理和崩溃恢复。
- UI tests：Gallery virtualization、键盘导航、选择、缩放、拖拽、空/错/加载状态。
- MCP tests：rmcp Engine Tools Schema、stdio transport、Agent Host 互操作、Penpot capability discovery。
- E2E：导入 → OCR → Human Review → Search → Research → Penpot → Review → Handoff。

## 2. GPUI / GPUiKit Prototype Gate

- macOS clean build + packaged app launch。
- Split View / navigation / focus / modal / toast。
- 1,000 thumbnails virtualized gallery; measure frame time, CPU and memory。
- Image zoom/pan and compare view。
- Drag/drop files and import progress。
- Keyboard-only operation and screen-reader semantics。
- Engine start/restart/crash/clean shutdown。
- Windows/Linux CI build before platform support claims。

## 3. Engine Tests

- MIME/signature mismatch, malformed image, huge dimensions, Zip Slip, symlink, duplicate hashes。
- Unknown/denied SourcePolicy never reaches persistent store, OCR, embedding, index or export。
- OCR/Vision result schema, confidence and provenance。
- Human-verified values survive re-analysis。
- FTS5 availability in development and packaged builds。
- Failed jobs resume safely and do not duplicate Asset/Observation。
- Single-writer database lock prevents two Engine processes writing one data directory。
- Local corpus contains only synthetic/open-license/authorized assets and each has a manifest。

## 4. MCP / Penpot Tests

- rmcp stdio server is callable by at least one target Agent Host。
- rmcp client transport interop with a test server and Penpot MCP version used in the target setup。
- Session enumeration and explicit selection。
- Stale snapshot rejection。
- Unapproved ChangeSet blocked。
- Partial failure reconciliation。
- Verify reads actual Penpot file after write。
- Raw arbitrary `execute_code` is not exposed through regular tools。

## 5. Acceptance Dataset

Maintain a synthetic/original/open-license test corpus only. Each item includes license/rights status, source, expected OCR/Region labels, screen type and test notes. Verify that app code cannot persist or embed a third-party live reference whose policy forbids it. Do not commit third-party restricted screenshots.
