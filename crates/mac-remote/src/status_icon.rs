//! The icon in the menu bar.

use std::{
    error::Error,
    ptr::NonNull,
    sync::mpsc::{Receiver, Sender, channel},
    time::Duration,
};

use block2::RcBlock;
use eframe::{egui::Context, icon_data};
use mac_remote::panel::{Click, Visibility};
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSEventMask, NSEventType, NSScreen, NSStatusBarButton,
    NSTitlePosition, NSView, NSWindowOrderingMode,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, PredefinedMenuItem},
};

use crate::{APP_NAME, session::Sessions};

/// The icon, whose color macOS adapts to the menu bar. Its transparent sides give the mark its width.
const ICON: &[u8] = include_bytes!("../assets/menu-bar.png");
/// The number of pixels per point in the icon.
const ICON_SCALE: f64 = 2.0;

/// The height of the mark that macOS draws on an icon with an open window.
const MARK_HEIGHT: f64 = 24.0;
/// How visible the mark is, from 0 to 1.
const MARK_OPACITY: f64 = 0.12;

/// How long after the start of a session other reports of a click are about the same one.
const SAME_CLICK: Duration = Duration::from_millis(300);

/// The icon in the menu bar, which also learns about clicks elsewhere.
pub struct StatusIcon {
    /// Keeps the icon in the menu bar.
    _icon: TrayIcon,
    /// The button with the icon.
    button: Retained<NSStatusBarButton>,
    /// Marks the icon while the window is visible.
    mark: Mark,
    /// Receives clicks.
    clicks: Receiver<Click>,
    /// Reports clicks on other applications for as long as it exists.
    _monitor: Option<Retained<AnyObject>>,
}

/// Marks the icon while the window is visible.
enum Mark {
    /// The button draws the mark, up to macOS 26.
    Button,
    /// macOS draws the mark during a session.
    Session {
        /// The sessions of the icon.
        sessions: Sessions,
        /// Looks like the mark while the window is visible without a session, which only a click on
        /// the icon starts.
        substitute: Substitute,
    },
}

/// Looks like the mark of macOS.
struct Substitute {
    /// Makes the capsule translucent.
    mark: Retained<NSView>,
    /// The shape of the mark.
    capsule: Retained<NSBox>,
}

impl Substitute {
    /// Shows or hides the mark. It is as wide as the button, because the window of the button cuts off
    /// anything beyond that. macOS decides on the size of the button only after adding it.
    fn show(&self, is_shown: bool, button: &NSStatusBarButton) {
        let bounds = button.bounds().size;
        let size = NSSize::new(bounds.width, MARK_HEIGHT);
        let origin = NSPoint::new(0.0, (bounds.height - MARK_HEIGHT) / 2.0);
        self.mark.setFrame(NSRect::new(origin, size));
        self.capsule.setFrame(NSRect::new(NSPoint::ZERO, size));
        self.mark.setHidden(!is_shown);
    }
}

impl StatusIcon {
    /// Adds the icon. A click draws a new frame.
    pub fn new(
        ctx: &Context,
        main_thread: MainThreadMarker,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let image = icon_data::from_png_bytes(ICON)?;
        let image = Icon::from_rgba_with_scale(image.rgba, image.width, image.height, ICON_SCALE)?;
        let quit = PredefinedMenuItem::quit(Some(&format!("Quit {APP_NAME}")));
        let icon = TrayIconBuilder::new()
            .with_icon_templated(image)
            .with_tooltip(APP_NAME)
            .with_menu(Box::new(Menu::with_items(&[&quit])?))
            .with_menu_on_left_click(false)
            .build()?;
        let item = icon.ns_status_item().ok_or("the icon has no place")?;
        let button = item.button(main_thread).ok_or("the icon has no button")?;

        let (sender, clicks) = channel();
        report_icon(sender.clone(), ctx.clone());
        let sessions = Sessions::new(item, sender.clone(), ctx.clone(), main_thread);
        let monitor = report_elsewhere(sender, ctx.clone(), button.clone(), sessions.clone());
        let mark = match sessions {
            Some(sessions) => Mark::Session {
                sessions,
                substitute: add_substitute(&button, main_thread),
            },
            None => Mark::Button,
        };
        Ok(Self {
            _icon: icon,
            button,
            mark,
            clicks,
            _monitor: monitor,
        })
    }

