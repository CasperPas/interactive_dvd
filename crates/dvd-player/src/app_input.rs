//! Window input of one frame: dropped files, keys, the pointer over menu
//! buttons, scroll gestures, and the activity that wakes the controls.

use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Event, MouseWheelUnit, Popup, Rect, Sense};

use crate::app::PlayerApp;
use crate::app_view::video_rect;
use crate::input::pointer::{on_click, on_hover};
use crate::input::{KeyContext, PlayerCommand, command_for_key};
use crate::overlay::video_rect::VideoRect;
use crate::plog;
use crate::session::Session;
use crate::ui::gestures::{POINTS_PER_LINE, SCRUB_INTERVAL, Scroll};

/// Dropped files with these extensions are added as subtitles of the open file.
const SUBTITLE_EXTENSIONS: [&str; 7] = ["srt", "ass", "ssa", "vtt", "sub", "idx", "sup"];

impl PlayerApp {
    /// Handles this frame's input; returns the commands it produced.
    pub(crate) fn handle_input(
        &mut self,
        ui: &mut egui::Ui,
        area: Rect,
        video: Option<VideoRect>,
        pill: Rect,
        now: Instant,
    ) -> Vec<PlayerCommand> {
        let ctx = ui.ctx().clone();
        let mut commands = Vec::new();
        let (active, dropped, wheel) = ctx.input(|i| {
            let active = i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::PointerMoved(_)
                        | Event::PointerButton { .. }
                        | Event::MouseWheel { .. }
                        | Event::Key { .. }
                )
            });
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            let wheel: Vec<Scroll> = i
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                        ..
                    } => {
                        let per_line = match unit {
                            MouseWheelUnit::Point => POINTS_PER_LINE,
                            MouseWheelUnit::Line => 1.0,
                            MouseWheelUnit::Page => 1.0 / 8.0,
                        };
                        Some(Scroll {
                            x: delta.x / per_line,
                            y: delta.y / per_line,
                            shift: modifiers.shift,
                        })
                    }
                    _ => None,
                })
                .collect();
            (active, dropped, wheel)
        });
        if active || !dropped.is_empty() {
            self.fade.activity(now);
        }
        for path in dropped {
            self.dropped(&ctx, path);
        }
        self.handle_keys(ui, &mut commands);
        self.handle_pointer(ui, area, video);

        // Scroll over the video (not over the controls or an open menu).
        let over_controls = ctx
            .pointer_hover_pos()
            .is_some_and(|p| pill.contains(p) && self.fade.visible());
        if !over_controls && !Popup::is_any_open(&ctx) {
            let scrub_allowed = self
                .session
                .as_ref()
                .and_then(Session::runtime)
                .is_none_or(|rt| !rt.menu_active());
            for s in wheel {
                let out = self.gestures.on_scroll(s, now, scrub_allowed);
                if out.scrub_refused {
                    plog!("gesture", "scrub refused: a menu is active");
                }
                commands.extend(out.commands);
            }
        }
        commands.extend(self.gestures.flush(now));
        if self.gestures.pending() {
            ctx.request_repaint_after(SCRUB_INTERVAL);
        }
        commands
    }

    /// A dropped subtitle file is added to the open file; anything else opens.
    /// Opens a dropped or otherwise requested file, or adds it as subtitles
    /// when a disc is already playing and the file is a subtitle.
    pub(crate) fn dropped(&mut self, ctx: &egui::Context, path: PathBuf) {
        let subtitle = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SUBTITLE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
        if subtitle && self.session.as_ref().is_some_and(|s| s.runtime().is_none()) {
            plog!("open", "subtitle {}", path.display());
            self.mpv.add_subtitle(&path);
        } else {
            self.open(ctx, &path);
        }
    }

    fn handle_keys(&mut self, ui: &egui::Ui, commands: &mut Vec<PlayerCommand>) {
        let keys: Vec<egui::Key> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    Event::Key {
                        key, pressed: true, ..
                    } => Some(*key),
                    _ => None,
                })
                .collect()
        });
        let rt = self.session.as_ref().and_then(Session::runtime);
        let ctx = KeyContext {
            interactive: rt.is_some(),
            buttons_shown: rt.is_some_and(|r| r.overlay().set.is_some()),
        };
        commands.extend(keys.into_iter().filter_map(|k| command_for_key(k, ctx)));
    }

    /// Hover selects, click activates the button under the pointer.
    fn handle_pointer(&mut self, ui: &mut egui::Ui, area: Rect, video: Option<VideoRect>) {
        let response = ui.interact(area, ui.scope_id().with("video"), Sense::click());
        let Some(pos) = response.hover_pos() else {
            return;
        };
        let clicked = response.clicked();
        if let Some(video) = video {
            self.pointer_at(video, pos.x, pos.y, clicked);
        }
    }

    fn pointer_at(&mut self, video: VideoRect, x: f32, y: f32, click: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        let Some(view) = session.overlay_view() else {
            return;
        };
        let action = if click {
            on_click(view.set, &video, x, y)
        } else {
            on_hover(view.set, view.selected, &video, x, y)
        };
        if let Some(action) = action {
            session.pointer(action, &self.mpv);
        }
    }

    /// Script pointer input at video storage pixel `(sx, sy)`: mapped to the
    /// window first, then handled like real pointer input.
    pub(crate) fn scripted_pointer(&mut self, sx: f32, sy: f32, click: bool) {
        let video = self
            .session
            .as_ref()
            .zip(self.last_area)
            .and_then(|(s, area)| video_rect(s, area));
        if let Some(video) = video {
            let (x, y) = video.to_window(sx, sy);
            self.pointer_at(video, x, y, click);
        }
    }
}
