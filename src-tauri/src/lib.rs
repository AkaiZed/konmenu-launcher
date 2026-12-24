mod app_icons;
mod autostart;
mod folder_icons;
mod idx;
mod notify;
mod shutdown;
mod win;

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, State, WindowEvent,
};

fn default_true() -> bool {
    true
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub data_dir: String,
    pub theme: String,
    pub lang: String,
    pub ui_sound: bool,
    #[serde(default = "default_true")]
    pub table_member_anim: bool,
    #[serde(default)]
    pub applied_cursor_set: Option<String>,
    #[serde(default)]
    pub applied_icons: HashMap<String, String>,
    #[serde(default)]
    pub applied_voices: HashMap<String, String>,
    /// Notification app ID -> K-ON! voice file
    #[serde(default)]
    pub app_voices: HashMap<String, String>,
}

/// Where the K-ON! pack this launcher is made for can be downloaded (also linked in the README)
const RESOURCE_PAGE: &str = "https://drive.google.com/drive/folders/1uLDx1eqEPVoQiN1UJSK5XmsZh_AsP-pm?usp=drive_link";

/// A usable K-ON! folder has the programs in `app/` and the picture/sound archive
fn is_data_dir(dir: &Path) -> bool {
    dir.join("app").is_dir() && dir.join("KonMenu.idx").is_file()
}

/// Names the parts of the K-ON! folder that are absent or empty, so a half-finished unpack is noticed
fn missing_parts(dir: &Path) -> Vec<&'static str> {
    let has_file = |sub: &str, ext: &str| {
        fs::read_dir(dir.join(sub)).into_iter().flatten().flatten().any(|e| {
            e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(ext))
        })
    };
    let mut missing: Vec<&'static str> = [("app", "exe"), ("cursor", "cur"), ("icon", "ico"), ("voice", "wav")]
        .into_iter()
        .filter(|(sub, ext)| !has_file(sub, ext))
        .map(|(sub, _)| sub)
        .collect();
    if !dir.join("KonMenu.idx").is_file() {
        missing.push("KonMenu.idx");
    }
    missing
}

/// Finds the K-ON! folder from the one the user picked. Unpacking often adds a level (`data/data`), and the
/// user may pick a folder inside it, so the parent and two levels below are tried too.
/// The error is a code that the UI turns into text; `missing:` is followed by the absent parts.
fn resolve_data_dir(picked: &Path) -> Result<PathBuf, String> {
    let named = |dir: &Path| [dir.join("data"), dir.join("k-on_dta")];
    let entries: Vec<PathBuf> =
        fs::read_dir(picked).into_iter().flatten().flatten().map(|e| e.path()).collect();
    let below = entries.iter().filter(|p| p.is_dir());
    let found = std::iter::once(picked.to_path_buf())
        .chain(named(picked))
        .chain(below.flat_map(|dir| std::iter::once(dir.clone()).chain(named(dir))))
        .chain(picked.parent().map(Path::to_path_buf))
        .find(|dir| is_data_dir(dir));
    // Not found whole: a folder with only some of the parts is explained by what it lacks
    let candidate = found.unwrap_or_else(|| picked.to_path_buf());
    let missing = missing_parts(&candidate);
    if missing.is_empty() {
        return Ok(candidate);
    }
    if is_data_dir(&candidate) || candidate.join("KonMenu.idx").is_file() || candidate.join("app").is_dir() {
        return Err(format!("missing:{}", missing.join(", ")));
    }
    let is_kon_zip = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        [".zip", ".rar", ".7z"].iter().any(|ext| name.ends_with(ext))
            && ["kon", "k-on", "data"].iter().any(|word| name.contains(word))
    };
    Err(if entries.iter().any(is_kon_zip) { "zip" } else { "not_found" }.into())
}

/// Finds `data/` (or `k-on_dta/`) next to the exe or in a folder above it, so the build in
/// `src-tauri/target/release` uses the project's own `data/`.
fn find_data_dir(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir
        .ancestors()
        .flat_map(|dir| [dir.join("data"), dir.join("k-on_dta")])
        .find(|p| is_data_dir(p))
}

fn detect_default_data_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let exe_dir = exe.parent().unwrap_or(Path::new("."));
    find_data_dir(exe_dir).unwrap_or_else(|| exe_dir.join("data"))
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            data_dir: detect_default_data_dir().to_string_lossy().to_string(),
            theme: "pink".into(),
            lang: "vi".into(),
            ui_sound: true,
            table_member_anim: true,
            applied_cursor_set: None,
            applied_icons: HashMap::new(),
            applied_voices: HashMap::new(),
            app_voices: HashMap::new(),
        }
    }
}

struct AppState {
    config: Mutex<AppConfig>,
    /// Folder icon waiting for the user's OK after the data folder moved (re-applying it restarts Explorer)
    pending_folder_icon: Mutex<Option<String>>,
}

