//! 设置（Argus 同款行卡片布局 + 共享 section rail）
//!
//! This module lays out the page and lists each section's cards; the cards
//! are in a submodule named for their section, `cards` holds the card frames
//! and controls the sections share (Argus `pages/settings/mod.rs` splits the
//! same way). The list of sections on the left is the shared section rail
//! (`pages/section_rail.rs`): it follows the scroll, jumps smoothly and
//! filters the cards with its search box.

use super::section_rail::{RailEntry, RailSection, SectionCard};
use super::*;

mod ai;
mod animation;
mod appearance;
mod cache;
mod cards;
mod collection;
mod data;
mod debug;
mod fonts;
mod network;

/// The sections of the page, in order; their keys name the rail entries and
/// the fold ids (Argus `settings/mod.rs:31-43`; 动画 sits before the data
/// section there too).
pub(super) const SECTIONS: [&str; 8] = [
    "appearance",
    "network",
    "collection",
    "motion",
    "data",
    "cache",
    "ai",
    "debug",
];

fn section_name(section: &str) -> String {
    match section {
        "appearance" => theme::label("settings.sections.appearance"),
        "network" => theme::label("settings.sections.network"),
        "collection" => theme::label("settings.sections.collection"),
        "motion" => theme::label("settings.sections.motion"),
        "data" => theme::label("settings.sections.data"),
        "cache" => theme::label("settings.sections.cache"),
        "debug" => theme::label("settings.sections.debug"),
        "ai" => theme::label("settings.sections.ai"),
        _ => String::new(),
    }
}

/// Map rail entries to the roles in Argus `settings/mod.rs:44-58`.
fn section_icon(section: &str) -> IconName {
    match section {
        "appearance" => SECTION_APPEARANCE,
        "network" => SECTION_NETWORK,
        "collection" => SECTION_COLLECTION,
        "motion" => SECTION_MOTION,
        "data" => SECTION_DATA,
        "cache" => SECTION_CACHE,
        "debug" => SECTION_DEBUG,
        "ai" => SECTION_AI,
        _ => NAV_SETTINGS,
    }
}

impl View {
    pub fn settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let sections = SECTIONS
            .into_iter()
            .map(|section| RailSection {
                entry: RailEntry {
                    key: section,
                    name: section_name(section).to_string(),
                    icon: Some(section_icon(section)),
                    dot: None,
                },
                cards: self.settings_section_cards(section, window, cx),
            })
            .collect();
        self.section_page(
            "settings",
            |this| &mut this.settings_rail,
            sections,
            window,
            cx,
        )
    }

    fn settings_section_cards(
        &mut self,
        section: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        match section {
            "appearance" => self.settings_appearance_cards(window, cx),
            "network" => self.settings_network_cards(window, cx),
            "collection" => self.settings_collection_cards(window, cx),
            "motion" => self.settings_animation_cards(window, cx),
            "data" => self.settings_data_cards(window, cx),
            "cache" => self.settings_cache_cards(cx),
            "debug" => self.settings_debug_cards(window, cx),
            "ai" => self.settings_ai_cards(window, cx),
            _ => Vec::new(),
        }
    }
}
