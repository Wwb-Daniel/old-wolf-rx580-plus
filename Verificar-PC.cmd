@echo off
setlocal
title Old Wolf RX580+ - Verificar PC y Parches
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Launch-OldWolf.ps1" -Profile balanceado -DryRun %*
echo.
pause
