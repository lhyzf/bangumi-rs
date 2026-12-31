//! Motion and rendering preferences. Windows offers adapter selection when
//! acceleration is enabled and multiple devices are available.

use super::*;

impl View {
    /// The "动画" section's cards: the interface motion switch, the
    /// background throttle and the rendering backend pair.
    pub(super) fn settings_animation_cards(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<SectionCard> {
        let p = self.palette();
        // The switch shows what runs now (Argus `motion_toggle`:
        // `!cx.reduce_motion()`), and flipping it writes an explicit choice
        // in place of the system default (`Settings::ui_motion`).
        let reduce = cx.reduce_motion();
        let low_power = self.app.prefs.background_low_power;
        let pending = cx
            .try_global::<crate::app::FramePolicy>()
            .is_some_and(|policy| policy.background_low_power != low_power);
        let background_desc = match (pending, low_power) {
            (true, false) => "settings.motion.background.pendingOff",
            (true, true) => "settings.motion.background.pendingOn",
            _ => "settings.motion.background.desc",
        };
        let mut cards = vec![
            self.setting_row(
                SET_UI_MOTION,
                &theme::label("settings.motion.ui.title"),
                &theme::label("settings.motion.ui.desc"),
                switch_control(&p, !reduce, Action::UiMotion(reduce), window, cx),
            ),
            self.setting_row(
                SET_BACKGROUND_LOW_POWER,
                &theme::label("settings.motion.background.title"),
                &theme::label(background_desc),
                switch_control(&p, low_power, Action::ToggleBackgroundLowPower, window, cx),
            ),
        ];

        // 硬件加速 (Argus `settings/mod.rs:537-554`): the toggle and its
        // GpuIcon row; the request applies at once where a renderer routes
        // it (`crate::graphics`).
        let acceleration_on = self.app.settings.hardware_acceleration;
        cards.push(self.setting_row(
            SET_HARDWARE_ACCELERATION,
            &theme::label("settings.motion.acceleration.title"),
            &theme::label("settings.motion.acceleration.desc"),
            switch_control(
                &p,
                acceleration_on,
                Action::ToggleHardwareAcceleration,
                window,
                cx,
            ),
        ));

        // 渲染 GPU (Argus `settings/mod.rs:555-580` + `gpu_select`): only
        // where the adapter listing provides a real choice — fewer than two
        // adapters leaves 自动 as the sole option, so the row is omitted.
        // The card folds away while hardware acceleration is off (the choice
        // is kept for when it is on again), and the trigger fades to the
        // superseded tone while off — visible where a search shows the
        // folded card anyway (Argus `gpu_select(superseded)`).
        if bangumi_view_logic::graphics::shows_adapter_choice(self.app.graphics_adapters.len()) {
            let gpu = crate::widgets::open_select(
                crate::actions::SelectKind::GraphicsAdapter,
                &self.app,
                &p,
                window,
                cx,
            );
            let gpu = if acceleration_on {
                gpu
            } else {
                div().opacity(0.5).child(gpu).into_any_element()
            };
            cards.push(
                self.setting_row_in(
                    SET_GRAPHICS_ADAPTER,
                    &theme::label("settings.motion.gpu.title"),
                    &theme::label("settings.motion.gpu.desc"),
                    vec![gpu],
                )
                .folded("graphicsAdapter", acceleration_on),
            );
        }
        cards
    }
}
