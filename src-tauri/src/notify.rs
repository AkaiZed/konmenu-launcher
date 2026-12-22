//! Per-app notification voices.
//!
//! Windows has no "sound per app" setting, so KonMenu polls the notification list (only app IDs and
//! notification numbers are read, never the text), mutes the sound Windows itself plays for the
//! chosen apps, and plays the chosen K-ON! voice instead. Sounds an app plays on its own (Discord,
//! Zalo) can only be turned off inside that app.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use windows::core::PWSTR;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetIDListFromObject,
    SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::NotificationKinds;
use winreg::enums::*;
use winreg::RegKey;

use crate::{app_icons, win};

const SETTINGS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const POLL: Duration = Duration::from_millis(500);

// --- Muting the sound Windows plays for an app (`SoundFile` = "" means "no sound") ---

type SoundBackup = BTreeMap<String, Option<String>>;

fn load_backup(path: &Path) -> SoundBackup {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_backup(path: &Path, backup: &SoundBackup) -> Result<(), String> {
    let json = serde_json::to_string_pretty(backup).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

fn mute_in(settings: &RegKey, backup_path: &Path, app_id: &str) -> Result<(), String> {
    let (key, _) = settings.create_subkey(app_id).map_err(|e| e.to_string())?;
    let mut backup = load_backup(backup_path);
    if !backup.contains_key(app_id) {
        backup.insert(app_id.to_string(), key.get_value("SoundFile").ok());
        save_backup(backup_path, &backup)?;
    }
    key.set_value("SoundFile", &"").map_err(|e| e.to_string())
}

fn unmute_in(settings: &RegKey, backup_path: &Path, app_id: &str) -> Result<(), String> {
    let mut backup = load_backup(backup_path);
    let Some(original) = backup.get(app_id).cloned() else {
        return Ok(());
    };
    if let Ok(key) = settings.open_subkey_with_flags(app_id, KEY_READ | KEY_WRITE) {
        // A non-empty value means the user picked something else in Windows Settings meanwhile
        if key.get_value::<String, _>("SoundFile").is_ok_and(|v| v.is_empty()) {
            match original {
                Some(v) => key.set_value("SoundFile", &v),
                None => key.delete_value("SoundFile"),
            }
            .map_err(|e| e.to_string())?;
        }
    }
    backup.remove(app_id);
    save_backup(backup_path, &backup)
}

fn settings_key() -> Result<RegKey, String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(SETTINGS_KEY)
        .map(|(k, _)| k)
        .map_err(|e| e.to_string())
}

fn backup_path() -> PathBuf {
    win::launcher_dir().join("app_sound_backup.json")
}

pub fn mute_app(app_id: &str) -> Result<(), String> {
    mute_in(&settings_key()?, &backup_path(), app_id)
}

pub fn unmute_app(app_id: &str) -> Result<(), String> {
    unmute_in(&settings_key()?, &backup_path(), app_id)
}

/// Gives every muted app its Windows sound back (on exit, KonMenu is no longer there to play voices).
pub fn unmute_all() -> Result<(), String> {
    let settings = settings_key()?;
    let path = backup_path();
    let errors: Vec<String> = load_backup(&path)
        .keys()
        .filter_map(|id| unmute_in(&settings, &path, id).err().map(|e| format!("{id}: {e}")))
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

// --- Watching for new notifications ---

fn listener() -> Result<UserNotificationListener, String> {
    UserNotificationListener::Current().map_err(|e| e.message())
}

/// Asks Windows for permission to see notifications.
pub fn ensure_access() -> Result<(), String> {
    let l = listener()?;
    let allowed = UserNotificationListenerAccessStatus::Allowed;
    if l.GetAccessStatus().is_ok_and(|s| s == allowed) {
        return Ok(());
    }
    let status = l
        .RequestAccessAsync()
        .and_then(|op| op.join())
        .map_err(|e| e.message())?;
    if status == allowed {
        Ok(())
    } else {
        Err("Windows chưa cho KonMenu xem thông báo. Mở Cài đặt Windows > Quyền riêng tư và bảo mật > Thông báo, bật quyền rồi thử lại.".into())
    }
}

type NotificationKey = (u32, i64);

fn current_notifications() -> Result<Vec<(NotificationKey, String)>, String> {
    let list = listener()?
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
        .map_err(|e| e.message())?;
    Ok(list
        .into_iter()
        .filter_map(|n| {
            let app = n.AppInfo().ok()?.AppUserModelId().ok()?.to_string();
            Some(((n.Id().ok()?, n.CreationTime().ok()?.UniversalTime), app))
        })
        .collect())
}

/// Remembers notifications already handled; the first look only records what is there.
#[derive(Default)]
struct Seen(Option<HashSet<NotificationKey>>);

impl Seen {
    fn new_apps(&mut self, current: Vec<(NotificationKey, String)>) -> Vec<String> {
        let keys: HashSet<NotificationKey> = current.iter().map(|(k, _)| *k).collect();
        let fresh = match &self.0 {
            None => Vec::new(),
            Some(old) => current.into_iter().filter(|(k, _)| !old.contains(k)).map(|(_, a)| a).collect(),
        };
        self.0 = Some(keys);
        fresh
    }
}

/// app ID -> wav to play. Shared with the watcher thread.
static VOICES: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

pub fn set_voices(base_dir: &Path, app_voices: &HashMap<String, String>) {
    let map = app_voices
        .iter()
        .map(|(id, file)| (id.clone(), base_dir.join("voice").join(file)))
        .collect();
    *VOICES.lock().unwrap() = Some(map);
}

pub fn start_watcher() {
    std::thread::spawn(|| {
        let mut seen = Seen::default();
        loop {
            std::thread::sleep(POLL);
            let voices = VOICES.lock().unwrap().clone().unwrap_or_default();
            if voices.is_empty() {
                seen = Seen::default(); // nothing to do; start fresh when an app is chosen
                continue;
            }
            let Ok(current) = current_notifications() else { continue };
            let wav = seen.new_apps(current).iter().rev().find_map(|app| voices.get(app).cloned());
            if let Some(wav) = wav {
                let _ = win::play_wav_file(&wav);
            }
        }
    });
}

// --- Listing apps for the picker ---

#[derive(Clone, Serialize)]
pub struct NotifyAppItem {
    pub id: String,
    pub name: String,
    pub icon_data_url: Option<String>,
    /// Windows has shown a notification from this app, so KonMenu can detect it
    pub seen: bool,
    pub voice: Option<String>,
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe {
        let p: PWSTR = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn item_icon(item: &IShellItem) -> Option<String> {
    unsafe {
        let pidl = SHGetIDListFromObject(item).ok()?;
        let icon = app_icons::pidl_icon_png_data_url(pidl as *const _);
        CoTaskMemFree(Some(pidl as *const _));
        icon
    }
}

/// Start Menu apps as (app ID, name, shell item).
fn start_menu_apps() -> Result<Vec<(String, String, IShellItem)>, String> {
    let read = || -> windows::core::Result<Vec<(String, String, IShellItem)>> {
        let mut out = Vec::new();
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let items: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
            loop {
                let mut next = [None];
                if items.Next(&mut next, None).is_err() {
                    break;
                }
                let [Some(item)] = next else { break };
                if let (Some(id), Some(name)) =
                    (display_name(&item, SIGDN_PARENTRELATIVEPARSING), display_name(&item, SIGDN_NORMALDISPLAY))
                {
                    out.push((id, name, item));
                }
            }
        }
        Ok(out)
    };
    read().map_err(|e| e.message())
}

pub fn list_apps(app_voices: &HashMap<String, String>) -> Result<Vec<NotifyAppItem>, String> {
    app_icons::ensure_com();
    let mut seen: HashSet<String> = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(SETTINGS_KEY)
        .map(|k| k.enum_keys().flatten().map(|n| n.to_lowercase()).collect())
        .unwrap_or_default();
    // KonMenu itself creates a settings key when it mutes an app, which is no proof of a notification
    for id in app_voices.keys() {
        seen.remove(&id.to_lowercase());
    }
    seen.extend(current_notifications().unwrap_or_default().into_iter().map(|(_, id)| id.to_lowercase()));

    let mut apps: Vec<NotifyAppItem> = Vec::new();
    for (id, name, item) in start_menu_apps()? {
        let voice = app_voices.get(&id).cloned();
        let was_seen = seen.contains(&id.to_lowercase());
        let chat_app = own_sound_app(&id);
        if (voice.is_none() && !was_seen && !chat_app) || apps.iter().any(|a| a.id == id) {
            continue;
        }
        apps.push(NotifyAppItem { icon_data_url: item_icon(&item), id, name, seen: was_seen, voice });
    }
    // Keep a chosen app visible even after it was uninstalled, so it can still be reset
    for (id, file) in app_voices {
        if !apps.iter().any(|a| &a.id == id) {
            apps.push(NotifyAppItem {
                id: id.clone(),
                name: id.clone(),
                icon_data_url: None,
                seen: false,
                voice: Some(file.clone()),
            });
        }
    }
    apps.sort_by_key(|a| (a.voice.is_none(), !own_sound_app(&a.id), a.name.to_lowercase()));
    Ok(apps)
}

/// Chat apps that play their own sound; always listed so the user can find them.
fn own_sound_app(id: &str) -> bool {
    let id = id.to_lowercase();
    id.contains("discord") || id.contains("zalo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_notifications_after_the_first_look_are_new() {
        let n = |id: u32, app: &str| ((id, id as i64), app.to_string());
        let mut seen = Seen::default();
        assert!(seen.new_apps(vec![n(1, "discord")]).is_empty());
        assert_eq!(seen.new_apps(vec![n(1, "discord"), n(2, "steam")]), ["steam"]);
        assert!(seen.new_apps(vec![n(2, "steam")]).is_empty());
        // Windows may reuse a number later; the creation time tells them apart
        assert_eq!(seen.new_apps(vec![((2, 99), "steam".into())]), ["steam"]);
    }

    #[test]
    fn muting_an_app_is_undone_exactly() {
        let tag = format!("notify_{}", std::process::id());
        let reg_path = format!(r"Software\KonMenuLauncherTest_{tag}");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (root, _) = hkcu.create_subkey(&reg_path).unwrap();
        let bak = std::env::temp_dir().join(format!("konmenu_test_{tag}.json"));
        let sound = |id: &str| root.open_subkey(id).unwrap().get_value::<String, _>("SoundFile").ok();
        root.create_subkey("custom").unwrap().0.set_value("SoundFile", &"mine.wav").unwrap();

        for id in ["custom", "plain", "changed"] {
            mute_in(&root, &bak, id).unwrap();
            mute_in(&root, &bak, id).unwrap(); // choosing another voice must not overwrite the backup
            assert_eq!(sound(id).as_deref(), Some(""));
        }
        root.create_subkey("changed").unwrap().0.set_value("SoundFile", &"new.wav").unwrap();
        for id in ["custom", "plain", "changed"] {
            unmute_in(&root, &bak, id).unwrap();
        }
        assert_eq!(sound("custom").as_deref(), Some("mine.wav"));
        assert_eq!(sound("plain"), None);
        assert_eq!(sound("changed").as_deref(), Some("new.wav"));
        assert!(load_backup(&bak).is_empty());

        let _ = hkcu.delete_subkey_all(&reg_path);
        let _ = std::fs::remove_file(&bak);
    }

    /// Shows one real, silent notification (as Windows PowerShell) and checks that it is detected.
    /// Prints app names only. Run on request: `cargo test real_notification -- --ignored --nocapture`
    #[test]
    #[ignore = "hiện một thông báo thật trên màn hình"]
    fn real_notification_is_detected() {
        use windows::core::HSTRING;
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

        const APP: &str =
            r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
        ensure_access().expect("notification access");
        let mut seen = Seen::default();
        seen.new_apps(current_notifications().expect("read notifications"));

        let xml = XmlDocument::new().unwrap();
        xml.LoadXml(&HSTRING::from(
            "<toast><visual><binding template=\"ToastGeneric\"><text>KonMenu: thông báo thử</text></binding></visual><audio silent=\"true\"/></toast>",
        ))
        .unwrap();
        let toast = ToastNotification::CreateToastNotification(&xml).unwrap();
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))
            .unwrap()
            .Show(&toast)
            .unwrap();

        let start = std::time::Instant::now();
        let mut found = Vec::new();
        while found.is_empty() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
            found = seen.new_apps(current_notifications().unwrap());
        }
        println!("detected {found:?} after {:?}", start.elapsed());
        let apps = list_apps(&HashMap::new()).expect("list apps");
        for a in &apps {
            println!("  {} | {} | seen={} icon={}", a.name, a.id, a.seen, a.icon_data_url.is_some());
        }
        assert!(found.iter().any(|a| a == APP), "toast not detected");
        assert!(!apps.is_empty());
    }
}
