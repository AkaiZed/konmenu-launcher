import { ReactNode, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DataSetup } from "./DataSetup";
import { FolderIcons } from "./FolderIcons";
import { VoicesTab } from "./VoicesTab";
import {
  AudioLines,
  Calendar,
  ChevronLeft,
  ChevronRight,
  Clock,
  Coffee,
  Eye,
  FolderOpen,
  Image as ImageIcon,
  Minus,
  MousePointer2,
  Power,
  RefreshCw,
  RotateCcw,
  Search,
  Settings,
  Smile,
  X,
} from "lucide-react";
import {
  AppConfig,
  Ask,
  AssetList,
  CLOCK_LIST,
  FolderIconItem,
  ICON_TARGETS,
  InstalledAppItem,
  MASCOT_META,
  MascotMeta,
  LaunchReport,
  StepError,
  TabId,
} from "./types";

function MascotAvatar({ m, src }: { m: MascotMeta; src?: string }) {
  return (
    <div
      className="w-16 h-16 rounded-2xl p-1 flex items-center justify-center shadow-xs shrink-0 overflow-hidden"
      style={{ backgroundColor: m.bg, border: `2px solid ${m.color}` }}
    >
      {src ? (
        <img src={src} alt={m.name} className="w-full h-full object-contain rounded-xl" />
      ) : (
        <span className="text-lg font-bold" style={{ color: m.color }}>
          {m.name[0]}
        </span>
      )}
    </div>
  );
}

function Toggle({
  checked,
  onChange,
  disabled,
}: {
  checked: boolean;
  onChange: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={onChange}
      className="relative w-11 h-6 rounded-full transition-colors cursor-pointer disabled:opacity-40 shrink-0"
      style={{ backgroundColor: checked ? "var(--kon-accent)" : "#dfd2cc" }}
    >
      <span
        className="absolute top-0.5 left-0.5 w-5 h-5 rounded-full bg-white shadow transition-transform"
        style={{ transform: checked ? "translateX(20px)" : "translateX(0px)" }}
      />
    </button>
  );
}

interface ConfirmState {
  title: string;
  body: string;
  action: string;
  alt?: string;
  resolve: (answer: "ok" | "alt" | null) => void;
}

function ConfirmDialog({ state, cancelLabel }: { state: ConfirmState; cancelLabel: string }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") state.resolve(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [state]);

  return (
    <div
      onClick={() => state.resolve(null)}
      className="fixed inset-0 z-[60] bg-black/60 flex items-center justify-center p-5"
    >
      <div
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        aria-describedby="confirm-body"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] text-[var(--kon-text)] shadow-2xl p-5 space-y-3"
      >
        <h2 id="confirm-title" className="text-base font-bold">
          {state.title}
        </h2>
        <p id="confirm-body" className="text-sm leading-relaxed text-[var(--kon-muted)] whitespace-pre-line break-words">
          {state.body}
        </p>
        <div className="flex flex-wrap justify-end gap-2 pt-1">
          <button
            autoFocus
            onClick={() => state.resolve(null)}
            className="text-xs font-semibold px-4 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
          >
            {cancelLabel}
          </button>
          {state.alt && (
            <button
              onClick={() => state.resolve("alt")}
              className="text-xs font-semibold px-4 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
            >
              {state.alt}
            </button>
          )}
          <button
            onClick={() => state.resolve("ok")}
            className="text-xs font-semibold px-4 py-2 rounded-xl text-white cursor-pointer transition hover:opacity-90"
            style={{ backgroundColor: "var(--kon-accent)" }}
          >
            {state.action}
          </button>
        </div>
      </div>
    </div>
  );
}

