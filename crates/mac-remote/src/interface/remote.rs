//! The remote for the connected Apple TV.

use companion::{Button, ButtonState, PowerState, TextFocus};
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Rect, Response, RichText, Sense,
    StrokeKind, TextEdit, Ui, UiBuilder, vec2,
};

use super::{
    clickpad::{self, Clickpad},
    glass::{self, Pane},
    icons::Icon,
    keys::{KeyMode, RemoteKeys},
    theme::{self, GAP, Palette},
    widgets::{self, Hold},
};
use crate::controller::{Command, Link, Remote};

/// The height of the glass with the Apple TV's name, and of the button that controls the power.
const HEADER_HEIGHT: f32 = 40.0;
/// The distance between the content of the glass with the name and its edge.
const NAME_PADDING: f32 = 14.0;
/// The size of the symbol that leads to the list.
const LIST_ICON_SIZE: f32 = 10.0;
/// The diameter of the light that shows the state of the connection.
const LIGHT_DIAMETER: f32 = 7.0;
/// The distance between the light, the name, and the symbol.
const NAME_GAP: f32 = 7.0;
/// The diameter of the button in the middle of the row below the clickpad.
const MIDDLE_DIAMETER: f32 = 64.0;
/// The diameter of the buttons at the sides of the row below the clickpad.
const SIDE_DIAMETER: f32 = 52.0;
/// The height of the control for the volume.
const VOLUME_HEIGHT: f32 = 40.0;
/// The size of the symbols on the control for the volume.
const VOLUME_ICON_SIZE: f32 = 15.0;
/// The distance between the ends of the control for the volume and its symbols, which are below the
/// buttons at the sides.
const VOLUME_ICON_DISTANCE: f32 = SIDE_DIAMETER / 2.0;
/// The distance between the edge of the control for the volume and the highlight around a symbol.
const VOLUME_HIGHLIGHT_INSET: f32 = 4.0;
/// The height of the text field.
const TEXT_HEIGHT: f32 = 36.0;
/// How far the text field moves while it appears.
const TEXT_SLIDE: f32 = 8.0;

/// The remote, which remembers what is only relevant on this Mac.
#[derive(Debug, Default)]
pub struct RemoteScreen {
    /// The clickpad.
    clickpad: Clickpad,
    /// The button that the pointer holds, other than on the clickpad.
    pointer: Option<Button>,
    /// The text field for the Apple TV.
    text: TextMirror,
}

impl RemoteScreen {
    /// Draws the remote.
    pub fn show(&mut self, ui: &mut Ui, remote: &Remote, commands: &mut Vec<Command>) {
        let is_connected = remote.link == Link::Connected;
        if !is_connected {
            // The Apple TV released every button when the connection closed.
            self.clickpad = Clickpad::default();
            self.pointer = None;
        }
        let held = apply_keys(ui, is_connected, commands);
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        show_header(ui, remote, commands);
        ui.add_enabled_ui(is_connected, |ui| {
            self.clickpad.show(ui, &held, commands);
            self.show_buttons(ui, &held, commands);
            self.show_volume(ui, &held, commands);
            self.text.show(ui, &remote.text, commands);
        });
    }

