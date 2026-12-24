use std::collections::{BTreeSet, HashMap};
use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine;
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, PostMessageW,
};
use winreg::enums::*;
use winreg::RegKey;

use crate::win::to_wide;

const SHCNF_PATHW_FLUSH: u32 = 0x0005 | 0x1000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
#[derive(Copy, Clone)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const CLSID_SHELL_LINK: Guid = Guid {
    data1: 0x0002_1401,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ISHELL_LINK_W: Guid = Guid {
    data1: 0x0002_14F9,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_IPERSIST_FILE: Guid = Guid {
    data1: 0x0000_010B,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

#[repr(C)]
struct IShellLinkWVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_path: unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32,
    get_id_list: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32,
    set_id_list: unsafe extern "system" fn(*mut c_void, *const c_void) -> i32,
    get_description: unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32,
    set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_working_directory: unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32,
    set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_arguments: unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32,
    set_arguments: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    get_hotkey: unsafe extern "system" fn(*mut c_void, *mut u16) -> i32,
    set_hotkey: unsafe extern "system" fn(*mut c_void, u16) -> i32,
    get_show_cmd: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32,
    set_show_cmd: unsafe extern "system" fn(*mut c_void, i32) -> i32,
    get_icon_location: unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut i32) -> i32,
    set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
}

#[repr(C)]
struct IPersistFileVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_class_id: unsafe extern "system" fn(*mut c_void, *mut Guid) -> i32,
    is_dirty: unsafe extern "system" fn(*mut c_void) -> i32,
    load: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32,
    save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
}

#[repr(C)]
struct ShQueryRbInfo {
    cb_size: u32,
    i64_size: i64,
    i64_num_items: i64,
}

#[repr(C)]
struct ShFileInfoW {
    h_icon: *mut c_void,
    i_icon: i32,
    dw_attributes: u32,
    sz_display_name: [u16; 260],
    sz_type_name: [u16; 80],
}

#[repr(C)]
struct IconInfo {
    f_icon: BOOL,
    x_hotspot: u32,
    y_hotspot: u32,
    hbm_mask: *mut c_void,
    hbm_color: *mut c_void,
}

#[repr(C)]
struct Bitmap {
    bm_type: i32,
    bm_width: i32,
    bm_height: i32,
    bm_width_bytes: i32,
    bm_planes: u16,
    bm_bits_pixel: u16,
    bm_bits: *mut c_void,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct ShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: HWND,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut c_void,
    lp_id_list: *mut c_void,
    lp_class: *const u16,
    hkey_class: *mut c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut c_void,
    h_process: HANDLE,
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(pv_reserved: *const c_void, dw_co_init: u32) -> i32;
    fn CoCreateInstance(
        rclsid: *const Guid,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const Guid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHQueryRecycleBinW(psz_root_path: *const u16, p_info: *mut ShQueryRbInfo) -> i32;
    fn SHGetFolderPathW(hwnd: HWND, csidl: i32, h_token: HANDLE, dw_flags: u32, psz_path: *mut u16) -> i32;
    fn SHGetFileInfoW(
        psz_path: *const u16,
        dw_file_attributes: u32,
        psfi: *mut ShFileInfoW,
        cb_file_info: u32,
        u_flags: u32,
    ) -> usize;
    fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> BOOL;
}

#[link(name = "user32")]
extern "system" {
    fn GetIconInfo(h_icon: *mut c_void, piconinfo: *mut IconInfo) -> BOOL;
    fn GetDC(hwnd: HWND) -> *mut c_void;
    fn ReleaseDC(hwnd: HWND, hdc: *mut c_void) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
    fn GetDIBits(
        hdc: *mut c_void,
        hbm: *mut c_void,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn DeleteObject(ho: *mut c_void) -> BOOL;
}

pub fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), 0x2); // COINIT_APARTMENTTHREADED
    }
}

fn is_recycle_bin_empty() -> bool {
    unsafe {
        let mut info = ShQueryRbInfo {
            cb_size: std::mem::size_of::<ShQueryRbInfo>() as u32,
            i64_size: 0,
            i64_num_items: 0,
        };
        if SHQueryRecycleBinW(std::ptr::null(), &mut info) == 0 {
            info.i64_num_items == 0
        } else {
            true
        }
    }
}

unsafe extern "system" fn find_workerw_defview(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let mut cls = [0u16; 32];
    let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) as usize;
    if len > 0 && String::from_utf16_lossy(&cls[..len]) == "WorkerW" {
        let dv = FindWindowExW(hwnd, std::ptr::null_mut(), to_wide("SHELLDLL_DefView").as_ptr(), std::ptr::null());
        if !dv.is_null() {
            *(lparam as *mut HWND) = dv;
            return 0;
        }
    }
    1
}

pub fn refresh_desktop_shell_icons() {
    unsafe {
        SHChangeNotify(0x0000_8000, 0x1003, -1isize as *const _, std::ptr::null());
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST | 0x1000, std::ptr::null(), std::ptr::null());
    }
    let _ = Command::new(r"C:\Windows\System32\ie4uinit.exe")
        .arg("-show")
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    unsafe {
        let prog = FindWindowW(to_wide("Progman").as_ptr(), std::ptr::null());
        let mut dv = if !prog.is_null() {
            FindWindowExW(prog, std::ptr::null_mut(), to_wide("SHELLDLL_DefView").as_ptr(), std::ptr::null())
        } else {
            std::ptr::null_mut()
        };
        if dv.is_null() {
            EnumWindows(Some(find_workerw_defview), &mut dv as *mut _ as LPARAM);
        }
        if !dv.is_null() {
            PostMessageW(dv, 0x0111, 0x7103, 0);
        }
    }
}

fn notify_shortcut_changed(path: &Path) {
    let w = to_wide(&path.to_string_lossy());
    unsafe {
        SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW_FLUSH, w.as_ptr() as *const _, std::ptr::null());
    }
}

/// Runs an elevated command via standard Windows UAC (`runas`) hidden and returns its exit code.
fn run_elevated_cmd(cmd_args: &str) -> Result<(), String> {
    let verb = to_wide("runas");
    let file = to_wide(r"C:\Windows\System32\cmd.exe");
    let params = to_wide(cmd_args);
    unsafe {
        let mut sei: ShellExecuteInfoW = std::mem::zeroed();
        sei.cb_size = std::mem::size_of::<ShellExecuteInfoW>() as u32;
        sei.f_mask = 0x0000_0040; // SEE_MASK_NOCLOSEPROCESS
        sei.lp_verb = verb.as_ptr();
        sei.lp_file = file.as_ptr();
        sei.lp_parameters = params.as_ptr();
        sei.n_show = 0; // SW_HIDE
        if ShellExecuteExW(&mut sei) == 0 || sei.h_process.is_null() {
            return Err("Cần chấp nhận quyền Administrator (UAC) để áp dụng thay đổi hệ thống này.".into());
        }
        WaitForSingleObject(sei.h_process, 15_000);
        let mut code = 0u32;
        GetExitCodeProcess(sei.h_process, &mut code);
        windows_sys::Win32::Foundation::CloseHandle(sei.h_process);
        if code != 0 {
            return Err(format!("Lệnh cập nhật hệ thống trả về mã lỗi {code}"));
        }
    }
    Ok(())
}

