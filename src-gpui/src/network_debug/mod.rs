//! Opt-in tool window. Argus frontend/monitors.rs opens secondary windows
//! asynchronously. Use a normal decorated window here for native resizing,
//! minimizing and closing. Only its view owns the active capture.

mod attachment;
mod view;

use crate::theme::{self, label};
use crate::widgets;
use bangumi_app::network_debug::{Capture, Exchange, LIMIT, Original, Source};
use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
enum InspectorWindow {
    Opening,
    Active(AnyWindowHandle),
    Closed,
}

impl Global for InspectorWindow {}

pub(super) fn close(cx: &mut App) {
    match cx.try_global::<InspectorWindow>().copied() {
        Some(InspectorWindow::Active(handle)) => {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
        Some(InspectorWindow::Opening) => cx.set_global(InspectorWindow::Closed),
        _ => {}
    }
}

pub(super) fn open(cx: &mut App) {
    match cx.try_global::<InspectorWindow>().copied() {
        Some(InspectorWindow::Opening) => return,
        Some(InspectorWindow::Active(handle))
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok() =>
        {
            return;
        }
        _ => {}
    }

    // Coalesce bursts, including all the requests made before the first
    // frame. No background poll, and no queue of response payloads.
    let (tx, mut rx) = mpsc::channel(0);
    let tx = Mutex::new(tx);
    let capture = Capture::start(move || {
        if let Ok(mut sender) = tx.lock() {
            let _ = sender.try_send(());
        }
    });
    cx.set_global(InspectorWindow::Opening);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(980.), px(650.)), cx)),
        window_min_size: Some(size(px(720.), px(400.))),
        ..cx.global::<crate::app::FramePolicy>().window_options()
    };
    let opened = gpui_kit::open_window(opts, cx, move |window, cx| {
        window.set_window_title(&format!("Bangumi · {}", label("network.title")));
        cx.new(|cx| {
            cx.spawn(async move |this, cx| {
                while rx.next().await.is_some() {
                    if this
                        .update(cx, |this: &mut Inspector, cx| {
                            this.refresh(cx);
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let mut inspector = Inspector {
                focus,
                capture,
                rows: Vec::new(),
                total: 0,
                paused: false,
                errors_only: false,
                hide_assets: false,
                pinned: None,
                revealed: None,
                preview_page: 0,
                formatted: false,
                attachment: None,
                copied: None,
                list: UniformListScrollHandle::new(),
                details: ScrollHandle::new(),
            };
            cx.on_release(|this, cx| this.discard_attachment(cx))
                .detach();
            inspector.refresh(cx);
            inspector
        })
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| match result {
            Ok((handle, _)) => {
                if matches!(
                    cx.try_global::<InspectorWindow>(),
                    Some(InspectorWindow::Closed)
                ) {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                } else {
                    cx.set_global(InspectorWindow::Active(handle));
                }
            }
            Err(_) => {
                cx.set_global(InspectorWindow::Closed);
                eprintln!("Could not open network inspector");
            }
        });
    })
    .detach();
}

struct Inspector {
    focus: FocusHandle,
    capture: Arc<Capture>,
    rows: Vec<Arc<Exchange>>,
    total: usize,
    paused: bool,
    errors_only: bool,
    hide_assets: bool,
    pinned: Option<u64>,
    revealed: Option<Revealed>,
    preview_page: usize,
    formatted: bool,
    attachment: Option<attachment::Attachment>,
    copied: Option<CopyTarget>,
    list: UniformListScrollHandle,
    details: ScrollHandle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Request,
    Response,
}

#[derive(Clone, Copy)]
struct Revealed {
    id: u64,
    side: Side,
    page: usize,
}

impl Revealed {
    fn message(self, row: &Exchange) -> Option<&Original> {
        if row.id != self.id {
            return None;
        }
        match self.side {
            Side::Request => Some(&row.original),
            Side::Response => row.reply.as_ref().map(|reply| &reply.original),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyTarget {
    Preview,
    Original,
    Body,
}

#[derive(Clone, Copy)]
enum Command {
    Pause,
    Clear,
    Errors,
    Assets,
    Follow,
    Select(u64),
    Reveal(u64),
    Hide,
    Side(Side),
    Page(usize),
    Format,
    ToggleHex,
    SaveFile(u64),
    Copy(CopyTarget),
}

impl Inspector {
    fn selected(&self) -> Option<&Exchange> {
        match self.pinned {
            Some(id) => self.rows.iter().find(|row| row.id == id),
            None => self.rows.first(),
        }
        .map(Arc::as_ref)
    }

    /// Follow the visible, filtered rows using the same selection as a click.
    fn step_selection(&mut self, down: bool, cx: &mut Context<Self>) {
        let current = self
            .pinned
            .and_then(|id| self.rows.iter().position(|r| r.id == id))
            .unwrap_or(0);
        let next = if down {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        if next != current
            && let Some(row) = self.rows.get(next)
        {
            self.dispatch(Command::Select(row.id), cx);
            self.list.scroll_to_item(next, ScrollStrategy::Nearest);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let previous = self.selected().map(|row| (row.id, row.reply.is_some()));
        let mut rows = self.capture.snapshot();
        self.total = rows.len();
        rows.retain(|row| {
            (!self.errors_only || row.reply.as_ref().is_some_and(|reply| reply.failed()))
                && (!self.hide_assets || row.source != Source::Asset)
        });
        self.rows = rows;
        if self.selected().is_none() {
            self.pinned = None;
        }
        let current = self.selected().map(|row| (row.id, row.reply.is_some()));
        if current != previous {
            if current.map(|(id, _)| id) != previous.map(|(id, _)| id) {
                self.revealed = None;
            }
            self.reset_details();
        }
        self.update_attachment(cx);
    }

    fn reset_details(&mut self) {
        self.preview_page = 0;
        self.copied = None;
        self.details.set_offset(Point::default());
    }

    fn dispatch(&mut self, command: Command, cx: &mut Context<Self>) {
        match command {
            Command::Pause => {
                self.paused = !self.paused;
                self.capture.pause(self.paused);
            }
            Command::Clear => self.capture.clear(),
            Command::Errors => self.errors_only = !self.errors_only,
            Command::Assets => self.hide_assets = !self.hide_assets,
            Command::Select(id) => {
                self.pinned = Some(id);
                // Only an explicit selection carries the raw view to another
                // row. Automatic changes still hide it in refresh().
                if let Some(raw) = &mut self.revealed {
                    raw.id = id;
                    raw.page = 0;
                }
                self.reset_details();
            }
            Command::Follow => {
                self.pinned = None;
                self.revealed = None;
                self.reset_details();
            }
            Command::Reveal(id) => {
                // Never let a newer arrival inherit a reveal click.
                if let Some(row) = self.selected().filter(|row| row.id == id) {
                    let side = if row.reply.is_some() {
                        Side::Response
                    } else {
                        Side::Request
                    };
                    self.pinned = Some(id);
                    self.revealed = Some(Revealed { id, side, page: 0 });
                    self.reset_details();
                }
            }
            Command::Hide => {
                self.revealed = None;
                self.reset_details();
            }
            Command::Side(side) => {
                if let Some(raw) = &mut self.revealed {
                    raw.side = side;
                    raw.page = 0;
                    self.reset_details();
                }
            }
            Command::Page(page) => {
                self.reset_details();
                if let Some(raw) = &mut self.revealed {
                    raw.page = page;
                } else if let Some(row) = self.selected() {
                    self.pinned = Some(row.id);
                    self.preview_page = page;
                }
            }
            Command::Format => {
                if self.revealed.is_some() {
                    self.formatted = !self.formatted;
                    self.reset_details();
                }
            }
            Command::ToggleHex => {
                if let Some(file) = &mut self.attachment {
                    file.hex = !file.hex;
                    self.reset_details();
                }
            }
            Command::SaveFile(id) => self.save_attachment(id, cx),
            Command::Copy(target) => {
                if let Some(row) = self.selected() {
                    let text = match target {
                        CopyTarget::Preview => view::report(row),
                        CopyTarget::Original | CopyTarget::Body => {
                            let Some(message) = self.revealed.and_then(|raw| raw.message(row))
                            else {
                                return;
                            };
                            if target == CopyTarget::Body {
                                message.full_body()
                            } else {
                                format!("{}\n{}", message.headers(), message.full_body())
                            }
                        }
                    };
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.copied = Some(target);
                }
            }
        }
        if matches!(
            command,
            Command::Errors | Command::Assets | Command::Follow | Command::Clear
        ) {
            self.list
                .0
                .borrow()
                .base_handle
                .set_offset(Point::default());
        }
        self.refresh(cx);
        cx.notify();
    }
}
