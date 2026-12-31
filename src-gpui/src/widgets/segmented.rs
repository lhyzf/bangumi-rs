//! Use the sliding track from Argus Desktop::segments in frontend/widgets.rs. The local
//! variant supports per-status fills and an empty selection. Replace it when a shared
//! control supports both and the same motion.

use super::*;
use bangumi_view_logic::layout::{
    PillMotion, SegmentTrack, TRACK_GAP, TRACK_PAD, pill_motion, segment_track, segment_track_fit,
    segment_track_fit_capped, segment_track_fit_width,
};
use std::time::Instant;

/// The selection pill's state across frames (`status_segmented`): which
/// segment drew last frame, and when the pill appeared from none — its
/// fade-in's clock. The first-appearance decision itself is pure
/// (`bangumi_view_logic::layout::pill_motion`, with tests).
#[derive(Default)]
struct PillPose {
    last: Option<usize>,
    appeared: Option<Instant>,
    /// The track width of the previous frame: a window resize re-lays the
    /// segments and must place the pill with them at once — a geometry
    /// change is not a choice and never glides (resizing the window while
    /// the collection panel is open must track without delay).
    width: Option<f32>,
}

/// One segment of a [`status_segmented`] bar.
pub struct StatusSegment {
    pub label: String,
    pub action: Action,
    /// Selected segment fill.
    pub color: Hsla,
    pub selected: bool,
}

/// One option of a [`choice_segments`] control (Argus `Desktop::segments`'s
/// `(name, glyph, action, checked)` tuples, `frontend/widgets.rs:599-836`).
pub struct ChoiceSegment {
    pub label: String,
    pub icon: Option<IconName>,
    pub action: Action,
    pub selected: bool,
}

/// Episode status fill.
pub fn ep_status_color(p: &Palette, status: EpStatusType) -> Hsla {
    match status {
        EpStatusType::Watched => p.ep.watched_bg,
        EpStatusType::Queue => p.ep.queue_bg,
        EpStatusType::Drop => p.ep.drop_bg,
        _ => p.ep.default_bg,
    }
}