    /// Draws the row of buttons below the clickpad, which ends where the clickpad does.
    fn show_buttons(&mut self, ui: &mut Ui, held: &[Button], commands: &mut Vec<Command>) {
        let buttons = [
            (
                Button::PlayPause,
                Icon::PlayPause,
                "Play or Pause",
                SIDE_DIAMETER,
            ),
            (Button::Back, Icon::Left, "Back", MIDDLE_DIAMETER),
            (Button::Home, Icon::Television, "Home", SIDE_DIAMETER),
        ];
        let size = vec2(clickpad::SIZE, MIDDLE_DIAMETER);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
            let diameters: f32 = buttons.iter().map(|(.., diameter)| diameter).sum();
            ui.spacing_mut().item_spacing.x = (clickpad::SIZE - diameters) / 2.0;
            for (button, icon, label, diameter) in buttons {
                let hold = hold(held, button);
                let response = widgets::round_button(ui, icon, label, diameter, hold);
                self.hold(ui, button, &response, commands);
            }
        });
    }

    /// Draws one control with a half for each direction of the volume.
    fn show_volume(&mut self, ui: &mut Ui, held: &[Button], commands: &mut Vec<Command>) {
        let size = vec2(clickpad::SIZE, VOLUME_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let (left, right) = rect.split_left_right_at_fraction(0.5);
        let halves = [
            (Button::VolumeDown, Icon::Minus, "Volume Down", left),
            (Button::VolumeUp, Icon::Plus, "Volume Up", right),
        ]
        .map(|(button, icon, label, half)| {
            let response = ui.interact(half, ui.scope_id().with(label), widgets::HOLDABLE);
            widgets::describe(ui, &response, label);
            self.hold(ui, button, &response, commands);
            (icon, response, hold(held, button))
        });
        let is_held = halves
            .iter()
            .any(|(_, response, hold)| widgets::is_held(response, *hold));
        let pane = Pane {
            id: Id::unique("volume"),
            rect,
            radius: VOLUME_HEIGHT / 2.0,
            opacity: 1.0,
        };
        glass::control(ui, pane, is_held, |ui| {
            let ends = rect.shrink2(vec2(VOLUME_ICON_DISTANCE, 0.0));
            let positions = [ends.left_center(), ends.right_center()];
            for ((icon, response, hold), position) in halves.into_iter().zip(positions) {
                let radius = VOLUME_HEIGHT / 2.0 - VOLUME_HIGHLIGHT_INSET;
                let width = 2.0 * (VOLUME_ICON_DISTANCE - VOLUME_HIGHLIGHT_INSET);
                ui.painter().rect(
                    Rect::from_center_size(position, vec2(width, 2.0 * radius)),
                    CornerRadius::same(radius as u8),
                    widgets::highlight(ui, &response, hold),
                    widgets::outline(&response),
                    StrokeKind::Inside,
                );
                icon.paint(ui, position, VOLUME_ICON_SIZE);
            }
            let color = Palette::of(ui).secondary;
            Icon::Speaker.paint_in(ui, rect.center(), VOLUME_ICON_SIZE, color);
        });
    }

    /// Holds a button on the Apple TV for as long as the pointer holds a control.
    fn hold(&mut self, ui: &Ui, button: Button, response: &Response, commands: &mut Vec<Command>) {
        let is_down = response.is_pointer_button_down_on()
            && ui.is_enabled()
            && ui.input(|input| input.focused);
        let was_down = self.pointer == Some(button);
        if is_down != was_down {
            self.pointer = is_down.then_some(button);
            let state = if is_down {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            };
            commands.push(Command::Button(button, state));
        } else if response.clicked() {
            // The pointer went down and up between two frames, or there was no pointer.
            commands.push(Command::Button(button, ButtonState::Pressed));
            commands.push(Command::Button(button, ButtonState::Released));
        }
    }
}

/// Sends what the keyboard did, and returns the buttons it holds.
fn apply_keys(ui: &Ui, is_connected: bool, commands: &mut Vec<Command>) -> Vec<Button> {
    let plugin = ui.ctx().plugin::<RemoteKeys>();
    let mut keys = plugin.lock();
    keys.mode = KeyMode::Remote;
    let changes = keys.take_changes();
    if is_connected {
        let changes = changes.into_iter();
        commands.extend(changes.map(|(button, state)| Command::Button(button, state)));
    }
    keys.held_buttons()
}

/// Draws the Apple TV's name and the power button.
fn show_header(ui: &mut Ui, remote: &Remote, commands: &mut Vec<Command>) {
    ui.horizontal(|ui| {
        if show_device(ui, remote).clicked() {
            commands.push(Command::Leave);
        }
        let (label, button) = match remote.power {
            Some(PowerState::Asleep) => ("Wake Up", Button::Wake),
            _ => ("Sleep", Button::Sleep),
        };
        ui.add_enabled_ui(remote.link == Link::Connected, |ui| {
            let icon = Icon::Power;
            if widgets::round_button(ui, icon, label, HEADER_HEIGHT, Hold::Released).clicked() {
                // tvOS reacts when these buttons are released.
                commands.push(Command::Button(button, ButtonState::Released));
            }
        });
    });
}

