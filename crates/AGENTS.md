# 工作区依赖边界

沿用[根目录约定](../AGENTS.md)。允许的直接依赖由 [check_repo.py](../scripts/check_repo.py)
校验。桌面主程序通过 [MCP 库](bangumi-mcp/AGENTS.md)处理 `--mcp`。下层不反向依赖宿主。

| crate | 职责与约束 |
| --- | --- |
| `bangumi-core` | 构造请求、容错解析 API、领域模型、缓存语义与放送数据。保持独立于 UI、操作系统、文件系统与网络执行。保留 `models.rs` 的上游结构。 |
| `bangumi-view-logic` | 依赖 core。导航、布局、排序、格式化、偏好及其联动使用纯逻辑，不引入 GPUI。 |
| `bangumi-app` | 依赖 core 和 view-logic。负责服务编排、会话、平台接口与原子写入。HTTP 代理统一经 `resolve_proxy` 解析，错误统一为 `CoreError`。 |
| `bangumi-mcp` | 复用前三层，提供 MCP stdio 服务、工具与权限检查。 |

演示查询必须为未知 ID 提供合成回退。时间表允许请求公开 API，失败时回退演示周表。
纯逻辑测试随模块维护。跨层测试在 `src-gpui/tests/` 和 `bangumi-mcp/tests/`，使用演示数据。
真实 API 探针保留 `#[ignore]`，仅在需要联网核对时手动运行。
