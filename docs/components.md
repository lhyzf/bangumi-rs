# 组件与图形依赖

宿主路径相对 `src-gpui/src/`。组件实现以 [Argus v0.10.1 的 frontend](https://github.com/Ray-lea/Argus/tree/v0.10.1/src-gpui/src/frontend) 为参照，通用控件使用 GPUI Kit 1.1.0。保留平台字体、行盒与输入度量。

| 维护入口 | 关键约束 |
| --- | --- |
| `resources/theme.json`、`theme/`、`widgets/icons.rs` | 颜色、动效、字号和图标语义集中维护。根视图、Kit 组件与文本测量共享界面字体，MCP 命令、网络请求与响应使用等宽字体。切换字体或语言后刷新全部窗口。缺字按语言回退，设置卡片显示当前字体的覆盖提示。 |
| `app/content_zoom/`、`frontend/shell/caption.rs` | 沿用 Argus v0.10.1 的 `appearance::apply_scale`。Windows 使用上游的 `set_content_zoom`。GPUI 0.3 的 macOS 后端沿用空实现，宿主按窗口叠加显示倍率，反向换算视口、指针和触控板像素增量。AppKit 用原生点定位输入法候选框和窗口按钮，窗口恢复尺寸也保留原生单位。上游覆盖这些路径后可移除适配层，回归见 `src-gpui/tests/content_zoom.rs`。 |
| `frontend/shell/`、`nav_layout.rs` | 页面工具栏沿用 Argus `layout.rs` 的分级测量。两种导航都先将页面选项收纳到「更多」顶部，顶部标签再按需横向滚动。调试按钮按徽章布局窄化为图标，F12 键帽参考 `settings/shortcuts.rs`。 |
| `widgets/icon_motion.rs`、`frontend/shell/page_bar.rs` | 悬停时刷新图标在 620 ms 内旋转一周，更多图标在 320 ms 内放大至 1.14 倍后复位。侧栏折叠按钮的图标保持静止。时序、幅度与 Argus `icon_motion.rs` 一致，减少动效时跳过。 |
| `nav_history.rs`、`scroll_slots.rs` | [滚动位置](alignment.md#导航与滚动位置)按常驻页或临时页的历史记录保存。顶部导航把用户和关于放入「更多」时，仍按常驻页处理。 |
| `frontend/shell/nav.rs`、`nav_layout.rs` | 侧栏沿用 Argus 的 `side_nav.rs`，拖动时跟随指针，向内小于 60 px 收起，向外达到 68 px 展开。松手后用 167 ms 过渡到目标宽度。切换导航位置时也沿用这条曲线，顶部模式的目标宽度为 0，最后 48 px 将图标栏整体滑出。减少动效时直接就位。展开按钮固定。高度不足时用分隔线合并上下菜单，选中标记随菜单滚动。侧栏保留 GPUI 的滚轮、触控板滚动和选中项自动定位，隐藏滚动条且不预留宽度，使图标栏的高亮保持居中。 |
| `assets/artwork.rs`、`frontend/pages/mod.rs`、`widgets/surfaces.rs` | 内嵌五张[插图](../resources)。欢迎和授权过期使用 `welcome`、`err_401`。进度、收藏、时间表空列表的 `empty` 与登录页共用等比缩放规则，最高 490 px。可用宽度随侧栏变化，高度优先留给下方提示。封面和头像缺图或加载失败时分别使用 `err_404` 和 `akkarin`。远程图和占位图共享一个 GPUI 图片源，避免透过透明区域看到占位图。 |
| `assets/logos.rs`、`widgets/surfaces.rs` | 标题栏、关于页和 Windows 可执行文件共用[透明图标](../resources/icons)。按实际像素从 16、24、32、48、256 中选择能覆盖目标的最小原图。MSIX 和 macOS 的图标来源见[渠道说明](windows.md#应用图标)和[发布手册](release.md)。 |
| `bangumi-app/src/image_cache.rs` | `image` 关闭默认功能。JPEG 用于 Bangumi 封面，PNG、GIF、WebP、ICO、BMP 与 GPUI 的 Windows 依赖共用。macOS 平台依赖还会启用 TIFF、PNM 等编解码器。用 `cargo tree --locked -i image -e features --target <目标>` 核对最终集合。 |
| `widgets/buttons.rs`、`inputs.rs`、`forms.rs` | 按钮层级、字体与输入状态统一，长文本需要在窄窗复测。占位符仅为示例时，沿用 Argus 的 `labelled_text_field`，将本地化字段名提供给读屏软件。 |
| `widgets/surfaces.rs` | 通知沿用 Argus 的尺寸与进出动效。按 GPUI 的首行行高居中图标，再将图标与正文整体对齐关闭按钮，避免小字号的单行消息偏上。 |
| `frontend/toasts.rs`、`toast_layout.rs` | 对照 Argus `dialogs/toasts.rs`，用同帧测得的页脚位置避让对话框按钮。通知保持在对话框上方、下拉列表下方。滚动区为标题栏按钮预留 32 px。多条通知从最新一条看起，单条长消息从开头看起。普通页面仍在菜单下方绘制通知。 |
| `widgets/toggle.rs`、`segmented.rs`、`select.rs`、`spin.rs` | 自定义滑块、开关和下拉保留按压、过渡与键盘操作。上游提供同等行为时可替换。 |
| `widgets/select.rs`、`state.rs` | 对应 Argus v0.10.1 的下拉列表层级。列表附在触发器上，布局时从 Kit 读取所属层，只有对话框内的列表升至顶层。切换对话框会清除原有列表及其退场状态。收起动画结束或减少动效时停止绘制。 |
| `widgets/modal.rs`、`edges.rs`、`menus.rs` | 弹出面采用 8 px 圆角、1 px 实线边框，无阴影。菜单高于可用空间时复用 GPUI 滚动容器，键盘焦点随选项滚动。对话框用 `WindowExt::open_dialog` 注册，由 Kit 管理遮罩点击、Escape 与焦点。标题栏按钮通过 `deferred` 保持可用。页脚参考 `dialogs/frame.rs`。自管退出动画期间，内容和页脚沿用 Kit 退场时的输入遮挡，避免重复提交。弹层缩放只改绘制变换，避免布局漂移。 |
| `widgets/scrollbar.rs`、`group_sticky.rs`、`zoom_picker.rs` | 自绘滚动条负责滑行和吸顶协调。语义缩放选组直接设置偏移，保留视图过渡。 |
| `widgets/loading.rs`、`frontend/pages/dialogs/collection_edit.rs` | 收藏面板缩放时，Kit 的 SVG 旋转中心会随角度偏移。仅此处复用 Argus v0.10.1 `frontend/widgets.rs::spinner` 的路径绘制方式，在遮罩中心绘制 Kit `Loader` 的八条短线。保留 40 px 尺寸、800 ms 周期、前景色和减少动效设置。上游修复嵌套变换后可换回 Kit `Spinner`。 |
| `frontend/pages/progress/card.rs`、`input.rs` | 宽窄两种进度卡片在书名下方和操作行上方都不加固定边距。右栏撑满卡片内容区，弹性留白将操作行推到底部，右下角按钮距卡片右边和底边均为 5 px。封面下的进度条计入内容高度。书籍的两个输入框间隔 1 px，章、卷共用各列宽度。 |
| `frontend/pages/calendar/`、`calendar.rs` | 下拉按钮打开 `PopupMenu`，组头不可选。单选项沿用收藏分类的 `selection_mark`，底色跟随指针和键盘焦点。分组复用吸顶与语义缩放，按收藏状态或排序浏览时副标题保留星期。按放送日与条目 ID 标识卡片。[排序规则](alignment.md#时间表顺序) |
| `frontend/pages/detail/`、`episode/` | 行内高亮参考 `frontend/inline.rs` 并采用 Kit 的 SelectableText。见[文字与权限边界](alignment.md)。 |
| `frontend/pages/episode/mod.rs`、`rating.rs` | 章节页标题独占封面右侧的第一行，用满评分图上方的空间后再换行。日期和评分在标题下方并排，空间不足时评分另起一行。分布图柱宽 10 px、间隔 8 px，刻度居中，列宽不随数字位数变化。 |
| `frontend/pages/settings/`、`locales/` | 分组、搜索和双语描述同步维护。仅在设置搜索中将俄文 е 和 ё 视为同一个字母。设置卡片沿用 Argus `setting_frame` 的 `layer` 背景和 `stroke` 描边，标题继承基础字号，说明使用 12 px 基准。封面形状用 Kit 的 `Square` 与 `RectangleVertical`。AI 访问显示本地授权与最近活动，调试组排在其后。 |
| `network_debug/` | 仅开发构建。窗口与预览参考 `frontend/monitors.rs`，虚拟列表和另存为用 Kit 与系统对话框。大正文分页，方向键在筛选结果中移动。[操作指南](network-debug.md) |

## 字号与字重

[布局层](../crates/bangumi-view-logic/src/layout.rs)按有效宽度选取 `TextSize`，由[主题层](../src-gpui/src/theme/typography.rs)换算成 GPUI 逻辑像素。固定用途直接调用 `theme::body()` 等函数，响应式布局使用 `theme::text_size(role)`。绘制、测宽和截断判断共用字号与字重。

| 角色 | 默认字号（px） | 用途 |
| --- | ---: | --- |
| `Micro` | 10 | 评分分布刻度 |
| `Caption` | 12 | 说明、标签、菜单分组、提示和状态栏 |
| `Body` | 13 | 导航、菜单、按钮、输入框和设置项名称 |
| `Content` | 14 | 简介、讨论正文、人物原名和章节按钮 |
| `Subtitle` | 16 | 分组、讨论、搜索结果和弹出面板的小标题 |
| `Title` | 20 | 页面、对话框、详情页原名和常规卡片标题 |
| `Headline` | 24 | 章节页条目标题、关于页品牌名和窄窗评分 |
| `Display` | 48 | 常规章节页评分 |

沿用 Argus 的缩放公式 `设计字号 × 用户基准字号 ÷ 13`。基准字号可选 11～20 px，默认行高为字号的 1.4 倍，保留 GPUI 的小数度量。正文使用常规字重（400），标题、按钮与选中导航使用 `LABEL_WEIGHT`（500）。控件间距独立于字号，界面缩放另行生效。

有效宽度为窗口宽度减去侧栏占用宽度。卡片在 420 px 以下用 16 px 标题和 12 px 辅助文字，其余使用 20 和 14 px。书籍进度卡片的 `Chap.`、`Vol.`、输入数字和总数都用卡片辅助字号，章节页的阅读进度编辑框沿用正文字号。搜索结果标题始终为 16 px。

章节页在 400 px 以下使用 16 px 标题、24 px 评分和 12 px 辅助文字，评分下边距为 4 px。其余使用 24 px 标题、48 px 评分、16 px 评价和 14 px 日期、人数及收藏统计，评分下边距为 15 px。达到 600 px 时显示评分分布图。

## 后台帧率排查

在 Windows 上使用同一构建、窗口大小和演示数据，分别在重启应用后验证「后台窗口低功耗」的开关状态。
只开一个演示窗口，让另一个应用保持前台，确保演示窗口部分可见。先静置，再连续滚动设置页。
使用独立 PowerShell 会话采集上游的时钟和呈现记录，退出应用后关闭该会话。

```powershell
$env:ARGUS_GPUI_DIAGNOSTICS = '1'
$env:ARGUS_GPUI_FRAME_TRACE = '1'
.\target\debug\bangumi.exe --demo --page settings |
    Select-String -Pattern '^\{"event":"gpu-frame-(clock|trace)"' |
    ForEach-Object { $_.Line } | Set-Content -Encoding utf8 target/frame-clock.jsonl
```

`gpu-frame-clock` 的 `source` 标明当前时钟。若出现 `compositor-timeout`，GPUI 已从合成器时钟切换到
`DwmFlush`。判断瓶颈要看连续滚动期间的实际间隔，单凭切换事件无法判定帧率。

`gpu-frame-trace` 的 `records` 每项为 `[阶段, 时间戳, 值]`。同一阶段的相邻时间戳之差除以 10,000 即为毫秒。
记录按 512 项成批输出，尾批可能缺失。排除静止时段，不把空闲间隔计入动画。

| 阶段 | 含义 |
| --- | --- |
| 0 | Windows 帧时钟返回。值的低位表示是否使用本地调度，右移一位是原生等待耗时，单位为微秒。 |
| 1 | 窗口开始处理绘制请求。应用限帧可能推迟本次绘制。 |
| 4 | D3D11 呈现调用返回。只统计值为 1 的成功提交，提交次数不能代表显示器实际显示的帧数。 |

若阶段 0 的等待本身已经变长，增加绘制请求也可能只会增加忙碌的交换链重试。
若时钟稳定且阶段 4 变慢，再对照 `app::FramePolicy`、GPUI 的 `minimum_frame_interval` 与绘制耗时。
升级时对照 `gpui_platform_windows/src/vsync.rs`、`events.rs` 与 `gpui_renderer_d3d11/src/frame_trace.rs`、`argus_renderer.rs` 核对阶段定义。

## 为什么保留 vendor

三个 GPUI 0.3.0 快照一起同步，包含 Windows 连续动画的帧消息、DirectWrite 回退表复用和 D3D11 局部重绘修复。补丁细节见各目录的 `ARGUS-PATCHES.md`。Argus 使用 Windows 专用启动入口，本项目保留 Kit 的跨平台入口。远程封面、头像和开发版响应预览还需要 JPEG 等解码器，由 `bangumi-app` 的 `image` 依赖提供。

宿主通过工作区的 `[patch.crates-io]` 使用以下能力。

| 使用处 | 依赖能力 |
| --- | --- |
| `graphics.rs` | WindowsAdapterTarget、WindowsGraphicsRequest 和适配器选择 |
| `theme/motion.rs`、`widgets/scrollbar.rs` | smooth_scroll、glide_to、wheel_target |
| `widgets/modal.rs`、`frontend/overlays.rs` | OverlayFade、LiveTransformValue、paint_transform |

三个 crate 作为一组跟随上游同步。升级时检查锁文件和实际编译来源，执行 `cargo check -p bangumi`，再验证两平台的滚轮连续性、弹层定位、切页、DPI、显卡切换、空闲功耗与前后帧时间。许可核对与技术验证分开处理。
