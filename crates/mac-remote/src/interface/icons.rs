//! Symbols drawn from lines, so that they stay sharp and look the same everywhere.

use std::f32::consts::TAU;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2,
};

use super::theme;

/// The width of lines, relative to the size of a symbol.
const LINE_WIDTH: f32 = 0.11;
/// The part of a full turn that the opening of the power symbol takes.
const POWER_OPENING: f32 = 0.18;
/// The number of lines that make up a curve.
const CURVE_SEGMENTS: u8 = 32;

/// A symbol on a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// An angle that points up.
    Up,
    /// An angle that points down.
    Down,
    /// An angle that points left.
    Left,
    /// An angle that points right.
    Right,
    /// A television.
    Television,
    /// A triangle and two bars.
    PlayPause,
    /// A plus sign.
    Plus,
    /// A minus sign.
    Minus,
    /// A speaker.
    Speaker,
    /// An open circle with a line.
    Power,
}

impl Icon {
    /// Draws the symbol in a square of the given size.
    pub fn paint(self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        // Shapes overlap, which would show if they were translucent.
        let color = theme::BACKGROUND.lerp_to_gamma(color, painter.opacity());
        let mut painter = painter.clone();
        painter.set_opacity(1.0);
        let at = |x: f32, y: f32| center + vec2(x, y) * size;
        let stroke = Stroke::new((size * LINE_WIDTH).max(1.5), color);
        let line = |points: Vec<Pos2>| {
            // Rounds the ends and corners.
            for point in &points {
                painter.circle_filled(*point, stroke.width / 2.0, color);
            }
            painter.line(points, stroke);
        };
        match self {
            Self::Up => line(vec![at(-0.4, 0.2), at(0.0, -0.2), at(0.4, 0.2)]),
            Self::Down => line(vec![at(-0.4, -0.2), at(0.0, 0.2), at(0.4, -0.2)]),
            Self::Left => line(vec![at(0.2, -0.4), at(-0.2, 0.0), at(0.2, 0.4)]),
            Self::Right => line(vec![at(-0.2, -0.4), at(0.2, 0.0), at(-0.2, 0.4)]),
            Self::Television => {
                painter.rect_stroke(
                    Rect::from_min_max(at(-0.5, -0.4), at(0.5, 0.25)),
                    CornerRadius::same(2),
                    stroke,
                    StrokeKind::Middle,
                );
                line(vec![at(-0.22, 0.45), at(0.22, 0.45)]);
            }
            Self::PlayPause => {
                painter.add(Shape::convex_polygon(
                    vec![at(-0.5, -0.35), at(0.02, 0.0), at(-0.5, 0.35)],
                    color,
                    Stroke::NONE,
                ));
                line(vec![at(0.2, -0.3), at(0.2, 0.3)]);
                line(vec![at(0.45, -0.3), at(0.45, 0.3)]);
            }
            Self::Plus => {
                line(vec![at(-0.4, 0.0), at(0.4, 0.0)]);
                line(vec![at(0.0, -0.4), at(0.0, 0.4)]);
            }
            Self::Minus => line(vec![at(-0.4, 0.0), at(0.4, 0.0)]),
            Self::Speaker => {
                painter.rect_filled(
                    Rect::from_min_max(at(-0.45, -0.15), at(-0.2, 0.15)),
                    CornerRadius::ZERO,
                    color,
                );
                painter.add(Shape::convex_polygon(
                    vec![
                        at(-0.25, -0.15),
                        at(0.0, -0.4),
                        at(0.0, 0.4),
                        at(-0.25, 0.15),
                    ],
                    color,
                    Stroke::NONE,
                ));
                line(arc(center, size * 0.3, -0.12, 0.12));
                line(arc(center, size * 0.5, -0.12, 0.12));
            }
            Self::Power => {
                let opening = POWER_OPENING / 2.0;
                line(arc(center, size * 0.42, opening - 0.25, 0.75 - opening));
                line(vec![at(0.0, -0.5), at(0.0, -0.05)]);
            }
        }
    }
}

/// Returns points on a circle between two fractions of a turn, which start at the right.
fn arc(center: Pos2, radius: f32, start: f32, end: f32) -> Vec<Pos2> {
    (0..=CURVE_SEGMENTS)
        .map(|step| {
            let turn = start + (end - start) * f32::from(step) / f32::from(CURVE_SEGMENTS);
            center + Vec2::angled(turn * TAU) * radius
        })
        .collect()
}
