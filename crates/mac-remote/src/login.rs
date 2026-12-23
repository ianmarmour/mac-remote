//! Lets macOS open the application at login, if the user wants that.

#![expect(
    unsafe_code,
    reason = "the bindings to the framework for login items consider every call unsafe"
)]

use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
use objc2_foundation::{MainThreadMarker, NSAppleEventManager, NSString, ns_string};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use tracing::{info, warn};

use crate::APP_NAME;

/// The part of the event that opens an application which says why.
const REASON: u32 = u32::from_be_bytes(*b"prdt");
/// The reason for opening an application at login.
const LOGIN: u32 = u32::from_be_bytes(*b"lgit");

/// Returns whether macOS is opening the application because the user logged in. Only valid while the
/// application starts.
pub fn is_opening() -> bool {
    NSAppleEventManager::sharedAppleEventManager()
        .currentAppleEvent()
        .and_then(|event| event.paramDescriptorForKeyword(REASON))
        .is_some_and(|reason| reason.enumCodeValue() == LOGIN)
}

/// Asks the user whether to open the application at login, unless macOS already does. Returns after
/// the answer.
pub fn ask(main_thread: MainThreadMarker) {
    if status() == SMAppServiceStatus::Enabled {
        return;
    }
    let alert = NSAlert::new(main_thread);
    alert.setMessageText(&NSString::from_str(&format!("Open {APP_NAME} at login?")));
    alert.setInformativeText(ns_string!(
        "It stays in the menu bar until you need it. You can change this in System Settings › General \
         › Login Items."
    ));
    alert.addButtonWithTitle(ns_string!("Open at Login"));
    let decline = alert.addButtonWithTitle(ns_string!("Don’t Open"));
    decline.setKeyEquivalent(ns_string!("\u{1b}"));
    info!("asking about the login item");
    if alert.runModal() == NSAlertFirstButtonReturn {
        enable();
    } else {
        info!("login item declined");
    }
}

/// Lets macOS open the application at login. If the user forbade it before, this shows the system
/// settings that allow it.
fn enable() {
    // SAFETY: The calls have no requirements.
    let result = unsafe { SMAppService::mainAppService().registerAndReturnError() };
    let status = status();
    match result {
        Ok(()) => info!(?status, "login item added"),
        Err(error) => {
            warn!(?status, error = %error.localizedDescription(), "login item not added");
        }
    }
    if status == SMAppServiceStatus::RequiresApproval {
        // SAFETY: The call has no requirements.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}

/// Returns what macOS thinks of opening the application at login.
fn status() -> SMAppServiceStatus {
    // SAFETY: The calls have no requirements.
    unsafe { SMAppService::mainAppService().status() }
}
