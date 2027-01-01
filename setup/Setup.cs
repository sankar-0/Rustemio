// Rustemio installer and uninstaller (one file, per user, no admin rights).
// Options: /update (starts by itself and opens the app afterwards)  /lang=ar|en  /silent  /dir=PATH  /nodesktop  /uninstall  /purge (with /uninstall: also deletes the user's data)
using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;

/// Wording in the two languages.
static class Say {
    public static bool En;
    public static string It(string ar, string en) { return En ? en : ar; }
}
static class Work {
    const string Key = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustemio";
    static string Known(Environment.SpecialFolder f) { return Environment.GetFolderPath(f); }
    static string DesktopLink { get { return Path.Combine(Known(Environment.SpecialFolder.DesktopDirectory), "Rustemio.lnk"); } }
    static string MenuLink { get { return Path.Combine(Known(Environment.SpecialFolder.Programs), "Rustemio.lnk"); } }
    public static string Self { get { return Assembly.GetExecutingAssembly().Location; } }

    public static string DefaultDir() {
        using (var k = Registry.CurrentUser.OpenSubKey(Key)) {
            var d = k == null ? null : k.GetValue("InstallLocation") as string;
            return string.IsNullOrEmpty(d) ? Path.Combine(Known(Environment.SpecialFolder.LocalApplicationData), "Programs", "Rustemio") : d;
        }
    }
    /// What was typed or pasted, as the folder to install to; null when it is none. Takes the path as Explorer copies it, in quotes,
    /// with %NAMES% in it, or that of the program itself. Always a folder of its own, so removal never meets other files.
    public static string Clean(string s) {
        try {
            s = new string((s ?? "").Where(c => !char.IsControl(c) && char.GetUnicodeCategory(c) != System.Globalization.UnicodeCategory.Format).ToArray()).Trim().Trim('"', '\'', '“', '”').Trim();
            if (s.StartsWith("file:///", StringComparison.OrdinalIgnoreCase)) s = new Uri(s).LocalPath;
            s = Environment.ExpandEnvironmentVariables(s).Replace('/', '\\');
            if (s.Length < 3 || !char.IsLetter(s[0]) || s[1] != ':' || s[2] != '\\' || !Directory.Exists(s.Substring(0, 3))) return null;
            if (s.IndexOfAny(new[] { '<', '>', '|', '?', '*', '"' }) >= 0 || s.IndexOf(':', 2) >= 0) return null;
            if (s.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)) s = Path.GetDirectoryName(s);
            s = Path.GetFullPath(s).TrimEnd('\\');
            return Path.GetFileName(s).Equals("Rustemio", StringComparison.OrdinalIgnoreCase) || File.Exists(Path.Combine(s, "rustemio.exe")) ? s : Path.Combine(s + "\\", "Rustemio");
        } catch (Exception) { return null; }
    }
    /// Settings of a portable copy lying next to the installer, unless the target has its own already.
    public static string OldData(string dir) {
        var d = Path.Combine(Path.GetDirectoryName(Self), "data");
        return File.Exists(Path.Combine(d, "store", "profile.json")) && !Directory.Exists(Path.Combine(dir, "data", "store")) ? d : null;
    }

    // ---- running copies
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr after, string cls, string title);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out int pid);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    /// Open windows; with `dir`, only those of the copy installed there.
    public static List<IntPtr> Open(string dir) {
        var v = new List<IntPtr>(); var h = IntPtr.Zero;
        while ((h = FindWindowExW(IntPtr.Zero, h, "Rustemio", null)) != IntPtr.Zero) {
            if (dir != null) {
                int pid; GetWindowThreadProcessId(h, out pid);
                try { if (!string.Equals(Path.GetDirectoryName(Process.GetProcessById(pid).MainModule.FileName), dir.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase)) continue; } catch { continue; }
            }
            v.Add(h);
        }
        return v;
    }
    /// Asks them to close, as the X button does, and waits. Nothing is killed.
    static void CloseAll(string dir) {
        foreach (var h in Open(dir)) PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero);
        for (int i = 0; i < 40 && Open(dir).Count > 0; i++) Thread.Sleep(200);
        if (Open(dir).Count > 0) throw new Exception(Say.It("ما قدرنا نغلق Rustemio. أغلقه بنفسك وحاول مرة ثانية", "Rustemio would not close. Close it yourself and try again"));
        // One without a window that is still there after a while hangs, and nobody can close it: it is ended, or its files stay locked.
        for (int i = 0; dir != null && i < 25 && Left(dir).Count > 0; i++) Thread.Sleep(200);
        if (dir != null) foreach (var p in Left(dir)) try { p.Kill(); p.WaitForExit(3000); } catch { }
    }
    /// Processes started from this folder: the app and its streaming engine, never one of the same name from elsewhere.
    static List<Process> Left(string dir) {
        var v = new List<Process>(); var d = dir.TrimEnd('\\');
        foreach (var n in new[] { "rustemio", "stremio-runtime" }) foreach (var p in Process.GetProcessesByName(n))
            try { var at = Path.GetDirectoryName(p.MainModule.FileName); if (at.Equals(d, StringComparison.OrdinalIgnoreCase) || at.Equals(Path.Combine(d, "engine"), StringComparison.OrdinalIgnoreCase)) v.Add(p); } catch { }
        return v;
    }

    // ---- files
    /// What plays and streams the video; the app needs nothing else on the computer.
    static readonly string[] Engine = { "libmpv-2.dll", "stremio-runtime.exe", "server.js" };
    static void Unpack(string res, string to, Action<long> packed) {
        var tmp = to + ".new"; long seen = 0;
        using (var src = Assembly.GetExecutingAssembly().GetManifestResourceStream(res)) using (var s = new DeflateStream(src, CompressionMode.Decompress)) using (var f = File.Create(tmp)) {
            var buf = new byte[1 << 18]; int n;
            while ((n = s.Read(buf, 0, buf.Length)) > 0) { f.Write(buf, 0, n); packed(src.Position - seen); seen = src.Position; }
        }
        Replace(tmp, to);
    }
    /// Language of the copy installed there, if any.
    public static string LangOf(string dir) {
        try { var m = System.Text.RegularExpressions.Regex.Match(File.ReadAllText(Path.Combine(dir, "data", "store", "rustemio.json")), "\"lang\"\\s*:\\s*\"(ar|en)\""); return m.Success ? m.Groups[1].Value : "ar"; } catch { return Directory.Exists(Path.Combine(dir, "data")) ? "ar" : null; }
    }
    static void Replace(string tmp, string to) {
        // The program may need a moment to let go of its file after its window has closed.
        for (int i = 0; ; i++) try { File.Delete(to); File.Move(tmp, to); return; } catch (Exception e) { if (i > 24 || !(e is IOException || e is UnauthorizedAccessException)) { try { File.Delete(tmp); } catch { } throw; } Thread.Sleep(200); }
    }
    static void CopyTree(string from, string to) {
        if (!Directory.Exists(from)) return;
        Directory.CreateDirectory(to);
        foreach (var f in Directory.GetFiles(from)) File.Copy(f, Path.Combine(to, Path.GetFileName(f)), true);
        foreach (var d in Directory.GetDirectories(from)) CopyTree(d, Path.Combine(to, Path.GetFileName(d)));
    }
    // The shell's own interface: WScript.Shell cannot write paths in Arabic.
    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellLinkW {
        void GetPath(IntPtr f, int n, IntPtr d, uint g); void GetIDList(out IntPtr p); void SetIDList(IntPtr p);
        void GetDescription(IntPtr s, int n); void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string s);
        void GetWorkingDirectory(IntPtr s, int n); void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string s);
        void GetArguments(IntPtr s, int n); void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string s);
        void GetHotkey(out short k); void SetHotkey(short k); void GetShowCmd(out int c); void SetShowCmd(int c);
        void GetIconLocation(IntPtr s, int n, out int i); void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string s, int i);
        void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string s, uint r); void Resolve(IntPtr h, uint f); void SetPath([MarshalAs(UnmanagedType.LPWStr)] string s);
    }
    [DllImport("shell32.dll")] static extern void SHChangeNotify(int ev, uint flags, IntPtr a, IntPtr b);
    static void ClaimOne(string root, string exe) {
        var open = root + @"\shell\open\command";
        var icon = root + @"\DefaultIcon";
        var mine = "\"" + exe + "\" \"%1\"";
        try {
            string cur = null;
            using (var k = Registry.CurrentUser.OpenSubKey(open)) cur = k != null ? k.GetValue("") as string : null;
            using (var k = Registry.CurrentUser.CreateSubKey(root)) { k.SetValue("", "URL:Rustemio Protocol"); k.SetValue("URL Protocol", ""); }
            using (var k = Registry.CurrentUser.CreateSubKey(icon)) k.SetValue("", "\"" + exe + "\",0");
            using (var k = Registry.CurrentUser.CreateSubKey(open)) {
                if (!string.IsNullOrEmpty(cur) && !cur.ToLowerInvariant().Contains("rustemio.exe")) k.SetValue("RustemioBefore", cur);
                k.SetValue("", mine);
            }
        } catch { }
    }
    static void ClaimLinks(string exe) {
        ClaimOne(@"Software\Classes\stremio", exe);
        try {
            using (var k = Registry.CurrentUser.OpenSubKey(@"Software\Classes\Stremio5.Url\shell\open\command"))
                if (k != null) ClaimOne(@"Software\Classes\Stremio5.Url", exe);
        } catch { }
        SHChangeNotify(0x08000000, 0x0000, IntPtr.Zero, IntPtr.Zero);
    }
    static void Link(string at, string dir) {
        var l = (IShellLinkW)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("00021401-0000-0000-C000-000000000046")));
        l.SetPath(Path.Combine(dir, "rustemio.exe")); l.SetWorkingDirectory(dir); l.SetDescription("Rustemio");
        Directory.CreateDirectory(Path.GetDirectoryName(at));
        ((System.Runtime.InteropServices.ComTypes.IPersistFile)l).Save(at, true);
        Marshal.FinalReleaseComObject(l);
    }

    public static void Install(string dir, bool desktop, string data, bool closeAll, Action<double> progress) {
        dir = Path.GetFullPath(dir).TrimEnd('\\');
        if (closeAll) CloseAll(null);
        CloseAll(dir);
        Directory.CreateDirectory(dir);
        var all = new[] { "app", "ico" }.Concat(Engine).ToArray();
        long total = all.Sum(n => { using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream(n)) return s.Length; }), so = 0;
        Action<long> step = n => { so += n; if (progress != null) progress(Math.Min(1.0, (double)so / total)); };
        Unpack("app", Path.Combine(dir, "rustemio.exe"), step);
        Unpack("ico", Path.Combine(dir, "rustemio.ico"), step);
        Directory.CreateDirectory(Path.Combine(dir, "engine"));
        foreach (var n in Engine) Unpack(n, Path.Combine(dir, "engine", n), step);
        var un = Path.Combine(dir, "uninstall.exe");
        if (!string.Equals(Self, un, StringComparison.OrdinalIgnoreCase)) { File.Copy(Self, un + ".new", true); Replace(un + ".new", un); }
        // The library, the settings and the Arabic titles; caches fill up again by themselves.
        if (data != null) foreach (var d in new[] { "ar", "store" }) CopyTree(Path.Combine(data, d), Path.Combine(dir, "data", d));
        // A first start opens in the language chosen here. A folder that has been used before keeps its own.
        var cfg = Path.Combine(dir, "data", "store", "rustemio.json");
        if (!File.Exists(cfg) && !Directory.Exists(Path.Combine(dir, "data"))) { Directory.CreateDirectory(Path.GetDirectoryName(cfg)); File.WriteAllText(cfg, Say.En ? "{\"lang\": \"en\", \"arabic\": false}" : "{\"lang\": \"ar\", \"arabic\": true}"); }
        Link(MenuLink, dir);
        if (desktop) Link(DesktopLink, dir);
        // Unless the user turned it off in the app.
        try { if (!File.Exists(cfg) || !System.Text.RegularExpressions.Regex.IsMatch(File.ReadAllText(cfg), "\"links\"\\s*:\\s*false")) ClaimLinks(Path.Combine(dir, "rustemio.exe")); } catch (IOException) { }
        using (var k = Registry.CurrentUser.CreateSubKey(Key)) {
            k.SetValue("DisplayName", "Rustemio"); k.SetValue("DisplayVersion", Ver.Text); k.SetValue("Publisher", "Rustemio");
            k.SetValue("DisplayIcon", Path.Combine(dir, "rustemio.exe")); k.SetValue("InstallLocation", dir);
            k.SetValue("UninstallString", "\"" + un + "\" /uninstall"); k.SetValue("QuietUninstallString", "\"" + un + "\" /uninstall /silent");
            k.SetValue("NoModify", 1); k.SetValue("NoRepair", 1);
            k.SetValue("EstimatedSize", (int)((new FileInfo(Path.Combine(dir, "rustemio.exe")).Length + new FileInfo(un).Length + Engine.Sum(n => new FileInfo(Path.Combine(dir, "engine", n)).Length)) / 1024));
        }
    }
    /// Removes only what the installer put there, and the app's own data folder when asked to.
    /// stremio:// links go back to whoever had them before the app (src/links.rs).
    static void LinksOne(string root) {
        var open = root + @"\shell\open\command";
        string before;
        using (var k = Registry.CurrentUser.OpenSubKey(open, true)) {
            var now = k == null ? null : k.GetValue("") as string;
            if (now == null || now.IndexOf("rustemio.exe", StringComparison.OrdinalIgnoreCase) < 0) return;
            before = k.GetValue("RustemioBefore") as string;
            if (before != null) { k.SetValue("", before); k.DeleteValue("RustemioBefore", false); }
        }
        if (before == null) Registry.CurrentUser.DeleteSubKeyTree(root, false);
    }
    static void Links() {
        LinksOne(@"Software\Classes\stremio");
        LinksOne(@"Software\Classes\Stremio5.Url");
        SHChangeNotify(0x08000000, 0x0000, IntPtr.Zero, IntPtr.Zero);
    }
    public static void Uninstall(string dir, bool purge) {
        dir = Path.GetFullPath(dir).TrimEnd('\\');
        if (!File.Exists(Path.Combine(dir, "uninstall.exe"))) throw new Exception(Say.It("ما لقينا Rustemio في هذا المجلد", "Rustemio is not in this folder"));
        CloseAll(dir);
        foreach (var n in new[] { "rustemio.exe", "rustemio.ico", "uninstall.exe" }.Concat(Engine.Select(x => Path.Combine("engine", x)))) {
            var f = Path.Combine(dir, n);
            for (int i = 0; File.Exists(f); i++) try { File.Delete(f); } catch { if (i > 24) throw; Thread.Sleep(200); }
        }
        var data = Path.Combine(dir, "data");
        if (purge && Directory.Exists(data)) for (int i = 0; ; i++) try { Directory.Delete(data, true); break; } catch { if (i > 24) throw; Thread.Sleep(200); }
        var eng = Path.Combine(dir, "engine");
        if (Directory.Exists(eng) && !Directory.EnumerateFileSystemEntries(eng).Any()) Directory.Delete(eng);
        if (!Directory.EnumerateFileSystemEntries(dir).Any()) Directory.Delete(dir);
        using (var k = Registry.CurrentUser.OpenSubKey(Key)) {
            var at = k == null ? null : k.GetValue("InstallLocation") as string;
            if (at != null && !string.Equals(at, dir, StringComparison.OrdinalIgnoreCase)) return;
        }
        foreach (var l in new[] { MenuLink, DesktopLink }) if (File.Exists(l)) File.Delete(l);
        Links();
        Registry.CurrentUser.DeleteSubKeyTree(Key, false);
    }
}

