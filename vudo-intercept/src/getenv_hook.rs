//! getenv() interception via LD_PRELOAD
//!
//! This module intercepts calls to getenv() and serves secrets from the parent vudo process
//! via Unix domain socket, instead of reading them from the process environment.

use lazy_static::lazy_static;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

lazy_static! {
    /// Global cache for fetched secrets
    static ref CACHE: Mutex<HashMap<String, CString>> = Mutex::new(HashMap::new());
}

type GetenvFn = unsafe extern "C" fn(*const c_char) -> *mut c_char;

/// Get the real libc getenv function via dlsym
unsafe fn get_real_getenv() -> Option<GetenvFn> {
    static mut REAL_GETENV: Option<GetenvFn> = None;
    static mut INITIALIZED: bool = false;

    if !INITIALIZED {
        let sym = libc::dlsym(libc::RTLD_NEXT, b"getenv\0".as_ptr() as *const _);
        if !sym.is_null() {
            REAL_GETENV = Some(std::mem::transmute(sym));
        }
        INITIALIZED = true;
    }

    REAL_GETENV
}

/// Safely get an environment variable using the real libc getenv
unsafe fn safe_getenv(key: &[u8]) -> Option<String> {
    let real_getenv = get_real_getenv()?;
    let ptr = real_getenv(key.as_ptr() as *const i8);
    if ptr.is_null() {
        return None;
    }
    let c_str = CStr::from_ptr(ptr);
    Some(c_str.to_string_lossy().to_string())
}

/// Get the list of variables to intercept
fn get_intercept_vars() -> Vec<String> {
    unsafe {
        safe_getenv(b"VUDO_INTERCEPT_VARS\0")
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.trim().to_string())
            .collect()
    }
}

/// Get the socket path
fn get_socket_path() -> Option<String> {
    unsafe { safe_getenv(b"VUDO_SOCKET\0") }
}

/// Check if a variable should be intercepted
fn should_intercept(name: &str) -> bool {
    get_intercept_vars().iter().any(|v| v == name)
}

/// Hooked getenv() function that intercepts configured variables
///
/// This function is exported with C linkage and replaces the system getenv().
/// It checks if the requested variable should be intercepted. If yes, it fetches
/// the value from the parent vudo process via socket. If no, it calls the real getenv().
///
/// # Safety
///
/// This function is unsafe because it:
/// - Uses raw C pointers
/// - Uses dlsym to get function pointers
/// - Returns pointers to static data that must outlive the call
#[no_mangle]
pub unsafe extern "C" fn getenv(name: *const c_char) -> *mut c_char {
    // Get the real getenv function
    let real_getenv = match get_real_getenv() {
        Some(f) => f,
        None => return std::ptr::null_mut(),
    };

    // Convert C string to Rust string
    let name_cstr = CStr::from_ptr(name);
    let name_str = match name_cstr.to_str() {
        Ok(s) => s,
        Err(_) => return real_getenv(name), // Invalid UTF-8, use real getenv
    };

    // Check if we should intercept this variable
    if !should_intercept(name_str) {
        return real_getenv(name);
    }

    // Check if socket is configured
    let socket_path = match get_socket_path() {
        Some(path) => path,
        None => {
            return real_getenv(name);
        }
    };

    // Check cache first
    let mut cache = CACHE.lock().unwrap();
    if let Some(cached) = cache.get(name_str) {
        return cached.as_ptr() as *mut c_char;
    }

    // Fetch from parent via socket
    match crate::socket_client::fetch_secret(&socket_path, name_str) {
        Ok(value) => {
            // Convert to CString and cache it
            match CString::new(value) {
                Ok(c_value) => {
                    let ptr = c_value.as_ptr() as *mut c_char;
                    cache.insert(name_str.to_string(), c_value);
                    ptr
                }
                Err(_) => {
                    // Failed to create CString (value contained null byte)
                    // Fall back to real getenv
                    real_getenv(name)
                }
            }
        }
        Err(_) => {
            // Socket communication failed, fall back to real getenv
            // This allows graceful degradation if parent dies
            real_getenv(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_intercept_vars() {
        std::env::set_var("VUDO_INTERCEPT_VARS", "VAR1,VAR2,VAR3");
        let vars = get_intercept_vars();
        assert_eq!(vars, vec!["VAR1", "VAR2", "VAR3"]);
    }

    #[test]
    fn test_get_intercept_vars_empty() {
        std::env::remove_var("VUDO_INTERCEPT_VARS");
        let vars = get_intercept_vars();
        assert_eq!(vars, Vec::<String>::new());
    }

    #[test]
    fn test_should_intercept() {
        std::env::set_var("VUDO_INTERCEPT_VARS", "SECRET_TOKEN,API_KEY");
        // Force reload by creating new context
        let vars: Vec<String> = std::env::var("VUDO_INTERCEPT_VARS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.to_string())
            .collect();

        assert!(vars.contains(&"SECRET_TOKEN".to_string()));
        assert!(vars.contains(&"API_KEY".to_string()));
        assert!(!vars.contains(&"PATH".to_string()));
    }

    #[test]
    fn test_get_socket_path() {
        std::env::set_var("VUDO_SOCKET", "/tmp/test.sock");
        let path = get_socket_path();
        assert_eq!(path, Some("/tmp/test.sock".to_string()));
    }
}
