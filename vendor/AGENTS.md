# vendored GPUI 的代理须知

沿用仓库根目录的规则。**`vendor/**` 是 Argus 的逐字节拷贝，不做任何风格改动**——
这保证后续同步上游（Argus 的 vendor 更新）时可直接重新拷贝整个目录。

- 当前快照来自 **Argus v0.10.1**，对应 GPUI Kit 1.1.0 所依赖的官方 GPUI 0.3.0：
  `vendor/gpui`、`vendor/gpui_platform_windows`、`vendor/gpui_renderer_d3d11`
  分别对应 Argus 的同名目录；同步 = 先把 Argus 参考切到目标发布标签，再用其目录
  整体覆盖（diff 应为空），不要在这里修 bug 或改样式。
- 官方 GPUI 0.3.0 把 Direct3D 11 渲染器拆成了独立的 `gpui_renderer_d3d11`；三个包各有
  自己的 `ARGUS-PATCHES.md`，不要漏拷或漏读。
- 需要 gpui 行为变更时：先看 Argus 是否已在其 vendor 里打过补丁（其
  `vendor/*/ARGUS-PATCHES.md` 记录全部补丁）；有则随同步获得，无则在应用层
  workaround 并在 `src-gpui/AGENTS.md` 的相应条目注明。
- 根 `Cargo.toml` 的 `[patch.crates-io]` 将 crates.io 的 `gpui`、`gpui_platform_windows`、
  `gpui_renderer_d3d11` 整体替换为这三个目录；
  改 patch 表会影响全workspace，动前先读构建是否全绿。
- vendored 代码的测试在各包的 `tests/`，不纳入我们 CI 的必跑集合；
  我们自己的行为测试写在 `src-gpui/tests/` 侧。