static class Program {
    [DllImport("dwmapi")] static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int n);
    static T Get<T>(Window w, string n) where T : class { return w.FindName(n) as T; }
    static void Show(UIElement e, bool on) { e.Visibility = on ? Visibility.Visible : Visibility.Collapsed; }

    [STAThread]
    static int Main(string[] args) {
        Func<string, bool> has = a => args.Any(x => x.Equals(a, StringComparison.OrdinalIgnoreCase));
        var given = args.Where(x => x.StartsWith("/dir=", StringComparison.OrdinalIgnoreCase)).Select(x => x.Substring(5).Trim('"')).FirstOrDefault();
        bool remove = has("/uninstall"), silent = has("/silent"), update = has("/update") && !remove;
        var lang = args.Where(x => x.StartsWith("/lang=", StringComparison.OrdinalIgnoreCase)).Select(x => x.Substring(6)).FirstOrDefault();
        var dir = given ?? (remove ? Path.GetDirectoryName(Work.Self) : Work.DefaultDir());
        lang = lang ?? Work.LangOf(dir) ?? "en";
        Say.En = lang != "ar";
        // A program cannot delete its own file, so removal runs from a copy in the temp folder.
        if (remove && !has("/copy")) {
            var tmp = Path.Combine(Path.GetTempPath(), "rustemio-uninstall-" + Guid.NewGuid().ToString("N") + ".exe");
            File.Copy(Work.Self, tmp);
            Process.Start(new ProcessStartInfo(tmp, "/uninstall /copy /lang=" + (Say.En ? "en" : "ar") + " \"/dir=" + dir.TrimEnd('\\') + "\"" + (silent ? " /silent" : "") + (has("/purge") ? " /purge" : "")) { UseShellExecute = false, WorkingDirectory = Path.GetTempPath() });
            return 0;
        }
        int code = 0;
        if (silent) {
            try { if (remove) Work.Uninstall(dir, has("/purge")); else Work.Install(dir, !has("/nodesktop"), null, false, null); }
            catch (Exception e) { code = 1; try { File.WriteAllText(Path.Combine(Path.GetTempPath(), "rustemio-setup.log"), e.ToString()); } catch { } }
        } else code = Ui(dir, remove, update);
        if (has("/copy")) Process.Start(new ProcessStartInfo("cmd.exe", "/c ping -n 3 127.0.0.1 >nul & del /q \"" + Work.Self + "\"") { CreateNoWindow = true, UseShellExecute = false, WorkingDirectory = Path.GetTempPath() });
        return code;
    }

    static int Ui(string dir, bool remove, bool auto) {
        var app = new Application { ShutdownMode = ShutdownMode.OnMainWindowClose };
        Window w; using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("xaml")) w = (Window)XamlReader.Load(s);
        using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("logo")) { var m = new MemoryStream(); s.CopyTo(m); m.Position = 0; w.Icon = BitmapDecoder.Create(m, BitmapCreateOptions.None, BitmapCacheOption.OnLoad).Frames.OrderByDescending(f => f.PixelWidth).First(); }
        Get<Image>(w, "Logo").Source = w.Icon;
        TextBlock head = Get<TextBlock>(w, "Head"), sub = Get<TextBlock>(w, "Sub"), note = Get<TextBlock>(w, "Note"); var folder = Get<TextBox>(w, "Folder"); var paste = Get<Button>(w, "Paste");
        Button go = Get<Button>(w, "Go"), close = Get<Button>(w, "Close"), browse = Get<Button>(w, "Browse");
        CheckBox desktop = Get<CheckBox>(w, "Desktop"), move = Get<CheckBox>(w, "Move"), purge = Get<CheckBox>(w, "Purge");
        var options = Get<StackPanel>(w, "Options");
        var root = Get<Grid>(w, "Root"); var lang = Get<Button>(w, "Lang"); var bar = Get<Border>(w, "Bar");
        TextBlock percent = Get<TextBlock>(w, "Percent"); var progress = Get<StackPanel>(w, "Progress");
        bool busy = false, done = false, typing = false; string old = null;
        Action words = () => {
            // English has a plain face of its own; Thmanyah is drawn for Arabic.
            w.FontFamily = Say.En ? new FontFamily("Segoe UI Variable Display, Segoe UI") : new FontFamily(new Uri("pack://application:,,,/"), "./fonts/#" + Ver.Font + ", Segoe UI");
            root.FlowDirection = Say.En ? FlowDirection.LeftToRight : FlowDirection.RightToLeft;
            lang.Content = Say.En ? "العربية" : "English";
            lang.FontFamily = Say.En ? new FontFamily(new Uri("pack://application:,,,/"), "./fonts/#" + Ver.Font) : new FontFamily("Segoe UI Variable Display, Segoe UI");
            Get<TextBlock>(w, "Tag").Text = Say.It("أفلامك ومسلسلاتك في مكان واحد", "All your movies and series");
            Get<TextBlock>(w, "Version").Text = Say.It("الإصدار ", "Version ") + Ver.Text;
            browse.Content = Say.It("تغيير", "Change"); paste.Content = Say.It("لصق", "Paste");
            System.Windows.Automation.AutomationProperties.SetName(folder, Say.It("مكان التثبيت", "Where to install"));
            desktop.Content = Say.It("اختصار على سطح المكتب", "Desktop shortcut");
            move.Content = Say.It("انقل إعداداتي ومكتبتي من النسخة الموجودة", "Bring my settings and library from the copy here");
            purge.Content = Say.It("احذف إعداداتي ومكتبتي من هذا الجهاز أيضًا", "Also delete my settings and library from this PC");
            System.Windows.Automation.AutomationProperties.SetName(close, Say.It("إغلاق", "Close"));
        };

        Action refresh = () => {
            words();
            // While the user writes, the text is left alone.
            if (!typing) folder.Text = dir;
            folder.ToolTip = dir;
            old = remove ? null : Work.OldData(dir);
            bool update = !remove && File.Exists(Path.Combine(dir, "rustemio.exe"));
            head.Text = remove ? Say.It("إلغاء تثبيت Rustemio", "Uninstall Rustemio") : update ? Say.It("تحديث Rustemio", "Update Rustemio") : Say.It("تثبيت Rustemio", "Install Rustemio");
            w.Title = head.Text;
            sub.Text = remove ? Say.It("نحذف البرنامج واختصاراته", "Removes the app and its shortcuts") : update ? Say.It("إعداداتك ومكتبتك تبقى مثل ما هي", "Your settings and library stay as they are") : Say.It("ما يحتاج صلاحيات مدير ولا برامج ثانية", "No admin rights and nothing else to install");
            go.Content = remove ? Say.It("إلغاء التثبيت", "Uninstall") : update ? Say.It("تحديث", "Update") : Say.It("تثبيت", "Install");
            Show(Get<Border>(w, "PathRow"), !remove); Show(desktop, !remove); Show(move, old != null); Show(purge, remove);
            var n = new List<string>();
            if (Work.Open(remove ? dir : null).Count > 0) n.Add(Say.It("Rustemio مفتوح الآن، وبنغلقه قبل ما نبدأ.", "Rustemio is open. It will be closed first."));
            note.Text = string.Join("\n", n); Show(note, n.Count > 0);
        };
        refresh();
        string bad = null;
        Func<bool> take = () => {
            var d = Work.Clean(folder.Text);
            bad = d == null ? Say.It("هذا المسار ما يصلح. اكتبه كامل مثل D:\\Programs\\Rustemio", "This path does not work. Write all of it, like D:\\Programs\\Rustemio") : null;
            if (d != null) dir = d;
            return d != null;
        };
        folder.TextChanged += (o, e) => { if (typing || !folder.IsKeyboardFocusWithin) return; typing = true; if (take()) refresh(); typing = false; };
        folder.GotKeyboardFocus += (o, e) => folder.Dispatcher.BeginInvoke((Action)folder.SelectAll);
        folder.LostKeyboardFocus += (o, e) => { if (busy || done) return; if (take()) refresh(); else { note.Text = bad; Show(note, true); } };
        paste.Click += (o, e) => {
            string t = null; try { t = Clipboard.ContainsFileDropList() ? Clipboard.GetFileDropList()[0] : Clipboard.GetText(); } catch (Exception) { }
            if (string.IsNullOrWhiteSpace(t)) { note.Text = Say.It("ما فيه مسار منسوخ", "No path was copied"); Show(note, true); return; }
            typing = true; folder.Text = t.Trim(); typing = false;
            if (take()) refresh(); else { note.Text = bad; Show(note, true); }
        };
        lang.Click += (o, e) => { if (busy || done) return; Say.En = !Say.En; refresh(); };
        close.Click += (o, e) => w.Close();
        w.Closing += (o, e) => { if (busy) e.Cancel = true; };
        w.MouseLeftButtonDown += (o, e) => { try { w.DragMove(); } catch (InvalidOperationException) { } };
        w.KeyDown += (o, e) => { if (e.Key == System.Windows.Input.Key.Escape) w.Close(); };
        w.SourceInitialized += (o, e) => { var h = new WindowInteropHelper(w).Handle; int round = 2, edge = 0x3A3530; DwmSetWindowAttribute(h, 33, ref round, 4); DwmSetWindowAttribute(h, 34, ref edge, 4); };
        browse.Click += (o, e) => {
            using (var d = new System.Windows.Forms.FolderBrowserDialog { Description = Say.It("اختر مكان التثبيت", "Choose where to install") }) if (d.ShowDialog() == System.Windows.Forms.DialogResult.OK) {
                dir = Work.Clean(d.SelectedPath) ?? dir;
                refresh();
            }
        };
        Action launch = () => Process.Start(new ProcessStartInfo(Path.Combine(dir, "rustemio.exe")) { WorkingDirectory = dir, UseShellExecute = true });
        Action<double> show = k => w.Dispatcher.BeginInvoke((Action)(() => { bar.Width = Math.Max(8, k * ((Border)bar.Parent).ActualWidth); percent.Text = (int)(k * 100) + "%"; }));
        go.Click += async (o, e) => {
            if (busy) return;
            if (done) { if (!remove) launch(); w.Close(); return; }
            if (!remove && !auto) { if (!take()) { note.Text = bad; Show(note, true); return; } folder.Text = dir; }
            bool link = desktop.IsChecked == true, wipe = purge.IsChecked == true; var data = move.IsChecked == true ? old : null;
            busy = true; go.IsEnabled = false; go.Opacity = 0.5; go.Content = remove ? Say.It("جاري الحذف", "Removing") : Say.It("جاري التثبيت", "Installing");
            Show(options, false); Show(note, false); Show(lang, false); Show(progress, !remove); show(0);
            string error = null;
            try { await Task.Run(() => { if (remove) Work.Uninstall(dir, wipe); else Work.Install(dir, link, data, !auto, show); }); }
            catch (UnauthorizedAccessException) { error = File.Exists(Path.Combine(dir, "rustemio.exe")) ? Say.It("ملفات Rustemio مستخدمة الآن. أغلق البرنامج أو أعد تشغيل الجهاز، وحاول مرة ثانية", "Rustemio's files are in use. Close it or restart the computer, then try again") : Say.It("ما عندنا صلاحية نكتب في هذا المجلد. اختر مكانًا ثانيًا", "This folder cannot be written to. Choose another one"); }
            catch (Exception x) { error = x.Message; }
            busy = false; go.IsEnabled = true; go.Opacity = 1; Show(progress, false);
            if (error != null) { Show(options, true); Show(lang, true); refresh(); note.Text = error; Show(note, true); return; }
            done = true;
            if (auto) { launch(); w.Close(); return; }
            Show(options, false); Show(note, false);
            head.Text = remove ? Say.It("انحذف Rustemio", "Rustemio is removed") : Say.It("Rustemio جاهز", "Rustemio is ready");
            sub.Text = remove ? (wipe ? Say.It("انحذف البرنامج وبياناتك", "The app and your data are gone") : Say.It("انحذف البرنامج، وبياناتك باقية في مكانها", "The app is gone and your data is still there")) : link ? Say.It("تلقاه في قائمة ابدأ وعلى سطح المكتب", "Find it in the Start menu and on the desktop") : Say.It("تلقاه في قائمة ابدأ", "Find it in the Start menu");
            go.Content = remove ? Say.It("إغلاق", "Close") : Say.It("شغّل Rustemio", "Open Rustemio");
        };
        if (auto) {
            // An update never adds a shortcut the user did without.
            desktop.IsChecked = false;
            w.ContentRendered += (o, e) => go.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Primitives.ButtonBase.ClickEvent));
        }
        return app.Run(w);
    }
}
