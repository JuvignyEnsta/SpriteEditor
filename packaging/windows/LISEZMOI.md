# Éditeur de sprites rétro — installation sous Windows 10 et 11

Éditeur de sprites pour machines rétro (ZX Spectrum, Amstrad CPC, C64, MSX,
Thomson, Oric, Apple II, Atari ST, Amiga, Enterprise, DAI, SAM Coupé, QL…) :
il édite, anime et exporte des sprites en respectant les vraies limites
graphiques de chaque machine. Les exports produisent des données, des
routines assembleur et des programmes BASIC à utiliser sur un émulateur ou
sur une machine d'époque.

## 1. Contenu de l'archive

| Fichier | Rôle |
|---|---|
| `sprite-editor.exe` | l'éditeur (application graphique) |
| `sprite-cli.exe` | les outils en ligne de commande (validation, export, conversion) |
| `doc\manuel-utilisateur.pdf` | manuel utilisateur complet |
| `doc\manuel-developpeur.pdf` | manuel développeur |
| `installer.cmd`, `installer.ps1` | installation pour l'utilisateur courant |
| `desinstaller.cmd`, `desinstaller.ps1` | désinstallation |
| `sprite-editor.ico`, `VERSION` | icône du raccourci, numéro de version |

Programmes 64 bits (x86-64) pour **Windows 10 ou 11**, sans DLL à
installer : ils n'utilisent que des bibliothèques de Windows (dont le
runtime C universel, présent dans Windows 10 et 11). Ils sont compilés sous
Linux (compilation croisée, chaîne GNU liée par zig) et ne sont pas signés.

## 2. Installer

1. Décompressez l'archive (clic droit > **Extraire tout…**).
2. Double-cliquez sur **`installer.cmd`**. Le script :
   - copie les programmes et les manuels dans
     `%LOCALAPPDATA%\Programs\SpriteEditor` (aucun droit administrateur) ;
   - ajoute **« Éditeur de sprites rétro »** au menu Démarrer ;
   - ajoute une entrée dans **Paramètres > Applications > Applications
     installées**, d'où l'on peut désinstaller.

   Pour pouvoir taper `sprite-cli` dans n'importe quelle console, lancez
   plutôt dans PowerShell :
   `powershell -ExecutionPolicy Bypass -File installer.ps1 -AjouterAuPath`.
3. Sans rien installer, on peut aussi lancer directement
   `sprite-editor.exe` depuis le dossier décompressé.

**Avertissements de Windows.** Les programmes n'étant pas signés,
SmartScreen peut afficher « Windows a protégé votre ordinateur » : cliquez
sur **Informations complémentaires**, puis **Exécuter quand même**.
L'installeur retire de lui-même la marque « fichier provenant
d'Internet » des fichiers de l'archive.

**Désinstaller** : Paramètres > Applications installées > Éditeur de
sprites rétro > Désinstaller, ou `desinstaller.cmd` dans le dossier
d'installation. Vos projets `.rsprite` et vos exports ne sont jamais
touchés.

## 3. Premiers pas

