# Phase 0 Report — Feasibility Prototypes & Gates

Status: **passed** (checker-verifiable; `pi-loop-phase-check.py --phase 0` → SCORE 100, TERMINAL_STATE PASSED)
Updated: 2026-12-20

Phase 0 的八个任务均已完成并有真实运行证据。所有证据文件位于
`docs/design-intelligence-workbench/implementation/evidence/phase-0/` 与各原型目录的 `evidence/` 下。

## 任务结论与证据

| 任务 | 结论 | 关键证据 |
|---|---|---|
| P0-01 GPUI feasibility | **conditional**（Metal 必需；应用需自行实现字体回退/焦点遍历；窗口、导航、图像、键盘焦点、缩放已真实验证） | `gpui/clean-build.log`, `gpui/environment.log`, `gpui/dependencies-licenses.log`, `gpui/degradation.log`, `gpui/accessibility-tree.log`, `gpui/screenshots/*.png` + `screenshots.sha256` |
| P0-02 GPUiKit adoption | **limited-adopt**（按钮/输入/列表/弹层/侧栏渲染可用；Tab 焦点遍历缺失，TextField/List/Popover 无可访问性节点，560px 窄窗侧栏重叠；需自建焦点与 a11y 包装或保留 GPUI 自绘） | `gpuikit/upstream.log`, `gpuikit/behaviour.log`, `gpuikit/accessibility-tree*.log`, `gpuikit/screenshots/*.png` |
| P0-03 Penpot official MCP capability matrix | **验证通过**（supported 7 / partial 2 / unsupported 2；全部基于真实读回；Gateway 白名单初稿已形成） | `penpot-capabilities.md`, `prototypes/penpot-capability/evidence/capability-snapshot.json`, `probe.log`, `tests.log` |
| P0-04 Safety prototype (ChangeSet/approval/idempotency) | **验证通过**（审批绑定 content+base snapshot；篡改失效；陈旧/人工冲突不覆盖；逐 op 账本；SendUncertain 读回与 needs_reconciliation；8 项测试含真实 Penpot 场景） | `penpot-safety.md`, `prototypes/penpot-changeset/evidence/{tests.log,real-ledger.json}`, `changeset.py` |
| P0-05 IR mapping & render comparison | **验证通过**（3 页/5 屏/8 token/2 组件/同页交互；可编辑节点；读回一致；自动化对比通过；更新保留未标记用户节点；损耗已记录；3 项测试通过） | `ir-mapping.md`, `prototypes/penpot-ir/evidence/{mapping-report.json,roundtrip-readback.json,render-comparison.json,tests.log}`, `renders/*.png` |
| P0-06 Vision extraction prototype | **验证通过**（3 张合成授权图 / 21 标注；precision/recall 0.9048；坐标/置信度/模型版本输出；仅 ExtractionObservation，人工 verify 独立事件；权利策略与样本局限已公布） | `vision/run-proof.log` |
| P0-07 Storage engine prototype | **验证通过**（单写者锁、临时文件+校验+原子 rename、崩溃恢复、备份 FK/checksum/资产哈希、撤销来源可定位 FTS/embedding/derivatives；5 项测试通过） | `storage/run-proof.log` |
| P0-08 Gateway prototype (MCP/CLI) | **验证通过**（MCP/CLI 一致、grant 边界、幂等 replay/conflict、loopback 短期 token 握手与脱敏、无任意 SQL/Shell/路径/execute_code 工具；5 项测试通过） | `gateway/run-proof.log` |

## 本地环境与测试账号

- Penpot 本地自托管 2.18.7（Docker），官方 MCP 插件桥（服务器 1.0.0 / mcp-mcp 2.17.0），测试文件 `DIW Phase0 Probe`。
- 测试账号为本地一次性账号；token 仅保存在 `/tmp` 与进程环境，不在仓库中。
- 所有真实集成测试均在 `finally` 中清理临时页面/组件/形状；测试后文件无探针残留。

## 已知限制与决策（必须带入后续阶段）

1. **跨页交互限制**：Penpot 2.18.7 插件对另一页面 board 的 `navigate-to` 目标读回 `destination.id` 为空；P0-05 样例改为同页交互。跨页导航需平台修复或真实 UI 操作验证。
2. **变量绑定不完整**：token 目录可创建/解析，但 `applyToShapes(['fill'])` 读回无绑定效果；P0-05 将解析后的颜色写入形状 fills。
3. **字体/字重 partial**：仅注册字体名（如 `Inter`）可设置；`fontWeight` 读回 400；字体缺失会回退默认字形。
4. **GPU 降级**：gpui 桌面栈强依赖 Metal，无软件渲染路径；GPU 不可用直接退出。
5. **GPUikit 可访问性/焦点**：Accessible 未覆盖 TextField/List/Popover；Tab 需应用自行绑定 `window.focus_next()`；窄屏（560px）布局需自行做响应式折叠。
6. **自动化渲染评审范围**：P0-05 自动化对比只检查结构/几何/token/交互/导出尺寸与可解码性，视觉打磨仍需人工看 `renders/*.png`。
7. **P0-03 unsupported**：不向外部暴露 raw `execute_code`；`currentUser`/版本历史读取未授权/未验证。

## 门禁结果

```
$ python3 docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0
SCORE: 100
TERMINAL_STATE: PASSED
NOTE: This checker validates evidence structure; user phase approval remains required.
```

Phase 0 已可交付进入下一阶段的规划/实现；正式下一 Phase 仍需用户确认。
