# PRD — Design Intelligence Workbench MVP

## 1. TL;DR

开发一个单用户、Desktop-first、Local-first 的设计研究工作台。用户通过一个桌面应用管理项目、导入并检索真实 App 参考；Agent 通过 MCP 调用同一套 Engine 能力；Penpot 承担实际设计创作；最终交付完整 Design Handoff。

## 2. 产品边界

- **一个用户产品：** Design Intelligence Workbench。
- **一个业务核心：** Design Intelligence Core，由 Rust Engine 承载。
- **两个外部连接方向：** Penpot Integration 和 Agent Kit。
- **不做：** 自研画布、自研通用 Agent Runtime、商业素材库、通用爬虫。

## 3. 用户目标

1. 快速导入和整理自有/开放/获准保存的设计参考。
2. 理解截图中的页面结构、组件、视觉语言和交互证据。
3. 检索同类 App、页面、流程和组件模式。
4. 将参考整理为 Research Board 并锁定设计方向。
5. 让 Agent 在 Penpot 中创建可编辑页面和组件。
6. 在 Penpot 上点评，Agent 根据反馈安全迭代。
7. 将定稿材料交给 Coding Agent。

## 4. Workbench 信息架构

| 主导航 | 页面 | 单一职责 |
|---|---|---|
| Home | Projects Overview | 当前项目、最近活动、待审批和任务状态 |
| Library | Reference Library | App、Screen、Flow、Pattern、Style 和 Asset 浏览检索 |
| Import | Import & Analysis | 导入任务、识别状态、异常和人工确认 |
| Research | Research Board | 参考集合、比较、证据、发现、反例和方向选择 |
| Project | Design Workspace | Brief、Direction、Token、Screen Specs、Penpot 链接 |
| Review | Review & Iterations | Issue、ChangeSet、前后对比、验证和审批 |
| Handoff | Handoff Center | 定稿版本、规范、资源、交付包和状态 |
| Settings | Connections & Policies | 来源策略、Penpot、Agent Host、模型 Provider、存储位置 |

## 5. 核心流程

### Flow A — 从需求到 Penpot 定稿

1. 创建项目并输入需求。
2. Agent 生成 Brief，用户确认目标、平台和核心任务。
3. Engine 根据 Brief 检索本地库和获准即时调用的来源。
4. Agent 比较案例并建立 Research Board。
5. 输出 Design Direction、Reference Lock、Design Decisions 和 Token 初稿。
6. 用户确认方向。
7. Agent 连接 Penpot，读取文件结构和现有设计系统。
8. Agent 生成 ChangeSet；Workbench 显示操作摘要、影响范围和风险。
9. 用户批准后执行；Gateway 读回验证。
10. 用户创建 Review Issue；Agent 修订并再次验证。
11. 用户批准定稿，生成 Handoff。

### Flow B — 导入参考

选择文件/目录/ZIP/Bundle → 校验文件 → 选择来源与许可 → 去重 → 生成预览/元数据 → 可选 OCR/视觉分析 → 人工确认 → 建立索引。

### Flow C — 截图反向检索

拖入截图 → 识别页面类型和 Region → 展示置信度 → 搜索允许索引的相似案例 → 显示共同点/差异点/证据 → 加入 Research Board。

## 6. 功能需求

优先级：P0 必须；P1 增强；P2 后续。

### F-01 项目管理（P0）
- 创建、重命名、归档、恢复项目。
- 保存 Brief、Research Run、Decision、Penpot Link、Review、Handoff。
- 状态可恢复，重启不丢失。

### F-02 素材导入（P0）
- PNG/JPG/JPEG/WebP、目录、ZIP、JSON Bundle。
- 记录哈希、MIME、尺寸、大小、来源、许可和导入时间。
- 去重、路径安全、文件类型校验、失败恢复。
- 未知许可素材隔离，不进入索引。

