//! The navigation: the side rail and the top tab strip, aligned to Argus
//! `layout.rs:242-780` — 36 px side entries 4 px apart under a 36 px
//! collapse toggle, text-measured tab widths that reserve the selected
//! weight, 3×16 / 16×3 selection marks gliding on `transition_slow`, and
//! the width splitter of `:169-241` (drag / arrows / Home / End / double
//! click, remembered in `preferences.json`).

use super::*;
use bangumi_view_logic::nav_layout::{self, SIDE_ENTRY_HEIGHT, SIDE_GAP};
use gpui_kit::DispatchPhase;
use gpui_kit::base::ElementExt;
use gpui_kit::base::motion::MotionStatus;

impl View {
    /// The side navigation (Argus `Desktop::navigation`, top = false):
    /// a 36 px collapse toggle, the entries (and the temporary one after its
    /// divider), the bottom group, and the width splitter at the edge.
    pub(in crate::frontend) fn sidebar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let collapsed = self.nav_collapsed_now();
        let (left, width) = nav_layout::side_pane_bounds(self.visible_side_nav_width(window));

        // Entry order for the marker glide: the four pages, the temporary
        // page after its divider, then the bottom group.
        let temp = self.app.temp_tab().filter(|page| page.is_temp());
        let pages = Page::NAV.into_iter().chain(temp).chain(Page::BOTTOM);
        let selected = pages
            .clone()
            .position(|page| page == self.app.page)
            .unwrap_or(0);
        let names = pages
            .map(|page| {
                let label = page.title();
                let measured = if width > nav_layout::NAV_RAIL {
                    theme::label_width(&label, theme::body(), window, cx).as_f32()
                } else {
                    0.
                };
                (page, label, measured)
            })
            .collect::<Vec<_>>();
        let widest = names
            .iter()
            .map(|(_, _, measured)| *measured)
            .fold(0., f32::max);
        let key = names[selected].0.key();
        let content_h = (window.viewport_size().height
            - window.pixel_snap(theme::dimension("toolbarHeight")))
        .as_f32();
        let menu = nav_layout::side_menu(selected, key, content_h, temp.is_some(), |length| {
            window.pixel_snap(px(length)).as_f32()
        });
        let merged = menu.bottom_margin.is_none();
        // While the window resizes the mark tracks its target 1:1 (zero
        // duration): the keyed transition restarts its 250 ms tween on
        // every target change, so a gliding mark trails a dragging frame
        // edge by a full duration. Page switches keep the slow glide.
        let policy = if self.viewport_resized {
            gpui_kit::base::motion::Transition::new(Duration::ZERO)
        } else {
            theme::transition_slow(cx)
        };
        let mark_y = gpui_kit::base::motion::transition(
            "nav-marker-side",
            menu.marker_y,
            policy,
            window,
            cx,
        );

        let labels = nav_layout::side_labels(width, widest);

