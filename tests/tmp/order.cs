// Temporary: finds out where Windows puts notification-area icons.
using System; using System.Collections.Generic; using System.Drawing; using System.Drawing.Imaging; using System.IO; using System.Linq; using System.Runtime.InteropServices; using System.Threading; using System.Windows.Forms; using Microsoft.Win32;
static class P {
  [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public int Id; public Guid Guid; }
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Data { public int Size; public IntPtr Window; public int Id, Flags, Callback; public IntPtr Icon; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Tip; public int State, Mask; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Info; public int Version; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string Title; public int InfoFlags; public Guid Guid; public IntPtr Balloon; }
  [DllImport("shell32", CharSet = CharSet.Unicode)] static extern bool Shell_NotifyIconW(int m, ref Data d);
  [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect r);
  [DllImport("user32")] static extern bool SetProcessDPIAware();
  [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] static extern void mouse_event(int f, int x, int y, int d, IntPtr e);
  static NativeWindow w; static string dir;
  static Data Make(int id) {
    var d = new Data { Window = w.Handle, Id = id, Flags = 7 | 0x80, Callback = 0x8001, Tip = "" + id, Info = "", Title = "" }; d.Size = Marshal.SizeOf(d);
    using (var b = new Bitmap(16, 16)) { using (var g = Graphics.FromImage(b)) { g.Clear(new[] { Color.Red, Color.Green, Color.Blue, Color.Purple }[id - 1]); g.DrawString("" + id, new Font("Arial", 9, FontStyle.Bold), Brushes.White, 1, 0); } d.Icon = b.GetHicon(); } return d; }
  static void Add(params int[] ids) { foreach (int i in ids) { var d = Make(i); if (!Shell_NotifyIconW(0, ref d)) Console.WriteLine("add " + i + " refused"); d.Version = 4; Shell_NotifyIconW(4, ref d); } Wait(1200); }
  static void Remove(params int[] ids) { foreach (int i in ids) { var d = Make(i); Shell_NotifyIconW(2, ref d); } Wait(800); }
  static void Wait(int ms) { var t = Environment.TickCount; while (Environment.TickCount - t < ms) { Application.DoEvents(); Thread.Sleep(10); } }
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string n);
  [DllImport("user32")] static extern bool PostMessageW(IntPtr w, int m, IntPtr a, IntPtr b);
  static string[] names = { "1", "2", "3", "4" }; static IntPtr Owner() { return names[0] == "1" ? w.Handle : FindWindowW("TaskplayTrayWindow", null); }
  static bool Find(int i, out Rect r) { var id = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = Owner(), Id = i }; return Shell_NotifyIconGetRect(ref id, out r) == 0; }
  static void Show(string what) {
    var at = new List<KeyValuePair<int, int>>(); for (int i = 1; i <= 4; i++) { Rect r; if (Find(i, out r)) at.Add(new KeyValuePair<int, int>(r.L, i)); }
    bool hidden = at.Count > 1 && at.Select(a => a.Key).Distinct().Count() == 1;
    Console.WriteLine("  " + what.PadRight(52) + (hidden ? "all in the overflow menu" : string.Join(" ", at.OrderBy(a => a.Key).Select(a => names[a.Value - 1])))); }
  static void Overflow(string name) {
    Rect r; if (!Find(1, out r)) return; SetCursorPos((r.L + r.R) / 2, (r.T + r.B) / 2); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Wait(1500);
    using (var b = new Bitmap(400, 250)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(Math.Max(0, r.L - 200), r.T - 200, 0, 0, b.Size); var m = new MemoryStream(); b.Save(m, ImageFormat.Png); Console.WriteLine("IMAGE " + name + ".png " + Convert.ToBase64String(m.ToArray())); }
    mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); Wait(600); SetCursorPos(10, 10); }
  static void Promote(string exe) {
    using (var k = Registry.CurrentUser.OpenSubKey(@"Control Panel\NotifyIconSettings")) { if (k == null) return; foreach (var n in k.GetSubKeyNames()) using (var s = k.OpenSubKey(n, true)) if (("" + s.GetValue("ExecutablePath")).EndsWith(exe, StringComparison.OrdinalIgnoreCase)) s.SetValue("IsPromoted", 1, RegistryValueKind.DWord); } Wait(1500); }
  [STAThread] static void Main(string[] a) {
    SetProcessDPIAware(); w = new NativeWindow(); w.CreateHandle(new CreateParams { Caption = "probe" }); string exe = Path.GetFileName(Application.ExecutablePath);
    if (a[0] == "app") { names = new[] { "Previous", "Play", "Next", "Switch" }; Show(a[1]); if (a.Length > 2) { PostMessageW(Owner(), 0x8001, IntPtr.Zero, (IntPtr)(2 << 16 | 0x202)); Wait(700); Show("  after clicking Play"); } return; }
    if (a[0] == "promote") { Promote(a[1]); return; }
    if (a[0] == "late") { Console.WriteLine(exe + " late"); Add(3, 2, 1); Rect x, y; if (Find(1, out x) && Find(2, out y) && x.L == y.L) Promote(exe); Show("adding 3 2 1"); Remove(1, 2, 3); Add(4); Promote(exe); Add(3, 2, 1); Show("others taken out, new 4 added, then 3 2 1 again"); Remove(1, 2, 3, 4); return; }
    int[] order = a[1].Split(',').Select(int.Parse).ToArray();
    Console.WriteLine(exe + " " + a[0] + ", adding " + a[1]);
    Add(order); Show("after adding");
    if (a[0] == "first") { Rect x, y; if (Find(1, out x) && Find(2, out y) && x.L == y.L) { Overflow(exe); Promote(exe); Show("shown on the taskbar"); } }
    if (a[0] != "again") { Remove(4); Add(4); Show("4 taken out and put back"); Remove(2); Add(2); Show("2 taken out and put back"); Remove(1, 3); Add(1); Add(3); Show("1 and 3 taken out, put back as 1 then 3"); Remove(1, 2, 3, 4); Add(order); Show("all taken out and added again"); }
    Remove(1, 2, 3, 4);
  }
}
