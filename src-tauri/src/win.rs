use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT, SND_SYNC};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetClientRect,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SendMessageW, SystemParametersInfoW,
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETCURSORS, SPI_SETDESKWALLPAPER, WM_CLOSE,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Opens an address in the user's default browser.
pub fn open_web_page(url: &str) -> Result<(), String> {
    let (verb, url) = (to_wide("open"), to_wide(url));
    let none = std::ptr::null();
    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), none, none, 1)
    };
    // Documented: anything above 32 means success
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!("Could not open the browser (code {})", result as isize))
    }
}

pub fn list_running_exes() -> HashSet<String> {
    let mut set = HashSet::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return set;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                set.insert(name);
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    set
}

struct FindWindowsCtx {
    wanted: HashSet<u32>,
    found: Vec<(u32, HWND)>,
}

unsafe extern "system" fn find_visible_pid_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut FindWindowsCtx);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if ctx.wanted.contains(&pid) && IsWindowVisible(hwnd) != 0 {
        ctx.found.push((pid, hwnd));
    }
    1
}

fn send_click_to_hwnd(hwnd: HWND) {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rect);
        let cx = ((rect.right - rect.left) / 2) as u32;
        let cy = ((rect.bottom - rect.top) / 2) as u32;
        let pt = ((cy & 0xffff) << 16) | (cx & 0xffff);
        // Mascot*.exe handles WM_LBUTTONDOWN by calling SetWindowPos(HWND_TOPMOST) & initializing interaction
        PostMessageW(hwnd, WM_LBUTTONDOWN, 0x0001, pt as LPARAM);
        PostMessageW(hwnd, WM_LBUTTONUP, 0, pt as LPARAM);
    }
}

/// Activates one or more mascot windows in parallel as soon as each becomes visible (no SetForegroundWindow contention).
pub fn activate_mascots_parallel(pids: Vec<u32>) {
    if pids.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut pending: HashSet<u32> = pids.into_iter().collect();
        for _ in 0..40 {
            if pending.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            let mut ctx = FindWindowsCtx {
                wanted: pending.clone(),
                found: Vec::new(),
            };
            unsafe {
                EnumWindows(Some(find_visible_pid_windows), &mut ctx as *mut _ as LPARAM);
            }
            if !ctx.found.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(50));
                for (pid, hwnd) in ctx.found {
                    if pending.remove(&pid) {
                        send_click_to_hwnd(hwnd);
                    }
                }
            }
        }
    });
}

static CHILD_JOB: OnceLock<usize> = OnceLock::new();

fn get_kill_on_close_job() -> HANDLE {
    *CHILD_JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
        }
        job as usize
    }) as HANDLE
}

/// Clears `Mascot1..Mascot5=0` in `%APPDATA%\K-ON_DTA\MascotTable\MascotTable.ini` before `MascotTable.exe` starts.
/// Why: `MascotTable.exe` (`0x409540`) auto-spawns any `Mascot{1..5}=1` via `ShellExecuteA`, whereas at `0x409565`
/// it ALREADY queries running `K-ON_MASCOT` windows via `SendMessageA(hwnd, 0x8010, 3, 0)` to hide their table seats!
fn clear_mascot_table_autospawn() {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return;
    };
    let ini_dir = Path::new(&appdata).join("K-ON_DTA").join("MascotTable");
    let _ = std::fs::create_dir_all(&ini_dir);
    let ini_path = ini_dir.join("MascotTable.ini");

    let slots = ["Mascot1=", "Mascot2=", "Mascot3=", "Mascot4=", "Mascot5="];
    let existing = std::fs::read_to_string(&ini_path).unwrap_or_else(|_| "[MascotTable]\r\n".into());
    let mut kept_lines: Vec<String> = Vec::new();
    let mut saw_header = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("[MascotTable]") {
            saw_header = true;
            kept_lines.push("[MascotTable]".into());
            continue;
        }
        if !trimmed.is_empty() && !slots.iter().any(|s| trimmed.starts_with(s)) {
            kept_lines.push(trimmed.to_string());
        }
    }
    if !saw_header {
        kept_lines.insert(0, "[MascotTable]".into());
    }
    for i in 1..=5 {
        kept_lines.push(format!("Mascot{i}=0"));
    }
    let _ = std::fs::write(&ini_path, kept_lines.join("\r\n") + "\r\n");
}

struct SyncTableCtx {
    table_hwnd: HWND,
    active_ids: Vec<isize>,
}

