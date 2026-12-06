//! Vector icons of the on-screen controls, drawn with the painter so they
//! stay sharp at any scale and need no icon font.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

/// Icons the controls use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    PrevChapter,
    NextChapter,
    Volume,
    Muted,
    Fullscreen,
    ExitFullscreen,
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Draws `icon` centred in `rect` (a square of about 16 points looks right).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, colour: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) / 2.0;
    let line = Stroke::new((s / 6.0).max(1.2), colour);
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let fill = |pts: Vec<Pos2>| Shape::convex_polygon(pts, colour, Stroke::NONE);
    match icon {
        Icon::Play => {
            painter.add(fill(vec![p(-0.55, -0.8), p(0.8, 0.0), p(-0.55, 0.8)]));
        }
        Icon::Pause => {
            for x in [-0.55, 0.2] {
                let r = Rect::from_min_size(p(x, -0.75), vec2(0.35 * s, 1.5 * s));
                painter.rect_filled(r, 1.0, colour);
            }
        }
        Icon::PrevChapter | Icon::NextChapter => {
            let k = if icon == Icon::NextChapter { 1.0 } else { -1.0 };
            painter.add(fill(order(
                vec![p(-0.6 * k, -0.65), p(0.45 * k, 0.0), p(-0.6 * k, 0.65)],
                k,
            )));
            painter.line_segment([p(0.62 * k, -0.65), p(0.62 * k, 0.65)], line);
        }
        Icon::Volume | Icon::Muted => {
            painter.add(fill(vec![
                p(-0.85, -0.3),
                p(-0.45, -0.3),
                p(0.05, -0.75),
                p(0.05, 0.75),
                p(-0.45, 0.3),
                p(-0.85, 0.3),
            ]));
            if icon == Icon::Muted {
                painter.line_segment([p(0.35, -0.35), p(0.85, 0.35)], line);
                painter.line_segment([p(0.35, 0.35), p(0.85, -0.35)], line);
            } else {
                for r in [0.45, 0.8] {
                    let arc: Vec<Pos2> = (-4..=4)
                        .map(|i| {
                            let a = i as f32 * 0.16;
                            p(0.05 + r * a.cos(), r * a.sin())
                        })
                        .collect();
                    painter.add(Shape::line(arc, line));
                }
            }
        }
        Icon::Fullscreen | Icon::ExitFullscreen => {
            let (o, i) = if icon == Icon::Fullscreen {
                (0.8, 0.3)
            } else {
                (0.3, 0.8)
            };
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = p(sx * o, sy * o);
                painter.add(Shape::line(
                    vec![p(sx * o, sy * i), corner, p(sx * i, sy * o)],
                    line,
                ));
            }
        }
        Icon::Minimize => {
            painter.line_segment([p(-0.6, 0.0), p(0.6, 0.0)], line);
        }
        Icon::Maximize => {
            let r = Rect::from_min_max(p(-0.55, -0.55), p(0.55, 0.55));
            painter.rect_stroke(r, 1.0, line, eframe::egui::StrokeKind::Middle);
        }
        Icon::Restore => {
            let back = Rect::from_min_max(p(-0.3, -0.6), p(0.6, 0.3));
            let front = Rect::from_min_max(p(-0.6, -0.3), p(0.3, 0.6));
            painter.add(Shape::line(
                vec![
                    back.left_top() + vec2(0.0, 0.3 * s),
                    back.left_top(),
                    back.right_top(),
                    back.right_bottom(),
                    back.right_bottom() - vec2(0.3 * s, 0.0),
                ],
                line,
            ));
            painter.rect_stroke(front, 1.0, line, eframe::egui::StrokeKind::Middle);
        }
        Icon::Close => {
            painter.line_segment([p(-0.6, -0.6), p(0.6, 0.6)], line);
            painter.line_segment([p(-0.6, 0.6), p(0.6, -0.6)], line);
        }
    }
}

/// Convex polygons must wind one way; mirrored ones are reversed.
fn order(mut pts: Vec<Pos2>, k: f32) -> Vec<Pos2> {
    if k < 0.0 {
        pts.reverse();
    }
    pts
}
