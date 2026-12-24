set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# 安装前端依赖并编译 workspace
setup: web-install build

# 安装前端依赖
web-install:
    cd web && pnpm install

# 前端类型检查 + 生产构建
web-build:
    cd web && pnpm run build

# 启动 Vite 开发服务器（/api 代理到 127.0.0.1:4317）
web-dev:
    cd web && pnpm dev

# 编译整个 Rust workspace
build: web-build
    cargo build --workspace

# 启动本地服务（需要先构建 web/dist）
server:
    cargo run -p di-server

# 构建并启动本地服务
run: build
    cargo run -p di-server

# Rust 类型检查
check:
    cargo check --workspace

# 运行 Rust workspace 测试
test:
    cargo test --workspace

# 检查 Rust 格式
fmt-check:
    cargo fmt --all -- --check

# 运行规范 / 迁移 / 质量规则校验
validate:
    docs/design-intelligence-workbench/scripts/run-validation.sh

# 全量检查
check-all: check test web-build validate

# 运行 CLI，例如：just cli project list --data-dir ./diw-data
cli *args:
    cargo run -p di-cli -- {{args}}
