//! Gemini API key storage: macOS Keychain and Windows Credential Manager.
//!
//! `Credential::gemini()` uses the same names as Inkwell 1.6 so a key saved by
//! the previous app is picked up after upgrading.

/// Names a stored credential: the Keychain service and account on macOS, or
/// the Credential Manager target and user name on Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    pub service: String,
    pub account: String,
}

impl Credential {
    pub fn gemini() -> Self {
        if cfg!(target_os = "macos") {
            Self {
                service: "com.inkwell.app".into(),
                account: "gemini-api-key".into(),
            }
        } else {
            Self {
                service: "Inkwell/gemini-api-key".into(),
                account: "Inkwell".into(),
            }
        }
    }

    pub fn new(service: impl Into<String>, account: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            account: account.into(),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use keyring::Entry;

    use super::Credential;

    fn entry(credential: &Credential) -> Result<Entry, String> {
        Entry::new(&credential.service, &credential.account)
            .map_err(|error| format!("Keychain error: {error}"))
    }

    pub fn read(credential: &Credential) -> Result<Option<String>, String> {
        let entry = entry(credential)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value).filter(|key| !key.trim().is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(format!("Keychain error: {error}")),
        }
    }

    pub fn save(credential: &Credential, key: &str) -> Result<(), String> {
        entry(credential)?
            .set_password(key)
            .map_err(|error| format!("Keychain error: {error}"))
    }

    pub fn delete(credential: &Credential) -> Result<(), String> {
        match entry(credential)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(format!("Keychain error: {error}")),
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
        CredReadW, CredWriteW,
    };

    use super::Credential;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn read(credential: &Credential) -> Result<Option<String>, String> {
        let target = wide(&credential.service);
        let mut pointer: *mut CREDENTIALW = ptr::null_mut();
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pointer) };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            if error == ERROR_NOT_FOUND {
                return Ok(None);
            }
            return Err(format!("Credential Manager error {error}"));
        }
        if pointer.is_null() {
            return Ok(None);
        }
        let key = unsafe {
            let credential = &*pointer;
            let bytes = if credential.CredentialBlobSize > 0 && !credential.CredentialBlob.is_null()
            {
                std::slice::from_raw_parts(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
            } else {
                &[]
            };
            let value = String::from_utf8_lossy(bytes).to_string();
            CredFree(pointer as *const std::ffi::c_void);
            value
        };
        let trimmed = key.trim();
        if trimmed.is_empty() {
            Ok(None)
        } else {
            Ok(Some(trimmed.to_string()))
        }
    }

    pub fn save(credential: &Credential, key: &str) -> Result<(), String> {
        let mut target = wide(&credential.service);
        let mut username = wide(&credential.account);
        let mut bytes = key.as_bytes().to_vec();
        let raw = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: ptr::null_mut(),
            LastWritten: Default::default(),
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: ptr::null_mut(),
            UserName: username.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&raw, 0) };
        if ok == 0 {
            return Err(format!("Credential Manager error {}", unsafe {
                GetLastError()
            }));
        }
        Ok(())
    }

    pub fn delete(credential: &Credential) -> Result<(), String> {
        let target = wide(&credential.service);
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 {
            let error = unsafe { GetLastError() };
            if error != ERROR_NOT_FOUND {
                return Err(format!("Credential Manager error {error}"));
            }
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use super::Credential;

    pub fn read(_credential: &Credential) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub fn save(_credential: &Credential, _key: &str) -> Result<(), String> {
        Err("This system has no supported credential store.".into())
    }
    pub fn delete(_credential: &Credential) -> Result<(), String> {
        Ok(())
    }
}

pub fn read(credential: &Credential) -> Result<Option<String>, String> {
    platform::read(credential)
}

/// Saves a non-empty, already trimmed key.
pub fn save(credential: &Credential, key: &str) -> Result<(), String> {
    platform::save(credential, key)
}

pub fn delete(credential: &Credential) -> Result<(), String> {
    platform::delete(credential)
}
