//! Embeds the packer icon in the Windows executable. Other systems get nothing.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    embed_windows_icon(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/icons/dvd-packer.ico"
    ));
}

/// Writes the icon into the executable's resources.
#[cfg(windows)]
fn embed_windows_icon(icon: &str) {
    println!("cargo:rerun-if-changed={icon}");
    winresource::WindowsResource::new()
        .set_icon(icon)
        .compile()
        .expect("cannot embed the application icon");
}