/// Tray menu entries, kept so their text can follow the interface language
struct TrayMenu {
    show: MenuItem<tauri::Wry>,
    launch_all: MenuItem<tauri::Wry>,
    stop_all: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// Tray texts in menu order: show, launch all, stop all, quit
fn tray_labels(lang: &str) -> [&'static str; 4] {
    if lang == "vi" {
        ["Mở KonMenu", "Bật tất cả (5 người + Bàn trà)", "Tắt hết", "Thoát KonMenu"]
    } else {
        ["Open KonMenu", "Launch All (5 members + Tea Table)", "Stop All", "Quit KonMenu"]
    }
}

impl TrayMenu {
    fn set_lang(&self, lang: &str) {
        let items = [&self.show, &self.launch_all, &self.stop_all, &self.quit];
        for (item, text) in items.into_iter().zip(tray_labels(lang)) {
            let _ = item.set_text(text);
        }
    }
}

#[derive(Serialize)]
struct StepError {
    step: String,
    error: String,
}

fn config_file_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("KonMenuLauncher").join("config.json")
}

fn cache_dir_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("KonMenuLauncher").join("cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Re-points saved selections at the new data folder. The Folder icon needs UAC and an Explorer restart,
/// so it is returned for the UI to confirm instead of being applied here.
fn reapply_saved_paths(cfg: &AppConfig) -> Option<String> {
    let base = Path::new(&cfg.data_dir);
    if !is_data_dir(base) {
        return None;
    }
    if let Some(set_id) = cfg.applied_cursor_set.as_deref() {
        let _ = win::apply_cursor_set(base, set_id);
    }
    for (target, file) in cfg.applied_icons.iter().filter(|(t, _)| *t != "folder") {
        let _ = app_icons::apply_system_icon(base, target, file);
    }
    for (event_id, file) in &cfg.applied_voices {
        let _ = win::assign_system_voice(base, event_id, file);
    }
    app_icons::reapply_app_icons(base);
    folder_icons::reapply(base);
    cfg.applied_icons.get("folder").cloned()
}

fn load_config() -> (AppConfig, Option<String>) {
    let p = config_file_path();
    let mut cfg: AppConfig = fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut pending_folder_icon = None;
    // Auto-switch to portable data/ next to exe if the saved folder no longer exists
    if !is_data_dir(Path::new(&cfg.data_dir)) {
        let detected = detect_default_data_dir();
        if is_data_dir(&detected) {
            cfg.data_dir = detected.to_string_lossy().to_string();
            let _ = save_config_to_disk(&cfg);
            pending_folder_icon = reapply_saved_paths(&cfg);
        }
    }
    (cfg, pending_folder_icon)
}

fn save_config_to_disk(cfg: &AppConfig) -> Result<(), String> {
    let p = config_file_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(p, json).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct AssetList {
    data_dir: String,
    valid: bool,
    /// The folder used before is gone or incomplete (false on a first run)
    data_dir_lost: bool,
    has_idx: bool,
    running_exes: Vec<String>,
    mascots: Vec<String>,
    clocks: Vec<String>,
    calendars: Vec<String>,
    cursor_sets: Vec<String>,
    icons: Vec<String>,
    voices: Vec<String>,
    wallpapers: Vec<String>,
    holidays: String,
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().unwrap().clone()
}

/// The backend alone tracks the data folder and applied cursor/icons/voices; the frontend's copy may be from app start.
fn merge_config(current: &AppConfig, incoming: AppConfig) -> AppConfig {
    AppConfig {
        data_dir: current.data_dir.clone(),
        applied_cursor_set: current.applied_cursor_set.clone(),
        applied_icons: current.applied_icons.clone(),
        applied_voices: current.applied_voices.clone(),
        app_voices: current.app_voices.clone(),
        ..incoming
    }
}

#[tauri::command]
async fn update_config(
    state: State<'_, AppState>,
    tray_menu: State<'_, TrayMenu>,
    cfg: AppConfig,
) -> Result<AppConfig, String> {
    let (next, lang_changed, anim_changed) = {
        let mut guard = state.config.lock().unwrap();
        let lang_changed = guard.lang != cfg.lang;
        let anim_changed = guard.table_member_anim != cfg.table_member_anim;
        let next = merge_config(&guard, cfg);
        save_config_to_disk(&next)?;
        *guard = next.clone();
        (next, lang_changed, anim_changed)
    };
    if lang_changed {
        tray_menu.set_lang(&next.lang);
    }
    if anim_changed {
        win::set_table_member_anim(next.table_member_anim);
    }
    Ok(next)
}

/// Returns (once) the Folder icon that still points at the old data folder.
#[tauri::command]
fn take_pending_folder_icon(state: State<'_, AppState>) -> Option<String> {
    state.pending_folder_icon.lock().unwrap().take()
}

#[tauri::command]
fn reset_restarts_explorer() -> bool {
    app_icons::reset_restarts_explorer()
}

#[tauri::command]
fn scan_assets(state: State<'_, AppState>) -> AssetList {
    let data_dir = state.config.lock().unwrap().data_dir.clone();
    let base = PathBuf::from(&data_dir);
    let app_dir = base.join("app");
    let valid = missing_parts(&base).is_empty();
    let data_dir_lost = !valid && base != detect_default_data_dir();
    let idx_path = base.join("KonMenu.idx");
    let has_idx = idx_path.exists();

    let mut mascots = Vec::new();
    let mut clocks = Vec::new();
    let mut calendars = Vec::new();
    if let Ok(rd) = fs::read_dir(&app_dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if lower.ends_with(".exe") {
                if lower.starts_with("mascot") {
                    mascots.push(name);
                } else if lower.starts_with("konclock") {
                    clocks.push(name);
                } else if lower == "kondaily.exe" || lower == "konmonthly.exe" {
                    calendars.push(name);
                }
            }
        }
    }
    mascots.sort();
    clocks.sort();
    calendars.sort();

    let mut cursor_sets = Vec::new();
    if let Ok(rd) = fs::read_dir(base.join("cursor")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.len() == 6 && name.ends_with(".cur") && name[0..2].chars().all(|c| c.is_ascii_digit()) {
                cursor_sets.push(name[0..2].to_string());
            }
        }
    }
    cursor_sets.sort();

    let mut icons = Vec::new();
    if let Ok(rd) = fs::read_dir(base.join("icon")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.to_lowercase().ends_with(".ico") {
                icons.push(name);
            }
        }
    }
    icons.sort();

    let mut voices = Vec::new();
    if let Ok(rd) = fs::read_dir(base.join("voice")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.to_lowercase().ends_with(".wav") {
                voices.push(name);
            }
        }
    }
    voices.sort();

    let mut wallpapers = Vec::new();
    if has_idx {
        if let Ok(entries) = idx::list_entries(&idx_path) {
            let mut ids: Vec<String> = entries
                .into_iter()
                .filter_map(|e| {
                    if e.name.starts_with("wp") && e.name.ends_with("_800.el") {
                        Some(e.name[2..4].to_string())
                    } else {
                        None
                    }
                })
                .collect();
            ids.sort();
            ids.dedup();
            wallpapers = ids;
        }
    }

    let holidays = fs::read_to_string(app_dir.join("holidays.txt")).unwrap_or_default();
    let running_exes: Vec<String> = win::list_running_exes().into_iter().collect();

    AssetList {
        data_dir,
        data_dir_lost,
        valid,
        has_idx,
        running_exes,
        mascots,
        clocks,
        calendars,
        cursor_sets,
        icons,
        voices,
        wallpapers,
        holidays,
    }
}

