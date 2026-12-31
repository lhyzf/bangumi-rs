# Windows 渠道

两种渠道均支持 x64 和 ARM64。

| 项目 | GitHub ZIP | Microsoft Store MSIX |
| --- | --- | --- |
| 安装与更新 | 未签名，解压到固定目录，升级前退出并替换整套程序 | 由商店签名、安装和更新 |
| 程序 | `bangumi.exe` 和 `bangumi-cli.exe` | 仅 `bangumi.exe`，通过 `--mcp` 启动 MCP |
| 登录回调 | 已配置 OAuth 的非演示版启动时登记当前用户的程序路径 | 由[包清单](../packaging/windows/AppxManifest.xml)声明 |

## 数据与登录

同一 Windows 用户的 ZIP 和 MSIX 共用[正式数据目录](data-layout.md#数据目录)，包括登录状态、设置、缓存和 AI 访问权限。注销或清除缓存对两者都生效。卸载 MSIX 后，正式数据仍会保留。

清单通过 [`unvirtualizedResources`](https://learn.microsoft.com/en-us/windows/msix/desktop/flexible-virtualization) 控制写入虚拟化。Windows 11 仅排除两个正式目录，不含演示目录。Windows 10 对该包写入 AppData 的所有操作关闭虚拟化。注册表使用系统默认规则。

两个渠道都使用 `bangumi-rs://authorize`。切换前先退出原窗口和 MCP。若回调打开了另一渠道，在 Windows「默认应用」中检查协议关联，再重新登录。移动 ZIP 目录后从新位置启动一次。程序路径变化后，重新复制[设置页的 MCP 启动命令](cli.md)。

## 商店构建

MSIX 构建启用 Cargo 的 `microsoft-store` feature。两个架构共用产品标识和工作区版本。按 [Microsoft 的版本要求](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/package-version-numbering?pivots=store-installer-msix)，仅在包清单中补上第四位 `0`，例如 `1.0.0` 对应 `1.0.0.0`。打包脚本生成未签名的商店提交包。

| 打包环境变量 | 对应字段 |
| --- | --- |
| `STORE_IDENTITY` | `Package/Identity/Name` |
| `STORE_PUBLISHER` | `Package/Identity/Publisher`，含 `CN=` |
| `STORE_DISPLAY` | 保留的产品显示名 |
| `STORE_PUBLISHER_DISPLAY` | `Package/Properties/PublisherDisplayName` |

## 应用图标

[构建脚本](../src-gpui/build.rs)将 16、24、32、48、256 像素的[透明图标](../resources/icons)封装为 ICO，嵌入 `bangumi.exe` 的图标资源 1，供窗口与任务栏使用。MSIX 清单默认使用 `scale-100` 图标。`--assets <目录>` 可替换 `StoreLogo.png`、`Square44x44Logo.png` 和 `Square150x150Logo.png`，边长分别为 50、44、150 像素。

## 本地打包

在目标架构的 Windows 上从仓库根目录运行。[打包脚本](../scripts/windows.py)从 Windows SDK 或 PATH 查找 MakeAppx。默认使用本机架构，`--arch x64` 和 `--arch arm64` 校验已有构建的架构，不做交叉编译。两个渠道生成同名的 `bangumi.exe`，切换构建前先打包。

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
cargo build --locked -p bangumi -p bangumi-cli
python scripts/windows.py zip --smoke
cargo build --locked -p bangumi --features microsoft-store
python scripts/windows.py store --smoke
```

`store --smoke` 使用虚构的商店身份，不安装 MSIX。正式构建需提供 [OAuth 配置](../CONTRIBUTING.md#本地登录配置)，生成 MSIX 时还需上表四项环境变量。

```powershell
cargo build --locked --release -p bangumi -p bangumi-cli
python scripts/windows.py zip
cargo build --locked --release -p bangumi --features microsoft-store
python scripts/windows.py store
```

ZIP 输出到 `dist/assets/`，MSIX 输出到 `dist/store/`。各渠道的分发规则见[构建与发布](release.md)。
