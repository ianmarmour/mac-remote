//! Clicks that macOS reports, on the way to the window.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::Context;
use mac_remote::panel::Click;
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::NSPoint;

/// A click.
pub struct Report {
    /// What the user clicked.
    pub click: Click,
    /// Where the pointer was on the screen.
    pub position: NSPoint,
}

/// Reports clicks to the window.
#[derive(Clone)]
pub struct Reporter {
    /// Receives the reports.
    reports: Sender<Report>,
    /// Draws a new frame, which handles them.
    ctx: Context,
}

impl Reporter {
    /// Returns a reporter and what it reports.
    pub fn new(ctx: Context) -> (Self, Receiver<Report>) {
        let (reports, receiver) = channel();
        (Self { reports, ctx }, receiver)
    }

    /// Reports a click at the pointer.
    pub fn report(&self, click: Click) {
        let position = NSEvent::mouseLocation();
        // Fails only while the application quits.
        let _ = self.reports.send(Report { click, position });
        self.ctx.request_repaint();
    }
}

/// Returns whether the pointer is in the window of a view, which is as large as the view for icons in
/// the menu bar.
pub fn is_at_pointer(view: &NSView) -> bool {
    view.window().is_some_and(|window| {
        let (area, pointer) = (window.frame(), NSEvent::mouseLocation());
        let (x, y) = (pointer.x - area.origin.x, pointer.y - area.origin.y);
        (0.0..area.size.width).contains(&x) && (0.0..area.size.height).contains(&y)
    })
}
