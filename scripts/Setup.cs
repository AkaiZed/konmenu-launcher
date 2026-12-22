// One-file installer: pick a folder, then KonMenu is unpacked there (without the copyrighted K-ON! data). Built by package.ps1 with the
// C# compiler included in Windows (C# 5), so end users need nothing but the .NET Framework of Windows 10/11.
//   KonMenu-Setup.exe                       window
//   KonMenu-Setup.exe --silent "D:\Folder"  no window, no shortcuts; exit code 0 = installed
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("KonMenu Launcher Setup")]
[assembly: AssemblyProduct("KonMenu Launcher")]

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        if (args.Length == 2 && args[0] == "--silent")
        {
            try
            {
                Installer.Install(args[1], delegate { });
                return 0;
            }
            catch (Exception e)
            {
                Console.Error.WriteLine(e.Message);
                return 1;
            }
        }
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new SetupForm());
        return 0;
    }
}

static class Text
{
    /// Vietnamese first, like KonMenu itself; the VI/EN button switches
    public static bool Vi = true;

    public static string T(string vi, string en) { return Vi ? vi : en; }
}

/// KonMenu draws its window with WebView2. Windows 11 has it; an old Windows 10 may not.
static class WebView2
{
    public const string DownloadPage = "https://developer.microsoft.com/microsoft-edge/webview2/consumer/";
    const string Client = @"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

    /// The check Microsoft documents: a version other than 0.0.0.0, for the whole PC or for this user
    public static bool IsInstalled()
    {
#if TEST_NO_WEBVIEW2
        return false;
#else
        return HasVersion(@"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\" + Client) || HasVersion(@"HKEY_CURRENT_USER\Software\" + Client);
#endif
    }

    static bool HasVersion(string key)
    {
        var version = Registry.GetValue(key, "pv", null) as string;
        return !string.IsNullOrEmpty(version) && version != "0.0.0.0";
    }
}

static class Installer
{
    public const string FolderName = "KonMenu Launcher";
    public const string ExeName = "konmenu-launcher.exe";
    /// Written last, so it only exists in a folder that this installer filled completely
    const string Marker = "konmenu-setup.txt";

    static ZipArchive OpenPayload()
    {
        return new ZipArchive(Assembly.GetExecutingAssembly().GetManifestResourceStream("payload.zip"), ZipArchiveMode.Read);
    }

    public static long PayloadSize()
    {
        using (var zip = OpenPayload()) return zip.Entries.Sum(e => e.Length);
    }

