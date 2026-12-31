//! Headless windows backed by a demo service and a separate test profile.

use bangumi_app::{BgmService, demo::DemoTransport, store::Store};
use bangumi_native::{frontend::View, service_holder::ServiceHandle, state::App};
use gpui_kit::base::Root;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use std::cell::OnceCell;
use std::rc::Rc;

pub fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub fn demo_window(
    cx: &mut TestAppContext,
    name: &'static str,
) -> (Entity<View>, VisualTestContext) {
    bangumi_view_logic::catalog::register();
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
        bangumi_native::theme::install_surface(cx);
    });
    let slot = Rc::new(OnceCell::new());
    let content = slot.clone();
    let handle = cx.open_window(size(px(850.), px(600.)), move |window, cx| {
        let path =
            std::env::temp_dir().join(format!("bangumi-window-{name}-{}", std::process::id()));
        let service = BgmService::new(Box::new(DemoTransport), Store::open(path).unwrap(), true);
        let app = App::new(ServiceHandle::new(service));
        let view = cx.new(|cx| View::new(app, window, cx));
        let _ = content.set(view.clone());
        Root::new(view, window, cx)
    });
    let mut cx = VisualTestContext::from_window(handle.into(), cx);
    redraw(&mut cx);
    (slot.get().unwrap().clone(), cx)
}