### F-03 参考库浏览（P0）
- Grid/List、分页或虚拟化、筛选、标签、收藏、详情。
- App → Flow → Screen → Region/Pattern 关联浏览。
- 显示来源、采集时间、许可和证据状态。

### F-04 Screenshot 基础分析（P0/P1）
- P0：元数据、尺寸、色彩摘要、缩略图、哈希去重。
- P1：OCR、区域框、页面类型、组件候选、视觉风格观察。
- 每项机器观察都有置信度、提取方式和来源；人工确认不可被模型覆盖。

### F-05 搜索（P0）
- SQLite FTS5 全文搜索和结构化过滤。
- 过滤平台、类别、Screen Type、Flow、许可、来源、人工验证状态。
- P1 增加文本/图片 Embedding 和可解释混合排序。

### F-06 Research Board（P0）
- 收藏参考、分组、比较、批注和引用证据。
- 输出共性、差异、适用场景、反例和未知项。
- 设计方向必须关联需求和 Evidence。

### F-07 Penpot Integration（P0/P1）
- 发现 Session、读取文件/Page/Node、导出预览。
- 创建受控 ChangeSet；批准后执行。
- 写入后读取实际结构验证。
- 原生评论同步按能力探测；先保证 Review Issue 降级方案。

### F-08 Agent Kit（P0）
- Engine MCP 工具、Penpot Gateway MCP 工具。
- Host-neutral Skills / Rules / Workflow。
- 不自建模型运行时；不把业务逻辑仅写在 Prompt 中。

### F-09 Review Loop（P0）
- Review Issue 记录页面/节点定位、截图、原始反馈、Agent 解释、验收条件、ChangeSet 和验证结果。
- 支持待处理、处理中、已验证、已接受、已拒绝状态。

### F-10 Handoff（P0）
- 导出 Brief、Reference Lock、Direction、Token、组件、Screen Spec、Interaction Map、Motion Spec、截图和 Penpot 链接。
- 显示交付版本、生成时间和来源清单。

### F-11 Flow / Motion Analysis（P2）
- 视频场景分割、关键帧和页面状态变化。
- 精确参数不可观察时标记 estimated/unknown。

## 7. 非功能需求

- 默认本地运行，Rust Engine Service 仅绑定 loopback。
- UI 不直接打开 DB；所有数据访问经 Rust Engine Application/API。
- 无 Agent/Penpot 时，Library / Import / Search 仍可用。
- 任务有 queued/running/succeeded/failed/cancelled 状态和恢复点。
- 数据库/资产可备份恢复；项目可 JSON 导出。
- 不上传用户资产和遥测，除非用户主动启用外部服务并授权。
- 大型参考网格必须虚拟化；图片采用缩略图/原图分层加载。
- 支持键盘操作和基本无障碍。

## 8. 技术体验验收

- 桌面 UI 在目标 macOS 环境完成安装、启动、退出和升级测试。
- 1000 张测试截图的虚拟化浏览、筛选和选择无明显卡顿（具体基准在 Spike 阶段测量并固化）。
- 拖拽导入、文件选择、剪贴板/路径权限有明确状态。
- Engine Service 崩溃或退出时 UI 可提示并重新连接，不丢失已提交数据。
- 关闭 App 时Engine 子进程可优雅退出；崩溃时可检测孤儿进程。

## 9. MVP Definition of Done

1. 一个桌面 Workbench 可管理项目、资料和研究结果。
2. 至少 50 个自有/授权测试资产能够导入、去重、浏览和全文搜索。
3. 分析结果可修订并保留机器/人工来源。
4. Agent 可以通过 MCP 检索参考并产生带 Evidence 的研究报告。
5. 可连接 Penpot Sandbox，Inspect、创建基础页面和元素、读回验证。
6. Review Issue 可驱动一次安全迭代。
7. Handoff 可以由全新 Coding Agent 会话独立理解。
8. 所有来源许可、路径安全、审批、断线恢复测试通过。
