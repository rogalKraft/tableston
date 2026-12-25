# Draws every picture of the PC program from the Tableston sign (the same as
# android/…/ic_launcher_foreground.xml). Only needed after changing the sign.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$here = Split-Path -Parent $PSCommandPath
$repo = Split-Path -Parent $here

# Parts of the sign in its own units (54 x 36): x, y, width, height
$parts = @(@(0, 0, 34, 36), @(38, 0, 16, 18), @(38, 22, 16, 14))
$warm = '#F8EBDD', '#F0A060', '#B5623A'
$dark = '#4A342A', '#D9782F', '#8F4A2A'

function Add-Rounded($g, $brush, [float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $g.FillPath($brush, $p)
    $p.Dispose()
}

# width/height of the picture, share of the width the sign takes, colours, background or $null
function New-Sign([int]$w, [int]$h, [double]$share, $colours, $back, [bool]$round) {
    $b = New-Object Drawing.Bitmap $w, $h, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    if ($back) {
        $br = New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($back))
        if ($round) { Add-Rounded $g $br 0 0 $w $h ($w * 0.22) } else { $g.FillRectangle($br, 0, 0, $w, $h) }
    }
    $s = $w * $share / 54
    $x0 = ($w - 54 * $s) / 2
    $y0 = ($h - 36 * $s) / 2
    for ($i = 0; $i -lt 3; $i++) {
        $q = $parts[$i]
        $br = New-Object Drawing.SolidBrush ([Drawing.ColorTranslator]::FromHtml($colours[$i]))
        Add-Rounded $g $br ($x0 + $q[0] * $s) ($y0 + $q[1] * $s) ($q[2] * $s) ($q[3] * $s) (4 * $s)
    }
    $g.Dispose()
    , $b
}

function Get-Pixels($b) {
    $r = New-Object Drawing.Rectangle 0, 0, $b.Width, $b.Height
    $d = $b.LockBits($r, 'ReadOnly', 'Format32bppArgb')
    $bytes = New-Object byte[] ($d.Stride * $b.Height)
    [Runtime.InteropServices.Marshal]::Copy($d.Scan0, $bytes, 0, $bytes.Length)
    $b.UnlockBits($d)
    , $bytes
}

function Save-Ico([string]$file, [double]$share, $colours, $back) {
    $sizes = 16, 20, 24, 32, 40, 48, 64, 256
    $images = foreach ($n in $sizes) {
        $b = New-Sign $n $n $share $colours $back $true
        $m = New-Object IO.MemoryStream
        if ($n -eq 256) {
            $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
        } else {
            # small sizes as bitmaps, bottom row first, followed by an empty mask
            $w = New-Object IO.BinaryWriter $m
            $w.Write([int]40); $w.Write([int]$n); $w.Write([int](2 * $n)); $w.Write([int16]1); $w.Write([int16]32)
            1..6 | ForEach-Object { $w.Write([int]0) }
            $px = Get-Pixels $b
            for ($y = $n - 1; $y -ge 0; $y--) { $w.Write($px, $y * $n * 4, $n * 4) }
            $w.Write((New-Object byte[] ([int]([Math]::Ceiling($n / 32) * 4 * $n))))
        }
        $b.Dispose()
        , $m.ToArray()
    }
    $out = New-Object IO.BinaryWriter ([IO.File]::Create($file))
    $out.Write([int16]0); $out.Write([int16]1); $out.Write([int16]$sizes.Count)
    $at = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $n = [byte]($sizes[$i] % 256)
        $out.Write($n); $out.Write($n); $out.Write([int16]0); $out.Write([int16]1); $out.Write([int16]32)
        $out.Write([int]$images[$i].Length); $out.Write([int]$at)
        $at += $images[$i].Length
    }
    foreach ($i in $images) { $out.Write([byte[]]$i) }
    $out.Close()
}

$back = '#3B2418'
Save-Ico "$here\Tableston.ico" 0.66 $warm $back
Save-Ico "$here\Tableston-tray.ico" 0.96 $warm $null
Save-Ico "$here\Tableston-tray-light.ico" 0.96 $dark $null
$b = New-Sign 256 256 0.66 $warm $back $true
$b.Save("$here\Tableston-logo.png", [Drawing.Imaging.ImageFormat]::Png)
# for the picture the webcam shows while the tablet's camera is off
[IO.File]::WriteAllBytes("$repo\host\assets\logo-128.bgra", (Get-Pixels (New-Sign 128 128 0.66 $warm $back $true)))
New-Item -ItemType Directory -Force "$here\wizard" | Out-Null
foreach ($n in 58, 77, 97, 124, 159) { (New-Sign $n $n 0.66 $warm $back $true).Save("$here\wizard\small-$n.png", [Drawing.Imaging.ImageFormat]::Png) }
foreach ($s in @(202, 386), @(269, 514), @(336, 642), @(430, 822), @(534, 1022)) { (New-Sign $s[0] $s[1] 0.6 $warm $back $false).Save("$here\wizard\large-$($s[0]).png", [Drawing.Imaging.ImageFormat]::Png) }
'done'
