import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CircleCheck, ExternalLink, FolderOpen } from "lucide-react";
import { AssetList } from "./types";

const BUTTON =
  "inline-flex items-center gap-2 text-sm font-semibold px-4 py-2.5 rounded-xl border cursor-pointer transition disabled:opacity-50 disabled:cursor-default";
const PLAIN = `${BUTTON} border-[var(--kon-border)] bg-[var(--kon-bg)] hover:border-[var(--kon-accent)]`;
const PRIMARY = `${BUTTON} border-transparent bg-[var(--kon-accent)] text-white hover:opacity-90`;

/** Shown instead of the tabs until KonMenu has a K-ON! data folder to work with. */
export function DataSetup({
  vi,
  assets,
  onChosen,
  onStart,
}: {
  vi: boolean;
  assets: AssetList;
  onChosen: () => Promise<void>;
  onStart: () => void;
}) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  /** The backend answers with a code, so the text follows the language button */
  const errorText = (code: string) => {
    if (code.startsWith("missing:")) {
      const parts = code.slice("missing:".length);
      return vi
        ? `Thư mục này còn thiếu: ${parts}. Hãy giải nén lại cho đủ rồi chọn lại.`
        : `This folder is missing: ${parts}. Unpack all the files again, then choose it again.`;
    }
    if (code === "zip")
      return vi
        ? "Bạn cần giải nén file zip trước, rồi chọn thư mục data bên trong."
        : "Unpack the zip first, then choose the data folder inside it.";
    if (code === "not_found")
      return vi
        ? "Đây không phải bộ K-ON!: không thấy thư mục app và file KonMenu.idx. Hãy chọn thư mục data đã giải nén."
        : "This is not the K-ON! pack: there is no app folder or KonMenu.idx. Choose the unpacked data folder.";
    return code;
  };

  const choose = async () => {
    setBusy(true);
    try {
      const path = await invoke<string | null>("pick_folder", {
        title: vi ? "Chọn thư mục data của K-ON!" : "Choose the K-ON! data folder",
      });
      if (!path) return;
      setError(null);
      await invoke("choose_data_dir", { path });
      await onChosen();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const chooseButton = (className: string, label: string) => (
    <button disabled={busy} onClick={choose} className={className}>
      <FolderOpen size={16} />
      {label}
    </button>
  );

  const alert = error && (
    <p role="alert" className="text-sm leading-relaxed rounded-xl px-3.5 py-2.5 bg-red-50 text-red-800 border border-red-200">
      {errorText(error)}
    </p>
  );

  const counts = vi
    ? `${assets.mascots.length} nhân vật, ${assets.clocks.length} đồng hồ, ${assets.wallpapers.length} hình nền, ${assets.icons.length} icon, ${assets.voices.length} giọng nói`
    : `${assets.mascots.length} mascots, ${assets.clocks.length} clocks, ${assets.wallpapers.length} wallpapers, ${assets.icons.length} icons, ${assets.voices.length} voices`;

  return (
    <main className="flex-1 min-h-0 overflow-y-auto kon-scroll kon-music-bg flex p-6">
      <section className="m-auto w-full max-w-lg rounded-2xl bg-[var(--kon-surface)] border border-[var(--kon-border)] shadow-xs p-6 space-y-4">
        {assets.valid ? (
          <>
            <div className="flex items-center gap-2.5">
              <CircleCheck size={24} className="text-emerald-600 shrink-0" />
              <h2 className="text-xl font-bold">{vi ? "Đã đấu xong, KonMenu dùng được rồi" : "Connected. KonMenu is ready to use"}</h2>
            </div>
            <p className="text-sm text-[var(--kon-muted)]">{counts}</p>
            <p className="text-xs font-mono break-all">{assets.data_dir}</p>
            <p className="text-sm text-[var(--kon-muted)] leading-relaxed">
              {vi
                ? "Hãy giữ thư mục này ở yên chỗ cũ, vì KonMenu dùng trực tiếp các file trong đó."
                : "Keep this folder where it is: KonMenu uses its files directly."}
            </p>
            {alert}
            <div className="flex flex-wrap gap-2">
              <button disabled={busy} onClick={onStart} className={PRIMARY}>
                {vi ? "Bắt đầu dùng" : "Start"}
              </button>
              {chooseButton(PLAIN, vi ? "Đổi thư mục" : "Change folder")}
            </div>
          </>
        ) : (
          <>
            <h2 className="text-xl font-bold">
              {assets.data_dir_lost
                ? vi
                  ? "Không tìm thấy thư mục data"
                  : "Data folder not found"
                : vi
                  ? "Chọn thư mục tài nguyên K-ON!"
                  : "Choose the K-ON! resource folder"}
            </h2>
            <p className="text-sm text-[var(--kon-muted)] leading-relaxed break-words">
              {assets.data_dir_lost
                ? vi
                  ? `Tài nguyên K-ON! không còn đủ ở ${assets.data_dir}. Hãy chọn lại chỗ mới.`
                  : `The K-ON! resources are no longer complete at ${assets.data_dir}. Choose their new place.`
                : vi
                  ? "KonMenu cần thư mục data chứa nhân vật, đồng hồ, icon và giọng nói. Bạn chỉ cần chọn một lần."
                  : "KonMenu needs the data folder with the mascots, clocks, icons and voices. You only choose it once."}
            </p>
            <p className="text-sm text-[var(--kon-muted)] leading-relaxed">
              {vi
                ? "Chưa có? Bấm Trang tải tài nguyên, tải bộ K-ON! về và giải nén ra, rồi quay lại chọn thư mục đó."
                : "Don't have it? Open the resource download page, download the K-ON! pack, unpack it, then choose that folder here."}
            </p>
            {alert}
            <div className="flex flex-wrap gap-2">
              {chooseButton(PRIMARY, vi ? "Chọn thư mục data" : "Choose data folder")}
              <button
                onClick={() => invoke("open_resource_page").catch((e) => setError(String(e)))}
                className={PLAIN}
              >
                <ExternalLink size={16} />
                {vi ? "Trang tải tài nguyên" : "Resource download page"}
              </button>
            </div>
          </>
        )}
      </section>
    </main>
  );
}
