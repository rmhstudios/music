//! On Windows, give rmhusic.exe an icon, version details and a manifest.
//!
//! Unsigned programs without these look more like malware to antivirus
//! heuristics, and Explorer shows them with a blank icon and no details.
//! The icon is the same record the tray draws (`tray.rs`), drawn here so
//! there's still no image file to ship.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/rmhusic.manifest");
    // The target's OS, not the host's: this also runs when cross-compiling.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let out = Path::new(&out);
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");

    let ico = out.join("rmhusic.ico");
    std::fs::write(&ico, icon_file(&[16, 24, 32, 48, 64, 128, 256])).expect("writing the icon");

    let manifest = Path::new(&manifest_dir)
        .join("windows")
        .join("rmhusic.manifest");
    let rc = out.join("rmhusic.rc");
    std::fs::write(&rc, resource_script(&ico, &manifest)).expect("writing the resource script");
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .expect("compiling Windows resources");
}

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

/// The resource script: icon, manifest and version details.
fn resource_script(ico: &Path, manifest: &Path) -> String {
    let (major, minor, patch) = (
        env("CARGO_PKG_VERSION_MAJOR"),
        env("CARGO_PKG_VERSION_MINOR"),
        env("CARGO_PKG_VERSION_PATCH"),
    );
    let version = env("CARGO_PKG_VERSION");
    // Resource scripts use C string syntax; forward slashes keep paths simple.
    let path = |p: &Path| p.display().to_string().replace('\\', "/");
    format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"
1 24 "{manifest}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "rmhstudios"
      VALUE "FileDescription", "rMhusic"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "rmhusic"
      VALUE "LegalCopyright", "Copyright (c) 2026 rmhstudios. MIT License."
      VALUE "OriginalFilename", "rmhusic.exe"
      VALUE "ProductName", "rMhusic"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = path(ico),
        manifest = path(manifest),
    )
}

/// The record mark at size `n`: straight BGRA rows, top to bottom.
fn record(n: u32) -> Vec<u8> {
    let (r, g, b) = (0xFFu8, 0x5Cu8, 0x66u8);
    let s = n as f32 / 32.0; // tray.rs draws it at 32 px
    let c = (n as f32 - 1.0) / 2.0;
    let mut px = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let outer = (c - s - d + 0.5).clamp(0.0, 1.0);
            let inner = (d - 3.0 * s + 0.5).clamp(0.0, 1.0);
            let a = (outer * inner * 255.0) as u8;
            px.extend_from_slice(&[b, g, r, a]);
        }
    }
    px
}

/// An .ico holding a 32-bit image at each size.
fn icon_file(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&n| icon_image(n)).collect();
    let mut f = Vec::new();
    f.extend_from_slice(&0u16.to_le_bytes()); // reserved
    f.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    f.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&n, img) in sizes.iter().zip(&images) {
        let dim = if n >= 256 { 0 } else { n as u8 }; // 0 means 256
        f.extend_from_slice(&[dim, dim, 0, 0]);
        f.extend_from_slice(&1u16.to_le_bytes()); // planes
        f.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        f.extend_from_slice(&(img.len() as u32).to_le_bytes());
        f.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        f.extend_from_slice(&img);
    }
    f
}

/// One icon image: a BMP info header, then the pixels bottom-up, then an
/// all-clear AND mask (the alpha channel does the masking).
fn icon_image(n: u32) -> Vec<u8> {
    let px = record(n);
    let mask_row = n.div_ceil(32) * 4;
    let mut img = Vec::new();
    img.extend_from_slice(&40u32.to_le_bytes()); // header size
    img.extend_from_slice(&(n as i32).to_le_bytes());
    img.extend_from_slice(&(2 * n as i32).to_le_bytes()); // colour + mask
    img.extend_from_slice(&1u16.to_le_bytes());
    img.extend_from_slice(&32u16.to_le_bytes());
    img.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    img.extend_from_slice(&(n * n * 4 + mask_row * n).to_le_bytes());
    img.extend_from_slice(&[0; 16]); // resolution, palette: unused
    let row = (n * 4) as usize;
    for y in (0..n as usize).rev() {
        img.extend_from_slice(&px[y * row..(y + 1) * row]);
    }
    img.extend(std::iter::repeat_n(0u8, (mask_row * n) as usize));
    img
}
