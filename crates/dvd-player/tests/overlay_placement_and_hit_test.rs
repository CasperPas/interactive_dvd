//! Video placement in the window, pointer hit tests and overlay layers.

mod common;

use common::{button, button_set};
use dvd_core::manifest::OverlayPlacement;
use dvd_player::input::PointerAction;
use dvd_player::input::pointer::{button_at, on_click, on_hover};
use dvd_player::overlay::button_overlay::{OverlayView, hit_test, layers};
use dvd_player::overlay::video_rect::{VideoRect, display_aspect};

/// 16:9 NTSC video in a 960x600 window: 960x540 with 30 px bars.
fn wide_ntsc() -> VideoRect {
    VideoRect::fit([0.0, 0.0, 960.0, 600.0], 16.0 / 9.0, [720, 480]).expect("fits")
}

#[test]
fn video_is_letterboxed_or_pillarboxed_and_centred() {
    let v = wide_ntsc();
    assert_eq!((v.x, v.y, v.width, v.height), (0.0, 30.0, 960.0, 540.0));
    let p = VideoRect::fit([10.0, 0.0, 1000.0, 300.0], 4.0 / 3.0, [720, 480]).expect("fits");
    assert_eq!((p.x, p.y, p.width, p.height), (310.0, 0.0, 400.0, 300.0));
    assert!(VideoRect::fit([0.0, 0.0, 0.0, 10.0], 1.5, [720, 480]).is_none());
}

#[test]
fn window_and_storage_coordinates_round_trip() {
    let v = wide_ntsc();
    assert_eq!(v.to_window(360.0, 240.0), (480.0, 300.0));
    assert_eq!(v.to_storage(480.0, 300.0), Some((360.0, 240.0)));
    assert_eq!(v.to_storage(480.0, 10.0), None, "black bar");
    assert_eq!(v.to_storage(960.0, 300.0), None, "right edge is outside");
    assert_eq!(
        v.rect_to_window([0.0, 0.0, 720.0, 480.0]),
        [0.0, 30.0, 960.0, 570.0]
    );
}

#[test]
fn display_aspect_prefers_mpv_then_the_manifest() {
    assert_eq!(
        display_aspect(Some((853, 480)), Some("4:3"), [720, 480]),
        853.0 / 480.0
    );
    assert_eq!(display_aspect(None, Some("16:9"), [720, 480]), 16.0 / 9.0);
    assert_eq!(display_aspect(Some((0, 0)), None, [720, 480]), 1.5);
}

#[test]
fn hit_test_uses_inclusive_rectangles() {
    let set = button_set(
        "vts1m/v1c1",
        None,
        vec![
            button(1, [100, 100, 199, 149]),
            button(2, [100, 150, 199, 199]),
        ],
    );
    assert_eq!(hit_test(&set, 100.0, 100.0), Some(1));
    assert_eq!(
        hit_test(&set, 199.9, 149.9),
        Some(1),
        "last pixel row and column belong to the button"
    );
    assert_eq!(hit_test(&set, 150.0, 150.0), Some(2));
    assert_eq!(hit_test(&set, 200.0, 120.0), None);
    assert_eq!(hit_test(&set, 99.9, 120.0), None);
}

#[test]
fn pointer_maps_through_the_video_rectangle() {
    let set = button_set(
        "vts1m/v1c1",
        None,
        vec![button(1, [0, 0, 359, 239]), button(2, [360, 240, 719, 479])],
    );
    let v = wide_ntsc();
    // Window (480, 300) is storage (360, 240): button 2.
    assert_eq!(button_at(&set, &v, 480.0, 300.0), Some(2));
    assert_eq!(button_at(&set, &v, 480.0, 20.0), None, "bars never hit");
    assert_eq!(
        on_hover(&set, 2, &v, 480.0, 300.0),
        None,
        "already selected"
    );
    assert_eq!(
        on_hover(&set, 1, &v, 480.0, 300.0),
        Some(PointerAction::Select(2))
    );
    assert_eq!(
        on_click(&set, &v, 10.0, 40.0),
        Some(PointerAction::SelectAndActivate(1))
    );
}

#[test]
fn layers_are_the_base_then_the_selected_button_image() {
    let set = button_set(
        "vts2m/v1c1",
        Some("base.png"),
        vec![button(1, [10, 20, 29, 39]), button(2, [50, 60, 69, 79])],
    );
    let placement = OverlayPlacement {
        source: [540, 480],
        rect: [90, 0, 630, 480],
    };
    let view = OverlayView {
        set: &set,
        selected: 2,
        activated: false,
        placement,
    };
    let l = layers(&view);
    assert_eq!(l.len(), 2);
    assert_eq!(
        (l[0].image.as_str(), l[0].rect),
        ("base.png", [90.0, 0.0, 630.0, 480.0])
    );
    assert_eq!(
        (l[1].image.as_str(), l[1].rect),
        ("b2s.png", [50.0, 60.0, 70.0, 80.0])
    );
    let active = layers(&OverlayView {
        activated: true,
        ..view
    });
    assert_eq!(active[1].image, "b2a.png");
    let none = layers(&OverlayView {
        selected: 0,
        ..view
    });
    assert_eq!(none.len(), 1);
}
