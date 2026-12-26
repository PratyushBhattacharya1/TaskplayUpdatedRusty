// Temporary: changes the display scaling while Taskplay runs and films its icons.
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.IO; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms;
static class P {
  [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public int Id; public Guid Guid; }
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct Luid { public uint Low; public int High; }
  [StructLayout(LayoutKind.Sequential)] struct Header { public int Type, Size; public Luid Adapter; public uint Id; }
  [StructLayout(LayoutKind.Sequential)] struct GetScale { public Header H; public int Min, Cur, Max; }
  [StructLayout(LayoutKind.Sequential)] struct SetScale { public Header H; public int Rel; }
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string n);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int RegisterWindowMessageW(string n);
  [DllImport("user32")] static extern bool PostMessageW(IntPtr w, int m, IntPtr a, IntPtr b);
  [DllImport("user32")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32")] static extern uint GetDpiForWindow(IntPtr w);
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr w, out Rect r);
  [DllImport("user32")] static extern int GetGuiResources(IntPtr p, int f);
  [DllImport("user32")] static extern int GetDisplayConfigBufferSizes(uint f, out uint p, out uint m);
  [DllImport("user32")] static extern int QueryDisplayConfig(uint f, ref uint p, byte[] paths, ref uint m, byte[] modes, IntPtr t);
  [DllImport("user32")] static extern int DisplayConfigGetDeviceInfo(ref GetScale g);
  [DllImport("user32")] static extern int DisplayConfigSetDeviceInfo(ref SetScale s);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int i, byte[] m);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(byte[] m, int f);
  [DllImport("user32")] static extern bool SystemParametersInfoW(int a, int n, IntPtr v, int f);
  [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect r);
  static readonly Stopwatch Clock = Stopwatch.StartNew(); static List<string> log = new List<string>(); static string dir;
  static readonly int[] Steps = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
  class Listener : Form {
    int created = RegisterWindowMessageW("TaskbarCreated");
    public void Make() { CreateHandle(); }
    protected override void WndProc(ref Message m) {
      string n = m.Msg == created ? "TaskbarCreated" : m.Msg == 0x7E ? "WM_DISPLAYCHANGE" : m.Msg == 0x2E0 ? "WM_DPICHANGED(" + (m.WParam.ToInt64() & 0xFFFF) + ")" : m.Msg == 0x1A ? "WM_SETTINGCHANGE(" + m.WParam + ")" : null;
      if (n != null) lock (log) log.Add(Clock.ElapsedMilliseconds + ":" + n + " bar" + GetDpiForWindow(FindWindowW("Shell_TrayWnd", null)));
      base.WndProc(ref m);
    }
  }
  static bool Source(out Luid a, out uint id) {
    uint p, m; GetDisplayConfigBufferSizes(2, out p, out m); var ps = new byte[p * 72]; var ms = new byte[m * 64]; a = new Luid(); id = 0;
    int e = QueryDisplayConfig(2, ref p, ps, ref m, ms, IntPtr.Zero); if (e != 0 || p == 0) { Console.WriteLine("QueryDisplayConfig " + e + " paths " + p); return false; }
    a.Low = BitConverter.ToUInt32(ps, 0); a.High = BitConverter.ToInt32(ps, 4); id = BitConverter.ToUInt32(ps, 8); return true;
  }
  static bool Scale(int percent) {
    Luid a; uint id; if (!Source(out a, out id)) return false;
    var g = new GetScale(); g.H.Type = -3; g.H.Size = Marshal.SizeOf(g); g.H.Adapter = a; g.H.Id = id; int e = DisplayConfigGetDeviceInfo(ref g);
    if (e != 0) { Console.WriteLine("get scale error " + e); return false; }
    int want = Array.IndexOf(Steps, percent) + g.Min; if (want > g.Max) { Console.WriteLine(percent + "% not offered (min " + g.Min + ", max " + g.Max + ")"); return false; }
    var s = new SetScale(); s.H.Type = -4; s.H.Size = Marshal.SizeOf(s); s.H.Adapter = a; s.H.Id = id; s.Rel = want; e = DisplayConfigSetDeviceInfo(ref s);
    if (e != 0) Console.WriteLine("set scale error " + e); return e == 0;
  }
  static void Resolution(int w, int h) { var m = new byte[220]; BitConverter.GetBytes((short)220).CopyTo(m, 68); EnumDisplaySettingsW(null, -1, m); BitConverter.GetBytes(w).CopyTo(m, 172); BitConverter.GetBytes(h).CopyTo(m, 176); BitConverter.GetBytes(0x180000).CopyTo(m, 72); Console.WriteLine("resolution " + w + "x" + h + ": " + ChangeDisplaySettingsW(m, 0)); }
  static IntPtr App() { return FindWindowW("TaskplayTrayWindow", null); }
  static bool Find(int icon, out Rect r) { var id = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = App(), Id = icon }; return Shell_NotifyIconGetRect(ref id, out r) == 0; }
  static Bitmap Shot(Rect r) { var b = new Bitmap(Math.Max(1, r.R - r.L), Math.Max(1, r.B - r.T), PixelFormat.Format32bppRgb); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size); return b; }
  static void Save(Bitmap b, string name) { b.Save(Path.Combine(dir, name + ".png")); }
  static byte[] Bytes(Bitmap b) { var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, b.PixelFormat); var x = new byte[d.Stride * b.Height]; Marshal.Copy(d.Scan0, x, 0, x.Length); b.UnlockBits(d); return x; }
  static void Look(string name, Process app) {
    Rect bar; GetWindowRect(FindWindowW("Shell_TrayWnd", null), out bar); app.Refresh();
    string s = name + ": taskbar dpi " + GetDpiForWindow(FindWindowW("Shell_TrayWnd", null)) + " height " + (bar.B - bar.T) + "; GDI " + GetGuiResources(app.Handle, 0) + " USER " + GetGuiResources(app.Handle, 1) + "; icons";
    for (int i = 1; i <= 4; i++) { Rect r; if (Find(i, out r)) { s += " " + i + "=" + r.L + "," + r.T + " " + (r.R - r.L) + "x" + (r.B - r.T); using (var b = Shot(r)) Save(b, name + "-" + i); } }
    Console.WriteLine(s); bar.L = Math.Max(bar.L, bar.R - 700 * (int)GetDpiForWindow(FindWindowW("Shell_TrayWnd", null)) / 96); using (var b = Shot(bar)) Save(b, name + "-bar");
  }
  static void Click(string name, int icon) {
    Rect r; if (!Find(icon, out r)) return; byte[] last = null; int n = 0; string at = ""; var c = Stopwatch.StartNew(); bool sent = false;
    while (c.ElapsedMilliseconds < 700) { if (!sent && c.ElapsedMilliseconds > 80) { sent = true; PostMessageW(App(), 0x8001, IntPtr.Zero, (IntPtr)(icon << 16 | 0x202)); }
      using (var b = Shot(r)) { var x = Bytes(b); bool same = last != null; for (int i = 0; same && i < x.Length; i++) same = x[i] == last[i]; if (!same) { n++; at += " " + (c.ElapsedMilliseconds - 80); last = x; } } Thread.Sleep(2); }
    Console.WriteLine(name + ": clicking icon " + icon + " showed " + n + " images at ms" + at);
  }
  static void Messages(string what) { lock (log) { Console.WriteLine("  messages after " + what + ": " + string.Join(", ", log)); log.Clear(); } Clock.Restart(); }
  [STAThread] static void Main(string[] a) {
    SetProcessDpiAwarenessContext((IntPtr)(-4)); string mode = a[0]; dir = a[2]; Directory.CreateDirectory(dir); SystemParametersInfoW(0x1043, 0, (IntPtr)1, 3);
    if (mode == "scale") {
      var t = new Thread(() => { new Listener().Make(); Application.Run(); }); t.SetApartmentState(ApartmentState.STA); t.IsBackground = true; t.Start();
      Resolution(1920, 1080); Thread.Sleep(2500); Scale(100); Thread.Sleep(2500);
    }
    var app = Process.Start(a[1]); Thread.Sleep(4000);
    try {
      if (mode != "scale") { Look(mode, app); Click(mode, 3); return; }
      Look("start-100", app); Messages("start");
      foreach (int p in new[] { 125, 150, 175, 100, 150 }) { if (!Scale(p)) continue; Thread.Sleep(3500); Messages(p + "%"); Look("live-" + p, app); }
      Click("live-150", 3); Click("live-150", 2);
      if (Scale(100)) { Thread.Sleep(3500); Look("back-100", app); }
    } finally { app.Kill(); Scale(100); Thread.Sleep(1500); }
  }
}
