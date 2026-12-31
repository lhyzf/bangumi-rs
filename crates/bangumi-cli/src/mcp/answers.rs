//! The answers' boundary: what the tools return is these shapes (and the
//! CLI's output types, which the two entry points share), never the API's
//! own models — renaming an internal field does not change what a client
//! reads. Nothing here carries the session token. Adapted in role from
//! Argus `automation/answers.rs`.

use serde::Serialize;
use serde_json::Value;

use bangumi_app::service::BgmService;

use crate::commands::{self, Command};
use crate::mcp::tools::Task;

/// `get_overview`: the account, the cache and the clock.
#[derive(Serialize)]
pub struct Overview {
    /// The logged-in user, or null.
    pub user: Value,
    /// Whether the session token is present.
    pub logged_in: bool,
    /// Local cache size in bytes.
    pub cache_bytes: u64,
    /// Unix milliseconds of the answer's moment.
    pub now_ms: i64,
    /// Seconds east of UTC in local time at that moment.
    pub offset_seconds: i32,
}

/// Compose the overview from the shared command layer.
pub fn overview(service: &BgmService, now_ms: i64, offset_seconds: i32) -> Value {
    let user = commands::execute(service, Command::Whoami).unwrap_or(Value::Null);
    let cache_bytes = service.cache_file_len();
    serde_json::to_value(Overview {
        user,
        logged_in: service.is_login(),
        cache_bytes,
        now_ms,
        offset_seconds,
    })
    .unwrap()
}

/// The answer to a task, as the compact JSON the tool result carries.
pub fn answer(
    service: &BgmService,
    task: &Task,
    now_ms: i64,
    offset_seconds: i32,
) -> Result<Value, String> {
    match task {
        Task::Cmd(cmd) => commands::execute(service, cmd.clone()),
        Task::Overview => Ok(overview(service, now_ms, offset_seconds)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overview_carries_no_token() {
        let overview = Overview {
            user: Value::Null,
            logged_in: true,
            cache_bytes: 12,
            now_ms: 0,
            offset_seconds: 8 * 3600,
        };
        let text = serde_json::to_string(&overview).unwrap();
        for forbidden in ["token", "refresh", "secret", "authorization"] {
            assert!(!text.contains(forbidden), "{forbidden} leaked: {text}");
        }
    }
}
