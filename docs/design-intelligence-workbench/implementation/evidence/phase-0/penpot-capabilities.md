# Penpot Official MCP Capability Matrix (P0-03)

- 状态：已验证（supported 7 / partial 2 / unsupported 2，均基于真实读回）
- 环境：本地自托管 Penpot **2.18.7**，官方 MCP 插件桥（服务器 1.0.0，mcp-mcp 镜像 2.17.0），测试文件 `DIW Phase0 Probe`（revn 8），测试账号为本地一次性账号，密钥只存 `/tmp` 与进程环境，不入库。
- 探测脚本：`prototypes/penpot-capability/capability_probe.py`（真实调用 `execute_code` / `export_shape`）
- 证据快照：`prototypes/penpot-capability/evidence/capability-snapshot.json`
- 原始日志：`prototypes/penpot-capability/evidence/probe.log`
- 测试输出：`prototypes/penpot-capability/evidence/tests.log`（3 tests, OK）

## 能力矩阵

| 能力 | 状态 | 官方工具 | 输入/输出/读回要点 | 版本 |
|---|---|---|---|---|
| inspect | supported | execute_code | 读取 file/page/shape/selection；`getShapeById`、`findShapes`、`getPluginData` 读回一致；`validate()` 0 errors | 2.18.7 / 2.17.0 |
| page | supported | execute_code | createPage → rename → openPage → 返回原页 → remove；页列表读回一致 | 2.18.7 / 2.17.0 |
| shape | supported | execute_code | board/rectangle/ellipse/text/group/createShapeFromSvg 创建并读回几何；`addFlexLayout()` 生效（dir=row） | 2.18.7 / 2.17.0 |
| text | partial | execute_code | 可创建可编辑文本；在 Penpot 的字体注册表中选择字体名称（`Inter` 可设置成功，`Arial` 会被拒绝），默认 `sourcesanspro`；设置 `fontWeight="600"` 后读回为 `"400"` | 2.18.7 / 2.17.0 |
| image | supported | execute_code | `uploadMediaData` 接收 Uint8Array 图像并返回 ImageData（id/width/height/mtype），作为 Fill.fillImage 读回图像引用；2.18.7 中 Image shape 已弃用 | 2.18.7 / 2.17.0 |
| component | supported | execute_code | `library.local.createComponent([board])` 生成组件与 mainInstance，`instance()` 生成实例（type=board）；名称 `"X / Y"` 会拆分为 path=X、name=Y | 2.18.7 / 2.17.0 |
| variables | partial | execute_code | 令牌名称必须是以点分隔的字母/数字路径（`color.brand`）；`addSet/addToken` 与 `resolvedValueString` 读回成功；`applyToShapes([shape], ["fill"])` 无报错但 fills[0] 的 fillColor/refId 读回无变化，形状绑定需 UI 复核 | 2.18.7 / 2.17.0 |
| prototype | supported | execute_code | `addInteraction('click', {type:'navigate-to', destination})` 读回 trigger/action，自动创建 Flow；trigger 枚举：click / mouse-enter / mouse-leave / after-delay | 2.18.7 / 2.17.0 |
| export | supported | export_shape + execute_code | `export_shape` 返回 PNG（346 bytes，magic 89 50 4e 47 0d 0a 1a 0a）；`exports` 读回、`generateMarkup(svg)` 1978 字符、`generateStyle(css)` 334 字符 | 2.18.7 / 2.17.0 |

## 未支持/明确限制

- **raw execute_code 不暴露给外部代理**：网关只暴露白名单编译 Operation；`execute_code` 仅内部实现使用。
- **currentUser / 版本历史读取**：`user:read` 权限未授予，`penpot.currentUser` 不可读；`findVersions` 仅确认可调用，未验证保存/读取。
- **变量应用到形状**：令牌目录创建/解析可用（partial）；`applyToShapes(['fill'])` 读回未观察到 token 引用或颜色变化；`['fillColor']`/`['all']` 属性名被拒绝。P0-05 中颜色值直接写入形状 fills，并在 loss report 记录令牌绑定未验证。
- **text 字重**：`fontWeight` 赋值读回 400（partial）；P0-05 只使用默认字重或字体族。
- **export 类型**：仅验证 PNG + SVG markup + CSS style；PDF/JPEG/WebP 未实测。

## 网关白名单草案（v4 API 契约输入）

- 读操作：`penpot.inspect.read/page.read/shape.read/text.read/image.read/component.read/variables.read/prototype.read` → 编译后的只读查询（权限 `penpot:read`）
- 导出：`penpot.export.shape` → `export_shape`
- 写操作：`shape/page/component/variables/prototype` 创建/更新/删除 → 仅经 P0-04 审批 ChangeSet（权限 `penpot:write` + approved ChangeSet）
- `raw execute_code`：FORBIDDEN（不对外暴露）
- 完整草案与 unsupported 列表见 `prototypes/penpot-capability/evidence/capability-snapshot.json`。

## 测试

命令：`.venv/bin/python prototypes/penpot-capability/test_capability.py`
结果：`Ran 3 tests ... OK`（见 `tests.log`）
- `test_capability_snapshot_structure`：9 项能力 + 官方工具/输入/输出/版本/限制/读回字段；unsupported 显式；白名单不暴露 raw execute_code。
- `test_credential_redaction`：redact 移除 token/JWT；证据与源码无凭据值。
- `test_real_penpot_integration`：真实 execute_code 建板/矩形+pluginData 读回、真实 export_shape PNG、清理后无残留。
