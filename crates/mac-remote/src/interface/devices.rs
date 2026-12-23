//! The list of Apple TVs.

use eframe::egui::{RichText, ScrollArea, Ui};

use super::{icons::Icon, theme::Palette, widgets};
use crate::controller::{Access, Command, ListedDevice};

/// Draws the list.
pub fn show(ui: &mut Ui, devices: &[ListedDevice], commands: &mut Vec<Command>) {
    ui.heading("Choose a TV");
    ui.add_space(8.0);
    if devices.is_empty() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Looking for Apple TVs…");
        });
        ui.add_space(8.0);
        hint(
            ui,
            "The Apple TV must be on the same network as this Mac. If it doesn't appear, allow \
             Mac Remote in System Settings › Privacy & Security › Local Network.",
        );
        return;
    }
    ScrollArea::vertical().show(ui, |ui| {
        for device in devices {
            let name = device.name.to_string();
            let (detail, icon) = match device.access {
                Access::Paired => (format!("{} · Paired", device.model), Some(Icon::Right)),
                Access::Unpaired => (device.model.to_owned(), Some(Icon::Right)),
                Access::Restricted => (format!("{} · Pairing is off", device.model), None),
            };
            let is_enabled = device.access != Access::Restricted;
            let row = ui.add_enabled_ui(is_enabled, |ui| widgets::row(ui, &name, &detail, icon));
            if row.inner.clicked() {
                commands.push(Command::Select(device.name.clone()));
            }
            if !is_enabled {
                hint(
                    ui,
                    "To pair, let anyone on the same network connect in the Apple TV's AirPlay \
                     settings.",
                );
            }
        }
    });
}

/// Adds an explanation.
fn hint(ui: &mut Ui, text: &str) {
    let color = Palette::of(ui).secondary;
    ui.label(RichText::new(text).small().color(color));
}
