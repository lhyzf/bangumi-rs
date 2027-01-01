# 参与贡献

欢迎提交 Issue 和针对 `main` 的 PR。请写明平台、复现方式和预期行为。
[维护指南](docs/README.md)列出了各模块入口。

## 开发环境

需要 Rust 1.100+ 和 Python 3.11+。Windows 使用 MSVC 和 Windows SDK，
macOS 使用 Xcode Command Line Tools，下文的 `python` 命令在 macOS 上使用 `python3`。演示不需要登录。

```sh
cargo build --locked -p bangumi -p bangumi-cli
cargo run --locked -p bangumi -- --demo --page progress
cargo run --locked -p bangumi-cli -- --demo progress
```

使用[边界样例](docs/alignment.md#可复现的边界场景)复现异常数据。
开发构建可按 F12 [调试网络请求](docs/network-debug.md)。分享记录前请人工脱敏，勿上传原文。

## 验证范围

| 改动 | 本地验证 |
| --- | --- |
| 文档、注释和目录约定 | 核对差异、事实与链接。运行 `python scripts/check_repo.py` |
| 局部 Rust 逻辑 | `cargo fmt --all -- --check` 和受影响 crate 的 `cargo test --locked -p <crate>` |
| 静态界面和排版 | 开发构建用 `--demo --page <页>`，按需加 `--subject N` 或 `--modal edit`、`--modal sites`。附应用窗口截图，覆盖窄窗与边界数据 |
| 动画、绘制、帧调度、缓存或采样 | 核对交互前后帧。固定构建、窗口尺寸、数据和操作次数，分别记录空闲与交互的帧时间或 CPU，注明平台 |
| 工作流和打包 | 核对语法、触发条件、权限及对应平台的打包演练，同步工作流说明 |
| 跨层接口、数据格式、依赖、构建链或发布候选 | 执行下方完整检查，再核对平台矩阵 |

```sh
cargo fmt --all -- --check
python scripts/check_repo.py
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo build --workspace --tests --locked
cargo test --workspace --locked
cargo build --locked -p bangumi -p bangumi-cli
cargo doc --workspace --no-deps --locked
python scripts/test_notices.py
python scripts/notices.py --check
```

发布依赖变动后，运行 `python scripts/notices.py` 重新生成第三方声明，核对差异并随依赖变更提交。
脚本合并三个发布目标的运行依赖和构建依赖，各平台校验同一份文件。

[Check](.github/workflows/check.yml) 在 PR 和手动触发时验证 Windows x64、Windows ARM64 与 macOS，
同时检查打包流程。普通推送不触发。真实 API 探针默认跳过，需要联网时单独运行
`cargo test --locked -p bangumi-app --test real_api_probe -- --ignored`。Windows 专属代码以原生构建为准。

## 本地登录配置

演示、游客浏览和 Check 工作流无需开发者账号。网页登录和刷新授权需要在
[Bangumi 开发者平台](https://bgm.tv/dev/app) 登记应用。各渠道共用
`bangumi-rs://authorize`，见[渠道配置](docs/windows.md)。
在可信终端临时设置环境变量再构建，Cargo 会跟踪两个编译期变量的变化。
不要提交凭据、上传构建缓存或在 PR 任务中注入真实值。项目不会自动读取 `.env`。

```powershell
# PowerShell 7
$env:BANGUMI_CLIENT_ID = Read-Host 'App ID'
$env:BANGUMI_CLIENT_SECRET = Read-Host 'App Secret' -MaskInput
cargo build --locked -p bangumi -p bangumi-cli
Remove-Item Env:BANGUMI_CLIENT_SECRET, Env:BANGUMI_CLIENT_ID
```

```bash
# Bash
read -r -p 'App ID: ' BANGUMI_CLIENT_ID
read -rs -p 'App Secret: ' BANGUMI_CLIENT_SECRET
export BANGUMI_CLIENT_ID BANGUMI_CLIENT_SECRET
cargo build --locked -p bangumi -p bangumi-cli
unset BANGUMI_CLIENT_SECRET BANGUMI_CLIENT_ID
```

桌面程序中的静态值可以被提取，请使用专用的应用注册，不要复用服务器密钥。
CLI 与 MCP 复用同一数据目录下的桌面会话。自动刷新授权需要发起登录的 OAuth 应用配置。

## 代码与文档

- 先确认[依赖方向](crates/AGENTS.md)和[组件来源](docs/components.md)。先更新状态再绘制，页面不访问网络或磁盘。
  纯布局和交互逻辑放入 `bangumi-view-logic`，随行为补测试。
- 以最近一次正式发布的设置和数据格式为兼容基线。首次发布前及后续版本开发期间，
  仅存在于未发布构建中的变更无需兼容或迁移，代码、测试和文档直接描述最终行为。
  涉及已发布数据时，先说明对用户的影响并确认处理方案。
- 三份 GPUI 快照随上游整体同步。`models.rs` 保持与上游模型对照。渲染路径避免 `unwrap`。
- Release 保留 Rust 默认的栈展开策略，供后台任务和图片请求捕获 panic。这样单次任务可返回失败，
  等待同一张图片的请求也能结束并重试。改成 `panic = "abort"` 会使这些路径直接终止进程。
- 注释用英文，解释非显然的约束、兼容原因、算法和上游出处。复现步骤放在测试或维护文档。
  过期计划、临时测量、内部编号和逐步修改过程不入库。
- 功能限制更新[功能基线](docs/alignment.md)，命令和工具更新[CLI 与 MCP](docs/cli.md)，
  数据、权限或联网变化同步[本地数据](docs/data-layout.md)与[隐私说明](PRIVACY.md)。
  用户可见变化在[更新日志](changelog/CHANGELOG.md)的「未发布」下按功能合并。

## 提交与评审

PR 聚焦一个主题，说明变化、实际验证的平台和未覆盖项。使用 Conventional Commits，
如 `fix(ui): 修复窄窗口标题截断`。类型按性质选 `fix`、`feat`、`perf`、`docs` 等，
范围可选 `core`、`view-logic`、`app`、`cli`、`ui`，跨模块省略。
首行用中文描述可见结果，正文说明原因与影响。不兼容改动使用 `!` 和 `BREAKING CHANGE:` 页脚。