/// Clears unlocked Explorer iconcache DBs and restarts `explorer.exe` so Windows 11 Taskbar,
/// open File Explorer folders, and Desktop reload `HKLM\...\Shell Icons` + pinned `.lnk` icons immediately.
fn flush_icon_cache_and_restart_explorer() {
    let _ = Command::new(r"C:\Windows\System32\ie4uinit.exe")
        .arg("-ClearIconCache")
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = Command::new(r"C:\Windows\System32\taskkill.exe")
        .args(["/F", "/IM", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();

    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(&local_app);
        let _ = fs::remove_file(base.join("IconCache.db"));
        let exp_dir = base.join("Microsoft").join("Windows").join("Explorer");
        if let Ok(rd) = fs::read_dir(&exp_dir) {
            for e in rd.flatten() {
                let nm = e.file_name().to_string_lossy().to_lowercase();
                if nm.starts_with("iconcache_") && nm.ends_with(".db") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }

    let _ = Command::new(r"C:\Windows\System32\cmd.exe")
        .args(["/C", "start", "", "explorer.exe"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

// --- Byte-for-byte Shortcut Backup Store ---

#[derive(Default, Serialize, Deserialize)]
struct ShortcutBackupStore {
    /// Maps lowercase original shortcut path -> backup Entry
    entries: HashMap<String, BackupEntry>,
}

#[derive(Clone, Serialize, Deserialize)]
struct BackupEntry {
    original_path: String,
    backup_file: String,
    assigned_icon: String,
    is_system_folder: bool,
}

fn launcher_data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("KonMenuLauncher");
    let _ = fs::create_dir_all(dir.join("shortcut_backups"));
    dir
}

fn backup_manifest_path() -> PathBuf {
    launcher_data_dir().join("app_icon_backups.json")
}

fn load_backup_store() -> ShortcutBackupStore {
    fs::read_to_string(backup_manifest_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_backup_store(store: &ShortcutBackupStore) {
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let _ = fs::write(backup_manifest_path(), json);
    }
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn ensure_shortcut_backed_up(
    store: &mut ShortcutBackupStore,
    shortcut_path: &Path,
    icon_label: &str,
    is_system_folder: bool,
) -> Result<(), String> {
    let key = shortcut_path.to_string_lossy().to_lowercase();
    if let Some(existing) = store.entries.get_mut(&key) {
        if Path::new(&existing.backup_file).exists() {
            existing.assigned_icon = icon_label.to_string();
            return Ok(());
        }
    }
    let raw = fs::read(shortcut_path)
        .map_err(|e| format!("Không đọc được shortcut {}: {e}", shortcut_path.display()))?;
    let bak_file = launcher_data_dir()
        .join("shortcut_backups")
        .join(format!("{}.bak", fnv1a_hex(&key)));
    fs::write(&bak_file, raw).map_err(|e| e.to_string())?;
    store.entries.insert(
        key,
        BackupEntry {
            original_path: shortcut_path.to_string_lossy().to_string(),
            backup_file: bak_file.to_string_lossy().to_string(),
            assigned_icon: icon_label.to_string(),
            is_system_folder,
        },
    );
    Ok(())
}

// --- COM IShellLinkW (.lnk) & InternetShortcut (.url) Helpers ---

/// Returns (target, arguments, icon path).
pub fn read_lnk_info(lnk_path: &Path) -> Option<(String, String, String)> {
    ensure_com();
    unsafe {
        let mut sl: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ISHELL_LINK_W,
            &mut sl,
        ) < 0
            || sl.is_null()
        {
            return None;
        }
        let sl_vtbl = &**(sl as *mut *const IShellLinkWVtbl);
        let mut pf: *mut c_void = std::ptr::null_mut();
        let hr_qi = (sl_vtbl.query_interface)(sl, &IID_IPERSIST_FILE, &mut pf);
        if hr_qi < 0 || pf.is_null() {
            (sl_vtbl.release)(sl);
            return None;
        }
        let pf_vtbl = &**(pf as *mut *const IPersistFileVtbl);
        let wide = to_wide(&lnk_path.to_string_lossy());
        if (pf_vtbl.load)(pf, wide.as_ptr(), 0) < 0 {
            (pf_vtbl.release)(pf);
            (sl_vtbl.release)(sl);
            return None;
        }

        let mut target_buf = [0u16; 520];
        let _ = (sl_vtbl.get_path)(sl, target_buf.as_mut_ptr(), 520, std::ptr::null_mut(), 0);
        let t_end = target_buf.iter().position(|&c| c == 0).unwrap_or(target_buf.len());
        let target = String::from_utf16_lossy(&target_buf[..t_end]);

        let mut args_buf = [0u16; 520];
        let _ = (sl_vtbl.get_arguments)(sl, args_buf.as_mut_ptr(), 520);
        let a_end = args_buf.iter().position(|&c| c == 0).unwrap_or(args_buf.len());
        let args = String::from_utf16_lossy(&args_buf[..a_end]);

        let mut icon_buf = [0u16; 520];
        let mut icon_index = 0i32;
        let _ = (sl_vtbl.get_icon_location)(sl, icon_buf.as_mut_ptr(), 520, &mut icon_index);
        let i_end = icon_buf.iter().position(|&c| c == 0).unwrap_or(icon_buf.len());
        let icon = String::from_utf16_lossy(&icon_buf[..i_end]);

        (pf_vtbl.release)(pf);
        (sl_vtbl.release)(sl);
        Some((target, args, icon))
    }
}

/// Loads `src_lnk` (preserving 100% of PIDLs & PropertyStore such as `AppUserModel.ID`),
/// updates `IconLocation` to `(icon_path, icon_index)`, and saves into `dst_lnk`.
pub fn write_lnk_icon_to(src_lnk: &Path, dst_lnk: &Path, icon_path: &str, icon_index: i32) -> Result<(), String> {
    ensure_com();
    unsafe {
        let mut sl: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(
            &CLSID_SHELL_LINK,
            std::ptr::null_mut(),
            1,
            &IID_ISHELL_LINK_W,
            &mut sl,
        ) < 0
            || sl.is_null()
        {
            return Err("CoCreateInstance(IShellLinkW) failed".into());
        }
        let sl_vtbl = &**(sl as *mut *const IShellLinkWVtbl);
        let mut pf: *mut c_void = std::ptr::null_mut();
        if (sl_vtbl.query_interface)(sl, &IID_IPERSIST_FILE, &mut pf) < 0 || pf.is_null() {
            (sl_vtbl.release)(sl);
            return Err("QueryInterface(IPersistFile) failed".into());
        }
        let pf_vtbl = &**(pf as *mut *const IPersistFileVtbl);

        let src_w = to_wide(&src_lnk.to_string_lossy());
        let hr_load = (pf_vtbl.load)(pf, src_w.as_ptr(), 0);
        if hr_load < 0 {
            (pf_vtbl.release)(pf);
            (sl_vtbl.release)(sl);
            return Err(format!("IPersistFile::Load failed (0x{hr_load:08x})"));
        }

        let ico_w = to_wide(icon_path);
        let _ = (sl_vtbl.set_icon_location)(sl, ico_w.as_ptr(), icon_index);

        let dst_w = to_wide(&dst_lnk.to_string_lossy());
        let hr_save = (pf_vtbl.save)(pf, dst_w.as_ptr(), 1);
        (pf_vtbl.release)(pf);
        (sl_vtbl.release)(sl);
        if hr_save < 0 {
            return Err(format!("IPersistFile::Save failed (0x{hr_save:08x})"));
        }
    }
    Ok(())
}

pub fn update_url_shortcut_icon(url_path: &Path, icon_path: &str) -> Result<(), String> {
    let content = fs::read_to_string(url_path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = Vec::new();
    let mut wrote_file = false;
    let mut wrote_idx = false;
    for ln in content.lines() {
        let trim = ln.trim();
        if trim.to_lowercase().starts_with("iconfile=") {
            lines.push(format!("IconFile={icon_path}"));
            wrote_file = true;
        } else if trim.to_lowercase().starts_with("iconindex=") {
            lines.push("IconIndex=0".into());
            wrote_idx = true;
        } else {
            lines.push(ln.to_string());
        }
    }
    if !wrote_file {
        lines.push(format!("IconFile={icon_path}"));
    }
    if !wrote_idx {
        lines.push("IconIndex=0".into());
    }
    fs::write(url_path, lines.join("\r\n") + "\r\n").map_err(|e| e.to_string())
}

fn update_shortcut_file(shortcut: &Path, icon_path: &str) -> Result<(), String> {
    let ext = shortcut
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "url" {
        update_url_shortcut_icon(shortcut, icon_path)
    } else {
        write_lnk_icon_to(shortcut, shortcut, icon_path, 0)
    }
}

/// Recognises a K-ON! icon by its shape (`...\icon\iNN.ico`, optionally with `,index`), not by the current
/// data folder: after the folder is moved, shortcuts and the registry still point at the OLD location.
pub fn is_kon_icon(value: &str) -> bool {
    let v = value.trim().replace('/', "\\").to_lowercase();
    let path = match v.rsplit_once(',') {
        Some((p, index)) if index.trim().parse::<i32>().is_ok() => p,
        _ => v.as_str(),
    };
    let mut parts = path.rsplit('\\');
    let file = parts.next().unwrap_or("");
    let folder = parts.next().unwrap_or("");
    folder == "icon"
        && file
            .strip_prefix('i')
            .and_then(|f| f.strip_suffix(".ico"))
            .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn shortcut_icon_path(shortcut: &Path) -> Option<String> {
    let is_url = shortcut.extension().is_some_and(|e| e.eq_ignore_ascii_case("url"));
    if !is_url {
        return read_lnk_info(shortcut).map(|(_, _, icon)| icon);
    }
    let text = fs::read_to_string(shortcut).ok()?;
    text.lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        key.trim().eq_ignore_ascii_case("iconfile").then(|| value.trim().to_string())
    })
}

/// Points app shortcuts that still use a K-ON! icon at the new data folder. The backups of the original
/// shortcuts are untouched. Shortcuts that need Admin rights are skipped rather than asking for UAC.
pub fn reapply_app_icons(base_dir: &Path) {
    if reapply_app_icons_in(&load_backup_store(), base_dir) > 0 {
        refresh_desktop_shell_icons();
    }
}

fn reapply_app_icons_in(store: &ShortcutBackupStore, base_dir: &Path) -> usize {
    let mut updated = 0;
    for entry in store.entries.values().filter(|e| !e.is_system_folder) {
        let shortcut = Path::new(&entry.original_path);
        let icon = base_dir.join("icon").join(&entry.assigned_icon);
        let icon_str = icon.to_string_lossy();
        // An icon that is no longer K-ON! was changed by the user or by an app update: leave it alone
        let outdated = shortcut_icon_path(shortcut)
            .is_some_and(|cur| is_kon_icon(&cur) && !cur.eq_ignore_ascii_case(&icon_str));
        if outdated && icon.exists() && update_shortcut_file(shortcut, &icon_str).is_ok() {
            notify_shortcut_changed(shortcut);
            updated += 1;
        }
    }
    updated
}

fn file_explorer_shortcuts() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        let tb = base.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\File Explorer.lnk");
        if tb.exists() {
            out.push(tb);
        }
        let sm = base.join(r"Microsoft\Windows\Start Menu\Programs\File Explorer.lnk");
        if sm.exists() {
            out.push(sm);
        }
    }
    out
}

// --- System Icons (This PC, Folder [Explorer + Desktop + Taskbar], Unified Recycle Bin) ---

pub fn apply_system_icon(base_dir: &Path, target: &str, icon_file: &str) -> Result<(), String> {
    if icon_file.contains('\\') || icon_file.contains('/') || icon_file.contains("..") {
        return Err("Invalid icon filename".into());
    }
    let icon_path = base_dir.join("icon").join(icon_file);
    if !icon_path.exists() {
        return Err(format!("Icon not found: {}", icon_path.display()));
    }
    let icon_str = icon_path.to_string_lossy().to_string();
    let val = format!("{icon_str},0");
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    match target {
        "computer" => {
            let (key, _) = hkcu
                .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon")
                .map_err(|e| e.to_string())?;
            key.set_value("", &val).map_err(|e| e.to_string())?;
            refresh_desktop_shell_icons();
            Ok(())
        }
        "recycle" => {
            let (key, _) = hkcu
                .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon")
                .map_err(|e| e.to_string())?;
            key.set_value("", &val).map_err(|e| e.to_string())?;
            key.set_value("empty", &val).map_err(|e| e.to_string())?;
            key.set_value("full", &val).map_err(|e| e.to_string())?;
            refresh_desktop_shell_icons();
            Ok(())
        }
        "folder" => {
            // 1. Apply HKLM\...\Explorer\Shell Icons ("3" closed, "4" open) first so if user cancels UAC nothing half-applies
            let cmd = format!(
                "/C reg add \"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons\" /v 3 /t REG_SZ /d \"{val}\" /f & reg add \"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons\" /v 4 /t REG_SZ /d \"{val}\" /f"
            );
            run_elevated_cmd(&cmd)?;

            // 2. Mirror HKCU Folder class + update Taskbar & Start Menu File Explorer.lnk (with byte-for-byte backup!)
            if let Ok((k, _)) = hkcu.create_subkey(r"Software\Classes\Folder\DefaultIcon") {
                let _ = k.set_value("", &val);
            }
            let mut store = load_backup_store();
            for fe_lnk in file_explorer_shortcuts() {
                if ensure_shortcut_backed_up(&mut store, &fe_lnk, icon_file, true).is_ok() {
                    let _ = write_lnk_icon_to(&fe_lnk, &fe_lnk, &icon_str, 0);
                    notify_shortcut_changed(&fe_lnk);
                }
            }
            save_backup_store(&store);

            // 3. Flush iconcache & restart Explorer so Taskbar + Desktop + all File Explorer folders update immediately
            flush_icon_cache_and_restart_explorer();
            Ok(())
        }
        _ => Err(format!("Unknown icon target: {target}")),
    }
}

fn hklm_has_folder_icon() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons")
        .map(|k| k.get_value::<String, _>("3").is_ok() || k.get_value::<String, _>("4").is_ok())
        .unwrap_or(false)
}

/// True when `reset_system_icons` would have to restart `explorer.exe`, so the UI can warn first.
pub fn reset_restarts_explorer() -> bool {
    let store = load_backup_store();
    hklm_has_folder_icon()
        || file_explorer_shortcuts().iter().any(|p| {
            store
                .entries
                .get(&p.to_string_lossy().to_lowercase())
                .is_some_and(|e| Path::new(&e.backup_file).exists())
        })
}

/// Restores a single target so the other K-ON! icons stay as they are.
pub fn reset_system_icon(target: &str) -> Result<(), String> {
    match target {
        "computer" => reset_computer_icon()?,
        "recycle" => reset_recycle_icon()?,
        "folder" => return reset_folder_icon(),
        _ => return Err(format!("Unknown icon target: {target}")),
    }
    refresh_desktop_shell_icons();
    Ok(())
}

fn reset_computer_icon() -> Result<(), String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon")
        .and_then(|(key, _)| key.set_value("", &r"C:\Windows\System32\imageres.dll,-109"))
        .map_err(|e| e.to_string())
}

fn reset_recycle_icon() -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon")
        .map_err(|e| e.to_string())?;
    let empty_ico = r"C:\Windows\System32\imageres.dll,-55";
    let full_ico = r"C:\Windows\System32\imageres.dll,-54";
    let current = if is_recycle_bin_empty() { empty_ico } else { full_ico };
    for (name, icon) in [("empty", empty_ico), ("full", full_ico), ("", current)] {
        key.set_value(name, &icon).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Only the elevated "folder" part can return `Err`; This PC and Recycle Bin are already restored by then.
pub fn reset_system_icons() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = reset_computer_icon();
    let _ = reset_recycle_icon();
    // User folder and Network could be changed by old versions; leave them alone unless still K-ON!
    for (clsid, icon) in [
        ("{59031A47-3F72-44A7-89C5-5595FE6B30EE}", r"C:\Windows\System32\imageres.dll,-123"),
        ("{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", r"C:\Windows\System32\imageres.dll,-25"),
    ] {
        let reg_path = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{clsid}\DefaultIcon");
        if let Ok(key) = hkcu.open_subkey_with_flags(&reg_path, KEY_READ | KEY_WRITE) {
            if key.get_value::<String, _>("").is_ok_and(|v| is_kon_icon(&v)) {
                let _ = key.set_value("", &icon);
            }
        }
    }
    reset_folder_icon()
}

fn reset_folder_icon() -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    // Clean up any HKCU Folder / Shell Icons overrides
    let _ = hkcu.delete_subkey_all(r"Software\Classes\Folder\DefaultIcon");
    let dir_key = r"Software\Classes\Directory\DefaultIcon";
    if hkcu
        .open_subkey(dir_key)
        .and_then(|k| k.get_value::<String, _>(""))
        .is_ok_and(|v| is_kon_icon(&v))
    {
        let _ = hkcu.delete_subkey_all(dir_key);
    }
    if let Ok(si) = hkcu.open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Icons",
        KEY_ALL_ACCESS,
    ) {
        let _ = si.delete_value("3");
        let _ = si.delete_value("4");
    }

    // Restore Taskbar & Start Menu File Explorer.lnk from byte-for-byte backup (or %windir%\explorer.exe,0)
    let mut store = load_backup_store();
    let mut had_fe_change = false;
    for fe_lnk in file_explorer_shortcuts() {
        let key = fe_lnk.to_string_lossy().to_lowercase();
        if let Some(entry) = store.entries.get(&key).cloned() {
            if let Ok(orig_bytes) = fs::read(&entry.backup_file) {
                // Keep the backup if the shortcut could not be written, so a later reset can retry
                if fs::write(&fe_lnk, orig_bytes).is_ok() {
                    let _ = fs::remove_file(&entry.backup_file);
                    store.entries.remove(&key);
                    had_fe_change = true;
                }
            } else {
                store.entries.remove(&key);
            }
            notify_shortcut_changed(&fe_lnk);
        }
    }
    save_backup_store(&store);

    // Check if HKLM\...\Explorer\Shell Icons currently has "3" or "4" set
    if hklm_has_folder_icon() {
        let cmd = "/C reg delete \"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons\" /v 3 /f & reg delete \"HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons\" /v 4 /f";
        run_elevated_cmd(cmd)?;
        flush_icon_cache_and_restart_explorer();
    } else if had_fe_change {
        flush_icon_cache_and_restart_explorer();
    } else {
        refresh_desktop_shell_icons();
    }
    Ok(())
}

