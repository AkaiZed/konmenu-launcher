//! Plays the chosen voice when Windows shuts down or restarts (Windows itself stopped playing `SystemExit`).

use std::path::PathBuf;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, MSG, WM_QUERYENDSESSION,
    WNDCLASSW,
};

use crate::win::{play_wav_file_and_wait, to_wide};

/// Window class, also how a test script finds the window
const CLASS: &str = "KonMenuShutdownVoice";
const ENDSESSION_CLOSEAPP: u32 = 0x1;
const ENDSESSION_LOGOFF: u32 = 0x8000_0000;

type VoiceFn = Box<dyn Fn() -> Option<PathBuf> + Send + Sync>;
static VOICE: OnceLock<VoiceFn> = OnceLock::new();

/// False for a sign-out and for an installer that only wants this app closed.
fn is_power_off(reason: LPARAM) -> bool {
    reason as u32 & (ENDSESSION_LOGOFF | ENDSESSION_CLOSEAPP) == 0
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_QUERYENDSESSION {
        // Must finish here: at WM_ENDSESSION the window library (tao) exits the process at once.
        // Windows waits about 5 seconds for the answer; the longest voice takes 2.7.
        if is_power_off(lparam) {
            if let Some(wav) = VOICE.get().and_then(|voice| voice()) {
                let _ = play_wav_file_and_wait(&wav);
            }
        }
        return 1;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// `voice` is asked at shutdown time, so it always returns the current choice.
pub fn start(voice: impl Fn() -> Option<PathBuf> + Send + Sync + 'static) {
    if VOICE.set(Box::new(voice)).is_err() {
        return;
    }
    // Its own thread: a voice playing never blocks the interface
    std::thread::spawn(|| unsafe {
        let class = to_wide(CLASS);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        // Hidden but top-level: message-only windows are not told about shutdown
        let null = std::ptr::null_mut();
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null, null, null, std::ptr::null());
        if hwnd.is_null() {
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_shutdown_and_restart_play_the_voice() {
        assert!(is_power_off(0));
        assert!(!is_power_off(ENDSESSION_LOGOFF as LPARAM));
        assert!(!is_power_off(ENDSESSION_LOGOFF as i32 as LPARAM)); // sign-extended form
        assert!(!is_power_off(ENDSESSION_CLOSEAPP as LPARAM));
    }
}
