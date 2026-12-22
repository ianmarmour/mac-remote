//! What a client can ask an Apple TV to do.

use std::fmt;

/// A button on the remote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Button {
    /// Moves the focus up.
    Up = 1,
    /// Moves the focus down.
    Down = 2,
    /// Moves the focus left.
    Left = 3,
    /// Moves the focus right.
    Right = 4,
    /// Returns to the previous screen.
    Back = 5,
    /// Activates the focused item.
    Select = 6,
    /// Opens the Home Screen.
    Home = 7,
    /// Raises the volume.
    VolumeUp = 8,
    /// Lowers the volume.
    VolumeDown = 9,
    /// Starts sleep.
    Sleep = 12,
    /// Ends sleep.
    Wake = 13,
    /// Pauses or resumes playback.
    PlayPause = 14,
}

/// Whether a button goes down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ButtonState {
    /// The button goes down.
    Pressed = 1,
    /// The button goes up.
    Released = 2,
}

/// A step of a swipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TouchPhase {
    /// A finger lands on the touch surface.
    Began = 1,
    /// The finger moves.
    Moved = 3,
    /// The finger leaves the touch surface.
    Ended = 4,
}

/// A position on the touch surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchPoint {
    /// The distance from the left edge.
    pub(crate) x: u16,
    /// The distance from the top edge.
    pub(crate) y: u16,
}

impl TouchPoint {
    /// The width and height of the touch surface.
    pub(crate) const SURFACE_SIZE: f64 = 1000.0;

    /// Creates a point from fractions of the width and height. Points outside the surface move to
    /// its edge.
    pub fn from_fractions(x: f32, y: f32) -> Self {
        let scale = |fraction: f32| {
            (f64::from(fraction).clamp(0.0, 1.0) * Self::SURFACE_SIZE).round() as u16
        };
        Self {
            x: scale(x),
            y: scale(y),
        }
    }
}

/// The identifier of an app.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BundleId(pub(crate) String);

impl From<&str> for BundleId {
    fn from(identifier: &str) -> Self {
        Self(identifier.to_owned())
    }
}

impl fmt::Display for BundleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// An installed app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The app's identifier.
    pub id: BundleId,
    /// The app's name, in the language of the Apple TV.
    pub name: String,
}

/// Whether an Apple TV sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    /// The Apple TV sleeps.
    Asleep,
    /// The Apple TV is on, possibly with its screen saver.
    Awake,
}

impl PowerState {
    /// Converts the number the Apple TV reports.
    pub(crate) fn from_number(number: u64) -> Option<Self> {
        match number {
            1 => Some(Self::Asleep),
            2..=4 => Some(Self::Awake),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_stay_on_the_surface() {
        assert_eq!(
            TouchPoint::from_fractions(0.5, 0.25),
            TouchPoint { x: 500, y: 250 }
        );
        assert_eq!(
            TouchPoint::from_fractions(-1.0, 7.0),
            TouchPoint { x: 0, y: 1000 }
        );
    }

    #[test]
    fn the_screen_saver_counts_as_awake() {
        assert_eq!(PowerState::from_number(1), Some(PowerState::Asleep));
        assert_eq!(PowerState::from_number(2), Some(PowerState::Awake));
        assert_eq!(PowerState::from_number(9), None);
    }
}
