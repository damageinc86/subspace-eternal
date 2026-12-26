@echo off
rem Starts the server now, and by itself whenever this computer starts.
rem (Made by Subspace Eternal.)
setlocal
cd /d "%~dp0"
net session >nul 2>&1
if errorlevel 1 (
    echo Windows asks whether this may make changes: press Yes. The server is set to
    echo start with this computer, and the firewall lets players in.
    set "ME=%~f0"
    powershell -NoProfile -Command "Start-Process -FilePath $env:ME -Verb RunAs"
    exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0server.ps1" start
if not "%SSR_NO_PAUSE%"=="1" pause
