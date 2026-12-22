//! Icon of ONE chosen folder, through its `desktop.ini` (the "Folder" target in `app_icons` changes every folder).
//! Windows prefers a folder's own icon, so both can be used together.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL, INVALID_FILE_ATTRIBUTES,
};
use windows_sys::Win32::UI::Shell::{
    SHChangeNotify, SHGetSetFolderCustomSettings, SHCNE_UPDATEITEM, SHFOLDERCUSTOMSETTINGS,
};

use crate::app_icons::{ensure_com, is_kon_icon};
use crate::win::{launcher_dir, to_wide};

const FCSM_ICONFILE: u32 = 0x10;
const FCS_FORCEWRITE: u32 = 0x2;
const SHCNF_PATHW_FLUSH: u32 = 0x0005 | 0x1000;

/// What the folder looked like before KonMenu touched it.
#[derive(Clone, Serialize, Deserialize)]
struct FolderBackup {
    path: String,
    icon: String,
    /// `None` = the folder had no desktop.ini
    ini: Option<Vec<u8>>,
    ini_attrs: u32,
    folder_attrs: u32,
}

type Store = BTreeMap<String, FolderBackup>;

#[derive(Serialize)]
pub struct FolderIconItem {
    path: String,
    icon: String,
}

fn store_path() -> PathBuf {
    launcher_dir().join("folder_icon_backups.json")
}

/// A damaged file is an error, not an empty list: saving over it would lose the original icons.
fn load(path: &Path) -> Result<Store, String> {
    match fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Store::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn save(path: &Path, store: &Store) -> Result<(), String> {
    let json = serde_json::to_string(store).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

fn attrs(path: &Path) -> u32 {
    match unsafe { GetFileAttributesW(to_wide(&path.to_string_lossy()).as_ptr()) } {
        INVALID_FILE_ATTRIBUTES => FILE_ATTRIBUTE_NORMAL,
        a => a,
    }
}

fn set_attrs(path: &Path, attrs: u32) {
    unsafe { SetFileAttributesW(to_wide(&path.to_string_lossy()).as_ptr(), attrs) };
}

fn ini_path(folder: &Path) -> PathBuf {
    folder.join("desktop.ini")
}

/// The folder's own icon, whoever set it; `None` = it follows the general folder icon.
pub fn current_icon(folder: &Path) -> Option<String> {
    let raw = fs::read(ini_path(folder)).ok()?;
    let text = if raw.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = raw[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&raw).into_owned()
    };
    ["iconresource", "iconfile"].iter().find_map(|wanted| {
        text.lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            let value = value.trim();
            (key.trim().eq_ignore_ascii_case(wanted) && !value.is_empty()).then(|| value.to_string())
        })
    })
}

fn uses_kon_icon(folder: &Path) -> bool {
    current_icon(folder).is_some_and(|i| is_kon_icon(&i))
}

fn notify(folder: &Path) {
    let w = to_wide(&folder.to_string_lossy());
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW_FLUSH, w.as_ptr() as *const _, std::ptr::null()) };
}

/// Windows merges the icon into an existing desktop.ini, so a folder's other settings are kept.
fn write_icon(folder: &Path, icon: &Path) -> Result<(), String> {
    let mut icon_w = to_wide(&icon.to_string_lossy());
    let mut s: SHFOLDERCUSTOMSETTINGS = unsafe { std::mem::zeroed() };
    s.dwSize = std::mem::size_of::<SHFOLDERCUSTOMSETTINGS>() as u32;
    s.dwMask = FCSM_ICONFILE;
    s.pszIconFile = icon_w.as_mut_ptr();
    let folder_w = to_wide(&folder.to_string_lossy());
    let hr = unsafe { SHGetSetFolderCustomSettings(&mut s, folder_w.as_ptr(), FCS_FORCEWRITE) };
    if hr < 0 || !uses_kon_icon(folder) {
        return Err(format!("Không đổi được icon của {} (mã {hr:#010x})", folder.display()));
    }
    notify(folder);
    Ok(())
}

