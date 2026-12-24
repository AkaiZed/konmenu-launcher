# KonMenu Launcher

> A modern, bilingual (Vietnamese / English) launcher for the 2009 *K-ON! Desktop Accessory* on Windows.
> Launcher song ngữ Việt – Anh, giao diện mới cho bộ *K-ON! Desktop Accessory* (2009) trên Windows.

![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-2021-000000?logo=rust)
![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)
![Platform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6)

[Tiếng Việt](#tiếng-việt) · [English](#english) · [Development](#development) · [Credits](#credits)

> [!IMPORTANT]
> This repository contains only the launcher source code. The original assets (`app/`, `cursor/`, `icon/`, `voice/`, `KonMenu.idx`) belong to **Kyoto Animation / TBS** and are **not** included.

## Tiếng Việt

### Tính năng

| Mục | Chức năng |
| --- | --- |
| Mascots | Bật / tắt từng nhân vật, hoặc bật và dừng tất cả |
| Clocks, Calendar | Bật / tắt đồng hồ và lịch trên màn hình |
| Wallpapers | Xem trước và đặt hình nền |
| Cursors | Áp dụng bộ con trỏ chuột |
| Icons | Đổi icon hệ thống, icon chung cho mọi thư mục, icon riêng cho thư mục tự chọn và icon ứng dụng đã cài; mỗi mục có nút Reset |
| Voices | Nghe thử, gán giọng nói cho âm thanh hệ thống và thông báo của từng ứng dụng |
| Thanh dưới | Tự mở khi bật máy, bật / tắt tất cả nhân vật |
| Settings | Thư mục data, màu chủ đề, âm thanh nút bấm, khôi phục mặc định Windows |

### Cài đặt

1. **Cài đặt KonMenu Launcher:**
   Tải **`KonMenu-Setup-0.1.0.exe`** tại mục [Releases](https://github.com/AkaiZed/konmenu-launcher/releases/latest) và chạy file cài đặt, chọn thư mục muốn cài rồi bấm **Cài đặt**.
   *(Nếu Windows hiện cảnh báo "Windows protected your PC", bấm **More info** → **Run anyway**.)*
2. **Tải bộ tài nguyên K-ON! (bắt buộc để app hoạt động):**
   Mở link [Google Drive](https://drive.google.com/drive/folders/1uLDx1eqEPVoQiN1UJSK5XmsZh_AsP-pm?usp=drive_link) *(hoặc bấm nút **Trang tải tài nguyên** ngay trong app)*, tải bộ tài nguyên về và giải nén ra một thư mục cố định.
3. **Chọn thư mục tài nguyên trong app:**
   Mở **KonMenu** → ở màn hình đầu tiên, bấm **Chọn thư mục data** → chọn thư mục vừa giải nén ở Bước 2. App kiểm tra đủ file và báo sẵn sàng là dùng được ngay.

Thư mục data đúng có dạng:

```text
data/                  tên thư mục có thể khác, ví dụ k-on_dta
├── app/
├── cursor/
├── icon/
├── voice/
└── KonMenu.idx
```

Hãy giữ thư mục này ở yên một chỗ. Nếu dời đi, KonMenu sẽ hỏi lại chỗ mới.

> [!NOTE]
> Các chương trình gốc năm 2009 có menu chuột phải tiếng Nhật, dễ bị lỗi chữ trên Windows không dùng tiếng Nhật. Bàn trà gốc còn tự thêm icon ở khay, và công tắc hoạt ảnh thành viên chỉ có tác dụng sau khi chạy `scripts/patch_mascot_table.py`.

> [!WARNING]
> Trước khi gỡ hoặc xóa ứng dụng, hãy vào **Cài đặt → Khôi phục mặc định Windows**. Nếu bỏ qua, Windows vẫn trỏ tới con trỏ chuột, icon và âm thanh đã bị xóa.

## English

### Features

- Toggle mascots, clocks and the calendar, or start and stop all mascots at once
- Preview and apply wallpapers and cursor sets
- Replace system icons, the general icon of every folder, the icon of a single folder you choose, and the icons of installed apps, each with its own Reset
- Preview voices and assign them to system sounds or per-app notifications
- Open KonMenu in the tray when Windows starts
- Restore all Windows defaults from one button

### Setup

1. **Install KonMenu Launcher:**
   Download **`KonMenu-Setup-0.1.0.exe`** from [Releases](https://github.com/AkaiZed/konmenu-launcher/releases/latest), run it, choose where to install, and click **Install**.
   *(If Windows shows "Windows protected your PC", click **More info** → **Run anyway**.)*
2. **Download the K-ON! resource pack (required):**
   Open [Google Drive](https://drive.google.com/drive/folders/1uLDx1eqEPVoQiN1UJSK5XmsZh_AsP-pm?usp=drive_link) *(or click **Resource download page** inside the app)*, download the pack, and unpack it to a permanent folder.
3. **Select the data folder in the app:**
   Open **KonMenu** → on the first screen, click **Choose data folder** → select the folder you unpacked in Step 2. Once KonMenu verifies the files, it is ready to use.

The original 2009 programs have Japanese right-click menus, which may look garbled on a non-Japanese Windows. The original tea table also adds its own tray icon, and the member animation switch only works after running `scripts/patch_mascot_table.py`.

Keep that folder where it is; if you move it, KonMenu asks for the new place. Before removing the app, run **Settings → Restore Windows Defaults** so Windows does not keep pointing at deleted files.

## Development

Requirements:

- Node.js 20+
- Rust `stable-x86_64-pc-windows-msvc` with Visual Studio C++ Build Tools and a Windows SDK
- WebView2 Runtime (included with Windows 11 and most Windows 10 installs)

```powershell
npm install
npm run tauri dev      # development
npm run tauri build    # release build
npm run package        # release build + release/KonMenu-Setup-<version>.exe
```

The installer holds the launcher only, never the K-ON! assets. It is compiled with the C# compiler included in Windows, so no extra tools are needed. During development, a `data/` folder in the project root is found automatically.

```text
src/                 React + Tailwind interface
src-tauri/src/       Rust backend: registry, icons, sounds, notifications, KonMenu.idx parsing
scripts/             package.ps1 (packaging), Setup.cs (installer), patch_mascot_table.py (optional MascotTable.exe patch)
```

## Credits

- Original software: *けいおん！デスクトップアクセサリー* (August 2009), by **Kyoto Animation / TBS**, engine by **ELEMENTAL SOFT**
- Fan-shared pack this launcher targets (`k-on_dta`, v1.00): [foreverkon.wordpress.com](https://foreverkon.wordpress.com/k-on-apps/)
- Archived disc (v1.01, plus the v1.02 patch): [archive.org/details/k-on-dta](https://archive.org/details/k-on-dta)

This is an unofficial fan project, not affiliated with Kyoto Animation, TBS or ELEMENTAL SOFT.
