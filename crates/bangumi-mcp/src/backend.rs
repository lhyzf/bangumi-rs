//! The real [`Backend`]: one `BgmService` over the shared store, and the
//! settings gates of the 自动化（MCP） group — `mcp_enabled` /
//! `mcp_write_enabled` re-read before every call (a switch flipped in the
//! app takes effect on the next one), `mcp_log` appending one audit line
//! per call to `logs/mcp.jsonl`. The token is never logged.

use bangumi_app::service::BgmService;
use bangumi_app::store::Store;
use bangumi_view_logic::ai_access::audit::Record;
use bangumi_view_logic::prefs::Settings;

use super::Backend;
use super::answers;
use super::tools::Task;

pub struct ServiceBackend {
    service: BgmService,
    store: Store,
}

impl ServiceBackend {
    /// Match the desktop profile and defer cache writes to a running window.
    pub(crate) fn open(demo: bool) -> Result<Self, String> {
        let store = Store::open_default_for(demo)
            .map_err(|_| "cannot open the data directory".to_string())?;
        let transport: Box<dyn bangumi_app::Transport> = if demo {
            Box::new(bangumi_app::demo::DemoTransport)
        } else {
            let settings = store
                .load_json::<Settings>("settings.json")
                .unwrap_or_default();
            Box::new(bangumi_app::UreqTransport::with_proxy(
                &settings.proxy_mode,
                &settings.proxy_url,
            ))
        };
        let service = BgmService::with_deferred_session(transport, store.clone(), demo);
        service.defer_cache_to_gui();
        Ok(Self::new(service, store))
    }

    pub fn new(service: BgmService, store: Store) -> Self {
        Self { service, store }
    }

    /// The settings as they are now, not as they were at startup.
    fn settings(&self) -> Settings {
        self.store
            .load_json::<Settings>("settings.json")
            .unwrap_or_default()
    }
}

impl Backend for ServiceBackend {
    fn ask(&mut self, task: Task) -> Result<serde_json::Value, String> {
        let now = self.now();
        answers::answer(&self.service, task, now, self.offset_at(now))
    }

    fn now(&self) -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    fn offset_at(&self, _ms: i64) -> i32 {
        chrono::Local::now().offset().local_minus_utc()
    }

    fn access(&mut self) -> Result<(), String> {
        if self.settings().mcp_enabled {
            Ok(())
        } else {
            Err("MCP 接口未启用。请让用户在「设置 → AI 访问」中手动开启「允许 AI 客户端访问」。禁止修改 Bangumi 的配置或通过其他途径绕过权限限制。".into())
        }
    }

    fn write_access(&mut self) -> Result<(), String> {
        if self.settings().mcp_write_enabled {
            Ok(())
        } else {
            Err("写操作未启用。请停止写入，让用户在「设置 → AI 访问」中手动开启「允许写操作」，经用户确认后再重试。禁止修改 Bangumi 的配置或通过其他途径绕过权限限制。".into())
        }
    }

    fn log(&mut self, record: &Record) {
        if self.settings().mcp_log {
            let _ = self.store.append_mcp_log(record);
        }
    }
}
