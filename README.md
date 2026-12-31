# Bangumi

适用于 Windows 和 macOS 的非官方[番组计划](https://bgm.tv)客户端，使用 Rust 和 GPUI Kit 构建。

查看每周放送时间表，记录追番和阅读进度，搜索条目，管理收藏、评分和吐槽。

[下载](https://github.com/lhyzf/bangumi-rs/releases) · [更新日志](changelog/CHANGELOG.md) · [CLI 与 MCP](docs/cli.md) · [隐私说明](PRIVACY.md)

![进度页，使用演示数据和示意封面](screenshots/01-progress.webp)

## 安装与运行

- **Windows**　按处理器选择 x64 或 ARM64 的 ZIP，解压后打开 `bangumi.exe`。ZIP 版未签名。[商店版](docs/windows.md)由 Microsoft Store 安装和更新。
- **macOS**　使用 Apple Silicon 版 DMG，将 `Bangumi.app` 拖到「应用程序」。应用未经 Apple 公证，系统可能阻止打开。

从源码体验演示模式需要 Rust 1.100+，无需登录。

```sh
cargo run --locked -p bangumi -- --demo
```

[构建与登录配置](CONTRIBUTING.md) · [维护指南](docs/README.md) · [更多截图](screenshots/)

## 许可与致谢

项目采用 [AGPL-3.0-or-later](LICENSE)。感谢 [Argus](https://github.com/Ray-lea/Argus)、GPUI、GPUI Kit 和 [bangumi-data](https://github.com/bangumi-data/bangumi-data)。
代码与素材署名见 [NOTICE](NOTICE) 和[第三方声明](THIRD-PARTY-NOTICES.txt)。
