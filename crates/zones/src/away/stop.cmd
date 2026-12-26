@echo off
rem Stops the server; it doesn't start by itself any more either.
setlocal
cd /d "%~dp0"
net session >nul 2>&1
if errorlevel 1 (
    set "ME=%~f0"
    powershell -NoProfile -Command "Start-Process -FilePath $env:ME -Verb RunAs"
    exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0server.ps1" stop
if not "%SSR_NO_PAUSE%"=="1" pause
