# Builds Rustemio into .\dist. Needs only rustup with the stable-x86_64-pc-windows-gnu toolchain.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$tc = 'stable-x86_64-pc-windows-gnu'
# cargo writes progress to stderr, which Windows PowerShell would treat as failure.
function Invoke-Cargo { $ErrorActionPreference = 'Continue'; & cargo "+$tc" @args; if ($LASTEXITCODE) { exit $LASTEXITCODE } }
Push-Location tools\dlltool; Invoke-Cargo build --release; Pop-Location
$self = Join-Path (& rustc "+$tc" --print sysroot) 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
$env:PATH = "$PSScriptRoot\tools\dlltool\target\release;$self;$env:PATH"
Invoke-Cargo build --release
New-Item -ItemType Directory -Force dist | Out-Null
# A running copy cannot be overwritten, but it can be renamed; the new one is used from the next start.
Remove-Item dist\rustemio.old*.exe -ErrorAction SilentlyContinue
if (Test-Path dist\rustemio.exe) { Move-Item dist\rustemio.exe "dist\rustemio.old$(Get-Random).exe" }
# The icon goes in before the file reaches dist: Windows remembers an icon by path, and would keep the blank one.
Copy-Item target\release\rustemio.exe target\release\rustemio-icon.exe -Force
& tools\icon\embed.ps1 target\release\rustemio-icon.exe assets\rustemio.ico
Copy-Item target\release\rustemio-icon.exe dist\rustemio.exe -Force
Copy-Item assets\rustemio.ico dist -Force
# Playback engine: beside the app, so nothing else has to be installed. An installed Stremio is only the source of the first copy.
New-Item -ItemType Directory -Force engine, dist\engine | Out-Null
foreach ($n in 'libmpv-2.dll', 'stremio-runtime.exe', 'server.js') {
  if (-not (Test-Path "engine\$n")) { Copy-Item "$env:LOCALAPPDATA\Programs\Stremio\$n" engine }
  # The installer packs it from here too.
  if ($n -eq 'server.js') {
    if (-not (Test-Path engine\server.orig.js)) { Copy-Item engine\server.js engine\server.orig.js }
    node tools\patch-engine.js engine\server.orig.js engine\server.js; if ($LASTEXITCODE) { throw 'server.js could not be patched' }
  }
  $to = Get-Item "dist\engine\$n" -ErrorAction SilentlyContinue
  if (-not $to -or $n -eq 'server.js' -or $to.Length -ne (Get-Item "engine\$n").Length) { Copy-Item "engine\$n" dist\engine -Force }
}
& setup\make.ps1
"Done: $PSScriptRoot\dist\rustemio.exe"
