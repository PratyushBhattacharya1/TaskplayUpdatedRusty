# Temporary: films each tray icon on a real taskbar while it is clicked.
param([string]$Exe, [string]$Out, [switch]$Brief)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Threading;
public static class Film {
  [StructLayout(LayoutKind.Sequential)] struct IconId { public int Size; public IntPtr Window; public int Id; public Guid Guid; }
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string t, string n);
  [DllImport("user32")] static extern bool PostMessageW(IntPtr w, int m, IntPtr a, IntPtr b);
  [DllImport("user32")] static extern bool SystemParametersInfoW(int a, int n, IntPtr v, int f);
  [DllImport("shell32")] static extern int Shell_NotifyIconGetRect(ref IconId id, out Rect r);
  [DllImport("winmm")] static extern int timeBeginPeriod(int ms);
  public static void Effects(bool on) { SystemParametersInfoW(0x1043, 0, (IntPtr)(on ? 1 : 0), 3); }
  public static bool Find(int icon, out Rect r) { var id = new IconId { Size = Marshal.SizeOf(typeof(IconId)), Window = FindWindowW("TaskplayTrayWindow", null), Id = icon }; return Shell_NotifyIconGetRect(ref id, out r) == 0; }
  public static string Shoot(int icon, int clicks, int gap, string file) {
    Rect r; bool found = Find(icon, out r); if (!found) { r.Left = 740; r.Right = 940; r.Top = 728; r.Bottom = 768; }
    timeBeginPeriod(1);
    int w = r.Right - r.Left, h = r.Bottom - r.Top; var frames = new List<Bitmap>(); var times = new List<double>(); byte[] last = null; int shots = 0, sent = 0;
    var clock = Stopwatch.StartNew(); double end = 100 + clicks * gap + 600;
    while (clock.Elapsed.TotalMilliseconds < end) {
      if (sent < clicks && clock.Elapsed.TotalMilliseconds >= 100 + sent * gap) { PostMessageW(FindWindowW("TaskplayTrayWindow", null), 0x8001, IntPtr.Zero, (IntPtr)(icon << 16 | 0x202)); sent++; }
      var b = new Bitmap(w, h, PixelFormat.Format32bppRgb); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.Left, r.Top, 0, 0, b.Size);
      double t = clock.Elapsed.TotalMilliseconds; shots++;
      var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, b.PixelFormat); var bytes = new byte[d.Stride * h]; Marshal.Copy(d.Scan0, bytes, 0, bytes.Length); b.UnlockBits(d);
      bool same = last != null; for (int i = 0; same && i < bytes.Length; i++) same = bytes[i] == last[i];
      if (!same) { frames.Add(b); times.Add(t - 100); last = bytes; }
      Thread.Sleep(2);
    }
    using (var strip = new Bitmap(Math.Max(1, frames.Count) * (w * 4 + 4), h * 4)) { using (var g = Graphics.FromImage(strip)) { g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.NearestNeighbor; g.PixelOffsetMode = System.Drawing.Drawing2D.PixelOffsetMode.Half; for (int i = 0; i < frames.Count; i++) g.DrawImage(frames[i], i * (w * 4 + 4), 0, w * 4, h * 4); } strip.Save(file); }
    return (found ? "" : "(position unknown, filmed the whole tray) ") + String.Format("icon {0} at {1},{2} {3}x{4}: {5} shots, {6} distinct images, at ms after click: {7}", icon, r.Left, r.Top, w, h, shots, frames.Count, String.Join(" ", times.ConvertAll(x => Math.Round(x).ToString())));
  }
  public static void Screen(string file) { using (var b = new Bitmap(524, 48)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(500, 720, 0, 0, b.Size); b.Save(file); } }
}
'@
New-Item $Out -ItemType Directory -Force | Out-Null
$app = Start-Process $Exe -PassThru
Start-Sleep 4
try {
  if ($Brief) { [Film]::Screen("$Out\screen.png"); foreach ($i in 1, 2, 3) { [Film]::Shoot($i, 1, 0, "$Out\b$i.png") }; return }
  [Film]::Screen("$Out\screen.png")
  foreach ($i in 1, 2, 2, 3, 4) { $n++; [Film]::Shoot($i, 1, 0, "$Out\icon$i-$n.png") }
  'Play clicked twice 90 ms apart:'; [Film]::Shoot(2, 2, 90, "$Out\reverse.png")
  'Next clicked 4 times 150 ms apart:'; [Film]::Shoot(3, 4, 150, "$Out\rapid.png")
  'Animation effects turned off while running:'; [Film]::Effects($false); Start-Sleep 1; [Film]::Shoot(3, 1, 0, "$Out\off-next.png"); [Film]::Shoot(2, 1, 0, "$Out\off-play.png")
} finally { [Film]::Effects($true); $app | Stop-Process }
