import { ReactNode, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Bell, Play, RotateCcw } from "lucide-react";
import { AppConfig, NotifyAppItem, SOUND_EVENTS } from "./types";

/** Windows' own pop-up sound: used by every app that has no voice of its own. */
const NOTIFY_EVENT = "Notification.Default";
const CHARACTERS = ["all", "yui", "mio", "ritsu", "tsumugi", "azusa"];

/** Apps that play their own sound, which only the app's own settings can turn off. */
function ownSoundHint(id: string, vi: boolean): string | null {
  const key = id.toLowerCase();
  if (key.includes("discord"))
    return vi
      ? "Tắt tiếng riêng một lần trong Discord: User Settings > Notifications > Sounds, tắt Message."
      : "Turn off Discord's own sound once: User Settings > Notifications > Sounds, switch off Message.";
  if (key.includes("zalo"))
    return vi
      ? "Tắt tiếng riêng một lần trong Zalo: Cài đặt > Thông báo, tắt phát âm thanh khi có tin nhắn."
      : "Turn off Zalo's own sound once: Settings > Notifications, switch off the message sound.";
  return null;
}

/** The voice list assigns to whatever is chosen above it: a Windows event, or an app for notifications. */
export function VoicesTab({
  vi,
  voices,
  playSe,
  showToast,
}: {
  vi: boolean;
  voices: string[];
  playSe: (name: "click" | "back" | "page") => void;
  showToast: (msg: string, durationMs?: number) => void;
}) {
  const [eventId, setEventId] = useState(SOUND_EVENTS[0].id);
  const [appId, setAppId] = useState<string | null>(null); // null = all apps
  const [character, setCharacter] = useState("all");
  const [eventVoices, setEventVoices] = useState<Record<string, string>>({});
  const [apps, setApps] = useState<NotifyAppItem[] | null>(null);
  const [busy, setBusy] = useState(false);

  const loadEventVoices = () =>
    invoke<AppConfig>("get_config").then((c) => setEventVoices(c.applied_voices ?? {}));
  const loadApps = () => invoke<NotifyAppItem[]>("list_notify_apps").then(setApps);

  useEffect(() => {
    loadEventVoices().catch((e) => showToast(String(e), 6000));
    loadApps().catch((e) => {
      setApps([]);
      showToast(String(e), 6000);
    });
  }, []);

  const forNotifications = eventId === NOTIFY_EVENT;
  const app = forNotifications ? apps?.find((a) => a.id === appId) : undefined;
  const event = SOUND_EVENTS.find((e) => e.id === eventId)!;
  const allAppsName = vi ? "Tất cả ứng dụng" : "All apps";
  const targetName = app ? app.name : forNotifications ? allAppsName : vi ? event.labelVi : event.labelEn;
  const generalVoice = eventVoices[NOTIFY_EVENT];
  const currentVoice = app ? app.voice : eventVoices[eventId];
  const defaultSound = vi ? "Tiếng mặc định" : "Default sound";

  const run = async (sound: "click" | "back", action: () => Promise<unknown>, done: string) => {
    playSe(sound);
    setBusy(true);
    try {
      await action();
      showToast(done);
    } catch (e) {
      showToast(String(e), 6000);
    } finally {
      await loadEventVoices().catch(() => {});
      setBusy(false);
    }
  };

  const setAppVoice = async (id: string, file: string | null) => {
    await invoke("set_app_voice", { appId: id, file });
    setApps((prev) => prev && prev.map((a) => (a.id === id ? { ...a, voice: file } : a)));
  };

  const assign = (file: string) =>
    run(
      "click",
      () => (app ? setAppVoice(app.id, file) : invoke("assign_system_voice", { eventId, file })),
      vi ? `Đã gán ${file} cho ${targetName}` : `Assigned ${file} to ${targetName}`
    );

  const restored = (name: string) =>
    vi ? `Đã trả lại tiếng gốc cho ${name}` : `Restored the original sound for ${name}`;

  const resetTarget = () =>
    run(
      "back",
      async () => {
        await invoke("reset_system_voice", { eventId });
        if (!forNotifications) return;
        for (const a of apps ?? []) if (a.voice) await setAppVoice(a.id, null);
      },
      forNotifications
        ? vi
          ? "Đã trả lại tiếng thông báo gốc cho mọi ứng dụng"
          : "Restored the notification sound of every app"
        : restored(targetName)
    );

  const appRow = (
    id: string | null,
    name: string,
    icon: ReactNode,
    voice: string | null | undefined,
    notes: (string | null)[],
    onReset: () => void
  ) => {
    const selected = (app?.id ?? null) === id;
    return (
      <div
        key={id ?? "all"}
        className="rounded-xl border flex items-center gap-2 pr-3"
        style={{
          borderColor: selected ? "var(--kon-accent)" : "var(--kon-border)",
          backgroundColor: selected ? "var(--kon-accent-soft)" : "var(--kon-bg)",
        }}
      >
        <button
          aria-pressed={selected}
          onClick={() => {
            playSe("click");
            setAppId(id);
          }}
          className="flex-1 min-w-0 flex items-center gap-3 px-3.5 py-2.5 text-left cursor-pointer"
        >
          <span className="w-9 h-9 rounded-lg bg-[var(--kon-surface)] border border-[var(--kon-border)] flex items-center justify-center shrink-0 overflow-hidden p-1">
            {icon}
          </span>
          <span className="min-w-0">
            <span className="block font-bold text-xs sm:text-sm truncate">{name}</span>
            <span className="block text-[11px] text-[var(--kon-muted)]">
              {voice ??
                (id && generalVoice
                  ? vi
                    ? `Theo giọng chung: ${generalVoice}`
                    : `Same as all apps: ${generalVoice}`
                  : defaultSound)}
            </span>
            {notes.filter(Boolean).map((n) => (
              <span key={n} className="block text-[11px] text-[var(--kon-text)]">
                {n}
              </span>
            ))}
          </span>
        </button>
        {voice && (
          <button
            disabled={busy}
            onClick={onReset}
            aria-label={`Reset ${name}`}
            className="text-xs px-2.5 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer flex items-center gap-1 shrink-0 disabled:opacity-50"
          >
            <RotateCcw size={12} />
            Reset
          </button>
        )}
      </div>
    );
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <h2 className="text-xl font-bold">
            {vi ? `Giọng nói nhân vật (${voices.length} giọng)` : `Character Voices (${voices.length})`}
          </h2>
          <p className="text-xs text-[var(--kon-muted)] mt-0.5">
            {vi
              ? "Bấm ▶ để nghe thử. Chọn âm thanh cần đổi ở ô bên phải, rồi bấm Gán."
              : "Click ▶ to listen. Choose a sound in the box on the right, then click Set on a voice."}
          </p>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <select
            aria-label={vi ? "Mục cần đổi giọng" : "Sound to change"}
            value={eventId}
            onChange={(e) => setEventId(e.target.value)}
            className="text-xs px-2.5 py-1.5 w-52 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)]"
          >
            {SOUND_EVENTS.map((ev) => (
              <option key={ev.id} value={ev.id}>
                {vi ? ev.labelVi : ev.labelEn}
              </option>
            ))}
          </select>
          <button
            disabled={busy}
            onClick={resetTarget}
            className="text-xs px-3 py-1.5 rounded-xl border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer disabled:opacity-50"
          >
            Reset
          </button>
        </div>
      </div>

      {forNotifications && (
        <div className="rounded-2xl bg-[var(--kon-surface)]/95 border border-[var(--kon-border)] p-4 space-y-3 shadow-xs">
          <div>
            <h3 className="text-sm font-bold">
              {vi ? "Giọng thông báo cho từng ứng dụng" : "Notification Voice per App"}
            </h3>
            <p className="text-xs text-[var(--kon-muted)] mt-0.5">
              {vi
                ? "Bấm chọn ứng dụng, rồi bấm Gán ở giọng bên dưới. Giọng riêng của ứng dụng chỉ phát khi KonMenu đang chạy, kể cả khi thu xuống khay."
                : "Pick an app, then click Set on a voice below. An app's own voice only plays while KonMenu is running, even if only in the tray."}
            </p>
          </div>
          <div className="max-h-52 overflow-y-auto kon-scroll space-y-2 pr-1">
            {appRow(
              null,
              allAppsName,
              <Bell size={18} className="text-[var(--kon-accent)]" />,
              generalVoice,
              [],
              () => run("back", () => invoke("reset_system_voice", { eventId: NOTIFY_EVENT }), restored(allAppsName))
            )}
            {apps?.map((a) =>
              appRow(
                a.id,
                a.name,
                a.icon_data_url ? (
                  <img src={a.icon_data_url} alt="" className="w-full h-full object-contain" />
                ) : (
                  <Bell size={18} className="text-[var(--kon-muted)]" />
                ),
                a.voice,
                [
                  a.voice ? ownSoundHint(a.id, vi) : null,
                  a.seen
                    ? null
                    : vi
                      ? "Chưa thấy thông báo nào của ứng dụng này trong Windows, nên có thể KonMenu không nhận ra."
                      : "Windows has no notification from this app yet, so KonMenu may not detect it.",
                ],
                () => run("back", () => setAppVoice(a.id, null), restored(a.name))
              )
            )}
            {!apps && (
              <div className="text-xs text-[var(--kon-muted)] py-4 text-center">
                {vi ? "Đang tìm ứng dụng có thông báo..." : "Looking for apps with notifications..."}
              </div>
            )}
          </div>
        </div>
      )}

      <div className="flex flex-wrap items-center gap-1.5">
        {CHARACTERS.map((ch) => {
          const active = character === ch;
          return (
            <button
              key={ch}
              aria-pressed={active}
              onClick={() => setCharacter(ch)}
              className="text-xs font-semibold px-3 py-1.5 rounded-full cursor-pointer capitalize transition"
              style={{
                backgroundColor: active ? "var(--kon-accent)" : "var(--kon-surface)",
                color: active ? "#fff" : "var(--kon-text)",
                border: active ? "1px solid transparent" : "1px solid var(--kon-border)",
              }}
            >
              {ch}
            </button>
          );
        })}
      </div>
      <p className="text-xs text-[var(--kon-muted)]">
        {vi ? `${targetName} đang dùng: ` : `${targetName} uses: `}
        {currentVoice ?? defaultSound}
      </p>
      {eventId === "WindowsLogon" && (
        <p className="text-xs text-[var(--kon-muted)]">
          {vi
            ? "KonMenu tự phát giọng này khi nó mở cùng Windows, vài giây sau khi bạn đăng nhập. Mở KonMenu bằng tay thì không phát."
            : "KonMenu plays this voice when it starts with Windows, a few seconds after you sign in. Opening KonMenu yourself does not play it."}
        </p>
      )}
      {eventId === "SystemExit" && (
        <p className="text-xs text-[var(--kon-muted)]">
          {vi
            ? "KonMenu tự phát giọng này khi bạn tắt hoặc khởi động lại máy, nên KonMenu phải đang chạy (kể cả khi thu xuống khay)."
            : "KonMenu plays this voice when you shut down or restart, so it must be running (the tray is fine)."}
        </p>
      )}

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
        {voices
          .filter((v) => character === "all" || v.toLowerCase().startsWith(character))
          .map((file) => {
            const inUse = file === currentVoice;
            return (
              <div
                key={file}
                className="rounded-xl border px-3 py-2 flex items-center justify-between gap-2"
                style={{
                  borderColor: inUse ? "var(--kon-accent)" : "var(--kon-border)",
                  backgroundColor: inUse ? "var(--kon-accent-soft)" : "var(--kon-surface)",
                }}
              >
                <span className="font-mono text-xs truncate">{file}</span>
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    onClick={() => invoke("play_voice", { file }).catch((e) => showToast(String(e)))}
                    className="p-1.5 rounded-lg bg-[var(--kon-accent-soft)] text-[var(--kon-accent)] cursor-pointer"
                    title={vi ? "Nghe thử" : "Play"}
                  >
                    <Play size={13} />
                  </button>
                  <button
                    disabled={busy}
                    onClick={() => assign(file)}
                    title={vi ? `Gán cho ${targetName}` : `Set for ${targetName}`}
                    className="text-[11px] font-medium px-2 py-1 rounded-lg border border-[var(--kon-border)] bg-[var(--kon-surface)] hover:border-[var(--kon-accent)] cursor-pointer disabled:opacity-50"
                  >
                    {vi ? "Gán" : "Set"}
                  </button>
                </div>
              </div>
            );
          })}
      </div>
    </div>
  );
}
