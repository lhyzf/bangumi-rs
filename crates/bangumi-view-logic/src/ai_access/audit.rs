//! Shared MCP audit schema. Only the product label is free text.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{Activity, Outcome, client_name};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    #[serde(rename = "session/start")]
    SessionStart,
    Initialize,
    Ping,
    #[serde(rename = "tools/list")]
    List,
    #[serde(rename = "tools/call")]
    Call,
    Unknown,
}

/// Dispatch and logging share this closed set. Unknown names cannot enter a record.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    GetOverview,
    GetProgress,
    ListCollections,
    GetCalendar,
    SearchSubjects,
    GetSubject,
    GetAirSites,
    GetCacheSize,
    SetEpisodeStatus,
    MarkEpisodesWatchedThrough,
    SetCollectionStatus,
}

impl Tool {
    pub fn named(name: &str) -> Option<Self> {
        use serde::de::value::{Error, StrDeserializer};
        Self::deserialize(StrDeserializer::<Error>::new(name)).ok()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    InvalidBatch,
    UnknownMethod,
    MissingName,
    UnknownTool,
    InvalidArguments,
    Disabled,
    WriteDisabled,
    ToolFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Decision {
    Allowed,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Execution {
    Ok,
    NotRun,
    Failed,
}

fn status(error: Option<ErrorKind>) -> (Decision, Execution, Outcome) {
    match error {
        None => (Decision::Allowed, Execution::Ok, Outcome::Allowed),
        Some(ErrorKind::ToolFailed) => (Decision::Allowed, Execution::Failed, Outcome::Failed),
        Some(_) => (Decision::Denied, Execution::NotRun, Outcome::Denied),
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    time_ms: i64,
    client: Option<String>,
    operation: Operation,
    tool: Option<Tool>,
    decision: Decision,
    duration_ms: u64,
    result: Execution,
    error: Option<ErrorKind>,
}

impl Record {
    pub fn new(
        time_ms: i64,
        client: Option<&str>,
        operation: Operation,
        tool: Option<Tool>,
        duration: Duration,
        error: Option<ErrorKind>,
    ) -> Self {
        let (decision, result, _) = status(error);
        Self {
            time_ms,
            client: client.and_then(client_name),
            operation,
            tool,
            decision,
            duration_ms: duration.as_millis().try_into().unwrap_or(u64::MAX),
            result,
            error,
        }
    }

    fn activity(self) -> Option<Activity> {
        let (decision, result, outcome) = status(self.error);
        if self.decision != decision || self.result != result {
            return None;
        }
        chrono::DateTime::from_timestamp_millis(self.time_ms)?;
        Some(Activity {
            at: self.time_ms,
            client: self.client.as_deref().and_then(client_name),
            outcome,
        })
    }
}

/// A truncated UTF-8 sequence only invalidates its own line.
pub fn last_activity(bytes: &[u8]) -> Option<Activity> {
    bytes
        .split_inclusive(|b| *b == b'\n')
        .rev()
        .find_map(|line| {
            let line = line.strip_suffix(b"\n")?;
            serde_json::from_slice::<Record>(line).ok()?.activity()
        })
}
