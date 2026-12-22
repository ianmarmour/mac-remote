//! The window.

mod clickpad;
mod devices;
mod icons;
mod keys;
mod pairing;
mod remote;
mod theme;
mod widgets;

use eframe::egui::{Align, CentralPanel, Context, Frame, Layout, Margin, RichText, Ui};

use crate::controller::{Command, Snapshot, Stage};
use keys::{KeyMode, RemoteKeys};
use pairing::PairingPrompt;
use remote::RemoteScreen;

/// The size of the window's content.
pub const WINDOW_SIZE: [f32; 2] = [320.0, 640.0];

/// Draws the window and collects what the user asks for.
#[derive(Debug, Default)]
pub struct Interface {
    /// The prompt for a pairing code.
    pairing: PairingPrompt,
    /// The remote.
    remote: RemoteScreen,
}

impl Interface {
    /// Prepares a window for the interface.
    pub fn new(ctx: &Context) -> Self {
        theme::apply(ctx);
        ctx.add_plugin(RemoteKeys::default());
        Self::default()
    }

    /// Draws the window, and returns what the user asks for.
    pub fn show(&mut self, ui: &mut Ui, snapshot: &Snapshot) -> Vec<Command> {
        let mut commands = Vec::new();
        let frame = Frame::new()
            .fill(theme::BACKGROUND)
            .inner_margin(Margin::same(theme::MARGIN));
        CentralPanel::default().frame(frame).show(ui, |ui| {
            if let Some(notice) = &snapshot.notice {
                ui.label(RichText::new(notice).color(theme::ATTENTION));
                ui.add_space(8.0);
            }
            if !matches!(snapshot.stage, Stage::Controlling(_)) {
                self.remote = RemoteScreen::default();
                ui.ctx().plugin::<RemoteKeys>().lock().mode = KeyMode::Interface;
            }
            match &snapshot.stage {
                Stage::Choosing => {
                    self.pairing = PairingPrompt::default();
                    devices::show(ui, &snapshot.devices, &mut commands);
                }
                Stage::Pairing { device, step } => {
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        self.pairing.show(ui, device, *step, &mut commands);
                    });
                }
                Stage::Controlling(remote) => self.remote.show(ui, remote, &mut commands),
            }
        });
        commands
    }
}

#[cfg(test)]
mod tests {
    use companion::{App, Button, ButtonState, PowerState, TextFocus, TouchPhase, TouchPoint};
    use eframe::egui::{Event, Key, Modifiers, Pos2, vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::controller::{Access, Link, ListedDevice, PairingStep, Remote};

    /// The time between two frames, in seconds.
    const FRAME_TIME: f32 = 0.05;
    /// The number of frames that lets the interface settle.
    const SETTLE_FRAMES: usize = 3;
    /// The number of frames after which `egui` no longer considers a press a click.
    const LONG_HOLD_FRAMES: usize = 30;

    /// Shows the interface without a controller.
    struct TestApp {
        /// The interface.
        interface: Interface,
        /// What the interface shows.
        snapshot: Snapshot,
        /// What the user asked for.
        commands: Vec<Command>,
    }

    impl eframe::App for TestApp {
        fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
            self.commands
                .extend(self.interface.show(ui, &self.snapshot));
        }
    }

