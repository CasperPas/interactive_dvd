//! The player window (eframe app): mpv event pump, timers, scripted input
//! and the frame loop. Commands are in `app_commands.rs`, drawing in
//! `app_view.rs`, window input in `app_input.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context as _;
use dvd_mpv_sys::MpvLibrary;
use eframe::egui::{self, Rect, ViewportCommand};

use crate::cli_options::CliOptions;
use crate::frame_stats::FrameStats;
use crate::mpv::mpv_events::{PlayerEvent, drain, observe_properties};
use crate::mpv::{AudioStart, MpvPlayer};
use crate::open_requests::OpenRequests;
use crate::overlay::overlay_textures::OverlayTextures;
use crate::player_settings::SettingsStore;
use crate::script::{InputInjector, Script, ScriptRunner};
use crate::session::{Session, SessionOptions};
use crate::ui::backdrop_blur::{self, Backdrop};
use crate::ui::control_targets::ControlTargets;
use crate::ui::gestures::Gestures;
use crate::ui::osc_fade::OscFade;
use crate::ui::window_chrome::ChromeStyle;
use crate::{gl_context, plog};

/// Most mpv events handled per frame.
const EVENTS_PER_FRAME: usize = 4096;

/// The player application.
pub struct PlayerApp {
    pub(crate) mpv: MpvPlayer,
    pub(crate) session: Option<Session>,
    pub(crate) session_options: SessionOptions,
    pub(crate) textures: OverlayTextures,
    pub(crate) script: Option<ScriptRunner>,
    pub(crate) exit_after_script: bool,
    /// The controls may show at all (H toggles; `--no-hud`).
    pub(crate) hud_visible: bool,
    pub(crate) fullscreen: bool,
    pub(crate) maximized: bool,
    display: (Option<i64>, Option<i64>),
    /// Window area of the last frame, for scripted input.
    pub(crate) last_area: Option<Rect>,
    pub(crate) chrome: ChromeStyle,
    pub(crate) fade: OscFade,
    pub(crate) gestures: Gestures,
    pub(crate) backdrop: Backdrop,
    pub(crate) targets: ControlTargets,
    pub(crate) injector: InputInjector,
    pub(crate) settings: SettingsStore,
    /// `--mute` mutes this run only; the remembered mute is kept.
    pub(crate) mute_from_cli: bool,
    pub(crate) frames: FrameStats,
    pub(crate) gpu_times: Vec<Duration>,
    /// Files the OS asked to open; the last one is taken on the next frame.
    pub(crate) open_requests: OpenRequests,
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
        open_requests: OpenRequests,
    ) -> anyhow::Result<Self> {
        dvd_ui_theme::apply(&cc.egui_ctx);
        open_requests.attach(&cc.egui_ctx);
        let settings = SettingsStore::open();
        let audio = AudioStart {
            volume: settings.current.volume,
            muted: cli.mute || settings.current.muted,
        };
        plog!(
            "settings",
            "volume {:.0}, muted {}",
            audio.volume,
            audio.muted
        );
        let repaint = cc.egui_ctx.clone();
        let mpv = MpvPlayer::new(lib, audio, move || repaint.request_repaint())?;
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
        let seek_scope = cli.seek_scope.unwrap_or(settings.current.seek_scope);
        let session_options = SessionOptions {
            plain: cli.plain,
            seed: cli.seed,
            cell_end_dir: cli.capture_cell_ends.then(|| capture_dir.clone()),
            seek_scope,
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
            maximized: false,
            display: (None, None),
            last_area: None,
            chrome: ChromeStyle::for_platform(cli.native_frame),
            fade: OscFade::new(Instant::now()),
            gestures: Gestures::default(),
            backdrop: Backdrop::new(cli.backdrop),
            targets: ControlTargets::default(),
            injector: InputInjector::default(),
            settings,
            mute_from_cli: cli.mute,
            frames: FrameStats::default(),
            gpu_times: Vec::new(),
            open_requests,
        };
        if let Some(file) = &cli.file {
            app.open(&cc.egui_ctx, file);
        }
        Ok(app)
    }

    pub(crate) fn open(&mut self, ctx: &egui::Context, path: &Path) {
        let session = Session::open(path, &self.mpv, &self.session_options);
        self.textures.set_images(Arc::clone(&session.images));
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{} - InterDVD Player",
            file_name(path)
        )));
        self.session = Some(session);
    }

    /// mpv's volume and mute, as last reported.
    fn note_audio(&mut self, event: &PlayerEvent) {
        match event {
            PlayerEvent::Volume(v) => self.settings.update(Some(*v), None, false),
            PlayerEvent::Muted(m) => self.settings.update(None, Some(*m), !self.mute_from_cli),
            _ => {}
        }
    }
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl eframe::App for PlayerApp {
    /// mpv events, timers and scripts; runs even while the window is hidden.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.frames.frame_begin(now);
        if let Some(path) = self.open_requests.take_last() {
            plog!("open", "requested by the system: {}", path.display());
            self.dropped(ctx, path);
        }
        let events = drain(self.mpv.core(), &mut self.display, EVENTS_PER_FRAME);
        let mut next = None;
        for event in &events {
            self.note_audio(event);
        }
        if let Some(session) = &mut self.session {
            for event in &events {
                session.on_player_event(event, &self.mpv);
            }
            next = session.tick(now, &self.mpv);
        }
        self.settings.flush(now, false);
        if self.settings.dirty() {
            let soon = now + Duration::from_secs(1);
            next = Some(next.map_or(soon, |n: Instant| n.min(soon)));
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
        if self.injector.busy() || self.frames.measuring() {
            ctx.request_repaint();
        }
        if let Some(n) = next {
            ctx.request_repaint_after(n.saturating_duration_since(now));
        }
    }

    /// Scripted pointer, wheel and drop input enters here, as real input.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(area) = self.last_area {
            self.injector.inject(raw, area, &self.targets);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
        let gpu = self.backdrop.collect();
        if self.frames.measuring() {
            self.gpu_times.extend(gpu);
        }
        let blurring = self.backdrop.blurring();
        if let Some(report) = self
            .frames
            .frame_end(Instant::now(), &self.gpu_times, blurring)
        {
            plog!("frames", "{report}");
            self.gpu_times.clear();
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.settings.flush(Instant::now(), true);
        backdrop_blur::release(gl);
        gl_context::release_renderer();
    }
}
