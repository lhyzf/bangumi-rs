# 本地数据

## 数据目录

桌面端、CLI 与 MCP 通过 [`default_roots()`](../crates/bangumi-app/src/store.rs) 选择以下目录。`--demo` 使用同级的 `ltd.z19.bangumi-rs-demo`，不读写正式目录和系统凭据。

| 渠道 | 配置根 | 本地数据根 |
| --- | --- | --- |
| Windows ZIP 与 MSIX | `%APPDATA%\ltd.z19.bangumi-rs` | `%LOCALAPPDATA%\ltd.z19.bangumi-rs` |
| macOS | `~/Library/Application Support/ltd.z19.bangumi-rs` | 同配置根 |

在 Windows 上，注销或清除缓存对 [ZIP 和 MSIX](windows.md) 都生效。卸载 MSIX 后共享数据仍会保留。

## 数据文件

除配置文件外，下表使用本地数据根。

| 文件或目录 | 用途 | 生命周期 |
| --- | --- | --- |
| 配置根下的 `settings.json` 和 `preferences.json` | 业务与界面偏好 | 只写非默认值，未设置的字段取默认值，依赖关系由 `sanitize()` 处理 |
| `token.data` | Windows 用户级 DPAPI 凭据 | macOS 使用登录钥匙串。注销时删除 |
| `cache/user.json` | 在看、收藏分组、状态、进度、时间戳和每日更新标记 | 当前账号使用，注销或切换账号时清空 |
| `cache/public.json` | 条目、时间表、重定向 ID 和刷新时间 | 跨会话复用，写入前去除时间表的个人状态标记 |
| `image-cache/*.cache` | 封面与头像 | 文件头记录到期时间，后面是图片数据。图片单独淘汰，与 API 缓存一起计入大小和清理 |
| `bangumi-data/` | 放送站点数据集 | 由设置中的数据集操作维护 |
| `logs/mcp.jsonl` | [MCP 调用日志](#mcp-调用日志) | 按设置追加。关闭记录后文件保留，可手动删除 |
| `gui.lock` | 当前数据目录内的桌面实例锁 | 系统在进程退出时释放，空文件可以保留 |
| `redirect-endpoint.json` 和 `login-pending.json` | 主窗口唤起与登录回调交接 | 会话临时文件，不能复制或公开 |

缓存分区是数据分类，两份文件均为明文。不要公开缓存、回调文件、原始请求或包含私人路径的调试截图。

### 图片有效期

磁盘缓存按 [HTTP 缓存规则](https://www.rfc-editor.org/rfc/rfc9111.html#section-4.2)优先采用 `Cache-Control: max-age`，其次采用 `Expires`，两者都未指定时默认 24 小时。`no-store`、`no-cache`、已过期或期限无效的响应不写入磁盘。

单张上限 32 MiB。清理时优先删除最早下载的图片，直到总量不超过 256 MiB。磁盘缓存到期不会自动刷新已显示的图片。

## 配置保护

无法解析的配置会先改名为同目录的 `.json.bad` 备份。若读取或改名失败，本次运行不再写入该文件，
另一个配置文件仍可保存。排除占用或权限问题后重新启动，应用会重新读取配置。

## 单实例

`protocol.rs` 通过文件句柄持有排他锁，复用带随机令牌的本机回调通道。重复启动时通知主窗口并退出，
浏览器回调则转交登录流程。并发启动时等待首个进程公布端点，超时不会另开一个窗口。CLI 与 MCP 不持有 GUI 锁。
演示与真实会话各自持锁。进程通过同一份 `gui.lock` 和回调端点复用窗口，使用不同数据根时各自运行。

## 跨进程同步

CLI 和 MCP 在番组计划确认收藏或章节修改后，通过已有的本机回环端口发送变更。主窗口在下一次界面时钟检查时处理通知，通常间隔 250 毫秒。无需开启调用日志，也不会唤起窗口或再次提交。仅使用同一端点并登录同一账号的实例能同步。

- 修改收藏会更新进度、已加载的收藏分组、搜索结果、时间表标记和当前条目。新增在看或在读时先用缓存生成卡片，再单独补齐该条目的资料和章节。书籍、动画和三次元可以加入进度。
- 修改章节会更新卡片与已打开的章节页。「看到此处」在一次批量写入成功后逐话发送变更，只通知本次更新的章节。通知不传短评、标签或凭据。编辑收藏时按需读取私人字段，已打开的编辑草稿不会被通知替换。
- 发现运行中的 GUI 后，该 CLI 或 MCP 进程停止回写整份缓存，以免覆盖窗口中的更新。切换账号请重启 MCP，长连接不会自动切换其登录身份。
- 本机通知不持久化。窗口关闭、端点不可用或进程使用不同数据根时，下一次启动或手动刷新从服务器拉取。网页与其他设备上的修改也需要刷新。

**离线验收**。启动 `bangumi --demo --page progress`，在演示设置中启用 AI 访问和写操作，保持调用日志关闭。用设置页复制的命令启动 MCP，逐行发送以下请求，依次检查新增卡片、第 24 话已看和移除卡片。

```jsonl
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"set_collection_status","arguments":{"subject":3,"status":"do"}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"set_episode_status","arguments":{"subject":1,"episode":24,"status":"watched"}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"set_collection_status","arguments":{"subject":3,"status":"collect"}}}
```

## MCP 调用日志

开启记录后，每次调用向 `logs/mcp.jsonl` 追加一行 JSON。

| 字段 | 含义 |
| --- | --- |
| `time_ms`、`duration_ms` | 请求处理结束的 Unix 毫秒时间戳和处理耗时（毫秒）。耗时不含写日志和发送回复 |
| `client` | 经检查的客户端自报名称。未提供、超过 64 个字符或未通过检查时为 `null` |
| `operation`、`tool` | 固定操作名。未知操作记为 `unknown`。仅工具调用记录已注册的工具名，其余为 `null` |
| `decision`、`result` | 允许时为 `allowed` 和 `ok` 或 `failed`。拒绝时为 `denied` 和 `not_run` |
| `error` | 成功时为 `null`。失败或拒绝只记录固定类别，如 `tool_failed`、`invalid_arguments`、`write_disabled` |

多个进程通过文件锁依次追加。遇到末行没有换行符的记录，先补分隔符再写新行。设置页仅读取末尾 8 KiB，跳过残缺或无法解析的行。锁持续被占用约 250 毫秒时放弃本次读写，日志写入失败不影响请求结果。

## 写入与恢复

- `store/cache.rs` 独立读取 `cache/user.json` 和 `cache/public.json`。单个分区无法解析时，只有该分区按缓存未命中处理。
- `persist.rs` 每 30 秒检查变化。只复制并编码有变化的分区，在锁外写临时文件并替换，失败分区下次重试。退出时再尝试刷新。两个文件分别原子替换，多个进程同时写同一分区时最后一次写入生效。
- 「清除缓存」与后台写入互斥，清理两个 API 缓存分区和图片，不删除设置、凭据、日志和放送数据。遇到故障先关闭其他客户端和 MCP 进程。
- 检查写入成本可执行 `cargo test -p bangumi-app compare_progress_encoding -- --ignored --nocapture`。它对同一组模拟数据比较同时处理两个分区与只处理用户分区的快照和编码成本，不计磁盘开销。
