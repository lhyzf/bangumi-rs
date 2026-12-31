//! Argus settings/ai.rs copied-text cards, shared Fluent buttons and
//! the virtualized selection list from the local font chooser. Neither
//! reference ships an HTTP panel, so the split layout lives here.

use super::*;
use bangumi_view_logic::{domain, format::file_size};
use widgets::{flat_button, pink_button, selectable, unique_id};

mod file;
mod original;

fn source(row: &Exchange) -> String {
    let origin = match row.source {
        Source::Api => "API".into(),
        Source::Asset => label("network.image"),
        Source::Demo => label("network.demo"),
    };
    if let Some((kind, status)) = row.collection {
        let category = label(domain::subject_type_key(kind));
        let group = label(domain::collection_status_key(status, kind));
        format!("{origin} · {category} · {group}")
    } else {
        origin
    }
}

fn status(row: &Exchange) -> String {
    let Some(reply) = &row.reply else {
        return label("network.pending");
    };
    let mut status = reply.status.map(|s| s.to_string()).unwrap_or_default();
    if reply.failure.is_some() {
        status = format!("{} {}", status, label("network.failure"))
            .trim()
            .to_owned();
    }
    if let Some(code) = reply.api_error {
        status.push_str(&format!(" / API {code}"));
    }
    status
}

fn metrics(row: &Exchange) -> String {
    match &row.reply {
        Some(reply) => format!(
            "{} ms    {}",
            reply.elapsed.as_millis(),
            file_size(reply.bytes as u64)
        ),
        None => String::new(),
    }
}

fn request(row: &Exchange) -> String {
    format!("{} {}\n{}", row.method, row.endpoint, row.request)
        .trim_end()
        .to_owned()
}

fn response(row: &Exchange, page: Option<usize>) -> String {
    let Some(reply) = &row.reply else {
        return label("network.pending");
    };
    let mut details = reply.headers.clone();
    if let Some(reason) = &reply.failure {
        details.push_str(reason);
    } else if !reply.body.is_empty() {
        if !details.is_empty() {
            details.push('\n');
        }
        details.push_str(match page {
            Some(index) => reply.preview_page(index),
            None => &reply.body,
        });
    } else if reply.original.binary() {
        details.push_str(&label("network.binary"));
    } else if reply.bytes > 0 {
        details.push_str(&label("network.hidden"));
    }
    if reply.truncated {
        details.push_str(&format!("\n… {}", label("network.truncated")));
    }
    details.trim_end().to_owned()
}

pub(super) fn report(row: &Exchange) -> String {
    format!(
        "#{}  {}  +{:.3} s\n{}\n\n{}  {}\n{}",
        row.id,
        source(row),
        row.start.as_secs_f64(),
        request(row),
        status(row),
        metrics(row),
        response(row, None)
    )
}

fn status_color(row: &Exchange, p: &theme::Palette) -> Hsla {
    match &row.reply {
        None => p.muted,
        Some(reply) if reply.failed() => p.danger,
        Some(_) => p.network,
    }
}

fn control(
    key: &str,
    id: &str,
    command: Command,
    active: bool,
    cx: &mut Context<Inspector>,
) -> impl IntoElement {
    let p = theme::palette();
    let button = if active {
        pink_button(&p, label(key))
    } else {
        flat_button(&p, label(key))
    };
    button
        .small()
        .build_with(unique_id(id), cx)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.dispatch(command, cx);
        }))
}

fn section(title: &str, body: String, id: &str, p: &theme::Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w_full()
        .gap(px(6.))
        .child(div().font_weight(theme::LABEL_WEIGHT).child(label(title)))
        .child(
            div()
                .w_full()
                .min_w_0()
                .px(px(10.))
                .py(px(8.))
                .border_1()
                .border_color(p.stroke)
                .rounded(px(6.))
                .bg(p.layer_strong)
                .text_size(theme::caption())
                .font_family(theme::mono_font())
                .child(selectable(unique_id(id), body)),
        )
}

