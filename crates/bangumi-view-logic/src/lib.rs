//! `bangumi-view-logic` — renderer-independent view logic.
//!
//! Following Argus's layering, everything here is pure: page enums, list
//! ordering, grouping, formatting and preferences. It depends on
//! `bangumi-core` only and never on GPUI or OS APIs, so it builds and tests in
//! milliseconds and also compiles to `wasm32-unknown-unknown`.

pub mod ai_access;
pub mod calendar;
pub mod catalog;
pub mod character_card;
pub mod collation;
pub mod collection;
pub mod command_bar;
pub mod data_version;
pub mod domain;
pub mod episode;
pub mod figures;
pub mod first_open;
pub mod flip;
pub mod fonts;
pub mod format;
pub mod graphics;
pub mod i18n_check;
pub mod keys;
pub mod layout;
pub mod login;
pub mod menu_layout;
pub mod motion;
pub mod nav_history;
pub mod nav_layout;
pub mod number_box;
pub mod page;
pub mod person_name;
pub mod prefs;
pub mod progress_throttle;
pub mod rating_drag;
pub mod scroll_slots;
pub mod search;
pub mod section_rail;
pub mod section_search;
pub mod semantic_zoom;
pub mod sites_dialog;
pub mod startup;
pub mod toast_layout;
pub mod watch;

pub use page::Page;
