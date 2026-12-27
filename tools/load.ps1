# What Tableston costs this PC: processor, graphics and memory of each of its parts, and how
# many frames reach the tablet. Takes about five minutes; load.cmd starts it with a double click.
#
#   powershell -ExecutionPolicy Bypass -File load.ps1            all situations, with a report
#   powershell -ExecutionPolicy Bypass -File load.ps1 -Now 30    only as it is now, 30 seconds
#   powershell -ExecutionPolicy Bypass -File load.ps1 -Game      while a game runs, see load-game.cmd
#
# It switches the tablet between panel and monitor, shows a moving picture on it, loads the
# processor and closes Tableston for a moment. Afterwards everything is as before. Sends nothing.
# ASCII only: PowerShell 5.1 reads files without a mark as ANSI.
param([int]$Now = 0, [switch]$Game, [int]$Wait = 20, [switch]$Silent, [int]$Seconds = 15, [string]$Out = "$env:USERPROFILE\Desktop\tableston-load.txt", [switch]$KeepOpen)
$ErrorActionPreference = 'Stop'
$cores = [Environment]::ProcessorCount
$dir = Join-Path $env:ProgramFiles 'Tableston'
$app = "$dir\"
$report = New-Object Collections.Generic.List[string]
function Say([string]$t) { Write-Host $t; $report.Add($t) }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Dev { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string text; public int flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string key; }
  [StructLayout(LayoutKind.Sequential)] public struct Pt { public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string d, int i, ref Dev o, int f);
  [DllImport("user32.dll")] public static extern IntPtr MonitorFromPoint(Pt p, int f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  public static void Pixels() { try { SetProcessDpiAwarenessContext((IntPtr)(-4)); } catch { } }
  public static string Tablet() { for (int i = 0; ; i++) { var d = new Dev(); d.cb = Marshal.SizeOf(d); if (!EnumDisplayDevicesW(null, i, ref d, 0)) return null; if ((d.flags & 1) != 0 && d.text.Contains("Virtual Display")) return d.name; } }
  /* the same as "Quit Tableston" in the menu next to the clock */
  public static bool Running() { return FindWindowW("Tableston_Tray", null) != IntPtr.Zero; }
  public static bool Quit() { var h = FindWindowW("Tableston_Tray", null); return h != IntPtr.Zero && PostMessageW(h, 0x111, (IntPtr)5, IntPtr.Zero); }
}
'@
[Win]::Pixels()
Add-Type -AssemblyName System.Windows.Forms

function Ask-Tableston { try { Invoke-RestMethod 'http://127.0.0.1:18766/tableston/api/state' -Headers @{ 'X-Tableston' = '1' } -TimeoutSec 8 } catch { $null } }
function Do-Tableston([string]$what, $value, [string]$key = '') {
    $body = @{ do = $what; value = $value; key = $key } | ConvertTo-Json -Compress
    [void](Invoke-RestMethod 'http://127.0.0.1:18766/tableston/api/do' -Method Post -ContentType 'application/json' -Headers @{ 'X-Tableston' = '1' } -Body $body)
}

# ours: everything started from our folder, and what those have started (WebView2, Hex)
function Get-Ours {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, ExecutablePath, CommandLine
    $ids = @{}
    foreach ($p in $all) { if ($p.ExecutablePath -and $p.ExecutablePath.StartsWith($app, 'OrdinalIgnoreCase')) { $ids[[int]$p.ProcessId] = $p } }
    do {
        $n = $ids.Count
        foreach ($p in $all) { if ($ids.ContainsKey([int]$p.ParentProcessId) -and -not $ids.ContainsKey([int]$p.ProcessId)) { $ids[[int]$p.ProcessId] = $p } }
    } while ($ids.Count -gt $n)
    $ids
}
function Get-Times($ids) {
    $t = @{}
    foreach ($id in $ids) { try { $t[$id] = (Get-Process -Id $id).TotalProcessorTime.TotalMilliseconds } catch {} }
    $t
}
function Get-Gpu {
    # takes about a second by itself
    Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Property Name, UtilizationPercentage -ErrorAction SilentlyContinue | Where-Object { $_.UtilizationPercentage -gt 0 }
}