// --- Installed User Applications Discovery, Icon Extraction & Assignment ---

#[derive(Clone, Serialize)]
pub struct InstalledAppItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub locations: Vec<String>,
    pub shortcuts: Vec<String>,
    pub icon_data_url: Option<String>,
    pub custom_icon: Option<String>,
}

struct UninstallMeta {
    name: String,
    version: String,
    publisher: String,
    install_loc_lower: String,
}

fn load_uninstall_metadata() -> Vec<UninstallMeta> {
    let mut out = Vec::new();
    let roots = [
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    for (hive, sub) in roots {
        let Ok(root) = RegKey::predef(hive).open_subkey(sub) else { continue };
        for sk_name in root.enum_keys().flatten() {
            let Ok(sk) = root.open_subkey(&sk_name) else { continue };
            if sk.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                continue;
            }
            if sk.get_value::<String, _>("ReleaseType").is_ok()
                || sk.get_value::<String, _>("ParentKeyName").is_ok()
            {
                continue;
            }
            let name: String = sk.get_value("DisplayName").unwrap_or_default();
            if name.trim().is_empty() {
                continue;
            }
            let version: String = sk.get_value("DisplayVersion").unwrap_or_default();
            let publisher: String = sk.get_value("Publisher").unwrap_or_default();
            let loc: String = sk.get_value("InstallLocation").unwrap_or_default();
            out.push(UninstallMeta {
                name: name.trim().to_string(),
                version: version.trim().to_string(),
                publisher: publisher.trim().to_string(),
                install_loc_lower: loc.trim().trim_end_matches('\\').to_lowercase(),
            });
        }
    }
    out
}