unsafe extern "system" fn collect_kon_mascot_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut cls = [0u16; 32];
    let len = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) as usize;
    if len == 0 {
        return 1;
    }
    let name = String::from_utf16_lossy(&cls[..len]);
    if name == "K-ON_MASCOT" {
        let ctx = &mut *(lparam as *mut SyncTableCtx);
        // WM_APP + 0x10 (0x8010), wParam = 3, lParam = 0 returns 0 for MascotTable and 1..=5 for Yui..Azusa
        let id = SendMessageW(hwnd, 0x8010, 3, 0);
        if id == 0 {
            ctx.table_hwnd = hwnd;
        } else if (1..=5).contains(&id) && !ctx.active_ids.contains(&id) {
            ctx.active_ids.push(id);
        }
    }
    1
}

static TABLE_MEMBER_ANIM: AtomicBool = AtomicBool::new(true);

fn mascot_bit_for_exe(exe_lower: &str) -> u8 {
    match exe_lower {
        "mascotyui.exe" => 1 << 0,
        "mascotmio.exe" => 1 << 1,
        "mascotritsu.exe" => 1 << 2,
        "mascottsumugi.exe" => 1 << 3,
        "mascotazusa.exe" => 1 << 4,
        _ => 0,
    }
}

fn find_table_hwnd() -> HWND {
    let mut ctx = SyncTableCtx {
        table_hwnd: std::ptr::null_mut(),
        active_ids: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(collect_kon_mascot_windows), &mut ctx as *mut _ as LPARAM);
    }
    ctx.table_hwnd
}

/// Computes the single atomic `256 + 5bit_active_mask + (32 if !anim)` packet from running process list
/// (with optional immediate override so UI actions update `MascotTable` at `0ms` before child windows even finish opening/closing).
fn build_atomic_table_code(override_mask: Option<(u8, bool)>) -> isize {
    let running = list_running_exes();
    let mut mask = 0u8;
    for exe in [
        "mascotyui.exe",
        "mascotmio.exe",
        "mascotritsu.exe",
        "mascottsumugi.exe",
        "mascotazusa.exe",
    ] {
        if running.contains(exe) {
            mask |= mascot_bit_for_exe(exe);
        }
    }
    if let Some((bits, enable)) = override_mask {
        if enable {
            mask |= bits;
        } else {
            mask &= !bits;
        }
    }
    let anim_bit = if TABLE_MEMBER_ANIM.load(Ordering::Relaxed) { 0u8 } else { 32u8 };
    256 + (mask | anim_bit) as isize
}

static SYNC_SEQ: AtomicUsize = AtomicUsize::new(0);

/// Sends a single atomic `0x8010` packet updating ALL 5 table seats + `yui02.el` + `ase00.el` + member-anim toggle
/// in ONE tick (`<= 200ms`), cancelling any stale older sync loop so rapid clicks never race.
pub fn sync_table_atomic(override_mask: Option<(u8, bool)>) {
    let seq = SYNC_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        for (pass, delay_ms) in [0u64, 230u64, 470u64].into_iter().enumerate() {
            if delay_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            }
            if SYNC_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            let hwnd = find_table_hwnd();
            if !hwnd.is_null() {
                let code = build_atomic_table_code(if pass == 0 { override_mask } else { None });
                unsafe {
                    PostMessageW(hwnd, 0x8010, 3, code);
                }
            }
        }
    });
}

pub fn set_table_member_anim(enable: bool) {
    TABLE_MEMBER_ANIM.store(enable, Ordering::Relaxed);
    sync_table_atomic(None);
}

pub fn launch_app(base_dir: &Path, exe_name: &str, auto_activate: bool) -> Result<u32, String> {
    // Reject path traversal
    if exe_name.contains('\\') || exe_name.contains('/') || exe_name.contains("..") {
        return Err("Invalid executable name".into());
    }
    if exe_name.eq_ignore_ascii_case("MascotTable.exe") {
        clear_mascot_table_autospawn();
    }
    let app_dir = base_dir.join("app");
    let exe_path = app_dir.join(exe_name);
    if !exe_path.exists() {
        return Err(format!("Executable not found: {}", exe_path.display()));
    }
    let child = Command::new(&exe_path)
        .current_dir(&app_dir)
        .spawn()
        .map_err(|e| format!("Failed to start {exe_name}: {e}"))?;

    // Tie child lifetime to KonMenu via Windows Job Object so End Task / exit kills all spawned K-ON! apps immediately
    let job = get_kill_on_close_job();
    if !job.is_null() {
        unsafe {
            AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE);
        }
    }

    let pid = child.id();
    let lower = exe_name.to_lowercase();
    if auto_activate {
        if lower.starts_with("mascot") && lower != "mascottable.exe" {
            activate_mascots_parallel(vec![pid]);
        }
        if lower == "mascottable.exe" {
            sync_table_atomic(None);
        }
    }
    Ok(pid)
}

