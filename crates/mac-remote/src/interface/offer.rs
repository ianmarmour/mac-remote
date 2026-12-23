//! The offer to open the application at login.

use eframe::egui::{Align2, Id, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::{
    clickpad,
    glass::{self, Pane},
    icons::Icon,
    theme::{self, Palette},
    widgets::{self, Hold},
};
use crate::controller::{AtLogin, Command};

/// The height of the glass.
const HEIGHT: f32 = 40.0;
/// The distance between the text and the edge of the glass.
const PADDING: f32 = 14.0;
/// The distance between the buttons, and between them and the edge of the glass.
const INSET: f32 = 5.0;
/// The diameter of the buttons.
const DIAMETER: f32 = HEIGHT - 2.0 * INSET;
/// The size of the symbols on the buttons.
const ICON_SIZE: f32 = 11.0;

/// Draws the offer with a button for each answer. It fades in and out.
pub fn show(ui: &mut Ui, is_offered: bool, commands: &mut Vec<Command>) {
    let id = Id::unique("login");
    let visibility = theme::visibility(ui, id, is_offered);
    if !is_offered && visibility == 0.0 {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(clickpad::SIZE, HEIGHT), Sense::hover());
    let mut right = rect.right();
    let buttons = [
        ("Open at Login", Icon::Check, AtLogin::Open),
        ("Don't Open at Login", Icon::Cross, AtLogin::StayClosed),
    ]
    .map(|(label, icon, choice)| {
        right -= INSET + DIAMETER;
        let corner = pos2(right, rect.top() + INSET);
        let area = Rect::from_min_size(corner, Vec2::splat(DIAMETER));
        let response = ui.interact(area, ui.scope_id().with(label), Sense::click());
        widgets::describe(ui, &response, label);
        if response.clicked() && is_offered {
            commands.push(Command::SetAtLogin(choice));
        }
        (icon, area.center(), response)
    });
    let is_held = buttons
        .iter()
        .any(|(.., response)| widgets::is_held(response, Hold::Released));
    let pane = Pane {
        id,
        rect,
        radius: HEIGHT / 2.0,
        opacity: visibility,
    };
    glass::control(ui, pane, is_held, |ui| {
        ui.multiply_opacity(visibility);
        let text = Rect::from_min_max(
            rect.min + vec2(PADDING, 0.0),
            pos2(right - INSET, rect.bottom()),
        );
        let title = widgets::title(ui, "Open at login?", text.width());
        widgets::lines(ui, text, Align2::LEFT_CENTER, &[title]);
        for (icon, center, response) in buttons {
            let radius = DIAMETER / 2.0;
            let painter = ui.painter();
            painter.circle_filled(center, radius, Palette::of(ui).fill);
            let highlight = widgets::highlight(ui, &response, Hold::Released);
            painter.circle(
                center,
                radius,
                highlight,
                widgets::inner_outline(ui, &response),
            );
            icon.paint(ui, center, ICON_SIZE);
        }
    });
}
