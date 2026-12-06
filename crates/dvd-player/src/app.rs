//! The player window (eframe app): mpv event pump, timers, scripted input
//! and command dispatch. Drawing and input mapping are in `app_view.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use dvd_mpv_sys::MpvLibrary;
use eframe::egui::{self, Rect, ViewportCommand};

use crate::cli_options::CliOptions;
use crate::input::PlayerCommand;
use crate::mpv::MpvPlayer;
use crate::mpv::mpv_events::{drain, observe_properties};
use crate::overlay::overlay_textures::OverlayTextures;
use crate::script::{Script, ScriptOutput, ScriptRunner};
use crate::session::{Session, SessionOptions};
use crate::{frame_capture, gl_context, plog};

/// Most mpv events handled per frame.
const EVENTS_PER_FRAME: usize = 4096;

/// The player application.
pub struct PlayerApp {
    pub(crate) mpv: MpvPlayer,
    pub(crate) session: Option<Session>,
    session_options: SessionOptions,
    pub(crate) textures: OverlayTextures,
    script: Option<ScriptRunner>,
    exit_after_script: bool,
    pub(crate) hud_visible: bool,
    fullscreen: bool,
    display: (Option<i64>, Option<i64>),
    /// Window area of the last frame, for scripted pointer input.
    pub(crate) last_area: Option<Rect>,
}

impl std::fmt::Debug for PlayerApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerApp")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl PlayerApp {
    /// Creates mpv, its renderer on eframe's GL context, and opens the file.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        lib: Arc<MpvLibrary>,
        cli: CliOptions,
        scripts: Vec<Script>,
    ) -> anyhow::Result<Self> {
        let repaint = cc.egui_ctx.clone();
        let mpv = MpvPlayer::new(lib, cli.mute, move || repaint.request_repaint())?;
        observe_properties(mpv.core())?;
        let resolver = cc
            .get_proc_address
            .clone()
            .context("eframe provided no OpenGL function resolver (glow backend required)")?;
        gl_context::install_renderer(&mpv, resolver, cc.egui_ctx.clone())?;
        let capture_dir = cli
            .capture_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        let session_options = SessionOptions {
            plain: cli.plain,
            seed: cli.seed,
            cell_end_dir: cli.capture_cell_ends.then(|| capture_dir.clone()),
        };
        let script = (!scripts.is_empty())
            .then(|| ScriptRunner::new(scripts, cli.trace.clone(), capture_dir));
        let mut app = Self {
            mpv,
            session: None,
            session_options,
            textures: OverlayTextures::default(),
            script,
            exit_after_script: cli.exit_after_script,
            hud_visible: !cli.no_hud,
            fullscreen: false,
            display: (None, None),
            last_area: None,
        };
        if let Some(file) = &cli.file {
            app.open(&cc.egui_ctx, file);
        }
        Ok(app)
    }

    pub(crate) fn open(&mut self, ctx: &egui::Context, path: &Path) {
        let session = Session::open(path, &self.mpv, &self.session_options);
        self.textures.set_images(Arc::clone(&session.images));
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{name} - InterDVD Player")));
        self.session = Some(session);
    }

    /// Runs a command from a key, the HUD or a script.
    pub(crate) fn command(&mut self, ctx: &egui::Context, command: PlayerCommand) {
        match command {
            PlayerCommand::Open => {
                let picked = rfd::FileDialog::new()
                    .add_filter(
                        "Video",
                        &[
                            "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "mpg", "vob",
                        ],
                    )
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(path) = picked {
                    self.open(ctx, &path);
                }
            }
            PlayerCommand::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
            }
            PlayerCommand::ToggleHud => self.hud_visible = !self.hud_visible,
            PlayerCommand::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            other => {
                if let Some(s) = &mut self.session {
                    s.command(other, &self.mpv);
                }
            }
        }
    }

    fn apply_script_output(&mut self, ctx: &egui::Context, output: ScriptOutput) {
        match output {
            ScriptOutput::Command(c) => self.command(ctx, c),
            ScriptOutput::Pointer { x, y, click } => self.scripted_pointer(x, y, click),
            ScriptOutput::Capture(path, flag) => {
                let repaint = ctx.clone();
                ctx.request_screenshot(move |image| {
                    match frame_capture::write_png(&path, &image) {
                        Ok(()) => plog!("capture", "{}", path.display()),
                        Err(e) => plog!("capture", "failed: {e}"),
                    }
                    flag.store(true, Ordering::Release);
                    repaint.request_repaint();
                });
                ctx.request_repaint();
            }
            ScriptOutput::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }
}

impl eframe::App for PlayerApp {
    /// mpv events, timers and scripts; runs even while the window is hidden.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let events = drain(self.mpv.core(), &mut self.display, EVENTS_PER_FRAME);
        let now = Instant::now();
        let mut next = None;
        if let Some(session) = &mut self.session {
            for event in &events {
                session.on_player_event(event, &self.mpv);
            }
            next = session.tick(now, &self.mpv);
        }
        let mut outputs = Vec::new();
        if let (Some(script), Some(session)) = (&mut self.script, &mut self.session) {
            outputs = script.tick(session, &self.mpv, now);
            if !script.finished() {
                next = Some(next.map_or(now + Duration::from_millis(20), |n: Instant| {
                    n.min(now + Duration::from_millis(20))
                }));
            } else if self.exit_after_script {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        for output in outputs {
            self.apply_script_output(ctx, output);
        }
        if let Some(n) = next {
            ctx.request_repaint_after(n.saturating_duration_since(now));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        gl_context::release_renderer();
    }
}
