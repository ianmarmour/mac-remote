//! Controls that several screens share.

use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Galley, Rect, Response, Role, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, pos2, text::LayoutJob, vec2,
};

use super::{icons::Icon, theme};

/// The height of a row.
const ROW_HEIGHT: f32 = 52.0;
/// The distance between the content of a row and its edge.
const ROW_PADDING: f32 = 14.0;
/// The distance between the two lines of a row.
const ROW_LINE_GAP: f32 = 2.0;
/// The size of the symbol at the end of a row.
const ROW_ICON_SIZE: f32 = 12.0;
/// The width of the outline around the control that has keyboard focus.
const FOCUS_WIDTH: f32 = 2.0;

/// Follows the pointer from the moment it goes down on a control until it goes up. Controls that
/// only sense clicks lose it after a short time or distance.
pub const HOLDABLE: Sense = Sense::CLICK.union(Sense::DRAG).union(Sense::FOCUSABLE);

/// Whether a control is held down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// The control is held, with the pointer or with a key.
    Held,
    /// The control is not held.
    Released,
}

/// Returns the color of a control.
pub fn fill(response: &Response, hold: Hold) -> Color32 {
    if hold == Hold::Held || response.is_pointer_button_down_on() {
        theme::SURFACE_PRESSED
    } else if response.hovered() {
        theme::SURFACE_HOVERED
    } else {
        theme::SURFACE
    }
}

/// Returns the outline of a control.
pub fn outline(response: &Response) -> Stroke {
    if response.has_focus() {
        Stroke::new(FOCUS_WIDTH, theme::ACCENT)
    } else {
        Stroke::NONE
    }
}

/// Tells assistive technology what a button does.
pub fn describe(ui: &Ui, response: &Response, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
}

/// Adds a round button with a symbol, which can be held.
pub fn round_button(ui: &mut Ui, icon: Icon, label: &str, diameter: f32, hold: Hold) -> Response {
    /// The size of the symbol, relative to the button.
    const ICON_SCALE: f32 = 0.34;

    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), HOLDABLE);
    let painter = ui.painter();
    painter.circle(
        rect.center(),
        diameter / 2.0,
        fill(&response, hold),
        outline(&response),
    );
    icon.paint(
        painter,
        rect.center(),
        diameter * ICON_SCALE,
        theme::PRIMARY,
    );
    describe(ui, &response, label);
    response
}

/// Adds a row as wide as the window, with a title, an optional second line, and a symbol.
pub fn row(ui: &mut Ui, title: &str, detail: Option<&str>, icon: Option<Icon>) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::CORNER_RADIUS),
        fill(&response, Hold::Released),
        outline(&response),
        StrokeKind::Inside,
    );
    let mut content = rect.shrink2(vec2(ROW_PADDING, 0.0));
    if let Some(icon) = icon {
        let center = pos2(content.right() - ROW_ICON_SIZE / 2.0, content.center().y);
        icon.paint(ui.painter(), center, ROW_ICON_SIZE, theme::SECONDARY);
        content.max.x -= ROW_ICON_SIZE + ROW_PADDING;
    }
    lines(ui, content, title, detail);
    describe(ui, &response, title);
    response
}

/// Draws a title and an optional second line, centered vertically and cut off at the right.
pub fn lines(ui: &Ui, rect: Rect, title: &str, detail: Option<&str>) {
    let title = truncated(ui, title, theme::font(theme::BODY_SIZE), rect.width());
    let detail =
        detail.map(|detail| truncated(ui, detail, theme::font(theme::SMALL_SIZE), rect.width()));
    let detail_height = detail
        .as_ref()
        .map_or(0.0, |detail| ROW_LINE_GAP + detail.size().y);
    let height = title.size().y + detail_height;
    let mut position = Align2::LEFT_CENTER
        .align_size_within_rect(vec2(rect.width(), height), rect)
        .min;
    let title_height = title.size().y;
    ui.painter().galley(position, title, theme::PRIMARY);
    if let Some(detail) = detail {
        position.y += title_height + ROW_LINE_GAP;
        ui.painter().galley(position, detail, theme::SECONDARY);
    }
}

/// Lays out one line of text that ends with an ellipsis if it is wider than allowed.
fn truncated(ui: &Ui, text: &str, font: FontId, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, Color32::PLACEHOLDER);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}
