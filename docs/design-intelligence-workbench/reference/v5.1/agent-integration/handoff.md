# Agent 交付

外部 Agent 负责推理、编码和测试。Workbench 提供 MCP、CLI 与类型化交付包，不替代通用 Agent Runtime。

交付包包含 manifest、基线 ID、Brief、决策及证据引用、Design IR、token、组件契约、交互状态、资源清单、平台差异、验收条件与已知限制。资源按权限导出；受限来源仅提供允许的引用或摘要。

Agent 提交实现版本、对应基线、测试结果、截图、偏差清单与未解决项。Workbench 校验版本与完整性，按规则、视觉辅助、人工审核给出结果；不得仅凭模型评分自动批准。
