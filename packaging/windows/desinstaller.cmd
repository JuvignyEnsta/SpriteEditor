@echo off
rem Lance desinstaller.ps1 sans changer la politique d'execution de PowerShell.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0desinstaller.ps1"
pause
