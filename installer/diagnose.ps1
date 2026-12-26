# Tableston – Diagnose (Startmenü → „Tableston – Diagnose“). Läuft ohne Administratorrechte
# und schreibt alles nach %LOCALAPPDATA%\Tableston\diagnose.txt.
$ErrorActionPreference = 'Continue'
$data = Join-Path $env:LOCALAPPDATA 'Tableston'
New-Item -ItemType Directory -Force -Path $data | Out-Null
$out = Join-Path $data 'diagnose.txt'
$app = Split-Path -Parent $PSCommandPath
Start-Transcript -Path $out -Force | Out-Null

Write-Output "`n===== Tableston"
Get-Item "$app\Tableston.exe" -ErrorAction SilentlyContinue | Format-List FullName, Length, LastWriteTime | Out-String
Get-Process Tableston -ErrorAction SilentlyContinue | Format-List Id, Path, StartTime | Out-String

Write-Output "`n===== Helper service"
Get-Service TablestonHelper -ErrorAction SilentlyContinue | Format-List Name, Status, StartType | Out-String
Get-Content "$env:ProgramData\Tableston\helper.log" -Tail 30 -ErrorAction SilentlyContinue

Write-Output "`n===== Autostart"
(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Tableston -ErrorAction SilentlyContinue).Tableston

Write-Output "`n===== Monitor-Treiber"
Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object { ($_.HardwareID -join ';') -match 'MttVDD' } |
    Format-List FriendlyName, Status, Class, InstanceId, Problem | Out-String
Write-Output "Parsec (soll unverändert sein):"
Get-PnpDevice -FriendlyName '*Parsec*' -ErrorAction SilentlyContinue | Format-Table FriendlyName, Status -AutoSize | Out-String

Write-Output "`n===== Audio-Geräte"
Get-PnpDevice -Class AudioEndpoint -ErrorAction SilentlyContinue | Format-Table FriendlyName, Status -AutoSize | Out-String

Write-Output "`n===== vdd_settings.xml"
Get-Content C:\VirtualDisplayDriver\vdd_settings.xml -TotalCount 30 -ErrorAction SilentlyContinue
icacls C:\VirtualDisplayDriver 2>&1 | Out-String

Write-Output "`n===== Webcam"
Get-Item "$app\tableston_cam.dll" -ErrorAction SilentlyContinue | Format-List FullName, Length, LastWriteTime | Out-String
(Get-ItemProperty 'Registry::HKEY_LOCAL_MACHINE\SOFTWARE\Classes\CLSID\{9BDFA402-55DC-4CB7-BF0C-BF9A0F609886}\InprocServer32' -ErrorAction SilentlyContinue).'(default)'
Get-Service FrameServer -ErrorAction SilentlyContinue | Format-List Name, Status, StartType | Out-String
Get-PnpDevice -Class Camera -ErrorAction SilentlyContinue | Format-Table FriendlyName, Status -AutoSize | Out-String
Get-Content "$env:ProgramData\Tableston\kamera.log" -Tail 20 -ErrorAction SilentlyContinue

Write-Output "`n===== adb"
& "$app\platform-tools\adb.exe" devices -l 2>&1 | Out-String

Write-Output "`n===== ffmpeg"
& "$app\ffmpeg.exe" -hide_banner -h filter=gfxcapture 2>&1 | Select-Object -First 4 | Out-String

Write-Output "`n===== Log"
Get-Content (Join-Path $data 'tableston.log') -Tail 80 -ErrorAction SilentlyContinue
Stop-Transcript | Out-Null
Start-Process notepad.exe $out