#[tauri::command]
fn get_running_exes() -> Vec<String> {
    // Only return K-ON! executables instead of all ~200 system processes over IPC every 500ms
    win::list_running_exes()
        .into_iter()
        .filter(|n| n.starts_with("mascot") || n.starts_with("konclock") || n == "kondaily.exe" || n == "konmonthly.exe")
        .collect()
}

const ALL_CLOCK_EXES: [&str; 7] = [
    "KonClock.exe",
    "KonClock2.exe",
    "KonClock3.exe",
    "KonClock4.exe",
    "KonClock5.exe",
    "KonClock6.exe",
    "KonClock7.exe",
];

fn mascot_bit(exe_lower: &str) -> u8 {
    match exe_lower {
        "mascotyui.exe" => 1u8 << 0,
        "mascotmio.exe" => 1u8 << 1,
        "mascotritsu.exe" => 1u8 << 2,
        "mascottsumugi.exe" => 1u8 << 3,
        "mascotazusa.exe" => 1u8 << 4,
        _ => 0,
    }
}

/// Resolves only once the .exe really started (or was asked to stop), so the UI can report failures.
#[tauri::command]
async fn toggle_app(state: State<'_, AppState>, exe: String, enable: bool) -> Result<bool, String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    // Run off the UI thread so the window never stalls
    tauri::async_runtime::spawn_blocking(move || set_app_running(&base, &exe, enable))
        .await
        .map_err(|e| e.to_string())?
}

fn set_app_running(base: &Path, exe: &str, enable: bool) -> Result<bool, String> {
    let lower = exe.to_lowercase();
    let bit = mascot_bit(&lower);
    if !enable {
        win::stop_apps_batch(&[exe])?;
        if bit != 0 {
            win::sync_table_atomic(Some((bit, false)));
        }
        return Ok(false);
    }

    let running = win::list_running_exes();
    if bit != 0 {
        win::sync_table_atomic(Some((bit, true)));
    }
    if lower.starts_with("konclock") {
        let others: Vec<&str> = ALL_CLOCK_EXES
            .iter()
            .copied()
            .filter(|c| !c.eq_ignore_ascii_case(exe) && running.contains(&c.to_lowercase()))
            .collect();
        if !others.is_empty() {
            win::stop_apps_batch(&others)?;
        }
    }
    if !running.contains(&lower) {
        if let Err(e) = win::launch_app(base, exe, true) {
            if bit != 0 {
                win::sync_table_atomic(Some((bit, false)));
            }
            return Err(e);
        }
    }
    Ok(true)
}

