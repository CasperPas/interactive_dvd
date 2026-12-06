//! InterDVD's look, shared by the player and the packer windows: colours,
//! spacing, corner radii, type scale and motion, and [`apply`], which turns
//! them into an egui dark style. `docs/design-guidelines.md` explains how
//! they are meant to be used.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2};

/// Colours (sRGB). Surfaces step up in lightness from the window floor.
pub mod colour {
    use egui::Color32;

    /// Window floor behind panels.
    pub const BACKGROUND: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0e);
    /// Panels and grouped content.
    pub const SURFACE: Color32 = Color32::from_rgb(0x16, 0x17, 0x1a);
    /// Resting widgets (buttons, fields).
    pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x1f, 0x21, 0x25);
    /// Widgets under the pointer.
    pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x2b, 0x2e, 0x34);
    /// Hairlines and separators.
    pub const BORDER: Color32 = Color32::from_rgb(0x2f, 0x32, 0x38);
    pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xe9, 0xeb);
    /// Secondary text: labels, times, hints.
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x9a, 0x9e, 0xa6);
    /// The one accent: progress, selection, focus.
    pub const ACCENT: Color32 = Color32::from_rgb(0x3d, 0x8b, 0xff);
    pub const ACCENT_PRESSED: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xd0);
    pub const WARNING: Color32 = Color32::from_rgb(0xe8, 0xb0, 0x4b);
    pub const DANGER: Color32 = Color32::from_rgb(0xf0, 0x60, 0x5a);
    /// Hover fill of a window's close caption button (the platform red).
    pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);
    /// Video letterbox.
    pub const VIDEO_BACKDROP: Color32 = Color32::BLACK;
    /// Tint laid over the blurred video behind floating controls.
    pub const GLASS_TINT: Color32 = Color32::from_rgba_premultiplied(9, 10, 11, 140);
    /// Floating controls without blur: a denser flat fill.
    pub const GLASS_FLAT: Color32 = Color32::from_rgba_premultiplied(19, 20, 22, 220);
    /// Edge of floating controls.
    pub const GLASS_STROKE: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
}

/// Spacing steps in points; layouts use these and nothing in between.
pub mod spacing {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

/// Corner radii in points.
pub mod radius {
    pub const SMALL: u8 = 4;
    pub const MEDIUM: u8 = 8;
    pub const LARGE: u8 = 12;
    /// Floating controller (pill) corners.
    pub const PILL: u8 = 16;
}

/// Type scale in points (proportional font unless noted).
pub mod type_scale {
    pub const CAPTION: f32 = 11.0;
    pub const BODY: f32 = 13.0;
    pub const TITLE: f32 = 15.0;
    pub const HEADING: f32 = 18.0;
    /// Monospace: times, codes, paths.
    pub const MONO: f32 = 12.0;
}

/// Motion in seconds.
pub mod motion {
    /// Fades of floating controls.
    pub const FADE: f32 = 0.2;
    /// Hover and press transitions.
    pub const QUICK: f32 = 0.08;
}

/// Installs the InterDVD dark style on `ctx` (call once at start-up).
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style());
}

/// The egui style built from the tokens above.
pub fn style() -> egui::Style {
    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(type_scale::CAPTION, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(type_scale::BODY, FontFamily::Proportional),
        ),
        (
            TextStyle::Button,
            FontId::new(type_scale::BODY, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(type_scale::HEADING, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(type_scale::MONO, FontFamily::Monospace),
        ),
    ]
    .into();
    style.animation_time = motion::QUICK;

    let sp = &mut style.spacing;
    sp.item_spacing = Vec2::new(spacing::S, spacing::S - 2.0);
    sp.button_padding = Vec2::new(spacing::S + 2.0, spacing::XS);
    sp.window_margin = Margin::same(spacing::M as i8);
    sp.menu_margin = Margin::same(spacing::S as i8);
    sp.interact_size = Vec2::new(40.0, 24.0);

    let v = &mut style.visuals;
    v.panel_fill = colour::SURFACE;
    v.window_fill = colour::SURFACE;
    v.window_stroke = Stroke::new(1.0, colour::BORDER);
    v.window_corner_radius = CornerRadius::same(radius::LARGE);
    v.menu_corner_radius = CornerRadius::same(radius::MEDIUM);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = v.window_shadow;
    v.extreme_bg_color = colour::BACKGROUND;
    v.faint_bg_color = colour::SURFACE_RAISED;
    v.hyperlink_color = colour::ACCENT;
    v.warn_fg_color = colour::WARNING;
    v.error_fg_color = colour::DANGER;
    v.selection.bg_fill = colour::ACCENT.gamma_multiply(0.45);
    // Selected text stays light on the accent-tinted fill.
    v.selection.stroke = Stroke::new(1.0, colour::TEXT);

    let corner = CornerRadius::same(radius::SMALL + 2);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = colour::SURFACE;
    w.noninteractive.weak_bg_fill = colour::SURFACE;
    w.noninteractive.bg_stroke = Stroke::new(1.0, colour::BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, colour::TEXT_MUTED);
    w.noninteractive.corner_radius = corner;
    for (state, fill) in [
        (&mut w.inactive, colour::SURFACE_RAISED),
        (&mut w.hovered, colour::SURFACE_HOVER),
        (&mut w.active, colour::ACCENT_PRESSED),
        (&mut w.open, colour::SURFACE_HOVER),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.corner_radius = corner;
        state.fg_stroke = Stroke::new(1.0, colour::TEXT);
        state.bg_stroke = Stroke::NONE;
        state.expansion = 0.0;
    }
    w.hovered.bg_stroke = Stroke::new(1.0, colour::BORDER);
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_steps_grow() {
        let steps = [spacing::XS, spacing::S, spacing::M, spacing::L, spacing::XL];
        assert!(steps.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn style_uses_the_tokens() {
        let s = style();
        assert!(s.visuals.dark_mode);
        assert_eq!(s.visuals.panel_fill, colour::SURFACE);
        assert_eq!(s.text_styles[&TextStyle::Body].size, type_scale::BODY);
    }
}
