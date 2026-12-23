//! The prompt for the code that an Apple TV shows.

use companion::DeviceName;
use eframe::egui::{
    Align2, Color32, CornerRadius, Frame, Id, Key, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder,
    epaint::text::VariationCoords,
    text::{LayoutJob, TextFormat},
    vec2,
};

use super::{
    theme::{self, Palette},
    widgets,
};
use crate::controller::{Command, PairingStep};

/// The number of digits in a code.
const DIGITS: u8 = 4;
/// The width of the box around a digit.
const BOX_WIDTH: f32 = 40.0;
/// The height of the box around a digit.
const BOX_HEIGHT: f32 = 50.0;
/// The distance between two boxes.
const BOX_GAP: f32 = 10.0;
/// The size of a digit.
const DIGIT_SIZE: f32 = 26.0;
/// The width of the outline around the next box.
const OUTLINE_WIDTH: f32 = 2.0;

/// The prompt, which remembers the digits entered so far.
#[derive(Debug, Default)]
pub struct PairingPrompt {
    /// The digits.
    code: String,
    /// The step that was drawn last.
    step: Option<PairingStep>,
}

impl PairingPrompt {
    /// Draws the prompt.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        device: &DeviceName,
        step: PairingStep,
        commands: &mut Vec<Command>,
    ) {
        let is_new_step = self.step.replace(step) != Some(step);
        widgets::heading(ui, format!("Pair with {device}"));
        ui.add_space(8.0);
        match step {
            PairingStep::Requesting => progress(ui, "Asking for a code…"),
            PairingStep::AwaitingCode => {
                if is_new_step {
                    self.code.clear();
                }
                ui.label("Enter the code on the TV.");
                ui.add_space(16.0);
                self.show_digits(ui, is_new_step, commands);
            }
            PairingStep::Checking => progress(ui, "Checking the code…"),
        }
        ui.add_space(24.0);
        let is_cancelled = ui.button("Cancel").clicked();
        if is_cancelled || ui.input(|input| input.key_pressed(Key::Escape)) {
            commands.push(Command::Leave);
        }
    }

    /// Draws a box for each digit over an invisible text field, and submits the last digit.
    fn show_digits(&mut self, ui: &mut Ui, is_new: bool, commands: &mut Vec<Command>) {
        let count = f32::from(DIGITS);
        let size = vec2(count * BOX_WIDTH + (count - 1.0) * BOX_GAP, BOX_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let response = ui
            .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.visuals_mut().text_cursor.stroke = Stroke::NONE;
                let field = TextEdit::singleline(&mut self.code)
                    .id(Id::unique("pairing code"))
                    .frame(Frame::NONE)
                    .text_color(Color32::TRANSPARENT)
                    .char_limit(usize::from(DIGITS))
                    .min_size(size);
                ui.add(field)
            })
            .inner;
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label("Code"));
        if is_new {
            response.request_focus();
        }
        if response.changed() {
            self.code.retain(|character| character.is_ascii_digit());
            if let Ok(code) = self.code.parse() {
                commands.push(Command::SubmitCode(code));
            }
        }

        let palette = Palette::of(ui);
        let mut digits = self.code.chars();
        for index in 0..DIGITS {
            let is_next = usize::from(index) == self.code.len() && response.has_focus();
            let offset = vec2(f32::from(index) * (BOX_WIDTH + BOX_GAP), 0.0);
            let digit = Rect::from_min_size(rect.min + offset, vec2(BOX_WIDTH, BOX_HEIGHT));
            ui.painter().rect(
                digit,
                CornerRadius::same(theme::CORNER_RADIUS),
                palette.fill,
                if is_next {
                    Stroke::new(OUTLINE_WIDTH, theme::ACCENT)
                } else {
                    ui.visuals().widgets.inactive.bg_stroke
                },
                StrokeKind::Inside,
            );
            if let Some(character) = digits.next() {
                let format = TextFormat {
                    coords: VariationCoords::new([("opsz", DIGIT_SIZE)]),
                    ..TextFormat::simple(theme::font(DIGIT_SIZE), palette.primary)
                };
                let job = LayoutJob::single_section(character.into(), format);
                let text = ui.painter().layout_job(job);
                widgets::lines(ui, digit, Align2::CENTER_CENTER, &[text]);
            }
        }
    }
}

/// Tells the user to wait.
fn progress(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}