#[derive(Serialize)]
struct LaunchReport {
    started: Vec<String>,
    failed: Vec<StepError>,
}

fn spawn_all_mascots(base: &Path) -> LaunchReport {
    let running = win::list_running_exes();
    let to_start = [
        "MascotYui.exe",
        "MascotMio.exe",
        "MascotRitsu.exe",
        "MascotTsumugi.exe",
        "MascotAzusa.exe",
        "MascotTable.exe",
    ]
    .into_iter()
    .filter(|exe| !running.contains(&exe.to_lowercase()));

    // Immediately clear all 5 seats on any already-open Tea Table at t=0ms (single atomic packet!)
    win::sync_table_atomic(Some((0b1_1111, true)));

    // 25ms stagger (> 15.625ms Windows GetTickCount quantum) gives all 5 mascots distinct RNG seeds
    // so they walk independently while spawning all 5 in just ~0.10s total!
    let mut report = LaunchReport { started: Vec::new(), failed: Vec::new() };
    let mut member_pids = Vec::new();
    for exe in to_start {
        let is_member = exe != "MascotTable.exe";
        if is_member && !member_pids.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        match win::launch_app(base, exe, false) {
            Ok(pid) => {
                if is_member {
                    member_pids.push(pid);
                }
                report.started.push(exe.to_string());
            }
            Err(error) => report.failed.push(StepError { step: exe.to_string(), error }),
        }
    }
    win::activate_mascots_parallel(member_pids);
    // Seats follow the processes that really run, so a member that failed to start stays at the table
    win::sync_table_atomic(None);
    report
}

#[tauri::command]
async fn launch_all_mascots(state: State<'_, AppState>) -> Result<LaunchReport, String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    tauri::async_runtime::spawn_blocking(move || spawn_all_mascots(&base))
        .await
        .map_err(|e| e.to_string())
}

const ALL_KON_EXES: [&str; 15] = [
    "MascotYui.exe",
    "MascotMio.exe",
    "MascotRitsu.exe",
    "MascotTsumugi.exe",
    "MascotAzusa.exe",
    "MascotTable.exe",
    "KonClock.exe",
    "KonClock2.exe",
    "KonClock3.exe",
    "KonClock4.exe",
    "KonClock5.exe",
    "KonClock6.exe",
    "KonClock7.exe",
    "KonDaily.exe",
    "KonMonthly.exe",
];

#[tauri::command]
fn stop_all_apps() -> Result<u32, String> {
    let running = win::list_running_exes();
    let count = ALL_KON_EXES
        .iter()
        .filter(|t| running.contains(&t.to_lowercase()))
        .count() as u32;
    std::thread::spawn(move || {
        let _ = win::stop_apps_batch(&ALL_KON_EXES);
    });
    Ok(count)
}

#[tauri::command]
fn get_icon_data_url(state: State<'_, AppState>, file: String) -> Result<String, String> {
    if file.contains('\\') || file.contains('/') || file.contains("..") {
        return Err("Invalid filename".into());
    }
    let path = PathBuf::from(&state.config.lock().unwrap().data_dir)
        .join("icon")
        .join(&file);
    let bytes = fs::read(&path).map_err(|e| format!("Read {file} failed: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/x-icon;base64,{b64}"))
}

#[tauri::command]
fn get_cursor_data_url(state: State<'_, AppState>, file: String) -> Result<String, String> {
    if file.contains('\\') || file.contains('/') || file.contains("..") {
        return Err("Invalid filename".into());
    }
    let path = PathBuf::from(&state.config.lock().unwrap().data_dir)
        .join("cursor")
        .join(&file);
    let bytes = fs::read(&path).map_err(|e| format!("Read {file} failed: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/x-icon;base64,{b64}"))
}

#[tauri::command]
fn get_wallpaper_preview(
    state: State<'_, AppState>,
    id: String,
    resolution: Option<String>,
) -> Result<String, String> {
    if id.len() != 2 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("Invalid wallpaper id".into());
    }
    let res = match resolution.as_deref() {
        Some("1920") => "1920",
        Some("1280") => "1280",
        Some("1024") => "1024",
        _ => "800",
    };
    let cache_bmp = cache_dir_path().join(format!("wp{id}_{res}.bmp"));
    let bmp_bytes = if cache_bmp.exists() {
        fs::read(&cache_bmp).map_err(|e| e.to_string())?
    } else {
        let idx_path = PathBuf::from(&state.config.lock().unwrap().data_dir).join("KonMenu.idx");
        let raw = idx::read_entry(&idx_path, &format!("wp{id}_{res}.el"))?;
        let bmp = idx::decode_el01_to_bmp(&raw)?;
        let _ = fs::write(&cache_bmp, &bmp);
        bmp
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bmp_bytes);
    Ok(format!("data:image/bmp;base64,{b64}"))
}

