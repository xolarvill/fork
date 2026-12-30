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

    pub fn os_delete_protected_bytes() -> Result<(), ForkError> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{mpsc, Mutex};

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSError, NSString};

    const KEYCHAIN_SERVICE: &str = "dev.fork.desktop.vmk";
    const KEYCHAIN_ACCOUNT: &str = "default";

    const LA_POLICY_BIOMETRICS: isize = 1; // LAPolicyDeviceOwnerAuthenticationWithBiometrics
    const LA_POLICY_DEVICE_OWNER_AUTH: isize = 2; // LAPolicyDeviceOwnerAuthentication

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const ERR_SEC_SUCCESS: i32 = 0;
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

    #[link(name = "LocalAuthentication", kind = "framework")]
    extern "C" {
        static LAErrorDomain: *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        fn CFRelease(cf: *const c_void);
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external_representation: u8,
        ) -> *const c_void;
        fn CFDataCreate(alloc: *const c_void, bytes: *const u8, length: isize) -> *const c_void;
        fn CFDataGetBytePtr(the_data: *const c_void) -> *const u8;
        fn CFDataGetLength(the_data: *const c_void) -> isize;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecClass: *const c_void;
        static kSecClassGenericPassword: *const c_void;
        static kSecAttrService: *const c_void;
        static kSecAttrAccount: *const c_void;
        static kSecAttrAccessible: *const c_void;
        static kSecAttrAccessibleWhenUnlockedThisDeviceOnly: *const c_void;
        static kSecValueData: *const c_void;
        static kSecReturnData: *const c_void;
        static kSecMatchLimit: *const c_void;
        static kSecMatchLimitOne: *const c_void;

        fn SecItemAdd(attributes: *const c_void, result: *mut *const c_void) -> i32;
        fn SecItemCopyMatching(query: *const c_void, result: *mut *const c_void) -> i32;
        fn SecItemDelete(query: *const c_void) -> i32;
    }

    struct CfGuard(*const c_void);

    impl CfGuard {
        fn as_ptr(&self) -> *const c_void {
            self.0
        }
    }

    impl Drop for CfGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cf_string(s: &str) -> Result<CfGuard, ForkError> {
        let ptr = unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                0,
            )
        };
        if ptr.is_null() {
            return Err(ForkError::Crypto("CFStringCreateWithBytes failed".into()));
        }
        Ok(CfGuard(ptr))
    }

    fn cf_data(bytes: &[u8]) -> Result<CfGuard, ForkError> {
        let ptr = unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
        if ptr.is_null() {
            return Err(ForkError::Crypto("CFDataCreate failed".into()));
        }
        Ok(CfGuard(ptr))
    }

    fn cf_dict(keys: &[*const c_void], values: &[*const c_void]) -> Result<CfGuard, ForkError> {
        debug_assert_eq!(keys.len(), values.len());
        let ptr = unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            )
        };
        if ptr.is_null() {
            return Err(ForkError::Crypto("CFDictionaryCreate failed".into()));
        }
        Ok(CfGuard(ptr))
    }

    fn create_la_context() -> Option<Retained<AnyObject>> {
        // Reference LAErrorDomain so --release dead-stripping keeps LocalAuthentication linked.
        let _ = unsafe { LAErrorDomain };
        let cls = AnyClass::get(c"LAContext")?;
        unsafe { msg_send![cls, new] }
    }

    pub fn biometric_available() -> bool {
        let Some(ctx) = create_la_context() else {
            return false;
        };
        let mut err: *mut NSError = ptr::null_mut();
        let ok: Bool = unsafe {
            msg_send![&*ctx, canEvaluatePolicy: LA_POLICY_BIOMETRICS, error: &mut err]
        };
        ok.as_bool()
    }

    pub fn verify_biometric(reason: &str) -> Result<(), ForkError> {
        let ctx = create_la_context().ok_or(ForkError::BiometricUnavailable)?;
        let mut err: *mut NSError = ptr::null_mut();
        let can_eval: Bool = unsafe {
            msg_send![&*ctx, canEvaluatePolicy: LA_POLICY_DEVICE_OWNER_AUTH, error: &mut err]
        };
        if !can_eval.as_bool() {
            return Err(ForkError::BiometricUnavailable);
        }

        let ns_reason = NSString::from_str(reason);
        let (tx, rx) = mpsc::channel::<Result<(), ForkError>>();
        let tx_cell = Mutex::new(Some(tx));

        let reply = RcBlock::new(move |success: Bool, eval_err: *mut NSError| {
            let outcome = if success.as_bool() {
                Ok(())
            } else {
                let code = unsafe { eval_err.as_ref().map(|e| e.code()) }.unwrap_or(-1);
                match code {
                    // LAErrorUserCancel (-2), LAErrorSystemCancel (-4), LAErrorAppCancel (-9)
                    -2 | -4 | -9 => Err(ForkError::BiometricCancelled),
                    // LAErrorBiometryNotAvailable (-6), LAErrorBiometryNotEnrolled (-7)
                    -6 | -7 => Err(ForkError::BiometricUnavailable),
                    other => Err(ForkError::Crypto(format!(
                        "Touch ID verification failed (code {other})"
                    ))),
                }
            };
            if let Ok(mut guard) = tx_cell.lock() {
                if let Some(sender) = guard.take() {
                    let _ = sender.send(outcome);
                }
            }
        });

        unsafe {
            let _: () = msg_send![
                &*ctx,
                evaluatePolicy: LA_POLICY_DEVICE_OWNER_AUTH,
                localizedReason: &*ns_reason,
                reply: &*reply,
            ];
        }

        rx.recv()
            .map_err(|_| ForkError::Crypto("Touch ID reply channel closed".into()))?
    }

    pub(crate) fn keychain_write(service: &str, data: &[u8]) -> Result<Vec<u8>, ForkError> {
        let _ = keychain_delete(service);

        let service = cf_string(service)?;
        let account = cf_string(KEYCHAIN_ACCOUNT)?;
        let value = cf_data(data)?;

        let keys = unsafe {
            [
                kSecClass,
                kSecAttrService,
                kSecAttrAccount,
                kSecAttrAccessible,
                kSecValueData,
            ]
        };
        let values = unsafe {
            [
                kSecClassGenericPassword,
                service.as_ptr(),
                account.as_ptr(),
                kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                value.as_ptr(),
            ]
        };
        let attrs = cf_dict(&keys, &values)?;
        let status = unsafe { SecItemAdd(attrs.as_ptr(), ptr::null_mut()) };
        if status != ERR_SEC_SUCCESS {
            return Err(ForkError::Crypto(format!(
                "Keychain SecItemAdd failed (status {status})"
            )));
        }
        Ok(b"macos-keychain-v2".to_vec())
    }

    pub(crate) fn keychain_read(service: &str) -> Result<Zeroizing<Vec<u8>>, ForkError> {
        let service = cf_string(service)?;
        let account = cf_string(KEYCHAIN_ACCOUNT)?;

        let keys = unsafe {
            [
                kSecClass,
                kSecAttrService,
                kSecAttrAccount,
                kSecReturnData,
                kSecMatchLimit,
            ]
        };
        let values = unsafe {
            [
                kSecClassGenericPassword,
                service.as_ptr(),
                account.as_ptr(),
                kCFBooleanTrue,
                kSecMatchLimitOne,
            ]
        };
        let query = cf_dict(&keys, &values)?;
        let mut result_ptr: *const c_void = ptr::null();
        let status = unsafe { SecItemCopyMatching(query.as_ptr(), &mut result_ptr) };
        if status != ERR_SEC_SUCCESS || result_ptr.is_null() {
            return Err(ForkError::Crypto(format!(
                "Keychain SecItemCopyMatching failed (status {status})"
            )));
        }

        let result_guard = CfGuard(result_ptr);
        let len = unsafe { CFDataGetLength(result_guard.as_ptr()) };
        let byte_ptr = unsafe { CFDataGetBytePtr(result_guard.as_ptr()) };
        if len < 0 || (len > 0 && byte_ptr.is_null()) {
            return Err(ForkError::Crypto("Keychain returned invalid data".into()));
        }
        let slice = if len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(byte_ptr, len as usize) }
        };
        Ok(Zeroizing::new(slice.to_vec()))
    }

    pub(crate) fn keychain_delete(service: &str) -> Result<(), ForkError> {
        let service = cf_string(service)?;
        let account = cf_string(KEYCHAIN_ACCOUNT)?;

        let keys = unsafe { [kSecClass, kSecAttrService, kSecAttrAccount] };
        let values = unsafe { [kSecClassGenericPassword, service.as_ptr(), account.as_ptr()] };
        let query = cf_dict(&keys, &values)?;
        let status = unsafe { SecItemDelete(query.as_ptr()) };
        if status == ERR_SEC_SUCCESS || status == ERR_SEC_ITEM_NOT_FOUND {
            Ok(())
        } else {
            Err(ForkError::Crypto(format!(
                "Keychain SecItemDelete failed (status {status})"
            )))
        }
    }

    pub fn os_protect_bytes(data: &[u8]) -> Result<Vec<u8>, ForkError> {
        keychain_write(KEYCHAIN_SERVICE, data)
    }

    pub fn os_unprotect_bytes(_blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, ForkError> {
        keychain_read(KEYCHAIN_SERVICE)
    }

    pub fn os_delete_protected_bytes() -> Result<(), ForkError> {
        keychain_delete(KEYCHAIN_SERVICE)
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

    pub fn os_delete_protected_bytes() -> Result<(), ForkError> {
        Ok(())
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

pub fn os_delete_protected_bytes() -> Result<(), ForkError> {
    imp::os_delete_protected_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biometric_check_does_not_panic() {
        let _ = biometric_available();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keychain_roundtrip() {
        const TEST_SERVICE: &str = "dev.fork.desktop.vmk.unit-test";
        let payload = [0x42u8; 32];
        let write_res = imp::keychain_write(TEST_SERVICE, &payload);
        if write_res.is_ok() {
            let read_res = imp::keychain_read(TEST_SERVICE);
            let del_res = imp::keychain_delete(TEST_SERVICE);
            assert!(del_res.is_ok(), "keychain_delete failed: {del_res:?}");
            let read_bytes = read_res.expect("keychain_read failed");
            assert_eq!(read_bytes.as_slice(), &payload);
        } else {
            let _ = imp::keychain_delete(TEST_SERVICE);
            panic!("keychain_write failed: {write_res:?}");
        }
    }
}
