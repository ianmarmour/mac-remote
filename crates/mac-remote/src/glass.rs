//! Glass that macOS draws under the interface.

use std::collections::HashMap;

use eframe::egui::Id;
use mac_remote::interface::{Appearance, Contrast, Glass, Motion, Pane};
use objc2::{rc::Retained, runtime::AnyClass};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBox, NSBoxType, NSColor, NSGlassEffectView, NSTitlePosition,
    NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};

/// How much light the shade under Liquid Glass absorbs, from 0 to 1. Over something white, the glass
/// may become as light as the symbols on it otherwise.
const SHADE: f64 = 0.2;

/// The glass under the interface.
pub struct GlassLayer {
    /// The window.
    window: Retained<NSWindow>,
    /// Holds the views, below the one that the interface is drawn on.
    container: Retained<NSView>,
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
    /// Prepares a window for glass.
    pub fn new(window: Retained<NSWindow>, main_thread: MainThreadMarker) -> Option<Self> {
        let content = window.contentView()?;
        // The content fills the window's frame, which only this call reaches without unsafe code.
        let button = window.standardWindowButton(NSWindowButton::CloseButton)?;
        let frame = content.ancestorSharedWithView(&button)?;
        let container = NSView::new(main_thread);
        container.setFrame(content.frame());
        container.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        frame.addSubview_positioned_relativeTo(
            &container,
            NSWindowOrderingMode::Below,
            Some(&content),
        );
        let glass = match AnyClass::get(c"NSGlassEffectView") {
            Some(_) => Glass::Liquid,
            None => Glass::Blurred,
        };
        Some(Self {
            window,
            container,
            views: HashMap::new(),
            glass,
            main_thread,
        })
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

    /// Shows the glass of the latest frame instead of the one before, in a window of the given
    /// height.
    pub fn update(&mut self, panes: Vec<Pane>, height: f32) {
        self.resize(f64::from(height));
        self.views.retain(|id, (_, view)| {
            let is_used = panes.iter().any(|pane| pane.id == *id);
            if !is_used {
                view.as_view().removeFromSuperview();
            }
            is_used
        });
        let height = self.container.bounds().size.height;
        for pane in panes {
            if let Some((last, view)) = self.views.get_mut(&pane.id) {
                if *last != pane {
                    view.show(pane, height);
                    *last = pane;
                }
                continue;
            }
            let view = View::new(self.glass, self.main_thread);
            // Keeps the distance to the upper edge when the height of the window changes.
            view.as_view()
                .setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
            view.show(pane, height);
            self.container.addSubview(view.as_view());
            self.views.insert(pane.id, (pane, view));
        }
    }

    /// Changes the height of the window, whose upper edge stays where it is.
    fn resize(&self, height: f64) {
        let mut frame = self.window.frame();
        if frame.size.height != height {
            frame.origin.y += frame.size.height - height;
            frame.size.height = height;
            self.window.setFrame_display(frame, true);
        }
    }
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

    /// Changes the view to show a piece of glass in a window with content of the given height.
    fn show(&self, pane: Pane, height: f64) {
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
            f64::from(pane.rect.left()),
            height - f64::from(pane.rect.bottom()),
        );
        let size = NSSize::new(f64::from(pane.rect.width()), f64::from(pane.rect.height()));
        let view = self.as_view();
        view.setFrame(NSRect::new(origin, size));
        view.setAlphaValue(f64::from(pane.opacity));
    }
}