unsafe extern "system" fn close_pid_set_windows(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let pids = &*(lparam as *const HashSet<u32>);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pids.contains(&pid) {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}

fn sweep_tray_toolbar(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return;
        }
        let mut y = 8;
        while y < rect.bottom {
            let mut x = 8;
            while x < rect.right {
                let pt = (((y as u32) & 0xffff) << 16) | ((x as u32) & 0xffff);
                PostMessageW(hwnd, WM_MOUSEMOVE, 0, pt as LPARAM);
                x += 16;
            }
            y += 16;
        }
    }
}

/// Automatically clears stale/ghost tray icons left by terminated processes without moving the real cursor.
pub fn refresh_notification_area() {
    unsafe {
        let tray = FindWindowW(to_wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
        if !tray.is_null() {
            let notify = FindWindowExW(tray, std::ptr::null_mut(), to_wide("TrayNotifyWnd").as_ptr(), std::ptr::null());
            if !notify.is_null() {
                let pager = FindWindowExW(notify, std::ptr::null_mut(), to_wide("SysPager").as_ptr(), std::ptr::null());
                let tb1 = FindWindowExW(
                    if !pager.is_null() { pager } else { notify },
                    std::ptr::null_mut(),
                    to_wide("ToolbarWindow32").as_ptr(),
                    std::ptr::null(),
                );
                sweep_tray_toolbar(tb1);
            }
        }
        let overflow = FindWindowW(to_wide("NotifyIconOverflowWindow").as_ptr(), std::ptr::null());
        if !overflow.is_null() {
            let tb2 = FindWindowExW(overflow, std::ptr::null_mut(), to_wide("ToolbarWindow32").as_ptr(), std::ptr::null());
            sweep_tray_toolbar(tb2);
        }
    }
}

pub fn stop_apps_batch(exe_names: &[&str]) -> Result<u32, String> {
    let targets: HashSet<String> = exe_names.iter().map(|s| s.to_lowercase()).collect();
    // Separating MascotTable.exe from graceful WM_CLOSE is CRITICAL:
    // MascotTable.exe's WM_CLOSE handler (0x407ee0 -> 0x408d20(1, 0xff)) broadcasts 0x8010 to kill ALL 5 character mascots
    // and writes Mascot1..5=1 to MascotTable.ini! Force-terminating MascotTable.exe closes ONLY the table.
    let mut graceful_pids = HashSet::new();
    let mut force_pids = HashSet::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err("Failed to inspect processes".into());
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if targets.contains(&name) {
                    if name == "mascottable.exe" {
                        force_pids.insert(entry.th32ProcessID);
                    } else {
                        graceful_pids.insert(entry.th32ProcessID);
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }

    if graceful_pids.is_empty() && force_pids.is_empty() {
        return Ok(0);
    }

    let mut stopped = 0u32;

    // 1. Force-kill MascotTable.exe immediately so it NEVER broadcasts exit to the 5 members
    for pid in force_pids {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                if TerminateProcess(h, 0) != 0 {
                    stopped += 1;
                }
                CloseHandle(h);
            }
        }
    }

    // 2. Gracefully WM_CLOSE character mascots / clocks / calendars so characters notify MascotTable (if still open) to sit back down
    if !graceful_pids.is_empty() {
        unsafe {
            EnumWindows(Some(close_pid_set_windows), &graceful_pids as *const _ as LPARAM);
        }
        std::thread::sleep(std::time::Duration::from_millis(90));

        for pid in graceful_pids {
            unsafe {
                let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
                if !h.is_null() {
                    if WaitForSingleObject(h, 0) == 0 || TerminateProcess(h, 0) != 0 {
                        stopped += 1;
                    }
                    CloseHandle(h);
                } else {
                    stopped += 1;
                }
            }
        }
    }

    if stopped > 0 {
        refresh_notification_area();
    }
    Ok(stopped)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WallpaperBackup {
    saved_image_path: String,
    original_path: String,
    wallpaper_style: String,
    tile_wallpaper: String,
}

/// Writes a registry string, keeping `%SystemRoot%`-style values expandable (REG_EXPAND_SZ) as Windows stores them.
fn set_reg_string(key: &RegKey, name: &str, value: &str) -> std::io::Result<()> {
    if value.contains('%') {
        let bytes = to_wide(value).iter().flat_map(|u| u.to_le_bytes()).collect();
        key.set_raw_value(name, &RegValue { bytes, vtype: REG_EXPAND_SZ })
    } else {
        key.set_value(name, &value)
    }
}

pub fn launcher_dir() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    let dir = base.join("KonMenuLauncher");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn is_kon_wallpaper(path: &str) -> bool {
    let p = path.to_lowercase();
    p.contains("konmenulauncher") && p.contains("active_wp")
}

/// True while the desktop still shows a wallpaper set by KonMenu.
pub fn is_kon_wallpaper_active() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\Desktop")
        .and_then(|k| k.get_value::<String, _>("Wallpaper"))
        .map(|p| is_kon_wallpaper(&p))
        .unwrap_or(false)
}

