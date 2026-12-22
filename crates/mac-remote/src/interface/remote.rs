//! The remote for the connected Apple TV.

use companion::{Button, ButtonState, PowerState, TextFocus};
use eframe::egui::{
    Align, CornerRadius, Id, Layout, Rect, Response, RichText, ScrollArea, Sense, StrokeKind,
    TextEdit, Ui, pos2, vec2,
};

use super::{
    clickpad::Clickpad,
    icons::Icon,
    keys::{KeyMode, RemoteKeys},
    theme,
    widgets::{self, Hold},
};
use crate::controller::{Command, Link, Remote};

/// The height of the bar with the Apple TV's name.
const HEADER_HEIGHT: f32 = 44.0;
/// The diameter of the button that controls the power.
const POWER_DIAMETER: f32 = 40.0;
/// The size of the symbol that leads back to the list.
const LEAVE_ICON_SIZE: f32 = 14.0;
/// The diameter of the light that shows the state of the connection.
const LIGHT_DIAMETER: f32 = 8.0;
/// The diameter of the buttons below the clickpad.
const BUTTON_DIAMETER: f32 = 64.0;
/// The distance between the buttons below the clickpad.
const BUTTON_GAP: f32 = 24.0;
/// The size of the control for the volume.
const VOLUME_SIZE: [f32; 2] = [240.0, 52.0];
/// The size of the symbols on the control for the volume.
const VOLUME_ICON_SIZE: f32 = 18.0;
/// The height of the buttons that switch between the remote and the apps.
const TAB_HEIGHT: f32 = 36.0;
/// The distance between groups of controls.
const GROUP_GAP: f32 = 18.0;

/// The part of the remote that is visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    /// The buttons.
    #[default]
    Remote,
    /// The installed apps.
    Apps,
}

/// The remote, which remembers what is only relevant on this Mac.
#[derive(Debug, Default)]
pub struct RemoteScreen {
    /// The part that is visible.
    tab: Tab,
    /// The clickpad.
    clickpad: Clickpad,
    /// The button that the pointer holds, other than on the clickpad.
    pointer: Option<Button>,
    /// The text field for the Apple TV.
    text: TextMirror,
    /// The text to search the apps for.
    search: String,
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
        let held = self.apply_keys(ui, is_connected, commands);
        show_header(ui, remote, commands);
        ui.add_space(GROUP_GAP);
        let tabs_height = TAB_HEIGHT + GROUP_GAP;
        let content = vec2(ui.available_width(), ui.available_height() - tabs_height);
        ui.allocate_ui_with_layout(content, Layout::top_down(Align::Center), |ui| {
            ui.set_min_size(content);
            ui.add_enabled_ui(is_connected, |ui| match self.tab {
                Tab::Remote => self.show_buttons(ui, remote, &held, commands),
                Tab::Apps => self.show_apps(ui, remote, commands),
            });
        });
        self.show_tabs(ui);
    }

    /// Sends what the keyboard did, and returns the buttons it holds.
    fn apply_keys(&self, ui: &Ui, is_connected: bool, commands: &mut Vec<Command>) -> Vec<Button> {
        let plugin = ui.ctx().plugin::<RemoteKeys>();
        let mut keys = plugin.lock();
        keys.mode = match self.tab {
            Tab::Remote => KeyMode::Remote,
            Tab::Apps => KeyMode::Interface,
        };
        let changes = keys.take_changes();
        if is_connected {
            let changes = changes.into_iter();
            commands.extend(changes.map(|(button, state)| Command::Button(button, state)));
        }
        keys.held_buttons()
    }

    /// Draws the buttons.
    fn show_buttons(
        &mut self,
        ui: &mut Ui,
        remote: &Remote,
        held: &[Button],
        commands: &mut Vec<Command>,
    ) {
        self.clickpad.show(ui, held, commands);
        ui.add_space(GROUP_GAP);

        let buttons = [
            (Button::Back, Icon::Left, "Back"),
            (Button::Home, Icon::Television, "Home"),
            (Button::PlayPause, Icon::PlayPause, "Play or Pause"),
        ];
        let width = 3.0 * BUTTON_DIAMETER + 2.0 * BUTTON_GAP;
        ui.allocate_ui_with_layout(
            vec2(width, BUTTON_DIAMETER),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = BUTTON_GAP;
                for (button, icon, label) in buttons {
                    let hold = hold(held, button);
                    let response = widgets::round_button(ui, icon, label, BUTTON_DIAMETER, hold);
                    self.hold(ui, button, &response, commands);
                }
            },
        );
        ui.add_space(GROUP_GAP);
        self.show_volume(ui, held, commands);
        ui.add_space(GROUP_GAP);
        self.text.show(ui, &remote.text, commands);
    }

    /// Draws one control with a half for each direction of the volume.
    fn show_volume(&mut self, ui: &mut Ui, held: &[Button], commands: &mut Vec<Command>) {
        let (rect, _) = ui.allocate_exact_size(VOLUME_SIZE.into(), Sense::hover());
        let (left, right) = rect.split_left_right_at_fraction(0.5);
        let radius = VOLUME_SIZE[1] / 2.0;
        let halves = [
            (Button::VolumeDown, Icon::Minus, "Volume Down", left, -1.0),
            (Button::VolumeUp, Icon::Plus, "Volume Up", right, 1.0),
        ];
        for (button, icon, label, half, side) in halves {
            let response = ui.interact(half, ui.scope_id().with(label), widgets::HOLDABLE);
            // The half reaches under the other one, whose corners are square there.
            let radius = radius as u8;
            let corners = if side < 0.0 {
                CornerRadius {
                    nw: radius,
                    sw: radius,
                    ne: 0,
                    se: 0,
                }
            } else {
                CornerRadius {
                    ne: radius,
                    se: radius,
                    nw: 0,
                    sw: 0,
                }
            };
            ui.painter().rect(
                half,
                corners,
                widgets::fill(&response, hold(held, button)),
                widgets::outline(&response),
                StrokeKind::Inside,
            );
            let position = half.center() + vec2(side * half.width() / 4.0, 0.0);
            icon.paint(ui.painter(), position, VOLUME_ICON_SIZE, theme::PRIMARY);
            widgets::describe(ui, &response, label);
            self.hold(ui, button, &response, commands);
        }
        Icon::Speaker.paint(
            ui.painter(),
            rect.center(),
            VOLUME_ICON_SIZE,
            theme::SECONDARY,
        );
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

    /// Draws the installed apps that match the search.
    fn show_apps(&mut self, ui: &mut Ui, remote: &Remote, commands: &mut Vec<Command>) {
        text_field(ui, &mut self.search, "Search");
        let search = self.search.trim().to_lowercase();
        ScrollArea::vertical().show(ui, |ui| {
            for app in &remote.apps {
                if app.name.to_lowercase().contains(&search)
                    && widgets::row(ui, &app.name, None, None).clicked()
                {
                    commands.push(Command::Launch(app.id.clone()));
                    self.tab = Tab::Remote;
                    self.search.clear();
                    break;
                }
            }
        });
    }

    /// Draws the buttons that switch between the remote and the apps.
    fn show_tabs(&mut self, ui: &mut Ui) {
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            let size = vec2(ui.available_width(), TAB_HEIGHT);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.columns(2, |columns| {
                    let tabs = [(Tab::Remote, "Remote"), (Tab::Apps, "Apps")];
                    for (ui, (tab, label)) in columns.iter_mut().zip(tabs) {
                        ui.vertical_centered_justified(|ui| {
                            if ui.selectable_label(self.tab == tab, label).clicked() {
                                self.tab = tab;
                            }
                        });
                    }
                });
            });
        });
    }
}

