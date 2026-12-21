# Quality System — Codebase and Product

本目录定义跨所有 Agent Host、代码模块、桌面界面、设计产物和文档的统一质量标准。它是 V6 的规范补充，不改变 104 项产品决策和既有架构边界。

## 先读什么

- `AGENT-QUALITY-CONTRACT.md`：所有 Agent 必须遵守的执行约束。
- `PRODUCT-UX-STYLE.md`：Workbench 本身的视觉与交互基线。
- `ANTI-AI-SLOP-DESIGN.md`：设计/界面生成的反模板规则。
- `RUST-ENGINEERING-STYLE.md`：代码库的 Rust 工程规范。
- `QUALITY-GATES.md`：实现、审查、验收的统一质量门槛。
- `VISUAL-REVIEW-CHECKLIST.md`：截图和 UI 审查清单。

## 设计原则

**简洁不是内容少，优雅不是装饰多，统一不是所有页面长得一样。**

每次实现应同时满足：

1. 任务适配：界面、代码和文档服务于明确的真实需求。
2. 证据优先：重要结构和设计决策有需求、数据、参考或平台规范依据。
3. 系统一致：复用已批准的命名、Tokens、组件、状态和代码模式。
4. 克制表达：删掉不提供信息、反馈或识别价值的装饰。
5. 可靠交付：能运行、可验证、可维护；未验证事项如实标记。

## 规则分层

- 根 `AGENTS.md`：短小、始终适用、最高频的项目硬约束。
- `.cursor/rules/`、`.claude/rules/`：按工具支持方式映射相同的规范，不创造不同规则。
- `docs/design-intelligence-workbench/agent-kit/skills/`：按任务调用的流程化技能。
- `docs/design-intelligence-workbench/quality/`：详细规范与验收清单。
- CI / hooks / formatters / linters / schema validators：能自动执行的规则必须自动执行，不能只依赖提示词。

若 Host 对规则发现方式不同，以 Host 文档为准；不要假定某一个 Host 会自动读取另一个 Host 的规则文件。


代码路径约定：Rust 源码和测试直接位于 `penpot-afflatus/` 根目录；产品路径由 `workspace-layout.json` 的相对路径 `project_root: "."` 唯一确定。治理规范保留在 `docs/design-intelligence-workbench/`。