Menu Démarrer > Éditeur de sprites rétro. En ligne de commande (console
ou PowerShell, dans le dossier d'installation ou avec `-AjouterAuPath`) :

```bat
sprite-cli profiles               & rem machines et modes, avec leur statut
sprite-cli exporters              & rem formats d'export et leur vérification
sprite-cli export mon-projet.rsprite --format zx-basic --out build
sprite-editor mon-projet.rsprite  & rem ouvre un projet dans l'éditeur
```

**Langue** : l'éditeur démarre en anglais ; choisissez français, allemand ou
espagnol dans *File > Preferences* (le choix est enregistré dans
`%APPDATA%\SpriteEditor\config.toml`). `sprite-cli` suit ce choix, ou
l'option `--lang fr` / la variable `SPRITE_EDITOR_LANG=fr`.

Le manuel utilisateur (`doc\manuel-utilisateur.pdf`) décrit l'interface,
les contraintes de chaque machine, les exports et contient des tutoriels.

## 4. Configuration requise et dépannage

- **Carte graphique** : l'éditeur dessine avec **OpenGL 2 ou plus
  récent**, fourni par le pilote de la carte graphique (Intel, AMD,
  NVIDIA). Si la fenêtre ne s'ouvre pas (« OpenGL » dans le message
  d'erreur), installez le pilote du constructeur ; dans une machine
  virtuelle, activez l'accélération 3D.
- **« Windows a protégé votre ordinateur »** : voir ci-dessus (programme
  non signé).
- **`installer.cmd` se ferme aussitôt ou PowerShell refuse le script** :
  lancez dans PowerShell
  `powershell -ExecutionPolicy Bypass -File .\installer.ps1` depuis le
  dossier décompressé.
- **Textes produits** : les fichiers `.bas`, `.asm` et `.txt` exportés ont
  des fins de ligne Unix (LF), identiques à celles de la version Linux ; le
  Bloc-notes de Windows 10 (depuis 2018) et de Windows 11 les lit sans
  difficulté.

## 5. Facultatif : émulateurs, assembleurs, compilateurs

Rien de ce qui suit n'est nécessaire pour **éditer** ni pour **exporter**.
Choisissez votre émulateur préféré (ou une machine d'époque) pour lancer les
programmes exportés ; la plupart existent sous Windows : Fuse ou ZXSEC
(Spectrum), cpcec ou WinAPE (CPC), VICE (C64), openMSX (MSX), SimCoupe (SAM
Coupé), Oricutron (Oric), dcmoto (Thomson), sQLux (QL), Hatari (Atari),
WinUAE ou FS-UAE (Amiga), CSpect (Next), DOSBox (PC), MAME (Apple, DAI,
Enterprise, Archimedes). Les ROM ne sont pas fournies.

Assembleurs, seulement pour réassembler les sources `.asm` des exports
`*-asm` : sjasmplus (Z80, et Intel 8080 avec `--i8080`), vasm
(`vasm6502_oldstyle`, `vasm6809_oldstyle`, `vasmm68k_mot`, `vasmarm_std`,
`vasmx86_std`), ca65 de cc65 (65816). Tous existent pour Windows.

## 6. Compiler soi-même sous Windows 10 ou 11

Utile pour une version plus récente des sources, ou pour obtenir des
programmes compilés sur la machine elle-même. Les sources sont dans
l'archive `sprite-editor-<version>-src.zip`.

**À télécharger et installer :**

1. **Rust** : <https://rustup.rs>, lien « rustup-init.exe (64 bits) ».
   Lancez-le et acceptez les choix par défaut (chaîne
   `stable-x86_64-pc-windows-msvc`). Si Visual Studio n'est pas installé,
   rustup propose de l'installer automatiquement (choix 1, « Quick install
   via the Visual Studio Community installer ») : acceptez, c'est ce qu'il
   faut pour l'étape 2. Rust 1.88 ou plus récent est demandé.
2. **Outils de compilation C++ de Microsoft** (éditeur de liens et SDK de
   Windows), si rustup ne les a pas installés : « **Build Tools pour Visual
   Studio 2022** », <https://visualstudio.microsoft.com/fr/downloads/>
   (rubrique « Outils pour Visual Studio »), charge de travail
   **« Développement Desktop en C++ »** (elle comprend MSVC et le SDK
   Windows 10/11). Environ 6 à 8 Go.
3. Facultatif : **Git pour Windows** (<https://git-scm.com/download/win>)
   pour récupérer les sources par `git clone` au lieu de l'archive.

**Compiler** (dans une nouvelle console « Invite de commandes » ou
PowerShell, après l'installation de Rust) :

```bat
cd sprite-editor-0.1.0-src
cargo build --release -p sprite-app -p sprite-cli
```

Les programmes sont dans `target\release\sprite-editor.exe` et
`target\release\sprite-cli.exe` (la première compilation télécharge les
dépendances et dure quelques minutes). Copiez-les à côté de `installer.ps1`
avec les manuels pour réutiliser l'installeur, ou lancez-les directement.
Différence avec l'archive : l'exécutable compilé ainsi n'a pas l'icône
intégrée (l'archive l'ajoute à la compilation croisée) ; le raccourci du
menu Démarrer garde l'icône `sprite-editor.ico`.

Tests (facultatif) : `cargo test --workspace --exclude sprite-verify`.
Les tests qui comparent le code assembleur à sjasmplus ou vasm sont
ignorés si ces outils ne sont pas dans le `PATH`. `sprite-verify` (qui
pilote les émulateurs) est un outil de développement prévu pour Linux.

Les manuels PDF sont fournis compilés ; les recompiler demande une
distribution TeX (MiKTeX ou TeX Live) et `latexmk`.

Licence : MIT ou Apache-2.0, au choix (voir `Cargo.toml` du projet).