pub fn set_wallpaper(bmp_path: &Path, style: &str) -> Result<(), String> {
    let path_str = bmp_path
        .to_str()
        .ok_or_else(|| "Invalid wallpaper path".to_string())?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Control Panel\Desktop")
        .map_err(|e| format!("Registry error: {e}"))?;

    // Backup non-KonMenu wallpaper (including copying the image file so Windows overwriting TranscodedWallpaper never loses it!)
    let cur_wp: String = key.get_value("Wallpaper").unwrap_or_default();
    if !cur_wp.is_empty() && !is_kon_wallpaper(&cur_wp) && Path::new(&cur_wp).exists() {
        let dir = launcher_dir();
        let ext = Path::new(&cur_wp)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("img");
        let saved_img = dir.join(format!("wallpaper_original_backup.{ext}"));
        let copy_ok = std::fs::copy(&cur_wp, &saved_img).is_ok();
        let backup = WallpaperBackup {
            saved_image_path: if copy_ok {
                saved_img.to_string_lossy().to_string()
            } else {
                cur_wp.clone()
            },
            original_path: cur_wp,
            wallpaper_style: key.get_value("WallpaperStyle").unwrap_or_else(|_| "10".into()),
            tile_wallpaper: key.get_value("TileWallpaper").unwrap_or_else(|_| "0".into()),
        };
        if let Ok(json) = serde_json::to_string_pretty(&backup) {
            let _ = std::fs::write(dir.join("wallpaper_backup.json"), json);
        }
    }

    let (wp_style, tile) = match style {
        "fit" => ("6", "0"),
        "stretch" => ("2", "0"),
        "center" => ("0", "0"),
        "tile" => ("0", "1"),
        _ => ("10", "0"), // fill
    };
    key.set_value("Wallpaper", &path_str).map_err(|e| e.to_string())?;
    key.set_value("WallpaperStyle", &wp_style).map_err(|e| e.to_string())?;
    key.set_value("TileWallpaper", &tile).map_err(|e| e.to_string())?;

    let wide = to_wide(path_str);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide.as_ptr() as *mut _,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        return Err("SystemParametersInfoW(SPI_SETDESKWALLPAPER) failed".into());
    }
    Ok(())
}

pub fn reset_wallpaper() -> Result<String, String> {
    let json_path = launcher_dir().join("wallpaper_backup.json");
    let raw = std::fs::read_to_string(&json_path)
        .map_err(|_| "Chưa có bản lưu hình nền gốc (chỉ lưu khi bạn đổi từ hình nền bên ngoài sang K-ON!)".to_string())?;
    let b: WallpaperBackup = serde_json::from_str(&raw).map_err(|e| e.to_string())?;

    let restore_target = if Path::new(&b.saved_image_path).exists() {
        &b.saved_image_path
    } else if Path::new(&b.original_path).exists() {
        &b.original_path
    } else {
        return Err("Không tìm thấy file ảnh hình nền gốc đã sao lưu".into());
    };

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Control Panel\Desktop")
        .map_err(|e| format!("Registry error: {e}"))?;
    key.set_value("Wallpaper", restore_target).map_err(|e| e.to_string())?;
    key.set_value("WallpaperStyle", &b.wallpaper_style)
        .map_err(|e| e.to_string())?;
    key.set_value("TileWallpaper", &b.tile_wallpaper)
        .map_err(|e| e.to_string())?;

    let wide = to_wide(restore_target);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            wide.as_ptr() as *mut _,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        return Err("SystemParametersInfoW(SPI_SETDESKWALLPAPER) failed".into());
    }
    let name = Path::new(&b.original_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Original Wallpaper")
        .to_string();
    Ok(name)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CursorBackup {
    scheme: String,
    arrow: String,
    wait: String,
    app_starting: String,
}

fn cursor_backup_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    base.join("KonMenuLauncher").join("cursor_backup.json")
}