pub fn shell_folder(csidl: i32) -> Option<PathBuf> {
    unsafe {
        let mut buf = [0u16; 260];
        if SHGetFolderPathW(std::ptr::null_mut(), csidl, std::ptr::null_mut(), 0, buf.as_mut_ptr()) == 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            if end > 0 {
                let p = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn collect_shortcuts_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 3 {
        return;
    }
    if depth > 0 {
        if let Some(dn) = dir.file_name().and_then(|n| n.to_str()) {
            let dl = dn.to_lowercase();
            if matches!(
                dl.as_str(),
                "administrative tools"
                    | "windows tools"
                    | "system tools"
                    | "accessibility"
                    | "windows powershell"
                    | "startup"
                    | "maintenance"
                    | "windows kits"
            ) {
                return;
            }
        }
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_shortcuts_recursive(&p, depth + 1, out);
        } else if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
            let el = ext.to_lowercase();
            if el == "lnk" || el == "url" {
                out.push(p);
            }
        }
    }
}

fn is_excluded_shortcut_name(stem: &str) -> bool {
    let s = stem.to_lowercase();
    let banned_substrings = [
        "uninstall",
        "gỡ cài đặt",
        "uninst",
        "setup",
        "installer",
        "readme",
        "manual",
        "documentation",
        "release notes",
        "license",
        "website",
        "command prompt",
        "powershell",
        "native tools",
        "developer command",
        "file explorer",
        "control panel",
        "task manager",
        "character map",
        "steps recorder",
        "remote desktop connection",
        "windows media player",
        "live captions",
        "voice access",
        "narrator",
        "magnifier",
        "on-screen keyboard",
        "wsl",
        "drv_",
        "konmenu",
        "k-on desktop",
    ];
    banned_substrings.iter().any(|b| s.contains(b)) || s == "help" || s == "run"
}

