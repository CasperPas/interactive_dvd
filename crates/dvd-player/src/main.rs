//! `dvd-player`: plays interactive DVD Matroska files with their menus and
//! any other media file plainly. See `dvd-player --help`.
//!
//! Release builds on Windows are window applications (no console opens on
//! double click); the log still reaches stderr when it is redirected, and a
//! start-up error is also shown in a message box on every platform, since a
//! program started from Finder or a double click has no terminal to show it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{Context, anyhow};
use clap::Parser;
use dvd_mpv_sys::MpvLibrary;
use dvd_player::app::PlayerApp;
use dvd_player::cli_options::CliOptions;
use dvd_player::mpv::libmpv_locator;
use dvd_player::open_requests::OpenRequests;
use dvd_player::script::load_scripts;
use dvd_player::ui::window_chrome::ChromeStyle;
use dvd_player::{player_log, plog};
use eframe::egui;
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    let result = run();
    if let Err(e) = &result
        && !cfg!(debug_assertions)
    {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("InterDVD Player")
            .set_description(format!("{e:#}"))
            .show();
    }
    result
}

fn run() -> anyhow::Result<()> {
    player_log::init();
    let cli = CliOptions::try_parse().unwrap_or_else(|e| {
        // Windows release builds have no console, so help and usage text
        // go to a dialog there; elsewhere it prints to the terminal.
        if cfg!(windows) && !cfg!(debug_assertions) {
            rfd::MessageDialog::new()
                .set_title("InterDVD Player")
                .set_description(e.to_string())
                .show();
        }
        e.exit()
    });
    let scripts = load_scripts(&cli.scripts).map_err(|e| anyhow!(e))?;
    for dir in [&cli.trace, &cli.capture_dir].into_iter().flatten() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let lib_path = libmpv_locator::locate(cli.libmpv.as_deref()).map_err(|tried| {
        let list: Vec<String> = tried.iter().map(|p| p.display().to_string()).collect();
        anyhow!(
            "libmpv ({}) not found; tried: {}. Put it next to the program, {} or pass --libmpv.",
            libmpv_locator::LIBMPV_FILE,
            list.join(", "),
            libmpv_locator::BUILD_HINT
        )
    })?;
    let lib = MpvLibrary::load(&lib_path)?;
    let (major, minor) = lib.api_version();
    plog!(
        "libmpv",
        "loaded {} (client API {major}.{minor})",
        lib_path.display()
    );

    let chrome = ChromeStyle::for_platform(cli.native_frame);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: chrome.viewport(
            egui::ViewportBuilder::default()
                .with_title("InterDVD Player")
                .with_inner_size([960.0, 600.0])
                .with_min_inner_size([480.0, 300.0])
                .with_drag_and_drop(true)
                .with_app_id("dvd-player")
                .with_icon(window_icon()),
        ),
        ..Default::default()
    };
    let open_requests = OpenRequests::default();
    let create = {
        let open_requests = open_requests.clone();
        Box::new(move |cc: &eframe::CreationContext<'_>| {
            Ok(
                Box::new(PlayerApp::new(cc, lib, cli, scripts, open_requests)?)
                    as Box<dyn eframe::App>,
            )
        })
    };
    run_window(options, open_requests, create)
}

/// The window and taskbar icon. On macOS an empty icon: eframe would replace the
/// app bundle's icon in the Dock with its own default, so the bundle's icon stays.
fn window_icon() -> Arc<egui::IconData> {
    if cfg!(target_os = "macos") {
        return Arc::new(egui::IconData::default());
    }
    Arc::new(
        eframe::icon_data::from_png_bytes(include_bytes!(
            "../../../packaging/icons/dvd-player.png"
        ))
        .expect("the packaged player icon is a PNG"),
    )
}

/// Runs the window on Windows and Linux: eframe's own event loop.
#[cfg(not(target_os = "macos"))]
fn run_window(
    options: eframe::NativeOptions,
    _open_requests: OpenRequests,
    create: eframe::AppCreator<'_>,
) -> anyhow::Result<()> {
    eframe::run_native("InterDVD Player", options, create).map_err(|e| anyhow!("window: {e}"))
}

/// Runs the window on macOS. The event loop is built here instead of inside
/// `eframe::run_native`, so the open-document hook can be added to winit's
/// application delegate (created with the loop) before the loop starts.
///
/// `eframe::create_native` keeps a failure from the app creator inside the
/// app and `run_app` then returns `Ok`, so the error is kept here and
/// returned after the loop ends. `main` shows it in a dialog.
#[cfg(target_os = "macos")]
fn run_window(
    options: eframe::NativeOptions,
    open_requests: OpenRequests,
    create: eframe::AppCreator<'_>,
) -> anyhow::Result<()> {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    let event_loop = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event()
        .build()
        .map_err(|e| anyhow!("window: {e}"))?;
    let reached = Rc::new(Cell::new(false));
    let creation_error: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let create_side = create;
    let (reached_side, error_side) = (reached.clone(), creation_error.clone());
    let create: eframe::AppCreator<'_> = Box::new(move |cc: &eframe::CreationContext<'_>| {
        reached_side.set(true);
        create_side(cc).inspect_err(|e| {
            *error_side.borrow_mut() = Some(error_chain_text(e.as_ref()));
        })
    });
    let mut app = eframe::create_native("InterDVD Player", options, create, &event_loop);
    let hook_side = open_requests.clone();
    if let Err(e) = dvd_mpv_sys::macos_open_urls::install(Box::new(move |paths| {
        hook_side.push(paths);
    })) {
        plog!("open", "files from Finder cannot be opened here: {e}");
    }
    event_loop
        .run_app(&mut app)
        .map_err(|e| anyhow!("window: {e}"))?;
    if let Some(text) = creation_error.borrow_mut().take() {
        return Err(anyhow!(text));
    }
    if !reached.get() {
        return Err(anyhow!("the window could not be created"));
    }
    Ok(())
}

/// The message of an error and of its causes, joined with `: `. The error
/// from the app creator is boxed, which keeps the causes reachable only
/// through `source`.
#[cfg(target_os = "macos")]
fn error_chain_text(error: &(dyn std::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(next) = cause {
        text.push_str(": ");
        text.push_str(&next.to_string());
        cause = next.source();
    }
    text
}
