//! The icon in the menu bar, and the window under it.

use std::{
    error::Error,
    sync::mpsc::{Receiver, channel},
    time::Duration,
};

use eframe::{
    egui::{Context, Rect, ViewportBuilder, ViewportCommand, pos2, vec2},
    icon_data,
};
use mac_remote::{
    controller::{Command, Controller},
    interface::{self, Interface},
    panel::{self, Visibility},
};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSScreen, NSTitlePosition,
    NSView, NSWindow, NSWindowCollectionBehavior, NSWindowOrderingMode,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};
use tracing::{debug, info};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, PredefinedMenuItem},
};

use crate::{APP_NAME, glass::GlassLayer};

/// The icon, whose color macOS adapts to the menu bar.
const ICON: &[u8] = include_bytes!("../assets/menu-bar.png");
/// The number of pixels per point in the icon.
const ICON_SCALE: f64 = 2.0;

/// How visible the mark on the icon is, from 0 to 1.
const HIGHLIGHT_OPACITY: f64 = 0.12;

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

/// The icon in the menu bar, which shows and hides the window.
pub struct MenuBar {
    /// The icon.
    icon: TrayIcon,
    /// Marks the icon while the window is visible.
    highlight: Retained<NSView>,
    /// Receives clicks on the icon.
    clicks: Receiver<()>,
    /// Whether the window is visible.
    visibility: Visibility,
    /// The window.
    window: Retained<NSWindow>,
    /// The glass in the window.
    glass: GlassLayer,
    /// Where the icon was last seen.
    place: Option<Place>,
    /// Proves that this is the main thread, which macOS requires.
    main_thread: MainThreadMarker,
}

impl MenuBar {
    /// Adds the icon, and prepares the window for its place under it.
    pub fn new(ctx: &Context) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let main_thread = MainThreadMarker::new().ok_or("this is not the main thread")?;
        let (sender, clicks) = channel();
        let ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Fails only while the application quits.
                let _ = sender.send(());
                ctx.request_repaint();
            }
        }));

        let image = icon_data::from_png_bytes(ICON)?;
        let icon = Icon::from_rgba_with_scale(image.rgba, image.width, image.height, ICON_SCALE)?;
        let quit = PredefinedMenuItem::quit(Some(&format!("Quit {APP_NAME}")));
        let icon = TrayIconBuilder::new()
            .with_icon_templated(icon)
            .with_tooltip(APP_NAME)
            .with_menu(Box::new(Menu::with_items(&[&quit])?))
            .with_menu_on_left_click(false)
            .build()?;

        let window = NSApplication::sharedApplication(main_thread)
            .windows()
            .into_iter()
            .find(|window| window.title().to_string() == APP_NAME)
            .ok_or("there is no window")?;
        window.setMovable(false);
        // The window opens where the user is, even next to a full-screen application.
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        if let Some(place) = end_of_menu_bar(main_thread) {
            move_window(&window, place, main_thread);
        }
        let highlight = highlight(&icon, main_thread).ok_or("the icon has no button")?;
        Ok(Self {
            icon,
            highlight,
            clicks,
            // Shows the user where the application is.
            visibility: Visibility::Shown,
            glass: GlassLayer::new(window.clone(), main_thread),
            window,
            place: None,
            main_thread,
        })
    }

    /// Changes a window so that only the glass in it is visible.
    pub fn attach(window: ViewportBuilder) -> ViewportBuilder {
        window
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_titlebar_buttons_shown(false)
            .with_title_shown(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_always_on_top()
    }

    /// Shows or hides the window after a click on the icon. The Apple TV stays connected only while
    /// the window is visible.
    pub fn update(&mut self, ctx: &Context, controller: &Controller) {
        self.follow_icon(ctx);
        if self.clicks.try_iter().count() == 0 {
            return;
        }
        self.visibility = self.visibility.toggled();
        info!(visibility = ?self.visibility, "window changed");
        self.highlight
            .setHidden(self.visibility == Visibility::Hidden);
        let application = NSApplication::sharedApplication(self.main_thread);
        match self.visibility {
            Visibility::Shown => {
                controller.send(Command::Resume);
                application.unhide(None);
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Visibility::Hidden => {
                controller.send(Command::Suspend);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                // Returns the keyboard to the application that had it before.
                application.hide(None);
            }
        }
    }

    /// Lets the interface follow the settings of the system.
    pub fn apply_settings(&self, ctx: &Context, interface: &mut Interface) {
        interface.follow(ctx, self.glass.appearance());
        if self.visibility == Visibility::Shown {
            ctx.request_repaint_after(SETTINGS_INTERVAL);
        }
    }

    /// Shows the glass under the last frame of the interface, and fits the window to it.
    pub fn show_glass(&mut self, ctx: &Context, interface: &Interface) {
        let panes = interface.panes(ctx);
        let height = interface::height(&panes);
        self.glass.update(panes, height);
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
        let button = self.icon.ns_status_item()?.button(self.main_thread)?;
        let window = button.window()?;
        let height = main_screen(self.main_thread)?.frame().size.height;
        let place = Place {
            icon: from_app_kit(window.frame(), height),
            screen: from_app_kit(window.screen()?.frame(), height),
        };
        (place.icon.bottom() < place.screen.center().y).then_some(place)
    }
}

/// Adds a mark to the icon that looks like the one on icons of macOS with an open menu. Since macOS 27,
/// the button of the icon doesn't draw it for windows.
fn highlight(icon: &TrayIcon, main_thread: MainThreadMarker) -> Option<Retained<NSView>> {
    let button = icon.ns_status_item()?.button(main_thread)?;
    let frame = button.bounds();
    let capsule = NSBox::initWithFrame(NSBox::alloc(main_thread), frame);
    capsule.setBoxType(NSBoxType::Custom);
    capsule.setTitlePosition(NSTitlePosition::NoTitle);
    capsule.setBorderWidth(0.0);
    capsule.setCornerRadius(frame.size.height / 2.0);
    capsule.setFillColor(&NSColor::labelColor());
    // macOS doesn't draw a box that is translucent itself until its color changes.
    let highlight = NSView::initWithFrame(NSView::alloc(main_thread), frame);
    highlight.setAlphaValue(HIGHLIGHT_OPACITY);
    highlight.addSubview(&capsule);
    for view in [&*highlight, &**capsule] {
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
    }
    // The view that receives the clicks stays on top.
    button.addSubview_positioned_relativeTo(&highlight, NSWindowOrderingMode::Below, None);
    Some(highlight)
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
