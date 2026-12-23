//! The mark that macOS 27 draws on an icon in the menu bar while its window is open.
//!
//! macOS starts a session with the mark when the user clicks the icon. The application ends it.

#![expect(
    unsafe_code,
    clippy::missing_safety_doc,
    reason = "the bindings to AppKit don't include these calls yet"
)]

use std::{cell::Cell, time::Instant};

use mac_remote::panel::Click;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, extern_protocol, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::NSStatusItem;
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use tracing::debug;

use crate::click::{self, Reporter};

extern_protocol!(
    /// Learns when macOS starts and ends a session.
    #[name = "NSStatusItemExpandedInterfaceDelegate"]
    unsafe trait SessionDelegate: NSObjectProtocol {
        /// The user clicked the icon.
        #[unsafe(method(statusItem:didBeginExpandedInterfaceSession:))]
        fn began(&self, item: &NSStatusItem, session: &AnyObject);

        /// The application or macOS ended the session.
        #[unsafe(method(statusItemDidEndExpandedInterfaceSession:animated:))]
        fn ended(&self, item: &NSStatusItem, animated: bool);
    }
);

/// What reacts to a session.
struct Reaction {
    /// Receives the clicks on the icon.
    reporter: Reporter,
    /// When the latest session for the window started, if it didn't end.
    start: Cell<Option<Instant>>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and this one doesn't implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Reaction]
    struct Observer;

    // SAFETY: `NSObjectProtocol` has no requirements.
    unsafe impl NSObjectProtocol for Observer {}

    // SAFETY: The signatures match the ones of the protocol.
    unsafe impl SessionDelegate for Observer {
        #[unsafe(method(statusItem:didBeginExpandedInterfaceSession:))]
        fn began(&self, item: &NSStatusItem, _session: &AnyObject) {
            // The icon only has a menu while a right click opens it.
            if item.menu(MainThreadMarker::from(self)).is_some() {
                debug!("menu opened");
                return;
            }
            debug!("session began");
            self.ivars().start.set(Some(Instant::now()));
            self.ivars().reporter.report(Click::Icon);
        }

        #[unsafe(method(statusItemDidEndExpandedInterfaceSession:animated:))]
        fn ended(&self, item: &NSStatusItem, _animated: bool) {
            debug!("session ended");
            let start = self.ivars().start.take();
            // The window stays open if macOS ends the session for any other reason than a click on
            // the icon.
            let button = item.button(MainThreadMarker::from(self));
            if start.is_some() && button.is_some_and(|button| click::is_at_pointer(&button)) {
                self.ivars().reporter.report(Click::Elsewhere);
            }
        }
    }
);

/// The sessions of an icon.
#[derive(Clone)]
pub struct Sessions {
    /// The icon.
    item: Retained<NSStatusItem>,
    /// Learns about the sessions. The icon doesn't keep it alive.
    observer: Retained<Observer>,
}

impl Sessions {
    /// Asks macOS for sessions, which it only has since version 27. Each one starts with a click on
    /// the icon.
    pub fn new(
        item: Retained<NSStatusItem>,
        reporter: Reporter,
        main_thread: MainThreadMarker,
    ) -> Option<Self> {
        if !item.respondsToSelector(sel!(setExpandedInterfaceDelegate:)) {
            return None;
        }
        let observer = Observer::alloc(main_thread).set_ivars(Reaction {
            reporter,
            start: Cell::new(None),
        });
        // SAFETY: `init` of `NSObject` has this signature.
        let observer: Retained<Observer> = unsafe { msg_send![super(observer), init] };
        // SAFETY: The method exists, and takes an object with the protocol that `Observer` has.
        let () = unsafe { msg_send![&item, setExpandedInterfaceDelegate: &*observer] };
        Some(Self { item, observer })
    }

    /// Returns when the current session for the window started, if there is one.
    pub fn start(&self) -> Option<Instant> {
        self.observer.ivars().start.get()
    }

    /// Ends the current session for the window, if there is one. The menu ends its own.
    pub fn end(&self) {
        if self.start().is_none() {
            return;
        }
        // SAFETY: The method exists where sessions do, and returns an object or nothing.
        let session: Option<Retained<AnyObject>> =
            unsafe { msg_send![&self.item, expandedInterfaceSession] };
        if let Some(session) = session {
            // SAFETY: Sessions have this method, which neither takes nor returns anything.
            let () = unsafe { msg_send![&session, cancel] };
        }
    }
}
