//! Lets the keyboard act as the remote.

use std::mem;

use companion::{Button, ButtonState};
use eframe::egui::{Context, Event, Key, Modifiers, Plugin, RawInput};

/// Whether keys act as the remote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KeyMode {
    /// Keys move the keyboard focus and activate controls.
    #[default]
    Interface,
    /// Keys press buttons on the Apple TV, unless a control has the keyboard focus.
    Remote,
}

/// Takes the keys that act as the remote out of the input before `egui` interprets them.
#[derive(Debug, Default)]
pub struct RemoteKeys {
    /// Whether keys act as the remote.
    pub mode: KeyMode,
    /// The keys that are held, with the buttons they press.
    held: Vec<(Key, Button)>,
    /// What happened since the last frame.
    changes: Vec<(Button, ButtonState)>,
}

impl RemoteKeys {
    /// Returns the buttons that went down or up since the last call.
    pub fn take_changes(&mut self) -> Vec<(Button, ButtonState)> {
        mem::take(&mut self.changes)
    }

    /// Returns the buttons that are held.
    pub fn held_buttons(&self) -> Vec<Button> {
        self.held.iter().map(|(_, button)| *button).collect()
    }

    /// Reacts to a key that goes down. Returns whether it acts as the remote.
    fn press(&mut self, key: Key, modifiers: Modifiers) -> bool {
        let Some(button) = button_for(key) else {
            return false;
        };
        // Combinations with these keys are shortcuts.
        if modifiers.command || modifiers.ctrl || modifiers.alt {
            return false;
        }
        // Keys repeat while they are held.
        if !self.held.iter().any(|(held, _)| *held == key) {
            self.held.push((key, button));
            self.changes.push((button, ButtonState::Pressed));
        }
        true
    }

    /// Releases the held keys that meet a condition. Returns whether there were any.
    fn release(&mut self, condition: impl Fn(Key) -> bool) -> bool {
        let count = self.held.len();
        let changes = &mut self.changes;
        self.held.retain(|(key, button)| {
            let is_released = condition(*key);
            if is_released {
                changes.push((*button, ButtonState::Released));
            }
            !is_released
        });
        self.held.len() < count
    }
}

impl Plugin for RemoteKeys {
    fn debug_name(&self) -> &'static str {
        "remote keys"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let is_remote = self.mode == KeyMode::Remote && !ctx.egui_wants_keyboard_input();
        input.events.retain(|event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => !(is_remote && self.press(*key, *modifiers)),
            Event::Key {
                key,
                pressed: false,
                ..
            } => !self.release(|held| held == *key),
            Event::WindowFocused(false) => {
                self.release(|_| true);
                true
            }
            _ => true,
        });
    }
}

/// Returns the button a key presses.
fn button_for(key: Key) -> Option<Button> {
    Some(match key {
        Key::ArrowUp => Button::Up,
        Key::ArrowDown => Button::Down,
        Key::ArrowLeft => Button::Left,
        Key::ArrowRight => Button::Right,
        Key::Enter => Button::Select,
        Key::Escape | Key::Backspace | Key::Delete => Button::Back,
        Key::H => Button::Home,
        Key::Space => Button::PlayPause,
        Key::Minus => Button::VolumeDown,
        Key::Equals | Key::Plus => Button::VolumeUp,
        _ => return None,
    })
}
