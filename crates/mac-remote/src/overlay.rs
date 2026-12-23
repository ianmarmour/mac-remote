//! Keeps the application in front active while the user clicks and types in the window.
//!
//! macOS only allows that for panels, and only if they are created for it. `winit` 0.30 creates a
//! plain window, so this module makes a panel out of it right when macOS sets it up. `winit` 0.31
//! will have an option for that.

#![expect(
    unsafe_code,
    reason = "there is no safe way to change how another crate creates a window"
)]

use std::{ffi::CStr, mem, sync::OnceLock};

use objc2::{
    AnyThread, ClassType,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool, Imp, Method, Sel},
    sel,
};
use objc2_app_kit::{
    NSBackingStoreType, NSPanel, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::NSRect;

/// The name of the class that `winit` creates its window from.
const WINDOW_CLASS: &CStr = c"WinitWindow";

/// Sets up a new window, which is the designated initializer of `NSWindow`.
type Initializer = unsafe extern "C-unwind" fn(
    window: &AnyObject,
    selector: Sel,
    frame: NSRect,
    style: NSWindowStyleMask,
    backing: NSBackingStoreType,
    defer: Bool,
) -> *mut AnyObject;

/// What sets up new windows usually.
static INITIALIZER: OnceLock<Initializer> = OnceLock::new();

unsafe extern "C" {
    /// Makes a class inherit from another one, and returns the one before. `objc2` leaves it out,
    /// because Apple doesn't recommend it.
    fn class_setSuperclass(class: *const AnyClass, superclass: *const AnyClass) -> *const AnyClass;
}

/// Makes `winit` create its window as a panel that takes clicks and keys without activating the
/// application.
pub fn prepare() -> Result<(), &'static str> {
    if NSPanel::class().instance_size() != NSWindow::class().instance_size() {
        return Err("panels need more memory than windows");
    }
    let method = initializer(NSWindow::class()).ok_or("windows have no initializer")?;
    INITIALIZER.get_or_init(|| as_initializer(method.implementation()));
    replace(method, initialize);
    Ok(())
}

/// Sets up the window of `winit` as a panel, and all others as usual.
unsafe extern "C-unwind" fn initialize(
    window: &AnyObject,
    selector: Sel,
    frame: NSRect,
    style: NSWindowStyleMask,
    backing: NSBackingStoreType,
    defer: Bool,
) -> *mut AnyObject {
    let usual = *INITIALIZER
        .get()
        .expect("`prepare` finds the usual initializer before it replaces it");
    if window.class().name() != WINDOW_CLASS {
        // SAFETY: The arguments are the ones of the caller.
        return unsafe { usual(window, selector, frame, style, backing, defer) };
    }
    if let Some(method) = initializer(NSWindow::class()) {
        replace(method, usual);
    }
    // SAFETY: Both are complete classes, and only this thread uses windows. `NSPanel` extends the
    // previous superclass without additional variables, so the memory of the window fits.
    unsafe { class_setSuperclass(window.class(), NSPanel::class()) };
    let style = style | NSWindowStyleMask::NonactivatingPanel;
    let initialize = initializer(NSPanel::class())
        .map_or(usual, |method| as_initializer(method.implementation()));
    // SAFETY: The window is a panel now, and the other arguments are valid for one.
    unsafe { initialize(window, selector, frame, style, backing, defer) }
}

/// Finds the initializer of a class of windows.
fn initializer(class: &AnyClass) -> Option<&Method> {
    class.instance_method(sel!(initWithContentRect:styleMask:backing:defer:))
}

/// Adds the signature to an initializer.
fn as_initializer(implementation: Imp) -> Initializer {
    // SAFETY: `NSWindow` declares the initializer with this signature, and `NSPanel` inherits it.
    unsafe { mem::transmute::<Imp, Initializer>(implementation) }
}

/// Changes what an initializer does.
fn replace(method: &Method, initializer: Initializer) {
    // SAFETY: Both have the same signature.
    unsafe { method.set_implementation(mem::transmute::<Initializer, Imp>(initializer)) };
}

/// Prepares the window for use while another application is active. Returns whether it is a panel.
pub fn adapt(window: &NSWindow) -> bool {
    window.setHidesOnDeactivate(false);
    // With AppKit blur, winit's event view is inside a plain content view.
    if let Some(view) = window
        .initialFirstResponder()
        .or_else(|| window.contentView())
    {
        track_pointer(&view);
    }
    window
        .styleMask()
        .contains(NSWindowStyleMask::NonactivatingPanel)
}

/// Reports movements of the pointer to the view, also while another application is active.
fn track_pointer(view: &Retained<NSView>) {
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::MouseMoved
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    // SAFETY: The owner is a view, which handles these events, and keeps the area itself.
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            NSRect::ZERO,
            options,
            Some(view),
            None,
        )
    };
    view.addTrackingArea(&area);
}
