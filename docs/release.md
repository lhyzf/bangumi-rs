# 构建与发布

## 构建矩阵

| 平台 | GitHub Actions 运行器 | GitHub Release | 商店提交包 |
| --- | --- | --- | --- |
| Windows x64 | `windows-latest` | `windows-x86_64.zip` | `x64.msix` |
| Windows ARM64 | `windows-11-arm` | `windows-arm64.zip` | `arm64.msix` |
| macOS Apple Silicon | `macos-latest` | `macos-aarch64.dmg` | — |

各平台在对应架构上原生构建。ZIP、DMG 和 MSIX 的文件名统一为 `Bangumi_<工作区版本>_<表中后缀>`，例如 `Bangumi_1.0.0_x64.msix`。

## 版本与工作流

版本取自根 [Cargo.toml](../Cargo.toml) 的 `workspace.package.version`，使用 `主版本.次版本.修订号`，并与 [Cargo.lock](../Cargo.lock) 和[更新日志](../changelog/CHANGELOG.md)保持一致。

- [Check](../.github/workflows/check.yml) 在 PR 和手动触发时运行，覆盖三种平台的代码检查、测试、文档和打包验证。每个平台作业限时 90 分钟。Check 的开发构建和测试关闭编译优化、减少调试信息，保留调试断言。普通分支推送不触发构建。
- [Release](../.github/workflows/release.yml) 手动运行时只上传 Actions 产物。推送 `v*` 标签时，标签必须与工作区版本完全匹配，例如 `1.0.0` 对应 `v1.0.0`。
- 标签构建的三个直发包全部成功后，`publish` 创建 GitHub Release，附两个 ZIP、一个 DMG 和 `SHA256SUMS`。设置 `STORE_IDENTITY` 后另行构建两份 MSIX，仅保留在 Actions。商店作业的结果不影响直发。

## 本地打包

按[贡献指南](../CONTRIBUTING.md#开发环境)准备环境，在仓库根目录执行命令。`--smoke` 使用开发构建，验证后丢弃测试包。正式打包需在编译时提供 [OAuth 配置](../CONTRIBUTING.md#本地登录配置)。打包脚本拒绝覆盖同名产物。

Windows 的 ZIP 和 MSIX 命令见 [Windows 渠道](windows.md#本地打包)。在 Apple Silicon 上使用 [macOS 打包脚本](../scripts/macos.py)。

```sh
cargo build --locked -p bangumi
python3 scripts/macos.py --smoke

cargo build --locked --release -p bangumi
python3 scripts/macos.py
```

DMG 输出到 `dist/assets/`。`Bangumi.app` 使用同一可执行文件提供图形界面、[CLI 和 MCP](cli.md)，命令行模式的首个参数为 `--cli`，MCP 使用 `--mcp`。

脚本从[透明图标](../resources/icons)生成 `Bangumi.icns`，对应用做 ad-hoc 签名并验证签名、命令入口和磁盘映像。应用未经 Apple 公证。
