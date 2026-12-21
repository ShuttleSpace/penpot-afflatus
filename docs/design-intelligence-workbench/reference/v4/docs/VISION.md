# VISION — Design Intelligence Workbench

## 1. 一句话愿景

让个人开发者能够从真实 App 设计案例中学习成熟的设计语言和交互模式，借助 Agent 完成有证据的设计决策，在 Penpot 中产出可编辑设计稿，并将定稿可靠交付给 Coding Agent。

## 2. 产品定位

Design Intelligence 是一个 **Desktop-first、Local-first 的 AI 产品设计工作台**，不是截图爬虫、不是 Mobbin 替代品、不是 Figma/Penpot 替代品，也不是通用 Agent 平台。

用户实际使用一个 Workbench。底层只有一个核心业务引擎；Penpot 和现有 Agent 是两类外部集成。代码仓库可保留三个开发域，但产品不表现为三个独立应用。

## 3. 用户的核心问题

- AI UI 容易缺少真实产品参照，产生模板化的“AI 味”。
- 设计案例分散在 App 截图、流程录屏、组件库、设计规范和社区文件中。
- 单张截图无法说明完整流程、状态变化和动画行为。
- Agent 容易把不同产品的视觉语言随意拼接，缺少证据、适用条件和决策记录。
- 最终设计稿必须可编辑、可评审、可持续修改，不应停留在生成图片。
- Coding Agent 需要明确的 Token、组件、状态、交互、动效和资源交接，而不只是几张截图。

## 4. 产品形态

一个桌面 Workbench，包含：

1. **Projects**：设计项目、Brief、阶段和任务状态。
2. **Reference Library**：App、Screen、Flow、Component Pattern、Style、Motion 案例库。
3. **Import & Analysis**：图片、录屏、文件夹、ZIP、结构化 Bundle 的导入与识别。
4. **Research Board**：参考集、同类比较、证据、反例、设计发现和风格方向。
5. **Design Project Workspace**：Design Direction、Token、Screen Spec、Penpot 关联和 Review。
6. **Handoff**：导出定稿设计规范和可实现资源。
7. **Connections**：来源、Penpot 和 Agent Host 的连接与权限。

Penpot 继续负责专业画布和原型编辑；Codex/Cursor/Claude Code 继续负责模型推理和任务执行。

## 5. 原则

1. Research before design：重要设计任务先研究再创作。
2. Evidence over vibes：重大建议必须关联需求、真实参考或平台规范。
3. One primary direction：一个主视觉方向，其他案例只借鉴明确局部。
4. Editable by default：Penpot 原生图层、组件和原型优先。
5. Human-in-the-loop：设计方向、Penpot 写入和定稿均保留人工检查点。
6. Local-first：自有资料和项目记录默认本地保存，不要求云账户。
7. Rights-aware：来源授权是数据模型和执行策略，不是备注字段。
8. Host-neutral：不绑定单一模型和 Agent Host。
9. Platform-aware：尊重 iOS、Android、Web、HarmonyOS 等平台交互惯例。
10. Useful restraint：先保证信息层级、可读性和任务效率，不为装饰而装饰。
11. Replaceable adapters：视觉模型、OCR、向量模型、来源和设计工具均可替换。

## 6. 目标用户与核心任务

主要用户是个人开发者/独立产品实践者，已有 Coding Agent，希望把成熟 App 的设计研究融入自己的开发流程。

典型任务：
- 为一个新 App 研究首页、详情、数据图表、Onboarding 和关键用户流程。
- 导入截图，识别页面结构并搜索相似布局或组件。
- 横向比较同类产品中的组件模式和交互差异。
- 从证据中形成设计方向、Token 和页面规范。
- 通过 Agent 在 Penpot 创建可编辑原型，人工评论后迭代。
- 将定稿交给 Coding Agent 实现。

## 7. MVP 范围

- 单用户本地工作台和项目管理。
- 自有/明确授权素材导入、去重、缩略图和元数据分析。
- App / Screen / Flow / Region / Pattern / Style / Evidence 数据模型。
- 全文检索、结构化过滤和来源追踪。
- Agent 可调用的 Engine MCP 和基础 Research Skills。
- Penpot 官方 MCP 连接、只读 Inspect、基本 ChangeSet 写入和验证。
- Review Issue 与修改历史。
- Design Handoff 导出。

## 8. 非目标

- 不复制受限素材库、不做未授权爬虫或付费内容镜像。
- 不开发设计画布和通用 Agent Runtime。
- 不做多人协作、云同步、多租户或计费。
- 不承诺从一张图完整还原代码或精确动画参数。
- 不强制下载大型模型，也不强制使用付费 API。
- 不将 GPUI 的 WASM 展示能力等同于完整 Web/PWA 产品。

## 9. 成功标准

一个设计任务能够形成完整闭环：
- 找到来源清楚、与需求相关的参考案例。
- 主要设计决策有证据及适用条件。
- Penpot 输出大部分为可编辑原生元素。
- 人工意见能转成可追踪修改任务。
- 新 Agent 会话可以读取 Handoff 并开始编码，无需重新猜页面结构。

**北极星指标：** 从需求输入到人工批准的可编辑 Penpot 定稿，所需的返工轮数和人工操作量。
