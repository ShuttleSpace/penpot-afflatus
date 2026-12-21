# Rust Engineering Style

## 1. 总体标准

代码应像成熟、可长期维护的 Rust 项目：清晰、显式、可测试、符合现有模块边界。优先简单而正确的实现，不追求炫技或抽象数量。

## 2. 格式与命名

- `cargo fmt` 是格式唯一来源，不提交手工格式化风格。
- 遵循 Rust 命名惯例：模块/函数/变量 `snake_case`，类型/trait `UpperCamelCase`，常量 `SCREAMING_SNAKE_CASE`。
- 使用具体领域名词；避免 `Manager`、`Helper`、`Utils`、`Common` 等泛化容器，除非职责确实明确。
- 模块和文件按领域/能力拆分，不按每个函数或 DTO 机械拆分。
- 公共类型和复杂不变量提供简洁 Rustdoc；注释解释原因、约束和非显然行为，不复述代码。

## 3. 类型与错误

- 在边界解析并验证外部输入；进入领域层后尽量使用已验证类型。
- 对稳定领域标识使用语义明确的 ID/newtype，不在所有层传递裸字符串。
- 错误使用清晰的类型和稳定错误类别；保留上下文，不吞错、不随意转换为 `None` 或成功结果。
- `unwrap()` 不得出现在生产路径。`expect()` 只用于明确且不可由外部输入触发的不变量，并说明理由。
- `panic!`、`todo!`、`unimplemented!` 不得作为正常功能路径；未实现能力应返回明确状态或不暴露入口。
- 不用 `String` 作为所有错误/状态/枚举的替代品。

## 4. 抽象与依赖

- 抽象应来自稳定边界、真实复用或测试替身需求；不为“以后可能需要”提前造框架。
- Trait 优先定义在消费方或明确的端口层；避免每个结构体都配一个 trait。
- 不重复已有 crate 能力；新增依赖必须说明许可证、维护状态、MSRV、平台支持、体积/安全影响和替代方案，并取得批准。
- 不允许 crate 之间循环依赖；严格遵守 `docs/design-intelligence-workbench/architecture/dependency-rules.md`。
- 不用 `unsafe`，除非必须且有隔离模块、安全论证、测试和审查批准。

## 5. Async、并发和性能

- 不在 Tokio runtime、GUI 线程或异步任务中执行未受控阻塞 I/O/CPU 工作。
- 不跨 `.await` 持有普通互斥锁或数据库事务，除非已证明必要且安全。
- 明确任务取消、超时、重试、背压和资源上限。
- 大文件/图像/视频采用流式或分块处理；避免无边界并发和一次性加载全量资产。
- 优先测量后优化；不得仅凭代码感觉宣称更快、更省内存。
- 避免不必要 Clone/Arc/Box；但可读性优先，不为微小开销制造难懂代码。

## 6. 数据和外部边界

- SQL 只在 Storage Adapter；业务规则只在 Application/Domain。
- 所有读写遵守 Capability/SourcePolicy；入口层不能绕开。
- 数据迁移只新增前向版本；迁移有备份/恢复和已有数据测试。
- 外部 API、Penpot、模型 Provider 的失败要被表示为可恢复状态；不可假设网络副作用原子完成。
- 日志必须脱敏，不打印密钥、敏感内容或整张截图/原文。

## 7. 测试

- 为状态转换、权限、数据权利继承、幂等、错误路径和边界条件写行为测试。
- 优先可读的 Given/When/Then 风格；断言行为，不只断言内部实现细节。
- Mock 只用于隔离边界；关键真实集成必须有真实环境/契约验收，不能用 Mock 结果替代。
- 测试夹具需注明来源和许可，不引入受限素材。
- 测试失败应修复根因；不得删除或弱化断言以求通过。

## 8. 基线命令

在实际 Rust Workspace 建成后按适用范围执行：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

如 Workspace 尚未存在或某 feature 当前不可构建，明确记录 `NOT APPLICABLE` / `NOT RUN` 与原因，不得伪造通过。