        let nav = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .w(px(width))
            .ml(px(left))
            .px(theme::dimension("navInset"))
            .pb(px(nav_layout::SIDE_BOTTOM_INSET))
            .gap(px(SIDE_GAP))
            .relative()
            // Argus keeps the menu glyph still while the rail changes width.
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .relative()
                    .h(px(SIDE_ENTRY_HEIGHT))
                    .px(px(12.))
                    .rounded(px(4.))
                    .text_color(p.muted)
                    .child(gpui_kit::component::Icon::new(NAV_COLLAPSE).size(px(16.)))
                    .dispatch_on_named("nav-toggle", Action::ToggleNavCollapse, cx)
                    .hover(move |s| s.bg(p.hover).text_color(p.ink))
                    .active(move |s| s.bg(p.press))
                    .aria_expanded(!collapsed)
                    .tooltip({
                        let expanded = !collapsed;
                        move |window, cx| {
                            crate::widgets::tooltip(
                                theme::label(if expanded {
                                    "shell.nav.collapse"
                                } else {
                                    "shell.nav.expand"
                                }),
                                window,
                                cx,
                            )
                        }
                    }),
            );

        // Like Argus navigation, keep the toggle outside the scroller.
        // Reveal a newly selected row or a row displaced by a height change,
        // but allow the user to scroll away from it between those changes.
        let scroll = window.use_keyed_state("page-navigation-side-scroll", cx, |_, _| {
            (ScrollHandle::new(), Cell::new(None))
        });
        let (handle, last_layout) = scroll.read(cx);
        let layout = Some((self.app.page, temp, content_h, window.scale_factor()));
        if last_layout.replace(layout) != layout && merged {
            handle.scroll_to_item(menu.selected_child);
        }
        // Keep the full row width in short windows. Reserving a scrollbar
        // gutter would shift the highlight off the centre of the icon rail.
        let mut entries = div()
            .id("nav-entries")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(SIDE_GAP))
            .overflow_hidden()
            .when(merged, |column| {
                column.overflow_y_scroll().track_scroll(handle)
            });
        let divider = || {
            div()
                .flex_shrink_0()
                .w_full()
                .h(px(nav_layout::TEMP_DIVIDER_SLOT))
                .px(px(8.))
                .flex()
                .items_center()
                .child(div().w_full().h(px(1.)).bg(p.card_border))
        };
        let entry = |item, cx: &mut Context<Self>| {
            Self::nav_entry(&p, item, self.app.page, labels, window, cx)
        };
        let mut names = names.into_iter();
        for item in names.by_ref().take(Page::NAV.len()) {
            entries = entries.child(entry(item, cx));
        }
        if temp.is_some()
            && let Some(item) = names.next()
        {
            entries = entries.child(divider()).child(entry(item, cx));
        }
        if merged {
            entries = entries.child(divider());
        }
        for (index, item) in names.enumerate() {
            let row = entry(item, cx).when(index == 0, |row| {
                row.mt(px(menu.bottom_margin.unwrap_or(0.)))
            });
            entries = entries.child(row);
        }
        // Share both the scroll translation and the clip with the entries.
        let entries = entries.child(
            div()
                .absolute()
                .left_0()
                .top(px(mark_y))
                .w(px(3.))
                .h(px(16.))
                .rounded(px(2.))
                .bg(p.accent),
        );
        nav.child(entries)
            .when(left == 0. && !self.navigation_at_top(window), |nav| {
                nav.child(self.nav_splitter(window, cx))
            })
            .into_any_element()
    }

    /// Keep a clipped name accessible even when no letter fits beside the icon.
    fn nav_entry(
        p: &Palette,
        (page, label, measured): (Page, String, f32),
        current: Page,
        labels: nav_layout::SideLabels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let icon = Self::page_icon(page);
        let selected = current == page;
        let shown = if labels.opacity == 0. {
            None
        } else if measured <= labels.available {
            Some(SharedString::from(label.clone()))
        } else {
            let run = theme::text_run(
                &label,
                if selected {
                    theme::LABEL_WEIGHT
                } else {
                    FontWeight::NORMAL
                },
                cx,
            );
            gpui_kit::gpui::shape_single_line_truncated(
                label.clone().into(),
                &run.font,
                theme::body(),
                std::slice::from_ref(&run),
                Some(px(labels.available)),
                "…",
                gpui_kit::gpui::TruncateFrom::End,
                window,
                cx,
            )
            .map(|(line, _)| line.text)
            .filter(|text| !text.is_empty() && text.as_ref() != "…")
        };
        let needs_tip = shown.as_deref() != Some(label.as_str()) || labels.opacity < 1.;
        let hover = p.hover;
        let press = p.press;
        let hover_strong = p.hover_strong;
        let control = format!("nav-entry-{label}");
        div()
            .flex()
            // Fixed-height rows: a short pane scrolls the column instead of
            // compressing the rows the marker arithmetic counts (Argus
            // `layout.rs:428-430` keeps `flex_shrink_0` on every entry).
            .flex_shrink_0()
            .items_center()
            .gap(px(labels.gap))
            .relative()
            .h(px(SIDE_ENTRY_HEIGHT))
            .pl(px(12.))
            .rounded(px(4.))
            .bg(if selected {
                hover_strong
            } else {
                Hsla::transparent_black()
            })
            .hover(move |s| {
                s.bg(if selected { hover_strong } else { hover })
                    .text_color(p.ink)
            })
            .text_color(if selected { p.ink } else { p.muted })
            .child(
                // The glyph stands centred in its 16 px slot (Argus
                // `layout.rs:572-578`): a bare `IconName` draws at the
                // inherited text size and would sit off the slot's centre.
                div()
                    .w(px(16.))
                    .h(px(16.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::widgets::moving_icon(&control, icon, None, cx)),
            )
            .when_some(shown, |d, text| {
                d.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(theme::body())
                        .when(selected, |d| d.font_weight(theme::LABEL_WEIGHT))
                        .opacity(labels.opacity)
                        .child(text),
                )
            })
            // The pointer anywhere on the row sets its glyph moving (Argus
            // `icon_motion.rs:277-305` `icon_probe`).
            .child(crate::widgets::icon_probe(&control, icon, cx))
            .dispatch_on(Action::Navigate(page), cx)
            .aria_label(label.clone())
            .when(needs_tip, |d| {
                d.tooltip(move |window, cx| crate::widgets::tooltip(&label, window, cx))
            })
            // Pressed, the chosen entry keeps its stronger fill (Argus
            // `layout.rs:445-451`).
            .active(move |s| s.bg(if selected { hover_strong } else { press }))
    }

    /// The icon of a page (the semantic allocation table, `widgets::icons`).
    fn page_icon(page: Page) -> IconName {
        match page {
            Page::Progress => NAV_PROGRESS,
            Page::Collection => NAV_COLLECTION,
            Page::Calendar => NAV_CALENDAR,
            Page::Search => NAV_SEARCH,
            Page::Episode => NAV_EPISODE,
            Page::Detail => NAV_DETAIL,
            Page::Settings => NAV_SETTINGS,
            Page::User => NAV_USER,
            Page::About => NAV_ABOUT,
            _ => NAV_LOGIN,
        }
    }

    /// Whether the top tabs show only their icons at the level drawn (Argus
    /// `layout.rs:1599-1607` `bar_state`): the `ICONS` level, top navigation
    /// only.
    fn top_tabs_icons(&self, window: &Window) -> bool {
        self.navigation_at_top(window) && self.bar_level() >= nav_layout::ICONS
    }

    /// Top-mode tabs: text-measured widths that reserve the selected weight
    /// (Argus `layout.rs:254-268,544-566`), so choosing a tab never moves
    /// its neighbours, and the 16 × 3 underline gliding underneath.
    pub(in crate::frontend) fn top_tabs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette();
        let mut entries: Vec<(Page, bool)> = vec![];
        // The top strip carries the four main pages only (`Page::NAV`).
        // 用户/设置/关于 are not tabs: they stay in the side rail's bottom
        // group and, in both navigation modes, in the More menu — so on
        // those pages no tab is chosen and the underline is not drawn.
        for page in Page::NAV {
            entries.push((page, self.app.page == page));
        }
        // The lingering temporary tab joins the strip after a divider.
        let temp = self.app.temp_tab();
        let selected = entries
            .iter()
            .position(|(_, s)| *s)
            .or_else(|| (temp == Some(self.app.page)).then_some(entries.len()));
        // The strip's tracked children are its tab faces first — the
        // divider slot and the underline marker sit after them — so this
        // is the chosen tab's child index for the scroll reveal below. A
        // page outside the strip (用户/设置/关于) has no tab to reveal.
        let reveal_index = selected.map(|selected| {
            if temp.is_some() && selected == entries.len() {
                entries.len() + 1
            } else {
                selected
            }
        });
        // Widths are measured in `LABEL_WEIGHT`: the resting tab reserves it
        // invisibly (below), so the numbers agree frame to frame.
        let measure = |title: &str| theme::label_width(title, theme::body(), window, cx).as_f32();
        let spacing = 12.;
        let mut named = nav_layout::tab_widths(
            &entries
                .iter()
                .map(|(page, _)| measure(&page.title()))
                .collect::<Vec<_>>(),
            spacing,
        );
        if let Some(temp) = temp {
            named.push(measure(&temp.title()) + 2. * spacing);
        }
        // Short of room (compact `ICONS`) the tabs show only their icons; in
        // between they morph: the widths ease from the names' to the icons'
        // as the names fade out and the icons in (Argus `layout.rs:269-325,
        // 489-527` — the widths on `transition_slow`, the fades on its
        // linear twin so the glyphs do not swap within two frames).
        let icon_tab = f32::from(window.rem_size()) + 2. * spacing;
        let (morph, fade, morphing) = {
            let target = if self.top_tabs_icons(window) { 1. } else { 0. };
            let eased = theme::transition_slow(cx);
            let linear = theme::transition_slow(cx).ease(|t| t);
            let mut sample = |id: &'static str, policy| {
                let motion =
                    gpui_kit::base::motion::transition_with_status(id, target, policy, window, cx);
                match motion.status {
                    MotionStatus::Delayed | MotionStatus::Running => {
                        (motion.value.clamp(0., 1.), true)
                    }
                    _ => (target, false),
                }
            };
            let (morph, easing) = sample("page-navigation-icons", eased);
            let (fade, fading) = sample("page-navigation-icons-fade", linear);
            (morph, fade, easing || fading)
        };
        let widths: Vec<f32> = named.iter().map(|w| w + (icon_tab - w) * morph).collect();
        let centers = nav_layout::tab_centers(&widths, 2., temp.map(|_| entries.len()));
        let marker_w = f32::from(theme::dimension("navigationIndicatorWidth"));
        let marker_h = f32::from(theme::dimension("navigationIndicatorHeight"));
        // No chosen tab (a 用户/设置/关于 page) draws no underline; the
        // keyed transition keeps the last tab position for the return.
        let mark_x = selected.map(|selected| {
            gpui_kit::base::motion::transition(
                "nav-marker-top",
                nav_layout::underline_x(centers[selected], marker_w),
                theme::transition_slow(cx),
                window,
                cx,
            )
        });

        let icons = !morphing && morph >= 1.;
        // One tab face in three shapes: named (the selected weight
        // reserved), icon-only, or the morph between them.
        let make_tab = |title: String,
                        icon: IconName,
                        is_selected: bool,
                        index: usize,
                        action: Action,
                        cx: &mut Context<Self>|
         -> Stateful<Div> {
            let hover = p.hover;
            let hover_strong = p.hover_strong;
            let press = p.press;
            let control = format!("nav-tab-{title}");
            let face = div()
                .flex()
                // Measured-width tabs never compress (Argus `Tab` keeps
                // `flex_shrink_0`, `layout.rs:428`): the underline's
                // `nav_layout::tab_centers` arithmetic counts every tab
                // and the divider slot at their full widths, so a strip
                // squeezed anywhere would drag the mark off its tab
                // (the narrow-window divider was squeezed and the
                // selection marker misaligned). A window
                // too narrow for the strip scrolls it instead.
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .relative()
                .h(px(32.))
                .rounded(px(4.))
                .bg(if is_selected {
                    hover_strong
                } else {
                    Hsla::transparent_black()
                })
                .hover(move |s| {
                    s.bg(if is_selected { hover_strong } else { hover })
                        .text_color(p.ink)
                })
                .text_color(if is_selected { p.ink } else { p.muted })
                .dispatch_on(action, cx)
                .active(move |s| s.bg(if is_selected { hover_strong } else { press }));
            if icons {
                // The collapsed side rail's entry, as wide as its icon
                // and insets; the tooltip names the page.
                face.w(px(icon_tab))
                    .px_0()
                    .child(crate::widgets::moving_icon(&control, icon, None, cx))
                    // The pointer anywhere on the tab sets its glyph
                    // moving (Argus `icon_probe`).
                    .child(crate::widgets::icon_probe(&control, icon, cx))
                    .tooltip({
                        let tip = title.clone();
                        move |window, cx| crate::widgets::tooltip(&tip, window, cx)
                    })
            } else if morphing {
                // The name and the icon over each other, centred in the
                // easing width: the name fades out over the first 45 % of
                // the time, the icon in from 35 % (Argus `:489-527`).
                let name_alpha = (1. - fade / 0.45).clamp(0., 1.);
                let icon_alpha = ((fade - 0.35) / 0.65).clamp(0., 1.);
                let layer = || {
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                };
                face.w(px(widths[index]))
                    .px_0()
                    .overflow_hidden()
                    .child(
                        layer().opacity(name_alpha).child(
                            div()
                                .when(is_selected, |d| d.font_weight(theme::LABEL_WEIGHT))
                                .child(title),
                        ),
                    )
                    .child(
                        layer()
                            .opacity(icon_alpha)
                            .child(crate::widgets::moving_icon(&control, icon, None, cx)),
                    )
                    .child(crate::widgets::icon_probe(&control, icon, cx))
            } else {
                // Reserve the selected weight so choosing a tab never
                // moves its neighbours (Argus `:544-566`).
                face.px(px(spacing)).child(
                    div()
                        .relative()
                        .child(
                            div()
                                .font_weight(theme::LABEL_WEIGHT)
                                .invisible()
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(is_selected, |d| d.font_weight(theme::LABEL_WEIGHT))
                                .child(title),
                        ),
                )
            }
        };
        let mut tabs = div()
            .id("nav-top-tabs")
            .relative()
            .flex()
            .items_center()
            .gap(px(2.));
        for (index, (page, is_selected)) in entries.into_iter().enumerate() {
            tabs = tabs.child(make_tab(
                page.title(),
                Self::page_icon(page),
                is_selected,
                index,
                Action::Navigate(page),
                cx,
            ));
        }
        if let Some(temp) = temp {
            // The temporary tab's divider slot: one gap-separated 17 px box
            // (1 px bar with 8 px either side), as `tab_centers` counts it.
            // Uncompressed like the tabs — this slot is the one child a
            // squeezed strip would otherwise eat (its 1 px bar is the only
            // min-content left), leaving the mark's base 16 px wide of the
            // drawn layout.
            tabs = tabs.child(
                div()
                    .flex_shrink_0()
                    .w(px(nav_layout::TEMP_TAB_SLOT))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().w(px(1.)).h(px(20.)).bg(p.card_border)),
            );
            tabs = tabs.child(make_tab(
                temp.title(),
                Self::page_icon(temp),
                self.app.page == temp,
                widths.len() - 1,
                Action::Navigate(temp),
                cx,
            ));
        }
        // The underline sits 2 px above the strip's bottom edge, at the foot
        // of the chosen tab's text (Argus `layout.rs:637-653`: the marker's
        // top is the tab row's bottom − 2 − its height), 16 × 3 from the
        // layout tokens.
        let tabs = match mark_x {
            Some(mark_x) => tabs.child(
                div()
                    .absolute()
                    .bottom(px(2.))
                    .left(px(mark_x))
                    .w(px(marker_w))
                    .h(px(marker_h))
                    .rounded(px(2.))
                    .bg(p.accent),
            ),
            None => tabs,
        };
        // One row either way, giving way to the page bar's end controls
        // (Argus `layout.rs:594-640`): morphing, what does not fit yet is
        // cut off at the drag stretch; settled, a window too narrow for the
        // tabs scrolls them sideways (`TopTabScroll`, `layout.rs:65-101`),
        // the chosen tab revealed when its page or the layout changes. The
        // strip keeps one row where Argus's last compact level wraps: the
        // underline's geometry is computed for a single row
        // (`nav_layout::tab_centers`), so scrolling is the narrow form here.
        if morphing {
            tabs.flex_shrink(1.)
                .min_w(px(0.))
                .overflow_hidden()
                .into_any_element()
        } else {
            let scroll = window
                .use_keyed_state("page-navigation-top-scroll", cx, |_, _| {
                    std::rc::Rc::new(TopTabScroll::default())
                })
                .read(cx)
                .clone();
            let handle = scroll.handle.clone();
            tabs.flex_shrink(1.)
                .min_w(px(0.))
                .overflow_x_scroll()
                .track_scroll(&handle)
                .on_prepaint(move |_, window, _| {
                    if let Some(index) = reveal_index {
                        scroll.reveal_selected(index, window);
                    }
                })
                .into_any_element()
        }
    }

    /// The 8 px hit band stays on the icon rail too (Argus `nav_splitter`).
    fn nav_splitter(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette();
        let focus = window
            .use_keyed_state("nav-splitter-focus", cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let dragging = self.nav_drag.is_some();
        let shown = dragging || focus.is_focused(window);
        let grip = div()
            .absolute()
            .top(relative(0.5))
            .mt(px(-16.))
            .left(px(3.))
            .w(px(2.))
            .h(px(32.))
            .rounded(px(1.))
            .bg(if dragging {
                p.accent
            } else {
                theme::token("stroke-strong", p.dark)
            })
            .when(!shown, |grip| {
                grip.opacity(0.)
                    .group_hover("nav-splitter", |style| style.opacity(1.))
            });
        div()
            .id("nav-splitter")
            .group("nav-splitter")
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(-4.))
            .w(px(8.))
            .cursor_col_resize()
            .track_focus(&focus)
            .role(Role::Splitter)
            .aria_label(theme::label("shell.nav.resize"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Stopping propagation skips the usual focus transfer.
                    focus.focus(window, cx);
                    if event.click_count >= 2 {
                        this.nav_drag = None;
                        let effects =
                            reduce(&mut this.app, Action::SetNavWidth(nav_layout::NAV_WIDTH));
                        this.run_effects(effects, cx);
                    } else {
                        this.nav_drag = Some(NavDrag {
                            origin: event.position,
                            resize: nav_layout::NavResize::new(
                                this.visible_side_nav_width(window),
                                !this.nav_collapsed_now(),
                            ),
                        });
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let Some(width) =
                    nav_layout::nav_key_width(this.nav_current_width(), &event.keystroke.key)
                else {
                    return;
                };
                this.nav_drag = None;
                let effects = reduce(&mut this.app, Action::SetNavWidth(width));
                this.run_effects(effects, cx);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(grip)
            .into_any_element()
    }

    /// Window-level capture while a splitter drag runs (Argus
    /// `layout.rs:2119-2148` `drag_capture`): the splitter's own listeners
    /// need its hitbox hovered, so a drag would end at its edge. Mounted
    /// from the root only while dragging.
    pub(in crate::frontend) fn drag_capture(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moving = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moving.update(cx, |this, cx| this.nav_drag_move(event, window, cx));
                    }
                });
                let ending = view.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = ending.update(cx, |this, cx| this.end_nav_drag(window, cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Follows the pointer during a splitter drag (Argus
    /// `layout.rs:2157-2190` `mouse_move`); a release that arrived before
    /// these listeners were painted shows up as a move with no button.
    fn nav_drag_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.nav_drag.is_some() && event.pressed_button != Some(MouseButton::Left) {
            self.end_nav_drag(window, cx);
            return;
        }
        if let Some(drag) = &mut self.nav_drag {
            let dx = (event.position.x - drag.origin.x).as_f32();
            let before = drag.resize.width;
            drag.resize.drag(dx, window.viewport_size().width.as_f32());
            if drag.resize.width != before {
                cx.notify();
            }
        }
    }

    /// Ends the splitter drag and remembers the width it left (Argus
    /// `layout.rs:2143-2154` `end_drag`).
    fn end_nav_drag(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(width) = self.nav_drag.take().and_then(|drag| drag.resize.finish()) {
            let effects = reduce(&mut self.app, Action::SetNavWidth(width));
            self.run_effects(effects, cx);
        }
        cx.notify();
    }
}

/// The revealed tab's index and the two bounds it was last revealed at.
type TabGeometry = (
    usize,
    gpui_kit::Bounds<gpui_kit::Pixels>,
    gpui_kit::Bounds<gpui_kit::Pixels>,
);

/// The top tabs' horizontal scroll in a window too narrow for them (Argus
/// `layout.rs:65-101` `TopTabScroll`): the strip scrolls to the chosen tab
/// once its page or the layout changes, leaving a scroll made by hand
/// alone until then. The visibility test is pure
/// (`nav_layout::tab_reveal_needed`, tested there).
#[derive(Default)]
struct TopTabScroll {
    handle: gpui_kit::ScrollHandle,
    /// The revealed tab and the geometry it was last revealed at: a new
    /// page or a layout change is what moves the strip again.
    last_layout: std::cell::Cell<Option<TabGeometry>>,
}

impl TopTabScroll {
    /// Scrolls `selected` into the strip's viewport when it sits outside
    /// (Argus `layout.rs:78-100` `reveal_selected`).
    fn reveal_selected(&self, selected: usize, window: &mut Window) {
        let viewport = self.handle.bounds();
        let Some(tab) = self.handle.bounds_for_item(selected) else {
            return;
        };
        if viewport.size.width <= px(0.) || tab.size.width <= px(0.) {
            return;
        }
        let layout = Some((selected, viewport, tab));
        if self.last_layout.replace(layout) == layout {
            return;
        }
        if nav_layout::tab_reveal_needed(
            (viewport.left().as_f32(), viewport.size.width.as_f32()),
            (tab.left().as_f32(), tab.size.width.as_f32()),
            self.handle.offset().x.as_f32(),
            self.handle.is_mirrored(),
        ) {
            self.handle.scroll_to_item(selected);
            window.defer_presentation_until_layout();
            window.request_animation_frame();
        }
    }
}
