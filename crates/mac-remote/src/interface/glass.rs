//! The pieces of glass that float over the desktop, with the controls on them.

use std::mem;

use eframe::egui::{
    Color32, Context, CornerRadius, Frame, Id, Margin, Plugin, Pos2, Rect, Shape, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2,
    emath::TSTransform,
    epaint::{PathShape, PathStroke, RectShape, RoundedRect, tessellator::path},
};

use super::{
    spring,
    theme::{self, Contrast, Glass, Palette},
};

/// The corner radius of a card.
const CARD_RADIUS: f32 = 26.0;
/// The width of the line along the edge of glass.
const EDGE_WIDTH: f32 = 1.0;
/// The distance between the content of a card and its edge.
const CARD_MARGIN: i8 = 14;

/// A piece of glass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    /// Tells the pieces apart from one frame to the next.
    pub id: Id,
    /// Where it is in the window.
    pub rect: Rect,
    /// The radius of its corners.
    pub radius: f32,
    /// How visible it is, from 0 to 1.
    pub opacity: f32,
}

impl Pane {
    /// Returns whether a point is on the glass.
    pub fn contains(&self, point: Pos2) -> bool {
        let inner = self.rect.shrink(self.radius);
        point.distance(inner.clamp(point)) <= self.radius
    }
}

/// Collects the pieces of glass in a window, for a system that draws them.
#[derive(Debug, Default)]
pub struct Panes(Vec<Pane>);

impl Plugin for Panes {
    fn debug_name(&self) -> &'static str {
        "panes"
    }
}

/// Returns the pieces of glass since the last call.
pub fn take(ctx: &Context) -> Vec<Pane> {
    mem::take(&mut ctx.plugin::<Panes>().lock().0)
}

/// Puts glass under everything that is drawn afterwards.
pub fn lay(ui: &Ui, pane: Pane) {
    ui.painter().add(shape(ui, pane));
}

/// Draws a control on its own glass, which grows with the control while it is held.
pub fn control(ui: &mut Ui, pane: Pane, is_held: bool, content: impl FnOnce(&mut Ui)) {
    let size = pane.rect.size();
    let center = pane.rect.center();
    let scale = spring::scale(ui, pane.id, size.max_elem(), is_held);
    let grown = Pane {
        rect: Rect::from_center_size(center, scale * size),
        radius: scale * pane.radius,
        ..pane
    };
    lay(ui, grown);
    let zoom = TSTransform::new((1.0 - scale) * center.to_vec2(), scale);
    // The control already has its place in the layout.
    let mut ui = ui.new_child(UiBuilder::new().max_rect(pane.rect));
    ui.with_visual_transform(zoom, content);
}

/// Adds glass that is as wide as the window and as tall as its content.
pub fn card<T>(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui) -> T) -> T {
    let background = ui.painter().add(Shape::Noop);
    let response = Frame::new()
        .inner_margin(Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        });
    let pane = Pane {
        id: Id::unique(label),
        rect: response.response.rect,
        radius: CARD_RADIUS,
        opacity: 1.0,
    };
    let shape = shape(ui, pane);
    ui.painter().set(background, shape);
    response.inner
}

/// Collects a piece of glass, and returns the part of it that the system doesn't draw.
fn shape(ui: &Ui, mut pane: Pane) -> Shape {
    pane.radius = pane.radius.min(pane.rect.size().min_elem() / 2.0);
    ui.ctx().plugin::<Panes>().lock().0.push(pane);
    let appearance = theme::appearance(ui.ctx());
    let palette = Palette::of(ui);
    let fill = match appearance.glass {
        Glass::Liquid | Glass::Blurred => Color32::TRANSPARENT,
        Glass::Painted => palette.glass.gamma_multiply(pane.opacity),
    };
    let edge = palette.edge.gamma_multiply(pane.opacity);
    let corners = CornerRadius::same(pane.radius.round() as u8);
    match appearance.contrast {
        Contrast::Standard => Shape::Vec(vec![
            RectShape::filled(pane.rect, corners, fill).into(),
            light(pane, edge),
        ]),
        Contrast::Increased => {
            let edge = Stroke::new(EDGE_WIDTH, edge);
            RectShape::new(pane.rect, corners, fill, edge, StrokeKind::Inside).into()
        }
    }
}

/// Returns the light on the edge of glass, which macOS only draws in the window with the keyboard
/// focus. It comes from above and below, so it fades where the edge turns to the side.
fn light(pane: Pane, color: Color32) -> Shape {
    let radius = pane.radius - EDGE_WIDTH / 2.0;
    let edge = pane.rect.shrink(EDGE_WIDTH / 2.0);
    let mut points = Vec::new();
    path::rounded_rectangle(&mut points, RoundedRect::new(edge, radius));
    // Only this far from the center in each direction is the edge straight.
    let straight = edge.size() / 2.0 - Vec2::splat(radius);
    let stroke = PathStroke::new_uv(EDGE_WIDTH, move |_, position| {
        let turn = ((position - edge.center()).abs() - straight).max(Vec2::ZERO);
        color.gamma_multiply(turn.normalized().y.powi(2))
    });
    PathShape::closed_line(points, stroke).into()
}
