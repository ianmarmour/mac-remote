//! Decides when and where the window under the menu bar icon appears.

use eframe::egui::{Pos2, Rect, pos2};

use crate::interface::WINDOW_SIZE;

/// Where the user clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// The icon in the menu bar.
    Icon,
    /// Anything that is neither the icon nor on the glass in the window.
    Elsewhere,
}

/// Whether the window is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// The window is under the icon.
    Shown,
    /// Only the icon is visible.
    Hidden,
}

impl Visibility {
    /// Returns what follows from a click.
    pub fn after(self, click: Click) -> Self {
        match (self, click) {
            (Self::Hidden, Click::Icon) => Self::Shown,
            (Self::Hidden, Click::Elsewhere) | (Self::Shown, _) => Self::Hidden,
        }
    }
}

/// Returns where the window goes: centered below the icon, but within the screen.
pub fn position_below(icon: Rect, screen: Rect) -> Pos2 {
    let width = WINDOW_SIZE[0];
    let left = (icon.center().x - width / 2.0)
        .min(screen.right() - width)
        .max(screen.left());
    pos2(left, icon.bottom())
}

#[cfg(test)]
mod tests {
    use eframe::egui::vec2;

    use super::*;

    #[test]
    fn any_click_hides_the_window_but_only_the_icon_shows_it() {
        assert_eq!(Visibility::Hidden.after(Click::Icon), Visibility::Shown);
        assert_eq!(
            Visibility::Hidden.after(Click::Elsewhere),
            Visibility::Hidden
        );
        assert_eq!(Visibility::Shown.after(Click::Icon), Visibility::Hidden);
        assert_eq!(
            Visibility::Shown.after(Click::Elsewhere),
            Visibility::Hidden
        );
    }

    #[test]
    fn the_window_stays_on_the_screen() {
        let screen = Rect::from_min_size(pos2(1000.0, 0.0), vec2(1000.0, 800.0));
        let below = |x| {
            let icon = Rect::from_min_size(pos2(x, 0.0), vec2(30.0, 24.0));
            position_below(icon, screen)
        };
        assert_eq!(below(1500.0), pos2(1393.0, 24.0));
        assert_eq!(below(1960.0), pos2(1756.0, 24.0));
        assert_eq!(below(1000.0), pos2(1000.0, 24.0));
    }
}