export default function App() {
  const [tab, setTab] = useState<TabId>("mascots");
  const [cfg, setCfg] = useState<AppConfig>({
    data_dir: "",
    theme: "pink",
    lang: "vi",
    ui_sound: true,
    table_member_anim: true,
  });
  const [assets, setAssets] = useState<AssetList | null>(null);
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [nowStr, setNowStr] = useState(() =>
    new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false })
  );
  // Set when the first scan finds no data folder, cleared by "Start"
  const [setupOpen, setSetupOpen] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [confirmState, setConfirmState] = useState<ConfirmState | null>(null);
  const [resettingAll, setResettingAll] = useState(false);

  // Per-tab UI state
  const [wpSelected, setWpSelected] = useState("01");
  const [wpRes, setWpRes] = useState("1920");
  const [wpStyle, setWpStyle] = useState("fill");
  const [wpThumbs, setWpThumbs] = useState<Record<string, string>>({});
  const [wpFullSrc, setWpFullSrc] = useState<string | null>(null);
  const [wpPreviewOpen, setWpPreviewOpen] = useState(false);
  const [wpLoading, setWpLoading] = useState(false);

  const [cursorThumbs, setCursorThumbs] = useState<Record<string, string>>({});
  const [iconThumbs, setIconThumbs] = useState<Record<string, string>>({});
  const [selectedIcon, setSelectedIcon] = useState("i01.ico");
  const [iconTarget, setIconTarget] = useState("");
  const [installedApps, setInstalledApps] = useState<InstalledAppItem[]>([]);
  const [appsLoading, setAppsLoading] = useState(false);
  const [appSearch, setAppSearch] = useState("");
  const [folderIconsKey, setFolderIconsKey] = useState(0);
  const [busyIconOp, setBusyIconOp] = useState<string | null>(null);

  const skipPollUntilRef = useRef(0);

  const vi = cfg.lang === "vi";

  const showToast = (msg: string, durationMs = 2600) => {
    setToast(msg);
    window.clearTimeout((window as unknown as { __kt?: number }).__kt);
    (window as unknown as { __kt?: number }).__kt = window.setTimeout(() => setToast(null), durationMs);
  };

  const ask: Ask = (question) =>
    new Promise((resolve) => {
      setConfirmState({
        ...question,
        resolve: (answer) => {
          setConfirmState(null);
          resolve(answer);
        },
      });
    });

  const explorerRestartText = (isVi = vi) =>
    isVi
      ? "File Explorer sẽ bị tắt rồi mở lại: các cửa sổ thư mục đang mở sẽ đóng và việc chép, di chuyển file đang dở sẽ dừng. Hãy chờ chép file xong rồi mới tiếp tục. Windows có thể hỏi quyền Admin."
      : "File Explorer will be closed and reopened: open folder windows will close and any file copy or move in progress will stop. Let copies finish before you continue. Windows may ask for Admin permission.";

  /** Every action that restarts explorer.exe goes through this warning first. */
  const confirmExplorerRestart = async (title: string, action: string, isVi = vi) =>
    (await ask({ title, action, body: explorerRestartText(isVi) })) === "ok";

  /** Folders with their own icon do not follow the general one, so the user decides what happens to them. */
  const confirmGeneralFolderIcon = async () => {
    const own = await invoke<FolderIconItem[]>("list_folder_icons");
    const title = vi ? "Đổi icon Tất cả thư mục?" : "Change the icon of All Folders?";
    if (own.length === 0)
      return (await confirmExplorerRestart(title, vi ? "Đổi icon" : "Change icon")) ? "ok" : null;
    const shown = own.slice(0, 3).map((f) => `• ${f.path} (${f.icon})`);
    if (own.length > 3) shown.push(vi ? `• và ${own.length - 3} thư mục khác` : `• and ${own.length - 3} more`);
    return ask({
      title,
      body: [
        vi
          ? `${own.length} thư mục đang có icon riêng nên không đổi theo icon chung:`
          : `${own.length} folder(s) have their own icon and do not follow the general one:`,
        shown.join("\n"),
        explorerRestartText(),
      ].join("\n\n"),
      action: vi ? "Đổi, giữ icon riêng" : "Change, keep own icons",
      alt: vi ? "Đổi, bỏ icon riêng" : "Change, remove own icons",
    });
  };

  /** After the K-ON! folder moved, the Folder icon still points at the old place; ask before re-applying it. */
  const offerPendingFolderIcon = async (isVi = vi) => {
    try {
      const file = await invoke<string | null>("take_pending_folder_icon");
      if (!file) return;
      const ok = await confirmExplorerRestart(
        isVi ? "Thư mục K-ON! đã đổi chỗ, gắn lại icon Tất cả thư mục?" : "K-ON! folder moved. Re-apply the All Folders icon?",
        isVi ? "Gắn lại" : "Re-apply",
        isVi
      );
      if (ok) await invoke("apply_system_icon", { target: "folder", file });
    } catch (e) {
      showToast(String(e), 6000);
    }
  };

  const playSe = (name: "click" | "back" | "page") => {
    invoke("play_ui_se", { name }).catch(() => {});
  };

  const refreshAssets = async () => {
    try {
      const list = await invoke<AssetList>("scan_assets");
      setAssets(list);
      if (!list.valid) setSetupOpen(true);
      setRunning(new Set(list.running_exes.map((x) => x.toLowerCase())));
    } catch (e) {
      showToast(String(e));
    }
  };

  const refreshRunning = async (force = false) => {
    if (!force && Date.now() < skipPollUntilRef.current) return;
    try {
      const list = await invoke<string[]>("get_running_exes");
      const next = new Set(list.map((x) => x.toLowerCase()));
      setRunning((prev) => {
        if (prev.size === next.size && [...next].every((k) => prev.has(k))) {
          return prev;
        }
        return next;
      });
    } catch {
      // ignore transient poll error
    }
  };

  useEffect(() => {
    invoke<AppConfig>("get_config")
      .then((c) => {
        setCfg(c);
        offerPendingFolderIcon(c.lang === "vi");
      })
      .finally(() => refreshAssets());

    const clockTimer = setInterval(() => {
      setNowStr(
        new Date().toLocaleTimeString("en-GB", {
          hour: "2-digit",
          minute: "2-digit",
          hour12: false,
        })
      );
    }, 1000);
    const procTimer = setInterval(refreshRunning, 500);
    refreshAutostart();
    // While KonMenu stays open, Task Manager may turn autostart off and the data folder may be moved or deleted
    const onFocus = async () => {
      refreshAutostart();
      const list = await invoke<AssetList>("scan_assets").catch(() => null);
      if (list && !list.valid) {
        setAssets(list);
        setSetupOpen(true);
      }
    };
    window.addEventListener("focus", onFocus);
    return () => {
      clearInterval(clockTimer);
      clearInterval(procTimer);
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  const refreshAutostart = () => invoke<boolean>("get_autostart").then(setAutostart).catch(() => {});

  const toggleAutostart = async () => {
    const on = !autostart;
    playSe(on ? "click" : "back");
    try {
      await invoke("set_autostart", { on });
      setAutostart(on);
      showToast(
        on
          ? vi ? "KonMenu sẽ tự mở khi bật máy" : "KonMenu will open when Windows starts"
          : vi ? "Đã tắt tự mở khi bật máy" : "KonMenu will no longer open with Windows"
      );
    } catch (e) {
      showToast(String(e), 6000);
    }
  };

  const saveCfg = async (next: AppConfig) => {
    setCfg(next);
    try {
      await invoke("update_config", { cfg: next });
      return true;
    } catch (e) {
      showToast(String(e));
      return false;
    }
  };

  // Load all 40 wallpaper thumbnails automatically in small non-blocking batches
  useEffect(() => {
    if (tab !== "wallpapers" || !assets?.has_idx || assets.wallpapers.length === 0) return;
    let cancelled = false;

    const loadOne = async (id: string) => {
      try {
        const url = await invoke<string>("get_wallpaper_preview", { id });
        if (!cancelled) {
          setWpThumbs((prev) => (prev[id] ? prev : { ...prev, [id]: url }));
        }
      } catch {
        // ignore
      }
    };

    (async () => {
      // Prioritize currently selected wallpaper first
      if (!wpThumbs[wpSelected]) {
        await loadOne(wpSelected);
      }
      const remaining = assets.wallpapers.filter((id) => id !== wpSelected && !wpThumbs[id]);
      const batchSize = 4;
      for (let i = 0; i < remaining.length && !cancelled; i += batchSize) {
        await Promise.all(remaining.slice(i, i + batchSize).map(loadOne));
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [tab, wpSelected, assets]);

  useEffect(() => {
    if (!wpPreviewOpen || !assets?.has_idx) return;
    let cancelled = false;
    setWpFullSrc(wpThumbs[wpSelected] || null);
    invoke<string>("get_wallpaper_preview", { id: wpSelected, resolution: wpRes })
      .then((url) => {
        if (!cancelled) setWpFullSrc(url);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [wpPreviewOpen, wpSelected, wpRes, assets]);

  useEffect(() => {
    if (!wpPreviewOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setWpPreviewOpen(false);
      if (!assets?.wallpapers.length) return;
      const list = assets.wallpapers;
      const idx = list.indexOf(wpSelected);
      if (e.key === "ArrowLeft" && idx > 0) setWpSelected(list[idx - 1]);
      if (e.key === "ArrowRight" && idx >= 0 && idx < list.length - 1) setWpSelected(list[idx + 1]);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [wpPreviewOpen, wpSelected, assets]);

  const wpImgStyleClass =
    wpStyle === "fill"
      ? "w-full h-full object-cover"
      : wpStyle === "fit"
        ? "w-full h-full object-contain"
        : wpStyle === "stretch"
          ? "w-full h-full object-fill"
          : "max-w-[72%] max-h-[72%] object-contain shadow-md";

  useEffect(() => {
    if (tab === "cursors" && assets?.cursor_sets.length) {
      assets.cursor_sets.forEach(async (setId) => {
        const file = `${setId}.cur`;
        if (cursorThumbs[setId]) return;
        try {
          const url = await invoke<string>("get_cursor_data_url", { file });
          setCursorThumbs((prev) => ({ ...prev, [setId]: url }));
        } catch {
          // ignore
        }
      });
    }
  }, [tab, assets]);

  // Preload the 5 real character icons right on startup for the Mascots cards
  useEffect(() => {
    if (!assets?.valid) return;
    MASCOT_META.forEach(async (m) => {
      if (iconThumbs[m.iconFile]) return;
      try {
        const url = await invoke<string>("get_icon_data_url", { file: m.iconFile });
        setIconThumbs((prev) => ({ ...prev, [m.iconFile]: url }));
      } catch {
        // ignore
      }
    });
  }, [assets]);

  const refreshInstalledApps = async () => {
    setAppsLoading(true);
    try {
      const list = await invoke<InstalledAppItem[]>("list_installed_apps");
      setInstalledApps(list);
    } catch (e) {
      showToast(String(e));
    } finally {
      setAppsLoading(false);
    }
  };

  useEffect(() => {
    if (tab === "icons") {
      refreshInstalledApps();
      if (assets?.icons.length) {
        assets.icons.forEach(async (file) => {
          if (iconThumbs[file]) return;
          try {
            const url = await invoke<string>("get_icon_data_url", { file });
            setIconThumbs((prev) => ({ ...prev, [file]: url }));
          } catch {
            // ignore
          }
        });
      }
    }
  }, [tab, assets]);

  const handleToggleApp = async (exe: string) => {
    const key = exe.toLowerCase();
    const nextOn = !running.has(key);
    const isClock = key.startsWith("konclock");

    // Optimistic 0ms UI update + pause background poller while .exe starts/exits
    skipPollUntilRef.current = Date.now() + (isClock || key.startsWith("kon") ? 1500 : 750);
    const prevSnapshot = new Set(running);
    setRunning((prev) => {
      const next = new Set(prev);
      if (isClock && nextOn) {
        CLOCK_LIST.forEach((c) => next.delete(c.exe.toLowerCase()));
      }
      if (nextOn) next.add(key);
      else next.delete(key);
      return next;
    });

    playSe(nextOn ? "click" : "back");
    try {
      await invoke("toggle_app", { exe, enable: nextOn });
      showToast(`${exe}: ${nextOn ? (vi ? "đã bật" : "ON") : vi ? "đã tắt" : "OFF"}`);
    } catch (e) {
      setRunning(prevSnapshot);
      showToast(
        vi
          ? `Không ${nextOn ? "bật" : "tắt"} được ${exe}: ${e}`
          : `Could not ${nextOn ? "start" : "stop"} ${exe}: ${e}`,
        6000
      );
    }
  };

  const handleLaunchAll = async () => {
    skipPollUntilRef.current = Date.now() + 2500;
    setRunning((prev) => {
      const next = new Set(prev);
      MASCOT_META.forEach((m) => next.add(m.exe.toLowerCase()));
      return next;
    });
    playSe("click");
    try {
      const { started, failed } = await invoke<LaunchReport>("launch_all_mascots");
      if (failed.length > 0) {
        refreshRunning(true);
        const names = failed.map((f) => f.step).join(", ");
        showToast(
          vi
            ? `Đã bật ${started.length}, không bật được ${failed.length}: ${names}. ${failed[0].error}`
            : `Launched ${started.length}, failed ${failed.length}: ${names}. ${failed[0].error}`,
          6000
        );
        return;
      }
      showToast(
        vi
          ? `Đã bật ${started.length} mascot mới!`
          : `Launched ${started.length} mascots!`
      );
    } catch (e) {
      refreshRunning(true);
      showToast(String(e));
    }
  };

  const handleStopAll = async () => {
    skipPollUntilRef.current = Date.now() + 2000;
    setRunning(new Set());
    playSe("back");
    try {
      const count = await invoke<number>("stop_all_apps");
      showToast(vi ? `Đã tắt ${count} tiến trình K-ON!` : `Stopped ${count} K-ON! apps`);
    } catch (e) {
      refreshRunning(true);
      showToast(String(e));
    }
  };

  const navItems: { id: TabId; label: string; icon: ReactNode }[] = [
    { id: "mascots", label: "Mascots", icon: <Smile size={17} /> },
    { id: "clocks", label: "Clocks", icon: <Clock size={17} /> },
    { id: "calendar", label: "Calendar", icon: <Calendar size={17} /> },
    { id: "wallpapers", label: "Wallpapers", icon: <ImageIcon size={17} /> },
    { id: "cursors", label: "Cursors", icon: <MousePointer2 size={17} /> },
    { id: "icons", label: "Icons", icon: <FolderOpen size={17} /> },
    { id: "voices", label: "Voices", icon: <AudioLines size={17} /> },
    { id: "settings", label: "Settings", icon: <Settings size={17} /> },
  ];

  const resetStepLabel = (step: string) =>
    (
      ({
        cursors: vi ? "con trỏ chuột" : "cursors",
        voices: vi ? "âm thanh" : "sounds",
        app_voices: vi ? "tiếng thông báo ứng dụng" : "app notification sounds",
        wallpaper: vi ? "hình nền" : "wallpaper",
        app_icons: vi ? "icon ứng dụng" : "app icons",
        folder_icons: vi ? "icon thư mục tự chọn" : "chosen folder icons",
        icons: vi ? "icon Tất cả thư mục" : "All Folders icon",
      }) as Record<string, string>
    )[step] ?? step;

  const iconTargetInfo = ICON_TARGETS.find((t) => t.id === iconTarget);
  const iconTargetName = iconTargetInfo && (vi ? iconTargetInfo.shortVi : iconTargetInfo.shortEn);

  const activeMascotCount = MASCOT_META.filter((m) =>
    running.has(m.exe.toLowerCase())
  ).length;
  const activeClock = CLOCK_LIST.find((c) => running.has(c.exe.toLowerCase()));

  return (
    <div className={`h-screen flex flex-col theme-${cfg.theme} overflow-hidden border border-[var(--kon-border)]`}>
      {/* Custom Frameless Title Bar (draggable) */}
      <header
        data-tauri-drag-region
        className="flex items-center justify-between px-5 py-3 bg-[var(--kon-surface)] border-b border-[var(--kon-border)] shrink-0"
      >
        <div className="flex items-center gap-3 pointer-events-none">
          <div className="w-9 h-9 rounded-xl bg-[var(--kon-accent-soft)] flex items-center justify-center text-[var(--kon-accent)]">
            <Coffee size={20} />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-base font-bold leading-tight">KonMenu</h1>
              <span className="text-[11px] font-medium px-2 py-0.5 rounded-full bg-[var(--kon-accent-soft)] text-[var(--kon-accent)]">
                {activeMascotCount}/6 online
              </span>
            </div>
            <p className="text-xs text-[var(--kon-muted)]">K-ON! Desktop Accessory</p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {assets && !assets.valid && (
            <span className="text-xs px-2.5 py-1 rounded-lg bg-amber-100 text-amber-800 border border-amber-300">
              {vi ? "Chưa có tài nguyên" : "No resources yet"}
            </span>
          )}
          <button
            onClick={() => {
              playSe("click");
              refreshAssets();
              showToast(vi ? "Đã làm mới trạng thái" : "Refreshed");
            }}
            className="w-8 h-8 rounded-full border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] flex items-center justify-center cursor-pointer transition"
            title={vi ? "Làm mới" : "Refresh"}
          >
            <RefreshCw size={14} />
          </button>
          <button
            onClick={() => {
              playSe("click");
              saveCfg({ ...cfg, lang: vi ? "en" : "vi" });
            }}
            className="text-xs font-semibold px-2.5 h-8 rounded-full border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
          >
            {vi ? "VI" : "EN"}
          </button>
          <div className="w-px h-4 bg-[var(--kon-border)] mx-0.5" />
          <button
            onClick={() => getCurrentWindow().minimize()}
            className="w-8 h-8 rounded-full bg-[#f3e6e0] hover:bg-[#e8d5cc] text-[var(--kon-text)] flex items-center justify-center cursor-pointer transition"
            title={vi ? "Thu nhỏ" : "Minimize"}
          >
            <Minus size={14} />
          </button>
          <button
            onClick={() => getCurrentWindow().hide()}
            className="w-8 h-8 rounded-full bg-[#f3e6e0] hover:bg-[var(--kon-accent)] hover:text-white text-[var(--kon-text)] flex items-center justify-center cursor-pointer transition"
            title={vi ? "Thu xuống khay hệ thống" : "Hide to tray"}
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {assets && setupOpen ? (
        <DataSetup
          vi={vi}
          assets={assets}
          onChosen={async () => {
            // Previews loaded from the folder used before; cleared first, as the scan reloads them
            setIconThumbs({});
            setCursorThumbs({});
            setWpThumbs({});
            await refreshAssets();
            await offerPendingFolderIcon();
          }}
          onStart={() => {
            playSe("click");
            setSetupOpen(false);
          }}
        />
      ) : (
        <>
      <div className="flex flex-1 min-h-0">
        {/* Sidebar */}
        <aside className="w-48 bg-[var(--kon-sidebar)] border-r border-[var(--kon-border)] p-3 flex flex-col gap-1.5 shrink-0 overflow-y-auto kon-scroll kon-music-bg">
          {navItems.map((item) => {
            const active = tab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => {
                  playSe("page");
                  setTab(item.id);
                }}
                className={`flex items-center gap-2.5 px-3.5 py-2.5 rounded-xl text-sm font-medium transition cursor-pointer ${
                  active
                    ? "text-white shadow-sm"
                    : "bg-[var(--kon-surface)] border border-[var(--kon-border)] text-[var(--kon-text)] hover:border-[var(--kon-accent)]"
                }`}
                style={active ? { backgroundColor: "var(--kon-accent)" } : undefined}
              >
                {item.icon}
                <span>{item.label}</span>
              </button>
            );
          })}
        </aside>

        {/* Content */}
        <main className="flex-1 min-w-0 p-5 overflow-y-auto kon-scroll kon-music-bg">
          {/* MASCOTS */}
          {tab === "mascots" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between gap-4 flex-wrap">
                <div>
                  <h2 className="text-xl font-bold">{vi ? "Nhân vật trên màn hình" : "Desktop Mascots"}</h2>
                  <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                    {vi
                      ? "Gạt công tắc để hiện hoặc ẩn từng nhân vật. Mở bàn trà thì các bạn đang ẩn sẽ ngồi vào bàn."
                      : "Use the switches to show or hide each character. With the tea table open, hidden members sit at it."}
                  </p>
                </div>
                <div className="flex items-center gap-3 px-3.5 py-2 rounded-2xl bg-[var(--kon-surface)]/95 border border-[var(--kon-border)] shadow-xs">
                  <div className="text-right">
                    <div className="text-xs font-bold leading-tight">
                      {vi ? "Hoạt ảnh thành viên bàn trà" : "Table Member Animations"}
                    </div>
                    <div className="text-[10px] text-[var(--kon-muted)]">
                      {vi
                        ? "Khói trà & hoa luôn bật"
                        : "Tea steam & flowers stay on"}
                    </div>
                  </div>
                  <Toggle
                    checked={cfg.table_member_anim !== false}
                    onChange={() => {
                      const next = !(cfg.table_member_anim !== false);
                      playSe(next ? "click" : "back");
                      saveCfg({ ...cfg, table_member_anim: next });
                      showToast(
                        vi
                          ? `Hoạt ảnh thành viên bàn trà: ${next ? "BẬT" : "TẮT"}`
                          : `Table member animations: ${next ? "ON" : "OFF"}`
                      );
                    }}
                  />
                </div>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
                {MASCOT_META.map((m) => {
                  const isOn = running.has(m.exe.toLowerCase());
                  const tableOn = running.has("mascottable.exe");
                  const sittingAtTable = m.id !== "table" && !isOn && tableOn;
                  const statusLabel =
                    m.id === "table"
                      ? isOn
                        ? vi ? "Đang mở bàn trà" : "Table visible"
                        : vi ? "Đã ẩn" : "Hidden"
                      : isOn
                        ? vi ? "Đang hiện trên màn hình" : "On Desktop"
                        : sittingAtTable
                          ? vi ? "Đang ngồi bàn trà" : "Sitting at table"
                          : vi ? "Đã ẩn" : "Hidden";
                  return (
                    <div
                      key={m.id}
                      className="rounded-2xl bg-[var(--kon-surface)]/95 backdrop-blur-xs border p-4 shadow-xs flex flex-col items-center gap-3 transition"
                      style={{
                        borderColor: isOn
                          ? "var(--kon-accent)"
                          : sittingAtTable
                            ? "#f0b469"
                            : "var(--kon-border)",
                      }}
                    >
                      <MascotAvatar m={m} src={iconThumbs[m.iconFile]} />
                      <div className="w-full flex items-center justify-between gap-2 pt-1">
                        <div className="min-w-0">
                          <div className="font-bold text-sm truncate">{m.name}</div>
                          <div className="text-xs text-[var(--kon-muted)] truncate">
                            {vi ? m.roleVi : m.roleEn}
                          </div>
                          <span
                            className="inline-block mt-1 text-[10px] font-semibold px-2 py-0.5 rounded-full"
                            style={{
                              backgroundColor: isOn
                                ? "var(--kon-accent-soft)"
                                : sittingAtTable
                                  ? "#fff2de"
                                  : "#f3ece9",
                              color: isOn
                                ? "var(--kon-accent)"
                                : sittingAtTable
                                  ? "#c47412"
                                  : "var(--kon-muted)",
                            }}
                          >
                            {statusLabel}
                          </span>
                        </div>
                        <Toggle checked={isOn} onChange={() => handleToggleApp(m.exe)} />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* CLOCKS */}
          {tab === "clocks" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-xl font-bold">
                  {vi ? "Đồng hồ Desktop (KonClock 1–7)" : "Desktop Clocks (KonClock 1–7)"}
                </h2>
                <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                  {vi
                    ? "Gạt công tắc để hiện đồng hồ bạn thích, gạt lại để tắt. Mỗi lần chỉ hiện một mẫu."
                    : "Use a switch to show the clock you like, and again to hide it. Only one shows at a time."}
                </p>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5">
                {CLOCK_LIST.map((c) => {
                  const isOn = running.has(c.exe.toLowerCase());
                  return (
                    <div
                      key={c.id}
                      className="rounded-2xl bg-[var(--kon-surface)] border p-4 flex items-center justify-between gap-3"
                      style={{
                        borderColor: isOn ? "var(--kon-accent)" : "var(--kon-border)",
                      }}
                    >
                      <div>
                        <div className="font-bold text-sm">{c.label}</div>
                        <div className="font-mono text-xs text-[var(--kon-muted)]">{c.exe}</div>
                      </div>
                      <Toggle
                        checked={isOn}
                        onChange={() => handleToggleApp(c.exe)}
                      />
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* CALENDAR */}
          {tab === "calendar" && (
            <div className="space-y-4">
              <div>
                <h2 className="text-xl font-bold">
                  {vi ? "Lịch Desktop" : "Desktop Calendar"}
                </h2>
                <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                  {vi
                    ? "Gạt công tắc để hiện lịch ngày hoặc lịch tháng trên màn hình, gạt lại để tắt."
                    : "Use the switches to show the daily or monthly calendar on your desktop, and again to hide it."}
                </p>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                {[
                  {
                    exe: "KonMonthly.exe",
                    title: "KonMonthly",
                    desc: vi ? "Lịch tháng treo desktop" : "Monthly desktop calendar",
                  },
                  {
                    exe: "KonDaily.exe",
                    title: "KonDaily",
                    desc: vi ? "Lịch lật từng ngày kèm hình nhân vật" : "Daily tear-off character calendar",
                  },
                ].map((cal) => {
                  const isOn = running.has(cal.exe.toLowerCase());
                  return (
                    <div
                      key={cal.exe}
                      className="rounded-2xl bg-[var(--kon-surface)] border p-4 flex items-center justify-between gap-3"
                      style={{
                        borderColor: isOn ? "var(--kon-accent)" : "var(--kon-border)",
                      }}
                    >
                      <div>
                        <div className="font-bold text-base">{cal.title}</div>
                        <div className="text-xs text-[var(--kon-muted)]">{cal.desc}</div>
                        <div className="font-mono text-xs text-[var(--kon-muted)] mt-1">{cal.exe}</div>
                      </div>
                      <Toggle checked={isOn} onChange={() => handleToggleApp(cal.exe)} />
                    </div>
                  );
                })}
              </div>
              {assets?.holidays && (
                <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-4">
                  <div className="text-xs font-bold mb-2">{vi ? "Ngày lễ trong lịch" : "Calendar holidays"}</div>
                  <pre className="text-xs font-mono text-[var(--kon-muted)] whitespace-pre-wrap max-h-48 overflow-y-auto kon-scroll">
                    {assets.holidays}
                  </pre>
                </div>
              )}
            </div>
          )}

          {/* WALLPAPERS */}
          {tab === "wallpapers" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-xl font-bold">
                    {vi ? "Hình nền K-ON! (40 hình)" : "K-ON! Wallpapers (40)"}
                  </h2>
                  <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                    {vi
                      ? "Chọn một hình bên dưới rồi bấm Đặt làm hình nền. Bấm Nền cũ để trả lại hình nền trước đó."
                      : "Pick a picture below, then click Set Wallpaper. Click Restore to get your previous wallpaper back."}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <select
                    value={wpRes}
                    onChange={(e) => setWpRes(e.target.value)}
                    className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)]"
                  >
                    <option value="1920">1920px (HD)</option>
                    <option value="1280">1280px</option>
                    <option value="1024">1024px</option>
                    <option value="800">800px</option>
                  </select>
                  <select
                    value={wpStyle}
                    onChange={(e) => setWpStyle(e.target.value)}
                    className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)]"
                  >
                    <option value="fill">{vi ? "Lấp đầy" : "Fill"}</option>
                    <option value="fit">{vi ? "Vừa khung" : "Fit"}</option>
                    <option value="stretch">{vi ? "Kéo giãn" : "Stretch"}</option>
                    <option value="center">{vi ? "Căn giữa" : "Center"}</option>
                  </select>
                  <button
                    disabled={!assets?.has_idx}
                    onClick={() => {
                      playSe("click");
                      setWpPreviewOpen(true);
                    }}
                    className="text-xs font-semibold px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5 disabled:opacity-50"
                  >
                    <Eye size={14} />
                    {vi ? "Xem trước" : "Preview"}
                  </button>
                  <button
                    disabled={wpLoading || !assets?.has_idx}
                    onClick={async () => {
                      playSe("click");
                      setWpLoading(true);
                      try {
                        await invoke("apply_wallpaper", {
                          id: wpSelected,
                          resolution: wpRes,
                          style: wpStyle,
                        });
                        showToast(
                          vi
                            ? `Đã đặt hình nền wp${wpSelected} (${wpRes}px)!`
                            : `Applied wallpaper wp${wpSelected} (${wpRes}px)!`
                        );
                      } catch (e) {
                        showToast(String(e));
                      } finally {
                        setWpLoading(false);
                      }
                    }}
                    className="text-xs font-semibold px-3.5 py-1.5 rounded-xl text-white cursor-pointer disabled:opacity-50"
                    style={{ backgroundColor: "var(--kon-accent)" }}
                  >
                    {wpLoading ? "..." : vi ? "Đặt làm hình nền" : "Set Wallpaper"}
                  </button>
                  <button
                    onClick={async () => {
                      playSe("back");
                      try {
                        const name = await invoke<string>("reset_wallpaper");
                        showToast(
                          vi ? `Đã khôi phục hình nền cũ (${name})` : `Restored wallpaper (${name})`
                        );
                      } catch (e) {
                        showToast(String(e));
                      }
                    }}
                    className="text-xs font-medium px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5"
                    title={vi ? "Khôi phục hình nền gốc trước khi đổi sang K-ON!" : "Restore original wallpaper"}
                  >
                    <RotateCcw size={13} />
                    {vi ? "Nền cũ" : "Restore"}
                  </button>
                </div>
              </div>

              {/* Live 16:9 Desktop Monitor Preview reflecting Fill / Fit / Stretch / Center */}
              <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-3 flex flex-col items-center gap-2">
                <div
                  onClick={() => assets?.has_idx && setWpPreviewOpen(true)}
                  title={vi ? "Bấm để phóng to xem trước" : "Click to enlarge preview"}
                  className="relative w-full max-w-[420px] aspect-video rounded-xl overflow-hidden bg-[#1e1e24] border-4 border-[#3a2d29] shadow-md flex items-center justify-center cursor-zoom-in group"
                >
                  {wpThumbs[wpSelected] ? (
                    <img
                      src={wpThumbs[wpSelected]}
                      alt={`wp${wpSelected}`}
                      className={`${wpImgStyleClass} transition-all duration-200`}
                    />
                  ) : (
                    <div className="text-xs text-white/70">
                      {assets?.has_idx
                        ? vi
                          ? `Đang giải mã wp${wpSelected}_800.el...`
                          : `Decoding wp${wpSelected}_800.el...`
                        : "KonMenu.idx not found"}
                    </div>
                  )}
                  {/* Simulated Windows desktop icons + taskbar */}
                  <div className="absolute top-2 left-2 flex flex-col gap-1.5 pointer-events-none opacity-80">
                    <div className="w-3.5 h-3.5 rounded-xs bg-white/30 border border-white/40" />
                    <div className="w-3.5 h-3.5 rounded-xs bg-white/30 border border-white/40" />
                  </div>
                  <div className="absolute inset-x-0 bottom-0 h-4 bg-black/55 backdrop-blur-xs border-t border-white/15 flex items-center justify-between px-2 pointer-events-none">
                    <div className="flex items-center gap-1 mx-auto">
                      <span className="w-2 h-2 rounded-xs bg-sky-400/90" />
                      <span className="w-2 h-2 rounded-xs bg-white/50" />
                      <span className="w-2 h-2 rounded-xs bg-pink-400/80" />
                    </div>
                    <span className="text-[9px] font-mono text-white/80">{nowStr}</span>
                  </div>
                  <div className="absolute top-2 right-2 px-2 py-0.5 rounded-md bg-black/60 text-white text-[10px] font-medium opacity-0 group-hover:opacity-100 transition pointer-events-none">
                    {vi ? "Phóng to" : "Zoom"}
                  </div>
                </div>
                <div className="text-[11px] text-[var(--kon-muted)]">
                  {vi
                    ? `Mô phỏng màn hình 16:9 • wp${wpSelected} • Chế độ: ${wpStyle.toUpperCase()} (bấm vào màn hình để xem lớn)`
                    : `16:9 Desktop Simulation • wp${wpSelected} • Mode: ${wpStyle.toUpperCase()} (click monitor to zoom)`}
                </div>
              </div>

              {/* Grid of 40 IDs */}
              <div className="grid grid-cols-5 sm:grid-cols-8 lg:grid-cols-10 gap-2">
                {(assets?.wallpapers || []).map((id) => {
                  const sel = id === wpSelected;
                  return (
                    <button
                      key={id}
                      onClick={() => {
                        playSe("click");
                        setWpSelected(id);
                      }}
                      className="rounded-xl border p-1.5 bg-[var(--kon-surface)] flex flex-col items-center gap-1 cursor-pointer transition"
                      style={{
                        borderColor: sel ? "var(--kon-accent)" : "var(--kon-border)",
                        backgroundColor: sel ? "var(--kon-accent-soft)" : undefined,
                      }}
                    >
                      {wpThumbs[id] ? (
                        <img
                          src={wpThumbs[id]}
                          alt={id}
                          className="w-full h-10 object-cover rounded-lg"
                        />
                      ) : (
                        <div className="w-full h-10 rounded-lg bg-[var(--kon-bg)] flex items-center justify-center text-[11px] text-[var(--kon-muted)]">
                          #{id}
                        </div>
                      )}
                      <span className="font-mono text-[11px]">wp{id}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* CURSORS */}
          {tab === "cursors" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-xl font-bold">
                    {vi ? "Con trỏ chuột (12 bộ)" : "Mouse Cursors (12 Sets)"}
                  </h2>
                  <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                    {vi
                      ? "Bấm Áp dụng ở bộ bạn thích. Muốn trả lại như cũ, bấm Khôi phục con trỏ gốc."
                      : "Click Apply on the set you like. To go back, click Restore Original."}
                  </p>
                </div>
                <button
                  onClick={async () => {
                    playSe("back");
                    try {
                      const name = await invoke<string>("reset_cursors");
                      showToast(
                        vi ? `Đã khôi phục con trỏ: ${name}` : `Restored cursor: ${name}`
                      );
                    } catch (e) {
                      showToast(String(e));
                    }
                  }}
                  className="text-xs font-medium px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5"
                >
                  <RotateCcw size={13} />
                  {vi ? "Khôi phục con trỏ gốc" : "Restore Original"}
                </button>
              </div>
              <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-3">
                {(assets?.cursor_sets || []).map((setId) => (
                  <div
                    key={setId}
                    className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-3.5 flex flex-col items-center gap-2.5"
                  >
                    <div className="w-11 h-11 rounded-xl bg-[var(--kon-bg)] flex items-center justify-center">
                      {cursorThumbs[setId] ? (
                        <img src={cursorThumbs[setId]} alt={setId} className="w-8 h-8 object-contain" />
                      ) : (
                        <MousePointer2 size={20} className="text-[var(--kon-muted)]" />
                      )}
                    </div>
                    <div className="font-mono text-xs font-semibold">Set {setId}</div>
                    <button
                      onClick={async () => {
                        playSe("click");
                        try {
                          await invoke("apply_cursor_set", { setId });
                          showToast(vi ? `Đã áp dụng con trỏ Set ${setId}` : `Applied cursor Set ${setId}`);
                        } catch (e) {
                          showToast(String(e));
                        }
                      }}
                      className="w-full text-xs font-semibold py-1.5 rounded-xl text-white cursor-pointer"
                      style={{ backgroundColor: "var(--kon-accent)" }}
                    >
                      {vi ? "Áp dụng" : "Apply"}
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* ICONS */}
          {tab === "icons" && (
            <div className="space-y-5">
              {/* Section 1: System Icons (This PC, Global Folder + Taskbar, Unified Recycle Bin) */}
              <div className="space-y-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h2 className="text-xl font-bold">
                      {vi ? "Biểu tượng hệ thống (19 icon)" : "System Icons (19 icons)"}
                    </h2>
                    <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                      {vi
                        ? "Chọn một icon bên dưới, chọn mục cần đổi, rồi bấm Áp dụng."
                        : "Pick an icon below, choose what to change, then click Apply."}
                    </p>
                  </div>
                  <div className="flex items-center gap-2 flex-wrap">
                    <select
                      value={iconTarget}
                      onChange={(e) => setIconTarget(e.target.value)}
                      className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)]"
                    >
                      <option value="" disabled hidden>
                        {vi ? "Chọn mục cần đổi icon..." : "Choose what to change..."}
                      </option>
                      {ICON_TARGETS.map((t) => (
                        <option key={t.id} value={t.id}>
                          {vi ? t.labelVi : t.labelEn}
                        </option>
                      ))}
                    </select>
                    <button
                      disabled={busyIconOp !== null || !iconTargetName}
                      onClick={async () => {
                        playSe("click");
                        try {
                          const answer = iconTarget === "folder" ? await confirmGeneralFolderIcon() : "ok";
                          if (!answer) return;
                          setBusyIconOp("sys_apply");
                          await invoke("apply_system_icon", { target: iconTarget, file: selectedIcon });
                          if (answer === "alt") await invoke("reset_folder_icon", { path: null });
                          showToast(
                            vi
                              ? `Đã gắn ${selectedIcon} cho ${iconTargetName}`
                              : `Applied ${selectedIcon} to ${iconTargetName}`
                          );
                        } catch (e) {
                          showToast(String(e), 6000);
                        } finally {
                          setFolderIconsKey((k) => k + 1);
                          setBusyIconOp(null);
                        }
                      }}
                      className="text-xs font-semibold px-3.5 py-1.5 rounded-xl text-white cursor-pointer disabled:opacity-50"
                      style={{ backgroundColor: "var(--kon-accent)" }}
                    >
                      {busyIconOp === "sys_apply"
                        ? "..."
                        : vi
                          ? iconTargetName
                            ? `Áp dụng cho ${iconTargetName}`
                            : "Áp dụng"
                          : iconTargetName
                            ? `Apply to ${iconTargetName}`
                            : "Apply"}
                    </button>
                    {iconTargetName && (
                      <button
                        disabled={busyIconOp !== null}
                        onClick={async () => {
                          playSe("back");
                          try {
                            if (
                              iconTarget === "folder" &&
                              (await invoke<boolean>("reset_restarts_explorer")) &&
                              !(await confirmExplorerRestart(
                                vi ? "Khôi phục icon Tất cả thư mục?" : "Restore the All Folders icon?",
                                vi ? "Khôi phục" : "Restore"
                              ))
                            )
                              return;
                            setBusyIconOp("sys_reset_one");
                            await invoke("reset_system_icon", { target: iconTarget });
                            showToast(
                              vi
                                ? `Đã khôi phục icon ${iconTargetName}`
                                : `Restored the ${iconTargetName} icon`
                            );
                          } catch (e) {
                            showToast(String(e), 6000);
                          } finally {
                            setBusyIconOp(null);
                          }
                        }}
                        className="text-xs px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5 disabled:opacity-50"
                      >
                        <RotateCcw size={12} />
                        {busyIconOp === "sys_reset_one" ? "..." : `Reset ${iconTargetName}`}
                      </button>
                    )}
                    <button
                      disabled={busyIconOp !== null}
                      onClick={async () => {
                        playSe("back");
                        try {
                          if (
                            (await invoke<boolean>("reset_restarts_explorer")) &&
                            !(await confirmExplorerRestart(
                              vi ? "Khôi phục icon hệ thống?" : "Restore system icons?",
                              vi ? "Khôi phục" : "Restore"
                            ))
                          )
                            return;
                          setBusyIconOp("sys_reset");
                          await invoke("reset_system_icons");
                          showToast(
                            vi
                              ? "Đã khôi phục toàn bộ icon hệ thống về mặc định"
                              : "Restored default system icons"
                          );
                        } catch (e) {
                          showToast(String(e));
                        } finally {
                          setBusyIconOp(null);
                        }
                      }}
                      className="text-xs px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5 disabled:opacity-50"
                    >
                      <RotateCcw size={12} />
                      {busyIconOp === "sys_reset" ? "..." : vi ? "Reset cả 3 mục" : "Reset All 3"}
                    </button>
                  </div>
                </div>

                <div className="grid grid-cols-4 sm:grid-cols-5 lg:grid-cols-7 gap-2.5">
                  {(assets?.icons || []).map((file) => {
                    const sel = file === selectedIcon;
                    return (
                      <button
                        key={file}
                        onClick={() => {
                          playSe("click");
                          setSelectedIcon(file);
                        }}
                        className="rounded-2xl border p-3 bg-[var(--kon-surface)] flex flex-col items-center gap-1.5 cursor-pointer transition"
                        style={{
                          borderColor: sel ? "var(--kon-accent)" : "var(--kon-border)",
                          backgroundColor: sel ? "var(--kon-accent-soft)" : undefined,
                        }}
                      >
                        {iconThumbs[file] ? (
                          <img src={iconThumbs[file]} alt={file} className="w-10 h-10 object-contain" />
                        ) : (
                          <FolderOpen size={24} className="text-[var(--kon-muted)]" />
                        )}
                        <span className="font-mono text-[11px]">{file}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              <FolderIcons
                vi={vi}
                selectedIcon={selectedIcon}
                iconThumbs={iconThumbs}
                refreshKey={folderIconsKey}
                ask={ask}
                playSe={playSe}
                showToast={showToast}
              />

              {/* Section 2 (Bottom): Installed User Apps Icon Assignment (Windows 11 Installed Apps card style) */}
              <div className="rounded-2xl bg-[var(--kon-surface)]/95 border border-[var(--kon-border)] p-4 space-y-3 shadow-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2">
                      <h3 className="text-sm font-bold">
                        {vi ? "Gán icon cho ứng dụng đã cài" : "Assign Icon to Installed Apps"}
                      </h3>
                      <span className="text-[11px] font-semibold px-2 py-0.5 rounded-full bg-[var(--kon-accent-soft)] text-[var(--kon-accent)]">
                        {installedApps.length} apps
                      </span>
                    </div>
                    <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                      {vi
                        ? "Chọn một icon ở trên, rồi bấm Áp dụng ở ứng dụng bạn muốn đổi. Bấm Reset để trả lại icon gốc."
                        : "Pick an icon above, then click Apply next to an app. Click Reset to get its original icon back."}
                    </p>
                  </div>

                  <div className="flex items-center gap-2">
                    <div className="relative">
                      <Search
                        size={13}
                        className="absolute left-2.5 top-1/2 -translate-y-1/2 text-[var(--kon-muted)] pointer-events-none"
                      />
                      <input
                        value={appSearch}
                        onChange={(e) => setAppSearch(e.target.value)}
                        placeholder={vi ? "Tìm ứng dụng..." : "Search apps..."}
                        className="text-xs pl-7 pr-3 py-1.5 w-44 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] outline-none focus:border-[var(--kon-accent)]"
                      />
                    </div>
                    <button
                      disabled={busyIconOp !== null}
                      onClick={async () => {
                        playSe("back");
                        setBusyIconOp("app_reset_all");
                        try {
                          const count = await invoke<number>("reset_all_app_icons");
                          await refreshInstalledApps();
                          showToast(
                            vi
                              ? count > 0
                                ? `Đã khôi phục icon gốc cho ${count} shortcut ứng dụng!`
                                : "Tất cả ứng dụng đang ở icon gốc"
                              : `Restored ${count} app shortcuts`
                          );
                        } catch (e) {
                          showToast(String(e));
                        } finally {
                          setBusyIconOp(null);
                        }
                      }}
                      className="text-xs px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5 disabled:opacity-50"
                    >
                      <RotateCcw size={12} />
                      {vi ? "Reset tất cả app" : "Reset All Apps"}
                    </button>
                  </div>
                </div>

                <div className="max-h-72 overflow-y-auto kon-scroll space-y-2 pr-1">
                  {appsLoading && installedApps.length === 0 ? (
                    <div className="text-xs text-[var(--kon-muted)] py-6 text-center">
                      {vi ? "Đang quét danh sách ứng dụng đã cài..." : "Scanning installed apps..."}
                    </div>
                  ) : (
                    installedApps
                      .filter((a) => {
                        const q = appSearch.trim().toLowerCase();
                        if (!q) return true;
                        return (
                          a.name.toLowerCase().includes(q) ||
                          a.publisher.toLowerCase().includes(q)
                        );
                      })
                      .map((app) => {
                        const metaParts = [
                          app.version,
                          app.publisher,
                          app.locations.join(", "),
                        ].filter(Boolean);
                        const isBusy = busyIconOp === app.id;
                        return (
                          <div
                            key={app.id}
                            className="rounded-xl border px-3.5 py-2.5 bg-[var(--kon-bg)]/75 flex items-center justify-between gap-3 transition"
                            style={{
                              borderColor: app.custom_icon
                                ? "var(--kon-accent)"
                                : "var(--kon-border)",
                            }}
                          >
                            <div className="flex items-center gap-3 min-w-0">
                              <div className="w-9 h-9 rounded-lg bg-[var(--kon-surface)] border border-[var(--kon-border)] flex items-center justify-center shrink-0 overflow-hidden p-1">
                                {app.custom_icon && iconThumbs[app.custom_icon] ? (
                                  <img
                                    src={iconThumbs[app.custom_icon]}
                                    alt={app.name}
                                    className="w-full h-full object-contain"
                                  />
                                ) : app.icon_data_url ? (
                                  <img
                                    src={app.icon_data_url}
                                    alt={app.name}
                                    className="w-full h-full object-contain"
                                  />
                                ) : (
                                  <FolderOpen size={18} className="text-[var(--kon-muted)]" />
                                )}
                              </div>
                              <div className="min-w-0">
                                <div className="flex items-center gap-2">
                                  <span className="font-bold text-xs sm:text-sm truncate">
                                    {app.name}
                                  </span>
                                  {app.custom_icon && (
                                    <span
                                      className="text-[10px] font-semibold px-2 py-0.5 rounded-full shrink-0"
                                      style={{
                                        backgroundColor: "var(--kon-accent-soft)",
                                        color: "var(--kon-accent)",
                                      }}
                                    >
                                      {app.custom_icon}
                                    </span>
                                  )}
                                </div>
                                <div className="text-[11px] text-[var(--kon-muted)] truncate">
                                  {metaParts.join("  |  ")}
                                </div>
                              </div>
                            </div>

                            <div className="flex items-center gap-1.5 shrink-0">
                              {app.custom_icon && (
                                <button
                                  disabled={busyIconOp !== null}
                                  onClick={async () => {
                                    playSe("back");
                                    setBusyIconOp(app.id);
                                    try {
                                      await invoke("reset_app_icon", { shortcuts: app.shortcuts });
                                      await refreshInstalledApps();
                                      showToast(
                                        vi
                                          ? `Đã khôi phục icon gốc cho ${app.name}`
                                          : `Restored original icon for ${app.name}`
                                      );
                                    } catch (e) {
                                      showToast(String(e));
                                    } finally {
                                      setBusyIconOp(null);
                                    }
                                  }}
                                  className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1 disabled:opacity-50"
                                  title="Reset"
                                >
                                  <RotateCcw size={12} />
                                  <span>Reset</span>
                                </button>
                              )}
                              <button
                                disabled={busyIconOp !== null}
                                onClick={async () => {
                                  playSe("click");
                                  setBusyIconOp(app.id);
                                  try {
                                    await invoke("apply_app_icon", {
                                      shortcuts: app.shortcuts,
                                      file: selectedIcon,
                                    });
                                    await refreshInstalledApps();
                                    showToast(
                                      vi
                                        ? `Đã gắn ${selectedIcon} cho ${app.name}!`
                                        : `Applied ${selectedIcon} to ${app.name}!`
                                    );
                                  } catch (e) {
                                    showToast(String(e));
                                  } finally {
                                    setBusyIconOp(null);
                                  }
                                }}
                                className="text-xs font-semibold px-3 py-1.5 rounded-xl text-white cursor-pointer flex items-center gap-1.5 disabled:opacity-50"
                                style={{ backgroundColor: "var(--kon-accent)" }}
                              >
                                {iconThumbs[selectedIcon] && (
                                  <img
                                    src={iconThumbs[selectedIcon]}
                                    alt=""
                                    className="w-3.5 h-3.5 object-contain"
                                  />
                                )}
                                <span>
                                  {isBusy
                                    ? "..."
                                    : vi
                                      ? `Áp dụng (${selectedIcon})`
                                      : `Apply (${selectedIcon})`}
                                </span>
                              </button>
                            </div>
                          </div>
                        );
                      })
                  )}
                </div>
              </div>
            </div>
          )}

          {/* VOICES */}
          {tab === "voices" && (
            <VoicesTab vi={vi} voices={assets?.voices || []} playSe={playSe} showToast={showToast} />
          )}

          {/* SETTINGS */}
          {tab === "settings" && (
            <div className="space-y-4 max-w-2xl">
              <div>
                <h2 className="text-xl font-bold">{vi ? "Cài đặt" : "Settings"}</h2>
                <p className="text-xs text-[var(--kon-muted)] mt-0.5">
                  {vi
                    ? "Đổi thư mục data, màu và âm thanh của KonMenu. Trước khi xóa app, hãy bấm Khôi phục tất cả."
                    : "Change the data folder, color and sound of KonMenu. Before removing the app, use Restore All."}
                </p>
              </div>

              <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-4 flex items-center justify-between gap-4">
                <div className="min-w-0">
                  <div className="text-xs font-bold">{vi ? "Thư mục data" : "Data folder"}</div>
                  <div className="text-xs font-mono text-[var(--kon-muted)] break-all mt-1">{assets?.data_dir}</div>
                  <div className="text-xs text-[var(--kon-muted)] leading-relaxed mt-1.5">
                    {vi
                      ? "Thư mục đúng có app, cursor, icon, voice và file KonMenu.idx. Nếu tải nhầm bộ khác, hãy tải lại từ trang gốc."
                      : "The right folder has app, cursor, icon, voice and the file KonMenu.idx. If you got a different pack, download it again from the original page."}
                  </div>
                </div>
                <div className="shrink-0 flex flex-col gap-2">
                  <button
                    onClick={() => {
                      playSe("page");
                      setSetupOpen(true);
                    }}
                    className="shrink-0 text-xs font-semibold px-3.5 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
                  >
                    {vi ? "Đổi thư mục" : "Change folder"}
                  </button>
                  <button
                    onClick={() => {
                      playSe("click");
                      invoke("open_resource_page").catch((e) => showToast(String(e), 6000));
                    }}
                    className="shrink-0 text-xs font-semibold px-3.5 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
                  >
                    {vi ? "Trang tải gốc" : "Original download page"}
                  </button>
                </div>
              </div>

              <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-4 space-y-3">
                <div className="text-xs font-bold">{vi ? "Màu chủ đề" : "Accent Theme"}</div>
                <div className="grid grid-cols-2 sm:grid-cols-3 gap-2.5">
                  {(
                    [
                      { id: "red", label: vi ? "Đỏ Yui" : "Yui Red", color: "#ef4444" },
                      { id: "blue", label: vi ? "Xanh dương Mio" : "Mio Blue", color: "#3b82f6" },
                      { id: "gold", label: vi ? "Vàng Ritsu" : "Ritsu Gold", color: "#e5a00d" },
                      { id: "pink", label: vi ? "Hồng Tsumugi" : "Tsumugi Pink", color: "#ff7aa2" },
                      { id: "purple", label: vi ? "Tím Azusa" : "Azusa Purple", color: "#8b5cf6" },
                      { id: "mint", label: vi ? "Xanh bạc hà Bàn trà" : "Tea Table Mint", color: "#10b981" },
                    ] as const
                  ).map((th) => (
                    <button
                      key={th.id}
                      onClick={() => {
                        playSe("click");
                        saveCfg({ ...cfg, theme: th.id });
                      }}
                      className="flex items-center gap-2.5 px-3.5 py-2.5 rounded-xl border text-xs font-medium cursor-pointer transition"
                      style={{
                        borderColor: cfg.theme === th.id ? th.color : "var(--kon-border)",
                        backgroundColor: cfg.theme === th.id ? "var(--kon-accent-soft)" : undefined,
                      }}
                    >
                      <span className="w-3.5 h-3.5 rounded-full shrink-0" style={{ background: th.color }} />
                      <span className="truncate">{th.label}</span>
                    </button>
                  ))}
                </div>
              </div>

              <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-4 flex items-center justify-between">
                <div>
                  <div className="text-xs font-bold">
                    {vi ? "Âm thanh khi bấm nút" : "Button click sound"}
                  </div>
                  <div className="text-xs text-[var(--kon-muted)]">
                    {vi ? "Bật để nghe tiếng K-ON! khi bấm nút trong app" : "Turn on to hear K-ON! sounds when you click buttons in the app"}
                  </div>
                </div>
                <Toggle
                  checked={cfg.ui_sound}
                  onChange={() => saveCfg({ ...cfg, ui_sound: !cfg.ui_sound })}
                />
              </div>

              <div className="rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] p-4 flex items-center justify-between gap-4">
                <div>
                  <div className="text-xs font-bold">
                    {vi ? "Khôi phục mặc định Windows" : "Restore Windows Defaults"}
                  </div>
                  <div className="text-xs text-[var(--kon-muted)]">
                    {vi
                      ? "Trả lại con trỏ chuột, icon, âm thanh hệ thống và hình nền cũ trước khi gỡ hoặc xóa app"
                      : "Reset cursors, system icons, voices, and backed-up wallpaper before removing the app"}
                  </div>
                </div>
                <button
                  disabled={resettingAll}
                  onClick={async () => {
                    playSe("back");
                    try {
                      if (
                        (await invoke<boolean>("reset_restarts_explorer")) &&
                        !(await confirmExplorerRestart(
                          vi ? "Khôi phục tất cả?" : "Restore everything?",
                          vi ? "Khôi phục" : "Restore"
                        ))
                      )
                        return;
                      setResettingAll(true);
                      const failed = await invoke<StepError[]>("reset_all_windows_defaults");
                      setCfg(await invoke<AppConfig>("get_config"));
                      if (failed.length === 0) {
                        showToast(vi ? "Đã khôi phục mặc định Windows!" : "Windows defaults restored!");
                        return;
                      }
                      const names = failed.map((f) => resetStepLabel(f.step)).join(", ");
                      showToast(
                        vi
                          ? `Chưa khôi phục được: ${names}. ${failed[0].error}`
                          : `Not restored: ${names}. ${failed[0].error}`,
                        8000
                      );
                    } catch (e) {
                      showToast(String(e), 6000);
                    } finally {
                      setResettingAll(false);
                    }
                  }}
                  className="text-xs font-semibold px-3.5 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition shrink-0 disabled:opacity-50 flex items-center gap-1.5"
                >
                  <RotateCcw size={13} />
                  {resettingAll ? "..." : vi ? "Khôi phục tất cả" : "Restore All"}
                </button>
              </div>
            </div>
          )}
        </main>
      </div>

      {/* Bottom Action Bar */}
      <footer className="flex flex-wrap items-center justify-between gap-3 px-5 py-3 bg-[var(--kon-surface)] border-t border-[var(--kon-border)] shrink-0">
        <div className="flex items-center gap-4">
          <button
            onClick={() => {
              playSe("page");
              setTab("clocks");
            }}
            className="flex items-center gap-2 px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
          >
            <span className="font-mono font-bold text-sm tabular-nums">{nowStr}</span>
            <Clock
              size={14}
              style={{ color: activeClock ? "var(--kon-accent)" : "var(--kon-muted)" }}
            />
            <span
              className={`text-xs ${activeClock ? "font-semibold" : "text-[var(--kon-muted)]"}`}
              style={activeClock ? { color: "var(--kon-accent)" } : undefined}
            >
              {activeClock ? activeClock.label : vi ? "Chưa bật Clock" : "Clock Off"}
            </span>
          </button>

          <div
            className="flex items-center gap-2"
            title={
              vi
                ? "KonMenu tự mở và nằm sẵn ở khay cạnh đồng hồ. Cần bật để nghe giọng chào lúc mở máy."
                : "KonMenu opens by itself in the tray. Keep this on to hear the voice when Windows starts."
            }
          >
            <Power size={16} className="text-[var(--kon-muted)]" />
            <span className="text-xs font-medium">{vi ? "Tự mở khi bật máy" : "Open with Windows"}</span>
            <Toggle checked={autostart} onChange={toggleAutostart} />
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={handleStopAll}
            className="text-xs font-semibold px-4 py-2 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer transition"
          >
            {vi ? "Tắt hết" : "Stop All"}
          </button>
          <button
            onClick={handleLaunchAll}
            className="text-xs font-semibold px-5 py-2 rounded-xl text-white shadow-xs hover:opacity-90 cursor-pointer transition"
            style={{ backgroundColor: "var(--kon-accent)" }}
          >
            {vi ? "Bật tất cả" : "Launch All"}
          </button>
        </div>
      </footer>

        </>
      )}

      {confirmState && <ConfirmDialog state={confirmState} cancelLabel={vi ? "Hủy" : "Cancel"} />}

      {/* Full-size Wallpaper Desktop Preview Modal */}
      {wpPreviewOpen && (
        <div
          onClick={() => setWpPreviewOpen(false)}
          className="fixed inset-0 z-50 bg-black/75 backdrop-blur-xs flex flex-col items-center justify-center p-5 gap-3"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 rounded-2xl bg-[var(--kon-surface)] text-[var(--kon-text)] shadow-lg"
          >
            <div className="flex items-center gap-2">
              <span className="font-mono font-bold text-sm">wp{wpSelected}</span>
              <span className="text-xs text-[var(--kon-muted)]">({wpRes}px • {wpStyle.toUpperCase()})</span>
            </div>
            <div className="flex items-center gap-2">
              <select
                value={wpRes}
                onChange={(e) => setWpRes(e.target.value)}
                className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)]"
              >
                <option value="1920">1920px (HD)</option>
                <option value="1280">1280px</option>
                <option value="1024">1024px</option>
                <option value="800">800px</option>
              </select>
              <select
                value={wpStyle}
                onChange={(e) => setWpStyle(e.target.value)}
                className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)]"
              >
                <option value="fill">{vi ? "Lấp đầy" : "Fill"}</option>
                <option value="fit">{vi ? "Vừa khung" : "Fit"}</option>
                <option value="stretch">{vi ? "Kéo giãn" : "Stretch"}</option>
                <option value="center">{vi ? "Căn giữa" : "Center"}</option>
              </select>
              <button
                disabled={wpLoading}
                onClick={async () => {
                  playSe("click");
                  setWpLoading(true);
                  try {
                    await invoke("apply_wallpaper", {
                      id: wpSelected,
                      resolution: wpRes,
                      style: wpStyle,
                    });
                    showToast(
                      vi
                        ? `Đã đặt hình nền wp${wpSelected} (${wpRes}px)!`
                        : `Applied wallpaper wp${wpSelected} (${wpRes}px)!`
                    );
                  } catch (e) {
                    showToast(String(e));
                  } finally {
                    setWpLoading(false);
                  }
                }}
                className="text-xs font-semibold px-3.5 py-1.5 rounded-xl text-white cursor-pointer disabled:opacity-50"
                style={{ backgroundColor: "var(--kon-accent)" }}
              >
                {wpLoading ? "..." : vi ? "Đặt làm hình nền" : "Set Wallpaper"}
              </button>
              <button
                onClick={async () => {
                  playSe("back");
                  try {
                    const name = await invoke<string>("reset_wallpaper");
                    showToast(
                      vi ? `Đã khôi phục hình nền cũ (${name})` : `Restored wallpaper (${name})`
                    );
                  } catch (e) {
                    showToast(String(e));
                  }
                }}
                className="text-xs font-medium px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1.5"
              >
                <RotateCcw size={13} />
                {vi ? "Nền cũ" : "Restore"}
              </button>
              <button
                onClick={() => setWpPreviewOpen(false)}
                className="w-7 h-7 rounded-full bg-[var(--kon-bg)] hover:bg-[var(--kon-accent-soft)] flex items-center justify-center cursor-pointer"
              >
                <X size={14} />
              </button>
            </div>
          </div>

          <div
            onClick={(e) => e.stopPropagation()}
            className="relative w-full max-w-4xl aspect-video rounded-2xl overflow-hidden bg-[#18181d] border-4 border-[#2f2523] shadow-2xl flex items-center justify-center"
          >
            {wpFullSrc ? (
              <img src={wpFullSrc} alt={`wp${wpSelected}`} className={wpImgStyleClass} />
            ) : (
              <span className="text-xs text-white/70">{vi ? "Đang tải..." : "Loading..."}</span>
            )}
            {/* Simulated Desktop Icons & Windows Taskbar */}
            <div className="absolute top-4 left-4 flex flex-col gap-3 pointer-events-none opacity-85">
              <div className="flex flex-col items-center gap-0.5">
                <div className="w-7 h-7 rounded-md bg-white/25 border border-white/40" />
                <span className="text-[9px] text-white drop-shadow">This PC</span>
              </div>
              <div className="flex flex-col items-center gap-0.5">
                <div className="w-7 h-7 rounded-md bg-white/25 border border-white/40" />
                <span className="text-[9px] text-white drop-shadow">{vi ? "Thùng rác" : "Recycle Bin"}</span>
              </div>
            </div>
            <div className="absolute inset-x-0 bottom-0 h-7 bg-black/60 backdrop-blur-sm border-t border-white/15 flex items-center justify-between px-4 pointer-events-none">
              <div className="w-12" />
              <div className="flex items-center gap-2">
                <span className="w-3.5 h-3.5 rounded-xs bg-sky-400" />
                <span className="w-3.5 h-3.5 rounded-xs bg-white/60" />
                <span className="w-3.5 h-3.5 rounded-xs bg-pink-400" />
              </div>
              <span className="text-[11px] font-mono text-white/90">{nowStr}</span>
            </div>

            {/* Prev / Next arrows */}
            {assets && assets.wallpapers.indexOf(wpSelected) > 0 && (
              <button
                onClick={() => {
                  const idx = assets.wallpapers.indexOf(wpSelected);
                  if (idx > 0) setWpSelected(assets.wallpapers[idx - 1]);
                }}
                className="absolute left-3 top-1/2 -translate-y-1/2 w-9 h-9 rounded-full bg-black/55 hover:bg-black/80 text-white flex items-center justify-center cursor-pointer transition"
              >
                <ChevronLeft size={18} />
              </button>
            )}
            {assets && assets.wallpapers.indexOf(wpSelected) < assets.wallpapers.length - 1 && (
              <button
                onClick={() => {
                  const idx = assets.wallpapers.indexOf(wpSelected);
                  if (idx < assets.wallpapers.length - 1) setWpSelected(assets.wallpapers[idx + 1]);
                }}
                className="absolute right-3 top-1/2 -translate-y-1/2 w-9 h-9 rounded-full bg-black/55 hover:bg-black/80 text-white flex items-center justify-center cursor-pointer transition"
              >
                <ChevronRight size={18} />
              </button>
            )}
          </div>
        </div>
      )}

      {/* Toast */}
      {toast && (
        <div className="fixed bottom-16 right-5 z-50 max-w-md break-words px-4 py-2 rounded-xl bg-[var(--kon-text)] text-white text-xs font-medium shadow-lg">
          {toast}
        </div>
      )}
    </div>
  );
}
