@echo off
setlocal
title Old Wolf RX580+ - Nativo (Sin Frame Gen)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Profile nativo %*
if errorlevel 1 (
    echo.
    pause
)