/// Draws the bar with the Apple TV's name and power button.
fn show_header(ui: &mut Ui, remote: &Remote, commands: &mut Vec<Command>) {
    let size = vec2(ui.available_width(), HEADER_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        let (label, button) = match remote.power {
            Some(PowerState::Asleep) => ("Wake Up", Button::Wake),
            _ => ("Sleep", Button::Sleep),
        };
        ui.add_enabled_ui(remote.link == Link::Connected, |ui| {
            let icon = Icon::Power;
            if widgets::round_button(ui, icon, label, POWER_DIAMETER, Hold::Released).clicked() {
                // tvOS reacts when these buttons are released.
                commands.push(Command::Button(button, ButtonState::Released));
            }
        });
        if show_device(ui, remote).clicked() {
            commands.push(Command::Leave);
        }
    });
}

/// Adds a button with the name and state of the Apple TV, which leads back to the list.
fn show_device(ui: &mut Ui, remote: &Remote) -> Response {
    let (status, color) = match (remote.link, remote.power) {
        (Link::Connecting, _) => ("Connecting…", theme::ATTENTION),
        (Link::Reconnecting, _) => ("Reconnecting…", theme::ATTENTION),
        (Link::Connected, Some(PowerState::Asleep)) => ("Asleep", theme::SECONDARY),
        (Link::Connected, _) => ("Connected", theme::GOOD),
    };
    let name = remote.device.to_string();
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
    let fill = if response.hovered() {
        theme::SURFACE
    } else {
        theme::BACKGROUND
    };
    let corners = CornerRadius::same(theme::CORNER_RADIUS);
    let outline = widgets::outline(&response);
    let painter = ui.painter();
    painter.rect(rect, corners, fill, outline, StrokeKind::Inside);
    let icon = pos2(rect.left() + LEAVE_ICON_SIZE, rect.center().y);
    Icon::Left.paint(painter, icon, LEAVE_ICON_SIZE, theme::SECONDARY);
    let light = pos2(rect.right() - 2.0 * LIGHT_DIAMETER, rect.center().y);
    painter.circle_filled(light, LIGHT_DIAMETER / 2.0, color);
    let text = Rect::from_min_max(
        pos2(icon.x + LEAVE_ICON_SIZE, rect.top()),
        pos2(light.x - LIGHT_DIAMETER, rect.bottom()),
    );
    widgets::lines(ui, text, &name, Some(status));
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

/// Adds a text field as wide as the window. The hint also describes it to assistive technology.
fn text_field(ui: &mut Ui, text: &mut String, hint: &'static str) -> Response {
    let field = TextEdit::singleline(text)
        .id(Id::unique(hint))
        .hint_text(RichText::new(hint).color(theme::SECONDARY))
        .margin(vec2(12.0, 9.0))
        .desired_width(f32::INFINITY);
    let response = ui.add(field);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(hint));
    response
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
    /// Draws the text field while the Apple TV has one.
    fn show(&mut self, ui: &mut Ui, focus: &TextFocus, commands: &mut Vec<Command>) {
        let TextFocus::Focused(reported) = focus else {
            self.seen = None;
            return;
        };
        let has_appeared = self.seen.is_none();
        let hint = "Type on Apple TV";
        let is_editing = ui.memory(|memory| memory.has_focus(Id::unique(hint)));
        if self.seen.as_ref() != Some(reported) {
            if has_appeared || !is_editing {
                self.text.clone_from(reported);
            }
            self.seen = Some(reported.clone());
        }
        let response = text_field(ui, &mut self.text, hint);
        if has_appeared {
            response.request_focus();
        }
        if response.changed() {
            commands.push(Command::SetText(self.text.clone()));
        }
    }
}
