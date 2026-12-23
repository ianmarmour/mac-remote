//! The window under the icon in the menu bar.

use std::{
    error::Error,
    time::{Duration, Instant},
};

use eframe::egui::{Context, Rect, ViewportBuilder, ViewportCommand, pos2, vec2};
use mac_remote::{
    controller::{Command, Controller},
    interface::Interface,
    panel::{self, Click, Visibility},
};
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSRunningApplication, NSScreen, NSWindow, NSWindowCollectionBehavior,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};
use tracing::{debug, info, warn};

use crate::{APP_NAME, click::Report, glass::GlassLayer, login, overlay, status_icon::StatusIcon};

/// How often to look for changes to the system settings while the window is visible.
const SETTINGS_INTERVAL: Duration = Duration::from_secs(1);
/// How long to wait before looking for an icon that macOS has not placed yet.
const PLACEMENT_INTERVAL: Duration = Duration::from_millis(50);

/// Where the icon is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    /// The position of the icon.
    icon: Rect,
    /// The position of the screen with the icon.
    screen: Rect,
}

/// Who receives the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Focus {
    /// Whether the window receives them.
    has_keys: bool,
    /// Whether the application is in front, so that no other one is.
    is_active: bool,
}

/// The window, which clicks on the icon in the menu bar and elsewhere show and hide.
pub struct MenuBar {
    /// The icon.
    icon: StatusIcon,
    /// Whether the window should be visible.
    visibility: Visibility,
    /// Whether the window is on the screen, where it stays until it has faded out.
    is_open: bool,
    /// The window.
    window: Retained<NSWindow>,
    /// The glass in the window.
    glass: GlassLayer,
    /// Where the icon was last seen.
    place: Option<Place>,
    /// Who last received the keys.
    focus: Focus,
    /// Proves that this is the main thread, which macOS requires.
    main_thread: MainThreadMarker,
}

