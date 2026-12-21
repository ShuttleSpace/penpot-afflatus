# REFERENCE RESEARCH — 外部参考来源和当前接入边界

**核查日期：2026-12-19。** 仅记录当前公开信息；任何 Source Connector 开启前都要重新核对服务条款、账户资格、地区限制和数据处理权限。

## Appllama

Appllama 是 App Screen / Flow / UI Elements / App 信息研究库。其 Terms（2026-11-21 更新）授予有限 research/analysis/reference/design-inspiration 访问许可；软件自动访问的支持路径是官方 MCP，但条款明确禁止 MCP 扫库/批量提取、缓存/归档大量内容、形成数据集或 ML 索引；除 MCP 外的 crawler、脚本、headless browser、downloader 和内部 API 自动化未经书面许可不允许。MCP 返回媒体链接约一小时失效，仅供即时研究。

- [Appllama Terms](https://appllama.io/terms)
- [Appllama MCP](https://appllama.io/mcp)

## Mobbin

Mobbin 的 Terms（2026-05-16 生效）限制未获明确书面同意的镜像、缓存、归档和再托管；限制未授权的自动化抓取；对 AI/ML 的衍生、训练、测试、索引、Benchmark 有明确约束；API/MCP 内容不得构建独立素材库或替代其平台的服务。

- [Mobbin Terms](https://mobbin.com/terms)
- [Mobbin MCP](https://mobbin.com/mcp)

## ScreensDesign

公开 MCP Registry 仓库说明其托管 MCP 支持搜索 App、Screen、Flow、录屏、市场和评论研究，连接需 ScreensDesign 账户及 Pro 权限。公开 GitHub 仓库的 MIT 许可证覆盖 Registry 文档/companion Skill 代码，不等于托管库截图、录屏和 App 内容的开放许可。内容默认 transient-only。

- [ScreensDesign MCP Registry](https://github.com/mcp/com.screensdesign/screensdesign)
- [ScreensDesign MCP](https://screensdesign.com/mcp/)
- [ScreensDesign Data Skill](https://github.com/screensdesign-com/screensdesign-agent-skill)

## Refero

公开 MCP 页面介绍可通过 Pro MCP 检索大量网页/iOS Screens 和 User Flows。Refero Skill 的 MIT 许可覆盖研究方法和 Skill 代码，不自动覆盖 Refero 的截图素材。数据存储、OCR、Embedding、索引及导出许可未确认前，按 transient-only 使用。

- [Refero MCP](https://refero.design/mcp)
- [Refero Skill](https://github.com/referodesign/refero_skill)

## Page Flows 与 UI Notes

两者可用于了解页面类别、流程和国内 App 设计案例，但本项目未核实其开放 API、批量导出和派生数据持久化许可。不写默认爬虫；人工浏览仅作有限研究，保存/分析/导出具体素材前先确认许可。

- [Page Flows](https://pageflows.com/)
- [UI Notes](https://uinotes.com/)

## Lazyweb

定位为产品增长/实验研究辅助来源，不是主要截图数据库。接入前需核查当前服务和资格要求，不能假定可抓取/归档。

- [Lazyweb](https://www.lazyweb.com/)

## Penpot MCP

Penpot MCP 由 MCP Server、Penpot Plugin Session 和外部 MCP Client 协作。官方工具能力和版本持续变化；实现前以官方 Help Center 与 Penpot 主仓库 `mcp/` 为准。官方 MCP 的代码访问能力（如 execute code）不应直接暴露给常规 Agent 工作流。

- [Penpot MCP Help](https://help.penpot.app/mcp/)
- [Penpot Repository MCP Directory](https://github.com/penpot/penpot/tree/develop/mcp)
- [Penpot Plugin API](https://doc.plugins.penpot.app/)

## Rust MCP SDK

官方 Rust SDK `rmcp` 支持 Server/Client、Tools/Resources/Prompts，并提供 stdio 与 Streamable HTTP 等传输。锁定具体 crate 版本并对目标 Agent Host 做互操作测试。

- [Official Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)
- [rmcp docs](https://docs.rs/rmcp/latest/rmcp/)

## SQLite

- [SQLite FTS5](https://www.sqlite.org/fts5.html)

## 处理原则

所有外部商业库默认只作为 task-scoped live references。只有经过明确许可的素材才能进入本地 Asset Store、OCR、Embedding、FTS、长期 Research Board 和 Handoff。
