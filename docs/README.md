# 维护指南

| 要做的事 | 入口 |
| --- | --- |
| 运行、配置 OAuth、验证和提交代码 | [贡献指南](../CONTRIBUTING.md) |
| 配置命令行和 MCP、确认工具权限与返回值 | [CLI 与 MCP](cli.md) |
| 查看开发版请求记录、复现错误和大响应 | [网络调试](network-debug.md) |
| 理解功能和限制，复现边界场景 | [功能基线](alignment.md) |
| 查找控件、动画与窗口逻辑，升级 GPUI | [组件与依赖](components.md) |
| 检查设置、缓存、日志和跨进程同步 | [本地数据](data-layout.md) |
| 发布 GitHub 版本、下载商店包 | [发布手册](release.md) · [Windows 渠道](windows.md) |

## 从一次操作找代码

- `src-gpui/src` 负责原生窗口和交互。`actions.rs` 定义动作，`reduce/` 更新状态并派发后台任务，`frontend/` 渲染结果。页面不直接访问网络或磁盘。
- `crates/bangumi-view-logic` 存放纯函数和界面状态逻辑。布局、排序、导航和键盘行为可以离线测试。
- `crates/bangumi-app` 负责服务、传输、持久化、登录和系统集成。`crates/bangumi-core` 提供 API 模型、解析和缓存语义。
- `crates/bangumi-cli` 提供 JSON 命令行和 MCP stdio 服务，与桌面端共用应用服务。
- `locales/` 存放中英文文案，`resources/` 存放主题、术语和应用素材。改动后运行 `python scripts/check_repo.py`。

## 维护节奏

每次变更同步受影响的行为说明和回归样例。Windows 的 Other I/O 包含设备控制等流量，核对缓存写入还需对照落盘文件、写入计数与编码耗时。

升级图形依赖时一起检查三份上游快照、补丁记录、锁文件和声明。发布时按版本归档更新日志。
