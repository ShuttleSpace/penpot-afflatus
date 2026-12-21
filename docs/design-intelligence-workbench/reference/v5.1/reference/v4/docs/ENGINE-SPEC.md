# ENGINE SPEC — Design Intelligence Engine

## 1. 定位

Engine 是独立的设计资料处理和知识检索引擎。其核心不是“爬图”，而是把**有权使用的素材**规范化成可检索、可比较、可追溯的设计知识。

## 2. Engine 子模块

| 子模块 | 职责 | 输入 | 输出 |
|---|---|---|---|
| Source Registry | 来源登记、连接状态、许可和能力声明 | 来源配置/条款审核 | Source、SourcePolicy |
| Source Connector | 官方 API/MCP 的按需检索 | Search Query | 临时 Source Result |
| Import Gateway | 手动导入、目录/ZIP/Manifest 解析 | 文件/manifest | ImportBatch |
| Asset Store | 二进制安全存储、去重、派生物管理 | 合规文件 | Asset/Derivative |
| Media Processor | 元数据、缩略图、感知哈希、视频拆帧 | Asset | Media Metadata |
| Screenshot Analyzer | OCR、区域分割、页面结构识别 | Screenshot | Screen Observation |
| Semantic Enricher | App/Screen 类型、组件角色、风格和布局语义 | 预处理图像/视频帧 | Structured Observation |
| Knowledge Normalizer | 将不同来源格式映射为内部模型 | JSON/CSV/AI 结果 | App/Screen/Flow/... |
| Indexer | FTS、过滤索引、可选 Embedding | 知识实体 | Search Index |
| Retrieval | 混合搜索、相似案例、比较结果 | Search Query | Ranked Result + Evidence |
| Research Data Service | 为 Agent 产生证据包和 Query Plan | Brief/Query | Research Evidence Set |

模块依赖方向：`domain → application ports → adapters`。Source Connector 不得依赖 UI；视觉模型不直接写数据库；所有结果先经过 Schema Validation 和 Provenance Validation。

## 3. 数据进入渠道

### 3.1 支持的导入类型

| 类型 | MVP | 后续 | 说明 |
|---|---|---|---|
| PNG/JPEG/WebP | P0 | — | 单图或批量图片 |
| 目录导入 | P0 | — | 用户明确选择目录，不递归越权 |
| ZIP Bundle | P0 | — | 安全解压、路径校验、文件数量/尺寸限制 |
| JSON Manifest | P0 | — | `di-bundle/v1` 标准格式 |
| CSV Metadata | P1 | — | App/Screen 元数据导入，不含站点私有二进制 |
| MP4/MOV | P1 | — | 录屏拆帧、场景识别；用户有权导入 |
| Penpot Export | P1 | — | 导出预览/资产，不导入或修改原文件 |
| Official API/MCP | P1 | — | 只按源政策允许的方式即时查询 |
| Arbitrary Website URL | 不支持 | 不作为通用爬虫 | 可保存引用链接；是否抓取由明确授权的 Connector 决定 |

### 3.2 标准 Import Manifest

`di-bundle/v1` 至少含：`manifest_version`、`bundle_id`、`created_at`、`rights_declaration`、`source`、`apps[]`、`screens[]`、`flows[]`、`assets[]`。每个 Asset 需要相对路径、MIME、SHA-256（若导入前已知）、角色和来源信息。未知许可进入隔离区，不进入 OCR 持久化、缩略图缓存、Embedding、FTS/向量索引或导出。每个 Bundle 的粗粒度 `rights_declaration` 必须结合 `source_policy` 操作权限检查。

### 3.3 数据来源 Adapter

每个 Adapter 声明 `capabilities` 和 `policy`：

- `search_apps/screens/flows/styles/elements/motions`
- `can_display`
- `can_analyze_transiently`
- `can_store_metadata`
- `can_persist_binary`
- `can_cache`
- `can_index_text`
- `can_store_derived_summary`
- `can_embed`
- `can_export`
- `requires_attribution`
- `retention_ttl`

所有布尔许可默认 `false`。未明确允许不等于允许。官方 MCP 返回可访问内容不代表可持久化。Connector 不实现登录绕过、批量爬取、验证码处理或限速规避。

