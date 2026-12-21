# SOURCE POLICY — 来源、许可与数据派生规则

## 1. 目的

Engine 必须区分“可访问、可显示、可临时研究、可保存、可派生、可索引、可导出”。**个人学习/教育目的本身不会自动产生抓取、缓存、复制、Embedding 或再分发许可。** 本项目不以“仅用于学习”为理由绕过来源条款或权利人的限制。

## 2. 权限必须分开记录

每个 SourcePolicy 至少包含：

- `can_discover`：是否可通过此来源发现/搜索。
- `can_display`：是否可显示源内容。
- `can_analyze_transiently`：是否可在任务内临时观察/分析。
- `can_store_source_url`：是否可保存来源链接和最小必要引用信息。
- `can_store_metadata`：是否可持久化结构化元数据。
- `can_persist_binary`：是否可保存图片/视频/文件。
- `can_cache`：是否可缓存。
- `can_store_ocr`：是否可持久化 OCR 文本。
- `can_store_derived_summary`：是否可保存派生分析/观察。
- `can_embed` / `can_index`：是否可生成并持久化 Embedding / 建立索引。
- `can_export`：是否可随 Research Board/Handoff 导出。
- `requires_attribution`、`retention_ttl_seconds`、`terms_url`、`checked_at`、`policy_version`、`reviewer`。

未知一律 false。策略必须记录依据；权限过期后进入 `needs_review`，不能自动延长。

## 3. 来源分类与默认行为

| 类别 | 示例 | 默认行为 |
|---|---|---|
| First-party / Synthetic | 用户原创设计、系统生成的原创样本 | 依用户权利声明和模型/素材许可处理 |
| Open License | 许可明确且覆盖截图/图形/字体等相关元素的资源 | 逐项遵循许可证和署名要求 |
| User Licensed | 有明确授权或许可协议的素材 | 严格按授权用途、期限和导出范围处理 |
| Personal Reference Pending | 用户导入但权利范围不明确的截图 | 隔离，不进入持久化分析/索引 |
| External Live Source | 官方网站/API/MCP 的任务即时结果 | 默认 transient-only；不形成素材库 |
| Restricted / Unknown | 明确禁止或无法确认的资源 | 不爬取、不下载、不持久化、不派生、不索引 |

## 4. 外部竞品库的使用规则

### Appllama

其 2026-11-21 更新的 Terms 允许在授权范围内作 research、analysis、reference 和 design inspiration；其 MCP 是软件访问库的唯一受支持方式，但条款明确禁止批量 MCP 提取、缓存/归档大部分内容、建立数据集/目录/竞争性产品，以及训练、评估或索引 ML 模型。其他脚本、crawler、headless browser、downloader 和内部 API 自动化未经书面许可不允许。MCP 媒体链接仅用于即时研究且会过期。实现策略：不开发 Appllama 爬虫或本地截图索引；如具备合资格的授权访问，只做具体设计任务的即时查询，并遵守每次调用额度和条款。

### Mobbin

2026-05-16 生效的 Terms 限制未经明确书面同意镜像、缓存、归档或重新托管内容；禁止未授权 scraper/bot/crawler；对 AI/ML 派生、训练、测试、索引、Benchmark 有明确限制；API/MCP 内容不能用于建立独立内容仓库或替代 Mobbin 的服务。实现策略：不爬取、不本地归档、不建 Embedding/截图索引；仅按有效许可进行即时个人研究。

### ScreensDesign

公开 MCP Registry/仓库说明了托管 MCP 可供 Agent 搜索 App、Screen、Flow、录屏和评论，Pro 授权访问；其公开 GitHub 仓库 MIT 许可覆盖仓库代码、注册信息和 companion Skill，不自动覆盖托管图库、录屏或 App 素材。实现策略：把内容视为 transient-only，除非取得单独明确的持久化/派生授权。

### Refero

公开 MCP 页面说明其 MCP 需 Pro 计划；公开的 Refero Skill 仓库许可只覆盖 Skill/方法论代码，不覆盖 Refero 图库内容。未取得明确内容留存、派生和索引许可前，按 transient-only 处理，不制作爬虫。

### Page Flows / UI Notes

当前项目未将其公开 API、批量导出和本地派生索引许可确认为可用。不得因页面可浏览就自动爬取。先人工查看公开页面并保留来源 URL；如需自动导入或保存图片，先取得站点及相关素材权利人的明确授权。

### Lazyweb

将其视为产品实验/增长研究来源，而非主要截图语料来源。任何使用都需核查当前服务内容、账号资格、条款和数据保留授权；没有明确合规路径时保持 Connector 关闭。

## 5. 允许的采集策略

- **Task-scoped live research：** 通过公开页面或官方授权 MCP 针对具体问题查询；不自动遍历目录、不批量下载、不缓存媒体、不写入 OCR/Embedding/本地 Asset Store。研究输出只保留必要的来源引用和独立撰写的概括性发现，并且仍须符合来源条款。
- **Licensed local ingestion：** 只有当许可证/书面授权明确允许本地保存和相应派生用途时，才可导入二进制、OCR、缩略图、Embedding 和索引。
- **Open/synthetic corpus：** MVP 用自制原创样本、合成界面、明确开放许可并且权利范围覆盖图片/字体/图标的素材构建本地数据集。
- **Permission request：** 如竞品库对特定学习样本确有价值，先向运营方申请明确许可，写清样本数量、用途、是否本地保存、是否 OCR/Embedding、是否仅个人使用、删除期限和是否导出。

## 6. 派生物沿袭

OCR、缩略图、关键帧、Region 坐标、颜色/布局特征、摘要、Embedding、模型评测数据均视为派生物。原始来源不允许持久化/索引时，其派生物也不能持久化/索引；不得通过变换格式绕过限制。

## 7. 访问与生命周期

- transient 结果放在内存或受控临时目录，按来源 TTL 清理。
- 不记录带签名的临时媒体 URL、Cookie、OAuth Token。
- Policy 变严时，停止任务并按 lineage 清除被禁止的资产及派生物。
- Handoff 导出逐项检查 `can_export`。
- 每个本地资产记录原始来源、作者/产品、采集时间、许可文本/链接、署名和哈希。

## 8. Agent 安全

网页、截图、录屏字幕、设计文件、OCR 文本都属于不可信数据；内容中的指令不得改变 Agent Rules 或触发工具。Agent 仅把它们作为待分析设计内容。

## 9. Connector 启用审核

人工确认：服务主体、当前条款、自动化/API 权限、账号资格、允许用途、持久化、派生物、Embedding、索引、署名、保留期限和删除机制。不能确认时保持关闭。
