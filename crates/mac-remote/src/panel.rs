//! Decides when and where the window under the menu bar icon appears.

use eframe::egui::{Pos2, Rect, pos2};

use crate::{controller::Stage, interface::WINDOW_SIZE};

/// The distance between the window and the menu bar or the edges of the screen.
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
    /// Whether the window received the keyboard since it was shown.
    had_focus: bool,
}

impl Panel {
    /// Starts with a visible window, which shows the user where the application is.
    pub fn new() -> Self {
        Self {
            visibility: Visibility::Shown,
            had_focus: false,
        }
    }

    /// Returns whether the window must be shown or hidden, if either is necessary.
    ///
    /// The icon shows the window, or hides it if the user already works with it. The remote also
    /// hides when the user turns to something else. Other screens stay, because macOS asks for
    /// permissions and the user may look something up during the setup.
    pub fn update(&mut self, click: Click, has_focus: bool, stage: &Stage) -> Option<Visibility> {
        let has_lost_focus = self.had_focus && !has_focus;
        let is_shown = self.visibility == Visibility::Shown;
        let change = match click {
            Click::Clicked if is_shown && has_focus => Visibility::Hidden,
            Click::Clicked => Visibility::Shown,
            Click::None if is_shown && has_lost_focus && matches!(stage, Stage::Controlling(_)) => {
                Visibility::Hidden
            }
            Click::None => {
                self.had_focus = is_shown && has_focus;
                return None;
            }
        };
        self.visibility = change;
        self.had_focus = false;
        Some(change)
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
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
    use companion::TextFocus;
    use eframe::egui::vec2;

    use super::*;
    use crate::controller::{Link, Remote};

    /// Returns the stage that shows the remote.
    fn controlling() -> Stage {
        Stage::Controlling(Remote {
            device: "Living Room".into(),
            link: Link::Connected,
            power: None,
            text: TextFocus::Unfocused,
        })
    }

    #[test]
    fn the_icon_toggles_the_window() {
        let mut panel = Panel::new();
        let stage = controlling();
        assert_eq!(panel.update(Click::None, false, &stage), None);
        assert_eq!(panel.update(Click::None, true, &stage), None);
        let hidden = Some(Visibility::Hidden);
        assert_eq!(panel.update(Click::Clicked, true, &stage), hidden);
        // The window loses the focus only after it was hidden.
        assert_eq!(panel.update(Click::None, true, &stage), None);
        assert_eq!(panel.update(Click::None, false, &stage), None);
        let shown = Some(Visibility::Shown);
        assert_eq!(panel.update(Click::Clicked, false, &stage), shown);
        // The window receives the focus only after it was shown.
        assert_eq!(panel.update(Click::None, false, &stage), None);
        assert_eq!(panel.update(Click::None, true, &stage), None);
        assert_eq!(panel.update(Click::Clicked, true, &stage), hidden);
    }

    #[test]
    fn the_remote_hides_when_the_user_turns_away() {
        let mut panel = Panel::new();
        let stage = controlling();
        assert_eq!(panel.update(Click::None, true, &stage), None);
        let hidden = Some(Visibility::Hidden);
        assert_eq!(panel.update(Click::None, false, &stage), hidden);
        assert_eq!(panel.update(Click::None, false, &stage), None);
    }

    #[test]
    fn the_setup_stays_until_the_icon_is_clicked() {
        let mut panel = Panel::new();
        let stage = Stage::Choosing;
        assert_eq!(panel.update(Click::None, true, &stage), None);
        assert_eq!(panel.update(Click::None, false, &stage), None);
        // The window may be behind another one.
        let shown = Some(Visibility::Shown);
        assert_eq!(panel.update(Click::Clicked, false, &stage), shown);
        assert_eq!(panel.update(Click::None, true, &stage), None);
        let hidden = Some(Visibility::Hidden);
        assert_eq!(panel.update(Click::Clicked, true, &stage), hidden);
    }

    #[test]
    fn the_window_stays_on_the_screen() {
        let screen = Rect::from_min_size(pos2(1000.0, 0.0), vec2(1000.0, 800.0));
        let below = |x| {
            let icon = Rect::from_min_size(pos2(x, 0.0), vec2(30.0, 24.0));
            position_below(icon, screen)
        };
        assert_eq!(below(1500.0), pos2(1355.0, 30.0));
        assert_eq!(below(1960.0), pos2(1674.0, 30.0));
        assert_eq!(below(1000.0), pos2(1006.0, 30.0));
    }
}
