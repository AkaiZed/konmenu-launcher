export type TabId =
  | "mascots"
  | "clocks"
  | "calendar"
  | "wallpapers"
  | "cursors"
  | "icons"
  | "voices"
  | "settings";

export type ThemeId = "red" | "blue" | "gold" | "pink" | "purple" | "mint";

export interface AppConfig {
  data_dir: string;
  theme: ThemeId;
  lang: "vi" | "en";
  ui_sound: boolean;
  table_member_anim: boolean;
  applied_cursor_set?: string | null;
  applied_icons?: Record<string, string>;
  applied_voices?: Record<string, string>;
  app_voices?: Record<string, string>;
}

export interface AssetList {
  data_dir: string;
  valid: boolean;
  /** The folder in use before is gone or incomplete (false on a first run) */
  data_dir_lost: boolean;
  has_idx: boolean;
  running_exes: string[];
  mascots: string[];
  clocks: string[];
  calendars: string[];
  cursor_sets: string[];
  icons: string[];
  voices: string[];
  wallpapers: string[];
  holidays: string;
}

export interface MascotMeta {
  id: string;
  name: string;
  exe: string;
  iconFile: string;
  roleVi: string;
  roleEn: string;
  color: string;
  bg: string;
}

export const MASCOT_META: MascotMeta[] = [
  {
    id: "yui",
    name: "Yui",
    exe: "MascotYui.exe",
    iconFile: "i07.ico",
    roleVi: "Guitar chính",
    roleEn: "Lead Guitarist",
    color: "#ef4444",
    bg: "#fee2e2",
  },
  {
    id: "mio",
    name: "Mio",
    exe: "MascotMio.exe",
    iconFile: "i04.ico",
    roleVi: "Bass & Vocal",
    roleEn: "Bassist & Vocal",
    color: "#3b82f6",
    bg: "#dbeafe",
  },
  {
    id: "ritsu",
    name: "Ritsu",
    exe: "MascotRitsu.exe",
    iconFile: "i10.ico",
    roleVi: "Trống / Trưởng CLB",
    roleEn: "Drummer / Leader",
    color: "#eab308",
    bg: "#fef9c3",
  },
  {
    id: "tsumugi",
    name: "Tsumugi",
    exe: "MascotTsumugi.exe",
    iconFile: "i01.ico",
    roleVi: "Keyboard",
    roleEn: "Keyboardist",
    color: "#ec6b94",
    bg: "#fce7f3",
  },
  {
    id: "azusa",
    name: "Azusa",
    exe: "MascotAzusa.exe",
    iconFile: "i13.ico",
    roleVi: "Guitar nhịp",
    roleEn: "Rhythm Guitarist",
    color: "#8b5cf6",
    bg: "#ede9fe",
  },
  {
    id: "table",
    name: "Tea Table",
    exe: "MascotTable.exe",
    iconFile: "i18.ico",
    roleVi: "Bàn trà chiều",
    roleEn: "Afternoon Tea Set",
    color: "#10b981",
    bg: "#d1fae5",
  },
];

export const CLOCK_LIST = [
  { id: 1, exe: "KonClock.exe", label: "Clock Style 01" },
  { id: 2, exe: "KonClock2.exe", label: "Clock Style 02" },
  { id: 3, exe: "KonClock3.exe", label: "Clock Style 03" },
  { id: 4, exe: "KonClock4.exe", label: "Clock Style 04" },
  { id: 5, exe: "KonClock5.exe", label: "Clock Style 05" },
  { id: 6, exe: "KonClock6.exe", label: "Clock Style 06" },
  { id: 7, exe: "KonClock7.exe", label: "Clock Style 07" },
];

export const ICON_TARGETS = [
  { id: "computer", labelVi: "This PC (Computer)", labelEn: "This PC (Computer)", shortVi: "This PC", shortEn: "This PC" },
  {
    id: "folder",
    labelVi: "Tất cả thư mục (toàn máy & Taskbar)",
    labelEn: "All Folders (whole PC & Taskbar)",
    shortVi: "Tất cả thư mục",
    shortEn: "All Folders",
  },
  { id: "recycle", labelVi: "Thùng rác (Recycle Bin)", labelEn: "Recycle Bin", shortVi: "Thùng rác", shortEn: "Recycle Bin" },
];

export interface InstalledAppItem {
  id: string;
  name: string;
  version: string;
  publisher: string;
  locations: string[];
  shortcuts: string[];
  icon_data_url?: string | null;
  custom_icon?: string | null;
}

export interface FolderIconItem {
  path: string;
  icon: string;
}

/** A question dialog; `alt` adds a second way to go on. Resolves to null when cancelled. */
export type Ask = (question: {
  title: string;
  body: string;
  action: string;
  alt?: string;
}) => Promise<"ok" | "alt" | null>;

export interface NotifyAppItem {
  id: string;
  name: string;
  icon_data_url?: string | null;
  seen: boolean;
  voice?: string | null;
}

export const SOUND_EVENTS = [
  { id: "WindowsLogon", labelVi: "Mở máy (vào Windows)", labelEn: "Windows Start (sign-in)" },
  { id: "SystemExit", labelVi: "Tắt Windows", labelEn: "Windows Exit" },
  { id: "Notification.Default", labelVi: "Giọng thông báo", labelEn: "Notification Voice" },
  { id: "EmptyRecycleBin", labelVi: "Dọn thùng rác", labelEn: "Empty Recycle Bin" },
];

export interface StepError {
  step: string;
  error: string;
}

export interface LaunchReport {
  started: string[];
  failed: StepError[];
}
