//! Decides when and where the window under the menu bar icon appears.

use eframe::egui::{Pos2, Rect, pos2};

use crate::interface::WINDOW_SIZE;

/// The distance between the window and the edges of the screen.
const GAP: f32 = 6.0;

/// Whether the window is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// The window is under the icon.
    Shown,
    /// Only the icon is visible.
    Hidden,
}

/// Whether the user clicked the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// The user clicked the icon.
    Clicked,
    /// Nothing happened to the icon.
    None,
}

/// Follows what the user does with the window and the icon.
#[derive(Debug)]
pub struct Panel {
    /// Whether the window is visible.
    visibility: Visibility,
}

impl Panel {
    /// Starts with a visible window, which shows the user where the application is.
    pub fn new() -> Self {
        Self {
            visibility: Visibility::Shown,
        }
    }

    /// Returns whether the window is visible.
    pub fn is_shown(&self) -> bool {
        self.visibility == Visibility::Shown
    }

    /// Returns whether the window must be shown or hidden, if either is necessary.
    ///
    /// Only the icon hides the window, so that the remote stays while the user does something else.
    /// Without the focus, the window may be behind another one, so the icon brings it back first.
    pub fn update(&mut self, click: Click, has_focus: bool) -> Option<Visibility> {
        if click == Click::None {
            return None;
        }
        self.visibility = if self.is_shown() && has_focus {
            Visibility::Hidden
        } else {
            Visibility::Shown
        };
        Some(self.visibility)
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns where the window goes: centered right below the icon, but within the screen. The empty
/// margin of the window separates its content from the menu bar.
pub fn position_below(icon: Rect, screen: Rect) -> Pos2 {
    let width = WINDOW_SIZE[0];
    let left = (icon.center().x - width / 2.0)
        .min(screen.right() - GAP - width)
        .max(screen.left() + GAP);
    pos2(left, icon.bottom())
}

#[cfg(test)]
mod tests {
    use eframe::egui::vec2;

    use super::*;

    #[test]
    fn the_icon_toggles_the_window() {
        let mut panel = Panel::new();
        let hidden = Some(Visibility::Hidden);
        assert_eq!(panel.update(Click::Clicked, true), hidden);
        // The window loses the focus only after it was hidden.
        assert_eq!(panel.update(Click::None, true), None);
        let shown = Some(Visibility::Shown);
        assert_eq!(panel.update(Click::Clicked, false), shown);
        assert_eq!(panel.update(Click::Clicked, true), hidden);
    }

    #[test]
    fn the_window_stays_when_the_user_turns_away() {
        let mut panel = Panel::new();
        assert_eq!(panel.update(Click::None, true), None);
        assert_eq!(panel.update(Click::None, false), None);
        // The window may be behind another one.
        let shown = Some(Visibility::Shown);
        assert_eq!(panel.update(Click::Clicked, false), shown);
        let hidden = Some(Visibility::Hidden);
        assert_eq!(panel.update(Click::Clicked, true), hidden);
    }

    #[test]
    fn the_window_stays_on_the_screen() {
        let screen = Rect::from_min_size(pos2(1000.0, 0.0), vec2(1000.0, 800.0));
        let below = |x| {
            let icon = Rect::from_min_size(pos2(x, 0.0), vec2(30.0, 24.0));
            position_below(icon, screen)
        };
        assert_eq!(below(1500.0), pos2(1387.0, 24.0));
        assert_eq!(below(1960.0), pos2(1738.0, 24.0));
        assert_eq!(below(1000.0), pos2(1006.0, 24.0));
    }
}
