//! Like Argus frontend/monitors.rs, upload one in-memory RenderImage.
//! GPUI's async save dialog owns the active window on every host, without
//! the elevated Windows owner workaround in Argus platform/file_picker.rs.

use super::*;
use bangumi_app::network_debug::ResponseFile;

pub(super) struct Attachment {
    pub id: u64,
    file: ResponseFile,
    pub preview: Preview,
    pub hex: bool,
    pub save: SaveState,
}

pub(super) enum Preview {
    None,
    Loading,
    Failed,
    Image {
        texture: Arc<RenderImage>,
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveState {
    Idle,
    Saving,
    Saved,
    Failed,
}

impl Attachment {
    pub fn show_image(&self) -> bool {
        !self.hex && matches!(self.preview, Preview::Image { .. } | Preview::Loading)
    }
}

impl Inspector {
    pub(super) fn discard_attachment(&mut self, cx: &mut App) {
        if let Some(Attachment {
            preview: Preview::Image { texture, .. },
            ..
        }) = self.attachment.take()
        {
            cx.drop_image(texture, None);
        }
    }

    pub(super) fn update_attachment(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected();
        if selected.map(|row| row.id) == self.attachment.as_ref().map(|file| file.id) {
            return;
        }
        let next = selected.and_then(|row| {
            let reply = row.reply.as_ref()?;
            let file = reply.original.file()?;
            Some((row.id, file))
        });
        self.discard_attachment(cx);
        let Some((id, file)) = next else { return };
        let image = file.is_image();
        self.attachment = Some(Attachment {
            id,
            file: file.clone(),
            hex: false,
            save: SaveState::Idle,
            preview: if image {
                Preview::Loading
            } else {
                Preview::None
            },
        });
        if !image {
            return;
        }
        let task = cx
            .background_executor()
            .spawn(async move { std::panic::catch_unwind(|| file.preview()).ok().flatten() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Returning to a row can have two decodes in flight. Install
                // only the first result so an uploaded texture is never lost.
                let Some(current) = this
                    .attachment
                    .as_mut()
                    .filter(|f| f.id == id && matches!(f.preview, Preview::Loading))
                else {
                    return;
                };
                current.preview = match result {
                    Some(data) => Preview::Image {
                        texture: Arc::new(RenderImage::new(vec![data.frame])),
                        width: data.width,
                        height: data.height,
                    },
                    None => Preview::Failed,
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn save_attachment(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(attachment) = self
            .attachment
            .as_mut()
            .filter(|f| f.id == id && f.save != SaveState::Saving)
        else {
            return;
        };
        // Bind the dialog to the exact response, even if a new request arrives.
        let file = attachment.file.clone();
        attachment.save = SaveState::Saving;
        self.pinned = Some(id);
        let path = cx.prompt_for_new_path(std::path::Path::new(""), Some(&file.suggested_name(id)));
        cx.spawn(async move |this, cx| {
            let status = match path.await {
                Ok(Ok(None)) => SaveState::Idle,
                Ok(Ok(Some(path))) => {
                    cx.background_executor()
                        .spawn(async move {
                            match std::panic::catch_unwind(|| file.save(&path)) {
                                Ok(Ok(())) => SaveState::Saved,
                                _ => SaveState::Failed,
                            }
                        })
                        .await
                }
                _ => SaveState::Failed,
            };
            let _ = this.update(cx, |this, cx| {
                if let Some(current) = this.attachment.as_mut().filter(|f| f.id == id) {
                    current.save = status;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