/// Recognises a K-ON! cursor by its shape (`...\cursor\NN.cur`), not by the current data folder:
/// after the folder is moved, the registry still points at the OLD location.
fn is_kon_cursor(path: &str) -> bool {
    let p = path.trim().replace('/', "\\").to_lowercase();
    let mut parts = p.rsplit('\\');
    let file = parts.next().unwrap_or("");
    let folder = parts.next().unwrap_or("");
    folder == "cursor"
        && file
            .strip_suffix(".cur")
            .is_some_and(|stem| stem.len() == 2 && stem.bytes().all(|b| b.is_ascii_digit()))
}

/// True while the active Windows arrow is one of the K-ON! cursors.
pub fn is_kon_cursor_active() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Control Panel\Cursors")
        .and_then(|k| k.get_value::<String, _>("Arrow"))
        .map(|p| is_kon_cursor(&p))
        .unwrap_or(false)
}

fn refresh_cursors() {
    unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            std::ptr::null_mut(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}

pub fn apply_cursor_set(base_dir: &Path, set_id: &str) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Control Panel\Cursors")
        .map_err(|e| format!("Registry error: {e}"))?;
    write_cursor_set(&key, &cursor_backup_path(), base_dir, set_id)?;
    refresh_cursors();
    Ok(())
}

fn write_cursor_set(key: &RegKey, backup_path: &Path, base_dir: &Path, set_id: &str) -> Result<(), String> {
    if set_id.len() != 2 || !set_id.chars().all(|c| c.is_ascii_digit()) {
        return Err("Invalid cursor set id".into());
    }
    let cur_dir = base_dir.join("cursor");
    let arrow = cur_dir.join(format!("{set_id}.cur"));
    let wait = cur_dir.join(format!("{set_id}w.cur"));
    let appstart = cur_dir.join(format!("{set_id}w2.cur"));
    if !arrow.exists() {
        return Err(format!("Cursor file missing: {}", arrow.display()));
    }

    // Save external (non-KonMenu) cursor before overwriting so switching 00 -> 10 -> 03 keeps original backup
    let cur_arrow: String = key.get_value("Arrow").unwrap_or_default();
    if !cur_arrow.is_empty() && !is_kon_cursor(&cur_arrow) {
        let backup = CursorBackup {
            scheme: key.get_value("").unwrap_or_default(),
            arrow: cur_arrow,
            wait: key.get_value("Wait").unwrap_or_default(),
            app_starting: key.get_value("AppStarting").unwrap_or_default(),
        };
        if let Some(parent) = backup_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
        std::fs::write(backup_path, json)
            .map_err(|e| format!("Không lưu được con trỏ gốc nên chưa đổi con trỏ: {e}"))?;
    }

    key.set_value("Arrow", &arrow.to_string_lossy().as_ref())
        .map_err(|e| e.to_string())?;
    if wait.exists() {
        key.set_value("Wait", &wait.to_string_lossy().as_ref())
            .map_err(|e| e.to_string())?;
    }
    if appstart.exists() {
        key.set_value("AppStarting", &appstart.to_string_lossy().as_ref())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn reset_cursors() -> Result<String, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Control Panel\Cursors")
        .map_err(|e| format!("Registry error: {e}"))?;
    let restored_label = restore_cursors(&hkcu, &key, &cursor_backup_path())?;
    refresh_cursors();
    Ok(restored_label)
}

fn restore_cursors(hkcu: &RegKey, key: &RegKey, backup_path: &Path) -> Result<String, String> {
    // 1. Prefer saved pre-KonMenu backup (e.g. Hatsune Miku). Older versions could overwrite it with a
    //    K-ON! path after the data folder moved; such a backup is useless, so fall through to the scheme.
    let backup = std::fs::read_to_string(backup_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<CursorBackup>(&raw).ok())
        .filter(|b| !is_kon_cursor(&b.arrow));
    let Some(b) = backup else {
        // 2. Fallback: active Windows saved scheme (e.g. Hatsune Miku_Colorful Stage) -> else Aero
        return restore_from_scheme_or_aero(hkcu, key);
    };
    set_reg_string(key, "Arrow", &b.arrow).map_err(|e| e.to_string())?;
    set_reg_string(key, "Wait", &b.wait).map_err(|e| e.to_string())?;
    set_reg_string(key, "AppStarting", &b.app_starting).map_err(|e| e.to_string())?;
    Ok(if b.scheme.is_empty() { "Original Cursor".into() } else { b.scheme })
}

fn restore_from_scheme_or_aero(hkcu: &RegKey, key: &RegKey) -> Result<String, String> {
    let scheme_name: String = key.get_value("").unwrap_or_default();
    if !scheme_name.is_empty() {
        if let Ok(schemes) = hkcu.open_subkey(r"Control Panel\Cursors\Schemes") {
            if let Ok(csv) = schemes.get_value::<String, _>(&scheme_name) {
                let parts: Vec<&str> = csv.split(',').collect();
                if parts.len() >= 4 && !parts[0].is_empty() {
                    set_reg_string(key, "Arrow", parts[0]).map_err(|e| e.to_string())?;
                    set_reg_string(key, "AppStarting", parts[2])
                        .map_err(|e| e.to_string())?;
                    set_reg_string(key, "Wait", parts[3]).map_err(|e| e.to_string())?;
                    return Ok(scheme_name);
                }
            }
        }
    }
    set_reg_string(key, "Arrow", r"%SystemRoot%\cursors\aero_arrow.cur")
        .map_err(|e| e.to_string())?;
    set_reg_string(key, "Wait", r"%SystemRoot%\cursors\aero_busy.ani")
        .map_err(|e| e.to_string())?;
    set_reg_string(key, "AppStarting", r"%SystemRoot%\cursors\aero_working.ani")
        .map_err(|e| e.to_string())?;
    Ok("Windows Aero".into())
}

pub fn play_wav_file(wav_path: &Path) -> Result<(), String> {
    play_wav(wav_path, SND_ASYNC)
}

/// Returns once the sound has finished.
pub fn play_wav_file_and_wait(wav_path: &Path) -> Result<(), String> {
    play_wav(wav_path, SND_SYNC)
}

fn play_wav(wav_path: &Path, mode: u32) -> Result<(), String> {
    if !wav_path.exists() {
        return Err(format!("WAV not found: {}", wav_path.display()));
    }
    let wide = to_wide(&wav_path.to_string_lossy());
    unsafe {
        PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_FILENAME | mode | SND_NODEFAULT);
    }
    Ok(())
}