## 4. 导入流水线

```mermaid
flowchart TD
  A[User File / Manifest / Authorized Connector] --> B[Staging]
  B --> C[File Validation]
  C --> D{Rights Check}
  D -->|Unknown / Denied| Q[Quarantine / Reference Only]
  D -->|Allowed| E[Hash + Deduplicate]
  E --> F[Metadata + Thumbnail]
  F --> G[OCR / Basic CV]
  G --> H[Analysis Task]
  H --> I[Agent Vision or Local Model]
  I --> J[Schema + Evidence Validation]
  J --> K[Human Verify if Needed]
  K --> L[Normalize + Index]
  L --> M[Searchable Knowledge]
```

### 4.1 Job 状态

`queued → validating → policy_check → processing → analysis_pending → normalizing → indexing → succeeded`。

异常状态：`quarantined | failed | cancelled | needs_review`。阶段结果必须持久化；任务重试从最后一个安全检查点继续。文件重复时复用已存在 Asset，不重复复制。

### 4.2 文件安全

- 文件名、MIME、实际文件头、图像解码结果交叉验证。
- SVG 默认作为不可信矢量文件隔离或栅格化预览，不直接执行脚本。
- 解压限制路径穿越、符号链接、文件数量、总字节和压缩比。
- 限制像素、视频时长、帧率和批次大小，防止资源耗尽。
- 原始文件不可变；所有生成内容写入受控 derivatives 目录。

## 5. 截图识别与分析

### 5.1 分析分层

**Level 0 — Deterministic Metadata（P0）**
- 文件尺寸、方向、比例、MIME、颜色空间、EXIF（隐私字段默认剥离）。
- SHA-256 与 perceptual hash 去重。
- 缩略图与适配尺寸预览。

**Level 1 — OCR / Geometry（P1）**
- 多语言 OCR：文字、语言、置信度、bounding box。
- 页面边界、设备截图黑边/圆角识别（无法确定时标记 unknown）。
- 主要视觉区域候选、区域层级、间距和对齐线索。
- 调色板估计、主色/中性色分布；不能仅凭像素推断真实 Token 名称。

**Level 2 — Semantic UI Understanding（P1）**
- 页面类型：Onboarding、Home、Dashboard、List、Detail、Form、Paywall 等。
- 区块语义：Header、Tab Bar、Metric Card、Chart、List Item、CTA、Dialog 等。
- 组件属性：结构、状态、视觉变体、近似尺寸和相对位置。
- 视觉语言：字体层级、色彩关系、圆角、阴影、密度、留白。
- 输出必须有 bounding box、confidence、evidence asset 和 extraction method。

**Level 3 — Flow / Motion Understanding（P2）**
- 视频场景分割、关键帧、屏幕变化时间线。
- 只有录屏明确包含操作/点击标注时，才记录明确触发器；否则只记录“观察到的画面变化”。
- 动画类型、持续时间、easing 等无法精确确认的字段标注为 `estimated` 或 `unknown`。

### 5.2 视觉识别数据结构

区域坐标统一使用原图归一化坐标 `[0,1]`，左上角为原点：

```json
{
  "region_id": "uuid",
  "screen_id": "uuid",
  "type": "text|icon|image|container|control|unknown",
  "semantic_role": "primary_cta",
  "bbox": {"x": 0.08, "y": 0.82, "width": 0.84, "height": 0.08},
  "text": "Continue",
  "style_observation": {"fill": "#...", "radius_px": 12},
  "confidence": 0.87,
  "verification_status": "machine_extracted",
  "evidence_asset_id": "uuid"
}
```

图像模型输出只能写入 Observation 层；由用户确认后才提升为 Verified Knowledge。人工修订不能被后续自动分析覆盖。

### 5.3 模型调用策略

默认不在 Engine 中绑定某个付费视觉模型。

- Engine 执行确定性预处理，并创建 `AnalysisTask`。
- `Agent-delegated` 模式：Agent 读取受控分析资源，使用当前 Host 的多模态能力分析，再提交符合 Schema 的结果。
- `Local-provider` 模式：用户可配置本地视觉模型 Adapter，直接完成同样的任务契约。
- 未来可增加 API Provider，但必须显式配置、显示费用/数据发送目的地并经用户启用。