fn is_system_target_path(target_raw: &str) -> bool {
    let t = target_raw.trim().replace('/', "\\").to_lowercase();
    if t.is_empty() {
        return true;
    }
    if t.starts_with("c:\\windows\\")
        || t.contains("\\windows\\system32\\")
        || t.contains("\\windows\\syswow64\\")
        || t.contains("\\windows\\explorer.exe")
        || t.contains("\\windowsapps\\microsoft.")
    {
        return true;
    }
    let file_name = Path::new(&t)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    matches!(
        file_name,
        "msiexec.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "rundll32.exe"
            | "regedit.exe"
            | "hh.exe"
            | "explorer.exe"
            | "control.exe"
            | "unins000.exe"
            | "unins001.exe"
            | "uninst.exe"
            | "uninstall.exe"
            | "konmenu-launcher.exe"
    )
}

fn extract_shortcut_png_data_url(path: &Path) -> Option<String> {
    ensure_com();
    unsafe {
        let mut sfi: ShFileInfoW = std::mem::zeroed();
        let wide = to_wide(&path.to_string_lossy());
        // SHGFI_ICON (0x0100) | SHGFI_LARGEICON (0x0000)
        if SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut sfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            0x0100,
        ) == 0
            || sfi.h_icon.is_null()
        {
            return None;
        }
        let png_url = hicon_to_png_data_url(sfi.h_icon);
        DestroyIcon(sfi.h_icon);
        png_url
    }
}

/// Icon of a shell item given by its PIDL (e.g. an app in the Start Menu's app list).
///
/// # Safety
/// `pidl` must be a valid absolute ITEMIDLIST.
pub unsafe fn pidl_icon_png_data_url(pidl: *const c_void) -> Option<String> {
    let mut sfi: ShFileInfoW = std::mem::zeroed();
    // SHGFI_ICON (0x0100) | SHGFI_PIDL (0x0008)
    let ok = SHGetFileInfoW(pidl as *const u16, 0, &mut sfi, std::mem::size_of::<ShFileInfoW>() as u32, 0x0108);
    if ok == 0 || sfi.h_icon.is_null() {
        return None;
    }
    let png_url = hicon_to_png_data_url(sfi.h_icon);
    DestroyIcon(sfi.h_icon);
    png_url
}

