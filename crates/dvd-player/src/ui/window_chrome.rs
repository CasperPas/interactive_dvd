//! The chromeless window: a title bar region over the video that fades with
//! the controls, caption buttons on Windows and Linux (macOS keeps its
//! native traffic lights over a transparent title bar), dragging by the
//! title bar (double click maximises) and resize borders. `--native-frame`
//! (or a platform where the borderless window misbehaves) falls back to the
//! system's own decorations.

use dvd_ui_theme::{colour, type_scale};
use eframe::egui::{
    self, Align2, Color32, FontId, Id, Rect, Sense, Ui, ViewportBuilder, ViewportCommand, pos2,
    vec2,
};

use super::control_targets::{ControlTargets, names};
use super::icons::{self, Icon};
use crate::input::PlayerCommand;

/// Height of the title bar region in points.
pub const TITLEBAR_HEIGHT: f32 = 32.0;
const CAPTION_WIDTH: f32 = 46.0;
/// Room left for the macOS traffic lights.
const TRAFFIC_LIGHTS: f32 = 78.0;

/// How the window frame is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeStyle {
    /// No system frame: own title bar, caption buttons and resize borders.
    Custom,
    /// macOS: native traffic lights over a transparent, full-size title bar.
    MacTransparent,
    /// The system frame (fallback); no own title bar.
    Native,
}

impl ChromeStyle {
    /// The style for this platform, or `Native` when asked for.
    pub fn for_platform(native_frame: bool) -> Self {
        if native_frame {
            Self::Native
        } else if cfg!(target_os = "macos") {
            Self::MacTransparent
        } else {
            Self::Custom
        }
    }

    /// Applies the style to the window being created.
    pub fn viewport(self, builder: ViewportBuilder) -> ViewportBuilder {
        match self {
            Self::Custom => builder.with_decorations(false),
            Self::MacTransparent => builder
                .with_fullsize_content_view(true)
                .with_titlebar_shown(false)
                .with_title_shown(false),
            Self::Native => builder,
        }
    }
}

/// What the title bar shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromeModel {
    pub title: String,
    /// Fade of the controls (0 hidden .. 1 shown).
    pub opacity: f32,
    pub maximized: bool,
    pub fullscreen: bool,
}

/// Draws the title bar and resize borders over `area`; window commands go
/// to `out`.
pub fn show(
    ui: &mut Ui,
    area: Rect,
    style: ChromeStyle,
    model: &ChromeModel,
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    if style == ChromeStyle::Native || model.fullscreen {
        return;
    }
    let ctx = ui.ctx().clone();
    let bar = Rect::from_min_size(area.min, vec2(area.width(), TITLEBAR_HEIGHT));
    if model.opacity > 0.01 {
        ui.scope(|ui| {
            ui.set_opacity(model.opacity);
            title_bar(ui, &ctx, bar, style, model, targets, out);
        });
    }
    if style == ChromeStyle::Custom && !model.maximized {
        super::window_resize::resize_borders(ui, &ctx, area);
    }
}

fn title_bar(
    ui: &mut Ui,
    ctx: &egui::Context,
    bar: Rect,
    style: ChromeStyle,
    model: &ChromeModel,
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    let painter = ui.painter();
    // A soft shade so the title reads over bright video.
    let shade = egui::Mesh {
        indices: vec![0, 1, 2, 2, 1, 3],
        vertices: [
            (bar.left_top(), 150),
            (bar.right_top(), 150),
            (bar.left_bottom() + vec2(0.0, 12.0), 0),
            (bar.right_bottom() + vec2(0.0, 12.0), 0),
        ]
        .map(|(pos, a)| egui::epaint::Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color: Color32::from_black_alpha(a).gamma_multiply(ui.opacity()),
        })
        .to_vec(),
        texture_id: egui::TextureId::default(),
    };
    painter.add(shade);
    let captions = if style == ChromeStyle::Custom {
        3.0
    } else {
        0.0
    };
    let drag = Rect::from_min_max(
        bar.min,
        pos2(bar.right() - captions * CAPTION_WIDTH, bar.bottom()),
    );
    let response = ui.interact(drag, Id::unique("titlebar_drag"), Sense::click_and_drag());
    if response.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if response.double_clicked() {
        out.push(PlayerCommand::ToggleMaximize);
    }
    let (align, x) = match style {
        ChromeStyle::MacTransparent => (Align2::LEFT_CENTER, bar.left() + TRAFFIC_LIGHTS),
        _ => (Align2::LEFT_CENTER, bar.left() + 14.0),
    };
    ui.painter().text(
        pos2(x, bar.center().y),
        align,
        &model.title,
        FontId::proportional(type_scale::BODY),
        colour::TEXT,
    );
    if style != ChromeStyle::Custom {
        return;
    }
    let max_icon = if model.maximized {
        Icon::Restore
    } else {
        Icon::Maximize
    };
    let buttons = [
        (names::MINIMIZE, Icon::Minimize, PlayerCommand::Minimize),
        (names::MAXIMIZE, max_icon, PlayerCommand::ToggleMaximize),
        (names::CLOSE, Icon::Close, PlayerCommand::Quit),
    ];
    for (i, (name, icon, command)) in buttons.into_iter().enumerate() {
        let left = bar.right() - (3 - i) as f32 * CAPTION_WIDTH;
        let rect = Rect::from_min_size(pos2(left, bar.top()), vec2(CAPTION_WIDTH, TITLEBAR_HEIGHT));
        let r = ui.interact(rect, Id::unique(("caption", name)), Sense::click());
        if r.hovered() {
            let fill = if name == names::CLOSE {
                colour::CLOSE_HOVER
            } else {
                Color32::from_white_alpha(28)
            };
            ui.painter().rect_filled(rect, 0.0, fill);
        }
        let icon_rect = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
        icons::paint(ui.painter(), icon_rect, icon, colour::TEXT);
        targets.record(name, &r);
        if r.clicked() {
            out.push(command);
        }
    }
}