fn restore(b: &FolderBackup) -> Result<(), String> {
    let folder = Path::new(&b.path);
    // Folder deleted, or its icon was changed by the user since: nothing of ours is left to undo
    if !folder.is_dir() || !uses_kon_icon(folder) {
        return Ok(());
    }
    let ini = ini_path(folder);
    let shown_attrs = attrs(&ini);
    set_attrs(&ini, FILE_ATTRIBUTE_NORMAL); // hidden/system files cannot be overwritten
    let res = match &b.ini {
        Some(bytes) => fs::write(&ini, bytes),
        None => fs::remove_file(&ini),
    };
    if let Err(e) = res {
        set_attrs(&ini, shown_attrs);
        return Err(format!("{}: {e}", folder.display()));
    }
    if b.ini.is_some() {
        set_attrs(&ini, b.ini_attrs);
    }
    set_attrs(folder, b.folder_attrs);
    notify(folder);
    Ok(())
}

fn apply_in(store_file: &Path, base_dir: &Path, folder: &str, icon_file: &str) -> Result<(), String> {
    if icon_file.contains(['\\', '/']) || icon_file.contains("..") {
        return Err("Invalid icon filename".into());
    }
    let icon = base_dir.join("icon").join(icon_file);
    if !icon.exists() {
        return Err(format!("Icon not found: {}", icon.display()));
    }
    let dir = Path::new(folder);
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(format!("Không tìm thấy thư mục: {folder}"));
    }
    if dir.parent().is_none() {
        return Err("Hãy chọn một thư mục, không phải cả ổ đĩa.".into());
    }

    let mut store = load(store_file)?;
    let key = folder.to_lowercase();
    let previous = store.get(&key).cloned();
    let backup = match &previous {
        Some(b) if uses_kon_icon(dir) => FolderBackup { icon: icon_file.into(), ..b.clone() },
        _ => FolderBackup {
            path: folder.into(),
            icon: icon_file.into(),
            ini: match fs::read(ini_path(dir)) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            },
            ini_attrs: attrs(&ini_path(dir)),
            folder_attrs: attrs(dir),
        },
    };
    // Saved first: without a backup the icon must not change
    store.insert(key.clone(), backup);
    save(store_file, &store)?;
    write_icon(dir, &icon).inspect_err(|_| {
        match previous {
            Some(b) => store.insert(key, b),
            None => store.remove(&key),
        };
        let _ = save(store_file, &store);
    })
}

/// Resets one folder, or all of them; folders that fail stay listed so the user can retry.
fn reset_in(store_file: &Path, only: Option<&str>) -> Result<(), String> {
    let mut store = load(store_file)?;
    let only = only.map(str::to_lowercase);
    let mut errors = Vec::new();
    store.retain(|key, b| {
        if only.as_ref().is_some_and(|o| o != key) {
            return true;
        }
        match restore(b) {
            Ok(()) => false,
            Err(e) => {
                errors.push(e);
                true
            }
        }
    });
    if store_file.exists() {
        save(store_file, &store)?;
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn reapply_in(store_file: &Path, base_dir: &Path) {
    for b in load(store_file).unwrap_or_default().values() {
        let folder = Path::new(&b.path);
        let icon = base_dir.join("icon").join(&b.icon);
        if icon.exists() && uses_kon_icon(folder) {
            let _ = write_icon(folder, &icon);
        }
    }
}

pub fn list() -> Result<Vec<FolderIconItem>, String> {
    Ok(load(&store_path())?
        .into_values()
        .map(|b| FolderIconItem { path: b.path, icon: b.icon })
        .collect())
}

pub fn apply(base_dir: &Path, folder: &str, icon_file: &str) -> Result<(), String> {
    ensure_com();
    apply_in(&store_path(), base_dir, folder, icon_file)
}

/// `only` = one folder path, `None` = every folder.
pub fn reset(only: Option<&str>) -> Result<(), String> {
    ensure_com();
    reset_in(&store_path(), only)
}

/// Points folders that still use a K-ON! icon at the new data folder.
pub fn reapply(base_dir: &Path) {
    ensure_com();
    reapply_in(&store_path(), base_dir);
}

/// Shows the Windows folder picker; `None` = cancelled.
pub fn pick_folder(owner: isize, title: &str) -> Result<Option<String>, String> {
    ensure_com();
    let title_w = to_wide(title);
    let pick = || -> windows::core::Result<String> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            dialog.SetTitle(PCWSTR(title_w.as_ptr()))?;
            dialog.Show(Some(HWND(owner as *mut _)))?;
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path?)
        }
    };
    match pick() {
        Ok(path) => Ok(Some(path)),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
        Err(e) => Err(e.message()),
    }
}

