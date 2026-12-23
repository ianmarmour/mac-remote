//! The window.

mod clickpad;
mod devices;
mod glass;
mod icons;
mod keys;
mod offer;
mod pairing;
mod remote;
mod spring;
mod theme;
mod widgets;

use std::time::{Duration, Instant};

use companion::TextFocus;
use eframe::egui::{Align, CentralPanel, Context, Frame, Layout, Margin, RichText, Ui};
use tracing::info;

use crate::{
    controller::{Command, Snapshot, Stage},
    panel::{Fade, Visibility},
};
use glass::Panes;
use keys::{KeyMode, RemoteKeys};
use pairing::PairingPrompt;
use remote::RemoteScreen;

pub use glass::Pane;
pub use theme::{Appearance, Contrast, Glass, Motion};

/// The distance between the glass and the edge of the window, which leaves room for glass that grows.
/// The edge touches the menu bar.
const MARGIN: i8 = 10;
/// The largest size of the window, which is transparent around the glass.
pub const WINDOW_SIZE: [f32; 2] = [clickpad::SIZE + 2.0 * MARGIN as f32, 548.0];

/// Draws the window and collects what the user asks for.
#[derive(Debug, Default)]
pub struct Interface {
    /// The prompt for a pairing code.
    pairing: PairingPrompt,
    /// The remote.
    remote: RemoteScreen,
    /// How the system wants the window to look.
    appearance: Appearance,
    /// The height of a window that fits the last frame.
    height: f32,
    /// How the window disappears.
    fade: Fade,
}

impl Interface {
    /// Prepares a window for the interface.
    pub fn new(ctx: &Context) -> Self {
        theme::prepare(ctx);
        ctx.add_plugin(RemoteKeys::default());
        ctx.add_plugin(Panes::default());
        Self::default()
    }

    /// Follows how the system wants the window to look.
    pub fn follow(&mut self, ctx: &Context, appearance: Appearance) {
        if self.appearance != appearance {
            info!(?appearance, "appearance changed");
            self.appearance = appearance;
            theme::apply(ctx, appearance);
        }
    }

    /// Returns the glass that the system must draw under the last frame.
    pub fn panes(&self, ctx: &Context) -> Vec<Pane> {
        glass::take(ctx)
    }

    /// Returns the height of a window that fits the last frame.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// Returns how opaque the window is, from 0 to 1. It fades when it should no longer be visible.
    pub fn opacity(&mut self, ctx: &Context, visibility: Visibility, now: Instant) -> f32 {
        let duration = Duration::from_secs_f32(theme::animation_time(ctx));
        self.fade = self.fade.after(visibility, duration, now);
        if matches!(self.fade, Fade::Fading(_)) {
            ctx.request_repaint();
        }
        self.fade.opacity(duration, now)
    }

    /// Returns whether the user just clicked next to the glass of the last frame.
    pub fn is_missed(&self, ctx: &Context, panes: &[Pane]) -> bool {
        let click = ctx.input(|input| {
            let pointer = &input.pointer;
            pointer.any_pressed().then(|| pointer.interact_pos())
        });
        // Round controls also react to a click between their edge and the square around them.
        click.flatten().is_some_and(|position| {
            !ctx.egui_is_using_pointer() && !panes.iter().any(|pane| pane.contains(position))
        })
    }

    /// Draws the window, and returns what the user asks for.
    pub fn show(&mut self, ui: &mut Ui, snapshot: &Snapshot) -> Vec<Command> {
        let mut commands = Vec::new();
        // An earlier pass for the same frame may have left some.
        glass::take(ui.ctx());
        let margin = Margin::same(MARGIN);
        let panel = CentralPanel::default().frame(Frame::NONE.inner_margin(margin));
        panel.show(ui, |ui| {
            // The window may be smaller until it fits this frame.
            ui.set_max_height(WINDOW_SIZE[1] - margin.sum().y);
            let content = ui.scope(|ui| self.show_stage(ui, snapshot, &mut commands));
            self.height = (content.response.rect.bottom() + margin.bottomf()).ceil();
        });
        commands
    }

    /// Draws what the controller does.
    fn show_stage(&mut self, ui: &mut Ui, snapshot: &Snapshot, commands: &mut Vec<Command>) {
        if !matches!(snapshot.stage, Stage::Controlling(_)) {
            self.remote = RemoteScreen::default();
            ui.ctx().plugin::<RemoteKeys>().lock().mode = KeyMode::Interface;
        }
        match &snapshot.stage {
            Stage::Choosing => {
                self.pairing = PairingPrompt::default();
                glass::card(ui, "devices", |ui| {
                    show_notice(ui, snapshot);
                    devices::show(ui, &snapshot.devices, commands);
                });
            }
            Stage::Pairing { device, step } => {
                glass::card(ui, "pairing", |ui| {
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        show_notice(ui, snapshot);
                        self.pairing.show(ui, device, *step, commands);
                    });
                });
            }
            Stage::Controlling(remote) => {
                self.remote.show(ui, remote, commands);
                // A text field or a notice needs the place more.
                let has_place = remote.text == TextFocus::Unfocused && snapshot.notice.is_none();
                offer::show(ui, snapshot.offers_login && has_place, commands);
                if snapshot.notice.is_some() {
                    glass::card(ui, "notice", |ui| show_notice(ui, snapshot));
                }
            }
        }
    }
}

