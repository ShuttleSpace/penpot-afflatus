# Quality Gates — Implementation and Release

## 1. Gate policy

质量门槛不由 Agent 自我打分决定。每一项必须有可检查证据。能自动化的检查放进脚本/CI；需要人工判断的内容使用结构化审查报告。

## 2. Task-level gates

所有 Task 继承以下门槛，并按任务类型应用专项门槛：

| Gate | 要求 | 证据 |
|---|---|---|
| Scope | 仅修改任务范围，未覆盖用户工作 | 文件变更清单、Git diff |
| Architecture | 依赖方向、所有权和接口边界正确 | 依赖检查、ADR/测试 |
| Code | 格式、Lint、类型和错误处理合格 | 命令与原始输出 |
| Contract | DTO、Schema、示例、版本一致 | Schema validation / drift test |
| Security | 权限、来源策略、密钥和副作用安全 | Policy / boundary tests |
| Function | 主流程和失败路径真实工作 | 单元/集成/E2E 测试 |
| UX | 信息层级、状态、文案、交互一致 | UI 测试或 Review Issue |
| Visual | Tokens、组件和既有页面风格一致 | 前后截图 / Penpot 节点证据 |
| Accessibility | 键盘、焦点、对比、文本缩放、语义 | 自动检查 + 人工清单 |
| Docs | 行为变化有同步文档与示例 | 文档路径和 Review |

## 3. Change-type matrix

### Rust/backend

- fmt、Clippy（`-D warnings`）、相关测试。
- 公共 DTO/Schema 变动须跑 Schema 校验、兼容测试和 drift test。
- Storage 变动须跑升级、带存量数据、回滚/恢复或备份演练。
- 授权和来源策略变动须跑 allow/deny、撤销、派生继承和越权测试。
- 异步任务变动须测试超时、取消、重试、崩溃恢复和重复请求。

### Desktop/UI/design

- 对比现有组件和 Tokens；无理由不得新建局部样式系统。
- 核心路径至少覆盖加载、空、成功、失败、禁用、权限不足等适用状态。
- 做截图审查；主要窗口尺寸和主题均需检查。
- 检查键盘焦点、缩放、对比度、触控尺寸和 reduced motion。
- UI 变化不能只用一个 snapshot test 证明行为正确。

### Documentation/spec

- 术语、路径、版本和 ID 统一；不复制已有规范导致双源。
- 所有要求使用 `MUST / MUST NOT / SHOULD / MAY` 或明确中文强度。
- 示例 JSON 应可解析且尽量通过 Schema。
- 声称“已实现/已验证”的内容必须关联测试或真实运行证据。

## 4. Pull Request / Agent handoff gate

提交前必须包含：

1. 目标与改动摘要。
2. 修改文件和范围说明。
3. 运行过的命令及原始结果。
4. 截图或 UI 验收证据（适用时）。
5. 未运行测试、未验证能力和已知风险。
6. 数据/配置迁移和回退路径（适用时）。
7. P0/P1/P2/P3 问题清单。

不接受只有“Done”“Implemented successfully”或“looks good”的汇报。

## 5. Phase gate

- P0/P1 缺陷为零，或存在用户书面批准的临时例外和补救 Task。
- P2 必须有负责阶段和追踪 Task；不得静默遗留。
- 真实集成未执行时保持 `unverified`，不能因为 contract test 通过而提升状态。
- 阶段验收证据需在独立、干净的 Agent 会话中可理解；不能依赖原 Agent 未记录的上下文。
