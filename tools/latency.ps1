# Touch-to-picture latency. Shows a plain window on the tablet's monitor that flips its colour on
# every touch, taps it from the tablet side and reads the times the app logs (Latency.kt).
# The app has to be (re)started after log.tag.TablestonLatency was set.
param([string]$Adb, [string]$Serial, [int]$Count = 30, [ValidateSet('touchscreen','stylus')][string]$Source = 'touchscreen')
Add-Type -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @"
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Windows.Forms;
public class Flip : Form {
  [DllImport("user32.dll")] static extern bool SetWindowFeedbackSetting(IntPtr h, int kind, uint flags, uint size, ref int value);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  public int Hits;
  public Flip(Rectangle r) { FormBorderStyle = FormBorderStyle.None; StartPosition = FormStartPosition.Manual; Bounds = r; TopMost = true; ShowInTaskbar = false; BackColor = Color.Black; }
  protected override bool ShowWithoutActivation { get { return true; } }
  protected override void OnHandleCreated(EventArgs e) { base.OnHandleCreated(e); int off = 0; for (int i = 1; i <= 11; i++) SetWindowFeedbackSetting(Handle, i, 0, 4, ref off); }
  protected override void WndProc(ref Message m) {
    if (m.Msg == 0x0246) { Hits++; BackColor = BackColor == Color.Black ? Color.White : Color.Black; Refresh(); m.Result = IntPtr.Zero; return; }
    if (m.Msg == 0x0245 || m.Msg == 0x0247) { m.Result = IntPtr.Zero; return; }
    base.WndProc(ref m);
  }
}
"@
[void][Flip]::SetProcessDpiAwarenessContext([IntPtr]-4)
$screen = [Windows.Forms.Screen]::AllScreens | Where-Object { $_.Bounds.Width -eq 2560 -and $_.Bounds.Height -eq 1600 } | Select-Object -First 1
if (-not $screen) { 'no tablet monitor'; exit 1 }
$f = New-Object Flip $screen.Bounds
$f.Show()
$wait = { param($ms) $end = [Environment]::TickCount + $ms; while ([Environment]::TickCount -lt $end) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 1 } }
& $wait 1500
& $Adb -s $Serial logcat -c
# uneven pauses, so the taps do not fall into step with the refresh of either screen
$taps = (1..$Count | ForEach-Object { "input $Source tap 900 800; sleep 0.$(Get-Random -Minimum 31 -Maximum 58)" }) -join '; '
$p = Start-Process $Adb -ArgumentList "-s $Serial shell `"$taps`"" -PassThru -NoNewWindow
$end = [Environment]::TickCount + 1000 * (15 + $Count)
while (-not $p.HasExited -and [Environment]::TickCount -lt $end) { & $wait 50 }
& $wait 300
$f.Close()
$log = & $Adb -s $Serial logcat -d -s TablestonLatency:D
$ms = @($log | Select-String 'ms=([\d.]+)' | ForEach-Object { [double]::Parse($_.Matches[0].Groups[1].Value, [cultureinfo]::InvariantCulture) } | Sort-Object)
"$Source taps=$Count hits=$($f.Hits) samples=$($ms.Count) missed=$(@($log | Select-String 'no change').Count) reads=$(($log | Select-String 'reads=(\d+)' | ForEach-Object { [int]$_.Matches[0].Groups[1].Value } | Measure-Object -Average).Average)"
if ($ms) { "median=$($ms[[int][Math]::Floor($ms.Count / 2)]) p95=$($ms[[int][Math]::Floor(($ms.Count - 1) * 0.95)]) min=$($ms[0]) max=$($ms[-1])"; "all: $($ms -join ' ')" }