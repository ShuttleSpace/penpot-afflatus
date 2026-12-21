# 架构

模块化 Rust 单体，按稳定边界拆 crate，禁止空壳拆分。建议 domain、application、contracts、storage、intelligence、design-ir、penpot-adapter、agent-gateway；GUI、CLI 为入口。可先在模块内实现再拆分。

依赖方向：入口 → Application → Domain；基础设施实现 Application 定义的端口。Contracts 提供版本化传输类型，映射到领域对象，避免领域依赖传输格式。GUI/CLI/MCP 均不得绕过应用服务。

技术候选：Tokio、SQLite/SQLx、FTS5、Axum、rmcp；GPUI + GPUikit 为桌面候选，Phase 0 验证后决定。所有版本须锁定并验证许可证与目标平台。模型与来源通过类型化 adapter 接入。

存储：SQLite 保存元数据、关系、任务和审计；SHA-256 内容寻址资产库保存大文件；索引可重建，缓存可删除。项目基线引用不可变版本。数据库事务同时更新状态、审计和 outbox；外部副作用通过幂等键、状态核对与人工确认恢复，不承诺跨系统原子性。

任务：持久化有限 DAG，状态 pending/running/waiting_approval/waiting_external/succeeded/failed/cancelled；重启后核对 running 与外部操作状态。取消为协作式，重试需区分可重试错误与不确定副作用。

权威边界：Workbench 管证据、决策、任务、基线；Penpot 管可编辑设计；代码仓库管实现。人工设计修改经差异审查后形成新 IR 版本。