#[tauri::command]
fn apply_wallpaper(
    state: State<'_, AppState>,
    id: String,
    resolution: String,
    style: String,
) -> Result<(), String> {
    if id.len() != 2 || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err("Invalid wallpaper id".into());
    }
    let res = match resolution.as_str() {
        "800" | "1024" | "1280" | "1920" => resolution.as_str(),
        _ => "1920",
    };
    let idx_path = PathBuf::from(&state.config.lock().unwrap().data_dir).join("KonMenu.idx");
    let raw = idx::read_entry(&idx_path, &format!("wp{id}_{res}.el"))?;
    let bmp = idx::decode_el01_to_bmp(&raw)?;
    let out_bmp = cache_dir_path().join(format!("active_wp{id}_{res}.bmp"));
    fs::write(&out_bmp, &bmp).map_err(|e| e.to_string())?;
    win::set_wallpaper(&out_bmp, &style)
}

#[tauri::command]
fn reset_wallpaper() -> Result<String, String> {
    win::reset_wallpaper()
}

#[tauri::command]
fn apply_cursor_set(state: State<'_, AppState>, set_id: String) -> Result<(), String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    win::apply_cursor_set(&base, &set_id)?;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_cursor_set = Some(set_id);
    let _ = save_config_to_disk(&cfg);
    Ok(())
}

#[tauri::command]
fn reset_cursors(state: State<'_, AppState>) -> Result<String, String> {
    let res = win::reset_cursors()?;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_cursor_set = None;
    let _ = save_config_to_disk(&cfg);
    Ok(res)
}

#[tauri::command]
async fn apply_system_icon(
    state: State<'_, AppState>,
    target: String,
    file: String,
) -> Result<(), String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    let t_clone = target.clone();
    let f_clone = file.clone();
    tauri::async_runtime::spawn_blocking(move || app_icons::apply_system_icon(&base, &t_clone, &f_clone))
        .await
        .map_err(|e| e.to_string())??;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_icons.insert(target, file);
    let _ = save_config_to_disk(&cfg);
    Ok(())
}

/// If the elevated part failed (e.g. UAC refused), the Folder icon is still K-ON! and must stay recorded.
fn forget_reset_icons(cfg: &mut AppConfig, all_reset: bool) {
    cfg.applied_icons.retain(|target, _| !all_reset && target == "folder");
}

#[tauri::command]
async fn reset_system_icons(state: State<'_, AppState>) -> Result<(), String> {
    let res = tauri::async_runtime::spawn_blocking(app_icons::reset_system_icons)
        .await
        .map_err(|e| e.to_string())?;
    let mut cfg = state.config.lock().unwrap();
    forget_reset_icons(&mut cfg, res.is_ok());
    let _ = save_config_to_disk(&cfg);
    res
}

#[tauri::command]
async fn reset_system_icon(state: State<'_, AppState>, target: String) -> Result<(), String> {
    let t = target.clone();
    tauri::async_runtime::spawn_blocking(move || app_icons::reset_system_icon(&t))
        .await
        .map_err(|e| e.to_string())??;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_icons.remove(&target);
    save_config_to_disk(&cfg)
}

#[tauri::command]
async fn list_installed_apps(state: State<'_, AppState>) -> Result<Vec<app_icons::InstalledAppItem>, String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    tauri::async_runtime::spawn_blocking(move || app_icons::list_installed_apps(&base))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_app_icon(
    state: State<'_, AppState>,
    shortcuts: Vec<String>,
    file: String,
) -> Result<usize, String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    tauri::async_runtime::spawn_blocking(move || app_icons::apply_app_icon(&base, &shortcuts, &file))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn reset_app_icon(shortcuts: Vec<String>) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || app_icons::reset_app_icon(&shortcuts))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn reset_all_app_icons() -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(app_icons::reset_all_app_icons)
        .await
        .map_err(|e| e.to_string())?
}

/// Uses the K-ON! folder the user picked and re-points everything already applied at it.
#[tauri::command]
async fn choose_data_dir(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let dir = resolve_data_dir(Path::new(&path))?;
    let cfg = {
        let mut guard = state.config.lock().unwrap();
        let next = AppConfig { data_dir: dir.to_string_lossy().to_string(), ..guard.clone() };
        save_config_to_disk(&next)?;
        *guard = next.clone();
        next
    };
    notify::set_voices(Path::new(&cfg.data_dir), &cfg.app_voices);
    let pending = tauri::async_runtime::spawn_blocking(move || reapply_saved_paths(&cfg))
        .await
        .map_err(|e| e.to_string())?;
    *state.pending_folder_icon.lock().unwrap() = pending;
    Ok(())
}