    /// Throws with a message for the user when the folder cannot be used. Returns the full path.
    static string CheckTarget(string folder, long needed, out bool update)
    {
        string target;
        try
        {
            if (!Path.IsPathRooted(folder)) throw new ArgumentException();
            target = Path.GetFullPath(folder).TrimEnd('\\');
        }
        catch (Exception)
        {
            throw new IOException(Text.T("Đường dẫn không hợp lệ. Hãy bấm Chọn... để chọn thư mục.",
                "This path is not valid. Use Browse... to choose a folder."));
        }
        if (Path.GetPathRoot(target).TrimEnd('\\') == target)
            throw new IOException(Text.T("Hãy chọn một thư mục, không phải cả ổ đĩa.", "Choose a folder, not a whole drive."));

        update = File.Exists(Path.Combine(target, Marker));
        if (!update && Directory.Exists(target) && Directory.EnumerateFileSystemEntries(target).Any())
            throw new IOException(Text.T("Thư mục này đang có file khác. Hãy chọn một thư mục trống hoặc thư mục mới.",
                "This folder already contains other files. Choose an empty or new folder."));

        string prefix = target + "\\";
        foreach (var p in Process.GetProcesses())
        {
            string path = null;
            try { path = p.MainModule.FileName; } catch (Exception) { } // system processes refuse access
            if (path != null && path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                throw new IOException(Text.T("KonMenu đang chạy từ thư mục này. Hãy bấm chuột phải vào icon ở khay, chọn Thoát KonMenu, rồi thử lại.",
                    "KonMenu is running from this folder. Right-click its tray icon, choose Quit KonMenu, then try again."));
        }

        if (!update && !target.StartsWith("\\\\"))
        {
            var drive = new DriveInfo(Path.GetPathRoot(target));
            if (!drive.IsReady || drive.AvailableFreeSpace < needed + 50L * 1024 * 1024)
                throw new IOException(Text.T("Ổ đĩa này không đủ chỗ trống (cần khoảng ", "Not enough free space on this drive (about ")
                    + needed / 1024 / 1024 + Text.T(" MB).", " MB needed)."));
        }
        return target;
    }

    public static string Install(string folder, Action<int> progress)
    {
        using (var zip = OpenPayload())
        {
            long total = zip.Entries.Sum(e => e.Length), done = 0;
            bool update;
            string target = CheckTarget(folder, total, out update);
            bool existed = Directory.Exists(target);
            try
            {
                Directory.CreateDirectory(target);
                foreach (var entry in zip.Entries)
                {
                    string path = Path.GetFullPath(Path.Combine(target, entry.FullName));
                    if (!path.StartsWith(target + "\\", StringComparison.OrdinalIgnoreCase))
                        throw new IOException("Bad entry: " + entry.FullName);
                    if (entry.FullName.EndsWith("/"))
                    {
                        Directory.CreateDirectory(path);
                        continue;
                    }
                    Directory.CreateDirectory(Path.GetDirectoryName(path));
                    entry.ExtractToFile(path, true);
                    done += entry.Length;
                    progress((int)(done * 100 / Math.Max(total, 1)));
                }
                File.WriteAllText(Path.Combine(target, Marker), "Installed by KonMenu Setup " + DateTime.Now.ToString("s"));
                return target;
            }
            catch (Exception e)
            {
                // The folder was new or empty, so everything in it came from this run
                if (!update) try
                {
                    foreach (var f in Directory.GetFiles(target)) File.Delete(f);
                    foreach (var d in Directory.GetDirectories(target)) Directory.Delete(d, true);
                    if (!existed) Directory.Delete(target);
                }
                catch (Exception) { }
                if (e is UnauthorizedAccessException)
                    throw new IOException(Text.T("Không ghi được vào thư mục này. Hãy chọn chỗ khác, ví dụ trên ổ D: hoặc E:.",
                        "Windows does not allow writing to this folder. Choose another place."), e);
                throw;
            }
        }
    }

    public static void CreateShortcut(Environment.SpecialFolder place, string target, string arguments)
    {
        string exe = Path.Combine(target, ExeName);
        var type = Type.GetTypeFromProgID("WScript.Shell");
        object shell = Activator.CreateInstance(type);
        object link = type.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell,
            new object[] { Path.Combine(Environment.GetFolderPath(place), "KonMenu.lnk") });
        Action<string, string> set = (name, value) =>
            link.GetType().InvokeMember(name, BindingFlags.SetProperty, null, link, new object[] { value });
        set("TargetPath", exe);
        set("Arguments", arguments);
        set("WorkingDirectory", target);
        link.GetType().InvokeMember("Save", BindingFlags.InvokeMethod, null, link, null);
    }
}

class SetupForm : Form
{
    readonly TextBox path = new TextBox();
    readonly Button browse = new Button(), install = new Button(), close = new Button();
    readonly CheckBox desktop = new CheckBox(), startup = new CheckBox();
    readonly ProgressBar bar = new ProgressBar();
    readonly Label status = new Label(), title = new Label(), info = new Label();
    readonly Button language = new Button();
    readonly long size = Installer.PayloadSize();
    readonly BackgroundWorker worker = new BackgroundWorker { WorkerReportsProgress = true };
    string installed;

    public SetupForm()
    {
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Font = new Font("Segoe UI", 9.75f);
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        ClientSize = new Size(560, 292);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Color.FromArgb(255, 247, 244);
        ForeColor = Color.FromArgb(74, 47, 42);

        title.Font = new Font("Segoe UI", 14f, FontStyle.Bold);
        title.Bounds = new Rectangle(20, 16, 460, 32);
        info.Bounds = new Rectangle(20, 52, 520, 40);
        Style(language, new Rectangle(490, 16, 50, 28), false);
        path.Bounds = new Rectangle(20, 100, 412, 26);
        path.Text = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", Installer.FolderName);
        Style(browse, new Rectangle(440, 98, 100, 30), false);
        desktop.Checked = true;
        desktop.Bounds = new Rectangle(20, 138, 520, 24);
        startup.Bounds = new Rectangle(20, 164, 520, 24);
        bar.Bounds = new Rectangle(20, 200, 520, 14);
        bar.Visible = false;
        status.Bounds = new Rectangle(20, 218, 520, 22);
        Style(close, new Rectangle(314, 246, 100, 32), false);
        Style(install, new Rectangle(422, 246, 118, 32), true);
        Controls.AddRange(new Control[] { title, info, path, browse, desktop, startup, bar, status, close, install, language });
        AcceptButton = install;
        ActiveControl = install;
        ShowTexts();

        language.Click += delegate { global::Text.Vi = !global::Text.Vi; ShowTexts(); };
        browse.Click += delegate { Browse(); };
        close.Click += delegate { Close(); };
        install.Click += delegate { if (installed == null) Start(); else Launch(); };
        worker.DoWork += (s, e) => e.Result = Installer.Install((string)e.Argument, p => worker.ReportProgress(p));
        worker.ProgressChanged += (s, e) =>
        {
            bar.Value = Math.Min(e.ProgressPercentage, 100);
            status.Text = global::Text.T("Đang giải nén... ", "Unpacking... ") + bar.Value + "%";
        };
        worker.RunWorkerCompleted += Finished;
        FormClosing += (s, e) => e.Cancel = worker.IsBusy;
    }

