//! Glass that macOS draws under the interface.

use std::collections::HashMap;

use eframe::egui::{Id, pos2};
use mac_remote::interface::{Appearance, Contrast, Glass, Motion, Pane, WINDOW_SIZE};
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyClass};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSBackingStoreType, NSBox, NSBoxType, NSColor,
    NSGlassEffectView, NSPanel, NSTitlePosition, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, ns_string};

/// How much light the shade under Liquid Glass absorbs, from 0 to 1. Over something white, the glass
/// may become as light as the symbols on it otherwise.
const SHADE: f64 = 0.2;

/// The room for shadows beside and below the window with the interface. They would end at a visible line
/// otherwise. There is none above it, because macOS keeps the menu bar free of windows.
const SHADOW_ROOM: f64 = 38.0;
/// The height of the window with the glass, which doesn't depend on what is visible.
const BACKDROP_HEIGHT: f64 = WINDOW_SIZE[1] as f64 + SHADOW_ROOM;

/// The glass under the interface, in a window of its own. macOS draws clearer glass in the window with
/// the keyboard focus, where the symbols would be hard to tell from what is behind them.
pub struct GlassLayer {
    /// The window with the interface.
    window: Retained<NSWindow>,
    /// The window with the glass, right behind the other one.
    backdrop: Retained<NSPanel>,
    /// What each piece looked like in the last frame, and its view.
    views: HashMap<Id, (Pane, View)>,
    /// Who draws the glass.
    glass: Glass,
    /// Proves that this is the main thread, which macOS requires.
    main_thread: MainThreadMarker,
}

/// A view that shows a piece of glass.
enum View {
    /// Liquid Glass, which follows the settings of the system.
    Liquid {
        /// Darkens what is behind the glass, and holds it.
        shade: Retained<NSBox>,
        /// The glass.
        glass: Retained<NSGlassEffectView>,
    },
    /// A blur, for versions of macOS without Liquid Glass.
    Blurred(Retained<NSVisualEffectView>),
}

impl GlassLayer {
    /// Prepares the glass under a window.
    pub fn new(window: Retained<NSWindow>, main_thread: MainThreadMarker) -> Self {
        let backdrop = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(main_thread),
            window.frame(),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        backdrop.setOpaque(false);
        backdrop.setBackgroundColor(Some(&NSColor::clearColor()));
        backdrop.setHasShadow(false);
        backdrop.setIgnoresMouseEvents(true);
        backdrop.setHidesOnDeactivate(false);
        backdrop.setLevel(window.level());
        backdrop.setCollectionBehavior(window.collectionBehavior());
        let dark = ns_string!("NSAppearanceNameDarkAqua");
        backdrop.setAppearance(NSAppearance::appearanceNamed(dark).as_deref());
        attach(&window, &backdrop);
        let glass = match AnyClass::get(c"NSGlassEffectView") {
            Some(_) => Glass::Liquid,
            None => Glass::Blurred,
        };
        Self {
            window,
            backdrop,
            views: HashMap::new(),
            glass,
            main_thread,
        }
    }

    /// Returns how the system wants windows to look. The transparency of the glass is up to its
    /// views.
    pub fn appearance(&self) -> Appearance {
        let workspace = NSWorkspace::sharedWorkspace();
        Appearance {
            glass: self.glass,
            contrast: if workspace.accessibilityDisplayShouldIncreaseContrast() {
                Contrast::Increased
            } else {
                Contrast::Standard
            },
            motion: if workspace.accessibilityDisplayShouldReduceMotion() {
                Motion::Reduced
            } else {
                Motion::Full
            },
        }
    }

    /// Returns whether a point on the screen is on the glass.
    pub fn contains(&self, point: NSPoint) -> bool {
        let frame = self.window.frame();
        // AppKit measures upwards from the bottom of the window.
        let point = pos2(
            (point.x - frame.origin.x) as f32,
            (frame.origin.y + frame.size.height - point.y) as f32,
        );
        self.views.values().any(|(pane, _)| pane.contains(point))
    }

    /// Changes how opaque all glass is, from 0 to 1.
    pub fn set_opacity(&self, opacity: f32) {
        self.backdrop.setAlphaValue(opacity.into());
    }

