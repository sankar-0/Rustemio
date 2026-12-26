# Puts an .ico inside an .exe, so Explorer and pinned shortcuts show it: embed.ps1 app.exe icon.ico
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Ico)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.IO; using System.ComponentModel; using System.Runtime.InteropServices;
public static class IconRes {
  [DllImport("kernel32", CharSet=CharSet.Unicode, SetLastError=true)] static extern IntPtr BeginUpdateResourceW(string f, bool wipe);
  [DllImport("kernel32", SetLastError=true)] static extern bool UpdateResourceW(IntPtr h, IntPtr type, IntPtr name, ushort lang, byte[] d, int n);
  [DllImport("kernel32", SetLastError=true)] static extern bool EndUpdateResourceW(IntPtr h, bool discard);
  static void Ok(bool b) { if (!b) throw new Win32Exception(); }
  public static void Put(string exe, string ico) {
    byte[] f = File.ReadAllBytes(ico); int n = BitConverter.ToUInt16(f, 4);
    IntPtr h = BeginUpdateResourceW(exe, false); Ok(h != IntPtr.Zero);
    byte[] g = new byte[6 + 14 * n]; Array.Copy(f, g, 6);
    for (int i = 0; i < n; i++) {
      int e = 6 + 16 * i, len = BitConverter.ToInt32(f, e + 8); byte[] d = new byte[len];
      Array.Copy(f, BitConverter.ToInt32(f, e + 12), d, 0, len);
      Array.Copy(f, e, g, 6 + 14 * i, 12); g[6 + 14 * i + 12] = (byte)(i + 1);
      Ok(UpdateResourceW(h, (IntPtr)3, (IntPtr)(i + 1), 0, d, len));
    }
    Ok(UpdateResourceW(h, (IntPtr)14, (IntPtr)1, 0, g, g.Length)); Ok(EndUpdateResourceW(h, false));
  }
}
'@
# A fresh .exe is often held for a moment by the virus scanner.
for ($i = 1; ; $i++) {
    try { [IconRes]::Put((Resolve-Path $Exe).Path, (Resolve-Path $Ico).Path); break } catch { if ($i -ge 10) { throw }; Start-Sleep -Seconds 1 }
}
