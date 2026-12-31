//! Append-only MCP audit shared by independent stdio processes.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bangumi_view_logic::ai_access::{Activity, audit};

use super::Store;

/// A busy log must not indefinitely delay a tool reply or the settings poll.
fn lock(acquire: impl Fn() -> Result<(), TryLockError>) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match acquire() {
            Ok(()) => return Ok(()),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_millis(250) => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(TryLockError::WouldBlock) => return Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

impl Store {
    pub fn mcp_log_path(&self) -> PathBuf {
        self.log_dir().join("mcp.jsonl")
    }

    pub fn append_mcp_log(&self, record: &audit::Record) -> io::Result<()> {
        let mut line = serde_json::to_vec(record).map_err(io::Error::other)?;
        line.push(b'\n');
        fs::create_dir_all(self.log_dir())?;
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(self.mcp_log_path())?;
        // Keep the tail inspection and append under one lock. Windows also
        // requires read access to lock an append handle.
        lock(|| file.try_lock())?;
        if file.metadata()?.len() != 0 {
            file.seek(SeekFrom::End(-1))?;
            let mut last = [0];
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                // Isolate an interrupted write without deleting any bytes.
                line.insert(0, b'\n');
            }
        }
        file.write_all(&line)
    }

    pub fn last_mcp_activity(&self) -> Option<Activity> {
        const TAIL: u64 = 8 * 1024;
        let mut file = File::open(self.mcp_log_path()).ok()?;
        lock(|| file.try_lock_shared()).ok()?;
        let start = file.metadata().ok()?.len().saturating_sub(TAIL);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut bytes = Vec::new();
        file.take(TAIL).read_to_end(&mut bytes).ok()?;
        let offset = if start > 0 {
            bytes.iter().position(|b| *b == b'\n')? + 1
        } else {
            0
        };
        audit::last_activity(&bytes[offset..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use audit::{Operation, Record};

    fn ping(time: i64) -> Record {
        Record::new(
            time,
            Some("示例"),
            Operation::Ping,
            None,
            Duration::ZERO,
            None,
        )
    }

    #[test]
    fn concurrent_writers_append_complete_records() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        std::thread::scope(|scope| {
            for writer in 0..4 {
                let store = &store;
                scope.spawn(move || {
                    for i in 0..20 {
                        store.append_mcp_log(&ping(writer * 20 + i)).unwrap();
                    }
                });
            }
        });
        let text = fs::read_to_string(store.mcp_log_path()).unwrap();
        assert!(text.len() > 8 * 1024);
        let mut times: Vec<_> = text
            .split_inclusive('\n')
            .map(|line| audit::last_activity(line.as_bytes()).unwrap().at)
            .collect();
        assert_eq!(
            store.last_mcp_activity().unwrap().at,
            *times.last().unwrap()
        );
        times.sort_unstable();
        assert_eq!(times, (0..80).collect::<Vec<_>>());
    }

    #[test]
    fn an_interrupted_write_does_not_hide_the_next_record() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        store.append_mcp_log(&ping(1)).unwrap();
        OpenOptions::new()
            .append(true)
            .open(store.mcp_log_path())
            .unwrap()
            .write_all(b"{\"client\":\"\xe7")
            .unwrap();
        assert_eq!(store.last_mcp_activity().unwrap().at, 1);
        store.append_mcp_log(&ping(2)).unwrap();
        assert_eq!(store.last_mcp_activity().unwrap().at, 2);
    }
}
