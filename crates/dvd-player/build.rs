//! Embeds the player icon in the Windows executable. Other systems get nothing.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Built on Windows for Windows: cross-checks of other targets get no resource.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_icon(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packaging/icons/dvd-player.ico"
        ));
    }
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