impl MenuBar {
    /// Adds the icon, and prepares the window for its place under it.
    pub fn new(ctx: &Context) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let main_thread = MainThreadMarker::new().ok_or("this is not the main thread")?;
        let icon = StatusIcon::new(ctx, main_thread)?;
        let window = NSApplication::sharedApplication(main_thread)
            .windows()
            .into_iter()
            .find(|window| window.title().to_string() == APP_NAME)
            .ok_or("there is no window")?;
        if !overlay::adapt(&window) {
            warn!("the window takes the focus from other applications");
        }
        window.setMovable(false);
        // macOS may pass clicks on transparent parts of the window to the one behind it otherwise.
        window.setIgnoresMouseEvents(false);
        // The window opens where the user is, even next to a full-screen application.
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        if let Some(place) = end_of_menu_bar(main_thread) {
            move_window(&window, place, main_thread);
        }
        let visibility = if login::is_opening() {
            info!("opened at login");
            Visibility::Hidden
        } else {
            // Shows the user where the application is.
            Visibility::Shown
        };
        Ok(Self {
            icon,
            visibility,
            is_open: true,
            glass: GlassLayer::new(window.clone(), main_thread),
            window,
            place: None,
            focus: Focus::default(),
            main_thread,
        })
    }

    /// Changes a window so that only the glass in it is visible.
    pub fn attach(window: ViewportBuilder) -> ViewportBuilder {
        window
            .with_decorations(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_always_on_top()
    }

    /// Shows or hides the window after a click. The Apple TV stays connected only while the window is
    /// on the screen.
    pub fn update(&mut self, ctx: &Context, interface: &mut Interface, controller: &Controller) {
        self.follow_icon(ctx);
        self.log_focus();
        for Report { click, position } in self.icon.clicks() {
            // A click on the remote never hides it, whatever macOS takes it for.
            if self.glass.contains(position) {
                debug!(?click, "ignored a click on the glass");
                continue;
            }
            self.visibility = follow(self.visibility, click);
        }
        self.icon.show(self.visibility);
        if self.visibility == Visibility::Shown && !self.is_open {
            self.is_open = true;
            controller.send(Command::Resume);
            // The window receives the keys, but the application in front stays active.
            NSApplication::sharedApplication(self.main_thread).unhideWithoutActivation();
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
        if !self.is_open {
            // At login, macOS may activate the application only after the window is gone.
            if self.focus.is_active {
                self.return_focus();
            }
            return;
        }
        let opacity = interface.opacity(ctx, self.visibility, Instant::now());
        self.window.setAlphaValue(opacity.into());
        self.glass.set_opacity(opacity);
        if opacity == 0.0 {
            self.is_open = false;
            controller.send(Command::Suspend);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.return_focus();
        }
    }

    /// Makes macOS activate the previous application if this one is active, like after its start.
    fn return_focus(&self) {
        NSApplication::sharedApplication(self.main_thread).hide(None);
    }

    /// Lets the interface follow the settings of the system.
    pub fn apply_settings(&self, ctx: &Context, interface: &mut Interface) {
        interface.follow(ctx, self.glass.appearance());
        if self.visibility == Visibility::Shown {
            ctx.request_repaint_after(SETTINGS_INTERVAL);
        }
    }

    /// Shows the glass under the last frame of the interface, and fits the window to it. A click next
    /// to the glass hides the window, even if macOS considers it part of the window.
    pub fn show_glass(&mut self, ctx: &Context, interface: &Interface) {
        let panes = interface.panes(ctx);
        if interface.is_missed(ctx, &panes) {
            self.visibility = follow(self.visibility, Click::Elsewhere);
            ctx.request_repaint();
        }
        self.glass.update(panes, interface.height());
    }

    /// Logs who receives the keys, if that changed.
    fn log_focus(&mut self) {
        let focus = Focus {
            has_keys: self.window.isKeyWindow(),
            // `NSApplication` calls itself active if it only receives the keys.
            is_active: NSRunningApplication::currentApplication().isActive(),
        };
        if focus != self.focus {
            let Focus {
                has_keys,
                is_active,
            } = focus;
            debug!(has_keys, is_active, "focus changed");
            self.focus = focus;
        }
    }

    /// Moves the window if the icon moved, for example to another screen.
    fn follow_icon(&mut self, ctx: &Context) {
        let Some(place) = self.locate_icon() else {
            ctx.request_repaint_after(PLACEMENT_INTERVAL);
            return;
        };
        if self.place != Some(place) {
            debug!(icon = ?place.icon, screen = ?place.screen, "icon moved");
            self.place = Some(place);
            move_window(&self.window, place, self.main_thread);
        }
    }

    /// Returns where the icon is, once macOS has placed it at the top of a screen.
    fn locate_icon(&self) -> Option<Place> {
        let (icon, screen) = self.icon.locate()?;
        let height = main_screen(self.main_thread)?.frame().size.height;
        let place = Place {
            icon: from_app_kit(icon, height),
            screen: from_app_kit(screen.frame(), height),
        };
        (place.icon.bottom() < place.screen.center().y).then_some(place)
    }
}

/// Returns whether the window should be visible after a click.
fn follow(visibility: Visibility, click: Click) -> Visibility {
    let next = visibility.after(click);
    if next != visibility {
        info!(visibility = ?next, ?click, "window changed");
    }
    next
}

/// Returns the screen that all positions refer to.
fn main_screen(main_thread: MainThreadMarker) -> Option<Retained<NSScreen>> {
    NSScreen::screens(main_thread).firstObject()
}

/// Returns the right end of the menu bar, close to where a new icon appears.
fn end_of_menu_bar(main_thread: MainThreadMarker) -> Option<Place> {
    let screen = main_screen(main_thread)?;
    let height = screen.frame().size.height;
    let below = from_app_kit(screen.visibleFrame(), height);
    Some(Place {
        icon: Rect::from_min_max(below.right_top(), below.right_top()),
        screen: from_app_kit(screen.frame(), height),
    })
}

/// Moves the window below the icon.
fn move_window(window: &NSWindow, place: Place, main_thread: MainThreadMarker) {
    let Some(screen) = main_screen(main_thread) else {
        return;
    };
    let corner = panel::position_below(place.icon, place.screen);
    let y = screen.frame().size.height - f64::from(corner.y);
    window.setFrameTopLeftPoint(NSPoint::new(f64::from(corner.x), y));
}

/// Converts a position on the screen. AppKit measures upwards from the bottom of the main screen,
/// which is `height` points tall, and everything else downwards from its top.
fn from_app_kit(rect: NSRect, height: f64) -> Rect {
    let top = height - rect.origin.y - rect.size.height;
    Rect::from_min_size(
        pos2(rect.origin.x as f32, top as f32),
        vec2(rect.size.width as f32, rect.size.height as f32),
    )
}
