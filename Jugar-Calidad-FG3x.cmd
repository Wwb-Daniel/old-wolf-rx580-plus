@echo off
setlocal
title Old Wolf RX580+ - Calidad Alta 1080p + Frame Gen 3x
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Profile calidad %*
if errorlevel 1 (
    echo.
    pause
)
