import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, RotateCcw } from "lucide-react";
import { AppConfig, Ask, FolderIconItem } from "./types";

/** Icon of single folders the user picks (the "Folder" system target changes every other folder). */
export function FolderIcons({
  vi,
  selectedIcon,
  iconThumbs,
  refreshKey,
  ask,
  playSe,
  showToast,
}: {
  vi: boolean;
  selectedIcon: string;
  iconThumbs: Record<string, string>;
  /** Changes when the general Folder icon was applied, which can also reset these folders */
  refreshKey: number;
  ask: Ask;
  playSe: (name: "click" | "back" | "page") => void;
  showToast: (msg: string, durationMs?: number) => void;
}) {
  const [items, setItems] = useState<FolderIconItem[]>([]);
  const [busy, setBusy] = useState(false);

  const refresh = () => invoke<FolderIconItem[]>("list_folder_icons").then(setItems);

  useEffect(() => {
    refresh().catch((e) => showToast(String(e), 6000));
  }, [refreshKey]);

  /** `action` returns the message to show, or null when the user cancelled. */
  const run = async (action: () => Promise<string | null>) => {
    setBusy(true);
    try {
      const done = await action();
      await refresh();
      if (done) showToast(done);
    } catch (e) {
      showToast(String(e), 6000);
    } finally {
      setBusy(false);
    }
  };

  const generalIcon = () => invoke<AppConfig>("get_config").then((c) => c.applied_icons?.folder);

  /** Warns when the folder already has its own icon, or when the general icon would no longer apply to it. */
  const confirmApply = async (path: string) => {
    const [own, general] = await Promise.all([
      invoke<string | null>("get_folder_icon", { path }),
      generalIcon(),
    ]);
    const mine = items.find((i) => i.path.toLowerCase() === path.toLowerCase());
    const notes: string[] = [];
    if (own)
      notes.push(
        mine
          ? vi
            ? `Thư mục này đang có icon riêng ${mine.icon}. Icon đó sẽ được thay bằng ${selectedIcon}.`
            : `This folder already has its own icon, ${mine.icon}. It will be replaced with ${selectedIcon}.`
          : vi
            ? `Thư mục này đã gắn sẵn một icon khác. Icon đó sẽ được thay bằng ${selectedIcon}, và lưu lại để Reset.`
            : `This folder already has another icon. It will be replaced with ${selectedIcon} and kept for Reset.`
      );
    if (general)
      notes.push(
        vi
          ? `Bạn đang dùng icon chung ${general} cho mọi thư mục. Riêng thư mục này sẽ hiện ${selectedIcon} thay cho icon chung.`
          : `You use the general icon ${general} for every folder. This folder will show ${selectedIcon} instead.`
      );
    if (notes.length === 0) return true;
    const answer = await ask({
      title: vi ? "Gắn icon riêng cho thư mục này?" : "Give this folder its own icon?",
      body: [path, ...notes].join("\n\n"),
      action: vi ? `Gắn ${selectedIcon}` : `Use ${selectedIcon}`,
    });
    return answer === "ok";
  };

  const apply = (getPath: () => Promise<string | null>) => {
    playSe("click");
    run(async () => {
      const path = await getPath();
      if (!path || !(await confirmApply(path))) return null;
      await invoke("apply_folder_icon", { path, file: selectedIcon });
      return vi ? `Đã gắn ${selectedIcon} cho ${path}` : `Applied ${selectedIcon} to ${path}`;
    });
  };

  const reset = (item: FolderIconItem) => {
    playSe("back");
    run(async () => {
      await invoke("reset_folder_icon", { path: item.path });
      return vi ? `Đã khôi phục icon gốc của ${item.path}` : `Restored the original icon of ${item.path}`;
    });
  };

  return (
    <div className="rounded-2xl bg-[var(--kon-surface)]/95 border border-[var(--kon-border)] p-4 space-y-3 shadow-xs">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-bold">
            {vi ? "Đổi icon cho thư mục tự chọn" : "Change the Icon of a Chosen Folder"}
          </h3>
          <p className="text-xs text-[var(--kon-muted)] mt-0.5">
            {vi
              ? "Chỉ thư mục bạn chọn đổi icon, và icon này được ưu tiên hơn icon của Tất cả thư mục."
              : "Only the folder you choose changes. Its icon takes priority over the All Folders icon."}
          </p>
        </div>
        <button
          disabled={busy}
          onClick={() =>
            apply(() =>
              invoke<string | null>("pick_folder", {
                title: vi ? "Chọn thư mục cần đổi icon" : "Choose the folder to change",
              })
            )
          }
          className="text-xs font-semibold px-3.5 py-1.5 rounded-xl text-white cursor-pointer disabled:opacity-50"
          style={{ backgroundColor: "var(--kon-accent)" }}
        >
          {vi ? `Chọn thư mục để gắn ${selectedIcon}` : `Choose a folder for ${selectedIcon}`}
        </button>
      </div>

      {items.map((item) => (
        <div
          key={item.path}
          className="rounded-xl border border-[var(--kon-accent)] px-3.5 py-2 bg-[var(--kon-bg)]/75 flex items-center justify-between gap-3"
        >
          <div className="flex items-center gap-3 min-w-0">
            {iconThumbs[item.icon] ? (
              <img src={iconThumbs[item.icon]} alt={item.icon} className="w-7 h-7 object-contain shrink-0" />
            ) : (
              <FolderOpen size={18} className="text-[var(--kon-muted)] shrink-0" />
            )}
            <span className="text-xs truncate" title={item.path}>
              {item.path}
            </span>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              disabled={busy}
              onClick={() => reset(item)}
              aria-label={`Reset ${item.path}`}
              className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1 disabled:opacity-50"
            >
              <RotateCcw size={12} />
              Reset
            </button>
            {item.icon !== selectedIcon && (
              <button
                disabled={busy}
                onClick={() => apply(async () => item.path)}
                className="text-xs font-semibold px-3 py-1.5 rounded-xl text-white cursor-pointer disabled:opacity-50"
                style={{ backgroundColor: "var(--kon-accent)" }}
              >
                {vi ? `Đổi sang ${selectedIcon}` : `Use ${selectedIcon}`}
              </button>
            )}
          </div>
        </div>
      ))}
    </div>
  );
}
