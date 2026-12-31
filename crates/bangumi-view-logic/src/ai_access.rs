//! Pure display logic behind the AI access settings (设置-AI 访问).
//!
//! The settings page shows client setup and the last recorded activity.
//! The parts that are text or time are computed here so they
//! stay unit-testable (Argus keeps the command and configuration text on
//! `AccessStatus` — `crates/argus-app/src/automation/protocol.rs:181-210` —
//! and the short local time in `pages/settings/mod.rs:62-74`).
//!
//! Access here is the stdio MCP server of the CLI (`bangumi-cli mcp`, the
//! `mcp` module of `bangumi-cli`), not Argus's local pipe: there is no
//! listening state to report. The client's self-reported name is a label,
//! never a basis for granting access.

use std::path::{Path, PathBuf};

pub mod audit;

/// The desktop entry point uses a flag, the CLI a subcommand.
pub fn mcp_command(
    current_exe: Option<&Path>,
    demo: bool,
    use_desktop: bool,
) -> (PathBuf, &'static [&'static str]) {
    if use_desktop {
        let fallback = if cfg!(windows) {
            "bangumi.exe"
        } else {
            "bangumi"
        };
        let program = current_exe.map_or_else(|| PathBuf::from(fallback), Path::to_owned);
        let args: &[&str] = if demo {
            &["--demo", "--mcp"]
        } else {
            &["--mcp"]
        };
        (program, args)
    } else {
        (cli_program(current_exe), cli_args(demo))
    }
}

/// Keep the copied command in the same profile as the permission switches.
pub fn cli_args(demo: bool) -> &'static [&'static str] {
    if demo { &["--demo", "mcp"] } else { &["mcp"] }
}

/// The Windows ZIP and development builds keep the separate CLI beside
/// the running GUI. The running image's extension is kept
/// (`bangumi.exe` → `bangumi-cli.exe`). Argus fills its
/// `AccessStatus.program` from `std::env::current_exe` the same way
/// (`src-gpui/src/automation.rs::command`); the runtime reads that path and
/// injects it here, so the joining stays pure and testable.
///
/// Fall back to `PATH` lookup when the executable directory is unavailable.
pub fn cli_program(current_exe: Option<&Path>) -> PathBuf {
    let Some(exe) = current_exe else {
        return PathBuf::from("bangumi-cli");
    };
    let Some(dir) = exe.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
        return PathBuf::from("bangumi-cli");
    };
    let name = match exe.extension() {
        Some(extension) => format!("bangumi-cli.{}", extension.to_string_lossy()),
        None => "bangumi-cli".to_owned(),
    };
    dir.join(name)
}