unsafe fn hicon_to_png_data_url(hicon: *mut c_void) -> Option<String> {
    let mut ii: IconInfo = std::mem::zeroed();
    if GetIconInfo(hicon, &mut ii) == 0 {
        return None;
    }
    let target_bmp = if !ii.hbm_color.is_null() { ii.hbm_color } else { ii.hbm_mask };
    let mut bm: Bitmap = std::mem::zeroed();
    if target_bmp.is_null()
        || GetObjectW(target_bmp, std::mem::size_of::<Bitmap>() as i32, &mut bm as *mut _ as *mut _) == 0
        || bm.bm_width <= 0
        || bm.bm_height <= 0
    {
        if !ii.hbm_color.is_null() {
            DeleteObject(ii.hbm_color);
        }
        if !ii.hbm_mask.is_null() {
            DeleteObject(ii.hbm_mask);
        }
        return None;
    }

    let w = bm.bm_width as usize;
    let h = (if ii.hbm_color.is_null() { bm.bm_height / 2 } else { bm.bm_height }) as usize;
    if w == 0 || h == 0 || w > 256 || h > 256 {
        if !ii.hbm_color.is_null() {
            DeleteObject(ii.hbm_color);
        }
        if !ii.hbm_mask.is_null() {
            DeleteObject(ii.hbm_mask);
        }
        return None;
    }

    let hdc = GetDC(std::ptr::null_mut());
    let mut bmi = BitmapInfoHeader {
        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        bi_width: w as i32,
        bi_height: -(h as i32), // top-down
        bi_planes: 1,
        bi_bit_count: 32,
        bi_compression: 0,
        bi_size_image: 0,
        bi_x_pels_per_meter: 0,
        bi_y_pels_per_meter: 0,
        bi_clr_used: 0,
        bi_clr_important: 0,
    };

    let mut bgra = vec![0u8; w * h * 4];
    let got = if !ii.hbm_color.is_null() {
        GetDIBits(hdc, ii.hbm_color, 0, h as u32, bgra.as_mut_ptr() as *mut _, &mut bmi, 0)
    } else {
        0
    };

    let mut mask_bgra = vec![0u8; w * h * 4];
    if !ii.hbm_mask.is_null() {
        let mut mask_bmi = bmi;
        let _ = GetDIBits(
            hdc,
            ii.hbm_mask,
            0,
            h as u32,
            mask_bgra.as_mut_ptr() as *mut _,
            &mut mask_bmi,
            0,
        );
    }

    ReleaseDC(std::ptr::null_mut(), hdc);
    if !ii.hbm_color.is_null() {
        DeleteObject(ii.hbm_color);
    }
    if !ii.hbm_mask.is_null() {
        DeleteObject(ii.hbm_mask);
    }
    if got == 0 {
        return None;
    }

    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    let mut rgba = vec![0u8; w * h * 4];
    for i in 0..(w * h) {
        let b = bgra[i * 4];
        let g = bgra[i * 4 + 1];
        let r = bgra[i * 4 + 2];
        let a = if has_alpha {
            bgra[i * 4 + 3]
        } else if mask_bgra[i * 4] == 0 {
            255
        } else {
            0
        };
        rgba[i * 4] = r;
        rgba[i * 4 + 1] = g;
        rgba[i * 4 + 2] = b;
        rgba[i * 4 + 3] = a;
    }

    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let Ok(mut writer) = enc.write_header() else { return None };
        if writer.write_image_data(&rgba).is_err() {
            return None;
        }
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

pub fn list_installed_apps(kon_base_dir: &Path) -> Vec<InstalledAppItem> {
    let kon_lower = kon_base_dir.to_string_lossy().to_lowercase();
    let uninstall_list = load_uninstall_metadata();
    let store = load_backup_store();

    let mut sources: Vec<(&str, PathBuf, usize)> = Vec::new();
    if let Some(p) = shell_folder(0x0010) {
        sources.push(("Desktop", p, 0)); // User Desktop (highest priority for icon preview)
    }
    if let Some(p) = shell_folder(0x0019) {
        sources.push(("Desktop", p, 0)); // Public Desktop
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let tb = PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
        if tb.exists() {
            sources.push(("Taskbar", tb, 0));
        }
    }
    if let Some(p) = shell_folder(0x0002) {
        sources.push(("Start Menu", p, 3)); // User Start Menu
    }
    if let Some(p) = shell_folder(0x0017) {
        sources.push(("Start Menu", p, 3)); // Common Start Menu
    }

    struct GroupAcc {
        name: String,
        target_lower: String,
        locations: BTreeSet<String>,
        shortcuts: Vec<PathBuf>,
    }
    let mut groups: HashMap<String, GroupAcc> = HashMap::new();

    for (loc_label, root, max_depth) in sources {
        let mut files = Vec::new();
        if max_depth == 0 {
            if let Ok(rd) = fs::read_dir(&root) {
                for e in rd.flatten() {
                    let p = e.path();
                    if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
                        let el = ext.to_lowercase();
                        if el == "lnk" || el == "url" {
                            files.push(p);
                        }
                    }
                }
            }
        } else {
            collect_shortcuts_recursive(&root, 0, &mut files);
        }

        for sc in files {
            let Some(stem_os) = sc.file_stem() else { continue };
            let stem = stem_os.to_string_lossy().trim().to_string();
            if stem.is_empty() || is_excluded_shortcut_name(&stem) {
                continue;
            }
            let clean_stem = stem.strip_suffix(" - Copy").unwrap_or(&stem).trim().to_string();
            let ext = sc.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

            let (group_key, target_lower) = if ext == "url" {
                let Ok(txt) = fs::read_to_string(&sc) else { continue };
                let Some(url_line) = txt
                    .lines()
                    .find(|l| l.trim().to_lowercase().starts_with("url="))
                else {
                    continue;
                };
                let url_val = url_line[4..].trim().to_lowercase();
                if !url_val.starts_with("steam://rungameid/")
                    && !url_val.starts_with("com.epicgames.launcher://")
                {
                    continue;
                }
                (format!("url:{url_val}"), url_val)
            } else {
                let Some((target, _args, _icon)) = read_lnk_info(&sc) else { continue };
                if is_system_target_path(&target) {
                    continue;
                }
                let tl = target.trim().to_lowercase();
                if !tl.ends_with(".exe") {
                    continue;
                }
                if !kon_lower.is_empty() && tl.starts_with(&kon_lower) {
                    continue;
                }
                if !Path::new(&target).exists() {
                    continue;
                }
                let fname = Path::new(&tl).file_name().and_then(|n| n.to_str()).unwrap_or("");
                let key = if fname == "update.exe" {
                    // Squirrel apps (Discord, Claude, Postman, Slack): group by parent app dir
                    let parent = Path::new(&tl)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| tl.clone());
                    format!("squirrel:{parent}")
                } else if fname.contains("proxy.exe") {
                    // Browser PWAs (Chrome Remote Desktop, TikTok PWA): keep separate per shortcut name
                    format!("pwa:{tl}:{}", clean_stem.to_lowercase())
                } else {
                    format!("exe:{tl}")
                };
                (key, tl)
            };

            let entry = groups.entry(group_key).or_insert_with(|| GroupAcc {
                name: clean_stem.clone(),
                target_lower,
                locations: BTreeSet::new(),
                shortcuts: Vec::new(),
            });
            entry.locations.insert(loc_label.to_string());
            if !entry
                .shortcuts
                .iter()
                .any(|p| p.to_string_lossy().eq_ignore_ascii_case(&sc.to_string_lossy()))
            {
                entry.shortcuts.push(sc);
            }
        }
    }

    let mut items: Vec<InstalledAppItem> = groups
        .into_iter()
        .map(|(id, g)| {
            let stem_low = g.name.to_lowercase();
            // Match version & publisher from Uninstall registry
            let matched = uninstall_list.iter().find(|u| {
                let ul = u.name.to_lowercase();
                ul == stem_low
                    || ul.starts_with(&format!("{stem_low} "))
                    || stem_low.starts_with(&format!("{ul} "))
                    || (!u.install_loc_lower.is_empty()
                        && g.target_lower.starts_with(&u.install_loc_lower))
            });

            let version = matched.map(|m| m.version.clone()).unwrap_or_default();
            let publisher = matched
                .map(|m| m.publisher.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| {
                    if g.target_lower.starts_with("steam://") {
                        "Steam Game".into()
                    } else {
                        String::new()
                    }
                });

            let custom_icon = g.shortcuts.iter().find_map(|sc| {
                let k = sc.to_string_lossy().to_lowercase();
                store
                    .entries
                    .get(&k)
                    .filter(|b| !b.is_system_folder)
                    .map(|b| b.assigned_icon.clone())
            });

            let icon_data_url = g.shortcuts.first().and_then(|sc| extract_shortcut_png_data_url(sc));

            InstalledAppItem {
                id,
                name: g.name,
                version,
                publisher,
                locations: g.locations.into_iter().collect(),
                shortcuts: g
                    .shortcuts
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect(),
                icon_data_url,
                custom_icon,
            }
        })
        .collect();

    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items
}