/// These tests only touch temp folders and a temp backup file.
#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Returns (temp dir, store file, data folder with two icons, folder to change)
    fn scratch(name: &str) -> (Scratch, PathBuf, PathBuf, PathBuf) {
        ensure_com();
        let dir = std::env::temp_dir().join(format!("kon_folder_{name}_{}", std::process::id()));
        let (base, target) = (dir.join("data"), dir.join("Nhạc của tôi"));
        fs::create_dir_all(base.join("icon")).unwrap();
        fs::create_dir_all(&target).unwrap();
        for i in ["i01.ico", "i07.ico"] {
            fs::write(base.join("icon").join(i), b"ico").unwrap();
        }
        (Scratch(dir.clone()), dir.join("store.json"), base, target)
    }

    #[test]
    fn plain_folder_is_changed_and_restored_exactly() {
        let (_s, store, base, target) = scratch("plain");
        let before = attrs(&target);
        let t = target.to_string_lossy();
        assert_eq!(current_icon(&target), None);
        apply_in(&store, &base, &t, "i07.ico").unwrap();
        assert!(current_icon(&target).unwrap().contains(r"icon\i07.ico"));
        apply_in(&store, &base, &t, "i01.ico").unwrap(); // a second icon keeps the first backup
        assert!(current_icon(&target).unwrap().contains(r"icon\i01.ico"));
        reset_in(&store, Some(&t)).unwrap();
        assert!(!ini_path(&target).exists());
        assert_eq!(attrs(&target), before);
        assert!(load(&store).unwrap().is_empty());
    }

    #[test]
    fn resetting_one_folder_keeps_the_others() {
        let (s, store, base, first) = scratch("two");
        let second = s.0.join("second");
        fs::create_dir_all(&second).unwrap();
        for f in [&first, &second] {
            apply_in(&store, &base, &f.to_string_lossy(), "i07.ico").unwrap();
        }
        reset_in(&store, Some(&first.to_string_lossy())).unwrap();
        assert_eq!(current_icon(&first), None);
        assert!(uses_kon_icon(&second));
        reset_in(&store, None).unwrap();
        assert_eq!(current_icon(&second), None);
    }

    #[test]
    fn existing_desktop_ini_is_merged_then_restored_byte_for_byte() {
        let (_s, store, base, target) = scratch("ini");
        let original = b"[.ShellClassInfo]\r\nInfoTip=hello\r\nIconResource=C:\\Windows\\System32\\imageres.dll,-108\r\n";
        fs::write(ini_path(&target), original).unwrap();
        set_attrs(&ini_path(&target), 0x26); // hidden + system + archive, as Windows writes it
        assert!(current_icon(&target).unwrap().contains("imageres.dll"));
        apply_in(&store, &base, &target.to_string_lossy(), "i07.ico").unwrap();
        assert!(uses_kon_icon(&target));
        assert!(String::from_utf8_lossy(&fs::read(ini_path(&target)).unwrap()).contains("hello"));
        reset_in(&store, None).unwrap();
        assert_eq!(fs::read(ini_path(&target)).unwrap(), original);
        assert_eq!(attrs(&ini_path(&target)), 0x26);
    }

    #[test]
    fn moving_data_updates_the_icon_and_a_user_change_is_left_alone() {
        let (s, store, base, target) = scratch("move");
        apply_in(&store, &base, &target.to_string_lossy(), "i07.ico").unwrap();
        let moved = s.0.join("moved");
        fs::rename(&base, &moved).unwrap();
        reapply_in(&store, &moved);
        assert!(current_icon(&target).unwrap().to_lowercase().contains(r"moved\icon\i07.ico"));

        let own = b"[.ShellClassInfo]\r\nIconResource=C:\\mine\\game.ico,0\r\n";
        set_attrs(&ini_path(&target), FILE_ATTRIBUTE_NORMAL);
        fs::write(ini_path(&target), own).unwrap();
        reapply_in(&store, &moved);
        reset_in(&store, None).unwrap();
        assert_eq!(fs::read(ini_path(&target)).unwrap(), own);
    }

    #[test]
    fn damaged_backup_blocks_changes() {
        let (_s, store, base, target) = scratch("bad");
        fs::write(&store, "{oops").unwrap();
        assert!(apply_in(&store, &base, &target.to_string_lossy(), "i07.ico").is_err());
        assert!(!ini_path(&target).exists());
        assert_eq!(fs::read_to_string(&store).unwrap(), "{oops");
    }
}
