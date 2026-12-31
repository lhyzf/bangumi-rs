//! File actions operate on the selected response, never on its text preview.
use super::*;
use attachment::{Attachment, Preview, SaveState};

pub(super) fn controls(
    file: &Attachment,
    raw: bool,
    p: &theme::Palette,
    cx: &mut Context<Inspector>,
) -> Div {
    let info = match file.preview {
        Preview::Image { width, height, .. } => format!("{width} × {height}"),
        Preview::Loading => label("network.imageLoading"),
        Preview::Failed => label("network.imageFailed"),
        Preview::None => label("network.binary"),
    };
    let save = match file.save {
        SaveState::Idle => "network.save",
        SaveState::Saving => "network.saving",
        SaveState::Saved => "network.saved",
        SaveState::Failed => "network.saveFailed",
    };
    bar(p)
        .child(div().min_w_0().truncate().text_color(p.muted).child(info))
        .child(div().flex_1())
        .when(raw && matches!(file.preview, Preview::Image { .. }), |d| {
            let key = if file.hex {
                "network.preview"
            } else {
                "network.showHex"
            };
            d.child(control(key, "net-hex", Command::ToggleHex, false, cx))
        })
        .child(control(
            save,
            "net-save",
            Command::SaveFile(file.id),
            false,
            cx,
        ))
}

pub(super) fn picture(file: &Attachment, raw: bool, p: &theme::Palette) -> Option<Div> {
    if raw && file.hex {
        return None;
    }
    let Preview::Image { texture, .. } = &file.preview else {
        return None;
    };
    Some(
        div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(320.))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(6.))
            .border_1()
            .border_color(p.stroke)
            .bg(p.layer_strong)
            .p(px(8.))
            .child(
                // Keep the layout box independent of the texture ratio.
                // GPUI's Img would otherwise size tall covers past the card.
                img(texture.clone())
                    .w_full()
                    .h(px(302.))
                    .max_h(px(302.))
                    .aspect_square()
                    .min_w_0()
                    .object_fit(ObjectFit::Contain),
            ),
    )
}
