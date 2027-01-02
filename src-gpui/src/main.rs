//! Desktop entry point. MCP and packaging probes use inherited pipes.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use bangumi_app::demo::DemoTransport;
use bangumi_app::store::Store;
use bangumi_app::{BgmService, Transport, UreqTransport};
use bangumi_native::service_holder::ServiceHandle;
use bangumi_native::state::App;
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // Packaging probes must never open a profile or register the callback.
    if args.get(1).map(String::as_str) == Some("--bangumi-package-info") {
        // A shell can close the output pipe as soon as it launches a GUI.
        let _ = writeln!(
            io::stdout().lock(),
            "{}",
            serde_json::json!({
                "version": env!("CARGO_PKG_VERSION"),
                "target": if bangumi_core::MICROSOFT_STORE { "microsoft-store" } else { "direct" },
                "arch": std::env::consts::ARCH,
                "scheme": bangumi_app::protocol::SCHEME,
                "debug": cfg!(debug_assertions),
                "oauth": bangumi_core::oauth_configured(),
            })
        );
        return ExitCode::SUCCESS;
    }
    let demo = args.iter().any(|a| a == "--demo") || std::env::var("BANGUMI_DEMO").is_ok();
    // An unsupported launch mode must not open a window or acquire the GUI lock.
    if let Some(mode) = args.get(1)
        && mode.starts_with("--")
        && !matches!(
            mode.as_str(),
            "--mcp"
                | "--demo"
                | "--page"
                | "--modal"
                | "--subject"
                | "--width"
                | "--height"
                | "--network-debug"
        )
    {
        let _ = writeln!(io::stderr().lock(), "unsupported launch option");
        return ExitCode::from(2);
    }
    if args.iter().any(|a| a == "--mcp") {
        if let Err(message) = bangumi_mcp::run_stdio(demo) {
            let _ = writeln!(
                io::stderr().lock(),
                "{}",
                serde_json::json!({ "error": message })
            );
            return ExitCode::from(2);
        }
        return ExitCode::SUCCESS;
    }
    // Explicit `--width`/`--height` pose the window (the screenshot
    // workflow); with neither flag the last saved geometry is restored.
    let size = if args.iter().any(|a| a == "--width" || a == "--height") {
        let width = args
            .iter()
            .position(|a| a == "--width")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(1180.0);
        let height = args
            .iter()
            .position(|a| a == "--height")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(780.0);
        Some((width, height))
    } else {
        None
    };

    let page_arg = args
        .iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1))
        .and_then(|name| match name.as_str() {
            "progress" => Some(bangumi_view_logic::page::Page::Progress),
            "collection" => Some(bangumi_view_logic::page::Page::Collection),
            "calendar" => Some(bangumi_view_logic::page::Page::Calendar),
            "search" => Some(bangumi_view_logic::page::Page::Search),
            "episode" => Some(bangumi_view_logic::page::Page::Episode),
            "detail" => Some(bangumi_view_logic::page::Page::Detail),
            "settings" => Some(bangumi_view_logic::page::Page::Settings),
            "about" => Some(bangumi_view_logic::page::Page::About),
            "login" => Some(bangumi_view_logic::page::Page::Login),
            _ => None,
        });
    let modal_arg = args
        .iter()
        .position(|a| a == "--modal")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let subject_arg: i64 = args
        .iter()
        .position(|a| a == "--subject")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);

    // `--demo` opens the isolated sibling profile: the
    // demo settings/preferences/cache and the callback endpoint all live
    // there, and the real per-user directory is never touched.
    let store = match Store::open_default_for(demo) {
        Ok(store) => store,
        Err(_) => {
            let _ = writeln!(io::stderr().lock(), "cannot open the data directory");
            return ExitCode::FAILURE;
        }
    };
    let data_dir = store.dir().to_path_buf();

    let redirect = args
        .iter()
        .find(|a| bangumi_view_logic::login::is_redirect_url(a))
        .cloned();
    // Keep ownership until the event loop exits. A secondary GUI never
    // initializes the service.
    let _owner = match bangumi_app::protocol::RedirectServer::start_or_forward(
        &data_dir,
        bangumi_app::protocol::RedirectInbox::shared().clone(),
        redirect.as_deref(),
    ) {
        Ok(Some(owner)) => owner,
        Ok(None) => {
            #[cfg(target_os = "macos")]
            if redirect.is_none() {
                bangumi_native::app::forward_launch_urls(data_dir);
            }
            return ExitCode::SUCCESS;
        }
        Err(_) => {
            let _ = writeln!(
                io::stderr().lock(),
                "cannot acquire or contact the GUI instance"
            );
            return ExitCode::FAILURE;
        }
    };
    if !demo
        && bangumi_core::oauth_configured()
        && bangumi_app::protocol::register_scheme(&data_dir).is_err()
    {
        let _ = writeln!(
            io::stderr().lock(),
            "cannot register the login callback scheme"
        );
    }

    let settings = store
        .load_json::<bangumi_view_logic::prefs::Settings>("settings.json")
        .unwrap_or_default();
    let transport: Box<dyn Transport> = if demo {
        Box::new(DemoTransport)
    } else {
        Box::new(UreqTransport::with_proxy(
            &settings.proxy_mode,
            &settings.proxy_url,
        ))
    };
    let service = BgmService::new(transport, store, demo);
    let handle = ServiceHandle::new(service);
    // Warm the bangumi-data parse before the window exists. The progress
    // page's cache-first paint needs it for the air-time inference, and
    // starting it here overlaps the parse with the rest of the app setup
    // instead of leaving it on the first-frame path.
    {
        let warm = handle.clone();
        std::thread::spawn(move || {
            let _ = warm.read(|s| s.load_dataset());
        });
    }

    // Apply the saved locale to both the app and Kit (Argus `catalog.rs`).
    bangumi_native::catalog::register();
    bangumi_native::catalog::set_locale(bangumi_app::platform::resolve_language(
        &settings.language,
    ));
    // The font list (and any name list) sorts through the interface
    // language's collation (Argus `platform/mod.rs:16`).
    bangumi_app::platform::install_collation();

    // Session restore runs inside the UI once the window exists, so its
    // follow-up effects (page loads) are not dropped.
    let state = App::new(handle.clone());

    let startup = bangumi_native::app::Startup {
        #[cfg(debug_assertions)]
        network_debug: args.iter().any(|a| a == "--network-debug"),
        page: page_arg,
        modal: modal_arg,
        subject_id: subject_arg,
        redirect,
    };
    if bangumi_native::app::run(state, size, startup).is_err() {
        let _ = writeln!(io::stderr().lock(), "failed to start the application");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
