# Regenerate the native icons from the same mark used in the default title bar.
# Uses the project's installed Tauri CLI; no additional image/build dependencies.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$source = Join-Path $root 'public/app-icon.svg'
$cli = Join-Path $root 'node_modules/@tauri-apps/cli/tauri.js'
$output = Join-Path $root 'src-tauri/icons'
$staging = Join-Path ([System.IO.Path]::GetTempPath()) ('casual-record-icons-' + [guid]::NewGuid().ToString('N'))
try {
    & node $cli icon $source --output $staging
    if ($LASTEXITCODE -ne 0) { throw 'Tauri icon generation failed.' }
    $files = @('icon.ico', 'icon.png', '32x32.png', '128x128.png', '128x128@2x.png')
    foreach ($name in $files) {
        if (-not (Test-Path -LiteralPath (Join-Path $staging $name) -PathType Leaf)) {
            throw "Missing generated icon: $name"
        }
    }
    # Keep only the Windows/desktop resources. No unused mobile icon trees.
    foreach ($name in $files) {
        Copy-Item -LiteralPath (Join-Path $staging $name) -Destination (Join-Path $output $name) -Force
    }
    Get-ChildItem -LiteralPath $output -File | Select-Object Name, Length
} finally {
    if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
}
