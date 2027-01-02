# 工作流的代理须知

沿用仓库根目录的规则。

- `check.yml` 仅在 pull_request 与 `workflow_dispatch` 时运行，覆盖 macOS ARM64 和 Windows x64/ARM64。
  每个平台作业限时 90 分钟。仅在 Check 中将 `CARGO_PROFILE_DEV_OPT_LEVEL` 与
  `CARGO_PROFILE_DEV_DEBUG` 设为 `0`，测试继承开发配置。保留调试断言和溢出检查，
  本地开发和 Release 沿用工作区配置。
  工作流中的 Python 脚本使用 Python 3.11+，Windows 使用 `python`，macOS 和 Ubuntu 使用 `python3`。
  依次跑 `cargo fmt --all -- --check`、`scripts/check_repo.py`（依赖边界、文档路径和标题、
  误跟踪的忽略文件、OAuth 常量、双语键与占位符）、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
  （覆盖全部目标的编译与 rustc/clippy 双零警告，`RUSTFLAGS: -Dwarnings`）、
  `cargo test --workspace --locked`（demo 离线全跑，无需任何 secret）、
  Windows 构建桌面端、执行 `python scripts/windows.py zip --smoke`、
  运行商店渠道 reduce 测试、构建商店版，再用 Windows SDK 的 MakeAppx
  执行 `python scripts/windows.py store --smoke`，使用虚构身份，不安装或上传。
  两种 Windows 包均验证主程序的 GUI 子系统、隔离演示目录中的 MCP 管道和 JSONL 日志字段。ZIP 只包含主程序与三份许可文件。
  此检查运行未安装的可执行文件，安装后的文件系统虚拟化按渠道手册单独验收。
  macOS 编译 `bangumi` 后执行 `python3 scripts/macos.py --smoke` 验证单一可执行文件的应用包、`--mcp` 与 DMG。
  `RUSTDOCFLAGS=-D warnings cargo doc --locked`、
  `scripts/test_notices.py`（发布依赖选择）和 `scripts/notices.py --check`（三种发布目标的第三方声明校验）。
- `release.yml` 在 `v*` 标签推送或手动触发时检查版本和声明，构建 Windows ZIP 与 macOS DMG。各渠道均通过主程序的 `--mcp` 启动 MCP。
  仅匹配工作区版本的标签推送可发布两个 Windows ZIP、一个 DMG 与校验和。手动运行只上传 Actions 产物。
  配置 `STORE_IDENTITY` 后独立构建 x64、ARM64 MSIX，仅作下载。OAuth 仅注入正式编译步骤。
  发布流程禁用构建缓存，只有发布任务可写 contents。渠道配置见 `docs/release.md`。
- 真实 API 探针保持 `#[ignore]`，不进 CI。
- action 一律钉到完整提交 SHA（按 Argus 惯例），尾注人类可读版本标签；
  升级时核对上游发行标签、提交和 `action.yml`。JavaScript action 使用 Node.js 24，
  Rust 工具链使用复合 action。checkout 不保留写入凭据。
- 定时任务（nightly 检查等）暂无需要；新增前先问用户。
- 工作流改动须同步本文件。
