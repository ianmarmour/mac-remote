//! Asks macOS to open the application at login.

#![expect(
    unsafe_code,
    reason = "the bindings to the framework for login items consider every call unsafe"
)]

use mac_remote::controller::AtLogin;
use objc2_foundation::NSAppleEventManager;
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use tracing::{info, warn};

/// The part of the event that opens an application which says why.
const REASON: u32 = u32::from_be_bytes(*b"prdt");
/// The reason for opening an application at login.
const LOGIN: u32 = u32::from_be_bytes(*b"lgit");

/// Returns whether macOS opens the application at login.
pub fn is_enabled() -> bool {
    status() == SMAppServiceStatus::Enabled
}

/// Lets macOS open the application at login, or not. If the user forbade it before, this shows the
/// system settings that allow it.
pub fn set(choice: AtLogin) {
    // SAFETY: The calls have no requirements.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        match choice {
            AtLogin::Open => service.registerAndReturnError(),
            AtLogin::StayClosed => service.unregisterAndReturnError(),
        }
    };
    let status = status();
    match result {
        Ok(()) => info!(?choice, ?status, "login item changed"),
        Err(error) => {
            warn!(?choice, ?status, error = %error.localizedDescription(), "login item not changed")
        }
    }
    if choice == AtLogin::Open && status == SMAppServiceStatus::RequiresApproval {
        // SAFETY: The call has no requirements.
        unsafe { SMAppService::openSystemSettingsLoginItems() };
    }
}

/// Returns whether macOS is opening the application because the user logged in. Only valid while the
/// application starts.
pub fn is_opening() -> bool {
    NSAppleEventManager::sharedAppleEventManager()
        .currentAppleEvent()
        .and_then(|event| event.paramDescriptorForKeyword(REASON))
        .is_some_and(|reason| reason.enumCodeValue() == LOGIN)
}

/// Returns what macOS thinks of opening the application at login.
fn status() -> SMAppServiceStatus {
    // SAFETY: The calls have no requirements.
    unsafe { SMAppService::mainAppService().status() }
}
