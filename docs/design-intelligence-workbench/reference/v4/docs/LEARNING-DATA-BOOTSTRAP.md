# LEARNING DATA BOOTSTRAP — 初始学习样本与端到端验证

**目标：** 在不违反竞品网站条款和第三方知识产权的前提下，用小规模样本跑通导入 → 校验 → 分析 → 人工修订 → 检索 → Research Board → Penpot → Handoff。

## 1. 关键结论

“只用于学习”不是自动允许网站爬取、批量保存、OCR、Embedding、建立数据库或再分发的通用例外。本项目不对 Appllama、Mobbin、Refero、ScreensDesign、Page Flows、UI Notes 等商业图库编写通用爬虫，不绕过登录、订阅、限流、robots、年龄/账号门槛或访问控制。

必须分成两条数据通道：

1. **External Live References：** 竞品站点只用于具体设计任务中的即时研究。按其官方界面/获准 MCP 访问，保留最少的可引用来源信息；不默认下载或保存截图、录屏、OCR、Embedding、区域图或其他派生数据。
2. **Local Learning Corpus：** 真正进入 Engine、可长期保存、可 OCR、可 Embedding 和可测试的数据，使用原创/合成素材或明确授权并允许这些操作的开放许可素材。

## 2. 竞品站点的使用矩阵（2026-12-19 核查）

| 来源 | 可用于本轮学习的方式 | 不应默认执行的行为 | 本地持久化策略 |
|---|---|---|---|
| Appllama | 具体研究任务中按其条款使用官方授权 MCP；公开页面只作正常浏览 | 任何 crawler、脚本、headless browser、内部 API、MCP catalogue sweep、缓存/归档/ML 索引 | 不保存其截图、媒体、OCR、Embedding 或数据集；媒体链接只用于即时查看 |
| Mobbin | 只按其当前许可和平台规则做即时参考 | 未授权自动抓取；镜像、缓存、归档；AI/ML 派生、测试、索引；用 MCP 内容建立独立仓库 | 不保存截图/录屏/衍生索引；MCP 不等于离线数据许可 |
| ScreensDesign | 如已获得有效访问许可，通过官方 MCP 查询具体 Screen/Flow | 不把公开 MIT Skill 仓库误当作图库数据许可；不批量下载服务端素材 | 默认 transient-only；先另行确认数据导出和派生许可 |
| Refero | 具体任务中使用被授权的 MCP/页面研究；可学习其开源 Skill 方法论 | 不把 Skill 的 MIT 许可证扩展到图库图片；不批量抓取 | 默认 transient-only，未确认条款前不落图库素材 |
| Page Flows | 人工浏览公开页面，记录来源 URL 和自己观察到的高层流程问题 | 未确认 API/自动化许可前不写爬虫、不批量下载录屏 | 不保存视频/截图；如需保存先获许可 |
| UI Notes | 人工查看公开页面和分类，保留来源链接 | 不假设有公共 API 或批量导出许可 | 不保存截图/派生数据，直到许可明确 |
| Lazyweb | 作为产品实验/增长研究的辅助背景，先核对服务资格和条款 | 不将其当截图图库；不自动采集账户受限内容 | 未确认前不接入本地数据管线 |

此矩阵是工程默认策略，不构成对法律问题的最终判断；网站条款、账号资格和地区规则变化时重新核查。

## 3. 从竞品“学习”但不复制素材的研究方式

针对一个明确任务，例如“健康 App 首页”，进行有限的、人工驱动的比较：

1. 选 2–3 个具体设计问题：信息层级、指标展示、趋势图、测量记录入口。
2. 在公开页面或授权服务内分别查找少量案例，不遍历全站目录。
3. 当场观察并记录：页面目标、内容层级、导航方式、组件角色、空/错/加载状态、可见交互步骤。
4. 记录来源名称、页面/Screen 的 URL 或可访问的引用标识、观察日期和署名要求。
5. 不复制其完整布局/文案，不保存受限媒体，不将原图或派生物纳入本地索引。
6. 把结论写成自己的抽象 Design Pattern，例如“关键指标先于次级统计”“趋势图要显示时间范围和单位”，并注明它是观察/推断而不是行业定律。
7. 将设计方向落实到原创 Penpot 方案；避免重制某一竞品的完整页面。

如站点条款不允许持久化来自该站点的分析集合，则观察笔记也只在当前任务中使用，不写入长期本地研究库。

## 4. 本地首批测试集：建议 24 个原创/开放许可资产

MVP 不需要上千张竞品截图。先构建一个结构覆盖充分的小数据集：

### A. 原创合成截图（12 张）

由项目自己绘制或生成，不复制某一个现有 App 的具体画面：

- 3 张 Dashboard：健康指标、习惯统计、设备状态。
- 2 张 List：记录列表、搜索结果。
- 2 张 Detail：指标详情、测量详情。
- 2 张 Onboarding：欢迎/权限说明。
- 1 张 Empty State。
- 1 张 Error/Retry State。
- 1 张 Bottom Sheet / Form。

每张截图使用原创名称、文案、图标和颜色；不得将品牌 Logo 或未授权字体/插画混进素材。

### B. 原创组件样本（6 个）

使用自制 Penpot 文件或原创 Demo App 生成：Metric Card、Trend Chart、List Row、Tab Bar、Bottom Sheet、Permission Prompt。每个组件包含默认、选中/禁用或空态等必要状态。

### C. 原创流程与录屏（3 条）

- Onboarding → Permission → First Success。
- Dashboard → Add Measurement → Result。
- Settings → Device Pairing → Connected / Failure。

