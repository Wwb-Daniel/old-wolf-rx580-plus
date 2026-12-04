@echo off
setlocal
title Old Wolf RX580+ - Modo Grafica Integrada / 2-4GB VRAM (APU)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Profile igpu %*
if errorlevel 1 (
    echo.
    pause
)