/// A full-width segmented bar of status choices: the selected segment shows
/// its status colour with white text, and the fill pill glides between the
/// segments when the choice changes. `width` is the whole control (its
/// border-box): the track fills exactly that and its two ends keep the same
/// padding (`bangumi_view_logic::layout::segment_track`).
pub fn status_segmented(
    id: &str,
    segments: &[StatusSegment],
    width: f32,
    enabled: bool,
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Stateful<Div> {
    // Fix the track width to preserve equal segments and symmetric end padding.
    let geom = segment_track(width, segments.len());
    status_segmented_geom(id, segments, geom, width, enabled, view, window, cx)
}

/// The text-fit variant of [`status_segmented`] (the collection panel's
/// status bar is not full-width — it sizes to its text and sits left): every segment is as
/// wide as its label plus the choice control's 10 px a side, and the track
/// hugs the lot — the caller places it left of the panel.
pub fn status_segmented_fit(
    id: &str,
    segments: &[StatusSegment],
    enabled: bool,
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Stateful<Div> {
    let widths = fit_segment_widths(segments, window, cx);
    let width = segment_track_fit_width(&widths);
    let geom = segment_track_fit(&widths);
    status_segmented_geom(id, segments, geom, width, enabled, view, window, cx)
}

/// Size to the labels up to `cap`, then divide the available width evenly among segments.
pub fn status_segmented_fit_capped(
    id: &str,
    segments: &[StatusSegment],
    cap: f32,
    enabled: bool,
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Stateful<Div> {
    let widths = fit_segment_widths(segments, window, cx);
    let (geom, width) = segment_track_fit_capped(&widths, cap);
    status_segmented_geom(id, segments, geom, width, enabled, view, window, cx)
}

/// The border-box width the text-fit track of `segments` draws at
/// ([`status_segmented_fit`]'s geometry, kept in step with it) — what a
/// panel measuring its natural content width adds for the bar.
pub fn status_segmented_fit_width_of(
    segments: &[StatusSegment],
    window: &Window,
    cx: &gpui_kit::App,
) -> f32 {
    segment_track_fit_width(&fit_segment_widths(segments, window, cx))
}

/// Each segment's own width from its label metrics: the text at the bar's
/// 13 px face plus the choice control's 10 px a side (the collection
/// dialog's fit rule).
fn fit_segment_widths(segments: &[StatusSegment], window: &Window, cx: &gpui_kit::App) -> Vec<f32> {
    let font = theme::body();
    segments
        .iter()
        .map(|seg| {
            let text = f32::from(theme::text_width(&seg.label, font, window, cx));
            (text + 20.).ceil()
        })
        .collect()
}

// Argus-shaped builder signature; a param struct would only obscure it.
#[allow(clippy::too_many_arguments)]
fn status_segmented_geom(
    id: &str,
    segments: &[StatusSegment],
    geom: SegmentTrack,
    width: f32,
    enabled: bool,
    view: gpui_kit::WeakEntity<View>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> Stateful<Div> {
    let p = crate::theme::palette();
    let selected = segments.iter().position(|s| s.selected);
    // Fade the first selection in at its destination. Slide only between two selected
    // positions.
    let pose = window.use_keyed_state(format!("status-pill-pose-{id}"), cx, |_, _| {
        PillPose::default()
    });
    let (motion, appeared, resized) = pose.update(cx, |pose, _| {
        let motion = pill_motion(pose.last, selected);
        // A resize re-lays the segments under the pill: the placement must
        // follow at once (below), never glide from the old geometry.
        let resized = pose.width != Some(width);
        pose.width = Some(width);
        let appeared = match motion {
            PillMotion::Appear => Some(*pose.appeared.get_or_insert_with(Instant::now)),
            PillMotion::Hidden => {
                pose.appeared = None;
                None
            }
            PillMotion::Glide => {
                // Carry the fade clock across selection changes until the bar is empty.
                let carry = pose.appeared.filter(|at| at.elapsed() < SLIDE);
                pose.appeared = carry;
                carry
            }
        };
        pose.last = selected;
        (motion, appeared, resized)
    });
    // The pill rides at its segment's own left edge (the 2 px gaps between
    // the segments included), its ring overhanging by 1 px on every side.
    // On an appearance or a resize the placement snaps (no glide from
    // wherever the transition was parked); between choices it keeps the
    // slide.
    let target_x = selected.map(|i| geom.xs[i] - 1.).unwrap_or(0.);
    let pill_x = gpui_kit::base::motion::transition(
        format!("status-pill-{id}"),
        target_x,
        if motion == PillMotion::Appear || resized {
            gpui_kit::base::motion::Transition::new(std::time::Duration::ZERO)
        } else {
            crate::theme::transition_slow(cx)
        },
        window,
        cx,
    );
    // The appearing pill fades in over the slide's span;
    // reduced motion shows it at once.
    let fade = match appeared {
        Some(at) if !cx.reduce_motion() => {
            let t = (at.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).clamp(0., 1.);
            if t < 1. {
                window.request_animation_frame();
            }
            crate::theme::ease_out(t)
        }
        _ => 1.,
    };
    // Which segment the pill currently rides over (its centre against the
    // segment ranges). The pill carries the highlight with it: a segment
    // lights up — white text — only once the pill overlaps it, and the pill
    // paints the colour of the segment it is over, so nothing swaps colour
    // or text style in place while it flies.
    let covered = selected.map(|i| {
        // The ring's centre against the segment ranges as it glides.
        let index = geom.at(pill_x + geom.ws[i] / 2. + 1.);
        (index, geom.ws[index])
    });
    let track = div()
        .id(format!("status-track-{id}"))
        .relative()
        .w(px(width))
        .flex()
        .items_center()
        .gap(px(TRACK_GAP))
        .p(px(TRACK_PAD))
        .rounded(px(6.))
        .border_1()
        .border_color(p.stroke)
        .bg(p.layer);
    let mut row = track;
    if let Some(index) = selected {
        // The pill is the option's box plus a 1 px `stroke` ring around it,
        // with the face inside; the ring is a border of its own so the face
        // and its shadow stay inside it (Argus `widgets.rs:710-735`).
        // Absolute coordinates sit inside the track's stroke (the padding
        // box), where the 2 px padding starts: the ring's box overhangs the
        // segment by 1 px on every side.
        // The ring sits at the segment's x − 1 and its width is the
        // segment's plus the ring's own 2 px.
        let (seg_index, seg_w) = covered.unwrap_or((index, geom.ws[index]));
        let face = segments[seg_index].color;
        let pill = div()
            .absolute()
            .top(px(1.))
            .left(px(pill_x))
            .h(px(28.))
            .w(px(seg_w + 2.))
            .rounded(px(5.))
            .border_1()
            .border_color(p.stroke)
            .opacity(fade)
            .child(
                div()
                    .size_full()
                    .rounded(px(4.))
                    .bg(face)
                    .when(face.a >= 1., |pill| {
                        pill.shadow(vec![BoxShadow {
                            color: hsla(0., 0., 0., 0.08),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(2.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                    }),
            );
        row = row.child(pill);
    }
    for (index, seg) in segments.iter().enumerate() {
        let is_covered = covered.map(|(i, _)| i) == Some(index);
        let action = seg.action.clone();
        let view = view.clone();
        row = row.child(
            div()
                .id(format!("status-seg-{id}-{index}"))
                .flex()
                .items_center()
                .justify_center()
                .w(px(geom.ws[index]))
                .h(px(26.))
                .rounded(px(4.))
                // The segment never paints its own fill — only the pill
                // does. No hover fill either: it would sit over the pill
                // and linger after a click (the occlusion issue).
                .text_color(if is_covered { p.on_accent } else { p.ink })
                .role(Role::Tab)
                .when(enabled, |seg| {
                    seg.on_click(move |_, _, cx: &mut gpui_kit::App| {
                        cx.stop_propagation();
                        view.update(cx, |this, cx| this.dispatch(action.clone(), cx))
                            .ok();
                    })
                })
                .child(seg.label.clone()),
        );
    }
    row
}

/// A segmented choice (Argus `Desktop::segments`,
/// `frontend/widgets.rs:599-836`): a `layer` track with a 1 px stroke whose
/// raised selection pill slides to the chosen option over 250 ms on the
/// Fluent move curve (`SLIDE`). This is the control of the settings rows
/// that pick one of a few options (theme, navigation position).
///
/// One deviation from the Argus control: it places the pill from layout
/// probes (`remember`/anchors) and glides it as a `LiveTransform`, while the
/// option widths here are measured from the text metrics (`theme::text_width`,
/// the tab-width method) and the pill's x and width glide on
/// `motion::transition`, as [`status_segmented`] above slides its fill. The
/// rendered track, pill and option geometry are the same.
pub fn choice_segments(
    id: &str,
    segments: &[ChoiceSegment],
    window: &mut Window,
    cx: &mut Context<View>,
) -> AnyElement {
    let p = crate::theme::palette();
    let selected = segments.iter().position(|s| s.selected).unwrap_or(0);
    // Option widths: the measured label at the control's type, plus the
    // Argus padding (10 px a side, 8 for an icon-only option) and, when the
    // option carries one, the 16 px glyph slot and its 6 px gap.
    let font = theme::body();
    let widths: Vec<f32> = segments
        .iter()
        .map(|seg| {
            let text = f32::from(theme::text_width(&seg.label, font, window, cx));
            let pad = if seg.label.is_empty() { 8. } else { 10. };
            2. * pad + text + if seg.icon.is_some() { 16. + 6. } else { 0. }
        })
        .collect();
    let mut xs = Vec::with_capacity(widths.len());
    let mut x = 0.;
    for width in &widths {
        xs.push(x);
        x += width + 2.; // the track's 2 px gaps
    }
    // The pill glides between options (Argus `SLIDE` = `t-slow`); under
    // reduced motion it is placed at once.
    let policy = if cx.reduce_motion() {
        gpui_kit::base::motion::Transition::new(std::time::Duration::ZERO)
    } else {
        theme::transition_slow(cx)
    };
    let pill_x = gpui_kit::base::motion::transition(
        format!("seg-x-{id}"),
        xs[selected],
        policy.clone(),
        window,
        cx,
    );
    let pill_w = gpui_kit::base::motion::transition(
        format!("seg-w-{id}"),
        widths[selected],
        policy,
        window,
        cx,
    );
    let mut track = div()
        .id(format!("seg-track-{id}"))
        .relative()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(6.))
        .border_1()
        .border_color(p.stroke)
        .bg(p.layer);
    // The pill is the option's box plus a 1 px `stroke` ring around it, the
    // face inside the ring so its shadow stays inside (Argus `:710-735`).
    // Absolute coordinates sit inside the track's stroke (the padding box),
    // where the 2 px padding starts.
    track = track.child(
        div()
            .absolute()
            .top(px(1.))
            .left(px(pill_x + 1.))
            .h(px(28.))
            .w(px(pill_w + 2.))
            .rounded(px(5.))
            .border_1()
            .border_color(p.stroke)
            .child(
                div()
                    .size_full()
                    .rounded(px(4.))
                    .bg(p.control_checked)
                    .when(p.control_checked.a >= 1., |pill| {
                        pill.shadow(vec![BoxShadow {
                            color: hsla(0., 0., 0., 0.08),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(2.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                    }),
            ),
    );
    for (index, seg) in segments.iter().enumerate() {
        let chosen = index == selected;
        let action = seg.action.clone();
        let label = seg.label.clone();
        let accessible = label.clone();
        let color = if chosen { p.ink } else { p.muted };
        let hover = p.hover;
        let ink = p.ink;
        // The option's control key: shared by the button and its glyph's
        // motion (Argus `segments`, `widgets.rs:744`).
        let control = format!("seg-{id}-{index}");
        track = track.child(
            gpui_kit::base::Button::new(control.clone())
                .relative()
                .w(px(widths[index]))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(4.))
                .text_size(theme::body())
                .whitespace_nowrap()
                .text_color(color)
                .when(!chosen, |b| b.hover(move |s| s.bg(hover).text_color(ink)))
                .role(Role::Tab)
                .accessibility_label(accessible)
                .when_some(seg.icon, |b, icon| {
                    // The glyph sits centred in its slot (a bare `IconName`
                    // draws at the inherited text size and would drift) and
                    // moves when the pointer comes onto the option (Argus
                    // `segments`, `widgets.rs:752-756`, `icon_motion.rs`):
                    // `moving_icon` under the option's own key, with the
                    // probe only on an option that changes under the pointer
                    // (Argus `widgets.rs:792-793`: a chosen option does not
                    // redraw for the pointer, so it has no probe).
                    b.child(crate::widgets::moving_icon(
                        &control,
                        icon,
                        Some(px(16.)),
                        cx,
                    ))
                    .when(!chosen, |b| {
                        b.child(crate::widgets::icon_probe(&control, icon, cx))
                    })
                })
                .when(!label.is_empty(), |b| b.child(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.dispatch(action.clone(), cx);
                }))
                // A press here is not one in whatever lies under the control.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        );
    }
    track.into_any_element()
}
