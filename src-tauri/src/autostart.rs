//! "Open with Windows": the same `KonMenu.lnk` in the user's Startup folder that the installer creates,
//! so turning it on here and in the installer never opens KonMenu twice.
use std::fs;
use std::path::{Path, PathBuf};

use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::RegKey;

use crate::app_icons;

const SHORTCUT: &str = "KonMenu.lnk";
const CSIDL_STARTUP: i32 = 7;
/// Task Manager keeps its own on/off switch for Startup shortcuts here
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

fn shortcut_path() -> Result<PathBuf, String> {
    app_icons::shell_folder(CSIDL_STARTUP)
        .map(|dir| dir.join(SHORTCUT))
        .ok_or_else(|| "Startup folder not found".into())
}

/// The first byte is odd when the user turned the shortcut off in Task Manager
fn is_off_in_task_manager(value: &[u8]) -> bool {
    value.first().is_some_and(|b| b & 1 == 1)
}

fn turned_off_in_task_manager() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(APPROVED, KEY_READ)
        .and_then(|k| k.get_raw_value(SHORTCUT))
        .is_ok_and(|v| is_off_in_task_manager(&v.bytes))
}

fn forget_task_manager_choice() {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(APPROVED, KEY_SET_VALUE) {
        let _ = key.delete_value(SHORTCUT);
    }
}

fn opens_an_existing_exe(lnk: &Path) -> bool {
    app_icons::read_lnk_info(lnk).is_some_and(|(target, _, _)| Path::new(&target).is_file())
}

fn write_shortcut(lnk: &Path, exe: &Path) -> Result<(), String> {
    app_icons::ensure_com();
    let folder = exe.parent().unwrap_or(Path::new("."));
    (|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe))?;
        // --tray: open in the tray and play the start-up voice
        link.SetArguments(&HSTRING::from("--tray"))?;
        link.SetWorkingDirectory(&HSTRING::from(folder))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk), true)
    })()
    .map_err(|e: windows::core::Error| e.message())
}

pub fn is_on() -> bool {
    shortcut_path().is_ok_and(|lnk| opens_an_existing_exe(&lnk)) && !turned_off_in_task_manager()
}

pub fn set(on: bool) -> Result<(), String> {
    let lnk = shortcut_path()?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        write_shortcut(&lnk, &exe)?;
    } else if lnk.exists() {
        fs::remove_file(&lnk).map_err(|e| e.to_string())?;
    }
    forget_task_manager_choice();
    Ok(())
}

/// KonMenu's folder was moved: the shortcut is still there but opens nothing, so point it at this exe.
pub fn repair() {
    let (Ok(lnk), Ok(exe)) = (shortcut_path(), std::env::current_exe()) else { return };
    if lnk.is_file() && !opens_an_existing_exe(&lnk) {
        let _ = write_shortcut(&lnk, &exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_opens_the_exe_in_the_tray() {
        let dir = std::env::temp_dir().join(format!("kon_autostart_{}", std::process::id())).join("Thư mục có dấu");
        fs::create_dir_all(&dir).unwrap();
        let (exe, lnk) = (dir.join("konmenu-launcher.exe"), dir.join(SHORTCUT));
        fs::write(&exe, b"").unwrap();
        assert!(!opens_an_existing_exe(&lnk));
        write_shortcut(&lnk, &exe).unwrap();
        let (target, args, _) = app_icons::read_lnk_info(&lnk).unwrap();
        assert!(target.ends_with(r"Thư mục có dấu\konmenu-launcher.exe"), "{target}");
        assert_eq!(args, "--tray");
        assert!(opens_an_existing_exe(&lnk));
        fs::remove_file(&exe).unwrap();
        assert!(!opens_an_existing_exe(&lnk), "a moved KonMenu must not count as on");
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn task_manager_switch_is_read() {
        assert!(is_off_in_task_manager(&[3, 0, 0, 0]));
        assert!(!is_off_in_task_manager(&[2, 0, 0, 0]));
        assert!(!is_off_in_task_manager(&[]));
    }
}
