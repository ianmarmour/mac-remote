//! Decides when and where the window under the menu bar icon appears.

use std::time::{Duration, Instant};

use eframe::egui::{Pos2, Rect, emath::easing, pos2};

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

/// How the window disappears.
///
/// The clock of `egui` would not do, because it stops while macOS considers the window invisible. That
/// can happen before the window is completely transparent, which would then never end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Fade {
    /// The window is completely visible.
    Opaque,
    /// The window has been disappearing since a point in time.
    Fading(Instant),
    /// Nothing of the window is visible.
    #[default]
    Transparent,
}

impl Fade {
    /// Returns what follows `now`, if disappearing takes `duration`. The window appears at once.
    pub fn after(self, visibility: Visibility, duration: Duration, now: Instant) -> Self {
        let start = match (visibility, self) {
            (Visibility::Shown, _) => return Self::Opaque,
            (Visibility::Hidden, Self::Transparent) => return Self::Transparent,
            (Visibility::Hidden, Self::Opaque) => now,
            (Visibility::Hidden, Self::Fading(start)) => start,
        };
        if now.duration_since(start) < duration {
            Self::Fading(start)
        } else {
            Self::Transparent
        }
    }

    /// Returns how opaque the window is, from 0 to 1. It changes slowly at the start and at the end, like
    /// in the animations of macOS.
    pub fn opacity(self, duration: Duration, now: Instant) -> f32 {
        match self {
            Self::Opaque => 1.0,
            Self::Fading(start) => {
                let progress = now.duration_since(start).div_duration_f32(duration);
                1.0 - easing::quadratic_in_out(progress.min(1.0))
            }
            Self::Transparent => 0.0,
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
    fn the_window_disappears_gradually_but_completely() {
        let duration = Duration::from_millis(300);
        let start = Instant::now();
        let mut fade = Fade::default();
        let mut opacity = |visibility, milliseconds| {
            let now = start + Duration::from_millis(milliseconds);
            fade = fade.after(visibility, duration, now);
            fade.opacity(duration, now)
        };
        assert_eq!(opacity(Visibility::Hidden, 0), 0.0);
        assert_eq!(opacity(Visibility::Shown, 10), 1.0);
        // The time before the click doesn't count.
        let steps = [5000, 5075, 5150, 5225, 5299, 5300, 9000];
        let opacities = steps.map(|time| opacity(Visibility::Hidden, time));
        assert_eq!(opacities[..4], [1.0, 0.875, 0.5, 0.125]);
        assert!((0.0..0.01).contains(&opacities[4]) && opacities[4] > 0.0);
        assert_eq!(opacities[5..], [0.0, 0.0]);
        assert_eq!(opacity(Visibility::Shown, 9010), 1.0);
        opacity(Visibility::Hidden, 9020);
        assert_eq!(opacity(Visibility::Shown, 9100), 1.0);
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
