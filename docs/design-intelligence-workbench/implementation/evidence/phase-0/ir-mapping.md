# Penpot IR Mapping & Render Comparison (P0-05)

- 状态：已验证（3 项测试全部通过，含真实 Penpot 往返与读回）
- IR Schema：`prototypes/penpot-ir/ir-schema.json`（JSON Schema draft 2020-12，`ir_version: "0.1"`）
- 样例 IR：`prototypes/penpot-ir/sample-mobile-ir.json`
- 映射器：`prototypes/penpot-ir/mapper.py`
- 测试：`prototypes/penpot-ir/test_ir_mapper.py`
- 测试日志：`prototypes/penpot-ir/evidence/tests.log`（`Ran 3 tests ... OK`）
- 映射报告：`prototypes/penpot-ir/evidence/mapping-report.json`
- 往返读回：`prototypes/penpot-ir/evidence/roundtrip-readback.json`
- 渲染对比：`prototypes/penpot-ir/evidence/render-comparison.json`
- 导出截图：`prototypes/penpot-ir/evidence/renders/*.png`
- 环境：本地自托管 Penpot 2.18.7 + 官方 MCP 插件桥，文件 `DIW Phase0 Probe`；测试在真实文件中创建、读回、更新、导出，最后清理。

## 样例覆盖

| 项目 | 内容 |
|---|---|
| 页面 | 3 页：Onboarding / Home / Profile |
| 屏幕 | 5 屏：Welcome / Permissions / Home / Empty / Profile（390x844） |
| 组件 | 2 个本地组件：Button Primary、Card（主组件在样例 Components 辅助页，实例进入屏幕） |
| Design tokens | 8 个：6 个颜色（color.bg/surface/text/success/danger/accent）+ 2 个尺寸（space.md/space.lg），创建为 Penpot local token set 并读回解析值 |
| 状态/交互 | Welcome→Permissions、Home→Empty state 同页 `click` / `navigate-to` 交互，读回 trigger/action 与目标一致 |
| 可编辑性 | 每个屏幕由 board/text/rect 及组件实例组成，非整页位图替代；节点带 `engine_managed/engine_id/engine_ir` pluginData |

## 可读回映射

`PenpotIRMapper.readback()` 从真实 Penpot 文件读回页面、屏幕、节点几何/文本/填充、token 解析值、组件 path/name/componentId、实例节点以及交互；`roundtrip-readback.json` 与输入 IR 的层级、节点、token、组件、交互逐项对比一致（`render-comparison.json` 中 `global_checks` 全为 true）。

## 生成/更新安全

- 映射器只管理带 `engine_managed="true"` 的节点；首次生成写入标记。
- 更新时保留屏幕内未标记的用户节点：测试在 Welcome 屏幕手动追加 `User note` 文本节点，执行更新（修改 `w-title` 文案）后该用户节点仍存在且坐标/名称/内容未被覆盖。
- 清理只删除映射器创建/标记的内容与辅助页；用户节点不删除。
- 冲突记录：`mapping-report.json["conflicts"]` 为空；重跑不产生重复屏幕/节点/组件。

## 视觉对比与损耗报告

渲染对比针对 5 个屏幕用真实 `export_shape` 导出 PNG，核对尺寸均为 390x844、文件非空且可解码；`automated_checks_passed: true`。人工评审说明：自动化仅检查结构/几何/颜色/token/交互/导出尺寸，排版、间距、构图等视觉打磨需要人工查看 `renders/*.png`。

已知缺失能力与损耗（同时写入映射报告 `losses`）：

1. **跨页交互**：Penpot 2.18.7 插件 `addInteraction` 使用另一页面上的目标 board 时，读回 `destination.id` 为空字符串（见探测记录）；样例交互改为屏幕同页目标。跨页导航尚未可用，后续需以真实 UI 操作或平台修复验证。
2. **变量绑定到形状**：`applyToShapes(..., ["fill"])` 读回无引用/颜色变化（P0-03 partial）；映射器把颜色解析成实际 fillColor 写入形状，token set 仍创建并读回，绑定关系未验证。
3. **字重**：`fontWeight` 设置后读回 400（partial）；样例只使用默认字重，文本样式表达受限。
4. **字体注册**：插件只接受已注册字体名（`Inter` 通过，任意系统字体名会被拒绝）；缺失字体回退到 Penpot 默认字体，与桌面渲染可能不同。
5. **图像/阴影/圆角等高级属性**：样例仅覆盖基础 board/rect/text/实例与交互，未验证渐变、描边、阴影、嵌套自动布局等高级属性；未声明为已支持。
6. **文本内容**：schema 仅支持单段可编辑文本节点，富文本/自动换行测量未验证。

## 测试覆盖

| 必测 | 覆盖 | 结果 |
|---|---|---|
| IR schema validation | 正例 + 负例：少于 3 页面、非法 token 名、缺少文本字段、缺少组件实例引用、非法节点类型、重复 id、缺失组件/目标/节点、未知 fill token | 通过 |
| real Penpot roundtrip test | 真实文件创建→读回→更新（保留用户节点）→冲突检查→清理 | 通过 |
| render comparison checklist | 真实导出 PNG、尺寸核对、结构与 token/组件/交互检查、人工评审说明 | 通过 |