#[tauri::command]
fn get_autostart() -> bool {
    autostart::is_on()
}

#[tauri::command]
fn set_autostart(on: bool) -> Result<(), String> {
    autostart::set(on)
}

#[tauri::command]
fn open_resource_page() -> Result<(), String> {
    win::open_web_page(RESOURCE_PAGE)
}

/// Asks which folder to use; `None` = cancelled.
#[tauri::command]
async fn pick_folder(window: tauri::WebviewWindow, title: String) -> Result<Option<String>, String> {
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    tauri::async_runtime::spawn_blocking(move || folder_icons::pick_folder(owner, &title))
        .await
        .map_err(|e| e.to_string())?
}

/// The folder's own icon, set by KonMenu or by anything else; `None` = it follows the general icon.
#[tauri::command]
fn get_folder_icon(path: String) -> Option<String> {
    folder_icons::current_icon(Path::new(&path))
}

#[tauri::command]
fn list_folder_icons() -> Result<Vec<folder_icons::FolderIconItem>, String> {
    folder_icons::list()
}

#[tauri::command]
async fn apply_folder_icon(state: State<'_, AppState>, path: String, file: String) -> Result<(), String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    tauri::async_runtime::spawn_blocking(move || folder_icons::apply(&base, &path, &file))
        .await
        .map_err(|e| e.to_string())?
}

