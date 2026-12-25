# Builds installer\Output\Tableston-Setup-<version>.exe:
#   powershell -ExecutionPolicy Bypass -File installer\build.ps1
#
# Needs Rust, Visual Studio Build Tools, JDK 17+, the Android SDK, Node.js and Inno Setup 6.6+.
# Third-party programs are downloaded once into deps\ and must match deps.lock.json; after
# changing a version below, run with -UpdateDeps.
param([switch]$UpdateDeps)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$here = Split-Path -Parent $PSCommandPath
$repo = Split-Path -Parent $here
$deps = Join-Path $here 'deps'
$tmp = Join-Path $env:TEMP 'Tableston-build-deps'
New-Item -ItemType Directory -Force $deps, $tmp | Out-Null

function Write-Step($t) { Write-Host "`n==> $t" -ForegroundColor Cyan }
function Invoke-Tool([scriptblock]$run, [string]$what) {
    # tools report progress on stderr; only the exit code counts
    $ErrorActionPreference = 'Continue'
    & $run | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" }
}

# --- Third-party programs ----------------------------------------------------------------
$lockFile = Join-Path $here 'deps.lock.json'
$lock = Get-Content $lockFile -Raw | ConvertFrom-Json
function Get-TreeHash([string]$path) {
    if (Test-Path $path -PathType Leaf) { return (Get-FileHash $path).Hash }
    $root = (Get-Item $path).FullName
    $lines = Get-ChildItem $root -Recurse -File | Sort-Object FullName | ForEach-Object { $_.FullName.Substring($root.Length) + ':' + (Get-FileHash -LiteralPath $_.FullName).Hash }
    $sha = [Security.Cryptography.SHA256]::Create()
    [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($lines -join "`n"))) -replace '-', ''
}
function Confirm-Pinned([string]$name) {
    $h = Get-TreeHash (Join-Path $deps $name)
    if ($lock.$name -eq $h) { Write-Host "   $name ok"; return }
    if (-not $UpdateDeps) { throw "$name is not the expected version (SHA-256 $h). On purpose? -UpdateDeps" }
    $lock | Add-Member -NotePropertyName $name -NotePropertyValue $h -Force
    $lock | ConvertTo-Json | Set-Content $lockFile -Encoding ASCII
}
function Get-Archive([string]$url) {
    $dir = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($url))
    if (-not (Test-Path $dir)) {
        Write-Host "   $url"
        Invoke-WebRequest $url -OutFile "$dir.zip" -UseBasicParsing
        Expand-Archive "$dir.zip" $dir
    }
    $dir
}
Write-Step 'Third-party programs'
if (-not (Test-Path "$deps\ffmpeg.exe")) {
    # this build has the capture filter with dup_frames; its source code is in the same release
    $d = Get-Archive 'https://github.com/samuelgoestomars2607/USBCD/releases/download/build-deps-1/ffmpeg-N-129130-gcd39c36377-win64-gpl.zip'
    Copy-Item (Get-ChildItem $d -Recurse -Filter ffmpeg.exe | Select-Object -First 1).FullName $deps
}
if (-not (Test-Path "$deps\platform-tools")) {
    Copy-Item "$(Get-Archive 'https://dl.google.com/android/repository/platform-tools_r37.0.3-win.zip')\platform-tools" $deps -Recurse
}
if (-not (Test-Path "$deps\vdd")) {
    $d = Get-Archive 'https://github.com/VirtualDrivers/Virtual-Display-Driver/releases/download/25.7.23/VirtualDisplayDriver-x86.Driver.Only.zip'
    New-Item -ItemType Directory "$deps\vdd" | Out-Null
    Copy-Item "$((Get-ChildItem $d -Recurse -Filter MttVDD.inf | Select-Object -First 1).DirectoryName)\*" "$deps\vdd" -Recurse
}
if (-not (Test-Path "$deps\phonebox")) {
    $d = Get-Archive 'https://github.com/ersinkoc/phonebox/releases/download/v0.13.0/PhoneBoxAgent-0.13.0-win-x64.zip'
    Copy-Item (Get-ChildItem $d -Recurse -Filter PhoneBoxAgent.exe | Select-Object -First 1).DirectoryName "$deps\phonebox" -Recurse
}
if (-not (Test-Path "$deps\hex-setup.exe")) {
    Invoke-WebRequest 'https://github.com/anomalyco/hex/releases/download/v3.9.1/hex-setup-3.9.1-windows-x64.exe' -OutFile "$deps\hex-setup.exe" -UseBasicParsing
}
foreach ($n in 'ffmpeg.exe', 'platform-tools', 'vdd', 'phonebox', 'hex-setup.exe') { Confirm-Pinned $n }

# --- Programs ---------------------------------------------------------------------------
Write-Step 'PC programs'
$cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
if (-not $cargo) { $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe" }
# the C runtime is built in (a fresh Windows has no VCRUNTIME140.dll); no user name in the exe
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$env:USERPROFILE=~") -join [char]0x1F
Write-Step 'Pages of the window'
Push-Location "$repo\ui"
try { Invoke-Tool { npm ci --no-audit --no-fund } 'npm ci'; Invoke-Tool { npm run build } 'npm run build' } finally { Pop-Location }
foreach ($d in 'host', 'bridge', 'window') {
    Push-Location (Join-Path $repo $d)
    try { Invoke-Tool { & $cargo build --release --locked } "cargo build ($d)" } finally { Pop-Location }
}
$version = [regex]::Match((Get-Content "$repo\host\Cargo.toml" -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$clsid = [regex]::Match((Get-Content "$repo\host\camera\src\lib.rs" -Raw), '"\{([0-9A-F-]{36})\}"').Groups[1].Value
if (-not $version -or -not $clsid) { throw 'version or camera CLSID not found' }

Write-Step 'Tablet app'
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk" }
Push-Location "$repo\android"
try { Invoke-Tool { & .\gradlew.bat --no-daemon --console=plain -q assembleRelease } 'Gradle' } finally { Pop-Location }
# see android\build.gradle.kts for the second place
$apk = "$repo\android\app\build\outputs\apk\release\app-release.apk", "$env:LOCALAPPDATA\Tableston-build\app\outputs\apk\release\app-release.apk" |
    Where-Object { Test-Path $_ } | Get-Item | Sort-Object LastWriteTime | Select-Object -Last 1
Copy-Item $apk.FullName "$deps\Tableston.apk"
[regex]::Match((Get-Content "$repo\android\app\build.gradle.kts" -Raw), 'versionCode\s*=\s*(\d+)').Groups[1].Value | Set-Content "$deps\Tableston.apk.version" -Encoding ASCII

Write-Step 'Panel'
Remove-Item "$deps\panel" -Recurse -Force -ErrorAction SilentlyContinue
Invoke-Tool { node "$repo\panel\make-config.js" "$deps\panel" } 'make-config.js'

# --- Setup --------------------------------------------------------------------------------
Write-Step "Setup $version"
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found (jrsoftware.org)' }
Invoke-Tool { & $iscc /Qp "/DAppVersion=$version" "/DCamClsid=$clsid" "$here\Tableston.iss" } 'Inno Setup'
Get-Item "$here\Output\Tableston-Setup-$version.exe" | ForEach-Object { Write-Host "`n$($_.FullName)  $([int]($_.Length / 1MB)) MB" -ForegroundColor Green }
