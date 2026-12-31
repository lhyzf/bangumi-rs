//! Reclaim interrupted atomic writes without touching active writers or login handoffs.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

pub(crate) const STALE_TEMP: Duration = Duration::from_secs(3600);

/// Match the suffix created by `write_atomic`. Other temporary files can
/// belong to a different program, even inside the profile directory.
fn is_staging_file(name: &str) -> bool {
    let mut parts = name.rsplitn(4, '.');
    parts.next() == Some("tmp")
        && parts.next().is_some_and(|s| s.parse::<u64>().is_ok())
        && parts.next().is_some_and(|s| s.parse::<u32>().is_ok())
        && parts.next().is_some_and(|s| !s.is_empty())
}

pub(super) fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(is_staging_file)
            && let Ok(meta) = entry.metadata()
            && meta.is_file()
            && let Ok(modified) = meta.modified()
            && now
                .duration_since(modified)
                .is_ok_and(|age| age > STALE_TEMP)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_only_reclaims_abandoned_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = |name| dir.path().join(name);
        for name in ["user.10.5.tmp", "notes.tmp", "login-pending.json"] {
            let file = fs::File::create(path(name)).unwrap();
            file.set_modified(SystemTime::now() - STALE_TEMP * 2)
                .unwrap();
        }
        fs::write(path("public.10.6.tmp"), b"writing").unwrap();
        sweep(dir.path());
        assert!(!path("user.10.5.tmp").exists());
        assert!(path("public.10.6.tmp").exists());
        assert!(path("notes.tmp").exists());
        assert!(path("login-pending.json").exists());
    }
}
