//! OS credentials never enter the project file, network payload, or logs.
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Silent,
    // Only the two "Use saved login" buttons can request a system prompt.
    UserRequested,
}

#[cfg(target_os = "macos")]
const SERVICE: &str = "dev.agentcanvas.desktop";

#[cfg(target_os = "macos")]
fn with_keychain<T>(access: Access, run: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    use security_framework::os::macos::keychain::SecKeychain;
    use std::sync::Mutex;
    // The file-based login keychain's UI switch is process-wide. Serialize
    // all our reads AND mutations and preserve an already-disabled state.
    static KEYCHAIN: Mutex<()> = Mutex::new(());
    #[cfg(not(test))]
    if rune::is_headless() {
        return Err("Account storage is unavailable in previews.".into());
    }
    let _lock = KEYCHAIN.lock().map_err(|_| "Keychain unavailable.")?;
    let _quiet = if access == Access::Silent
        && SecKeychain::user_interaction_allowed().map_err(|_| "Keychain unavailable.")?
    {
        Some(SecKeychain::disable_user_interaction().map_err(|_| "Keychain unavailable.")?)
    } else {
        None
    };
    run()
}

#[cfg(target_os = "macos")]
pub(super) fn read<T: DeserializeOwned>(name: &str, access: Access) -> Result<Option<T>, String> {
    with_keychain(
        access,
        || match security_framework::passwords::get_generic_password(SERVICE, name) {
            Ok(data) => serde_json::from_slice(&data)
                .map(Some)
                .map_err(|_| "Could not read a saved login.".into()),
            Err(e) if e.code() == -25300 => Ok(None),
            Err(_) => Err("The saved login is locked. You can try again when ready.".into()),
        },
    )
}
#[cfg(target_os = "macos")]
pub fn write(name: &str, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| "Could not encode account.".to_string())?;
    with_keychain(Access::Silent, || {
        security_framework::passwords::set_generic_password(SERVICE, name, &bytes)
            .map_err(|_| "Could not save this login to Keychain.".into())
    })
}
#[cfg(target_os = "macos")]
pub fn delete(name: &str) -> Result<(), String> {
    with_keychain(
        Access::Silent,
        || match security_framework::passwords::delete_generic_password(SERVICE, name) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(_) => Err("Could not remove the saved login from Keychain.".into()),
        },
    )
}

#[cfg(not(target_os = "macos"))]
pub(super) fn read<T: DeserializeOwned>(_: &str, _: Access) -> Result<Option<T>, String> {
    Ok(None)
}
#[cfg(not(target_os = "macos"))]
pub fn write(_: &str, _: &impl Serialize) -> Result<(), String> {
    Err("Secure account storage requires macOS in this build.".into())
}
#[cfg(not(target_os = "macos"))]
pub fn delete(_: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use security_framework::os::macos::keychain::SecKeychain;
    #[test]
    fn background_access_is_silent_and_restores_prior_state_on_error() {
        // No account queries. Exercise the real guard even on a locked Mac.
        let before = SecKeychain::user_interaction_allowed().unwrap();
        let result: Result<(), String> = with_keychain(Access::Silent, || {
            assert!(!SecKeychain::user_interaction_allowed().unwrap());
            Err("denied".into())
        });
        assert!(result.is_err());
        assert_eq!(SecKeychain::user_interaction_allowed().unwrap(), before);
        let _already_quiet = SecKeychain::disable_user_interaction().unwrap();
        with_keychain(Access::Silent, || Ok(())).unwrap();
        assert!(!SecKeychain::user_interaction_allowed().unwrap());
    }
}