    void ShowTexts()
    {
        Text = global::Text.T("Cài đặt KonMenu Launcher", "KonMenu Launcher Setup");
        language.Text = global::Text.T("VI", "EN");
        language.AccessibleName = global::Text.T("Đổi sang tiếng Anh", "Switch to Vietnamese");
        title.Text = global::Text.T("Chọn nơi cài KonMenu", "Choose where to install KonMenu");
        info.Text = global::Text.T("KonMenu sẽ được cài vào thư mục này. Lần đầu mở, app sẽ hỏi thư mục data. Cần khoảng ",
            "KonMenu will be installed in this folder. On first start it asks for your K-ON! data folder. It needs about ")
            + (size / 1024 / 1024 + 1) + " MB.";
        path.AccessibleName = global::Text.T("Thư mục cài đặt", "Install folder");
        browse.Text = global::Text.T("Chọn...", "Browse...");
        desktop.Text = global::Text.T("Tạo biểu tượng ngoài Desktop", "Create a Desktop shortcut");
        startup.Text = global::Text.T("Tự mở cùng Windows (cần có để nghe giọng lúc mở máy)",
            "Start with Windows (needed for the sign-in voice)");
        bool done = installed != null;
        if (done) status.Text = global::Text.T("Đã cài xong.", "Installed.");
        install.Text = done ? global::Text.T("Mở KonMenu", "Open KonMenu") : global::Text.T("Cài đặt", "Install");
        close.Text = done ? global::Text.T("Đóng", "Close") : global::Text.T("Hủy", "Cancel");
    }

    void Style(Button b, Rectangle bounds, bool primary)
    {
        b.Bounds = bounds;
        b.FlatStyle = FlatStyle.Flat;
        b.BackColor = primary ? Color.FromArgb(214, 64, 112) : Color.White;
        b.ForeColor = primary ? Color.White : ForeColor;
        b.FlatAppearance.BorderColor = primary ? b.BackColor : Color.FromArgb(230, 205, 198);
    }

    void Browse()
    {
        using (var dialog = new FolderBrowserDialog())
        {
            dialog.Description = global::Text.T("Chọn nơi đặt KonMenu. Một thư mục \"KonMenu Launcher\" sẽ được tạo ở đó.",
                "Choose where to put KonMenu. A \"KonMenu Launcher\" folder will be created there.");
            if (dialog.ShowDialog(this) != DialogResult.OK) return;
            string chosen = dialog.SelectedPath;
            bool named = string.Equals(Path.GetFileName(chosen), Installer.FolderName, StringComparison.OrdinalIgnoreCase);
            path.Text = named ? chosen : Path.Combine(chosen, Installer.FolderName);
        }
    }

    void SetBusy(bool busy)
    {
        path.Enabled = browse.Enabled = desktop.Enabled = startup.Enabled = install.Enabled = close.Enabled = language.Enabled = !busy;
        bar.Visible = busy;
    }

    void Start()
    {
        SetBusy(true);
        bar.Value = 0;
        status.Text = global::Text.T("Đang chuẩn bị...", "Preparing...");
        worker.RunWorkerAsync(path.Text.Trim());
    }

    void Finished(object sender, RunWorkerCompletedEventArgs e)
    {
        SetBusy(false);
        if (e.Error != null)
        {
            status.Text = "";
            MessageBox.Show(this, e.Error.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return;
        }
        installed = (string)e.Result;
        path.Enabled = browse.Enabled = desktop.Enabled = startup.Enabled = false;
        ShowTexts();
        try
        {
            if (desktop.Checked) Installer.CreateShortcut(Environment.SpecialFolder.DesktopDirectory, installed, "");
            if (startup.Checked) Installer.CreateShortcut(Environment.SpecialFolder.Startup, installed, "--tray");
        }
        catch (Exception)
        {
            status.Text = global::Text.T("Đã cài xong, nhưng không tạo được shortcut.", "Installed, but a shortcut could not be created.");
        }
        CheckWebView2();
    }

    /// False = WebView2 is missing, and the user was told how to get it
    bool CheckWebView2()
    {
        if (WebView2.IsInstalled()) return true;
        var answer = MessageBox.Show(this, global::Text.T(
            "Máy này thiếu WebView2 Runtime của Microsoft nên KonMenu chưa mở được.\n\n"
                + "Bấm Yes để mở trang tải của Microsoft (miễn phí). Cài xong, quay lại đây và bấm \"Mở KonMenu\".",
            "This PC does not have Microsoft's WebView2 Runtime, so KonMenu cannot open yet.\n\n"
                + "Choose Yes to open Microsoft's free download page. After installing it, come back and click \"Open KonMenu\"."),
            Text, MessageBoxButtons.YesNo, MessageBoxIcon.Information);
        if (answer == DialogResult.Yes) Process.Start(WebView2.DownloadPage);
        return false;
    }

    void Launch()
    {
        try
        {
            if (!CheckWebView2()) return;
            Process.Start(new ProcessStartInfo(Path.Combine(installed, Installer.ExeName)) { WorkingDirectory = installed });
            Close();
        }
        catch (Exception e)
        {
            MessageBox.Show(this, e.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }
}
