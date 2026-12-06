//! Drawing one frame (video, button overlay, HUD) and turning window
//! input (keys, pointer, dropped files) into player commands.

use eframe::egui::{self, Rect, Sense};

use crate::app::PlayerApp;
use crate::gl_context;
use crate::input::pointer::{on_click, on_hover};
use crate::input::{KeyContext, command_for_key};
use crate::overlay::button_overlay;
use crate::overlay::video_rect::{VideoRect, display_aspect};
use crate::session::Session;
use crate::ui::minimal_hud::{self, HudModel};

impl PlayerApp {
    /// Draws the frame in order: mpv video, button overlay, HUD.
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        self.last_area = Some(area);
        ui.painter().rect_filled(area, 0.0, egui::Color32::BLACK);
        ui.painter().add(gl_context::video_paint_callback(area));

        let video = self.session.as_ref().and_then(|s| video_rect(s, area));
        if let (Some(session), Some(video)) = (&self.session, &video)
            && let Some(view) = session.overlay_view()
        {
            let layers = button_overlay::layers(&view);
            button_overlay::paint(ui.painter(), &mut self.textures, video, &layers);
        }

        let dropped: Vec<std::path::PathBuf> = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.into_iter().next() {
            self.open(&ctx, &path);
        }
        self.handle_keys(ui);
        self.handle_pointer(ui, area, video);

        if self.hud_visible {
            let model = self.hud_model();
            for command in minimal_hud::show(ui, &model) {
                self.command(&ctx, command);
            }
        }
    }

    fn handle_keys(&mut self, ui: &egui::Ui) {
        let keys: Vec<egui::Key> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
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
        for key in keys {
            if let Some(command) = command_for_key(key, ctx) {
                self.command(ui.ctx(), command);
            }
        }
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

    fn hud_model(&self) -> HudModel {
        let Some(s) = &self.session else {
            return HudModel {
                title: "Press O or drop a file to open it.".to_owned(),
                ..HudModel::default()
            };
        };
        let title = format!(
            "{} ({:.0} ms detection)",
            s.path.display(),
            s.detection_time.as_secs_f64() * 1000.0
        );
        match s.runtime() {
            Some(rt) => {
                let st = rt.status();
                let still = st.still.map_or(String::new(), |t| format!(" still {t}"));
                let cell_time = st.cell_time.map_or("-".to_owned(), |t| format!("{t:.3}"));
                HudModel {
                    title,
                    paused: s.paused,
                    position: st.pgc_position,
                    seekable: rt.overlay().set.is_none() && st.still.is_none(),
                    status: Some(format!(
                        "{} t={cell_time}{still}{}",
                        st.location,
                        if st.stopped { " stopped" } else { "" }
                    )),
                    notice: s.notice.clone(),
                }
            }
            None => HudModel {
                title,
                paused: s.paused,
                position: s.time_pos.zip(s.duration),
                seekable: true,
                status: None,
                notice: s.notice.clone(),
            },
        }
    }
}

/// Where mpv draws the video of `session` inside `area`.
fn video_rect(session: &Session, area: Rect) -> Option<VideoRect> {
    let manifest_video = session.runtime().and_then(|rt| rt.manifest().video.clone());
    let storage = manifest_video.as_ref().map_or([720, 480], |v| v.storage);
    let (w, h) = session.display_size;
    let aspect = display_aspect(
        w.zip(h),
        manifest_video.as_ref().map(|v| v.dar.as_str()),
        storage,
    );
    VideoRect::fit(
        [area.min.x, area.min.y, area.width(), area.height()],
        aspect,
        storage,
    )
}
