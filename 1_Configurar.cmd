@echo off
setlocal
title Old Wolf RX580+ - Configuracion Inicial
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0launcher\Setup.ps1" %*
echo.
pause
