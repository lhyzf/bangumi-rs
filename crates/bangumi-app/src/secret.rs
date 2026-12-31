//! Windows stores a user-scoped DPAPI blob. macOS uses one login Keychain
//! entry per profile. Other processes running as the same user can also
//! call the platform APIs.

use std::io;
use std::path::Path;

#[cfg(not(target_os = "macos"))]
const MAGIC: &[u8; 4] = b"BRS1";

/// Replace the session in the profile's credential store.
pub fn save(path: &Path, json: &str) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        security_framework::passwords::set_generic_password(
            SERVICE,
            &account(path),
            json.as_bytes(),
        )
        .map_err(|_| io::Error::other("Keychain write failed"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let sealed = seal(json.as_bytes())?;
        let mut blob = MAGIC.to_vec();
        blob.extend(sealed);
        crate::store::write_atomic(path, &blob)
    }
}

/// Reading a session never changes the stored credentials.
pub fn load(path: &Path) -> Option<String> {
    #[cfg(target_os = "macos")]
    let bytes =
        security_framework::passwords::get_generic_password(SERVICE, &account(path)).ok()?;
    #[cfg(not(target_os = "macos"))]
    let bytes = {
        let blob = std::fs::read(path).ok()?;
        unseal(blob.strip_prefix(MAGIC)?).ok()?
    };
    String::from_utf8(bytes).ok()
}

pub fn delete(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = security_framework::passwords::delete_generic_password(SERVICE, &account(path));
    #[cfg(not(target_os = "macos"))]
    let _ = std::fs::remove_file(path);
}

// -- file-blob sealer (non-macOS) ------------------------------------------

#[cfg(target_os = "windows")]
fn seal(plain: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(plain, true)
}

#[cfg(target_os = "windows")]
fn unseal(blob: &[u8]) -> io::Result<Vec<u8>> {
    dpapi(blob, false)
}

/// Use user-scoped DPAPI without displaying prompts in background jobs.
#[cfg(target_os = "windows")]
fn dpapi(input: &[u8], protect: bool) -> io::Result<Vec<u8>> {
    #[repr(C)]
    struct DataBlob {
        cb: u32,
        pb: *mut u8,
    }
    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            descr: *const u16,
            entropy: *const DataBlob,
            reserved: *const u8,
            prompt: *const u8,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
        fn CryptUnprotectData(
            data_in: *const DataBlob,
            descr: *mut *mut u16,
            entropy: *const DataBlob,
            reserved: *const u8,
            prompt: *const u8,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut u8) -> *mut u8;
    }
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    let in_blob = DataBlob {
        cb: input.len() as u32,
        pb: input.as_ptr() as *mut u8,
    };
    let mut out_blob = DataBlob {
        cb: 0,
        pb: std::ptr::null_mut(),
    };
    // SAFETY: `in_blob` borrows `input` for the call, `out_blob` is an
    // out-param the OS fills; the answer is copied out before `LocalFree`
    // releases the OS buffer, and every call is checked.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        } else {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let out = std::slice::from_raw_parts(out_blob.pb, out_blob.cb as usize).to_vec();
        LocalFree(out_blob.pb);
        Ok(out)
    }
}

/// Platforms without a system vault provide obfuscation only.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn seal(plain: &[u8]) -> io::Result<Vec<u8>> {
    Ok(obfuscate(plain))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn unseal(blob: &[u8]) -> io::Result<Vec<u8>> {
    Ok(obfuscate(blob))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn obfuscate(bytes: &[u8]) -> Vec<u8> {
    const OBFUSCATE_KEY: u8 = 0x5A;
    bytes.iter().map(|b| b ^ OBFUSCATE_KEY).collect()
}

// -- keychain vault (macOS) ------------------------------------------------

/// The Keychain service name: the app's bundle identity (`protocol.rs`).
#[cfg(target_os = "macos")]
const SERVICE: &str = "rs.bangumi.desktop";

/// One vault item per data root (`token-<fnv64 of the token path>`), so the
/// demo profile and any second root never share a token.
#[cfg(target_os = "macos")]
fn account(path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("token-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_round_trip_through_the_vault_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token.data");
        for data in ["session one", "session two"] {
            save(&path, data).unwrap();
            assert_eq!(load(&path).as_deref(), Some(data));
        }
        delete(&path);
        assert!(load(&path).is_none());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn invalid_headers_are_rejected_without_modifying_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token.data");
        std::fs::write(&path, b"invalid").unwrap();
        assert!(load(&path).is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"invalid");
    }
}
