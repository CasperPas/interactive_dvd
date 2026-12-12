//! Drawing one frame: video, button overlay, the title bar and the
//! floating controller, with their fade.

use std::time::Instant;

use dvd_ui_theme::{colour, motion};
use eframe::egui::{self, Id, Popup, Rect};

use crate::app::{PlayerApp, file_name};
use crate::gl_context;
use crate::overlay::button_overlay;
use crate::overlay::video_rect::{VideoRect, display_aspect};
use crate::plog;
use crate::session::Session;
use crate::ui::osc_fade::{FadeChange, Holds};
use crate::ui::osc_pill::{self, OscModel};
use crate::ui::seek_bar::SeekBarModel;
use crate::ui::track_menus::TrackMenus;
use crate::ui::window_chrome::{self, ChromeModel, TITLEBAR_HEIGHT};

impl PlayerApp {
    /// Draws the frame in order: mpv video, button overlay, title bar, pill.
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let now = Instant::now();
        self.last_area = Some(area);
        self.targets.clear();
        let (maximized, fullscreen) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.maximized.unwrap_or(false),
                v.fullscreen.unwrap_or(self.fullscreen),
            )
        });
        (self.maximized, self.fullscreen) = (maximized, fullscreen);

        ui.painter().rect_filled(area, 0.0, colour::VIDEO_BACKDROP);
        ui.painter().add(gl_context::video_paint_callback(area));
        let video = self.session.as_ref().and_then(|s| video_rect(s, area));
        if let (Some(session), Some(video)) = (&self.session, &video)
            && let Some(view) = session.overlay_view()
        {
            let layers = button_overlay::layers(&view);
            button_overlay::paint(ui.painter(), &mut self.textures, video, &layers);
        }

        let mut model = self.osc_model();
        let pill = osc_pill::pill_rect(area, &model);
        let mut commands = self.handle_input(ui, area, video, pill, now);

        // Fade: activity was noted by the input handling above.
        let over_controls = ctx.pointer_hover_pos().is_some_and(|p| {
            pill.contains(p) || (p.y < area.top() + TITLEBAR_HEIGHT && area.contains(p))
        });
        let holds = Holds {
            pointer_over_controls: self.fade.visible() && over_controls,
            menu_open: Popup::is_any_open(&ctx),
            no_file: self.session.is_none(),
        };
        match self.fade.update(now, holds) {
            Some(FadeChange::Shown) => plog!("osc", "shown"),
            Some(FadeChange::Hidden(idle)) => {
                plog!(
                    "osc",
                    "hidden after {:.2} s without input",
                    idle.as_secs_f64()
                )
            }
            None => {}
        }
        if let Some(deadline) = self.fade.next_deadline(holds) {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
        let shown = self.fade.visible() && self.hud_visible;
        model.opacity = ctx.animate_bool_with_time(Id::unique("osc_fade"), shown, motion::FADE);

        let chrome = ChromeModel {
            title: self
                .session
                .as_ref()
                .map_or_else(|| "InterDVD Player".to_owned(), |s| file_name(&s.path)),
            opacity: model.opacity,
            maximized,
            fullscreen,
        };
        window_chrome::show(
            ui,
            area,
            self.chrome,
            &chrome,
            &mut self.targets,
            &mut commands,
        );
        commands.extend(osc_pill::show(
            &ctx,
            area,
            &model,
            &self.backdrop,
            &mut self.targets,
        ));
        for command in commands {
            plog!("ui", "{command:?}");
            self.command(&ctx, command);
        }
    }

    /// What the controls show for the open file.
    fn osc_model(&self) -> OscModel {
        let audio = self.settings.live;
        let base = OscModel {
            volume: audio.volume,
            muted: audio.muted,
            fullscreen: self.fullscreen,
            ..OscModel::default()
        };
        let Some(s) = &self.session else {
            return base;
        };
        let (interactive, seek, seek_scope) = match s.runtime() {
            Some(rt) => {
                let (position, length) = rt.pgc_position().unwrap_or((0.0, 0.0));
                let seek = SeekBarModel {
                    position,
                    length,
                    enabled: rt.seek_allowed(),
                    chapters: rt.chapter_marks(),
                };
                (true, seek, Some(rt.seek_scope()))
            }
            None => {
                let length = s.duration.unwrap_or(0.0);
                let seek = SeekBarModel {
                    position: s.time_pos.unwrap_or(0.0),
                    length,
                    enabled: length > 0.0,
                    chapters: s.chapters.iter().copied().filter(|&c| c > 0.0).collect(),
                };
                (false, seek, None)
            }
        };
        OscModel {
            has_file: true,
            interactive,
            paused: s.paused,
            seek,
            seek_scope,
            menus: TrackMenus::for_session(s),
            notice: s.notice.clone(),
            ..base
        }
    }
}

/// Where mpv draws the video of `session` inside `area`.
pub(crate) fn video_rect(session: &Session, area: Rect) -> Option<VideoRect> {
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
