param([switch]$CheckRunningWindow)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Add-Type -AssemblyName System.Drawing
$directory = Join-Path $root 'src-tauri/icons'
function Assert-Mark([System.Drawing.Bitmap]$bitmap, [string]$label) {
    if ($bitmap.Width -ne $bitmap.Height) { throw "$label is not square." }
    $n = $bitmap.Width
    $center = $bitmap.GetPixel([int]($n/2), [int]($n/2))
    $ring = $bitmap.GetPixel([int]($n/2), [int]($n*7.5/23))
    if ($bitmap.GetPixel(0,0).A -ne 0) { throw "$label lost transparent corners." }
    if ($center.A -lt 250 -or [Math]::Abs($center.R-237) -gt 3 -or [Math]::Abs($center.G-237) -gt 3 -or [Math]::Abs($center.B-237) -gt 3) { throw "$label does not match the titlebar tile." }
    if ($ring.A -lt 250 -or [Math]::Abs($ring.R-23) -gt 10 -or [Math]::Abs($ring.G-23) -gt 10 -or [Math]::Abs($ring.B-23) -gt 10) { throw "$label does not match the titlebar ring." }
}
foreach ($entry in @(@('32x32.png',32),@('128x128.png',128),@('128x128@2x.png',256),@('icon.png',512))) {
    $bitmap = [System.Drawing.Bitmap]::new((Join-Path $directory $entry[0]))
    try {
        if ($bitmap.Width -ne $entry[1] -or $bitmap.Height -ne $entry[1]) { throw "Unexpected PNG dimensions: $($entry[0])" }
        Assert-Mark $bitmap $entry[0]
        Write-Output "PASS $($entry[0]): $($bitmap.Width)x$($bitmap.Height), matching mark and transparency"
    } finally { $bitmap.Dispose() }
}
$bytes = [System.IO.File]::ReadAllBytes((Join-Path $directory 'icon.ico'))
if ([BitConverter]::ToUInt16($bytes,0) -ne 0 -or [BitConverter]::ToUInt16($bytes,2) -ne 1) { throw 'Invalid Windows ICO header.' }
$count = [BitConverter]::ToUInt16($bytes,4)
$sizes = @()
for ($index=0; $index -lt $count; $index++) {
    $offset = 6 + 16*$index
    $size = if ($bytes[$offset] -eq 0) {256} else {[int]$bytes[$offset]}
    $length = [BitConverter]::ToUInt32($bytes,$offset+8)
    $start = [BitConverter]::ToUInt32($bytes,$offset+12)
    if ($start+$length -gt $bytes.Length) { throw 'ICO frame exceeds file boundary.' }
    $sizes += $size
}
foreach ($size in @(16,32,48,256)) { if ($sizes -notcontains $size) { throw "Missing Windows icon size $size" } }
Write-Output "PASS icon.ico frames: $($sizes -join ', ')"
$config = Get-Content -LiteralPath (Join-Path $root 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
if ($config.bundle.icon -notcontains 'icons/icon.ico' -or $config.bundle.icon -notcontains 'icons/icon.png') { throw 'Tauri native icon configuration is missing.' }
$html = [System.IO.File]::ReadAllText((Join-Path $root 'index.html'))
if ($html -notmatch 'rel="icon"[^>]+href="/app-icon.svg"') { throw 'Browser icon does not use the shared SVG.' }
Write-Output 'PASS native and browser icon wiring'
if ($CheckRunningWindow) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class CasualIconProbe {
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, UIntPtr wParam, IntPtr lParam, uint flags, uint timeout, out UIntPtr result);
    [DllImport("user32.dll", EntryPoint="GetClassLongPtrW")] static extern IntPtr GetClassLongPtr(IntPtr hwnd,int index);
    public static IntPtr Read(IntPtr hwnd) {
        foreach(uint slot in new uint[]{1,0,2}) {
            UIntPtr icon;
            SendMessageTimeout(hwnd,0x7f,new UIntPtr(slot),IntPtr.Zero,2,2000,out icon);
            if(icon!=UIntPtr.Zero)return new IntPtr(unchecked((long)icon.ToUInt64()));
        }
        return GetClassLongPtr(hwnd,-14);
    }
}
'@
    $window = Get-Process casual-record -ErrorAction Stop | Where-Object {$_.MainWindowHandle -ne 0} | Select-Object -First 1
    if (-not $window) { throw 'No running Casual Record window; preserve the current Portkeeper instance rather than launching a second one.' }
    $handle = [CasualIconProbe]::Read($window.MainWindowHandle)
    if ($handle -eq [IntPtr]::Zero) { throw 'Running window has no native icon.' }
    $icon = [System.Drawing.Icon]::FromHandle($handle)
    $bitmap = $icon.ToBitmap()
    try {
        Assert-Mark $bitmap 'Running window icon'
        $qa = Join-Path $root 'release/qa'
        [System.IO.Directory]::CreateDirectory($qa) | Out-Null
        $bitmap.Save((Join-Path $qa 'native-app-icon.png'),[System.Drawing.Imaging.ImageFormat]::Png)
        Write-Output "PASS running native window icon (PID $($window.Id), $($bitmap.Width)x$($bitmap.Height))"
    } finally { $bitmap.Dispose(); $icon.Dispose() }
    $exeIcon = [System.Drawing.Icon]::ExtractAssociatedIcon($window.Path)
    if (-not $exeIcon) { throw 'Built executable has no icon resource.' }
    $exeBitmap = $exeIcon.ToBitmap()
    try {
        Assert-Mark $exeBitmap 'Executable icon resource'
        $exeBitmap.Save((Join-Path $qa 'exe-app-icon.png'),[System.Drawing.Imaging.ImageFormat]::Png)
        Write-Output "PASS executable icon resource ($($exeBitmap.Width)x$($exeBitmap.Height))"
    } finally { $exeBitmap.Dispose(); $exeIcon.Dispose() }
}
