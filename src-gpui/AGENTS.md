# GPUI 宿主和界面

沿用[根目录约定](../AGENTS.md)。具体控件入口与偏离原因见[组件表](../docs/components.md)。

## 状态与页面

- 状态在 `src/state.rs`，动作和任务在 `src/actions.rs`。经 `View::dispatch` 进入 `reduce/`，
  再由 `frontend/` 绘制。后台任务保留 `spawn_job` 的 panic 护栏。
- 页面切换、返回、前进及鼠标侧键共用派发路径。历史、滚动位置和临时页签由
  `bangumi_view_logic::nav_history` 管理。同一页面的不同实例有独立滚动位置和草稿。
- `frontend/shell/` 组装标题栏、导航、页面栏与状态栏。窗口置顶仅在有平台实现时显示。
  页面按职责拆入 `frontend/pages/`，共享构件放 `widgets/`。优先 `pub(super)`，
  仅跨层装配入口放宽至 `pub(in crate::frontend)`。
- 图标语义集中在 `widgets/icons.rs`，按枚举键控的 `icon_motion` 除外。几何常量靠近组件，
  可独立测量的布局、菜单键盘逻辑与运动曲线放在 `bangumi-view-logic`。
- GPUI 0.3 的 macOS 后端未实现 `set_content_zoom`，由 `app/content_zoom/` 在窗口边界换算坐标。
  页面使用 GPUI 的内容坐标。上游支持后核对跨屏、指针、输入法和窗口恢复，再移除适配。

## 动效和弹层

- 对照 Argus 对应构件，复用 `theme/motion.rs`。滑块和切页使用 250 ms 过渡。
  页面从首个呈现帧计时，顶导航位移 32 px，侧导航 24 px，不淡入。尊重减少动效设置。
- 交互高亮用滑块或填充。悬停和按下不额外引入强调色。Toast 使用稳定 ID，悬停暂停计时，
  错误等待手动关闭。空闲时不保持重绘循环。
- 飞出面复用 `widgets/edges.rs::flyout_face`。模态使用 Kit Dialog 和 `widgets/modal.rs`，
  缩放与位移走 `paint_transform`，避免改变布局导致定位漂移。菜单模型由 reducer 组装，
  `widgets/menus.rs` 绘制，下拉选择走 `widgets/select.rs`。
- 核对同帧 ID、窄窗、不同 DPI、键盘操作和弹层边界。演示命令与性能验证见[贡献指南](../CONTRIBUTING.md)。