/// `path = None` resets every chosen folder.
#[tauri::command]
async fn reset_folder_icon(path: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || folder_icons::reset(path.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn play_voice(state: State<'_, AppState>, file: String) -> Result<(), String> {
    if file.contains('\\') || file.contains('/') || file.contains("..") {
        return Err("Invalid filename".into());
    }
    let path = PathBuf::from(&state.config.lock().unwrap().data_dir)
        .join("voice")
        .join(&file);
    win::play_wav_file(&path)
}

#[tauri::command]
fn assign_system_voice(
    state: State<'_, AppState>,
    event_id: String,
    file: String,
) -> Result<(), String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    win::assign_system_voice(&base, &event_id, &file)?;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_voices.insert(event_id, file);
    let _ = save_config_to_disk(&cfg);
    Ok(())
}

/// Restores one Windows sound event; the other K-ON! voices stay as they are.
#[tauri::command]
fn reset_system_voice(state: State<'_, AppState>, event_id: String) -> Result<(), String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    win::reset_system_voices(&base, Some(&event_id))?;
    let mut cfg = state.config.lock().unwrap();
    cfg.applied_voices.remove(&event_id);
    save_config_to_disk(&cfg)
}

#[tauri::command]
async fn list_notify_apps(state: State<'_, AppState>) -> Result<Vec<notify::NotifyAppItem>, String> {
    let voices = state.config.lock().unwrap().app_voices.clone();
    tauri::async_runtime::spawn_blocking(move || notify::list_apps(&voices))
        .await
        .map_err(|e| e.to_string())?
}

/// Chooses a K-ON! voice for one app's notifications; `file = None` resets that app.
#[tauri::command]
async fn set_app_voice(state: State<'_, AppState>, app_id: String, file: Option<String>) -> Result<(), String> {
    if app_id.trim().is_empty() {
        return Err("Invalid app id".into());
    }
    if let Some(f) = &file {
        if f.contains('\\') || f.contains('/') || f.contains("..") {
            return Err("Invalid wav filename".into());
        }
        let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
        if !base.join("voice").join(f).exists() {
            return Err(format!("Voice file not found: {f}"));
        }
    }
    let (id, enable) = (app_id.clone(), file.is_some());
    tauri::async_runtime::spawn_blocking(move || {
        if enable {
            notify::ensure_access()?;
            notify::mute_app(&id)
        } else {
            notify::unmute_app(&id)
        }
    })
    .await
    .map_err(|e| e.to_string())??;

    let mut cfg = state.config.lock().unwrap();
    match file {
        Some(f) => cfg.app_voices.insert(app_id, f),
        None => cfg.app_voices.remove(&app_id),
    };
    notify::set_voices(Path::new(&cfg.data_dir), &cfg.app_voices);
    save_config_to_disk(&cfg)
}

/// Restores everything KonMenu changed and returns the steps that failed (empty = all restored).
#[tauri::command]
async fn reset_all_windows_defaults(state: State<'_, AppState>) -> Result<Vec<StepError>, String> {
    let base = PathBuf::from(&state.config.lock().unwrap().data_dir);
    let failed = tauri::async_runtime::spawn_blocking(move || {
        let mut failed: Vec<StepError> = Vec::new();
        let mut check = |step: &str, res: Result<(), String>| {
            if let Err(error) = res {
                failed.push(StepError { step: step.to_string(), error });
            }
        };
        // Cursor and wallpaper are skipped when the user already replaced the K-ON! ones themselves
        if win::is_kon_cursor_active() {
            check("cursors", win::reset_cursors().map(|_| ()));
        }
        check("voices", win::reset_system_voices(&base, None));
        check("app_voices", notify::unmute_all());
        if win::is_kon_wallpaper_active() {
            check("wallpaper", win::reset_wallpaper().map(|_| ()));
        }
        check("app_icons", app_icons::reset_all_app_icons().map(|_| ()));
        check("folder_icons", folder_icons::reset(None));
        check("icons", app_icons::reset_system_icons());
        failed
    })
    .await
    .map_err(|e| e.to_string())?;

    let ok = |step: &str| !failed.iter().any(|f| f.step == step);
    let mut cfg = state.config.lock().unwrap();
    if ok("cursors") {
        cfg.applied_cursor_set = None;
    }
    if ok("voices") {
        cfg.applied_voices.clear();
    }
    if ok("app_voices") {
        cfg.app_voices.clear();
        notify::set_voices(Path::new(&cfg.data_dir), &cfg.app_voices);
    }
    forget_reset_icons(&mut cfg, ok("icons"));
    save_config_to_disk(&cfg)?;
    Ok(failed)
}

#[tauri::command]
fn play_ui_se(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let cfg = state.config.lock().unwrap().clone();
    if !cfg.ui_sound {
        return Ok(());
    }
    let se_name = match name.as_str() {
        "click" => "se_click.wav",
        "back" => "se_back.wav",
        "page" => "se_page.wav",
        _ => return Ok(()),
    };
    let cache_wav = cache_dir_path().join(se_name);
    if !cache_wav.exists() {
        let idx_path = PathBuf::from(&cfg.data_dir).join("KonMenu.idx");
        if let Ok(raw) = idx::read_entry(&idx_path, se_name) {
            let _ = fs::write(&cache_wav, raw);
        }
    }
    if cache_wav.exists() {
        let _ = win::play_wav_file(&cache_wav);
    }
    Ok(())
}

/// Voice of an event that KonMenu plays itself, because Windows 11 no longer does.
fn event_voice(cfg: &AppConfig, event_id: &str) -> Option<PathBuf> {
    let file = cfg.applied_voices.get(event_id)?;
    Some(Path::new(&cfg.data_dir).join("voice").join(file))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (initial, pending_folder_icon) = load_config();
    win::set_table_member_anim(initial.table_member_anim);
    let start_in_tray = std::env::args().any(|a| a == "--tray");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .manage(AppState {
            config: Mutex::new(initial),
            pending_folder_icon: Mutex::new(pending_folder_icon),
        })
        .setup(move |app| {
            // Runs only in the first instance: mute chosen apps again (undone on exit) and watch for them
            {
                let state = app.state::<AppState>();
                let cfg = state.config.lock().unwrap();
                for id in cfg.app_voices.keys() {
                    let _ = notify::mute_app(id);
                }
                notify::set_voices(Path::new(&cfg.data_dir), &cfg.app_voices);
            }
            autostart::repair();
            notify::start_watcher();
            let handle = app.handle().clone();
            shutdown::start(move || {
                let state = handle.state::<AppState>();
                let cfg = state.config.lock().ok()?;
                event_voice(&cfg, "SystemExit")
            });
            // Only the Startup shortcut passes --tray, so opening KonMenu by hand stays silent
            if start_in_tray {
                let voice = event_voice(&app.state::<AppState>().config.lock().unwrap(), "WindowsLogon");
                if let Some(wav) = voice {
                    let _ = win::play_wav_file(&wav);
                }
            }

            let [show, launch_all, stop_all, quit] =
                tray_labels(&app.state::<AppState>().config.lock().unwrap().lang);
            let show_i = MenuItem::with_id(app, "show", show, true, None::<&str>)?;
            let launch_i = MenuItem::with_id(app, "launch_all", launch_all, true, None::<&str>)?;
            let stop_i = MenuItem::with_id(app, "stop_all", stop_all, true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &launch_i, &stop_i, &quit_i])?;
            app.manage(TrayMenu { show: show_i, launch_all: launch_i, stop_all: stop_i, quit: quit_i });

            let tray_icon = Image::from_bytes(include_bytes!("../icons/icon.png"))?;
            TrayIconBuilder::new()
                .icon(tray_icon)
                .tooltip("KonMenu — K-ON! Desktop Accessory")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "launch_all" => {
                        let base = PathBuf::from(&app.state::<AppState>().config.lock().unwrap().data_dir);
                        std::thread::spawn(move || spawn_all_mascots(&base));
                    }
                    "stop_all" => {
                        let _ = stop_all_apps();
                    }
                    "quit" => {
                        // Synchronously stop all K-ON! apps before exiting KonMenu
                        let _ = win::stop_apps_batch(&ALL_KON_EXES);
                        // Without KonMenu nothing plays the voices, so give apps their Windows sound back
                        let _ = notify::unmute_all();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            if start_in_tray {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            take_pending_folder_icon,
            reset_restarts_explorer,
            scan_assets,
            get_running_exes,
            toggle_app,
            launch_all_mascots,
            stop_all_apps,
            get_icon_data_url,
            get_cursor_data_url,
            get_wallpaper_preview,
            apply_wallpaper,
            reset_wallpaper,
            apply_cursor_set,
            reset_cursors,
            apply_system_icon,
            reset_system_icons,
            reset_system_icon,
            list_installed_apps,
            apply_app_icon,
            reset_app_icon,
            reset_all_app_icons,
            pick_folder,
            choose_data_dir,
            open_resource_page,
            get_autostart,
            set_autostart,
            get_folder_icon,
            list_folder_icons,
            apply_folder_icon,
            reset_folder_icon,
            play_voice,
            assign_system_voice,
            reset_system_voice,
            list_notify_apps,
            set_app_voice,
            reset_all_windows_defaults,
            play_ui_se,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KonMenu Launcher");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(cursor: Option<&str>, icons: &[(&str, &str)]) -> AppConfig {
        AppConfig {
            applied_cursor_set: cursor.map(Into::into),
            applied_icons: icons.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn event_voice_follows_the_chosen_file() {
        let mut c = AppConfig { data_dir: r"X:\data".into(), ..Default::default() };
        assert_eq!(event_voice(&c, "WindowsLogon"), None);
        c.applied_voices.insert("WindowsLogon".into(), "yui-01.wav".into());
        assert_eq!(event_voice(&c, "WindowsLogon"), Some(PathBuf::from(r"X:\data\voice\yui-01.wav")));
        assert_eq!(event_voice(&c, "SystemExit"), None);
    }

    #[test]
    fn saving_settings_never_brings_back_old_selections() {
        let current = cfg(Some("03"), &[]);
        let mut from_ui = cfg(Some("00"), &[("computer", "i01.ico")]); // copy loaded at app start
        from_ui.theme = "blue".into();
        let merged = merge_config(&current, from_ui);
        assert_eq!(merged.theme, "blue");
        assert_eq!(merged.applied_cursor_set.as_deref(), Some("03"));
        assert!(merged.applied_icons.is_empty());
    }

    #[test]
    fn refused_uac_keeps_only_the_folder_icon_recorded() {
        let mut c = cfg(None, &[("folder", "i01.ico"), ("computer", "i02.ico")]);
        forget_reset_icons(&mut c, false);
        assert_eq!(c.applied_icons.keys().collect::<Vec<_>>(), ["folder"]);
        forget_reset_icons(&mut c, true);
        assert!(c.applied_icons.is_empty());
    }

    #[test]
    fn picked_folder_is_resolved_or_explained() {
        let root = std::env::temp_dir().join(format!("kon_pick_{}", std::process::id()));
        let data = root.join("Tải về").join("data").join("data");
        fs::create_dir_all(data.join("app")).unwrap();
        assert_eq!(resolve_data_dir(&data), Err("missing:app, cursor, icon, voice, KonMenu.idx".into()));
        for file in ["app/MascotYui.exe", "cursor/01.cur", "icon/i01.ICO", "voice/yui-01.wav", "KonMenu.idx"] {
            fs::create_dir_all(data.join(file).parent().unwrap()).unwrap();
            fs::write(data.join(file), b"").unwrap();
        }
        for picked in [data.clone(), data.join("app"), root.join("Tải về").join("data"), root.join("Tải về")] {
            assert_eq!(resolve_data_dir(&picked), Ok(data.clone()), "{picked:?}");
        }
        fs::remove_file(data.join("voice/yui-01.wav")).unwrap();
        assert_eq!(resolve_data_dir(&data), Err("missing:voice".into()));
        fs::remove_dir_all(data.join("app")).unwrap();
        assert_eq!(resolve_data_dir(&data), Err("missing:app, voice".into()));

        let other = root.join("x").join("y");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(resolve_data_dir(&other), Err("not_found".into()));
        assert_eq!(resolve_data_dir(&other.join("gone")), Err("not_found".into()));
        fs::write(other.join("KonMenu-data.zip"), b"").unwrap();
        assert_eq!(resolve_data_dir(&other), Err("zip".into()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn data_folder_is_found_above_the_build_output() {
        let root = std::env::temp_dir().join(format!("kon_detect_{}", std::process::id()));
        let exe_dir = root.join("src-tauri").join("target").join("release");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(root.join("data").join("app")).unwrap();
        assert_eq!(find_data_dir(&exe_dir), None, "a data folder without KonMenu.idx is not K-ON!");
        fs::write(root.join("data").join("KonMenu.idx"), b"").unwrap();
        assert_eq!(find_data_dir(&exe_dir), Some(root.join("data")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_exe_is_reported_instead_of_claiming_success() {
        let base = std::env::temp_dir().join("konmenu_no_such_folder");
        assert!(set_app_running(&base, "KonDailyMissing.exe", true).is_err());
    }
}
