//! The icon in the menu bar.

use std::{
    error::Error,
    ptr::NonNull,
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use block2::RcBlock;
use eframe::{egui::Context, icon_data};
use mac_remote::{
    controller::AtLogin,
    panel::{Click, Visibility},
};
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
    NSBox, NSBoxType, NSColor, NSEvent, NSEventMask, NSEventType, NSScreen, NSStatusBarButton,
    NSTitlePosition, NSView, NSWindowOrderingMode,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuId, PredefinedMenuItem},
};

use crate::{
    APP_NAME,
    click::{self, Report, Reporter},
    login,
    session::Sessions,
};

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
    clicks: Receiver<Report>,
    /// Shows whether macOS opens the application at login.
    login: CheckMenuItem,
    /// Receives a message for each change of the item.
    login_changes: Receiver<()>,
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
        let login = CheckMenuItem::new("Open at Login", true, login::is_enabled(), None);
        let icon = TrayIconBuilder::new()
            .with_icon_templated(image)
            .with_tooltip(APP_NAME)
            .with_menu(Box::new(Menu::with_items(&[&login, &quit])?))
            .with_menu_on_left_click(false)
            .build()?;
        let item = icon.ns_status_item().ok_or("the icon has no place")?;
        let button = item.button(main_thread).ok_or("the icon has no button")?;

        let (reporter, clicks) = Reporter::new(ctx.clone());
        report_icon(reporter.clone());
        let sessions = Sessions::new(item, reporter.clone(), main_thread);
        let monitor = report_elsewhere(reporter, button.clone(), sessions.clone());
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
            login_changes: report_login(login.id().clone(), ctx.clone()),
            login,
            _monitor: monitor,
        })
    }

    /// Returns the clicks since the last call.
    pub fn clicks(&self) -> impl Iterator<Item = Report> {
        self.clicks.try_iter()
    }

    /// Returns what the user chose in the menu since the last call.
    pub fn login_choices(&self) -> Vec<AtLogin> {
        let choice = |()| {
            if self.login.is_checked() {
                AtLogin::Open
            } else {
                AtLogin::StayClosed
            }
        };
        self.login_changes.try_iter().map(choice).collect()
    }

    /// Shows in the menu whether macOS opens the application at login.
    pub fn show_login(&self, is_enabled: bool) {
        self.login.set_checked(is_enabled);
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
fn report_icon(reporter: Reporter) {
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            reporter.report(Click::Icon);
        }
    }));
}

/// Reports every change of an item in the menu.
fn report_login(item: MenuId, ctx: Context) -> Receiver<()> {
    let (changes, receiver) = channel();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if event.id == item {
            // Fails only while the application quits.
            let _ = changes.send(());
            ctx.request_repaint();
        }
    })));
    receiver
}

/// Reports clicks on anything that belongs to other applications. With sessions, that includes the
/// icon, but only the first click on it starts one.
fn report_elsewhere(
    reporter: Reporter,
    button: Retained<NSStatusBarButton>,
    sessions: Option<Sessions>,
) -> Option<Retained<AnyObject>> {
    let block = RcBlock::new(move |event: NonNull<NSEvent>| {
        let start = sessions.as_ref().and_then(Sessions::start);
        if start.is_some_and(|start| start.elapsed() < SAME_CLICK) {
            return;
        }
        if click::is_at_pointer(&button) && (start.is_none() || !is_primary(event)) {
            return;
        }
        reporter.report(Click::Elsewhere);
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
