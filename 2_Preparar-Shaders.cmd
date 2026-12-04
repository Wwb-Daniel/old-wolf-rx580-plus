@echo off
setlocal
title Old Wolf RX580+ - Preparar Shaders (1ra vez)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Prepare %*
echo.
pause
