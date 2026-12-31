# CLI 与 MCP

| 渠道 | CLI | MCP（stdio） |
| --- | --- | --- |
| Windows ZIP | `bangumi-cli.exe` | `bangumi-cli.exe mcp` |
| [Windows 商店版](windows.md) | 无 | `bangumi.exe --mcp` |
| macOS | `bangumi --cli` | `bangumi --mcp` |

下文将 CLI 入口简写为 `bangumi-cli`。macOS 上的第一个参数必须是 `--cli`，如 `/Applications/Bangumi.app/Contents/MacOS/bangumi --cli --demo progress`。
从源码运行时，用 `cargo run --locked -p bangumi-cli --` 替换 `bangumi-cli`。

```sh
bangumi-cli help
bangumi-cli --demo progress
bangumi-cli --demo search 迷宫饭 --type anime
bangumi-cli --demo air-sites 1
bangumi-cli --demo subject 1 --include-air-sites
bangumi-cli --demo ep-set 1 5 watched
bangumi-cli --demo ep-seen-through 6 4
```

数据命令向标准输出写一个 JSON 值，失败时向标准错误输出 JSON 并返回非零退出码。
个人进度、收藏和写操作需要登录。先启动对应渠道的桌面端，点击「登录」，在浏览器完成授权并返回应用。
在同一用户、同一数据目录下运行 `bangumi-cli whoami` 可核对会话。CLI 和 MCP 不接收令牌，也不发起登录。
登录、注销或切换账号后，请重新连接 MCP。不带 `--demo` 的写操作会修改真实账户。

在「设置 → AI 访问」启用 MCP，将复制的启动命令填入客户端的 stdio 配置。演示命令带 `--demo`，使用独立的权限和日志。
每次工具调用前重读设置。需要写入时，由用户手动开启「设置 → AI 访问 → 允许写操作」。
客户端不得编辑 Bangumi 配置或改用其他途径绕过拒绝。MCP 权限只约束 MCP 工具。
如客户端还能执行命令或写本机文件，请在客户端另行限制对应用配置和数据目录的访问。

开启「记录调用日志」后，可从同一行打开 [`logs/mcp.jsonl`](data-layout.md#mcp-调用日志) 所在文件夹。日志按行记录操作、已注册工具、权限决定、耗时、结果和错误类别，不包含参数、回复或错误原文。停留在设置页时，
「访问状态」每两秒刷新最近一次 MCP 活动的客户端、时间和结果。名称来自客户端在 `initialize` 中声明的
`clientInfo.name`，通过检查后直接显示。`clientInfo.title` 和版本号不参与显示，也不写入日志。
名称仅供辨认，不能证明客户端身份或在线状态。名称为空或未通过检查时显示「未知客户端」。

同一数据目录、同一账号下，CLI 和 MCP 成功修改收藏或章节后会[通知已打开的桌面窗口](data-layout.md#跨进程同步)。
同步独立于调用日志。更换应用渠道后请从设置页重新复制启动命令。

| 权限 | 工具 |
| --- | --- |
| 读取 | `get_overview`、`get_progress`、`list_collections`、`get_calendar`、`search_subjects`、`get_subject`、`get_air_sites`、`get_cache_size` |
| 另需启用写入 | `set_episode_status`、`mark_episodes_watched_through`、`set_collection_status` |

### 批量标记看到此处

调用 `mark_episodes_watched_through` 只标记同一章节类型中从开头到目标位置（含目标）的未标记章节，保留看过、想看和抛弃的记录。指定本篇时不会连带修改特别篇。

| 指定方式 | MCP 演示参数 | CLI 演示命令 |
| --- | --- | --- |
| 按集数 | `{"subject":6,"episode":4}` | `bangumi-cli --demo ep-seen-through 6 4` |
| 按章节 ID | `{"subject":6,"episode_id":6004}` | `bangumi-cli --demo ep-seen-through 6 --episode-id 6004` |

两种方式只能选一种。集数重复时，先用 `get_subject` 查看 `episodes`，再传入目标的 `episode_id`。执行前重新读取账户进度，确认后一次提交并通知桌面。结果中的 `ep_id` 是目标，`updated` 和 `ep_ids` 分别是本次更新数量和章节 ID 列表。没有待标记章节时返回 0 和空列表，不提交写请求。

### 查询放送站点

在「设置 → bangumi-data 数据」开启「使用 bangumi-data」和「显示番剧放送网站」。
首次使用时点「检查更新」下载数据集，在「设置站点…」中选择平台并排序。
查询放送站点无需开启写权限。

| 需求 | MCP 工具 | 演示参数 |
| --- | --- | --- |
| 只查站点，跳过条目详情请求 | `get_air_sites` | `{"id":1}` |
| 同时查详情、章节和站点 | `get_subject` | `{"id":1,"include_air_sites":true}` |

两种查询都按设置顺序返回 `air_sites`，每项包含站点标识 `key`、名称 `name`、链接 `url` 和
资源搜索标记 `is_resource`。开启「B站链接使用客户端打开」后，若本地没有对应的 `season_id`，应用会向哔哩哔哩查询。
解析成功返回 `bilibili://` 链接，失败时保留网页链接。查询不会自动打开链接。
资源搜索链接不能证明站点收录了作品，实际播放还可能受地区和会员资格限制。

| `air_sites_status` | 含义 |
| --- | --- |
| `ok` | 返回了至少一个可用格式的链接 |
| `disabled` | 数据集或放送站点开关已关闭 |
| `dataset_unavailable` | 本地数据集不存在、为空或无法解析 |
| `unmatched` | 数据集中未匹配到该条目 ID |
| `no_links` | 已匹配条目，但启用的站点没有可返回的链接 |

省略 `include_air_sites` 或设为 `false` 时，`get_subject` 不查询站点，也不附加这两个字段。
