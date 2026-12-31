//! `bangumi-cli` — the command-line face of the Bangumi service layer.
//!
//! CLI and MCP share the desktop session, settings and cache through the same
//! data directory. The desktop handles browser authorization. Demo commands
//! use an isolated profile and can run offline.
//!
//! The command table lives in [`commands`]; the same table is the intended
//! tool surface of the MCP interface, so both entry points share one
//! implementation and one set of output shapes.

pub mod commands;
pub mod mcp;

use commands::Command;
use std::process::ExitCode;

/// Run the same CLI from a console executable or the macOS app's `--cli` mode.
pub fn run(args: &[String], invocation: &str) -> ExitCode {
    let (demo, cmd) = match commands::parse_for(args, invocation) {
        Ok(parsed) => parsed,
        Err(message) => return fail(2, &message),
    };
    if cmd == Command::Help {
        println!("{invocation} {}", commands::USAGE);
        return ExitCode::SUCCESS;
    }
    if cmd == Command::Mcp {
        return match mcp::run_stdio(demo) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(2, &message),
        };
    }
    let (service, _store) = match commands::build_service(demo) {
        Ok(built) => built,
        Err(message) => return fail(1, &message),
    };
    match commands::execute(&service, cmd) {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(_) => fail(1, "cannot serialize the answer"),
        },
        Err(message) => fail(1, &message),
    }
}

fn fail(code: u8, message: &str) -> ExitCode {
    eprintln!("{}", serde_json::json!({ "error": message }));
    ExitCode::from(code)
}