impl Inspector {
    fn list_view(&self, p: theme::Palette, cx: &mut Context<Self>) -> Div {
        let rows = self.rows.clone();
        let selected = self.selected().map(|row| row.id);
        let owner = cx.entity().downgrade();
        let base = self.list.0.borrow().base_handle.clone();
        let list = uniform_list(
            unique_id("net-rows"),
            rows.len(),
            move |range: std::ops::Range<usize>, _: &mut Window, _: &mut App| {
                range
                    .filter_map(|index| {
                        let row = rows.get(index)?;
                        let id = row.id;
                        let owner = owner.clone();
                        let path = row
                            .endpoint
                            .strip_prefix("https://api.bgm.tv")
                            .unwrap_or(&row.endpoint);
                        let is_selected = selected == Some(id);
                        Some(
                            div()
                                .id(unique_id(format!("net-row-{id}")))
                                .relative()
                                .w_full()
                                .h(theme::font(58.))
                                .px(px(10.))
                                .flex()
                                .flex_col()
                                .justify_center()
                                .gap(px(4.))
                                .rounded(px(4.))
                                .cursor_pointer()
                                .when(is_selected, |d| {
                                    d.bg(p.accent.opacity(widgets::SELECTED_TINT))
                                        .child(widgets::selection_mark(p.accent))
                                })
                                .when(!is_selected, |d| d.hover(move |s| s.bg(p.hover)))
                                .active(move |s| s.bg(p.press))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .font_weight(theme::LABEL_WEIGHT)
                                                .child(row.method.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .child(path.to_owned()),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .text_color(status_color(row, &p))
                                                .child(status(row)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .text_color(p.muted)
                                        .text_size(theme::caption())
                                        .child(div().min_w_0().truncate().child(format!(
                                            "#{id}   {}    +{:.3} s",
                                            source(row),
                                            row.start.as_secs_f64()
                                        )))
                                        .child(div().flex_shrink_0().child(metrics(row))),
                                )
                                .on_click(move |_: &ClickEvent, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        this.dispatch(Command::Select(id), cx)
                                    });
                                }),
                        )
                    })
                    .collect::<Vec<_>>()
            },
        )
        .size_full()
        .py(px(4.))
        .pl(px(4.))
        .pr(px(10.))
        .track_scroll(&self.list);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(widgets::scrollbar(
                &unique_id("net-list-scroll"),
                &base,
                &p,
                cx,
            ))
    }

    fn details_view(&self, p: &theme::Palette, cx: &mut Context<Self>) -> Div {
        let mut pane = div().flex().flex_col().flex_1().min_w_0();
        let Some(row) = self.selected() else {
            let key = if self.total > 0 {
                "network.none"
            } else if self.paused {
                "network.emptyPaused"
            } else {
                "network.empty"
            };
            return pane
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .child(label(key));
        };
        let revealed = self.revealed.filter(|s| s.id == row.id);
        let (toggle, command, target) = if revealed.is_some() {
            ("network.hide", Command::Hide, CopyTarget::Original)
        } else {
            (
                "network.reveal",
                Command::Reveal(row.id),
                CopyTarget::Preview,
            )
        };
        let copy = if self.copied == Some(target) {
            "network.copied"
        } else if revealed.is_some() {
            "network.copyOriginal"
        } else {
            "network.copy"
        };
        let actions = bar(p)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(format!("#{}   {}", row.id, source(row))),
            )
            .child(div().flex_1())
            .when(self.pinned.is_some(), |d| {
                d.child(control(
                    "network.latest",
                    "net-follow",
                    Command::Follow,
                    false,
                    cx,
                ))
            })
            .child(control(
                toggle,
                "net-reveal",
                command,
                revealed.is_some(),
                cx,
            ))
            .child(control(copy, "net-copy", Command::Copy(target), false, cx));
        pane = pane.child(actions);
        if let Some(raw) = revealed {
            pane = pane.child(self.original_controls(row, raw, p, cx));
        } else if let Some(reply) = &row.reply
            && reply.failure.is_none()
            && reply.preview_pages() > 1
        {
            pane = pane.child(page_controls(
                self.preview_page,
                reply.preview_pages(),
                p,
                cx,
            ));
        }
        let file = self
            .attachment
            .as_ref()
            .filter(|f| f.id == row.id && !revealed.is_some_and(|raw| raw.side == Side::Request));
        if let Some(file) = file {
            pane = pane.child(file::controls(file, revealed.is_some(), p, cx));
        }
        let picture = file.and_then(|f| file::picture(f, revealed.is_some(), p));
        let showing_picture = file.is_some_and(|f| f.show_image());
        let content = div()
            .id(unique_id("net-content"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.details)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(14.))
                    .p(px(14.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .child(
                                div()
                                    .text_color(status_color(row, p))
                                    .font_weight(theme::LABEL_WEIGHT)
                                    .child(status(row)),
                            )
                            .child(div().text_color(p.muted).child(metrics(row))),
                    )
                    .children(picture)
                    .map(|d| match revealed {
                        Some(raw) => {
                            original::sections(d, row, raw, self.formatted, showing_picture, p)
                        }
                        None => d
                            .child(section("network.request", request(row), "net-request", p))
                            .child(section(
                                "network.response",
                                response(row, Some(self.preview_page)),
                                "net-response",
                                p,
                            )),
                    }),
            );
        pane = pane.child(div().relative().flex_1().min_h_0().child(content).child(
            widgets::scrollbar(&unique_id("net-details-scroll"), &self.details, p, cx),
        ));
        pane
    }
}