/// The command as a command line: the program quoted where it has a space,
/// as a client's "command" box or a shell takes it (Argus
/// `AccessStatus::command_line`, `protocol.rs:181-195`).
pub fn command_line<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts
        .into_iter()
        .map(|part| {
            if part.is_empty() || part.contains([' ', '\t']) {
                format!("\"{part}\"")
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The entry most clients' configuration files take (`mcpServers`, a
/// command started over standard input and output — Argus
/// `AccessStatus::client_config`, `protocol.rs:197-210`).
pub fn client_config(name: &str, command: &str, args: &[&str]) -> String {
    let config = serde_json::json!({
        "mcpServers": {
            name: {
                "command": command,
                "args": args,
            }
        }
    });
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Allowed,
    Failed,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activity {
    pub at: i64,
    pub client: Option<String>,
    pub outcome: Outcome,
}

/// Use Argus's 64-character limit, but reject suspicious labels altogether
/// before writing to disk. A path, URL, email or control character must
/// never turn into a plausible product name by stripping punctuation.
pub fn client_name(value: &str) -> Option<String> {
    if value.chars().nth(64).is_some()
        || !value.chars().any(char::is_alphabetic)
        || !value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '+' | '(' | ')'))
    {
        return None;
    }
    let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = name.to_ascii_lowercase();
    if lower.split_ascii_whitespace().any(|word| {
        matches!(
            word,
            "bearer" | "basic" | "token" | "password" | "access_token" | "refresh_token"
        ) || ["sk-", "ghp_", "github_pat_", "eyj", "--"]
            .iter()
            .any(|prefix| word.starts_with(prefix))
            || (word.len() >= 32 && word.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
    }) {
        return None;
    }
    Some(name)
}

/// Only complete JSON lines contribute to the settings card.
pub fn last_activity(log: &str) -> Option<Activity> {
    audit::last_activity(log.as_bytes())
}

pub fn last_access_ms(log: &str) -> Option<i64> {
    last_activity(log).map(|activity| activity.at)
}

/// Show seconds so two polls in the same minute are distinguishable.
pub fn short_time(ms: i64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(
        ms.div_euclid(1000),
        (ms.rem_euclid(1000) * 1_000_000) as u32,
    ) {
        chrono::LocalResult::Single(at) => at.format("%m-%d %H:%M:%S").to_string(),
        _ => crate::format::missing(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(stamp: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(stamp)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn demo_and_real_client_commands_use_their_own_profile() {
        assert_eq!(cli_args(false), ["mcp"]);
        assert_eq!(cli_args(true), ["--demo", "mcp"]);
    }

    #[test]
    fn the_cli_program_is_the_running_image_s_sibling() {
        assert_eq!(
            cli_program(Some(Path::new("/srv/build/target/debug/bangumi"))),
            PathBuf::from("/srv/build/target/debug/bangumi-cli")
        );
    }

    #[test]
    fn desktop_mcp_keeps_the_login_executable_and_profile() {
        let exe = Path::new("/Applications/Contoso.app/Contents/MacOS/bangumi");
        let (program, args) = mcp_command(Some(exe), false, true);
        assert_eq!(program, exe);
        assert_eq!(args, ["--mcp"]);
        assert_eq!(mcp_command(Some(exe), true, true).1, ["--demo", "--mcp"]);
        let (program, args) = mcp_command(Some(Path::new("bin/bangumi.exe")), true, false);
        assert_eq!(program, Path::new("bin/bangumi-cli.exe"));
        assert_eq!(args, ["--demo", "mcp"]);
    }

    #[test]
    fn the_cli_keeps_the_running_image_s_extension() {
        assert_eq!(
            cli_program(Some(Path::new("/srv/build/bin/bangumi.exe"))),
            PathBuf::from("/srv/build/bin/bangumi-cli.exe")
        );
    }

    #[test]
    fn without_a_directory_the_cli_is_its_plain_name() {
        assert_eq!(cli_program(None), PathBuf::from("bangumi-cli"));
        assert_eq!(
            cli_program(Some(Path::new("bangumi"))),
            PathBuf::from("bangumi-cli")
        );
    }

    #[test]
    fn the_command_line_quotes_parts_with_spaces() {
        assert_eq!(command_line(["bangumi-cli", "mcp"]), "bangumi-cli mcp");
        assert_eq!(
            command_line(["/opt/Bangumi CLI/bin/bangumi-cli", "mcp"]),
            "\"/opt/Bangumi CLI/bin/bangumi-cli\" mcp"
        );
    }

    #[test]
    fn the_client_config_is_the_mcp_servers_entry() {
        let config = client_config("bangumi", "bangumi-cli", &["mcp"]);
        let parsed: serde_json::Value = serde_json::from_str(&config).unwrap();
        assert_eq!(
            parsed,
            serde_json::json!({
                "mcpServers": {
                    "bangumi": {
                        "command": "bangumi-cli",
                        "args": ["mcp"],
                    }
                }
            })
        );
    }

    #[test]
    fn client_names_only_keep_short_product_labels() {
        assert_eq!(
            client_name("  示例  Client-2.0  ").as_deref(),
            Some("示例 Client-2.0")
        );
        assert_eq!(client_name(&"名".repeat(64)), Some("名".repeat(64)));
        for invalid in [
            "",
            "-",
            "123",
            "Client\nforged",
            "Client\tforged",
            "Client\u{202e}hidden",
            "https://example.invalid/",
            "name@example.invalid",
            r"C:\Example\Client",
            "Bearer private",
            "Example --profile private",
            "Example 12345678-abcd-1234-abcd-123456789012",
            "eyJexample.value.invalid",
            "sk-private",
            &"名".repeat(65),
        ] {
            assert_eq!(client_name(invalid), None);
        }
    }

    #[test]
    fn activity_distinguishes_denial_from_an_allowed_call_that_failed() {
        use audit::{ErrorKind, Operation, Record, Tool};
        for (error, expected) in [
            (None, Outcome::Allowed),
            (Some(ErrorKind::ToolFailed), Outcome::Failed),
            (Some(ErrorKind::WriteDisabled), Outcome::Denied),
        ] {
            let record = Record::new(
                123,
                Some("Example Client"),
                Operation::Call,
                Some(Tool::SetEpisodeStatus),
                std::time::Duration::from_millis(125),
                error,
            );
            let log = format!("{}\n", serde_json::to_string(&record).unwrap());
            let parsed: serde_json::Value = serde_json::from_str(&log).unwrap();
            assert_eq!(parsed["duration_ms"], 125);
            let activity = last_activity(&log).unwrap();
            assert_eq!(activity.client.as_deref(), Some("Example Client"));
            assert_eq!(activity.outcome, expected);
        }
    }

    #[test]
    fn the_last_access_is_the_last_parsable_line() {
        let log = r#"{"time_ms":1,"duration_ms":0,"client":"Example","operation":"ping","tool":null,"decision":"allowed","result":"ok","error":null}
{"time_ms":2,"duration_ms":0,"client":null,"operation":"ping","tool":null,"decision":"allowed","result":"ok","error":null}
"#;
        assert_eq!(last_activity(log).unwrap().client, None);
        assert_eq!(last_access_ms(log), Some(2));
        assert!(
            last_activity("2026-12-23T10:00:00Z tools/call get_progress allowed ok\n").is_none()
        );
        let path = log.replace("\"client\":null", "\"client\":\"/example/client\"");
        assert_eq!(last_activity(&path).unwrap().client, None);
    }

    #[test]
    fn a_torn_final_line_falls_back_to_the_one_before() {
        let first = r#"{"time_ms":1,"duration_ms":0,"client":"Example","operation":"ping","tool":null,"decision":"allowed","result":"ok","error":null}
"#;
        let second = first.replace("\"time_ms\":1", "\"time_ms\":2");
        for tail in [
            "{\"time_ms\":2,",
            "{\"time_ms\":2}\n",
            second.trim_end(),
            &first.replace("allowed", "denied"),
            &first.replace("ping", "untrusted"),
        ] {
            assert!(last_activity(tail).is_none());
            assert_eq!(last_access_ms(&format!("{first}{tail}")), Some(1));
        }
        assert_eq!(last_access_ms(""), None);
        assert_eq!(last_access_ms("\n \n"), None);
    }

    #[test]
    fn the_short_time_reads_month_day_hour_minute() {
        let text = short_time(ms("2026-12-23T10:05:00.250+08:00"));
        let (date, clock) = text.split_once(' ').expect("date and clock");
        assert_eq!(date.len(), 5);
        assert_eq!(clock.len(), 8);
    }
}