fn sound_event_subkey(event_id: &str) -> Option<&'static str> {
    match event_id {
        // Merged into WindowsLogon in the UI; kept so voices assigned by older versions can still be reset
        "SystemStart" => Some(r"AppEvents\Schemes\Apps\.Default\SystemStart\.Current"),
        "SystemExit" => Some(r"AppEvents\Schemes\Apps\.Default\SystemExit\.Current"),
        "Notification.Default" => Some(r"AppEvents\Schemes\Apps\.Default\Notification.Default\.Current"),
        // No longer offered in the UI; kept so voices assigned by older versions can still be reset
        "MailBeep" => Some(r"AppEvents\Schemes\Apps\.Default\MailBeep\.Current"),
        "WindowsLogon" => Some(r"AppEvents\Schemes\Apps\.Default\WindowsLogon\.Current"),
        "EmptyRecycleBin" => Some(r"AppEvents\Schemes\Apps\Explorer\EmptyRecycleBin\.Current"),
        _ => None,
    }
}

type VoiceBackup = BTreeMap<String, Option<String>>;

fn voice_backup_path() -> std::path::PathBuf {
    launcher_dir().join("voice_backup.json")
}

fn load_voice_backup(path: &Path) -> VoiceBackup {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_voice_backup(path: &Path, backup: &VoiceBackup) -> Result<(), String> {
    let json = serde_json::to_string_pretty(backup).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// Recognises a K-ON! voice (`...\voice\<file>.wav`) even if it still points at a previous data folder.
fn is_kon_voice(path: &str, base_dir: &Path) -> bool {
    let p = path.trim().replace('/', "\\").to_lowercase();
    let mut parts = p.rsplit('\\');
    let file = parts.next().unwrap_or("");
    let folder = parts.next().unwrap_or("");
    folder == "voice"
        && file.ends_with(".wav")
        && (["yui", "mio", "ritsu", "tsumugi", "azusa"].iter().any(|n| file.starts_with(n))
            || base_dir.join("voice").join(file).exists())
}

pub fn assign_system_voice(base_dir: &Path, event_id: &str, wav_file: &str) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    write_system_voice(&hkcu, &voice_backup_path(), base_dir, event_id, wav_file)
}

fn write_system_voice(
    root: &RegKey,
    backup_path: &Path,
    base_dir: &Path,
    event_id: &str,
    wav_file: &str,
) -> Result<(), String> {
    if wav_file.contains('\\') || wav_file.contains('/') || wav_file.contains("..") {
        return Err("Invalid wav filename".into());
    }
    let subkey =
        sound_event_subkey(event_id).ok_or_else(|| format!("Unknown sound event: {event_id}"))?;
    let wav_path = base_dir.join("voice").join(wav_file);
    if !wav_path.exists() {
        return Err(format!("Voice file not found: {}", wav_path.display()));
    }
    let (key, _) = root.create_subkey(subkey).map_err(|e| e.to_string())?;

    // Remember the user's own sound (None = no value at all) before replacing it with a K-ON! voice
    let current: Option<String> = key.get_value("").ok();
    if !current.as_deref().is_some_and(|c| is_kon_voice(c, base_dir)) {
        let mut backup = load_voice_backup(backup_path);
        backup.insert(event_id.to_string(), current);
        save_voice_backup(backup_path, &backup)
            .map_err(|e| format!("Không lưu được âm thanh gốc nên chưa gán: {e}"))?;
    }
    key.set_value("", &wav_path.to_string_lossy().as_ref())
        .map_err(|e| e.to_string())
}

/// `only` = one event ID, `None` = every event.
pub fn reset_system_voices(base_dir: &Path, only: Option<&str>) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    restore_system_voices(&hkcu, &voice_backup_path(), base_dir, only)
}