    /// Returns the clicks since the last call.
    pub fn clicks(&self) -> impl Iterator<Item = Click> {
        self.clicks.try_iter()
    }

    /// Marks the icon if the window is visible.
    pub fn show(&self, visibility: Visibility) {
        let is_shown = visibility == Visibility::Shown;
        match &self.mark {
            Mark::Button => self.button.highlight(is_shown),
            Mark::Session {
                sessions,
                substitute,
            } => {
                if !is_shown {
                    sessions.end();
                }
                substitute.show(is_shown && sessions.start().is_none(), &self.button);
            }
        }
    }

    /// Returns the position of the icon and its screen.
    pub fn locate(&self) -> Option<(NSRect, Retained<NSScreen>)> {
        let window = self.button.window()?;
        Some((window.frame(), window.screen()?))
    }
}

/// Reports clicks on the icon, except for the ones that start a session.
fn report_icon(clicks: Sender<Click>, ctx: Context) {
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            // Fails only while the application quits.
            let _ = clicks.send(Click::Icon);
            ctx.request_repaint();
        }
    }));
}

/// Reports clicks on anything that belongs to other applications. With sessions, that includes the
/// icon, but only the first click on it starts one.
fn report_elsewhere(
    clicks: Sender<Click>,
    ctx: Context,
    button: Retained<NSStatusBarButton>,
    sessions: Option<Sessions>,
) -> Option<Retained<AnyObject>> {
    let block = RcBlock::new(move |event: NonNull<NSEvent>| {
        let start = sessions.as_ref().and_then(Sessions::start);
        if start.is_some_and(|start| start.elapsed() < SAME_CLICK) {
            return;
        }
        let is_on_icon = button
            .window()
            .is_some_and(|window| contains(window.frame(), NSEvent::mouseLocation()));
        if is_on_icon && (start.is_none() || !is_primary(event)) {
            return;
        }
        // Fails only while the application quits.
        let _ = clicks.send(Click::Elsewhere);
        ctx.request_repaint();
    });
    let mask =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &block)
}

/// Returns whether an event is about the left button of the mouse. The button itself may be up again.
#[expect(unsafe_code, reason = "AppKit passes events as pointers")]
fn is_primary(event: NonNull<NSEvent>) -> bool {
    // SAFETY: AppKit passes a valid event, which it keeps until the handler returns.
    unsafe { event.as_ref() }.r#type() == NSEventType::LeftMouseDown
}

/// Returns whether a point on the screen is within an area.
fn contains(area: NSRect, point: NSPoint) -> bool {
    let offset = NSPoint::new(point.x - area.origin.x, point.y - area.origin.y);
    (0.0..area.size.width).contains(&offset.x) && (0.0..area.size.height).contains(&offset.y)
}

/// Adds a view to the button that looks like the mark of macOS.
fn add_substitute(button: &NSStatusBarButton, main_thread: MainThreadMarker) -> Substitute {
    let capsule = NSBox::initWithFrame(NSBox::alloc(main_thread), NSRect::ZERO);
    capsule.setBoxType(NSBoxType::Custom);
    capsule.setTitlePosition(NSTitlePosition::NoTitle);
    capsule.setBorderWidth(0.0);
    capsule.setCornerRadius(MARK_HEIGHT / 2.0);
    capsule.setFillColor(&NSColor::labelColor());
    // macOS doesn't draw a box that is translucent itself until its color changes.
    let mark = NSView::initWithFrame(NSView::alloc(main_thread), NSRect::ZERO);
    mark.setAlphaValue(MARK_OPACITY);
    mark.addSubview(&capsule);
    // The view that receives the clicks stays on top.
    button.addSubview_positioned_relativeTo(&mark, NSWindowOrderingMode::Below, None);
    Substitute { mark, capsule }
}