# Frames per second of the game, if RivaTuner (MSI Afterburner) runs; it shares them in memory
function Get-Fps {
    try { $map = [IO.MemoryMappedFiles.MemoryMappedFile]::OpenExisting('RTSSSharedMemoryV2', 'Read') } catch { return $null }
    try {
        $v = $map.CreateViewAccessor(0, 0, 'Read'); $best = $null; $now = [Environment]::TickCount
        $size = $v.ReadUInt32(8); $from = $v.ReadUInt32(12); $count = $v.ReadUInt32(16)
        for ($i = 0; $i -lt $count; $i++) {
            $o = $from + $i * $size
            if ($v.ReadUInt32($o) -eq 0) { continue }
            $a = $v.ReadUInt32($o + 268); $b = $v.ReadUInt32($o + 272); $n = $v.ReadUInt32($o + 276)
            if ($b -gt $a -and [math]::Abs($now - [int64]$b) -lt 3000) { $f = 1000.0 * $n / ($b - $a); if ($f -gt $best) { $best = $f } }
        }
        $best
    } finally { $map.Dispose() }
}

$summary = New-Object Collections.Generic.List[object]
function Measure-Load([string]$label, [int]$for) {
    $ours = Get-Ours
    $ids = @($ours.Keys)
    # Windows itself works for us too: it puts the desktop together, plays sound, carries the driver
    $system = @(Get-Process dwm, audiodg, WUDFHost -ErrorAction SilentlyContinue | ForEach-Object Id)
    $cpu = New-Object Diagnostics.PerformanceCounter 'Processor Information', '% Processor Time', '_Total'
    [void]$cpu.NextValue()
    $seen0 = (Ask-Tableston).host.shown
    $busy0 = @{}; foreach ($p in Get-Process) { try { $busy0[$p.Id] = $p.TotalProcessorTime.TotalMilliseconds } catch {} }
    $frames = @()
    $t0 = Get-Times ($ids + $system); $clock = [Diagnostics.Stopwatch]::StartNew()
    $total = @(); $gpu = @{}; $rounds = 0
    while ($clock.Elapsed.TotalSeconds -lt $for) {
        foreach ($e in Get-Gpu) {
            if ($e.Name -match '^pid_(\d+)_.*engtype_(.+)$') { $k = "$($matches[1])|$($matches[2])"; $gpu[$k] = [double]$gpu[$k] + $e.UtilizationPercentage }
        }
        $rounds++
        Start-Sleep -Milliseconds 700
        $total += $cpu.NextValue()
        $f = Get-Fps; if ($f) { $frames += $f }
    }
    $ms = $clock.Elapsed.TotalMilliseconds
    $t1 = Get-Times ($ids + $system)
    $busy = foreach ($p in Get-Process) { try { if ($busy0.ContainsKey($p.Id)) { [pscustomobject]@{ N = $p.ProcessName; C = ($p.TotalProcessorTime.TotalMilliseconds - $busy0[$p.Id]) / $ms * 100 } } } catch {} }
    $busy = @($busy | Group-Object N | ForEach-Object { [pscustomobject]@{ N = $_.Name; C = ($_.Group | Measure-Object C -Sum).Sum } } | Sort-Object C -Descending | Select-Object -First 6 | ForEach-Object { '{0} {1:0}' -f $_.N, $_.C }) -join ', '
    $seen1 = (Ask-Tableston).host.shown
    $rows = foreach ($id in $ids + $system) {
        if (-not $t0.ContainsKey($id) -or -not $t1.ContainsKey($id)) { continue }
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $line = if ($ours[$id]) { [string]$ours[$id].CommandLine } else { '' }
        $role = if ($line -match '--type=([a-z-]+)') { " ($($matches[1]))" } elseif ($line -match '\.exe"?\s+(bridge|--service|--input-agent)') { " ($($matches[1]))" } else { '' }
        $g = @($gpu.Keys | Where-Object { $_ -like "$id|*" } | ForEach-Object { '{0} {1:0.0}' -f ($_ -split '\|')[1], ($gpu[$_] / $rounds) })
        [pscustomobject]@{
            Process = $p.ProcessName + $role; Ours = [bool]$ours[$id]
            # percent of one core: comparable between PCs with few and many cores
            'Core%' = [math]::Round(($t1[$id] - $t0[$id]) / $ms * 100, 1)
            'MB' = [math]::Round($p.PrivateMemorySize64 / 1MB); 'GPU%' = $g -join ', '
        }
    }
    $mine = @($rows | Where-Object Ours)
    $sum = [math]::Round([double]($mine | Measure-Object 'Core%' -Sum).Sum, 1)
    $mb = [int]($mine | Measure-Object MB -Sum).Sum
    $encode = 0.0; $three = 0.0
    foreach ($k in $gpu.Keys) { if ($ours.ContainsKey([int]($k -split '\|')[0])) { if ($k -match 'Encode') { $encode += $gpu[$k] / $rounds } elseif ($k -match '3D|Compute|Copy') { $three += $gpu[$k] / $rounds } } }
    $fps = '-'; $dec = '-'; $rtt = '-'
    if ($seen0 -and $seen1) {
        $fps = [math]::Round(($seen1.frames - $seen0.frames) / ($ms / 1000), 1)
        if ($seen1.decoded -gt $seen0.decoded) { $dec = [math]::Round(($seen1.decode_ns - $seen0.decode_ns) / ($seen1.decoded - $seen0.decoded) / 1e6, 1) }
        $rtt = [math]::Round($seen1.round_trip_us / 1000, 1)
    }
    $all = [math]::Round(($total | Measure-Object -Average).Average, 1)
    $game = if ($frames) { [math]::Round(($frames | Measure-Object -Average).Average) } else { '-' }
    $summary.Add([pscustomobject]@{ Situation = $label; 'Game fps' = $game; 'PC %' = $all; 'Tableston, % of a core' = $sum; 'Encode %' = [math]::Round($encode, 1); '3D %' = [math]::Round($three, 1); 'MB' = $mb; 'Frames/s' = $fps; 'Decode ms' = $dec; 'Round trip ms' = $rtt })
    Say "`r`n=== $label"
    Say ("PC in all: $all %   Tableston: $sum % of one core = $([math]::Round($sum / $cores, 1)) % of the PC, $mb MB")
    Say "Busiest programs, % of a core: $busy"
    Say (($rows | Where-Object { $_.'Core%' -gt 0 -or $_.MB -gt 20 } | Sort-Object @{e = 'Ours'; Descending = $true }, @{e = 'Core%'; Descending = $true } | Format-Table Process, 'Core%', MB, 'GPU%' -AutoSize | Out-String -Width 200).Trim() -replace '(?<!\r)\n', "`r`n")
}