    /// Shows the glass of the latest frame instead of the one before, in a window of the given
    /// height.
    pub fn update(&mut self, panes: Vec<Pane>, height: f32) {
        self.arrange(f64::from(height));
        self.views.retain(|id, (_, view)| {
            let is_used = panes.iter().any(|pane| pane.id == *id);
            if !is_used {
                view.as_view().removeFromSuperview();
            }
            is_used
        });
        for pane in panes {
            if let Some((last, view)) = self.views.get_mut(&pane.id) {
                if *last != pane {
                    view.show(pane);
                    *last = pane;
                }
                continue;
            }
            let view = View::new(self.glass, self.main_thread);
            view.show(pane);
            if let Some(content) = self.backdrop.contentView() {
                content.addSubview(view.as_view());
            }
            self.views.insert(pane.id, (pane, view));
        }
    }

    /// Changes the height of the window, whose upper edge stays where it is, and puts the glass
    /// behind it. An empty part of the window would take clicks from the windows behind it.
    fn arrange(&self, height: f64) {
        let mut frame = self.window.frame();
        if frame.size.height != height {
            frame.origin.y += frame.size.height - height;
            frame.size.height = height;
            self.window.setFrame_display(frame, true);
        }
        let backdrop = NSRect::new(
            NSPoint::new(
                frame.origin.x - SHADOW_ROOM,
                frame.origin.y + height - BACKDROP_HEIGHT,
            ),
            NSSize::new(frame.size.width + 2.0 * SHADOW_ROOM, BACKDROP_HEIGHT),
        );
        if self.backdrop.frame() != backdrop {
            self.backdrop.setFrame_display(backdrop, true);
        }
    }
}

/// Attaches a window to another one, so that they move, appear, and disappear together.
#[expect(
    unsafe_code,
    reason = "there is no safe call that keeps two windows together"
)]
fn attach(window: &NSWindow, backdrop: &NSWindow) {
    // SAFETY: Neither window closes before the application quits, so their references to each other
    // stay valid, and the new window cannot be an ancestor of the other one.
    unsafe { window.addChildWindow_ordered(backdrop, NSWindowOrderingMode::Below) };
}

impl View {
    /// Creates a view that is not in a window yet.
    fn new(glass: Glass, main_thread: MainThreadMarker) -> Self {
        if glass == Glass::Liquid {
            let glass = NSGlassEffectView::new(main_thread);
            let shade = NSBox::new(main_thread);
            shade.setBoxType(NSBoxType::Custom);
            shade.setTitlePosition(NSTitlePosition::NoTitle);
            shade.setBorderWidth(0.0);
            shade.setContentViewMargins(NSSize::ZERO);
            shade.setFillColor(&NSColor::colorWithWhite_alpha(0.0, SHADE));
            shade.setContentView(Some(&glass));
            return Self::Liquid { shade, glass };
        }
        let view = NSVisualEffectView::new(main_thread);
        view.setMaterial(NSVisualEffectMaterial::Popover);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setState(NSVisualEffectState::Active);
        view.setWantsLayer(true);
        Self::Blurred(view)
    }

    /// Returns the view without its details.
    fn as_view(&self) -> &NSView {
        match self {
            Self::Liquid { shade, .. } => shade,
            Self::Blurred(view) => view,
        }
    }

    /// Changes the view to show a piece of glass.
    fn show(&self, pane: Pane) {
        let radius = f64::from(pane.radius);
        match self {
            Self::Liquid { shade, glass } => {
                shade.setCornerRadius(radius);
                glass.setCornerRadius(radius);
            }
            Self::Blurred(view) => {
                if let Some(layer) = view.layer() {
                    layer.setCornerRadius(radius);
                    layer.setMasksToBounds(true);
                }
            }
        }
        // AppKit measures upwards from the bottom of the window.
        let origin = NSPoint::new(
            SHADOW_ROOM + f64::from(pane.rect.left()),
            BACKDROP_HEIGHT - f64::from(pane.rect.bottom()),
        );
        let size = NSSize::new(f64::from(pane.rect.width()), f64::from(pane.rect.height()));
        let view = self.as_view();
        view.setFrame(NSRect::new(origin, size));
        view.setAlphaValue(f64::from(pane.opacity));
    }
}
