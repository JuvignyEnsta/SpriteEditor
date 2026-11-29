@echo off
rem Lance installer.ps1 sans changer la politique d'execution de PowerShell.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer.ps1" %*
pause
