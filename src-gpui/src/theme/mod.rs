//! Shared Argus theme tokens and motion curves.

mod design;
mod motion;

pub use design::{design, dimension, role, token};
pub use motion::{
    apply_scroll_curve, bezier, ease_enter, ease_in, ease_move, ease_out, ease_out_curve, fluent,
    mix, motion_duration, motion_duration_of, settle, transition, transition_slow,
};