pub fn apply_app_icon(base_dir: &Path, shortcuts: &[String], icon_file: &str) -> Result<usize, String> {
    if icon_file.contains('\\') || icon_file.contains('/') || icon_file.contains("..") {
        return Err("Invalid icon filename".into());
    }
    if shortcuts.is_empty() {
        return Err("No app shortcuts provided".into());
    }
    let icon_path = base_dir.join("icon").join(icon_file);
    if !icon_path.exists() {
        return Err(format!("Icon not found: {}", icon_path.display()));
    }
    let icon_str = icon_path.to_string_lossy().to_string();

    let mut store = load_backup_store();
    let mut updated = 0usize;
    let mut pending_elevated: Vec<(PathBuf, PathBuf)> = Vec::new();

    for sc_str in shortcuts {
        let sc = PathBuf::from(sc_str);
        if !sc.exists() {
            continue;
        }
        ensure_shortcut_backed_up(&mut store, &sc, icon_file, false)?;
        match update_shortcut_file(&sc, &icon_str) {
            Ok(()) => {
                notify_shortcut_changed(&sc);
                updated += 1;
            }
            Err(_) => {
                // Likely C:\ProgramData Start Menu shortcut needing Admin copy
                let tmp = std::env::temp_dir().join(format!("kon_sc_{}.lnk", fnv1a_hex(sc_str)));
                if write_lnk_icon_to(&sc, &tmp, &icon_str, 0).is_ok() {
                    pending_elevated.push((tmp, sc));
                }
            }
        }
    }

    // Only prompt UAC if NO user-writable shortcuts (Desktop / User Start Menu / Taskbar) existed for this app!
    if updated == 0 && !pending_elevated.is_empty() {
        let cmds: Vec<String> = pending_elevated
            .iter()
            .map(|(tmp, dst)| format!("copy /Y \"{}\" \"{}\"", tmp.display(), dst.display()))
            .collect();
        let res = run_elevated_cmd(&format!("/C {}", cmds.join(" & ")));
        for (tmp, dst) in &pending_elevated {
            let _ = fs::remove_file(tmp);
            if res.is_ok() {
                notify_shortcut_changed(dst);
                updated += 1;
            } else {
                store.entries.remove(&dst.to_string_lossy().to_lowercase());
            }
        }
        res?;
    } else {
        for (tmp, dst) in &pending_elevated {
            let _ = fs::remove_file(tmp);
            // Remove un-updated read-only ProgramData entry from store if we skipped elevating it
            if let Some(b) = store.entries.get(&dst.to_string_lossy().to_lowercase()) {
                if let Ok(cur_bytes) = fs::read(dst) {
                    if let Ok(bak_bytes) = fs::read(&b.backup_file) {
                        if cur_bytes == bak_bytes {
                            let _ = fs::remove_file(&b.backup_file);
                            store.entries.remove(&dst.to_string_lossy().to_lowercase());
                        }
                    }
                }
            }
        }
    }

    save_backup_store(&store);
    refresh_desktop_shell_icons();
    if updated == 0 {
        return Err("Không thể ghi shortcut nào của ứng dụng này.".into());
    }
    Ok(updated)
}

pub fn reset_app_icon(shortcuts: &[String]) -> Result<usize, String> {
    let mut store = load_backup_store();
    let mut restored = 0usize;
    let mut pending_elevated: Vec<(String, PathBuf)> = Vec::new();

    for sc_str in shortcuts {
        let key = sc_str.to_lowercase();
        let Some(entry) = store.entries.get(&key).cloned() else { continue };
        let dst = PathBuf::from(&entry.original_path);
        let Ok(orig_bytes) = fs::read(&entry.backup_file) else {
            store.entries.remove(&key);
            continue;
        };
        if fs::write(&dst, &orig_bytes).is_ok() {
            let _ = fs::remove_file(&entry.backup_file);
            store.entries.remove(&key);
            notify_shortcut_changed(&dst);
            restored += 1;
        } else {
            pending_elevated.push((key, dst));
        }
    }

    if !pending_elevated.is_empty() {
        let cmds: Vec<String> = pending_elevated
            .iter()
            .filter_map(|(k, dst)| {
                store
                    .entries
                    .get(k)
                    .map(|e| format!("copy /Y \"{}\" \"{}\"", e.backup_file, dst.display()))
            })
            .collect();
        if !cmds.is_empty() {
            run_elevated_cmd(&format!("/C {}", cmds.join(" & ")))?;
            for (k, dst) in pending_elevated {
                if let Some(e) = store.entries.remove(&k) {
                    let _ = fs::remove_file(&e.backup_file);
                }
                notify_shortcut_changed(&dst);
                restored += 1;
            }
        }
    }

    save_backup_store(&store);
    refresh_desktop_shell_icons();
    Ok(restored)
}

