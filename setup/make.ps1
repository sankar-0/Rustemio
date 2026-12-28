# Packs dist\rustemio.exe into dist\RustemioSetup.exe with the C# compiler that ships with Windows.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; $out = Join-Path $root 'target\setup'; New-Item -ItemType Directory -Force $out | Out-Null
$net = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
Add-Type -AssemblyName PresentationCore, WindowsBase
function Compress-To($from, $to) {
  $i = [IO.File]::OpenRead($from); $o = [IO.File]::Create($to); $z = New-Object IO.Compression.DeflateStream $o, ([IO.Compression.CompressionLevel]::Optimal)
  $i.CopyTo($z); $z.Dispose(); $o.Dispose(); $i.Dispose()
}
Compress-To "$root\dist\rustemio.exe" "$out\app.z"
Compress-To "$root\assets\rustemio.ico" "$out\ico.z"
# The engine rarely changes and takes a while to pack.
$engine = foreach ($n in 'libmpv-2.dll', 'stremio-runtime.exe', 'server.js') {
  if (-not (Test-Path "$out\$n.z") -or (Get-Item "$out\$n.z").LastWriteTime -lt (Get-Item "$root\engine\$n").LastWriteTime) { Compress-To "$root\engine\$n" "$out\$n.z" }
  "/res:$out\$n.z,$n"
}
# Fonts go in as a WPF resource, never as separate files.
$w = New-Object Resources.ResourceWriter "$out\RustemioSetup.g.resources"
Get-ChildItem "$root\assets\fonts\*.otf" | ForEach-Object { $w.AddResource("fonts/$($_.Name.ToLower())", (New-Object IO.MemoryStream (, [IO.File]::ReadAllBytes($_.FullName)))) }
$w.Close()
$font = @([Windows.Media.Fonts]::GetFontFamilies("$root\assets\fonts\"))[0].Source.Split('#')[-1]
$ver = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
Set-Content "$out\Ver.cs" -Encoding utf8 "[assembly: System.Reflection.AssemblyTitle(`"Rustemio Setup`")][assembly: System.Reflection.AssemblyProduct(`"Rustemio`")][assembly: System.Reflection.AssemblyVersion(`"$ver.0`")] static class Ver { public const string Text = `"$ver`", Font = `"$font`"; }"
$refs = 'PresentationCore', 'PresentationFramework', 'WindowsBase' | ForEach-Object { "/r:$net\WPF\$_.dll" }
& "$net\csc.exe" /nologo /utf8output /codepage:65001 /target:winexe /platform:x64 /optimize+ "/out:$out\RustemioSetup.exe" "/win32icon:$root\assets\rustemio.ico" "/win32manifest:$PSScriptRoot\app.manifest" `
  $refs "/r:$net\System.Xaml.dll" "/r:$net\System.Windows.Forms.dll" "/res:$out\app.z,app" "/res:$out\ico.z,ico" $engine "/res:$root\assets\rustemio.ico,logo" "/res:$PSScriptRoot\setup.xaml,xaml" "/res:$out\RustemioSetup.g.resources,RustemioSetup.g.resources" "$PSScriptRoot\Setup.cs" "$out\Ver.cs"
if ($LASTEXITCODE) { exit 1 }
# One that is open cannot be overwritten, but it can be moved aside.
Get-ChildItem "$root\dist\RustemioSetup.old*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
try { Copy-Item "$out\RustemioSetup.exe" "$root\dist\RustemioSetup.exe" -Force } catch { Rename-Item "$root\dist\RustemioSetup.exe" "RustemioSetup.old$(Get-Random).exe"; Copy-Item "$out\RustemioSetup.exe" "$root\dist\RustemioSetup.exe" }
"Done: $root\dist\RustemioSetup.exe (font: $font)"
