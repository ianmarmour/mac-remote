//! Controls that several screens share.

use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, CornerRadius, Galley, Id, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo,
    epaint::text::VariationCoords,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};

use super::{
    glass::{self, Pane},
    icons::Icon,
    theme::{self, Contrast, Palette},
};

/// The height of a row.
const ROW_HEIGHT: f32 = 46.0;
/// The distance between the content of a row and its edge.
const ROW_PADDING: f32 = 12.0;
/// The distance between the two lines of a row.
const ROW_LINE_GAP: f32 = 3.0;
/// The size of the symbol at the end of a row.
const ROW_ICON_SIZE: f32 = 10.0;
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

/// Returns the color that shows whether a control on its own glass is used.
pub fn highlight(ui: &Ui, response: &Response, hold: Hold) -> Color32 {
    let palette = Palette::of(ui);
    if is_held(response, hold) {
        palette.pressed
    } else if response.hovered() {
        palette.fill
    } else {
        Color32::TRANSPARENT
    }
}

/// Returns whether keys or the pointer hold a control.
pub fn is_held(response: &Response, hold: Hold) -> bool {
    hold == Hold::Held || response.is_pointer_button_down_on()
}

/// Returns the outline of a control.
pub fn outline(response: &Response) -> Stroke {
    if response.has_focus() {
        Stroke::new(FOCUS_WIDTH, theme::ACCENT)
    } else {
        Stroke::NONE
    }
}

/// Returns the outline of a control that shares its glass with others.
pub fn inner_outline(ui: &Ui, response: &Response) -> Stroke {
    let contrast = theme::appearance(ui.ctx()).contrast;
    if contrast == Contrast::Increased && !response.has_focus() {
        Stroke::new(1.0, Palette::of(ui).edge)
    } else {
        outline(response)
    }
}

/// Tells assistive technology what a button does.
pub fn describe(ui: &Ui, response: &Response, label: &str) {
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
}

/// Adds a round button with a symbol, which can be held.
pub fn round_button(ui: &mut Ui, icon: Icon, label: &str, diameter: f32, hold: Hold) -> Response {
    /// The size of the symbol, relative to the button.
    const ICON_SCALE: f32 = 0.38;

    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), HOLDABLE);
    let radius = diameter / 2.0;
    let pane = Pane {
        id: Id::unique(label),
        rect,
        radius,
        opacity: 1.0,
    };
    glass::control(ui, pane, is_held(&response, hold), |ui| {
        let fill = highlight(ui, &response, hold);
        ui.painter()
            .circle(rect.center(), radius, fill, outline(&response));
        icon.paint(ui, rect.center(), diameter * ICON_SCALE);
    });
    describe(ui, &response, label);
    response
}

/// Adds a row as wide as the window, with a title, a second line, and an optional symbol.
pub fn row(ui: &mut Ui, title: &str, detail: &str, icon: Option<Icon>) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let palette = Palette::of(ui);
    let fill = if response.is_pointer_button_down_on() {
        palette.pressed
    } else if response.hovered() {
        palette.hovered
    } else {
        palette.fill
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(theme::CORNER_RADIUS),
        fill,
        inner_outline(ui, &response),
        StrokeKind::Inside,
    );
    let mut content = rect.shrink2(vec2(ROW_PADDING, 0.0));
    if let Some(icon) = icon {
        let center = pos2(content.right() - ROW_ICON_SIZE / 2.0, content.center().y);
        icon.paint(ui, center, ROW_ICON_SIZE);
        content.max.x -= ROW_ICON_SIZE + ROW_PADDING;
    }
    let title_text = self::title(ui, title, content.width());
    let detail = detail_line(ui, detail, content.width());
    lines(ui, content, Align2::LEFT_CENTER, &[title_text, detail]);
    describe(ui, &response, title);
    response
}

/// Adds the title of a card.
pub fn heading(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).variation("wght", theme::TITLE_WEIGHT));
}

/// Lays out a title on one line.
pub fn title(ui: &Ui, text: &str, width: f32) -> Arc<Galley> {
    let format = TextFormat {
        coords: VariationCoords::new([("wght", theme::TITLE_WEIGHT)]),
        ..TextFormat::simple(theme::font(theme::BODY_SIZE), Palette::of(ui).primary)
    };
    truncated(ui, text, format, width)
}

/// Lays out text on one line.
pub fn body(ui: &Ui, text: &str, width: f32) -> Arc<Galley> {
    let format = TextFormat::simple(theme::font(theme::BODY_SIZE), Palette::of(ui).primary);
    truncated(ui, text, format, width)
}

/// Lays out less important text on one line.
pub fn detail_line(ui: &Ui, text: &str, width: f32) -> Arc<Galley> {
    let format = TextFormat {
        extra_letter_spacing: theme::SMALL_SPACING,
        ..TextFormat::simple(theme::font(theme::SMALL_SIZE), Palette::of(ui).secondary)
    };
    truncated(ui, text, format, width)
}

/// Draws lines of text below each other.
pub fn lines(ui: &Ui, rect: Rect, align: Align2, lines: &[Arc<Galley>]) {
    let gaps = ROW_LINE_GAP * lines.len().saturating_sub(1) as f32;
    let height = lines.iter().map(|line| line.size().y).sum::<f32>() + gaps;
    let mut top = rect.center().y - height / 2.0;
    for line in lines {
        let row = Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), line.size().y));
        let position = align.align_size_within_rect(line.size(), row).min;
        top += line.size().y + ROW_LINE_GAP;
        ui.painter()
            .galley(position, Arc::clone(line), Color32::PLACEHOLDER);
    }
}

/// Lays out one line of text that ends with an ellipsis if it is wider than allowed.
fn truncated(ui: &Ui, text: &str, format: TextFormat, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}