/// Tells the user about a problem, if there is one.
fn show_notice(ui: &mut Ui, snapshot: &Snapshot) {
    if let Some(notice) = &snapshot.notice {
        ui.label(RichText::new(notice).color(theme::ATTENTION));
    }
}

#[cfg(test)]
mod tests {
    use companion::{Button, ButtonState, PowerState, TouchPhase, TouchPoint};
    use eframe::egui::{Event, Key, Modifiers, Pos2, Rangef, Rect, pos2, vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::controller::{Access, AtLogin, Link, ListedDevice, PairingStep, Remote};

    /// The time between two frames, in seconds.
    const FRAME_TIME: f32 = 0.05;
    /// The number of frames that lets the interface settle.
    const SETTLE_FRAMES: usize = 6;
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
        /// The glass under the last frame.
        panes: Vec<Pane>,
        /// How often the user clicked next to the glass.
        misses: usize,
    }

    impl eframe::App for TestApp {
        fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
            self.commands
                .extend(self.interface.show(ui, &self.snapshot));
            self.panes = self.interface.panes(ui.ctx());
            self.misses += usize::from(self.interface.is_missed(ui.ctx(), &self.panes));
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
                        panes: Vec::new(),
                        misses: 0,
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
            };
            change(&mut remote);
            Self::open(Stage::Controlling(remote))
        }

        /// Draws a few frames.
        fn settle(&mut self) {
            self.0.run_steps(SETTLE_FRAMES);
            let output = self.0.output();
            let (shapes, scale) = (output.shapes.clone(), output.pixels_per_point);
            assert!(!self.0.ctx.tessellate(shapes, scale).is_empty());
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

        /// Returns the glass under the last frame.
        fn panes(&self) -> &[Pane] {
            &self.0.state().panes
        }

        /// Returns the width of the glass under a point.
        fn width_at(&self, point: Pos2) -> f32 {
            let pane = self.panes().iter().find(|pane| pane.contains(point));
            pane.expect("there is no glass").rect.width()
        }

        /// Returns the height of a window that fits the last frame.
        fn height(&self) -> f32 {
            self.0.state().interface.height()
        }

        /// Changes how the system wants the window to look.
        fn follow(&mut self, appearance: Appearance) {
            let ctx = self.0.ctx.clone();
            self.0.state_mut().interface.follow(&ctx, appearance);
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
        window.0.hover_at(start + vec2(0.0, 56.0));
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
    fn the_glass_has_the_same_width_in_every_row() {
        let window = Window::remote(|remote| {
            remote.text = TextFocus::Focused("Ted".to_owned());
        });
        let mut rows: Vec<(f32, Rect)> = Vec::new();
        for pane in window.panes() {
            let center = pane.rect.center().y;
            match rows.iter_mut().find(|(row, _)| *row == center) {
                Some((_, rect)) => *rect |= pane.rect,
                None => rows.push((center, pane.rect)),
            }
        }
        // The name, the clickpad, the buttons, the volume, and the text field.
        assert_eq!(rows.len(), 5);
        let margin = f32::from(MARGIN);
        for (_, rect) in rows {
            let range = Rangef::new(margin, WINDOW_SIZE[0] - margin);
            assert_eq!(rect.x_range(), range);
        }
    }

    #[test]
    fn held_glass_grows_without_moving_the_window() {
        for (motion, grows) in [(Motion::Full, true), (Motion::Reduced, false)] {
            let mut window = Window::remote(|_| {});
            window.follow(Appearance {
                motion,
                ..Appearance::default()
            });
            let height = window.height();
            for label in ["Back", "Select", "Volume Up", "Sleep"] {
                let position = window.center(label);
                let width = window.width_at(position);
                window.0.drag_at(position);
                window.0.run_steps(LONG_HOLD_FRAMES);
                let held = window.width_at(position);
                assert_eq!(held > width, grows, "{motion:?} {label}");
                assert!(held < width + 2.0 * f32::from(MARGIN));
                assert_eq!(window.height(), height);
                window.0.drop_at(position);
                window.0.run_steps(LONG_HOLD_FRAMES);
                assert_eq!(window.width_at(position), width, "{motion:?} {label}");
            }
        }
    }

    #[test]
    fn clicks_next_to_the_glass_miss_it() {
        let mut window = Window::remote(|_| {});
        let header = window.center("Sleep");
        let clickpad = window.center("Up");
        let between = |window: &Window| {
            let edge = |point: Pos2, side: fn(&Rect) -> f32| {
                let pane = window.panes().iter().find(|pane| pane.contains(point));
                side(&pane.expect("there is no glass").rect)
            };
            let top = edge(header, Rect::bottom);
            pos2(header.x, (top + edge(clickpad, Rect::top)) / 2.0)
        };
        let corner = pos2(1.0, 1.0);
        for (position, misses) in [
            (header, 0),
            (clickpad, 0),
            (window.center("Volume Up"), 0),
            (between(&window), 1),
            (corner, 1),
        ] {
            window.0.state_mut().misses = 0;
            window.0.drag_at(position);
            window.settle();
            window.0.drop_at(position);
            window.settle();
            assert_eq!(window.0.state().misses, misses, "{position:?}");
        }
    }

    #[test]
    fn the_window_only_fades_out_if_things_move() {
        for (motion, fades) in [(Motion::Full, true), (Motion::Reduced, false)] {
            let mut window = Window::remote(|_| {});
            window.follow(Appearance {
                motion,
                ..Appearance::default()
            });
            let ctx = window.0.ctx.clone();
            let interface = &mut window.0.state_mut().interface;
            let start = Instant::now();
            assert_eq!(interface.opacity(&ctx, Visibility::Shown, start), 1.0);
            // Works without a new frame, because there is none while the window is invisible.
            let mut opacity = |milliseconds| {
                let now = start + Duration::from_millis(milliseconds);
                interface.opacity(&ctx, Visibility::Hidden, now)
            };
            assert_eq!(opacity(0) > 0.0, fades, "{motion:?}");
            assert_eq!(opacity(100) > 0.0, fades, "{motion:?}");
            assert_eq!(opacity(400), 0.0);
        }
    }

    #[test]
    fn the_offer_to_open_at_login_takes_one_answer() {
        let answers = [
            ("Open at Login", AtLogin::Open),
            ("Don't Open at Login", AtLogin::StayClosed),
        ];
        for (label, choice) in answers {
            let mut window = Window::remote(|_| {});
            let height = window.height();
            window.update(|snapshot| snapshot.offers_login = true);
            assert!(window.height() > height);
            window.click(label);
            assert_eq!(window.commands(), [Command::SetAtLogin(choice)]);
            window.update(|snapshot| snapshot.offers_login = false);
            window.settle();
            assert!(!window.shows(label));
            assert_eq!(window.height(), height);
        }
    }

    #[test]
    fn low_glass_has_smaller_corners() {
        let mut window = Window::remote(|_| {});
        window.update(|snapshot| snapshot.notice = Some("Something happened.".to_owned()));
        for pane in window.panes() {
            assert!(2.0 * pane.radius <= pane.rect.height());
        }
    }

    #[test]
    fn the_text_field_fades_in_and_out() {
        let mut window = Window::remote(|_| {});
        let count = window.panes().len();
        let text = TextFocus::Focused("Ted".to_owned());
        for (motion, fades) in [(Motion::Full, true), (Motion::Reduced, false)] {
            window.follow(Appearance {
                motion,
                ..Appearance::default()
            });
            for focus in [text.clone(), TextFocus::Unfocused] {
                // Nothing moves until the Apple TV reports the focus, which asks for the next frame.
                let time = window.0.ctx.input(|input| input.time);
                window.0.input_mut().time = Some(time + 5.0);
                window.0.ctx.request_repaint();
                let is_shown = focus != TextFocus::Unfocused;
                if let Stage::Controlling(remote) = &mut window.0.state_mut().snapshot.stage {
                    remote.text = focus;
                }
                window.0.step();
                window.0.input_mut().time = None;
                window.0.step();
                let is_fading = window
                    .panes()
                    .iter()
                    .any(|pane| (0.01..0.99).contains(&pane.opacity));
                assert_eq!(is_fading, fades, "{motion:?} {is_shown}");
                window.settle();
                assert_eq!(window.panes().len(), count + usize::from(is_shown));
                assert!(window.panes().iter().all(|pane| pane.opacity == 1.0));
            }
        }
    }

    #[test]
    fn the_window_fits_the_glass() {
        let mut window = Window::remote(|_| {});
        let remote = window.height();
        window.update_remote(|remote| remote.text = TextFocus::Focused("Ted".to_owned()));
        let with_text = window.height();
        assert!(remote < with_text && with_text < WINDOW_SIZE[1]);

        // A list that is too long scrolls, even if the window was small before.
        let mut window = Window::open(Stage::Choosing);
        window.0.set_size(vec2(WINDOW_SIZE[0], 100.0));
        window.update(|snapshot| {
            snapshot.devices = (0..20)
                .map(|number| ListedDevice {
                    name: format!("Room {number}").as_str().into(),
                    model: "Apple TV",
                    access: Access::Paired,
                })
                .collect();
        });
        assert_eq!(window.height(), WINDOW_SIZE[1]);
    }

    #[test]
    fn increased_contrast_outlines_controls() {
        let mut window = Window::remote(|_| {});
        let outline = |window: &Window| {
            window
                .0
                .ctx
                .global_style()
                .visuals
                .widgets
                .inactive
                .bg_stroke
        };
        assert!(outline(&window).is_empty());
        window.follow(Appearance {
            contrast: Contrast::Increased,
            ..Appearance::default()
        });
        assert!(!outline(&window).is_empty());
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