/// Restores only events that currently play a K-ON! voice; sounds the user never changed stay untouched.
fn restore_system_voices(
    root: &RegKey,
    backup_path: &Path,
    base_dir: &Path,
    only: Option<&str>,
) -> Result<(), String> {
    let mut backup = load_voice_backup(backup_path);
    let mut errors = Vec::new();
    for ev in [
        "SystemStart",
        "SystemExit",
        "Notification.Default",
        "MailBeep",
        "WindowsLogon",
        "EmptyRecycleBin",
    ]
    .into_iter()
    .filter(|ev| only.is_none_or(|o| o == *ev))
    {
        let Some(sub) = sound_event_subkey(ev) else { continue };
        let current: String = root
            .open_subkey(sub)
            .and_then(|k| k.get_value(""))
            .unwrap_or_default();
        if !is_kon_voice(&current, base_dir) {
            backup.remove(ev); // the user already picked another sound themselves
            continue;
        }
        // Voices assigned by older versions have no backup: use the event's Windows default sound instead
        let original = match backup.get(ev) {
            Some(saved) => saved.clone(),
            None => root
                .open_subkey(sub.replace(r"\.Current", r"\.Default"))
                .and_then(|k| k.get_value(""))
                .ok(),
        };
        let res = root.create_subkey(sub).and_then(|(key, _)| match &original {
            Some(v) => set_reg_string(&key, "", v),
            None => key.delete_value(""),
        });
        match res {
            Ok(()) => {
                backup.remove(ev);
            }
            Err(e) => errors.push(format!("{ev}: {e}")),
        }
    }
    save_voice_backup(backup_path, &backup)?;
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

/// These tests only touch a scratch registry key and temp folders, never the user's real settings.
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Scratch {
        root: RegKey,
        reg_path: String,
        dir: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            let tag = format!("{name}_{}", std::process::id());
            let reg_path = format!(r"Software\KonMenuLauncherTest_{tag}");
            let (root, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&reg_path).unwrap();
            let dir = std::env::temp_dir().join(format!("konmenu_test_{tag}"));
            for d in ["old", "new"] {
                for (sub, files) in [
                    ("cursor", ["00.cur", "00w.cur", "00w2.cur", "03.cur"]),
                    ("voice", ["yui-01.wav", "mio-01.wav", "a.wav", "b.wav"]),
                ] {
                    let p = dir.join(d).join(sub);
                    std::fs::create_dir_all(&p).unwrap();
                    for f in files {
                        std::fs::write(p.join(f), b"x").unwrap();
                    }
                }
            }
            Self { root, reg_path, dir }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.reg_path);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    const MIKU: &str = r"C:\Cursors\Miku\arrow.ani";

    #[test]
    fn cursor_backup_survives_moving_the_data_folder() {
        let s = Scratch::new("cursor_move");
        let bak = s.dir.join("cursor_backup.json");
        s.root.set_value("Arrow", &MIKU).unwrap();
        s.root.set_value("Wait", &r"%SystemRoot%\cursors\aero_busy.ani").unwrap();

        write_cursor_set(&s.root, &bak, &s.dir.join("old"), "00").unwrap();
        write_cursor_set(&s.root, &bak, &s.dir.join("new"), "00").unwrap();
        write_cursor_set(&s.root, &bak, &s.dir.join("new"), "03").unwrap();
        assert!(is_kon_cursor(&s.root.get_value::<String, _>("Arrow").unwrap()));

        restore_cursors(&s.root, &s.root, &bak).unwrap();
        assert_eq!(s.root.get_value::<String, _>("Arrow").unwrap(), MIKU);
        assert_eq!(s.root.get_raw_value("Wait").unwrap().vtype, REG_EXPAND_SZ);
    }

    #[test]
    fn cursor_backup_damaged_by_old_version_falls_back_to_scheme() {
        let s = Scratch::new("cursor_damaged");
        let bak = s.dir.join("cursor_backup.json");
        let broken = CursorBackup {
            scheme: "Miku".into(),
            arrow: r"D:\k-on_dta\k-on_dta\cursor\03.cur".into(),
            wait: String::new(),
            app_starting: String::new(),
        };
        std::fs::write(&bak, serde_json::to_string(&broken).unwrap()).unwrap();
        s.root.set_value("", &"Miku").unwrap();
        let (schemes, _) = s.root.create_subkey(r"Control Panel\Cursors\Schemes").unwrap();
        schemes.set_value("Miku", &format!("{MIKU},help.ani,work.ani,busy.ani")).unwrap();

        assert_eq!(restore_cursors(&s.root, &s.root, &bak).unwrap(), "Miku");
        assert_eq!(s.root.get_value::<String, _>("Arrow").unwrap(), MIKU);
        assert_eq!(s.root.get_value::<String, _>("Wait").unwrap(), "busy.ani");
    }

    fn sound(s: &Scratch, ev: &str) -> Option<String> {
        s.root.open_subkey(sound_event_subkey(ev).unwrap()).ok()?.get_value("").ok()
    }

    fn set_sound(s: &Scratch, sub: &str, value: &str) {
        let (k, _) = s.root.create_subkey(sub).unwrap();
        k.set_value("", &value).unwrap();
    }

    #[test]
    fn voice_reset_restores_original_sounds_only() {
        let s = Scratch::new("voice_reset");
        let bak = s.dir.join("voice_backup.json");
        let (old, new) = (s.dir.join("old"), s.dir.join("new"));
        let mail = r"%SystemRoot%\media\Windows Notify Email.wav";
        set_sound(&s, sound_event_subkey("MailBeep").unwrap(), mail);
        set_sound(&s, sound_event_subkey("SystemStart").unwrap(), r"C:\my\start.wav");

        write_system_voice(&s.root, &bak, &old, "MailBeep", "yui-01.wav").unwrap();
        write_system_voice(&s.root, &bak, &new, "MailBeep", "a.wav").unwrap(); // moved + other voice
        write_system_voice(&s.root, &bak, &new, "EmptyRecycleBin", "b.wav").unwrap(); // had no value
        let popup = r"%SystemRoot%\media\Windows Notify System Generic.wav";
        set_sound(&s, sound_event_subkey("Notification.Default").unwrap(), popup);
        write_system_voice(&s.root, &bak, &new, "Notification.Default", "mio-01.wav").unwrap();
        assert!(sound(&s, "Notification.Default").unwrap().ends_with("mio-01.wav"));
        // Resetting one event leaves the others assigned
        restore_system_voices(&s.root, &bak, &new, Some("Notification.Default")).unwrap();
        assert_eq!(sound(&s, "Notification.Default").as_deref(), Some(popup));
        assert!(sound(&s, "MailBeep").unwrap().ends_with("a.wav"));
        restore_system_voices(&s.root, &bak, &new, None).unwrap();

        assert_eq!(sound(&s, "MailBeep").as_deref(), Some(mail));
        assert_eq!(sound(&s, "Notification.Default").as_deref(), Some(popup));
        assert_eq!(sound(&s, "SystemStart").as_deref(), Some(r"C:\my\start.wav"));
        assert_eq!(sound(&s, "EmptyRecycleBin"), None);
    }

    #[test]
    fn voice_reset_without_backup_uses_windows_default() {
        let s = Scratch::new("voice_nobackup");
        let bak = s.dir.join("voice_backup.json");
        let sub = sound_event_subkey("MailBeep").unwrap();
        set_sound(&s, sub, r"D:\k-on_dta\k-on_dta\voice\yui-01.wav");
        set_sound(&s, &sub.replace(r"\.Current", r"\.Default"), "default.wav");
        restore_system_voices(&s.root, &bak, &s.dir.join("new"), None).unwrap();
        assert_eq!(sound(&s, "MailBeep").as_deref(), Some("default.wav"));
    }
}
