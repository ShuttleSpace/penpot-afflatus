# AGENT KIT — Rust MCP、Skills、Rules 与工作流

## 1. 定位

Agent Integration 是 Workbench 的能力包，不是独立 Agent 产品或常驻 Agent Runtime。模型推理、对话和 Harness 由用户已有 Agent Host 提供；本项目提供 Rust MCP 工具、Skills、Rules 和可以持久化恢复的工作流状态。

## 2. 包含内容

- **Engine MCP Server：** 使用官方 Rust SDK `rmcp`；调用 Rust Application Facade，不直接 SQL。
- **Penpot Gateway MCP：** 使用 `rmcp` Client 连接官方 Penpot MCP；执行受控 ChangeSet。
- **Skills：** 需求拆解、研究、参考分析、设计方向、Penpot 生成、Review、Handoff。
- **Rules：** Anti-AI Design、Source Policy、Evidence、Penpot Write Safety。
- **Workflows：** 阶段流程、检查点、输入输出契约。
- **Host Configs：** 按目标 Agent Host 提供 MCP 配置样例。

## 3. 工具分工

| 能力 | 运行者 | 工具 |
|---|---|---|
| 推理、决策、任务拆分 | 现有 Agent Host | Host 自带模型与 Harness |
| 检索参考、读取项目 | Rust Engine | Engine MCP → Application Use Cases |
| 生成/提交分析任务 | Agent + Engine | AnalysisTask / Observation Schema |
| 设计方向与比较 | Agent | Skills + Evidence Context |
| 读取/写入 Penpot | Penpot Gateway | typed ChangeSet / Verify |
| 持久化项目阶段 | Rust Engine | Workflow Checkpoint API |
| UI 显示和人工操作 | Workbench | Rust Application Facade / Engine REST + SSE |

## 4. 标准工作流

`Intake → Research → Direction Review → Penpot Inspect → Design Plan → User Approval → Apply → Verify → Review → Handoff`。

所有阶段必须产出可持久化工件：Brief、Evidence Set、Research Report、Reference Lock、Design Direction、ChangeSet、Review Issue 或 Handoff。不得把关键项目事实只留在对话历史。

## 5. 工具权限

- R0：Search / Read / Inspect。
- R1：创建分析任务、保存草稿、提交 Observation（Schema 校验）。
- W1：更新项目元数据、Decision、Reference Lock（审计）。
- W2：Penpot 新建页面/元素（ChangeSet + 用户审批）。
- W3：修改现有节点、组件、Token（影响摘要 + 用户审批）。
- W4：删除、覆盖、批量替换（默认禁用，二次确认）。

Agent 不得任意访问文件系统、SQL、Shell 或原始 Penpot `execute_code`。Engine MCP 不提供 `di_scrape_site`、`di_bulk_download` 或访问控制绕过工具。

## 6. Skills 清单

```text
agent-kit/skills/
  design-intake/
  design-research/
  reference-analysis/
  screenshot-analysis/
  style-analysis/
  design-direction/
  penpot-authoring/
  design-review/
  design-to-code/
  anti-ai-design/
```

每个 Skill 必须规定用途、输入、前置条件、允许工具、禁止行为、步骤、产物 Schema、失败处理和 DoD。

## 7. Context Builder

Engine 按当前任务返回精简上下文：Brief、阶段、选定参考、Evidence、决策、Direction、Penpot Snapshot、Review Issues、未解决问题。必须带 context_version 和引用 ID。不得向 Agent 一次性暴露整个数据库或所有二进制资产。来源策略必须在 Context Builder 层再次执行。

## 8. 恢复

WorkflowRun/Checkpoint 保存在 Engine。中断后 Agent 先读取最后状态，再判断是继续、重试还是 Reconcile；任何 Penpot 非幂等写入不能盲目重放。

## 9. Host Neutrality

Skills 使用标准 Markdown；MCP Host 配置独立维护。不得把项目业务逻辑写成某个 Host 的私有脚本。至少测试两个 Host 的 MCP 连接，但 MVP 可先以一个 Host 完成完整垂直流程。
