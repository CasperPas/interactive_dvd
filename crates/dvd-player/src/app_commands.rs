//! Commands from keys, the on-screen controls, gestures and scripts: the
//! window, volume and file ones are handled here, the rest by the session.

use std::sync::atomic::Ordering;
use std::time::Instant;

use eframe::egui::{self, ViewportCommand};

use crate::app::PlayerApp;
use crate::input::PlayerCommand;
use crate::script::ScriptOutput;
use crate::{frame_capture, plog};

/// Video files the Open dialog lists first.
const VIDEO_EXTENSIONS: [&str; 9] = [
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "mpg", "vob",
];

impl PlayerApp {
    /// Runs a command from a key, the controls, a gesture or a script.
    pub(crate) fn command(&mut self, ctx: &egui::Context, command: PlayerCommand) {
        use PlayerCommand as C;
        match command {
            C::Open => {
                let picked = rfd::FileDialog::new()
                    .add_filter("Video", &VIDEO_EXTENSIONS)
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(path) = picked {
                    self.open(ctx, &path);
                }
            }
            C::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.fullscreen));
            }
            C::ToggleHud => self.hud_visible = !self.hud_visible,
            C::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            C::ToggleMaximize => ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized)),
            C::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            C::SetVolume(v) => self.mpv.set_volume(v),
            C::VolumeBy(d) => self.mpv.set_volume(self.settings.live.volume + d),
            C::ToggleMute => {
                // An explicit mute toggle is remembered even after `--mute`.
                self.mute_from_cli = false;
                self.mpv.set_mute(!self.settings.live.muted);
            }
            C::CycleSeekScope => {
                let next = self.settings.current.seek_scope.toggled();
                self.settings.set_seek_scope(next);
                self.session_options.seek_scope = next;
                if let Some(rt) = self.session.as_mut().and_then(|s| s.runtime_mut()) {
                    rt.set_seek_scope(next);
                }
                plog!("seek", "scope {next:?} (remembered)");
            }
            other => {
                if let Some(s) = &mut self.session {
                    s.command(other, &self.mpv);
                }
            }
        }
    }

    pub(crate) fn apply_script_output(&mut self, ctx: &egui::Context, output: ScriptOutput) {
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
            ScriptOutput::Input(input, done) => {
                plog!("script", "input {input:?}");
                self.injector.push(input, done);
                ctx.request_repaint();
            }
            ScriptOutput::MeasureFrames(duration, done) => {
                plog!("frames", "measuring for {} ms", duration.as_millis());
                self.gpu_times.clear();
                self.frames.start(Instant::now(), duration, done);
                ctx.request_repaint();
            }
            ScriptOutput::Backdrop(mode) => self.backdrop.set_mode(mode),
            ScriptOutput::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }
}
