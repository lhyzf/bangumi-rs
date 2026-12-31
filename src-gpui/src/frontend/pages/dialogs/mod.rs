//! 弹窗（修改条目状态 / 设置放送站点）
//!
//! The dialog bodies are in `collection_edit` (评分和吐槽) and `sites`
//! (放送站点); `frontend/overlays.rs` picks the body for the open
//! `ModalKind` and wraps it in the shared dialog frame.

use super::*;

mod collection_edit;
mod sites;