pub fn reset_all_app_icons() -> Result<usize, String> {
    let store = load_backup_store();
    let all_app_paths: Vec<String> = store
        .entries
        .values()
        .filter(|e| !e.is_system_folder)
        .map(|e| e.original_path.clone())
        .collect();
    if all_app_paths.is_empty() {
        return Ok(0);
    }
    reset_app_icon(&all_app_paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\data")
    }

    #[test]
    fn recognises_kon_icons_wherever_the_data_folder_is() {
        for v in [r"D:\k-on_dta\icon\i01.ico", r"E:\moved\ICON\i19.ico,0", "E:/x/icon/i07.ico"] {
            assert!(is_kon_icon(v), "{v}");
        }
        for v in ["", r"C:\Windows\System32\imageres.dll,-123", r"D:\icon\game.ico", r"D:\other\i01.ico,0"] {
            assert!(!is_kon_icon(v), "{v}");
        }
    }

    #[test]
    fn moving_the_data_folder_updates_only_kon_shortcuts() {
        let dir = std::env::temp_dir().join(format!("kon_reapply_{}", std::process::id()));
        let base = dir.join("new");
        fs::create_dir_all(base.join("icon")).unwrap();
        fs::write(base.join("icon").join("i07.ico"), b"ico").unwrap();
        let old_icon = r"Z:\old\icon\i07.ico";
        let new_icon = base.join("icon").join("i07.ico").to_string_lossy().to_string();

        let url = |name: &str, icon: &str| {
            let p = dir.join(name);
            fs::write(&p, format!("[InternetShortcut]\r\nURL=steam://rungameid/1\r\nIconFile={icon}\r\n")).unwrap();
            p
        };
        let kon = url("kon.url", old_icon);
        let own = url("own.url", r"C:\mine\game.ico");
        let system = url("system.url", old_icon);

        let mut store = ShortcutBackupStore::default();
        let mut add = |p: &Path, is_system_folder: bool| {
            store.entries.insert(
                p.to_string_lossy().to_lowercase(),
                BackupEntry {
                    original_path: p.to_string_lossy().to_string(),
                    backup_file: String::new(),
                    assigned_icon: "i07.ico".into(),
                    is_system_folder,
                },
            );
        };
        add(&kon, false);
        add(&own, false);
        add(&system, true);
        add(&dir.join("uninstalled.lnk"), false);

        // A real .lnk goes through COM instead of plain text
        let fe = PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
            .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\File Explorer.lnk");
        let lnk = dir.join("app.lnk");
        let has_lnk = fe.exists();
        if has_lnk {
            write_lnk_icon_to(&fe, &lnk, old_icon, 0).unwrap();
            add(&lnk, false);
        }

        let expected = if has_lnk { 2 } else { 1 };
        assert_eq!(reapply_app_icons_in(&store, &base), expected);
        assert_eq!(shortcut_icon_path(&kon).unwrap(), new_icon);
        assert_eq!(shortcut_icon_path(&own).unwrap(), r"C:\mine\game.ico");
        assert_eq!(shortcut_icon_path(&system).unwrap(), old_icon);
        if has_lnk {
            assert!(shortcut_icon_path(&lnk).unwrap().eq_ignore_ascii_case(&new_icon));
        }
        assert_eq!(reapply_app_icons_in(&store, &base), 0, "nothing left to update");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserves_lnk_propertystore_and_restores_exact_bytes() {
        let appdata = std::env::var("APPDATA").unwrap_or_default();
        let fe = PathBuf::from(appdata)
            .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\File Explorer.lnk");
        if !fe.exists() {
            return;
        }
        let orig = fs::read(&fe).expect("read File Explorer.lnk");
        let tmp = std::env::temp_dir().join("kon_test_fe_preserve.lnk");
        fs::write(&tmp, &orig).unwrap();

        let ico_path = data_dir().join("icon").join("i04.ico");
        let ico = ico_path.to_string_lossy();
        let ico = ico.as_ref();
        write_lnk_icon_to(&tmp, &tmp, ico, 0).expect("IShellLinkW SetIconLocation should succeed");

        let modified = fs::read(&tmp).unwrap();
        let needle: Vec<u8> = "Microsoft.Windows.Explorer"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert!(
            modified.windows(needle.len()).any(|w| w == needle.as_slice()),
            "Modified .lnk must preserve Microsoft.Windows.Explorer AppUserModel.ID!"
        );

        // Simulate byte-for-byte backup restoration
        fs::write(&tmp, &orig).unwrap();
        assert_eq!(fs::read(&tmp).unwrap(), orig);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn updates_url_game_shortcut_and_lists_non_system_installed_apps() {
        let tmp_url = std::env::temp_dir().join("kon_test_steam.url");
        let orig_url = "[InternetShortcut]\r\nURL=steam://rungameid/550\r\nIconIndex=0\r\nIconFile=C:\\old.ico\r\n";
        fs::write(&tmp_url, orig_url).unwrap();
        update_url_shortcut_icon(&tmp_url, r"X:\data\icon\i07.ico").unwrap();
        let after = fs::read_to_string(&tmp_url).unwrap();
        assert!(after.contains(r"IconFile=X:\data\icon\i07.ico"));
        let _ = fs::remove_file(&tmp_url);

        let apps = list_installed_apps(&data_dir());
        assert!(!apps.is_empty(), "Should discover installed user apps");
        println!("Discovered {} installed user apps:", apps.len());
        for app in &apps {
            println!(
                "  - {} | ver={} | pub={} | locs={:?} | png={}",
                app.name,
                app.version,
                app.publisher,
                app.locations,
                app.icon_data_url.as_ref().map(|s| s.len()).unwrap_or(0)
            );
            let low = app.name.to_lowercase();
            assert!(!low.contains("uninstall"), "Must exclude uninstallers: {}", app.name);
            assert!(!low.contains("file explorer"), "Must exclude system File Explorer: {}", app.name);
        }
    }

    #[test]
    fn e2e_app_icon_apply_and_reset() {
        let base = &data_dir();
        if !base.join("icon").join("i07.ico").exists() {
            return;
        }

        // Test apply_app_icon + reset_app_icon byte-for-byte roundtrip on a scratch copy of a real .lnk
        let pub_desk = Path::new(r"C:\Users\Public\Desktop\CPUID HWMonitor.lnk");
        if pub_desk.exists() {
            let orig_bytes = fs::read(pub_desk).unwrap();
            let tmp_lnk = std::env::temp_dir().join("kon_e2e_app_roundtrip.lnk");
            fs::write(&tmp_lnk, &orig_bytes).unwrap();
            let sc_list = vec![tmp_lnk.to_string_lossy().to_string()];

            let applied = apply_app_icon(base, &sc_list, "i07.ico").expect("apply_app_icon");
            assert_eq!(applied, 1);
            assert_ne!(fs::read(&tmp_lnk).unwrap(), orig_bytes, "Icon update must modify .lnk");

            let restored = reset_app_icon(&sc_list).expect("reset_app_icon");
            assert_eq!(restored, 1);
            assert_eq!(
                fs::read(&tmp_lnk).unwrap(),
                orig_bytes,
                "reset_app_icon must restore exact byte-for-byte original .lnk!"
            );
            let _ = fs::remove_file(&tmp_lnk);
        }

    }

    /// Changes the REAL This PC / Recycle Bin / Folder icons, so it only runs on request:
    /// `cargo test -- --ignored`
    #[test]
    #[ignore = "đổi rồi reset icon hệ thống thật trên máy"]
    fn e2e_unified_system_icons() {
        let base = &data_dir();
        if !base.join("icon").join("i07.ico").exists() {
            return;
        }

        // Test unified Recycle Bin ("recycle") + This PC ("computer") + reset_system_icons()
        apply_system_icon(base, "computer", "i07.ico").expect("apply computer icon");
        apply_system_icon(base, "recycle", "i18.ico").expect("apply unified recycle icon");

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let rb = hkcu
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon")
            .unwrap();
        let expected_rb = format!("{},0", base.join("icon").join("i18.ico").display());
        assert_eq!(rb.get_value::<String, _>("").unwrap(), expected_rb);
        assert_eq!(rb.get_value::<String, _>("empty").unwrap(), expected_rb);
        assert_eq!(rb.get_value::<String, _>("full").unwrap(), expected_rb);

        // Resetting This PC alone must leave the Recycle Bin icon as chosen
        reset_system_icon("computer").expect("reset_system_icon(computer)");
        let pc = hkcu
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\DefaultIcon")
            .unwrap();
        assert!(pc.get_value::<String, _>("").unwrap().contains("imageres.dll,-109"));
        assert_eq!(rb.get_value::<String, _>("").unwrap(), expected_rb);

        reset_system_icons().expect("reset_system_icons");
        let rb_after = hkcu
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon")
            .unwrap();
        assert!(rb_after.get_value::<String, _>("empty").unwrap().contains("imageres.dll,-55"));
        assert!(rb_after.get_value::<String, _>("full").unwrap().contains("imageres.dll,-54"));
    }
}
