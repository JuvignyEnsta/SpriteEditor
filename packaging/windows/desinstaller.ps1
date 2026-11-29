# Désinstalle l'Éditeur de sprites rétro installé par installer.ps1 : dossier
# d'installation, raccourci, entrée de désinstallation, entrée du PATH.
# Les projets (.rsprite) et les exports ne sont jamais touchés.
$ErrorActionPreference = 'Stop'
$cle = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SpriteEditor'
$dossier = $null
if (Test-Path $cle) { $dossier = (Get-ItemProperty -Path $cle).InstallLocation }
if (-not $dossier) { $dossier = Join-Path $env:LOCALAPPDATA 'Programs\SpriteEditor' }

$lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Éditeur de sprites rétro.lnk'
if (Test-Path $lnk) { Remove-Item -Force $lnk }

$chemin = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($chemin -and (($chemin -split ';') -contains $dossier)) {
    $reste = ($chemin -split ';' | Where-Object { $_ -and ($_ -ne $dossier) }) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $reste, 'User')
}
if (Test-Path $cle) { Remove-Item -Force -Recurse $cle }

# Le script se trouve dans le dossier à supprimer : on sort d'abord du dossier.
Set-Location $env:TEMP
if (Test-Path $dossier) { Remove-Item -Force -Recurse $dossier }
Write-Host "Éditeur de sprites rétro désinstallé ($dossier)."