无论使用哪种 Provider，结果都经过 Schema 校验、来源策略校验、置信度校验和证据关联。模型名称、版本、Prompt/Skill 版本必须记录。

## 6. 规范化知识模型

| 实体 | 核心字段 | 说明 |
|---|---|---|
| App | name, publisher, platform, category, source_ref | 产品容器 |
| Journey/Flow | goal, trigger, completion, ordered_steps | 用户任务过程 |
| Screen | name, type, platform, state, layout_summary | 单个页面/状态 |
| Region | bbox, type, semantic_role, hierarchy | 页面区域 |
| ComponentPattern | anatomy, variants, use_cases, tradeoffs | 跨产品通用抽象 |
| StyleProfile | palette, typography, radius, density, mood | 视觉语言 |
| MotionSpec | trigger, transition, duration, easing, confidence | 动态表现 |
| Evidence | claim, source_ref, locator, confidence, status | 断言依据 |
| Asset | hash, mime, path, policy, lineage | 二进制资源 |
| Observation | raw_model_result, extraction_method, model_version | 机器观察结果 |

组件模式必须使用抽象术语并保留来源证据，不得复制某个产品完整页面作为“通用模式”。

## 7. 检索

### P0
- SQLite FTS5：标题、描述、OCR、标签、研究笔记。
- SQL 过滤：平台、类别、Screen Type、许可状态、是否有 Flow、来源时间。
- 可解释排序：词项相关性、字段权重、人工验证状态、平台匹配。

### P1
- 文本 Embedding 与图像 Embedding Adapter。
- Hybrid Ranker：Text + Visual + Metadata + Evidence Quality。
- 相似截图、相似布局、相似组件搜索。
- 向量索引必须记录模型、维度、版本和 Policy Snapshot。

不以下载量/收入作为某个页面有效性的证明；市场表现只能作为独立背景信号。

## 8. Research Query 输出

每个结果至少包含：`entity_ref`、`source_ref`、`asset_ref`（仅允许时）、`policy_status`、`score_breakdown`、`evidence_refs`、`confidence`、`limitations`。

Research Engine 不替 Agent 做完整产品决策；它提供结构化、可追溯的证据包。设计方向归纳由 Agent 完成，最终决策由用户确认。

## 9. Engine 对外接口

- REST：导入、任务状态、元数据管理、搜索、项目管理、导出。
- Engine MCP：给 Agent 提供窄范围工具，如 `di_search_design`、`di_get_screen`、`di_create_analysis_task`、`di_submit_analysis_result`。
- CLI（可选 P1）：批量校验本地 manifest、检查库状态、备份/恢复；不提供通用站点爬取命令。

## 10. 本地存储建议

```text
$APP_DATA/design-intelligence/
  database/main.sqlite
  assets/original/<sha256-prefix>/<asset-id>.<ext>
  assets/derivatives/<asset-id>/<derivative-type>/...
  imports/staging/<batch-id>/
  exports/<project-id>/<handoff-version>/
  logs/                                # 脱敏
```

数据库只存元数据和相对路径。用户可自定义根目录；路径必须经过 realpath allowlist 校验。

## 11. Engine 验收标准

1. 无 Agent/Penpot 时仍可导入、整理、检索和备份授权素材。
2. 支持图片、目录、ZIP、JSON manifest 导入；重复内容哈希去重。
3. 许可未知的素材进入隔离区，不被 FTS/Embedding/导出流程误用。
4. OCR/视觉分析结果包含区域坐标、置信度、模型/方法和来源证据。
5. 机器观察与人工确认分开保存。
6. 删除原始资产时能够定位和清理/失效全部派生物。
7. 搜索结果可解释、可回溯到来源与原始证据。
8. 无外部 API Key 时，Engine 基础功能正常运行。

## 12. 延后项

- 自动视频流程分析和 Motion Spec：P2。
- 本地多模态模型管理器：P2；仅定义 Provider Port。
- 多库同步和定期刷新：P2；按来源条款逐项启用。
- 复杂视觉重排序：P2；先建立人工标注测试集。
