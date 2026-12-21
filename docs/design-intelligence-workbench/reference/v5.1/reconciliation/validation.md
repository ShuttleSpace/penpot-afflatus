# 本次实际检查
- V4 ZIP：45 个文件；MANIFEST.sha256 的 44 条记录全部匹配。
- V4 的 11 个 JSON Schema 通过 Draft 2020-12 元 Schema 检查。
- 两个 example JSON 均通过 V4 di-bundle.schema.json 的默认校验；未启用 format assertion，未检查跨实体引用与权限语义。
- 在内存 SQLite 中依次执行 V4 两份 SQL 成功；这不是迁移安全、业务正确性或生产兼容性证明。
- 未运行 Rust 编译、GUI、Penpot、模型、MCP Host 或端到端测试。
- 未重新核查 V4 中外部网站条款、版本和能力陈述。
