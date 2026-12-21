# Design Intelligence Workbench 桌面/CLI 分发

版本矩阵：
- CLI 版本：`0.1.0`（见 `diw version`）
- 数据格式版本：`6.5`
- SQLite schema：最低 `1`，最高为当前内置迁移集（迁移仅向前）

分发物：
- `diw-<version>-<target>.tar.gz`：独立可执行文件，内置 SQLite，不依赖 Docker、Node、Bun 或独立数据库。
- `.tar.gz.sha256`：SHA-256 校验和；`install.sh` 安装前强制校验。
- `release-manifest.json`：版本、目标平台、校验和与兼容性说明。

升级与恢复：
- `diw upgrade` 先创建并校验升级前备份，再执行迁移；迁移失败自动从备份回滚。
- `diw backup verify --name NAME` 校验备份清单、文件哈希与数据库完整性；损坏备份会被拒绝恢复。
- `diw data-dir validate --to PATH` 进行迁移 dry-run 与路径校验，`data-dir move --to PATH --apply` 才实际移动。
