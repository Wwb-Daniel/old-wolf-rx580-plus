@echo off
setlocal
title Old Wolf RX580+ - Max FPS + Frame Gen 2x
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Profile maxfps %*
if errorlevel 1 (
    echo.
    pause
)
