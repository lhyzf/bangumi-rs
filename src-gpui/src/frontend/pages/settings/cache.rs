//! 缓存：用户缓存大小与清除动作。

use super::*;

impl View {
    /// The "缓存" section: one card with the cache size and the clear action.
    pub(super) fn settings_cache_cards(&mut self, cx: &mut Context<Self>) -> Vec<SectionCard> {
        let p = self.palette();
        let cache_size = format::file_size(self.app.service.read(|svc| svc.cache_file_len()));
        vec![
            self.setting_row(
                SET_CACHE,
                &theme::label("settings.cache.title"),
                &bangumi_core::tr!("settings.cache.size", size = cache_size),
                ghost_button(&p, theme::label("settings.cache.clear"))
                    .dispatch_on(Action::ClearCache, cx),
            ),
        ]
    }
}
