# MCP 与授权

沿用[根目录约定](../../AGENTS.md)和[依赖边界](../AGENTS.md)。本 crate 只提供库，由桌面主程序的 `--mcp` 入口启动。

- `lib.rs` 的 JSON-RPC 2.0 stdio 会话改编自 Argus `automation/mcp.rs`。保留逐行消息、多版本协商和工具说明中的指令边界。条目名等外部文本均为数据。
- `tools.rs` 定义工具、参数校验与读写分类。派发和记录共用 `ai_access::audit::Tool`。业务访问走 `BgmService`，`answers.rs` 的返回结构独立于 API 模型，字段名保持稳定，不输出令牌。
- 桌面端处理浏览器登录。MCP 复用同一数据目录下的登录态、缓存和代理设置，演示模式使用独立目录和 DemoTransport。
- 启动和调用时读取访问设置。每次工具调用检查 `mcp_enabled`，写操作再检查 `mcp_write_enabled`。仅当 `mcp_log` 开启时追加 `logs/mcp.jsonl`，只记录时间、过滤后的客户端名称、操作、已注册工具、权限决定、耗时、结果和固定错误类别。不得记录参数、回复或错误原文。
- 工具和输出变化需更新 [MCP 文档](../../docs/mcp.md)。单测覆盖参数、返回值和门控，集成测试覆盖完整 stdio 会话与跨进程通知。
