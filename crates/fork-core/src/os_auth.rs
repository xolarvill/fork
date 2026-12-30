use zeroize::Zeroizing;

use crate::error::ForkError;

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use windows::core::HSTRING;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    pub fn biometric_available() -> bool {
        let handle = std::thread::spawn(|| {
            let op = UserConsentVerifier::CheckAvailabilityAsync().ok()?;
            let avail = op.join().ok()?;
            Some(avail == UserConsentVerifierAvailability::Available)
        });
        handle.join().ok().flatten().unwrap_or(false)
    }

    pub fn verify_biometric(reason: &str) -> Result<(), ForkError> {
        let msg = reason.to_string();
        let res = std::thread::spawn(move || -> Result<(), ForkError> {
            let avail = UserConsentVerifier::CheckAvailabilityAsync()
                .map_err(|e| ForkError::Crypto(format!("win hello check: {e}")))?
                .join()
                .map_err(|e| ForkError::Crypto(format!("win hello check await: {e}")))?;
            if avail != UserConsentVerifierAvailability::Available {
                return Err(ForkError::BiometricUnavailable);
            }
            let hmsg = HSTRING::from(msg);
            let result = UserConsentVerifier::RequestVerificationAsync(&hmsg)
                .map_err(|e| ForkError::Crypto(format!("win hello request: {e}")))?
                .join()
                .map_err(|e| ForkError::Crypto(format!("win hello await: {e}")))?;
            if result == UserConsentVerificationResult::Verified {
                Ok(())
            } else {
                Err(ForkError::BiometricCancelled)
            }
        })
        .join()
        .map_err(|_| ForkError::Crypto("biometric thread panicked".to_string()))?;
        res
    }

    pub fn os_protect_bytes(data: &[u8]) -> Result<Vec<u8>, ForkError> {
        let input = DataBlob {
            cb_data: data.len() as u32,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(ForkError::Crypto("DPAPI CryptProtectData failed".to_string()));
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
        let out = slice.to_vec();
        unsafe {
            let _ = LocalFree(output.pb_data as *mut c_void);
        }
        Ok(out)
    }

    pub fn os_unprotect_bytes(blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, ForkError> {
        let input = DataBlob {
            cb_data: blob.len() as u32,
            pb_data: blob.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(ForkError::Crypto("DPAPI CryptUnprotectData failed".to_string()));
        }
        let slice = unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) };
        let out = Zeroizing::new(slice.to_vec());
        unsafe {
            // Best-effort scrub before LocalFree
            std::ptr::write_bytes(output.pb_data, 0, output.cb_data as usize);
            let _ = LocalFree(output.pb_data as *mut c_void);
        }
        Ok(out)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::process::Command;

    const KEYCHAIN_SERVICE: &str = "dev.fork.app.vmk";
    const KEYCHAIN_ACCOUNT: &str = "default";

    pub fn biometric_available() -> bool {
        // Basic check; full LAContext Touch ID binding runs during macOS verification pass.
        cfg!(target_os = "macos")
    }

    pub fn verify_biometric(_reason: &str) -> Result<(), ForkError> {
        // Placeholder until tested with signed LocalAuthentication on macOS.
        Err(ForkError::BiometricUnavailable)
    }

    pub fn os_protect_bytes(data: &[u8]) -> Result<Vec<u8>, ForkError> {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        let encoded = B64.encode(data);
        let status = Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
                &encoded,
            ])
            .status()
            .map_err(|e| ForkError::Crypto(format!("keychain write: {e}")))?;
        if !status.success() {
            return Err(ForkError::Crypto("keychain write failed".to_string()));
        }
        Ok(b"macos-keychain-ref".to_vec())
    }

    pub fn os_unprotect_bytes(_blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, ForkError> {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        let out = Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                KEYCHAIN_SERVICE,
                "-a",
                KEYCHAIN_ACCOUNT,
                "-w",
            ])
            .output()
            .map_err(|e| ForkError::Crypto(format!("keychain read: {e}")))?;
        if !out.status.success() {
            return Err(ForkError::Crypto("keychain read failed".to_string()));
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let bytes = B64
            .decode(s)
            .map_err(|e| ForkError::Crypto(format!("keychain decode: {e}")))?;
        Ok(Zeroizing::new(bytes))
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod imp {
    use super::*;

    pub fn biometric_available() -> bool {
        false
    }

    pub fn verify_biometric(_reason: &str) -> Result<(), ForkError> {
        Err(ForkError::BiometricUnavailable)
    }

    pub fn os_protect_bytes(_data: &[u8]) -> Result<Vec<u8>, ForkError> {
        Err(ForkError::BiometricUnavailable)
    }

    pub fn os_unprotect_bytes(_blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, ForkError> {
        Err(ForkError::BiometricUnavailable)
    }
}

pub fn biometric_available() -> bool {
    imp::biometric_available()
}

pub fn verify_biometric(reason: &str) -> Result<(), ForkError> {
    imp::verify_biometric(reason)
}

pub fn os_protect_bytes(data: &[u8]) -> Result<Vec<u8>, ForkError> {
    imp::os_protect_bytes(data)
}

pub fn os_unprotect_bytes(blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, ForkError> {
    imp::os_unprotect_bytes(blob)
}