在自制 Demo App 或 Penpot Prototype 中录屏，保存原型节点/操作顺序，供 Flow/Motion Parser 测试。

### D. 开放许可案例（最多 3 个起步）

从明确开放许可的 UI Kit / Design System / 开源应用选取少量页面。逐项确认：仓库许可证、图片/插画、图标、字体、Logo 和第三方依赖是否都允许截图保存与再处理。代码是 MIT/Apache 不代表其中所有图片、商标、字体自动获得相同授权。

建议先把开放许可项作为“加分样本”，不要让它成为 P0 依赖。来源和许可信息不完整时宁可不用。

## 5. 首轮导入 manifest

每个本地测试资产至少保存以下字段：

```json
{
  "manifest_version": "di-bundle/v1",
  "bundle_id": "original-learning-pack-001",
  "created_at": "2026-12-19T00:00:00Z",
  "rights_declaration": "user_created",
  "source": {
    "name": "Design Intelligence Original Sample Pack",
    "source_type": "first_party_synthetic",
    "url": null,
    "license": "project-original",
    "attribution": "Created for this project"
  },
  "source_policy": {
    "can_discover": true,
    "can_display": true,
    "can_analyze_transiently": true,
    "can_store_source_url": true,
    "can_store_metadata": true,
    "can_persist_binary": true,
    "can_cache": true,
    "can_store_ocr": true,
    "can_store_derived_summary": true,
    "can_embed": true,
    "can_index": true,
    "can_export": true,
    "requires_attribution": false,
    "retention_ttl_seconds": 0,
    "policy_status": "allowed",
    "policy_version": "project-original-v1"
  },
  "assets": [{
    "asset_id": "sample-health-dashboard-image-001",
    "path": "assets/sample-health-dashboard.png",
    "mime_type": "image/png",
    "sha256": null,
    "role": "screen_capture",
    "screen_id": "sample-health-dashboard-001"
  }]
}
```

`rights_declaration` 表示来源大类；细粒度操作许可由 `source_policy` 描述。实际 Schema 由 Rust `contracts` 类型生成；仓库中的 `examples/learning-pack-manifest.example.json` 是可校验样例。

## 6. 端到端执行流程

1. **Acquire：** 将原创/获准样本放入 staging；外部竞品参考另走 Live Reference，不进入 Import。
2. **Validate：** 检查文件签名、MIME、尺寸、路径、哈希和 SourcePolicy。
3. **Normalize：** 生成缩略图、统一方向/色彩元数据；保留原始文件。
4. **Analyze：** 执行 OCR、页面分类、Region 候选和颜色/布局观察；每条 Observation 保存模型版本、置信度和证据位置。
5. **Human Review：** 人工修正 OCR 和页面类型；人工字段与模型字段分开保存。
6. **Index：** 只对明确允许的本地资产写入 FTS5；Embedding 是后续阶段且需许可。
7. **Research：** Agent 检索本地授权样本；外部 Live Reference 仅以当前任务上下文参与，不复制媒体。
8. **Penpot：** 使用原创 Research Direction 生成页面，执行 Inspect → Plan → Approve → Apply → Verify。
9. **Handoff：** 导出原创/获准资源、Token、组件、页面规范和证据来源；再次检查 `can_export`。

## 7. 对竞品方申请研究许可的模板要点

如果未来希望从某一网站获得本地测试样本，先联系运营方并明确询问：

- 是否允许个人教育/非商业学习用途的自动化访问？
- 是否允许下载固定数量的截图/录屏？数量和速率上限是多少？
- 是否允许本地保存、缩略图、OCR、标签和结构化分析？
- 是否允许生成并持久化 Embedding / 建立私有索引？
- 是否允许用于模型评测或只允许人工观察？
- 是否允许将截图/分析结果导出到 Penpot 或 Handoff？
- 署名、保留期限、访问撤销和删除要求是什么？

获得明确书面答复前，不把该来源的持久化能力打开。

## 8. 首轮成功标准

- 24 个原创/许可资产可以导入并通过来源策略检查。
- 至少覆盖 8 类页面/状态和 6 种组件。
- OCR 结果能够人工复核并保留模型/人工版本。
- FTS5 可以根据文字、App 类别、Screen Type 和标签查找资产。
- Agent 能将检索结果组织成引用清楚的 Research Board。
- Penpot 创建一个原创 Dashboard 和至少 3 个可编辑组件。
- 人工 Review Issue 能驱动一次 ChangeSet 修改并 Verify。
- 外部竞品来源没有未经许可的图片、录屏、OCR 或 Embedding 被持久化。

## 9. 官方来源与核查基线

- [Appllama Terms](https://appllama.io/terms) — 2026-11-21 更新；官方 MCP 为支持的软件访问途径，同时明确禁止批量提取、归档、建数据集和 ML 索引。
- [Mobbin Terms](https://mobbin.com/terms) — 2026-05-16 生效；限制镜像/缓存/归档、未授权自动化和对材料进行 AI/ML 测试/索引等。
- [ScreensDesign MCP Registry](https://github.com/mcp/com.screensdesign/screensdesign) — MCP 与 companion Skill 的公开说明；MIT 许可证不覆盖托管数据。
- [Refero MCP](https://refero.design/mcp) — MCP 和订阅能力说明；图库内容许可另行确认。
- [Refero Skill](https://github.com/referodesign/refero_skill) — 方法论代码的 MIT 许可，不覆盖图片库。
- [Page Flows](https://pageflows.com/) — 来源参考；批量访问/保存许可未确认。
- [UI Notes](https://uinotes.com/) — 来源参考；批量访问/保存许可未确认。