    /// Drives the interface like a user.
    struct Window(Harness<'static, TestApp>);

    impl Window {
        /// Opens a window that shows a stage.
        fn open(stage: Stage) -> Self {
            let mut window = Self(
                Harness::builder()
                    .with_size(WINDOW_SIZE)
                    .with_step_dt(FRAME_TIME)
                    .build_eframe(|context| TestApp {
                        interface: Interface::new(&context.egui_ctx),
                        snapshot: Snapshot {
                            stage,
                            ..Snapshot::default()
                        },
                        commands: Vec::new(),
                    }),
            );
            window.settle();
            window
        }

        /// Opens a window that shows a connected remote after `change` was applied to it.
        fn remote(change: impl FnOnce(&mut Remote)) -> Self {
            let mut remote = Remote {
                device: "Living Room".into(),
                link: Link::Connected,
                power: Some(PowerState::Awake),
                text: TextFocus::Unfocused,
                apps: ["Music", "Photos", "TV"]
                    .map(|name| App {
                        id: name.into(),
                        name: name.to_owned(),
                    })
                    .into(),
            };
            change(&mut remote);
            Self::open(Stage::Controlling(remote))
        }

        /// Draws a few frames.
        fn settle(&mut self) {
            self.0.run_steps(SETTLE_FRAMES);
        }

        /// Changes what the interface shows.
        fn update(&mut self, change: impl FnOnce(&mut Snapshot)) {
            change(&mut self.0.state_mut().snapshot);
            self.settle();
        }

        /// Changes the state of the Apple TV.
        fn update_remote(&mut self, change: impl FnOnce(&mut Remote)) {
            self.update(|snapshot| match &mut snapshot.stage {
                Stage::Controlling(remote) => change(remote),
                _ => panic!("the window doesn't show a remote"),
            });
        }

        /// Clicks a control.
        fn click(&mut self, label: &str) {
            self.0.get_by_label(label).click();
            self.settle();
        }

        /// Returns the center of a control.
        fn center(&self, label: &str) -> Pos2 {
            self.0.get_by_label(label).rect().center()
        }

        /// Returns whether a control or text is visible.
        fn shows(&self, label: &str) -> bool {
            self.0.query_by_label_contains(label).is_some()
        }

        /// Types text into the focused text field.
        fn type_text(&mut self, text: &str) {
            self.0.event(Event::Text(text.to_owned()));
            self.settle();
        }

        /// Returns what the user asked for since the last call.
        fn commands(&mut self) -> Vec<Command> {
            self.settle();
            std::mem::take(&mut self.0.state_mut().commands)
        }
    }

    /// Returns the commands that press or release a button.
    fn press(button: Button) -> Command {
        Command::Button(button, ButtonState::Pressed)
    }

    /// Returns the command that releases a button.
    fn release(button: Button) -> Command {
        Command::Button(button, ButtonState::Released)
    }

    #[test]
    fn controls_press_their_buttons() {
        let mut window = Window::remote(|_| {});
        for (label, button) in [
            ("Up", Button::Up),
            ("Down", Button::Down),
            ("Left", Button::Left),
            ("Right", Button::Right),
            ("Select", Button::Select),
            ("Back", Button::Back),
            ("Home", Button::Home),
            ("Play or Pause", Button::PlayPause),
            ("Volume Down", Button::VolumeDown),
            ("Volume Up", Button::VolumeUp),
        ] {
            window.click(label);
            assert_eq!(
                window.commands(),
                [press(button), release(button)],
                "{label}"
            );
            window.0.get_by_label(label).click_accesskit();
            assert_eq!(
                window.commands(),
                [press(button), release(button)],
                "{label}"
            );
        }
    }

    #[test]
    fn holding_a_control_holds_its_button() {
        let mut window = Window::remote(|_| {});
        for (label, button) in [
            ("Up", Button::Up),
            ("Back", Button::Back),
            ("Volume Up", Button::VolumeUp),
        ] {
            let position = window.center(label);
            window.0.drag_at(position);
            window.0.run_steps(LONG_HOLD_FRAMES);
            assert_eq!(window.commands(), [press(button)], "{label}");
            window.0.drop_at(position);
            assert_eq!(window.commands(), [release(button)], "{label}");
        }
    }

    #[test]
    fn dragging_on_the_clickpad_swipes() {
        let mut window = Window::remote(|_| {});
        let start = window.center("Select");
        window.0.drag_at(start);
        window.0.step();
        window.0.hover_at(start + vec2(0.0, 60.0));
        window.0.step();
        window.0.hover_at(start + vec2(0.0, 600.0));
        window.0.step();
        window.0.drop_at(start + vec2(0.0, 600.0));
        let point = |y| TouchPoint::from_fractions(0.5, y);
        assert_eq!(
            window.commands(),
            [
                Command::Touch(TouchPhase::Began, point(0.5)),
                Command::Touch(TouchPhase::Moved, point(0.75)),
                Command::Touch(TouchPhase::Moved, point(1.0)),
                Command::Touch(TouchPhase::Ended, point(1.0)),
            ]
        );
    }

    #[test]
    fn keys_press_buttons() {
        let mut window = Window::remote(|_| {});
        for (key, button) in [
            (Key::ArrowUp, Button::Up),
            (Key::ArrowDown, Button::Down),
            (Key::ArrowLeft, Button::Left),
            (Key::ArrowRight, Button::Right),
            (Key::Enter, Button::Select),
            (Key::Escape, Button::Back),
            (Key::Backspace, Button::Back),
            (Key::H, Button::Home),
            (Key::Space, Button::PlayPause),
            (Key::Minus, Button::VolumeDown),
            (Key::Equals, Button::VolumeUp),
        ] {
            window.0.key_down(key);
            window.settle();
            // The key repeats.
            window.0.key_down(key);
            assert_eq!(window.commands(), [press(button)], "{key:?}");
            window.0.key_up(key);
            assert_eq!(window.commands(), [release(button)], "{key:?}");
        }
        window.0.key_press_modifiers(Modifiers::COMMAND, Key::H);
        assert_eq!(window.commands(), []);
    }

    #[test]
    fn leaving_the_window_releases_held_buttons() {
        let mut window = Window::remote(|_| {});
        window.0.key_down(Key::ArrowUp);
        window.settle();
        window.0.event(Event::WindowFocused(false));
        window.settle();
        window.0.key_up(Key::ArrowUp);
        assert_eq!(window.commands(), [press(Button::Up), release(Button::Up)]);
    }

    #[test]
    fn typing_replaces_the_focused_text() {
        let mut window = Window::remote(|_| {});
        window.update_remote(|remote| remote.text = TextFocus::Focused("Te".to_owned()));
        window.0.key_press(Key::End);
        window.type_text("d");
        window.0.key_press(Key::Space);
        window.type_text(" ");
        let texts = ["Ted", "Ted "].map(|text| Command::SetText(text.to_owned()));
        assert_eq!(window.commands(), texts);

        // The Apple TV lags behind.
        window.update_remote(|remote| remote.text = TextFocus::Focused("Ted".to_owned()));
        window.type_text("L");
        assert_eq!(window.commands(), [Command::SetText("Ted L".to_owned())]);

        // Return gives the keyboard back to the remote.
        window.0.key_press(Key::Enter);
        assert_eq!(window.commands(), []);
        window.0.key_press(Key::Enter);
        assert_eq!(
            window.commands(),
            [press(Button::Select), release(Button::Select)]
        );

        window.update_remote(|remote| remote.text = TextFocus::Unfocused);
        assert!(!window.shows("Type on Apple TV"));
    }

    #[test]
    fn apps_can_be_searched_and_launched() {
        let mut window = Window::remote(|_| {});
        window.click("Apps");
        assert!(window.shows("Music") && window.shows("Photos"));
        window.click("Search");
        window.type_text("pho");
        assert!(!window.shows("Music"));
        window.click("Photos");
        assert_eq!(window.commands(), [Command::Launch("Photos".into())]);
        assert!(window.shows("Select"));
    }

    #[test]
    fn the_power_button_follows_the_power_state() {
        let mut window = Window::remote(|_| {});
        window.click("Sleep");
        assert_eq!(window.commands(), [release(Button::Sleep)]);
        window.update_remote(|remote| remote.power = Some(PowerState::Asleep));
        assert!(window.shows("Asleep"));
        window.click("Wake Up");
        assert_eq!(window.commands(), [release(Button::Wake)]);
    }

    #[test]
    fn an_outage_disables_everything_but_leaving() {
        let mut window = Window::remote(|remote| remote.link = Link::Reconnecting);
        window.click("Home");
        window.click("Up");
        window.click("Sleep");
        window.0.key_press(Key::ArrowUp);
        assert_eq!(window.commands(), []);
        window.click("Living Room, Reconnecting…. Show all Apple TVs");
        assert_eq!(window.commands(), [Command::Leave]);
    }

    #[test]
    fn the_last_digit_submits_the_code() {
        let mut window = Window::open(Stage::Pairing {
            device: "Living Room".into(),
            step: PairingStep::Requesting,
        });
        assert!(window.shows("Pair with Living Room"));
        window.update(|snapshot| {
            snapshot.stage = Stage::Pairing {
                device: "Living Room".into(),
                step: PairingStep::AwaitingCode,
            }
        });
        for text in ["1", "x", "2", "3"] {
            window.type_text(text);
        }
        assert_eq!(window.commands(), []);
        window.type_text("4");
        let submit = Command::SubmitCode("1234".parse().unwrap());
        assert_eq!(window.commands(), [submit]);
        window.click("Cancel");
        assert_eq!(window.commands(), [Command::Leave]);
    }

    #[test]
    fn devices_can_be_selected() {
        let mut window = Window::open(Stage::Choosing);
        assert!(window.shows("Local Network"));
        window.update(|snapshot| {
            snapshot.notice = Some("Something happened.".to_owned());
            snapshot.devices = [("Bedroom", Access::Restricted), ("Den", Access::Paired)]
                .map(|(name, access)| ListedDevice {
                    name: name.into(),
                    model: "Apple TV",
                    access,
                })
                .into();
        });
        assert!(window.shows("Something happened."));
        window.click("Bedroom");
        assert_eq!(window.commands(), []);
        window.click("Den");
        assert_eq!(window.commands(), [Command::Select("Den".into())]);
    }
}