# A window full of movement on the tablet, in a process of its own
function Start-Movement($b) {
    $code = @"
Add-Type -AssemblyName PresentationFramework, WindowsBase
`$x = [xml]'<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" WindowStyle="None" ShowActivated="False" ShowInTaskbar="False" Topmost="True" Background="#203040" Width="600" Height="400"><Canvas Name="c"/></Window>'
`$w = [Windows.Markup.XamlReader]::Load((New-Object Xml.XmlNodeReader `$x))
`$w.WindowStartupLocation = 'Manual'; `$w.Left = -32000; `$w.Top = 0
`$w.Add_SourceInitialized({
  Add-Type 'using System;using System.Runtime.InteropServices;public class P{[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int c,int f);}'
  [void][P]::SetWindowPos((New-Object Windows.Interop.WindowInteropHelper `$w).Handle, [IntPtr](-1), $($b.X), $($b.Y), $($b.Width), $($b.Height), 0x10) })
`$c = `$w.Content
for (`$i = 0; `$i -lt 24; `$i++) {
  `$t = New-Object Windows.Controls.TextBlock; `$t.Text = 'Tableston moves ' * 12; `$t.FontSize = 26
  `$t.Foreground = [Windows.Media.Brushes]::White; [Windows.Controls.Canvas]::SetTop(`$t, `$i * 40); [void]`$c.Children.Add(`$t)
  `$a = New-Object Windows.Media.Animation.DoubleAnimation 0, -900, ([Windows.Duration][TimeSpan]::FromSeconds(3 + `$i % 5)); `$a.AutoReverse = `$true
  `$a.RepeatBehavior = [Windows.Media.Animation.RepeatBehavior]::Forever
  `$m = New-Object Windows.Media.TranslateTransform; `$t.RenderTransform = `$m; `$m.BeginAnimation([Windows.Media.TranslateTransform]::XProperty, `$a) }
[void]`$w.ShowDialog()
"@
    Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Sta', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code)))
}

# Every thread of the processor busy, like a game or a build
function Start-Burden {
    1..$cores | ForEach-Object { Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', "`$e=(Get-Date).AddSeconds(90); while((Get-Date) -lt `$e){for(`$i=0;`$i -lt 200000;`$i++){}}" }
}
function Stop-All($list) { $list | Where-Object { $_ -and -not $_.HasExited } | ForEach-Object { try { $_.Kill() } catch {} } }

# Ways from the screen into the encoder, for ideas what to change
function Test-Ways($b) {
    $pt = New-Object Win+Pt; $pt.x = $b.X + 5; $pt.y = $b.Y + 5
    $h = [Win]::MonitorFromPoint($pt, 2).ToInt64()
    $gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ' '
    $src = "gfxcapture=hmonitor=${h}:max_framerate=60:premultiplied=1:dup_frames=1"
    $intel = "d3d11va=g:,vendor_id=0x8086"
    $ways = @()
    if ($gpus -match 'Intel') {
        $ways += , @('Intel: colours by the processor (old chips today)', $intel, "$src,hwdownload,format=bgra,format=nv12", 'hevc_qsv')
        $ways += , @('Intel: colours by the chip (vpp)', $intel, "$src,hwmap=derive_device=qsv,format=qsv,vpp_qsv=format=nv12", 'hevc_qsv')
        $ways += , @('Intel: colours by the encoder', $intel, "$src,hwmap=derive_device=qsv,format=qsv", 'hevc_qsv')
        $ways += , @('Intel: BGRA through memory', $intel, "$src,hwdownload,format=bgra", 'hevc_qsv')
        $ways += , @('Intel: colours by the encoder, H.264', $intel, "$src,hwmap=derive_device=qsv,format=qsv", 'h264_qsv')
        $ways += , @('Intel: processor, 1664x1040', $intel, "${src}:width=1664:height=1040:resize_mode=scale_aspect,hwdownload,format=bgra,format=nv12", 'hevc_qsv')
    }
    if ($gpus -match 'NVIDIA') { $ways += , @('NVIDIA', 'd3d11va=g:,vendor_id=0x10de', $src, 'hevc_nvenc') }
    if ($gpus -match 'AMD|Radeon') { $ways += , @('AMD', 'd3d11va=g:,vendor_id=0x1002', $src, 'hevc_amf') }
    Say "`r`n=== Ways into the encoder, moving picture, $($b.Width)x$($b.Height)"
    foreach ($w in $ways) {
        $err = [IO.Path]::GetTempFileName(); $prog = [IO.Path]::GetTempFileName()
        $a = "-hide_banner -loglevel error -nostdin -y -progress `"$prog`" -init_hw_device $($w[1])"
        if ($w[2] -match 'hwdownload' -and $w[3] -match 'qsv') { $a += ' -init_hw_device qsv=enc@g' }
        $a += " -filter_hw_device g -filter_complex `"$($w[2])[v]`" -map [v] -an -fps_mode passthrough -c:v $($w[3]) -b:v 20M -bf 0 -f null -"
        $p = Start-Process "$dir\ffmpeg.exe" $a -PassThru -WindowStyle Hidden -RedirectStandardError $err
        $null = $p.Handle
        Start-Sleep 3
        $n = { [int](@(Select-String $prog -Pattern '^frame=\s*(\d+)' | Select-Object -Last 1) | ForEach-Object { $_.Matches[0].Groups[1].Value }) }
        if ($p.HasExited) { Say ("{0,-52} does not work: {1}" -f $w[0], (Get-Content $err | Select-Object -First 1)); continue }
        $f0 = & $n; $c0 = $p.TotalProcessorTime.TotalMilliseconds; $k = [Diagnostics.Stopwatch]::StartNew(); $g = 0.0; $r = 0
        while ($k.Elapsed.TotalSeconds -lt 6) { foreach ($e in Get-Gpu) { if ($e.Name -like "pid_$($p.Id)_*") { $g += $e.UtilizationPercentage } }; $r++; Start-Sleep -Milliseconds 500 }
        $p.Refresh()
        if ($p.HasExited) { Say ("{0,-52} stopped: {1}" -f $w[0], (Get-Content $err | Select-Object -First 1)); continue }
        Say ("{0,-52} {1,5:0.0} frames/s  {2,5:0.0} % of a core  {3,5:0.0} % graphics" -f $w[0], (((& $n) - $f0) / $k.Elapsed.TotalSeconds), (($p.TotalProcessorTime.TotalMilliseconds - $c0) / $k.Elapsed.TotalMilliseconds * 100), ($g / $r))
        Stop-All @($p)
        Remove-Item $err, $prog -ErrorAction SilentlyContinue
    }
}

$state = Ask-Tableston
$os = Get-CimInstance Win32_OperatingSystem
Say "Tableston $($state.host.version), app $($state.tablet.app), Windows build $($os.BuildNumber)  $(Get-Date -Format s)"
Say "PC: $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()), $cores threads, $([math]::Round($os.TotalVisibleMemorySize / 1MB)) GB, $(@(Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ' + ')"
Say "Tablet: $($state.tablet.model), $($state.tablet.via), quality $($state.host.settings.quality), codec $($state.host.settings.codec)"

if ($Now -gt 0) { Measure-Load 'as it is now' $Now; return }
if (-not $state.host.connected) { throw 'Connect the tablet first: this measures the picture on it.' }

$mode = $state.tablet.mode
function Restore {
    # the service of the same name runs all the time, so the process says nothing; the shell starts
    # it without administrator rights, whatever this window has
    if (-not [Win]::Running()) { Start-Process explorer.exe "`"$dir\Tableston.exe`"" } else { try { Do-Tableston 'pause' $false; Do-Tableston 'mode' $mode } catch {} }
}
if ($Game) {
    $n = 0
    function Step([string]$label) {
        $script:n++
        if (-not $Silent) { 1..$script:n | ForEach-Object { [Console]::Beep(880, 120); Start-Sleep -Milliseconds 80 } }
        Write-Host "$script:n. $label"
        Start-Sleep 3
        Measure-Load $label $Seconds
    }
    Write-Host "Go back to the game now. In $Wait seconds five measurements start, $Seconds seconds each;" -ForegroundColor Yellow
    Write-Host 'one to five beeps tell which. Stay in the same place of the game and note the FPS if RivaTuner does not run.' -ForegroundColor Yellow
    Start-Sleep $Wait
    try {
        Step 'game, as it is'
        Do-Tableston 'mode' 'PANEL'; Start-Sleep 4; Step 'game, panel only'
        Do-Tableston 'pause' $true; Start-Sleep 7; Step 'game, tablet off (no second screen)'
        [void][Win]::Quit(); Start-Sleep 9; Step 'game, Tableston closed'
        Restore; Start-Sleep 25; Do-Tableston 'mode' $mode; Start-Sleep 4; Step 'game, as it is again'
    } finally { Restore }
    Say "`r`n=== In short"
    Say (($summary | Format-Table -AutoSize | Out-String -Width 220).Trim() -replace '(?<!\r)\n', "`r`n")
    $report -join "`r`n" | Out-File $Out -Encoding utf8
    Write-Host "`nSaved: $Out" -ForegroundColor Green
    return
}
$helpers = @()
try {
    Write-Host 'About five minutes. Please leave PC and tablet alone meanwhile.' -ForegroundColor Yellow
    Do-Tableston 'mode' 'PANEL'; Start-Sleep 6
    Measure-Load 'panel only' $Seconds
    Do-Tableston 'mode' 'MONITOR'; Start-Sleep 6
    Measure-Load 'monitor, nothing moves' $Seconds
    $b = ([Windows.Forms.Screen]::AllScreens | Where-Object { $_.DeviceName -eq [Win]::Tablet() }).Bounds
    if ($b) {
        $move = Start-Movement $b; $helpers += $move; Start-Sleep 5
        Measure-Load 'monitor, everything moves' $Seconds
        $burden = @(Start-Burden); $helpers += $burden; Start-Sleep 4
        Measure-Load 'monitor, everything moves, processor full' $Seconds
        Stop-All $burden; Start-Sleep 3
        Test-Ways $b
        Stop-All @($move)
    } else { Say 'The tablet is not a separate screen, no moving picture.' }
    if (-not $KeepOpen) {
        Do-Tableston 'mode' $mode
        if ([Win]::Quit()) {
            Start-Sleep 12
            Measure-Load 'Tableston closed' $Seconds
        }
    }
} finally {
    Stop-All $helpers
    Restore
}
Say "`r`n=== In short"
Say (($summary | Format-Table -AutoSize | Out-String -Width 200).Trim() -replace '(?<!\r)\n', "`r`n")
$report -join "`r`n" | Out-File $Out -Encoding utf8
Write-Host "`nSaved: $Out" -ForegroundColor Green
