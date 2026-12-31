//! Right-click copy behavior: how the reducer assembles a
//! text cluster's copy menu and what choosing an entry puts on the clipboard
//! path, plus the detail rows the named entries copy.

use bangumi_app::BgmService;
use bangumi_app::demo::DemoTransport;
use bangumi_app::store::Store;
use bangumi_core::models::*;
use bangumi_native::actions::{Action, CopyMenu, CopyRow, Effect};
use bangumi_native::reduce::reduce;
use bangumi_native::service_holder::ServiceHandle;
use bangumi_native::state::{App, DetailState};

fn app() -> App {
    // The assembly tests read exact copy: register the embedded catalogs
    // and pin the source language so neither the machine's locale nor a
    // missing registration can move the strings under them.
    bangumi_view_logic::catalog::register();
    bangumi_core::i18n::set_locale(bangumi_core::i18n::Locale::ZhCn);
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("bangumi-copy-{}-{seq}", std::process::id()));
    let store = Store::open(dir).unwrap();
    let service = BgmService::new(Box::new(DemoTransport), store, true);
    App::new(ServiceHandle::new(service))
}

fn sample_menu() -> CopyMenu {
    CopyMenu {
        all: Some(CopyRow::new("条目信息", "中文名：芙莉莲\n话数：28")),
        rows: vec![
            CopyRow::new("中文名", "芙莉莲"),
            // An empty value stays in the menu, disabled (Argus's `nothing`).
            CopyRow::new("话数", ""),
        ],
    }
}

#[test]
fn copy_menu_lists_named_entries_and_disables_empty_ones() {
    let mut app = app();
    let effects = reduce(&mut app, Action::OpenCopyMenu(10., 20., sample_menu()));
    assert!(matches!(effects.as_slice(), [Effect::Notify]));
    let menu = app.menu.as_ref().expect("the menu opened");
    assert_eq!(menu.anchor, (10., 20.));
    let labels: Vec<&str> = menu.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        ["复制条目信息", "", "复制中文名", "复制话数"],
        "an aggregate first, then a separator, then the named rows"
    );
    assert!(menu.items[1].separator);
    assert!(!menu.items[2].disabled);
    assert!(menu.items[3].disabled, "an empty value copies nothing");
}

#[test]
fn choosing_an_entry_copies_its_text_and_confirms_the_label() {
    let mut app = app();
    reduce(&mut app, Action::OpenCopyMenu(10., 20., sample_menu()));
    // The aggregate entry copies the shown lines; the toast names it.
    let effects = reduce(&mut app, Action::MenuClick(vec![0]));
    assert!(
        effects.contains(&Effect::Copy("中文名：芙莉莲\n话数：28".to_string())),
        "{effects:?}"
    );
    assert!(
        effects.contains(&Effect::Toast(
            bangumi_core::tr!("actions.copied", what = "条目信息"),
            bangumi_native::state::NotifyType::Message,
        )),
        "{effects:?}"
    );
    assert!(app.menu.is_none(), "choosing closes the menu");

    // A named row copies its bare value under the same rule.
    let effects = reduce(&mut app, Action::MenuClick(vec![usize::MAX]));
    assert!(
        effects.is_empty(),
        "an unknown path does nothing: {effects:?}"
    );
    reduce(&mut app, Action::OpenCopyMenu(10., 20., sample_menu()));
    let effects = reduce(&mut app, Action::MenuClick(vec![2]));
    assert!(
        effects.contains(&Effect::Copy("芙莉莲".to_string())),
        "{effects:?}"
    );
    assert!(
        effects.contains(&Effect::Toast(
            bangumi_core::tr!("actions.copied", what = "中文名"),
            bangumi_native::state::NotifyType::Message,
        )),
        "{effects:?}"
    );
}

#[test]
fn an_empty_value_never_reaches_the_clipboard() {
    let mut app = app();
    let effects = reduce(
        &mut app,
        Action::CopyText(String::new(), "话数".to_string()),
    );
    assert!(effects.is_empty(), "{effects:?}");
}

#[test]
fn detail_rows_pair_each_label_with_its_bare_value() {
    bangumi_view_logic::catalog::register();
    bangumi_core::i18n::set_locale(bangumi_core::i18n::Locale::ZhCn);
    let subject = SubjectLarge {
        base: SubjectBase {
            id: 42,
            kind: SubjectType::Anime as i64,
            name: "Frieren".to_string(),
            name_cn: "芙莉莲".to_string(),
            air_date: "2026-01-04".to_string(),
            air_weekday: 7,
            ..Default::default()
        },
        eps: Some(vec![Episode::default(), Episode::default()]),
        ..Default::default()
    };
    let detail = DetailState::from_subject(&subject);
    let row = |key: &str| match key {
        "nameCn" => (
            bangumi_core::tr!("pages.detail.rowLabel.nameCn"),
            "芙莉莲".to_string(),
        ),
        "eps" => (
            bangumi_core::tr!("pages.detail.rowLabel.eps"),
            "2".to_string(),
        ),
        _ => (String::new(), String::new()),
    };
    assert!(
        detail.info_rows.contains(&row("nameCn")),
        "{:?}",
        detail.info_rows
    );
    assert!(
        detail.info_rows.contains(&row("eps")),
        "{:?}",
        detail.info_rows
    );
    // The shown lines and the menu rows describe the same rows, and the
    // display name is rewritten while the original name stays reachable.
    assert_eq!(detail.info_rows.len(), detail.info.lines().count());
    assert!(
        detail
            .info
            .contains(&bangumi_core::tr!("pages.detail.row.eps", value = 2))
    );
    assert_eq!(detail.name, "芙莉莲");
    assert_eq!(detail.original, "Frieren");
}

#[test]
fn untranslated_book_shows_original_without_an_empty_copy_row() {
    bangumi_view_logic::catalog::register();
    let mut subject = SubjectLarge::default();
    subject.base.kind = SubjectType::Book as i64;
    subject.base.name = "月下航路".into();
    subject.base.air_date = "2024-01-01".into();
    for missing in ["", "   ", "　"] {
        subject.base.name_cn = missing.into();
        let detail = DetailState::from_subject(&subject);
        assert_eq!(detail.name, "月下航路");
        assert_eq!(detail.original, detail.name);
        assert!(
            !detail
                .info
                .contains(&bangumi_core::tr!("pages.detail.rowLabel.nameCn"))
        );
        assert!(detail.info_rows.iter().all(|(_, value)| !value.is_empty()));
        assert_eq!(detail.info_rows.len(), detail.info.lines().count());
    }
}

#[test]
fn an_empty_summary_stays_empty_so_the_section_can_collapse() {
    bangumi_view_logic::catalog::register();
    bangumi_core::i18n::set_locale(bangumi_core::i18n::Locale::ZhCn);
    // No summary: the state keeps it empty (no 「暂无简介」 placeholder), so
    // the detail page's `!summary.is_empty()` guard drops heading and body.
    assert!(
        DetailState::from_subject(&SubjectLarge::default())
            .summary
            .is_empty()
    );

    let mut subject = SubjectLarge::default();
    subject.base.summary = "只有这一段简介。".to_string();
    assert_eq!(
        DetailState::from_subject(&subject).summary,
        "只有这一段简介。"
    );
}
