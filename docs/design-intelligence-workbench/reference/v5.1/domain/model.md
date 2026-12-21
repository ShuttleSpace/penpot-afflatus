# 领域模型

实体均使用稳定 ID、版本、创建时间、来源与项目范围。核心关系：

Source → Evidence → Observation → Pattern → Principle → Decision。关系允许多对多；不是每条观察都必须形成原则。Project 引用 Decision、DesignSystem、DesignIR、Baseline；Task/Execution 引用输入版本与产物。

- Source：来源定位、授权范围、限制、版本、状态。
- Evidence：资产哈希、区域/页码、采集时间、来源版本。
- Observation：事实或推断、证据引用、模型版本、置信度、审核状态。
- Pattern/Principle：适用条件、支持与反对证据、审核记录。
- Decision：选项、取舍、证据、批准者、适用范围。
- DesignIR：页面、节点、布局、token、组件、状态与交互；版本不可变。
- Baseline：批准的 IR、Penpot 快照引用、决策与资产版本集合。
- Task/Execution：状态、输入版本、幂等键、检查点、错误与输出。

候选观察经证据校验与人工审核才能成为确认知识。来源撤销或更新时标记受影响对象，不静默改写历史基线。
