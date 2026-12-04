param([string]$Ffmpeg = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
if (-not $Ffmpeg) {
    $command = Get-Command ffmpeg -ErrorAction SilentlyContinue
    if ($command) { $Ffmpeg = $command.Source }
}
if (-not $Ffmpeg -or -not (Test-Path -LiteralPath $Ffmpeg -PathType Leaf)) {
    throw 'Pass -Ffmpeg with a test-only ffmpeg.exe path. FFmpeg is not an application dependency.'
}
& cargo test --locked --manifest-path src-tauri/Cargo.toml actual_encoder_backend_matrix -- --ignored --nocapture --test-threads=1
if ($LASTEXITCODE -ne 0) { throw 'Native encoder-mode identity/encoding tests failed.' }
$output = Join-Path $root 'release/qa/encoder-modes'
# Windows PowerShell 5 emits a JSON array as one pipeline object. Assign it
# directly so foreach sees cases, not a nested array with array-valued properties.
$cases = ConvertFrom-Json -InputObject ([System.IO.File]::ReadAllText((Join-Path $output 'result.json')))
if ($cases.Count -ne 12) { throw 'Expected exactly 12 independent codec/backend/strategy cases.' }
$decoded = @()
foreach ($case in $cases) {
    if ($case.case -isnot [string] -or $case.passed -isnot [bool]) { throw 'Malformed encoder test case.' }
    if (-not $case.passed) { continue }
    if ($case.path -isnot [string] -or -not (Test-Path -LiteralPath $case.path -PathType Leaf)) { throw 'Expected one literal input file per decode.' }
    # Decode every video/audio sample. Never touch user recordings or their metadata.
    & $Ffmpeg -nostdin -v error -i $case.path -map '0:v:0' -map '0:a:0' -f null NUL
    if ($LASTEXITCODE -ne 0) { throw "Full audio/video decode failed: $($case.case)" }
    $decoded += [pscustomobject]@{ Case = $case.case; Path = $case.path; Encoder = $case.encoder.name; Hardware = $case.encoder.hardware; FullDecode = 'passed' }
}
if ($decoded.Count -eq 0) { throw 'No playable test recordings were produced.' }
$report = [pscustomobject]@{
    VerifiedAt = (Get-Date).ToString('o')
    Content = 'Owned synthetic 1342x786, 40 FPS, AAC 128 kbps stereo at 44100 Hz; no desktop/audio device capture'
    Cases = $cases.Count
    Decoded = $decoded
    Unsupported = @($cases | Where-Object { -not $_.passed } | Select-Object case, error)
}
$report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $output 'verification.json') -Encoding UTF8
$report | ConvertTo-Json -Depth 8
