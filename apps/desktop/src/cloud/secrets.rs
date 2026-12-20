//! OS credentials never enter the project file, network payload, or logs.
use serde::{Serialize, de::DeserializeOwned};

#[cfg(target_os = "macos")]
const SERVICE: &str = "dev.agentcanvas.desktop";

#[cfg(target_os = "macos")]
pub fn read<T: DeserializeOwned>(name: &str) -> Result<Option<T>, String> {
    match security_framework::passwords::get_generic_password(SERVICE, name) {
        Ok(data) => serde_json::from_slice(&data)
            .map(Some)
            .map_err(|_| "Could not read a saved login.".into()),
        Err(e) if e.code() == -25300 => Ok(None),
        Err(_) => {
            Err("Allow Agent Canvas to read its Keychain entry to restore your login.".into())
        }
    }
}
#[cfg(target_os = "macos")]
pub fn write(name: &str, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|_| "Could not encode account.".to_string())?;
    security_framework::passwords::set_generic_password(SERVICE, name, &bytes)
        .map_err(|_| "Could not save your login in Keychain.".into())
}
#[cfg(target_os = "macos")]
pub fn delete(name: &str) -> Result<(), String> {
    match security_framework::passwords::delete_generic_password(SERVICE, name) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == -25300 => Ok(()),
        Err(_) => Err("Could not remove your login from Keychain.".into()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn read<T: DeserializeOwned>(_: &str) -> Result<Option<T>, String> {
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