fn page_controls(
    page: usize,
    pages: usize,
    p: &theme::Palette,
    cx: &mut Context<Inspector>,
) -> Div {
    let last = pages.saturating_sub(1);
    let page = page.min(last);
    bar(p)
        .child(control(
            "network.first",
            "net-first",
            Command::Page(0),
            false,
            cx,
        ))
        .child(control(
            "network.previous",
            "net-prev",
            Command::Page(page.saturating_sub(1)),
            false,
            cx,
        ))
        .child(
            div()
                .flex_1()
                .text_center()
                .child(format!("{} / {}", page + 1, pages)),
        )
        .child(control(
            "network.next",
            "net-next",
            Command::Page((page + 1).min(last)),
            false,
            cx,
        ))
        .child(control(
            "network.last",
            "net-last",
            Command::Page(last),
            false,
            cx,
        ))
}

fn bar(p: &theme::Palette) -> Div {
    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .w_full()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .border_b_1()
        .border_color(p.stroke)
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        widgets::begin_frame_ids();
        let p = theme::palette();
        let state = if self.paused {
            "network.paused"
        } else {
            "network.recording"
        };
        let pause = if self.paused {
            "network.resume"
        } else {
            "network.pause"
        };
        let header = bar(&p)
            .bg(p.layer)
            .child(div().size(px(8.)).rounded_full().bg(if self.paused {
                p.faint
            } else {
                p.network
            }))
            .child(div().font_weight(theme::LABEL_WEIGHT).child(label(state)))
            .child(
                div()
                    .text_color(p.muted)
                    .child(format!("{} / {LIMIT}", self.total)),
            )
            .child(div().flex_1())
            .child(control(pause, "net-pause", Command::Pause, self.paused, cx))
            .child(control(
                "network.clear",
                "net-clear",
                Command::Clear,
                false,
                cx,
            ));
        let filters = bar(&p)
            .child(control(
                "network.errors",
                "net-errors",
                Command::Errors,
                self.errors_only,
                cx,
            ))
            .child(control(
                "network.assets",
                "net-assets",
                Command::Assets,
                self.hide_assets,
                cx,
            ))
            .child(div().flex_1())
            .child(div().text_color(p.muted).child(self.rows.len().to_string()));
        let width = (f32::from(window.viewport_size().width) * 0.4).clamp(308., 520.);
        let left = div()
            .flex()
            .flex_col()
            .w(px(width))
            .flex_shrink_0()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.stroke)
            .child(filters)
            .child(self.list_view(p, cx));
        let right = self.details_view(&p, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(p.ink)
            .bg(p.window_bg)
            .text_size(theme::body())
            .line_height(theme::line_height())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                } else if !event.keystroke.modifiers.modified()
                    && matches!(event.keystroke.key.as_str(), "up" | "down")
                {
                    this.step_selection(event.keystroke.key == "down", cx);
                    cx.stop_propagation();
                } else if widgets::is_copy_keystroke(&event.keystroke) {
                    let text = gpui_kit::base::TextSelection::selected_text(window, cx);
                    if !text.trim().is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                        cx.stop_propagation();
                    }
                }
            }))
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(left).child(right))
            .child(
                div()
                    .flex_shrink_0()
                    .px(px(12.))
                    .py(px(6.))
                    .border_t_1()
                    .border_color(p.stroke)
                    .text_size(theme::caption())
                    .text_color(if self.revealed.is_some() {
                        p.danger
                    } else {
                        p.muted
                    })
                    .child(label(if self.revealed.is_some() {
                        "network.warning"
                    } else {
                        "network.info"
                    })),
            )
    }
}