/// Adds a button with the name and state of the Apple TV, which leads to the list.
fn show_device(ui: &mut Ui, remote: &Remote) -> Response {
    let (status, color) = match (remote.link, remote.power) {
        (Link::Connecting, _) => ("Connecting…", theme::ATTENTION),
        (Link::Reconnecting, _) => ("Reconnecting…", theme::ATTENTION),
        (Link::Connected, Some(PowerState::Asleep)) => ("Asleep", Palette::of(ui).secondary),
        (Link::Connected, _) => ("Connected", theme::GOOD),
    };
    let size = vec2(clickpad::SIZE - GAP - HEADER_HEIGHT, HEADER_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let radius = HEADER_HEIGHT / 2.0;
    let name = remote.device.to_string();
    let pane = Pane {
        id: Id::unique("name"),
        rect,
        radius,
        opacity: 1.0,
    };
    let is_held = widgets::is_held(&response, Hold::Released);
    glass::control(ui, pane, is_held, |ui| {
        ui.painter().rect(
            rect,
            CornerRadius::same(radius as u8),
            widgets::highlight(ui, &response, Hold::Released),
            widgets::outline(&response),
            StrokeKind::Inside,
        );
        let around = LIGHT_DIAMETER + LIST_ICON_SIZE + 2.0 * NAME_GAP;
        let room = rect.width() - 2.0 * NAME_PADDING - around;
        let mut lines = vec![widgets::title(ui, &name, room)];
        // The light is enough when everything works.
        if color != theme::GOOD {
            lines.push(widgets::detail_line(ui, status, room));
        }
        let width = lines.iter().map(|line| line.size().x).fold(0.0, f32::max);
        let text = Rect::from_center_size(rect.center(), vec2(width, rect.height()));
        widgets::lines(ui, text, Align2::CENTER_CENTER, &lines);
        let light = text.left_center() - vec2(NAME_GAP + LIGHT_DIAMETER / 2.0, 0.0);
        ui.painter()
            .circle_filled(light, LIGHT_DIAMETER / 2.0, color);
        let icon = text.right_center() + vec2(NAME_GAP + LIST_ICON_SIZE / 2.0, 0.0);
        Icon::Right.paint_in(ui, icon, LIST_ICON_SIZE, Palette::of(ui).secondary);
    });
    let description = format!("{name}, {status}. Show all Apple TVs");
    widgets::describe(ui, &response, &description);
    response
}

/// Returns whether keys hold a button.
fn hold(held: &[Button], button: Button) -> Hold {
    if held.contains(&button) {
        Hold::Held
    } else {
        Hold::Released
    }
}

/// A text field that follows the focused one on the Apple TV.
#[derive(Debug, Default)]
struct TextMirror {
    /// The text on this Mac, which is ahead of the Apple TV while the user types.
    text: String,
    /// What the Apple TV reported last.
    seen: Option<String>,
}

impl TextMirror {
    /// What the empty text field shows, which also describes it to assistive technology.
    const HINT: &str = "Type on Apple TV";

    /// Draws the text field while the Apple TV has one. It fades out afterwards.
    fn show(&mut self, ui: &mut Ui, focus: &TextFocus, commands: &mut Vec<Command>) {
        let id = Id::unique(Self::HINT);
        let is_shown = matches!(focus, TextFocus::Focused(_));
        let visibility = theme::visibility(ui, id, is_shown);
        if is_shown || visibility > 0.0 {
            let size = vec2(clickpad::SIZE, TEXT_HEIGHT);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let rect = rect.translate(vec2(0.0, (visibility - 1.0) * TEXT_SLIDE));
            glass::lay(
                ui,
                Pane {
                    id,
                    rect,
                    radius: TEXT_HEIGHT / 2.0,
                    opacity: visibility,
                },
            );
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                ui.multiply_opacity(visibility);
                self.show_text(ui, id, focus, commands);
            });
        }
        if !is_shown {
            self.seen = None;
        }
    }

    /// Draws the text, which can be edited while the Apple TV has a text field.
    fn show_text(&mut self, ui: &mut Ui, id: Id, focus: &TextFocus, commands: &mut Vec<Command>) {
        let rect = ui.max_rect().shrink2(vec2(NAME_PADDING, 0.0));
        let TextFocus::Focused(reported) = focus else {
            let text = widgets::body(ui, &self.text, rect.width());
            widgets::lines(ui, rect, Align2::LEFT_CENTER, &[text]);
            return;
        };
        let has_appeared = self.seen.is_none();
        let is_editing = ui.memory(|memory| memory.has_focus(id));
        if self.seen.as_ref() != Some(reported) {
            if has_appeared || !is_editing {
                self.text.clone_from(reported);
            }
            self.seen = Some(reported.clone());
        }
        let hint = RichText::new(Self::HINT).color(Palette::of(ui).secondary);
        let field = TextEdit::singleline(&mut self.text)
            .id(id)
            .hint_text(hint)
            .frame(Frame::NONE)
            .background_color(Color32::TRANSPARENT)
            .align(Align2::LEFT_CENTER);
        let response = ui.put(rect, field);
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_label(Self::HINT));
        if has_appeared {
            response.request_focus();
        }
        if response.changed() {
            commands.push(Command::SetText(self.text.clone()));
        }
    }
}
