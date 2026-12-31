//! `bangumi-app` — the application layer.
//!
//! It plugs the platform into the pure core: HTTP transport (or the demo
//! dataset), file storage for token/cache/settings, service orchestration and
//! the bangumi-data repository. No UI toolkits here; `src-gpui` drives these
//! APIs from background threads.

pub mod data_repo;
pub mod demo;
pub mod image_cache;
#[cfg(debug_assertions)]
pub mod network_debug;
pub mod persist;
pub mod protocol;
pub mod secret;
pub mod service;
pub mod store;
pub mod transport;

/// Current memory use of this process in bytes (status bar readout), as the
/// platform's own task manager reports it:
///
/// - **Windows**: the private working set — Task Manager's “Memory”, and the
///   `PrivateWorkingSetSize` Argus reads for its process rows.
/// - **macOS**: the physical footprint — Activity Monitor's “Memory”.
/// - elsewhere: the resident set size from `sysinfo`.
pub fn process_memory_bytes() -> u64 {
    #[cfg(target_os = "windows")]
    if let Some(bytes) = windows_memory::private_working_set() {
        return bytes;
    }
    #[cfg(target_os = "macos")]
    if let Some(bytes) = macos_memory::physical_footprint() {
        return bytes;
    }
    resident_bytes()
}

/// Resident set size: the fallback where no dedicated probe is available.
fn resident_bytes() -> u64 {
    use sysinfo::System;
    let mut sys = System::new();
    if let Ok(pid) = sysinfo::get_current_pid()
        && sys.refresh_process(pid)
        && let Some(proc_) = sys.process(pid)
    {
        // sysinfo 0.30 reports bytes.
        return proc_.memory();
    }
    0
}

/// macOS: the physical footprint (`phys_footprint`), what Activity Monitor
/// shows as an app's memory and what the system uses to judge memory
/// pressure. Unlike the resident size, the footprint counts
/// the pages the process actually owns — compressed pages included — and
/// leaves out clean framework pages shared with every other app.
#[cfg(target_os = "macos")]
mod macos_memory {
    /// `rusage_info_v4` exists since macOS 10.13; an older system returns
    /// the resident fallback.
    pub(super) fn physical_footprint() -> Option<u64> {
        use std::mem::MaybeUninit;
        let mut info = MaybeUninit::<libc::rusage_info_v4>::zeroed();
        let rc = unsafe {
            libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V4,
                info.as_mut_ptr() as *mut libc::rusage_info_t,
            )
        };
        if rc != 0 {
            return None;
        }
        let info = unsafe { info.assume_init() };
        (info.ri_phys_footprint > 0).then_some(info.ri_phys_footprint)
    }
}

/// Windows: `PROCESS_MEMORY_COUNTERS_EX2.PrivateWorkingSetSize`, the figure
/// Task Manager labels “Memory”.
#[cfg(target_os = "windows")]
mod windows_memory {
    use std::ffi::c_void;

    /// `PROCESS_MEMORY_COUNTERS_EX2` (`psapi.h`): the two 32-bit leading
    /// fields followed by the `SIZE_T` counters and the 64-bit
    /// `SharedCommitUsage`. Named in snake case since only the layout and
    /// `private_working_set_size` are read.
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCountersEx2 {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
        private_working_set_size: usize,
        shared_commit_usage: u64,
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCountersEx2,
            cb: u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }

    /// `ProcessMemoryCountersEx2` needs Windows 10 1709 or later. An older
    /// system may accept the prefix only: the sentinel stays and the total
    /// working set is returned; a system that refuses the larger structure
    /// falls through to `sysinfo`.
    pub(super) fn private_working_set() -> Option<u64> {
        let mut data = ProcessMemoryCountersEx2 {
            cb: std::mem::size_of::<ProcessMemoryCountersEx2>() as u32,
            private_working_set_size: usize::MAX,
            ..Default::default()
        };
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut data,
                std::mem::size_of::<ProcessMemoryCountersEx2>() as u32,
            )
        };
        if ok == 0 {
            return None;
        }
        let bytes = if data.private_working_set_size != usize::MAX {
            data.private_working_set_size as u64
        } else {
            data.working_set_size as u64
        };
        (bytes > 0).then_some(bytes)
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn the_process_memory_readout_is_plausible() {
        let bytes = process_memory_bytes();
        assert!(bytes > 0, "a running process has some memory");
        assert!(bytes < (1u64 << 40), "and not a terabyte");
    }
}

pub mod assemble;
pub mod platform;
pub use assemble::assemble_watch_progress;
pub use platform::internet_available;
pub use platform::system_dark;
pub use service::BgmService;
pub use store::Store;
pub use transport::{Transport, TransportError, USER_AGENT, UreqTransport, resolve_proxy};
