//! The state pill: a raised capsule with a coloured dot (or a spinner while
//! busy) naming how a mechanism stands (Argus `src-gpui/src/frontend/
//! widgets.rs:1211-1244` `state_pill`, consumed by `settings/ai.rs` and the
//! components page there). Geometry and tones are copied from that
//! implementation: 26 px high capsule, 13 px radius, `layer_strong` fill,
//! 1 px `stroke`, 11 px ends, a 7 px gap before `font(12)` ink text; the dot
//! is 8 px and takes the tone colour (`network`/`io`/accent/faint).

use super::*;
use gpui_kit::component::{Sizable, Size as ControlSize};

/// How the mechanism a pill names is standing (Argus `state_pill`'s tone
/// table: `ok`/`warn`/`busy`/anything else).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    /// Running and well (`network`).
    Ok,
    /// Running with trouble (`io`).
    Warn,
    /// Still finding out — the spinner replaces the dot (`accent`).
    Busy,
    /// Off or unknown (`faint`).
    Off,
}

/// A state pill (Argus `widgets.rs::state_pill`).
pub fn state_pill(p: &Palette, text: impl Into<String>, tone: PillTone) -> AnyElement {
    let color = match tone {
        PillTone::Ok => p.network,
        PillTone::Warn => p.io,
        PillTone::Busy => p.accent,
        PillTone::Off => p.faint,
    };
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(26.))
        .px(px(11.))
        .flex_shrink_0()
        .border_1()
        .border_color(p.stroke)
        .rounded(px(13.))
        .bg(p.layer_strong)
        .text_size(theme::caption())
        .font_weight(theme::LABEL_WEIGHT)
        .text_color(p.ink)
        .whitespace_nowrap()
        .child(if tone == PillTone::Busy {
            Spinner::new()
                .with_size(ControlSize::Size(px(10.)))
                .into_any_element()
        } else {
            div()
                .size(px(8.))
                .rounded_full()
                .bg(color)
                .into_any_element()
        })
        .child(text.into())
        .into_any_element()
}
