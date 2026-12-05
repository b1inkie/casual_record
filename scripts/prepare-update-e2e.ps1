# Build a lower-version fixture from the CURRENT updater, not the incompatible historical binary.
# Only generated copies are changed. Production versions, source, ZIP and private key stay untouched.
param([string]$FixtureVersion = '0.1.1', [switch]$WindowControls)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$testRoot = Join-Path $root 'release/qa/update-e2e'
$source = Join-Path $testRoot $(if ($WindowControls) { 'fixed-source' } else { 'source' })
$output = Join-Path $testRoot $(if ($WindowControls) { 'fixed' } else { 'app' })
if (Test-Path $source) { throw 'Existing isolated fixture source found. Archive the previous test artifacts before preparing a new run.' }
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
if ([version]$FixtureVersion -ge [version]$version) { throw 'Fixture must have a lower version than the currently published target.' }
if (!(Test-Path dist/index.html)) { throw 'Build the tested frontend first: npm run build' }
New-Item -ItemType Directory -Force "$source/src-tauri", "$source/dist", "$source/.cargo" | Out-Null
Copy-Item src-tauri/src, src-tauri/native, src-tauri/icons, src-tauri/capabilities "$source/src-tauri" -Recurse
Copy-Item src-tauri/Cargo.toml, src-tauri/Cargo.lock, src-tauri/build.rs, src-tauri/tauri.conf.json, src-tauri/update-config.json "$source/src-tauri"
Copy-Item dist/* "$source/dist" -Recurse
Copy-Item .cargo/config.toml "$source/.cargo/config.toml"
$utf8 = New-Object Text.UTF8Encoding($false)
# These are intentionally generated fixture files, never the project's real version files.
$toml = Join-Path $source 'src-tauri/Cargo.toml'
$text = [IO.File]::ReadAllText($toml)
$text = [regex]::Replace($text, '(?m)^version = "' + [regex]::Escape($version) + '"', ('version = "' + $FixtureVersion + '"'), 1)
[IO.File]::WriteAllText($toml, $text, $utf8)
$lock = Join-Path $source 'src-tauri/Cargo.lock'
$text = [IO.File]::ReadAllText($lock)
$pattern = '(name = "casual-record"\r?\nversion = ")' + [regex]::Escape($version) + '"'
$text = [regex]::Replace($text, $pattern, ('${1}' + $FixtureVersion + '"'), 1)
[IO.File]::WriteAllText($lock, $text, $utf8)
$configFile = Join-Path $source 'src-tauri/tauri.conf.json'
$config = [IO.File]::ReadAllText($configFile) | ConvertFrom-Json
$config.version = $FixtureVersion
$config.build.beforeBuildCommand = ''
[IO.File]::WriteAllText($configFile, ($config | ConvertTo-Json -Depth 10), $utf8)
# Share dependency cache only. The resulting executable is copied to its own app directory.
$env:CARGO_TARGET_DIR = Join-Path $root 'src-tauri/target'
cargo build --release --locked --features tauri/custom-protocol --manifest-path "$source/src-tauri/Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw 'Fixture release build failed' }
New-Item -ItemType Directory -Force $output | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR/release/casual-record.exe" (Join-Path $output 'CasualRecord.exe')
# WebView2 150+ ignores WEBVIEW2_* arguments for elevated hosts. Launch this
# isolated fixture with a restricted medium-integrity token, not an HKLM override.
$compiler = Join-Path $env:WINDIR 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
& $compiler /nologo /target:exe "/out:$testRoot/launcher.exe" (Join-Path $root 'scripts/update-e2e-launcher.cs')
if ($LASTEXITCODE -ne 0) { throw 'Test-only ordinary-permission launcher build failed' }
if ($WindowControls) {
    Write-Output 'Prepared isolated window-control fix. Run node scripts/test-native-window-controls.mjs'
} else {
    Write-Output "Prepared version-only test fixture $FixtureVersion -> published $version. Run node scripts/test-published-update.mjs"
}
