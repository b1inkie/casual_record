@echo off
setlocal
cd /d "%~dp0.."
where cl.exe >nul 2>&1
if not errorlevel 1 goto build

set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" goto build
for /f "usebackq delims=" %%I in (`"%VSWHERE%" -all -products * -property installationPath`) do (
  for /d %%V in ("%%I\VC\Tools\MSVC\*") do (
    if exist "%%V\bin\Hostx64\x64\cl.exe" (
      set "VCVARS=%%I\VC\Auxiliary\Build\vcvars64.bat"
      goto environment
    )
  )
)
goto build

:environment
call "%VCVARS%" >nul
if errorlevel 1 exit /b %errorlevel%

:build
if "%~1"=="--dev" goto develop
if "%~1"=="--test" goto test
call npm run desktop:build
exit /b %errorlevel%

:develop
node node_modules\@tauri-apps\cli\tauri.js dev
exit /b %errorlevel%

:test
cargo test --locked --manifest-path src-tauri\Cargo.toml
exit /b %errorlevel%
