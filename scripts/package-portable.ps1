param([switch]$SkipBuild)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location $project
try {
    if (-not $SkipBuild) {
        $buildScript = Join-Path $PSScriptRoot 'build-windows.cmd'
        & $env:ComSpec /d /c "call `"$buildScript`""
        if ($LASTEXITCODE -ne 0) { throw 'Desktop release build failed.' }
    }

    $executable = Join-Path $project 'src-tauri\target\release\casual-record.exe'
    if (-not (Test-Path $executable)) { throw "Release executable not found: $executable" }
    $releaseDirectory = Join-Path $project 'release'
    $packageDirectory = Join-Path $releaseDirectory 'CasualRecord-portable-x64'
    New-Item -ItemType Directory -Force -Path $packageDirectory | Out-Null
    Copy-Item $executable (Join-Path $packageDirectory 'CasualRecord.exe') -Force
    Copy-Item (Join-Path $project 'PORTABLE.txt') (Join-Path $packageDirectory 'README.txt') -Force
    $archive = Join-Path $releaseDirectory 'CasualRecord-portable-x64.zip'
    # Package only release inputs, never settings/cache left by a local run.
    $staging = Join-Path $releaseDirectory ('.staging-' + [guid]::NewGuid().ToString('N'))
    $cleanPackage = Join-Path $staging 'CasualRecord-portable-x64'
    try {
        New-Item -ItemType Directory -Path $cleanPackage -Force | Out-Null
        Copy-Item $executable (Join-Path $cleanPackage 'CasualRecord.exe')
        Copy-Item (Join-Path $project 'PORTABLE.txt') (Join-Path $cleanPackage 'README.txt')
        Compress-Archive -Path $cleanPackage -DestinationPath $archive -Force
    } finally {
        if (Test-Path $staging) { Remove-Item $staging -Recurse -Force }
    }

    [pscustomobject]@{
        Executable = Join-Path $packageDirectory 'CasualRecord.exe'
        ExecutableMiB = [math]::Round((Get-Item $executable).Length / 1MB, 2)
        Archive = $archive
        ArchiveMiB = [math]::Round((Get-Item $archive).Length / 1MB, 2)
    } | Format-List
} finally {
    Pop-Location
}
