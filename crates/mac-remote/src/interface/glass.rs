//! The pieces of glass that float over the desktop, with the controls on them.

use std::mem;

use eframe::egui::{
    Context, CornerRadius, Frame, Id, Margin, Plugin, Rect, Shape, Stroke, StrokeKind, Ui,
    epaint::RectShape,
};

use super::theme::{self, Contrast, Glass, Palette};

/// The corner radius of a card.
const CARD_RADIUS: f32 = 30.0;
/// The distance between the content of a card and its edge.
const CARD_MARGIN: i8 = 18;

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
fn shape(ui: &Ui, pane: Pane) -> Shape {
    ui.ctx().plugin::<Panes>().lock().0.push(pane);
    let appearance = theme::appearance(ui.ctx());
    let palette = Palette::of(ui);
    let fill = match appearance.glass {
        Glass::Liquid if appearance.contrast == Contrast::Standard => return Shape::Noop,
        Glass::Liquid | Glass::Blurred => palette.glass.gamma_multiply(0.0),
        Glass::Painted => palette.glass.gamma_multiply(pane.opacity),
    };
    let edge = Stroke::new(1.0, palette.edge.gamma_multiply(pane.opacity));
    let corners = CornerRadius::same(pane.radius.round() as u8);
    RectShape::new(pane.rect, corners, fill, edge, StrokeKind::Inside).into()
}
