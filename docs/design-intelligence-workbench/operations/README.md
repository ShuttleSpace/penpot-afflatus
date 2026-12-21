# 运维手册：安装、升级、备份与数据目录迁移

## 安装与运行依赖
- 发布脚本：`packaging/build_release.sh <di-cli-binary> <out-dir>` 生成 `diw-<version>-<target>.tar.gz`、`.sha256` 与 `release-manifest.json`。
- 安装脚本：`sh packaging/install.sh <archive.tar.gz> <prefix>` 强制校验 SHA-256 后安装到 `<prefix>/bin/diw`。
- 二进制内置 SQLite（`rusqlite` bundled），不依赖 Docker、Node、Bun 或独立数据库；`installer_smoke_test` 在 `env_clear()` 且 `PATH=/nonexistent` 下验证 `version`、`project list`、`backup create/verify`。

## 版本与兼容
- CLI 版本 `0.1.0`，数据格式 `6.5`，SQLite schema 最低 `1`，迁移只向前。
- `diw version` 输出版本与兼容说明；`release-manifest.json` 记录 `bin_sha256`、目标平台与兼容性。

## 升级
- `diw upgrade [--to-version N]`：先把现有数据库与资产按原 schema 备份为 `pre-upgrade-<UTC>`（含 `manifest.json` 哈希清单与数据库完整性校验），再执行迁移。
- 迁移失败时自动校验并恢复该备份，命令返回包含 `rolled back to verified backup` 的错误；备份名称冲突时自动追加后缀，不会覆盖已有备份。

## 备份与恢复
- `diw backup create --name NAME`：生成 `NAME.sqlite` 兼容文件 + `NAME.backup/`（数据库、资产、Handoff 包及 SHA-256 清单）。
- `diw backup verify --name NAME`：校验清单哈希与数据库 `PRAGMA integrity_check`。
- `diw backup restore --name NAME --confirm`：先验证后恢复；恢复前后比较项目数据、资产、IR 与 Handoff 的哈希一致。
- 损坏或哈希不匹配的备份会被拒绝且不修改现有数据。

## 数据目录迁移
- `diw data-dir validate --to PATH`：dry-run，仅输出 `files`、`bytes` 与校验结果。
- `diw data-dir move --to PATH --apply`：再次校验路径，复制并逐文件校验哈希后删除源目录；拒绝 `..`、源/目标相互包含、非空目标（未声明覆盖）及非法父目录。
