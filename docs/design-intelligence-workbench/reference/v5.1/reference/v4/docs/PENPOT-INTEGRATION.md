# PENPOT MCP INTEGRATION — Penpot 集成子系统

## 1. 定位

本模块不是 Penpot 的替代品，而是 **Design Intelligence 与 Penpot 官方 MCP 之间的受控适配层**。

Penpot 官方 MCP 已提供 MCP Server、Penpot 内 MCP Plugin 和 MCP Client 三部分：Agent 客户端访问 MCP Server，Penpot Plugin 将当前打开的文件/页面上下文连接到服务端。官方文档列出的本地工具包括 `execute_code`、`high_level_overview`、`penpot_api_info`、`export_shape`、`import_image`，部分部署还可出现 `submit_feedback`。工具清单与权限会随版本变化，必须运行时探测。参考：[官方文档](https://help.penpot.app/mcp/)、[Penpot 主仓库 MCP 目录](https://github.com/penpot/penpot/tree/develop/mcp)。

## 2. 总体设计

```mermaid
flowchart LR
  A[Agent Host] -->|dp_* tools| G[DI Penpot Gateway MCP]
  G --> C[Penpot MCP Client Adapter]
  C -->|Official MCP protocol| O[Official Penpot MCP]
  O <-->|WebSocket/plugin channel| P[Penpot MCP Plugin]
  P <--> F[Active Penpot File]
  G --> L[(ChangeSet / Audit Log)]
  G --> E[Engine REST: project refs / assets / handoff]
```

**推荐安全模式：Agent 只连接 DI Penpot Gateway MCP，不直接暴露官方 `execute_code` 工具。** Gateway 内部作为 MCP Client 调用官方 Penpot MCP，并把高风险动态能力封装为有限操作。高级用户可以手动直连官方 MCP，但该模式不受本项目 ChangeSet 审批和审计保护。

## 3. 连接模式

### 3.1 Remote Official MCP

- 连接用户 Penpot 实例提供的 MCP Streamable HTTP 地址。
- 由 Penpot 官方登录/授权流程管理凭证；Token 存 OS Keychain，不写项目文件。
- 适合无需访问本地文件系统的远程服务。
- 远程模式的 `import_image` 本地路径能力不可用；`export_shape` 也可能没有直接写入本地路径的能力。

### 3.2 Local Official MCP

- 本地运行官方 MCP 服务和 Penpot MCP Plugin。
- Plugin 需在目标 Penpot 文件中打开并连接；每个打开的 Tab 可形成独立 Session。
- 本地模式可提供受控本地文件能力，实际能力按版本与配置检测。
- 本地 Plugin 开发地址/端口以官方文档当前说明为准，不写死为 Gateway 契约。

### 3.3 多会话规则

Penpot Session 与浏览器 Tab 关联；同一文件多个 Tab 也可能有不同 Session。Gateway 不得依赖“当前浏览器焦点”猜测目标。每次写入都必须指定 `penpot_session_ref`、`file_ref` 和目标 Page/Node；有多个会话时要求用户明确选中。

## 4. Capability Discovery

连接后调用官方 MCP 可用的概览/接口信息能力，建立 Capability Snapshot：

- tool 名称和输入 Schema；
- Penpot API 可用对象/方法；
- 当前会话、文件、当前页面；
- 是否能读取/修改文件结构；
- 是否支持 Shape Export / Image Import；
- 当前部署的传输类型和本地文件能力；
- 评论/评论线程读取或写入能力（若不存在，标记 unavailable）。

能力探测结果必须带 Penpot MCP 版本/探测时间。功能不可用时返回 `CAPABILITY_UNAVAILABLE`，不允许伪造成功。

## 5. Gateway 内部模块

| 模块 | 责任 |
|---|---|
| Connection Manager | 远程/本地 MCP Client、凭证、Session 选择、断线检测 |
| Capability Registry | 当前可用工具/API 和版本能力快照 |
| Penpot Inspector | 读取文件、Page、Layer、组件、Token、样式和布局结构 |
| Design Mapper | Engine Screen/Component/Token 与 Penpot Page/Node 映射 |
| Operation Planner | 将高层设计命令转成受限、可验证操作 |
| ChangeSet Manager | diff、审批、执行状态、幂等和审计 |
| Executor | 通过官方 MCP 运行受控操作模板 |
| Verifier | 读回文件状态，比较预期结果和实际结果 |
| Review Adapter | Review Issue、Penpot URL、Page/Node Anchor；评论能力按需扩展 |
| Asset Bridge | 在允许的传输模式中导入/导出授权资产 |

## 6. 读写能力

### 6.1 Read Path（P0）

1. 列出当前连接 Session。
2. 读取目标文件概览和 Page 列表。
3. 读取指定 Page 的节点树、组件、样式和 Tokens。
4. 导出 Page/Shape 预览用于对照。
5. 将 Penpot 引用和快照摘要保存到 Engine Project Link。

### 6.2 Write Path（P1）

支持的初始操作类别：

- `create_page` / `rename_page`（不覆盖已有页面）；
- `create_group` / `create_shape` / `create_text` / `create_image`；
- `set_geometry` / `set_style` / `set_text`；
- `create_component` / `create_variant`（能力支持时）；
- `create_token` / `apply_token`（能力支持时）；
- `create_prototype_link`（能力支持时）。

实际支持范围由 Capability Registry 决定。每个 Operation 都有强类型输入、目标节点、预期前置状态和可验证后置状态。Agent 不提交任意 JavaScript 字符串。

### 6.3 Verify Path（P1）

写入后重新读取目标文件/页面/节点：
- 检查创建节点是否存在；
- 检查名称、尺寸、位置、文字、填充等关键属性；
- 检查组件/Token 关联；
- 导出新预览图；
- 返回逐项 verified / failed / unknown。

不能因为官方 MCP 返回工具调用成功，就将设计验收标记为通过。

## 7. ChangeSet 安全模型

### 7.1 状态机

`draft → validated → awaiting_approval → approved → applying → partially_applied | applied → verified`。

失败分支：`rejected | blocked | failed | needs_reconciliation | cancelled`。

### 7.2 ChangeSet 必须包含

- project_id / penpot_link_id / session_ref / file_ref / page_ref；
- 基于当前文件读取结果产生的 `base_snapshot_hash`；
- operations[]，每个操作带 operation_id、target_ref、payload、risk、precondition、expected_result；
- impact_summary、affected_nodes、deletion_count、overwrite_count；
- approval_required、approved_by、approved_at；
- execution log、result、verification report。

### 7.3 强制规则

- 任何写入先 Inspect，再 Plan，再 Approval，再 Apply，再 Verify。
- 默认只创建新页面/新组件；修改现有内容必须说明影响范围。
- 删除、覆盖、批量改名、全局 Token 替换必须显式二次确认。
- ChangeSet 基于旧快照时不得执行；提示重新 Inspect/Rebase。
- 断线后不自动重复非幂等命令；标记 `needs_reconciliation` 并先读回实际状态。
- 优先按小批次执行；每批次写入后记录操作日志。
- 可以回滚时通过反向操作或恢复快照；不支持回滚的操作需事前标明。

## 8. 双向协作与 Review Loop

### 8.1 Penpot → Agent

MVP 不假设 Penpot MCP 已有通用评论 CRUD。先支持稳定的 Review Issue 模型：用户在工作台选择 Page/Node 并写意见，系统存储 Penpot 文件 URL、Page/Node Ref、截图和上下文。之后 Agent 读取 Issue 并生成修改 ChangeSet。

### 8.2 Penpot 原生评论

作为可选增强：启动时探测官方 MCP/Plugin API 是否能读取评论线程、锚点和状态。只有实际验证可用后才启用双向同步。若原生评论不可用，再评估自建轻量 Penpot Companion Plugin；不能将未验证 API 写成既定能力。

### 8.3 修改归因

Review Issue 至少记录：原始意见、Agent 解释、验收标准、引用节点、ChangeSet ID、变更前后截图、验证结果、用户是否确认。

## 9. Design Mapping

Engine 与 Penpot 之间使用引用映射表，而不是拷贝整份设计数据：

- `project_id ↔ penpot_file_ref`
- `screen_id ↔ penpot_page_ref`
- `component_pattern_id ↔ penpot_component_ref`（可选，多对多）
- `design_token_id ↔ penpot_token_ref`（能力支持时）
- `review_issue_id ↔ penpot_page_ref + node_ref + viewport_hint`

当 Penpot 节点重命名或删除时，映射应标记 stale，不得自动指向相似节点。

## 10. 对外 Gateway MCP Tools

- `dp_list_sessions`
- `dp_select_session`
- `dp_get_capabilities`
- `dp_inspect_file`
- `dp_inspect_page`
- `dp_get_design_system`
- `dp_export_preview`
- `dp_create_changeset`
- `dp_get_changeset`
- `dp_approve_changeset`（用户交互/本地审批服务确认）
- `dp_apply_changeset`
- `dp_verify_changeset`
- `dp_get_review_context`

不暴露 `dp_execute_arbitrary_code`。写入只接受 schema 化的 Operation，不接受 Agent 传入任意代码。

## 11. Penpot Integration 验收

1. 能识别并列出当前官方 MCP Session，并要求显式选择目标会话。
2. 能只读检查文件、Page、Layer、组件和 Token（以实际能力为准）。
3. Gateway 不向 Agent 暴露任意 `execute_code`。
4. 未审批 ChangeSet 无法写入。
5. 写入后必须读回验证，提供差异结果。
6. 断线/部分成功可检测，不会误报完整成功。
7. 远程模式和本地模式的文件导入/导出能力差异有明确提示。
8. 评论能力不存在时使用 Review Issue 降级方案。

## 12. 上游参考

- [Penpot MCP 官方 Help](https://help.penpot.app/mcp/)
- [Penpot 主仓库 MCP 实现](https://github.com/penpot/penpot/tree/develop/mcp)
- [Penpot Plugin API](https://doc.plugins.penpot.app/)

Penpot 已在 2026-02 将旧独立 `penpot/penpot-mcp` 仓库内容整合进主仓库；实现应跟随主仓库，不以归档仓库作为长期依赖。
