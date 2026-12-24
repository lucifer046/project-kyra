use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, PCWSTR};

/// Joins this thread to the multithreaded COM apartment. Safe to call repeatedly; a thread
/// already in another apartment keeps it.
pub fn com() {
    // SAFETY: plain COM initialisation; failure (already initialised) is fine to ignore.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// A NUL-terminated wide string that lives as long as the returned HSTRING.
pub fn wide(s: &str) -> HSTRING {
    HSTRING::from(s)
}

pub fn pcwstr(h: &HSTRING) -> PCWSTR {
    PCWSTR(h.as_ptr())
}

/// Turns a wide buffer up to its first NUL into a String.
pub fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}
