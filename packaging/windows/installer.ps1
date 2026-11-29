# Installe l'Éditeur de sprites rétro pour l'utilisateur courant (sans droits
# administrateur) : copie dans %LOCALAPPDATA%\Programs\SpriteEditor, raccourci
# dans le menu Démarrer, entrée dans « Applications installées » (pour la
# désinstallation) et, avec -AjouterAuPath, ajout de sprite-cli au PATH.
#
# Usage : clic droit sur installer.cmd (ou double-clic), ou dans PowerShell :
#   powershell -ExecutionPolicy Bypass -File installer.ps1 [-AjouterAuPath] [-Destination DOSSIER]
param(
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs\SpriteEditor'),
    [switch]$AjouterAuPath
)
$ErrorActionPreference = 'Stop'
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$nom = 'Éditeur de sprites rétro'
$version = (Get-Content (Join-Path $ici 'VERSION') -ErrorAction SilentlyContinue | Select-Object -First 1)
if (-not $version) { $version = '0.0.0' }

# Fichiers téléchargés : retire la marque « provenant d'Internet ».
Get-ChildItem -Path $ici -Recurse -File | Unblock-File -ErrorAction SilentlyContinue

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $Destination 'doc') | Out-Null
foreach ($f in 'sprite-editor.exe', 'sprite-cli.exe', 'sprite-editor.ico', 'LISEZMOI.md', 'VERSION', 'desinstaller.ps1', 'desinstaller.cmd') {
    Copy-Item -Force -Path (Join-Path $ici $f) -Destination $Destination
}
Copy-Item -Force -Path (Join-Path $ici 'doc\*') -Destination (Join-Path $Destination 'doc')

# Raccourci dans le menu Démarrer.
$menu = [Environment]::GetFolderPath('Programs')
$shell = New-Object -ComObject WScript.Shell
$lnk = $shell.CreateShortcut((Join-Path $menu "$nom.lnk"))
$lnk.TargetPath = Join-Path $Destination 'sprite-editor.exe'
$lnk.WorkingDirectory = [Environment]::GetFolderPath('MyDocuments')
$lnk.IconLocation = (Join-Path $Destination 'sprite-editor.ico') + ',0'
$lnk.Description = 'Éditer, animer et exporter des sprites pour les machines rétro'
$lnk.Save()

# Entrée de désinstallation (Paramètres > Applications installées).
$cle = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SpriteEditor'
New-Item -Force -Path $cle | Out-Null
$desinst = Join-Path $Destination 'desinstaller.ps1'
Set-ItemProperty -Path $cle -Name DisplayName -Value $nom
Set-ItemProperty -Path $cle -Name DisplayVersion -Value $version
Set-ItemProperty -Path $cle -Name DisplayIcon -Value (Join-Path $Destination 'sprite-editor.ico')
Set-ItemProperty -Path $cle -Name InstallLocation -Value $Destination
Set-ItemProperty -Path $cle -Name UninstallString -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$desinst`""
Set-ItemProperty -Path $cle -Name NoModify -Value 1 -Type DWord
Set-ItemProperty -Path $cle -Name NoRepair -Value 1 -Type DWord

if ($AjouterAuPath) {
    $chemin = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not $chemin) { $chemin = '' }
    if (($chemin -split ';') -notcontains $Destination) {
        [Environment]::SetEnvironmentVariable('Path', ($chemin.TrimEnd(';') + ';' + $Destination).TrimStart(';'), 'User')
        Write-Host "Ajouté au PATH de l'utilisateur : $Destination (ouvrir une nouvelle console)."
    }
}

Write-Host "Installé dans $Destination."
Write-Host "Lancer : menu Démarrer > $nom, ou $Destination\sprite-editor.exe"
Write-Host "Ligne de commande : $Destination\sprite-cli.exe --help"
