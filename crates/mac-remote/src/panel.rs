//! Decides when and where the window under the menu bar icon appears.

use eframe::egui::{Pos2, Rect, pos2};

use crate::interface::WINDOW_SIZE;

/// The distance between the window and the edges of the screen or the menu bar.
pub const GAP: f32 = 10.0;

/// Whether the window is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// The window is under the icon.
    Shown,
    /// Only the icon is visible.
    Hidden,
}

impl Visibility {
    /// Returns what follows from a click on the icon.
    pub fn toggled(self) -> Self {
        match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        }
    }
}

/// Returns where the window goes: centered below the icon, but within the screen.
pub fn position_below(icon: Rect, screen: Rect) -> Pos2 {
    let width = WINDOW_SIZE[0];
    let left = (icon.center().x - width / 2.0)
        .min(screen.right() - GAP - width)
        .max(screen.left() + GAP);
    pos2(left, icon.bottom() + GAP)
}

#[cfg(test)]
mod tests {
    use eframe::egui::vec2;

    use super::*;

    #[test]
    fn the_window_stays_on_the_screen() {
        let screen = Rect::from_min_size(pos2(1000.0, 0.0), vec2(1000.0, 800.0));
        let below = |x| {
            let icon = Rect::from_min_size(pos2(x, 0.0), vec2(30.0, 24.0));
            position_below(icon, screen)
        };
        assert_eq!(below(1500.0), pos2(1403.0, 34.0));
        assert_eq!(below(1960.0), pos2(1766.0, 34.0));
        assert_eq!(below(1000.0), pos2(1010.0, 34.0));
    }
}
