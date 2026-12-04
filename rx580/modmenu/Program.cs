// A menu over the game: switches groups of passes off or to every 2nd/4th frame while it runs (the file
// VICTORY_SKIP_FILE names) and changes a few detail values in the game's memory. Numpad 0 / 0 / F8 / Insert shows/hides it; numpad or arrows + Enter + Tab drive it.
// The SHADERS page reads the run's log (--log) and the shader cache (--cache) to show what is being built.
using System.Diagnostics;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace ModMenu;

static class W
{
    public delegate IntPtr Hook(int c, IntPtr w, IntPtr l);
    [DllImport("user32")] public static extern IntPtr SetWindowsHookEx(int id, Hook h, IntPtr m, uint t);
    [DllImport("user32")] public static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
    [DllImport("kernel32", CharSet = CharSet.Unicode)] public static extern IntPtr GetModuleHandleW(string n);
    [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] public static extern short GetAsyncKeyState(int vk);
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out R r);
    [DllImport("user32")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
    [DllImport("user32", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("kernel32")] public static extern IntPtr OpenProcess(uint a, bool b, int c);
    [DllImport("kernel32")] public static extern bool ReadProcessMemory(IntPtr h, IntPtr a, byte[] b, IntPtr n, out IntPtr r);
    [DllImport("kernel32")] public static extern bool WriteProcessMemory(IntPtr h, IntPtr a, byte[] b, IntPtr n, out IntPtr r);
    [DllImport("kernel32")] public static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32")] public static extern bool VirtualProtectEx(IntPtr h, IntPtr a, IntPtr n, uint p, out uint old);
    [DllImport("kernel32")] public static extern bool FlushInstructionCache(IntPtr h, IntPtr a, IntPtr n);
    public struct R { public int L, T, Rt, B; }
}

class Item
{
    public string Page, Key, Name, Note, Live;
    public Func<string> DynamicName; // yerellestirilen dinamik ad (or. Dil / Kaydet / Yukle)
    public int Rate;            // gecis grubu: 0 acik, 2/4 = o kadar karede bir, 1 = kapali
    public bool Off { get => Rate == 1; set => Rate = value ? 1 : 0; }
    public float[] Steps;       // sayi ayari
    public int At = -1;         // secili basamak (-1: dokunulmadi)
    public long Rva;            // oyun bellegindeki adres (0: canli dosyadan)
    // Baslaticinin kalite yamasi bu degeri oyunun ayar fonksiyonunda sabit bir sayiyla yeniden yaziyor:
    // o sabitin adresi (Imm) ve yamali komutun bilinen baslangici (ImmAt'te ImmHead). Menu ikisini de yazar,
    // yoksa oyun her ayar turunda menunun degerini ezer (kucuk nesne eleme ~1 s sonra geri donuyordu).
    public long Imm, ImmAt;
    public string ImmHead;
    public bool GameStep;       // oyun adimi: deger ms, iki komutun okudugu sabit degisir
    public Action Run;          // eylem
    public Func<string> Info;   // yalniz gosterilen deger (SHADERS sayfasi)
    public Func<int> Tone;      // 0 notr, 1 iyi, 2 uyari, 3 kotu
    public bool IsGroup => Steps == null && Run == null && Info == null;
}

class Saved
{
    public Dictionary<string, bool> Skip { get; set; } = new();
    public Dictionary<string, int> Val { get; set; } = new();
    public Dictionary<string, int> Rate { get; set; } = new();
    public bool? En { get; set; }
    public string Lang { get; set; }
    /// One-time changes already applied to this saved state (e.g. "probegather_off_028").
    public List<string> Done { get; set; } = new();
}

/// Follows the run's log as it grows: shaders translated, pipelines made/loaded and the ones still being made.
sealed class LogTail
{
    static readonly Regex Ansi = new(@"\x1b\[[0-9;]*m", RegexOptions.Compiled);
    static readonly Regex Fps = new(@"(\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)", RegexOptions.Compiled);
    static readonly Regex Known = new(@"known from earlier runs pipelines=(\d+) shaders=(\d+)", RegexOptions.Compiled);
    static readonly Regex MadeLoaded = new(@" made=(\d+) loaded=(\d+)", RegexOptions.Compiled);

    public string Path;
    long pos;
    string carry = "";
    public int Translated, Created, BeingMade, Dropped, Draws, KnownPipes, KnownShaders, Made, Loaded;
    public bool FpsSeen;

    public void Poll()
    {
        if (Path == null || !File.Exists(Path)) return;
        using var fs = new FileStream(Path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        if (fs.Length < pos) { pos = 0; carry = ""; Translated = Created = BeingMade = Dropped = Draws = Made = Loaded = 0; FpsSeen = false; }
        long left = Math.Min(fs.Length - pos, 64L << 20);
        if (left <= 0) return;
        fs.Seek(pos, SeekOrigin.Begin);
        var buf = new byte[left];
        int got = 0, n;
        while (got < buf.Length && (n = fs.Read(buf, got, buf.Length - got)) > 0) got += n;
        pos += got;
        string text = carry + Encoding.UTF8.GetString(buf, 0, got);
        int last = text.LastIndexOf('\n');
        if (last < 0) { carry = text; return; }
        carry = text[(last + 1)..];
        foreach (var line in text[..last].Split('\n')) Line(line);
    }

    void Line(string s)
    {
        if (s.IndexOf('\x1b') >= 0) s = Ansi.Replace(s, "");
        if (s.Contains("shader translated")) { Translated++; return; }
        if (s.Contains("host pipeline shaders=")) { Created++; return; }
        if (s.Contains("ms/frame"))
        {
            var m = Fps.Match(s);
            if (m.Success)
            {
                Draws = int.Parse(m.Groups[1].Value);
                Dropped = int.Parse(m.Groups[2].Value);
                BeingMade = int.Parse(m.Groups[3].Value);
                FpsSeen = true;
            }
            return;
        }
        if (s.Contains("known from earlier runs"))
        {
            var m = Known.Match(s);
            if (m.Success) { KnownPipes = int.Parse(m.Groups[1].Value); KnownShaders = int.Parse(m.Groups[2].Value); }
            return;
        }
        if (s.Contains(" made=") && s.Contains("loaded="))
        {
            var m = MadeLoaded.Match(s);
            if (m.Success) { Made = Math.Max(Made, int.Parse(m.Groups[1].Value)); Loaded = Math.Max(Loaded, int.Parse(m.Groups[2].Value)); }
        }
    }
}

class Menu : Form
{
    // modmenu.exe [--groups <folder with skip_*.txt>] [--skip <skip file>] [--process <name>] [--log <run.log>] [--cache <cache dir>]
    // without them: this folder's ..\\skip, %LOCALAPPDATA%\victory-rx580\skip.txt, process "victory", the newest run log,
    // %LOCALAPPDATA%\OldWolf\cache-simo. --preview <png> [--page <n>] [--lang <en|tr|pt|fr|ar>|--tr] draws the menu with sample data and exits.
    static string Arg(string name, string otherwise)
    {
        var a = Environment.GetCommandLineArgs();
        int k = Array.IndexOf(a, "--" + name);
        return k > 0 && k + 1 < a.Length ? a[k + 1] : otherwise;
    }
    static readonly string Local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    static readonly string State = Path.Combine(Local, "victory-rx580");
    static readonly string Boot = Arg("groups", Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "skip")));
    static readonly string SkipFile = Arg("skip", Path.Combine(State, "skip.txt"));
    static readonly string GameProcess = Arg("process", "victory");
    static readonly string LogArg = Arg("log", null);
    static readonly string CacheDir = Arg("cache", Path.Combine(Local, "OldWolf", "cache-simo"));
    static readonly string Auto = Path.Combine(State, "modmenu.json");
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    const string ShaderPage = "SHADERS";

    // renkler
    static readonly Color Bg1 = Color.FromArgb(22, 24, 31), Bg2 = Color.FromArgb(12, 13, 17), Line = Color.FromArgb(40, 255, 255, 255);
    static readonly Color Accent = Color.FromArgb(255, 150, 66), TextC = Color.FromArgb(234, 237, 243), Dim = Color.FromArgb(132, 140, 154);
    static readonly Color SelBg = Color.FromArgb(36, 41, 53), Card = Color.FromArgb(27, 30, 39);
    static readonly Color Good = Color.FromArgb(108, 226, 148), Warn = Color.FromArgb(255, 196, 86), Bad = Color.FromArgb(255, 110, 110), Neutral = Color.FromArgb(210, 214, 224);

    readonly List<Item> all = new();
    readonly string[] pages;
    readonly W.Hook hook, mouseHook;
    readonly System.Windows.Forms.Timer timer = new() { Interval = 250 };
    readonly Queue<(DateTime t, float ms)> hist = new();
    readonly LogTail tail = new();
    readonly bool preview;
    int page, row, pid, ticks;
    bool open = true, codeOk, counting;
    const string ProbeGatherOff = "probegather_off_028";
    const string ProbeGatherOn = "probegather_on_029";
    readonly HashSet<string> done = new();
    bool migrated;
    string lang = "en";
    bool Rtl => Loc.IsRtl(lang);
    long modBase, cacheFiles = -1, cacheBytes;
    float ms;
    IntPtr game;
    string run, info = "";
    DateTime infoTill;

    protected override bool ShowWithoutActivation => true;
    protected override CreateParams CreateParams
    {
        get
        {
            var p = base.CreateParams;
            p.ExStyle |= 0x08000000 | 0x80 | 0x8 | 0x80000 | 0x20; // odak almaz, ustte, tiklama gecirir (fare kancadan gelir)
            return p;
        }
    }

    // Son cizimdeki sekme ve satir kutulari (fare icin).
    readonly List<(RectangleF r, int n)> tabHits = new(), rowHits = new();

    void G(string pg, string key, string name, string note, bool off = false) => all.Add(new Item { Page = pg, Key = key, Name = name, Note = note, Off = off });
    void V(string pg, string key, string name, string note, long rva, params float[] s) => all.Add(new Item { Page = pg, Key = key, Name = name, Note = note, Rva = rva, Steps = s });
    void L(string pg, string key, string name, string note, params float[] s) => all.Add(new Item { Page = pg, Key = key, Name = name, Note = note, Live = key, Steps = s });
    void Patched(long imm, long at, string head) { var x = all[^1]; x.Imm = imm; x.ImmAt = at; x.ImmHead = head; }
    void A(string pg, string name, string note, Action a) => all.Add(new Item { Page = pg, Key = "act:" + name, Name = name, Note = note, Run = a });
    void ADyn(string pg, string key, Func<string> name, string note, Action a) => all.Add(new Item { Page = pg, Key = "act:" + key, DynamicName = name, Note = note, Run = a });
    void I(string pg, string name, string note, Func<string> val, Func<int> tone = null) => all.Add(new Item { Page = pg, Key = "info:" + name, Name = name, Note = note, Info = val, Tone = tone ?? (() => 0) });

    public Menu(bool preview = false)
    {
        this.preview = preview;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        BackColor = Bg2;
        Opacity = 0.95;
        DoubleBuffered = true;
        Size = new Size(480, 640);
        Location = new Point(1300, 60);
        using (var rp = Round(new RectangleF(0, 0, Width, Height), 16)) Region = new Region(rp);

        const string g = "PASSES", x9 = "RISKY", m = "DISTANCE", i = "LIGHT", o = "TOOLS";
        G(g, "bvhskin", "RT character skinning", "Ray-traced light on characters. Off: no visible change, a bit faster", true);
        G(g, "fog", "Clouds and fog (all)", "All clouds and fog. Off: clear sky, big fps gain");
        G(x9, "fogvol", "Ground fog", "Low fog near the ground. Off: faster, may leave smears");
        G(x9, "cloudbake", "Cloud data + sky light", "Moving clouds and sky light. Off: clouds stop moving");
        G(g, "sptrace", "Screen probes: ray trace", "Bounce light from what is on screen. Off: picture looks the same", true);
        G(g, "sprays", "Screen probes: ray setup", "Bounce light from what is on screen. Off: picture looks the same", true);
        G(g, "spfilter", "Screen probes: filter", "Bounce light from what is on screen. Off: picture looks the same", true);
        G(g, "spinject", "Screen probes: inject", "Bounce light from what is on screen. Off: picture looks the same", true);
        G(g, "probegather", "World probes: gather", "Bounce light from the world. On: more natural light indoors and in shade");
        G(g, "probes", "World probes (all)", "All bounce light. Off: shadows go flat, player glows at night");
        G(x9, "refl", "Reflections", "Mirror and glass reflections. Off: no fps gain, may smear");
        G(x9, "dof", "Blur, lens, skin light", "Depth blur, lens effects, skin glow. Off: no fps gain");
        G(x9, "water", "Water sim (breaks hair too)", "Water movement. Off: breaks hair and sea, no fps gain");
        G(x9, "shadow", "Shadows", "Sun and object shadows. Off: looks wrong, no fps gain");
        G(x9, "ao", "Ambient occlusion", "Soft dark in corners and creases. Off: no fps gain");
        G(x9, "farshadow", "Far shadows", "Shadows far away. Off: no fps gain");
        G(x9, "rt", "RT resolve", "Last step of ray-traced light. Off: no fps gain");
        V(m, "lod", "Object detail distance", "How far detailed models reach. Higher = nicer, slower", 0xa15e200, 0.05f, 0.1f, 0.15f, 0.25f, 0.35f, 0.5f, 0.75f, 1f, 1.5f);
        Patched(0x224360b, 0x224360f, "8905EBABF107"); // mov eax, imm ; mov [lod], eax
        V(m, "small", "Small object culling", "Hides small far objects. Lower = more objects, slower", 0x684984c, 0.5f, 1f, 1.5f, 2f, 2.5f, 3.5f, 5f, 7f);
        Patched(0x2243657, 0x2243651, "C705F1616004"); // mov dword [small], imm
        V(m, "veh", "Vehicle detail cut", "Simpler cars at a distance. Lower = nicer, slower", 0x8fe0850, 0f, 0.5f, 1f, 1.5f, 2f, 3f);
        Patched(0x2243726, 0x2243720, "C70526D1D906"); // mov dword [veh], imm
        all.Add(new Item { Page = m, Key = "step", Name = "Game speed at low fps (ms)",
            Note = "67 = the game's own: slow motion under 15 fps; 100+ = world at real speed (idea: El1xr / Mandy)",
            GameStep = true, Steps = new[] { 67f, 100f, 125f, 200f } });
        L(i, "ambient", "Ambient light", "Brightens shadows that are too black", 0.3f, 0.6f, 0.8f, 1f, 1.3f, 1.6f, 2f, 3f);
        L(i, "texmax", "Texture size limit", "1 = no limit. Lower = blurrier, uses less video memory", 1f, 256f, 512f, 1024f, 2048f, 4096f);
        L(i, "shade", "Crease shading", "Darkens folds and corners for depth", 0f, 0.3f, 0.6f, 1f);
        // 12-02 (v0.2.8): live settings of the new exe (@sharpen, @fpscap, @pipewait).
        L(i, "sharpen", "Sharpening", "Crisper picture, 0 = off. Works with the Series S profile", 0f, 0.3f, 0.6f, 0.95f, 1.3f);
        L(i, "fpscap", "Frame limit", "Steadier picture: fps never goes above this. 0 = no limit", 0f, 20f, 25f, 30f);
        L(o, "fps_wave", "FPS boost", "1 = on (default), 0 = off: back to v0.2.7 if the picture breaks", 1f, 0f);
        const string fl = "POP";
        G(fl, "hzbcpu", "CPU occluder image", "Objects vanishing? Stand still, turn this off: back = found it");
        G(fl, "hzb", "Occlusion map (all)", "Objects vanishing? Stand still, turn this off: back = found it");
        G(fl, "cullprev", "Previous frame culling", "Objects vanishing? Stand still, turn this off: back = found it");
        const string cr = "CRASH";
        G(cr, "killfx", "Kill screen effect", "Effect that can crash the game. Off: safer", true);
        G(cr, "bloodcut", "Blood decal cut", "Effect that can crash the game. Off: safer");
        G(cr, "blooddecal", "Blood decal draw", "Effect that can crash the game. Off: safer");
        G(cr, "ptfxhit", "Hit particles", "Effect that can crash the game. Off: safer");
        const string sh = ShaderPage;
        I(sh, "Pipelines being made now", "made when the game shows a new effect or model; stutter ends at 0",
            () => tail.FpsSeen ? tail.BeingMade.ToString("N0", Inv) : "-", () => !tail.FpsSeen ? 0 : tail.BeingMade > 0 ? 2 : 1);
        I(sh, "Draws waiting (per frame)", "draws without a ready pipeline are skipped: missing hair/objects",
            () => tail.FpsSeen ? tail.Dropped.ToString("N0", Inv) : "-", () => !tail.FpsSeen ? 0 : tail.Dropped > 0 ? 3 : 1);
        L(sh, "pipewait", "Missing objects vs stutter", "Shader wait per frame (ms). Higher = fewer missing faces and objects, more hitches", 500f, 1000f, 2000f, 5000f);
        I(sh, "Pipelines compiled new", "built from scratch by the driver this run (the slow kind)",
            () => tail.Made.ToString("N0", Inv), () => tail.Made > 0 ? 2 : 0);
        I(sh, "Loaded from cache", "ready from earlier runs (fast)",
            () => tail.Loaded.ToString("N0", Inv), () => tail.Loaded > 0 ? 1 : 0);
        I(sh, "Pipelines set up this run", "new + cached ones this session used",
            () => tail.Created.ToString("N0", Inv));
        I(sh, "Shaders translated this run", "Xbox shaders turned into PC shaders",
            () => tail.Translated.ToString("N0", Inv));
        I(sh, "Known from earlier runs", "pipelines / shaders seen on this PC before",
            () => tail.KnownPipes > 0 ? $"{tail.KnownPipes.ToString("N0", Inv)} / {tail.KnownShaders.ToString("N0", Inv)}" : "-");
        I(sh, "Shader cache on disk", "filled by Prepare; deleting it makes the first start very slow",
            () => cacheFiles < 0 ? "-" : $"{cacheFiles.ToString("N0", Inv)} · {(cacheBytes / 1048576.0).ToString("0", Inv)} MB", () => cacheFiles < 0 ? 0 : cacheFiles < 10000 ? 2 : 1);
        L(o, "fg", "Frame generation (iGPU)", "1 = off; game must be started with -Fg (new exe)", 1f, 2f, 3f);
        L(o, "audio", "Sound", "0 = off (saves CPU), 1 = on", 0f, 1f);
        A(o, "Take screenshot", "to desktop, no menu", Shot);
        ADyn(o, "lang", () => F("Language: {0}", Loc.NativeName(lang)), "switch language", () => { lang = Loc.Next(lang); SaveFile(Auto); });
        A(o, "Full image (all on)", "every pass runs", () => { foreach (var x in all.Where(x => x.IsGroup && x.Key != "killfx")) x.Off = false; Apply(); });
        // Balanced: screen probes, probes, reflections, shadows, AO and culling stay on (with them off the player glows
        // white at night); killfx off (GPU hang suspect). 12-01: the user's set (both 4 GB and 8 GB): RT character
        // skinning, world probe gather and depth of field back on (earlier note: probe gather off had fixed the night picture).
        // 12-02 (v0.2.8): world probe gather off again: with it on NPCs and the player get artifacts.
        // 12-03: clouds, fog, ground fog and cloud data stay ON in Balanced (user's choice).
        A(o, "Balanced preset", "RT, kill/blood effects off", () => { foreach (var x in all.Where(x => x.IsGroup)) x.Off = x.Key is "farshadow" or "rt" or "killfx" or "bloodcut" or "blooddecal" or "ptfxhit"; Apply(); });
        foreach (var n in new[] { 1, 2, 3 })
        {
            ADyn(o, $"save_{n}", () => F("Save {0}", n), "stores the current set", () => { SaveFile(Slot(n)); Say(F("saved: {0}", n)); });
            ADyn(o, $"load_{n}", () => F("Load {0}", n), "loads the stored set", () => LoadSlot(n));
        }
        pages = all.Select(x => x.Page).Distinct().ToArray();
        if (preview) return;

        try
        {
            if (File.Exists(Auto)) LoadFile(Auto);
            else done.Add(ProbeGatherOff); // new state: the launcher's first skip set already has it off
            if (migrated) Apply(); // rewrite skip.txt + modmenu.json once with the one-time change
        }
        catch (Exception e) { Say(e.Message); }
        if (Loc.FromOldWolfSettings(Local) is { Length: > 0 } launcherLang) lang = launcherLang;
        tail.Path = LogArg;
        timer.Tick += (_, _) => { try { Tick(); } catch (Exception e) { Say(e.Message); } Invalidate(); };
        timer.Start();
        hook = OnKey;
        W.SetWindowsHookEx(13, hook, W.GetModuleHandleW(null), 0);
        mouseHook = OnMouse;
        W.SetWindowsHookEx(14, mouseHook, W.GetModuleHandleW(null), 0);
    }

    string T(string key) => Loc.T(lang, key);
    string F(string key, params object[] args) => Loc.F(lang, key, args);
    string ItemName(Item x) => x.DynamicName != null ? x.DynamicName() : T(x.Name);
    static string Slot(int n) => Path.Combine(State, "modmenu_" + n + ".json");
    List<Item> Rows => all.Where(x => x.Page == pages[page]).ToList();
    void Say(string s) { info = s; infoTill = DateTime.Now.AddSeconds(5); }

    void Tick()
    {
        ticks++;
        Find();
        if (tail.Path == null && ticks % 40 == 1) tail.Path = NewestLog();
        if (ticks % 4 == 0) tail.Poll();
        if (ticks % 120 == 1) CountCache();
    }

    // --log verilmediyse: son 15 dakikada yazilmis en yeni victory_simo_*\run.log
    static string NewestLog()
    {
        var dirs = new[] { Path.Combine(Local, "OldWolf", "logs"), Path.Combine(Local, "RpfViewer", "boot") };
        return dirs.Where(Directory.Exists)
            .SelectMany(d => Directory.EnumerateDirectories(d, "victory_simo_*"))
            .Select(d => new FileInfo(Path.Combine(d, "run.log")))
            .Where(f => f.Exists && (DateTime.Now - f.LastWriteTime).TotalMinutes < 15)
            .OrderByDescending(f => f.LastWriteTime)
            .FirstOrDefault()?.FullName;
    }

    void CountCache()
    {
        if (counting) return;
        counting = true;
        Task.Run(() =>
        {
            try
            {
                var d = new DirectoryInfo(Path.Combine(CacheDir, "shaders"));
                long n = 0, b = 0;
                if (d.Exists) foreach (var f in d.EnumerateFiles("*", SearchOption.AllDirectories)) { n++; b += f.Length; }
                cacheFiles = d.Exists ? n : -1;
                cacheBytes = b;
            }
            catch { }
            counting = false;
        });
    }

    IntPtr OnKey(int c, IntPtr w, IntPtr l)
    {
        if (c >= 0 && game != IntPtr.Zero && W.GetForegroundWindow() == game)
        {
            int vk = Marshal.ReadInt32(l);
            int flags = Marshal.ReadInt32(l, 8);
            bool ext = (flags & 1) != 0;
            bool down = w == (IntPtr)0x100 || w == (IntPtr)0x104;
            // Alt / Ctrl / Win basiliyken (Alt+Tab, Ctrl+Shift+Esc, Win+...) hicbir tusu yutma: Windows'a gitsin.
            bool sys = (flags & 0x20) != 0                                   // LLKHF_ALTDOWN
                || (W.GetAsyncKeyState(0x11) & 0x8000) != 0                  // Ctrl
                || (W.GetAsyncKeyState(0x5B) & 0x8000) != 0                  // sol Win
                || (W.GetAsyncKeyState(0x5C) & 0x8000) != 0;                 // sag Win
            if (sys) return W.CallNextHookEx(IntPtr.Zero, c, w, l);
            if (vk == 0x2D || vk == 0x60 || vk == 0x30 || vk == 0x77) // Insert, Numpad 0, ust sira 0, F8 (numpad'siz klavyeler)
            {
                if (down) { open = !open; Visible = open; }
                return (IntPtr)1;
            }
            int k = Num(vk, ext);
            if (open && k >= 0)
            {
                if (down) BeginInvoke(() => Press(k));
                return (IntPtr)1;
            }
        }
        return W.CallNextHookEx(IntPtr.Zero, c, w, l);
    }

    // Menu acikken tusu numpad karsiligina cevirir, degilse -1. Numpad (NumLock acik/kapali) ve
    // numpad'siz klavyeler icin: ok tuslari, Enter, Tab / PageUp / PageDown. Kapaliyken hepsi oyuna gider.
    static int Num(int vk, bool ext)
    {
        if (vk >= 0x60 && vk <= 0x69) return vk - 0x60;
        return vk switch
        {
            0x26 => 8, 0x28 => 2, 0x25 => 4, 0x27 => 6, // oklar (numpad oklari da)
            0x0C => 5, 0x0D => 5,                        // numpad 5 (NumLock kapali), Enter
            0x24 when !ext => 7, 0x21 when !ext => 9,   // numpad 7 / 9 (NumLock kapali)
            0x21 => 7, 0x22 when ext => 9, 0x09 => 9,   // gercek PageUp / PageDown, Tab
            _ => -1
        };
    }

    void Press(int k)
    {
        var r = Rows;
        row = Math.Clamp(row, 0, r.Count - 1);
        var x = r[row];
        switch (k)
        {
            case 8: row = (row + r.Count - 1) % r.Count; break;
            case 2: row = (row + 1) % r.Count; break;
            case 7: page = (page + pages.Length - 1) % pages.Length; row = 0; break;
            case 9: page = (page + 1) % pages.Length; row = 0; break;
            case 5:
                if (x.Run != null) x.Run();
                else if (x.IsGroup) { x.Off = !x.Off; Apply(); }
                break;
            case 4:
            case 6:
                if (x.Steps != null)
                {
                    x.At = Math.Clamp((x.At < 0 ? Near(x) : x.At) + (k == 6 ? 1 : -1), 0, x.Steps.Length - 1);
                    Apply();
                }
                else if (x.IsGroup) { var o4 = new[] { 1, 4, 2, 0 }; x.Rate = o4[Math.Clamp(Array.IndexOf(o4, x.Rate) + (k == 6 ? 1 : -1), 0, 3)]; Apply(); }
                break;
        }
        Invalidate();
    }

    int Near(Item x)
    {
        float v = x.Rva != 0 ? ReadF(x.Rva) ?? x.Steps[0] : 0.6f;
        return Enumerable.Range(0, x.Steps.Length).MinBy(n => Math.Abs(x.Steps[n] - v));
    }

    void Find()
    {
        var p = Process.GetProcessesByName(GameProcess).FirstOrDefault();
        if (p == null) { game = IntPtr.Zero; pid = 0; run = null; modBase = 0; if (Visible) Visible = false; return; }
        if (p.Id != pid) { pid = p.Id; modBase = 0; codeOk = false; run = null; hist.Clear(); }
        game = p.MainWindowHandle;
        var sb = new StringBuilder(256);
        W.GetWindowTextW(game, sb, 256);
        var mt = Regex.Match(sb.ToString(), @"([\d.]+) ms/frame");
        if (mt.Success)
        {
            ms = float.Parse(mt.Groups[1].Value, Inv);
            hist.Enqueue((DateTime.Now, ms));
            while (hist.Count > 0 && (DateTime.Now - hist.Peek().t).TotalSeconds > 10) hist.Dequeue();
        }
        if (modBase == 0)
            foreach (ProcessModule mod in p.Modules)
                if (mod.ModuleName.StartsWith("victory-image-b99f876b"))
                {
                    modBase = mod.BaseAddress.ToInt64();
                    var b = Read(0x1df504d, 8); // bildigimiz surum mu
                    codeOk = b != null && Convert.ToHexString(b) is "C5F81105AB913608" or "C5F81105AF913608";
                    break;
                }
        if (run == null) { run = SkipFile; Apply(); }
        if (!open) return;
        bool fg = W.GetForegroundWindow() == game;
        if (Visible != fg) Visible = fg;
        if (fg && W.GetWindowRect(game, out var r))
        {
            var q = new Point(r.Rt - Width - 16, r.T + 44);
            if (Location != q) Location = q;
        }
    }

    byte[] Read(long rva, int n)
    {
        var h = W.OpenProcess(0x410, false, pid);
        if (h == IntPtr.Zero) return null;
        var b = new byte[n];
        bool k = W.ReadProcessMemory(h, (IntPtr)(modBase + rva), b, (IntPtr)n, out _);
        W.CloseHandle(h);
        return k ? b : null;
    }

    float? ReadF(long rva)
    {
        if (!codeOk) return null;
        var b = Read(rva, 4);
        return b == null ? null : BitConverter.ToSingle(b);
    }

    bool WriteF(long rva, float v)
    {
        if (!codeOk) return false;
        var h = W.OpenProcess(0x438, false, pid);
        if (h == IntPtr.Zero) return false;
        bool k = W.WriteProcessMemory(h, (IntPtr)(modBase + rva), BitConverter.GetBytes(v), (IntPtr)4, out _);
        W.CloseHandle(h);
        return k;
    }

    /// Writes bytes over the title's code (the page is made writable for the write, then put back).
    bool WriteCode(long rva, byte[] bytes)
    {
        if (!codeOk) return false;
        var h = W.OpenProcess(0x438, false, pid);
        if (h == IntPtr.Zero) return false;
        var a = (IntPtr)(modBase + rva);
        bool k = W.VirtualProtectEx(h, a, (IntPtr)bytes.Length, 0x40, out uint old);
        k = k && W.WriteProcessMemory(h, a, bytes, (IntPtr)bytes.Length, out _);
        W.VirtualProtectEx(h, a, (IntPtr)bytes.Length, old, out _);
        W.FlushInstructionCache(h, a, (IntPtr)bytes.Length);
        W.CloseHandle(h);
        return k;
    }

    // The game moves its world clamp(frame time, ..., 1/15 s) per frame (+0x2226040): below 15 fps the world runs
    // slow. The two loads of that ceiling (vmovss xmm, [rip+disp32]) are pointed at another constant the image has.
    // Places and constants from ProjectLeonida/mandy hooks.rs (after kylepelham/El1xr 9372c47f, GPL-3.0), 1.0.2.1.
    static readonly (long at, string op)[] StepLoads = { (0x2226045, "C5FA101D"), (0x2226833, "C5FA1005") };
    static readonly (int ms, float v, long rva)[] StepConsts = { (67, 1f / 15f, 0x6159ec0), (100, 0.1f, 0x6159dfc), (125, 0.125f, 0x615a6b8), (200, 0.2f, 0x6159f8c) };

    bool SetGameStep(int ms)
    {
        if (!codeOk) return false;
        var c = StepConsts.FirstOrDefault(s => s.ms == ms);
        if (c.rva == 0) return false;
        // Every constant must hold its value, and each load must point at one of them: else this is another build.
        foreach (var s in StepConsts)
            if (Read(s.rva, 4) is not { } b || BitConverter.ToSingle(b) != s.v) return false;
        foreach (var (at, op) in StepLoads)
        {
            if (Read(at, 8) is not { } b || Convert.ToHexString(b, 0, 4) != op) return false;
            long target = at + 8 + BitConverter.ToInt32(b, 4);
            if (!StepConsts.Any(s => s.rva == target)) return false;
        }
        foreach (var (at, _) in StepLoads)
            if (!WriteCode(at + 4, BitConverter.GetBytes((int)(c.rva - (at + 8))))) return false;
        return true;
    }

    void Apply()
    {
        try
        {
            var t = new StringBuilder("# mod menu\n");
            foreach (var x in all.Where(x => x.IsGroup && x.Rate != 0))
            {
                var f = Path.Combine(Boot, "skip_" + x.Key + ".txt");
                if (File.Exists(f)) t.Append(x.Rate == 1 ? "%0\n" : "%" + x.Rate + "\n").Append(File.ReadAllText(f)).Append('\n'); else Say(F("missing: {0}", f));
            }
            foreach (var x in all.Where(x => x.Live != null && x.At >= 0)) t.Append('@').Append(x.Live).Append('=').Append(x.Steps[x.At].ToString(Inv)).Append('\n');
            if (run != null) { Directory.CreateDirectory(Path.GetDirectoryName(SkipFile)); File.WriteAllText(SkipFile, t.ToString()); }
            foreach (var x in all.Where(x => x.Rva != 0 && x.At >= 0 && modBase != 0))
            {
                if (!WriteF(x.Rva, x.Steps[x.At])) Say(F("write failed: {0}", ItemName(x)));
                // Kalite yamasi takiliysa (baslaticinin varsayilani) onun sabiti de: oyun geri yazinca da bizim deger kalsin.
                if (x.Imm != 0 && codeOk && Read(x.ImmAt, x.ImmHead.Length / 2) is { } head && Convert.ToHexString(head) == x.ImmHead)
                    WriteCode(x.Imm, BitConverter.GetBytes(x.Steps[x.At]));
            }
            foreach (var x in all.Where(x => x.GameStep && x.At >= 0 && modBase != 0))
                if (!SetGameStep((int)x.Steps[x.At])) Say(F("write failed: {0}", ItemName(x)));
            SaveFile(Auto);
            hist.Clear(); // ortalama yeni ayarla baslasin
        }
        catch (Exception e) { Say(e.Message); }
    }

    void SaveFile(string f)
    {
        var s = new Saved { En = lang == "en", Lang = lang, Done = done.ToList() };
        foreach (var x in all)
            if (x.IsGroup) { s.Skip[x.Key] = x.Off; s.Rate[x.Key] = x.Rate; }
            else if (x.Steps != null) s.Val[x.Key] = x.At;
        File.WriteAllText(f, JsonSerializer.Serialize(s));
    }

    void LoadFile(string f)
    {
        var s = JsonSerializer.Deserialize<Saved>(File.ReadAllText(f));
        if (f == Auto)
        {
            string savedLang = Loc.Normalize(s.Lang);
            if (!string.IsNullOrEmpty(savedLang)) lang = savedLang;
            else if (s.En.HasValue) lang = s.En.Value ? "en" : "tr";
        }
        // Eski kayitlar: bulut isinlari artik "bulut ve sis (hepsi)" icinde.
        if (!s.Skip.ContainsKey("fog") && s.Skip.TryGetValue("cloudmarch", out var old)) s.Skip["fog"] = old;
        foreach (var x in all)
            if (x.IsGroup) { if (s.Rate.TryGetValue(x.Key, out var rt)) x.Rate = rt; else if (s.Skip.TryGetValue(x.Key, out var b)) x.Off = b; }
            else if (x.Steps != null && s.Val.TryGetValue(x.Key, out var n)) x.At = Math.Clamp(n, -1, x.Steps.Length - 1);
        if (f != Auto) return;
        foreach (var d in s.Done ?? new()) done.Add(d);
        // v0.2.8: world probe gather on = artifacts on NPCs and the player (user 12-02); turn it off once for
        // everyone who saved a state before. They can turn it back on; it stays as they set it afterwards.
        if (done.Add(ProbeGatherOff) && all.FirstOrDefault(x => x.IsGroup && x.Key == "probegather") is { } pg)
        {
            pg.Off = true;
            migrated = true;
        }
        // v0.2.9 (12-04): the spots on people were not from this group (they stay with it off), and with it
        // off the phone screen was black (shader e07a678d3f79d4cd, now out of the group). Back on once.
        if (done.Add(ProbeGatherOn) && all.FirstOrDefault(x => x.IsGroup && x.Key == "probegather") is { } pgOn)
        {
            pgOn.Off = false;
            migrated = true;
        }
    }

    void LoadSlot(int n)
    {
        if (!File.Exists(Slot(n))) { Say(F("{0} is empty", n)); return; }
        LoadFile(Slot(n));
        Apply();
        Say(F("loaded: {0}", n));
    }

    void Shot()
    {
        if (game == IntPtr.Zero || !W.GetWindowRect(game, out var r)) return;
        using var b = new Bitmap(r.Rt - r.L, r.B - r.T);
        using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); W.PrintWindow(game, dc, 2); g.ReleaseHdc(dc); }
        var f = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Desktop), $"gta6_rx580_{ms:0}ms_{DateTime.Now:HHmmss}.png");
        b.Save(f, ImageFormat.Png);
        Say(Path.GetFileName(f));
    }

    // ---- cizim ----

    static GraphicsPath Round(RectangleF r, float rad)
    {
        var p = new GraphicsPath();
        float d = rad * 2;
        p.AddArc(r.X, r.Y, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }

    static void Fill(Graphics g, Color c, RectangleF r, float rad)
    {
        using var p = Round(r, rad);
        using var b = new SolidBrush(c);
        g.FillPath(b, p);
    }

    static Color ToneColor(int t) => t switch { 1 => Good, 2 => Warn, 3 => Bad, _ => Neutral };

    static bool HasArabic(string s) => !string.IsNullOrEmpty(s) && s.Any(c => c >= '\u0600' && c <= '\u06FF');

    // Renkli kapsul: deger yazisi (LTR'de sagdan, RTL'de soldan hizali)
    static void Pill(Graphics g, string s, Font f, Color fg, float anchor, float y, float h, bool arrows = false, bool rtl = false, StringFormat rtlFmt = null)
    {
        var sz = g.MeasureString(s, f);
        float w = sz.Width + 18;
        float rx = rtl ? anchor : anchor - w;
        var r = new RectangleF(rx, y + (h - 22) / 2, w, 22);
        Fill(g, Color.FromArgb(40, fg), r, 11);
        using var b = new SolidBrush(fg);
        if (rtl && rtlFmt != null && HasArabic(s))
            g.DrawString(s, f, b, new RectangleF(r.X, r.Y + (22 - sz.Height) / 2, r.Width, sz.Height + 2), rtlFmt);
        else
            g.DrawString(s, f, b, r.X + 9, r.Y + (22 - sz.Height) / 2);
        if (arrows)
        {
            using var a = new SolidBrush(Color.FromArgb(150, fg));
            g.DrawString("‹", f, a, r.X - 14, r.Y + (22 - sz.Height) / 2);
            g.DrawString("›", f, a, r.Right + 3, r.Y + (22 - sz.Height) / 2);
        }
    }

    void Draw(Graphics g)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        int Wd = Width, Ht = Height;
        bool rtl = Rtl;
        using var sfRtl = new StringFormat(StringFormatFlags.DirectionRightToLeft) { Alignment = StringAlignment.Near };
        using var sfRtlCenter = new StringFormat(StringFormatFlags.DirectionRightToLeft) { Alignment = StringAlignment.Center };
        using var sfLtr = new StringFormat();
        var sf = rtl ? sfRtl : sfLtr;
        using (var bg = new LinearGradientBrush(new Rectangle(0, 0, Wd, Ht), Bg1, Bg2, 90f)) g.FillRectangle(bg, 0, 0, Wd, Ht);
        using (var edge = new Pen(Line)) using (var rp = Round(new RectangleF(0.5f, 0.5f, Wd - 1, Ht - 1), 16)) g.DrawPath(edge, rp);

        using var fTitle = new Font("Segoe UI Semibold", 8.5f);
        using var fBig = new Font("Segoe UI Semibold", 20f);
        using var fRow = new Font("Segoe UI", 10.5f);
        using var fVal = new Font("Segoe UI Semibold", 9f);
        using var fSmall = new Font("Segoe UI", 8.5f);
        using var fTab = new Font("Segoe UI Semibold", 8f);
        using var accent = new SolidBrush(Accent);
        using var text = new SolidBrush(TextC);
        using var dim = new SolidBrush(Dim);

        // ust: baslik + fps
        float avg = hist.Count > 0 ? hist.Average(h => h.ms) : ms;
        string fps = ms > 0 ? (1000 / Math.Max(avg, 1)).ToString("0.0", Inv) : "--";
        var fpsSz = g.MeasureString(fps, fBig);
        string unit = "fps";
        var unitSz = g.MeasureString(unit, fSmall);
        string sub = ms > 0 ? $"{avg.ToString("0.0", Inv)} ms · {T("10 s average")}" : T("waiting for the game");
        if (rtl)
        {
            var titleSz = g.MeasureString("OLD WOLF", fTitle);
            g.DrawString("OLD WOLF", fTitle, accent, Wd - 18 - titleSz.Width, 16);
            g.DrawString(T("mod menu"), fSmall, dim, new RectangleF(130, 16.5f, Wd - 18 - titleSz.Width - 134, 20), sfRtl);
            using (var fb = new SolidBrush(ms <= 0 ? Dim : avg < 50 ? Good : avg < 85 ? Warn : Bad)) g.DrawString(fps, fBig, fb, 18, 6);
            g.DrawString(unit, fSmall, dim, 18 + fpsSz.Width - 4, 22);
            g.DrawString(sub, fSmall, dim, new RectangleF(130, 36, Wd - 148, 20), sfRtl);
        }
        else
        {
            g.DrawString("OLD WOLF", fTitle, accent, 18, 16);
            g.DrawString(T("mod menu"), fSmall, dim, 18 + g.MeasureString("OLD WOLF", fTitle).Width, 16.5f);
            float fpsX = Wd - 18 - unitSz.Width - fpsSz.Width + 4;
            using (var fb = new SolidBrush(ms <= 0 ? Dim : avg < 50 ? Good : avg < 85 ? Warn : Bad)) g.DrawString(fps, fBig, fb, fpsX, 6);
            g.DrawString(unit, fSmall, dim, Wd - 18 - unitSz.Width, 22);
            g.DrawString(sub, fSmall, dim, 18, 36);
        }

        // kare suresi grafigi (son 10 sn)
        var gr = new RectangleF(18, 58, Wd - 36, 28);
        Fill(g, Color.FromArgb(14, 255, 255, 255), gr, 6);
        var pts = hist.ToArray();
        if (pts.Length > 1)
        {
            float top = Math.Max(100, pts.Max(p => p.ms));
            var now = DateTime.Now;
            var line = pts.Select(p => new PointF(
                gr.Right - 4 - (float)((now - p.t).TotalSeconds / 10.0) * (gr.Width - 8),
                gr.Bottom - 3 - Math.Min(p.ms / top, 1f) * (gr.Height - 6))).ToArray();
            var clip = g.Clip;
            g.SetClip(gr, CombineMode.Intersect);
            using (var area = new GraphicsPath())
            {
                area.AddLines(line);
                area.AddLine(line[^1].X, gr.Bottom - 2, line[0].X, gr.Bottom - 2);
                area.CloseFigure();
                using var ab = new SolidBrush(Color.FromArgb(46, Accent));
                g.FillPath(ab, area);
            }
            using (var lp = new Pen(Accent, 1.6f)) g.DrawLines(lp, line);
            g.Clip = clip;
        }
        else
        {
            using var dp = new Pen(Color.FromArgb(50, 255, 255, 255)) { DashStyle = DashStyle.Dash };
            g.DrawLine(dp, gr.X + 6, gr.Y + gr.Height / 2, gr.Right - 6, gr.Y + gr.Height / 2);
        }

        // sekmeler (sigmazsa alt satira)
        float tx = rtl ? Wd - 18 : 18, ty = 98;
        tabHits.Clear();
        rowHits.Clear();
        for (int n = 0; n < pages.Length; n++)
        {
            string s = T(pages[n]);
            float w = g.MeasureString(s, fTab).Width + 12;
            RectangleF r;
            if (rtl)
            {
                if (tx - w < 18) { tx = Wd - 18; ty += 30; }
                r = new RectangleF(tx - w, ty, w, 24);
                tx -= w + 4;
            }
            else
            {
                if (tx + w > Wd - 18) { tx = 18; ty += 30; }
                r = new RectangleF(tx, ty, w, 24);
                tx += w + 4;
            }
            tabHits.Add((r, n));
            if (n == page)
            {
                Fill(g, Accent, r, 12);
                using var dark = new SolidBrush(Color.FromArgb(24, 18, 12));
                if (rtl) g.DrawString(s, fTab, dark, new RectangleF(r.X, r.Y + 4.5f, r.Width, 18), sfRtlCenter);
                else g.DrawString(s, fTab, dark, r.X + 6, r.Y + 4.5f);
            }
            else
            {
                Fill(g, Color.FromArgb(18, 255, 255, 255), r, 12);
                if (rtl) g.DrawString(s, fTab, dim, new RectangleF(r.X, r.Y + 4.5f, r.Width, 18), sfRtlCenter);
                else g.DrawString(s, fTab, dim, r.X + 6, r.Y + 4.5f);
            }
        }
        float y = ty + 36;

        // SHADERS sayfasi: durum karti
        if (pages[page] == ShaderPage)
        {
            bool noLog = !preview && tail.Path == null;
            bool building = tail.FpsSeen && (tail.BeingMade > 0 || tail.Dropped > 0);
            var card = new RectangleF(18, y, Wd - 36, 58);
            Fill(g, Card, card, 10);
            Color sc = noLog || !tail.FpsSeen ? Dim : building ? Warn : Good;
            bool making = tail.BeingMade > 0;
            string head = noLog ? T("No game log found")
                : !tail.FpsSeen ? T("Waiting for the game...")
                : making ? T("Building pipelines")
                : building ? T("Some draws have no pipeline")
                : T("All pipelines ready");
            string sub2 = noLog ? T("start the game from Old Wolf")
                : making ? F("{0} in progress · objects may be missing", tail.BeingMade)
                : building ? F("{0} draws a frame skipped, none being built", tail.Dropped)
                : tail.FpsSeen ? T("no stutter from shader building") : "";
            using var hb = new SolidBrush(sc);
            using var fh = new Font("Segoe UI Semibold", 11f);
            if (rtl)
            {
                using (var dot = new SolidBrush(sc)) g.FillEllipse(dot, card.Right - 23, card.Y + 15, 9, 9);
                g.DrawString(head, fh, hb, new RectangleF(card.X + 12, card.Y + 8, card.Width - 42, 22), sfRtl);
                g.DrawString(sub2, fSmall, dim, new RectangleF(card.X + 12, card.Y + 30, card.Width - 42, 20), sfRtl);
            }
            else
            {
                using (var dot = new SolidBrush(sc)) g.FillEllipse(dot, card.X + 14, card.Y + 15, 9, 9);
                g.DrawString(head, fh, hb, card.X + 30, card.Y + 8);
                g.DrawString(sub2, fSmall, dim, card.X + 30, card.Y + 30);
            }
            var bar = new RectangleF(card.X + 14, card.Bottom - 7, card.Width - 28, 3);
            Fill(g, Color.FromArgb(22, 255, 255, 255), bar, 1.5f);
            if (making)
            {
                float seg = bar.Width * 0.28f;
                float t = (float)(DateTime.Now.TimeOfDay.TotalMilliseconds % 1600 / 1600.0);
                float x0 = bar.X + (bar.Width + seg) * t - seg;
                var s = RectangleF.Intersect(bar, new RectangleF(x0, bar.Y, seg, bar.Height));
                if (s.Width > 1) Fill(g, Warn, s, 1.5f);
            }
            else if (building) Fill(g, Color.FromArgb(150, Warn), bar, 1.5f);
            else if (tail.FpsSeen && !noLog) Fill(g, Good, bar, 1.5f);
            y += 68;
        }

        // satirlar
        var rows = Rows;
        const int rh = 30;
        for (int n = 0; n < rows.Count; n++, y += rh)
        {
            var it = rows[n];
            bool on = n == row;
            rowHits.Add((new RectangleF(12, y, Wd - 24, rh - 2), n));
            if (on)
            {
                Fill(g, SelBg, new RectangleF(12, y, Wd - 24, rh - 2), 8);
                Fill(g, Accent, new RectangleF(rtl ? Wd - 15 : 12, y + 6, 3, rh - 14), 1.5f);
            }
            using (var nb = new SolidBrush(on ? TextC : Color.FromArgb(200, TextC)))
            {
                if (rtl) g.DrawString(ItemName(it), fRow, nb, new RectangleF(130, y + 5, Wd - 154, rh - 4), sfRtl);
                else g.DrawString(ItemName(it), fRow, nb, 24, y + 5);
            }
            float anchor = rtl ? 24 : Wd - 24;
            if (it.Run != null)
                g.DrawString(rtl ? "‹" : "›", fRow, on ? accent : dim, rtl ? 24 : anchor - 8, y + 4);
            else if (it.Info != null)
                Pill(g, it.Info(), fVal, ToneColor(it.Tone()), anchor, y, rh - 2, false, rtl, sfRtlCenter);
            else if (it.IsGroup)
            {
                string v = it.Off ? T("OFF") : it.Rate > 1 ? "1/" + it.Rate : T("ON");
                float pillAnchor = rtl ? anchor + (on ? 12 : 0) : anchor - (on ? 12 : 0);
                Pill(g, v, fVal, it.Off ? Bad : it.Rate > 1 ? Warn : Good, pillAnchor, y, rh - 2, on, rtl, sfRtlCenter);
            }
            else
            {
                string v = it.At >= 0 ? it.Steps[it.At].ToString("0.##", Inv) : it.Rva != 0 ? (ReadF(it.Rva)?.ToString("0.##", Inv) ?? "-") : T("default");
                float pillAnchor = rtl ? anchor + (on ? 12 : 0) : anchor - (on ? 12 : 0);
                Pill(g, v, fVal, it.At >= 0 ? Accent : Neutral, pillAnchor, y, rh - 2, on, rtl, sfRtlCenter);
            }
        }

        // aciklama karti
        var note = new RectangleF(18, Ht - 100, Wd - 36, 52);
        Fill(g, Card, note, 10);
        if (row < rows.Count)
        {
            using var nb = new SolidBrush(Color.FromArgb(205, 210, 220));
            g.DrawString(T(rows[row].Note), fSmall, nb, new RectangleF(note.X + 12, note.Y + 8, note.Width - 24, note.Height - 12), sf);
        }

        // alt: tuslar ya da mesaj
        float fy = Ht - 36;
        if (DateTime.Now < infoTill)
        {
            using var ob = new SolidBrush(Accent);
            g.DrawString(info, fSmall, ob, new RectangleF(18, fy + 3, Wd - 36, 20), sf);
            return;
        }
        var keys = new[] { ("0 F8", T("show")), ("↑↓", T("move")), ("←→", T("change")), ("Enter", T("select")), ("Tab", T("page")) };
        float totalW = 0;
        var widths = new (float kw, float lw)[keys.Length];
        for (int idx = 0; idx < keys.Length; idx++)
        {
            widths[idx] = (g.MeasureString(keys[idx].Item1, fTab).Width + 8, g.MeasureString(keys[idx].Item2, fSmall).Width);
            totalW += widths[idx].kw + widths[idx].lw + 4;
        }
        float gap = Math.Clamp((Wd - 36 - totalW) / Math.Max(keys.Length - 1, 1), 2f, 8f);
        float kx = 18;
        for (int idx = 0; idx < keys.Length; idx++)
        {
            var (k, label) = keys[idx];
            var (kw, lw) = widths[idx];
            var kr = new RectangleF(kx, fy, kw, 20);
            Fill(g, Color.FromArgb(30, 255, 255, 255), kr, 5);
            g.DrawString(k, fTab, text, kr.X + 4, kr.Y + 3);
            kx += kw + 3;
            if (rtl) g.DrawString(label, fSmall, dim, new RectangleF(kx, fy + 2, lw + 2, 18), sfRtl);
            else g.DrawString(label, fSmall, dim, kx, fy + 2);
            kx += lw + gap;
        }
    }

    protected override void OnPaint(PaintEventArgs e) => Draw(e.Graphics);

    // Fare (oyun fareyi kilitlemediginde, F1 ile fare bakisi kapaliyken). Pencere tiklama gecirir;
    // menunun ustundeki tiklamalari bu kanca alir ve yutar, yoksa oyun sol tiki "A" (onay/kosma) sayar.
    IntPtr OnMouse(int c, IntPtr w, IntPtr l)
    {
        int msg = (int)w;
        if (c >= 0 && open && Visible && msg is 0x201 or 0x202 or 0x204 or 0x205 or 0x207 or 0x208 or 0x20A)
        {
            var pt = new Point(Marshal.ReadInt32(l), Marshal.ReadInt32(l, 4));
            if (Bounds.Contains(pt))
            {
                var p = new Point(pt.X - Left, pt.Y - Top);
                if (msg == 0x201) BeginInvoke(() => Click(p, false));
                else if (msg == 0x204) BeginInvoke(() => Click(p, true));
                else if (msg == 0x20A) { int d = (short)(Marshal.ReadInt32(l, 8) >> 16); BeginInvoke(() => Wheel(p, d)); }
                return (IntPtr)1;
            }
        }
        return W.CallNextHookEx(IntPtr.Zero, c, w, l);
    }

    // sekmeye tikla = sayfa; satira tikla = sec; degere sol tik = ac/kapa ya da arttir, sag tik = azalt.
    void Click(Point p, bool right)
    {
        foreach (var (r, n) in tabHits)
            if (r.Contains(p)) { page = n; row = 0; Invalidate(); return; }
        foreach (var (r, n) in rowHits)
            if (r.Contains(p) && n < Rows.Count)
            {
                row = n;
                var x = Rows[n];
                bool onValue = Rtl ? p.X < 160 : p.X > Width - 160;
                if (x.Run != null && !right) Press(5);
                else if (onValue && x.IsGroup) Press(right ? 6 : 5);
                else if (onValue && x.Steps != null) Press(right ? 4 : 6);
                else Invalidate();
                return;
            }
    }

    // tekerlek bir satirin ustunde = degeri degistir.
    void Wheel(Point p, int delta)
    {
        foreach (var (r, n) in rowHits)
            if (r.Contains(p) && n < Rows.Count)
            {
                row = n;
                var x = Rows[n];
                if (x.Steps != null || x.IsGroup) Press(delta > 0 ? 6 : 4);
                else Invalidate();
                return;
            }
    }

    // Ornek verilerle cizer (tasarim icin, oyunsuz).
    void RenderPreview(string file, int pg, string previewLang)
    {
        lang = string.IsNullOrEmpty(previewLang) ? "en" : previewLang;
        page = Math.Clamp(pg, 0, pages.Length - 1);
        row = 1;
        var now = DateTime.Now;
        var rnd = new Random(7);
        for (int k = 40; k >= 0; k--) hist.Enqueue((now.AddSeconds(-k * 0.25), 62 + (float)(rnd.NextDouble() * 14) + (k % 13 == 0 ? 30 : 0)));
        ms = hist.Last().ms;
        if (LogArg != null)
        {
            // gercek log + onbellek ile (ayristirma testi)
            tail.Path = LogArg;
            tail.Poll();
            counting = false;
            CountCache();
            while (counting || cacheFiles < 0 && Directory.Exists(Path.Combine(CacheDir, "shaders"))) Thread.Sleep(50);
        }
        else
        {
            tail.FpsSeen = true; tail.BeingMade = 37; tail.Dropped = 12; tail.Made = 26; tail.Loaded = 6740; tail.Created = 2234; tail.Translated = 4747; tail.KnownPipes = 88971; tail.KnownShaders = 19160;
            cacheFiles = 25717; cacheBytes = 960L << 20;
        }
        all.First(x => x.Key == "sprays").Rate = 2;
        all.First(x => x.Key == "lod").At = 3;
        using var bmp = new Bitmap(Width, Height);
        using (var g = Graphics.FromImage(bmp)) { g.Clear(Color.FromArgb(60, 70, 80)); g.SetClip(Region, CombineMode.Replace); Draw(g); }
        bmp.Save(file, ImageFormat.Png);
    }

    [STAThread]
    static void Main()
    {
        string pv = Arg("preview", null);
        if (pv != null)
        {
            ApplicationConfiguration.Initialize();
            using var m = new Menu(true);
            string pl = Loc.Normalize(Arg("lang", null));
            if (string.IsNullOrEmpty(pl)) pl = Environment.GetCommandLineArgs().Contains("--tr") ? "tr" : "en";
            m.RenderPreview(pv, int.Parse(Arg("page", "0"), Inv), pl);
            return;
        }
        using var one = new Mutex(true, "victory-rx580-modmenu", out var first);
        if (!first) return;
        ApplicationConfiguration.Initialize();
        Application.Run(new Menu());
    }
}
