use std::{env, fs, path::PathBuf};

#[path = "src/assets/logos.rs"]
mod logos;
use logos::LOGOS;

/// Embed the transparent PNGs without re-encoding. An ICO dimension of zero means 256 px.
fn windows_icon() -> Vec<u8> {
    let mut icon = vec![0, 0, 1, 0];
    icon.extend((LOGOS.len() as u16).to_le_bytes());
    let mut images = Vec::new();
    let directory_size = 6 + LOGOS.len() * 16;
    for &(size, _, png) in LOGOS {
        assert!(
            png.len() >= 26
                && png.starts_with(b"\x89PNG\r\n\x1a\n")
                && png[16..20] == size.to_be_bytes()
                && png[20..24] == size.to_be_bytes()
                && png[24..26] == [8, 6],
            "expected a {size} px RGBA icon"
        );
        icon.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        icon.extend((png.len() as u32).to_le_bytes());
        icon.extend(((directory_size + images.len()) as u32).to_le_bytes());
        images.extend_from_slice(png);
    }
    icon.extend(images);
    icon
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/assets/logos.rs");
    println!("cargo:rerun-if-changed=../resources/icons");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo build directory"));
    let icon = out.join("bangumi.ico");
    fs::write(&icon, windows_icon()).expect("write Windows icon");
    // Match Argus build-support/app-resource.rs. GPUI loads resource 1
    // at both the system small icon size and the window class icon size.
    let rc = out.join("bangumi.rc");
    let path = icon.to_string_lossy().replace('\\', "\\\\");
    fs::write(
        &rc,
        format!("#pragma code_page(65001)\n1 ICON \"{path}\"\n"),
    )
    .expect("write Windows resource script");
    embed_resource::compile_for(rc, ["bangumi"], embed_resource::NONE)
        .manifest_required()
        .expect("compile Windows application icon");
}
