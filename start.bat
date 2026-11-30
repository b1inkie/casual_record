@echo off
setlocal
cd /d "%~dp0"
where node >nul 2>&1
if errorlevel 1 (
    echo [ERROR] Node.js was not found. Install Node.js and reopen this file.
    pause
    exit /b 1
)
rem Portkeeper owns the service process tree. This file only requests startup.
node .dev-services\preview.mjs
if errorlevel 1 (
    echo [ERROR] Portkeeper startup failed. No existing process was killed.
    pause
    exit /b 1
)
exit /b 0
