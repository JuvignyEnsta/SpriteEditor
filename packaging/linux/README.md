# Éditeur de sprites rétro — installation sous Linux

Éditeur de sprites pour machines rétro (ZX Spectrum, Amstrad CPC, C64, MSX,
Thomson, Oric, Apple II, Atari ST, Amiga, Enterprise, DAI, SAM Coupé, QL…) :
il édite, anime et exporte des sprites en respectant les vraies limites
graphiques de chaque machine. Les exports produisent des données, des
routines assembleur et des programmes BASIC à utiliser sur un émulateur ou
sur une machine d'époque.

Cette archive contient :

| Fichier | Rôle |
|---|---|
| `bin/sprite-editor` | l'éditeur (application graphique) |
| `bin/sprite-cli` | les outils en ligne de commande (validation, export, conversion, matrice) |
| `share/doc/manuel-utilisateur.pdf` | manuel utilisateur complet |
| `share/doc/manuel-developpeur.pdf` | manuel développeur (architecture, formats, ajout d'une machine) |
| `share/applications/`, `share/icons/` | lanceur et icône pour le menu du bureau |
| `install.sh`, `uninstall.sh` | installation et désinstallation |
| `GLIBC_MINIMUM` | version de la glibc demandée par les binaires |

Binaires x86-64 (64 bits), compilés sous Ubuntu 24.04 et liés par zig
pour une glibc ancienne. Pour une autre architecture, compilez depuis les
sources (plus bas).

## 1. Vérifier la compatibilité

Les binaires demandent la **glibc 2.30 ou plus récente** (version exacte
dans le fichier `GLIBC_MINIMUM` ; ils sont liés par zig pour la glibc 2.31).

```sh
ldd --version | head -1      # affiche la version de la glibc du système
```

Distributions qui conviennent : Ubuntu 20.04 et suivantes, Debian 11
« Bullseye » et suivantes, Linux Mint 20 et suivantes, Fedora 32 et
suivantes, Rocky, Alma et Red Hat Enterprise Linux 9, Arch Linux et
Manjaro à jour. Sur une distribution plus ancienne (Debian 10, Ubuntu
18.04, RHEL 8…), compilez depuis les sources (§ 5).

## 2. Paquets à installer

`sprite-cli` n'a besoin de rien d'autre que la glibc.

L'éditeur ouvre une fenêtre OpenGL sous **X11 ou Wayland** et charge
les bibliothèques suivantes au démarrage (elles sont presque toujours déjà
présentes sur un bureau). Les fenêtres « Ouvrir » et « Enregistrer »
passent par le **portail de bureau** XDG : sans lui, l'éditeur fonctionne,
mais ces boîtes de dialogue ne s'ouvrent pas.

Debian, Ubuntu, Mint :

```sh
sudo apt install libgl1 libegl1 libx11-6 libxcursor1 libxrandr2 libxi6 \
  libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 \
  xdg-desktop-portal xdg-desktop-portal-gtk
```

Fedora :

```sh
sudo dnf install mesa-libGL mesa-libEGL libX11 libXcursor libXrandr libXi \
  libxkbcommon libxkbcommon-x11 libwayland-client libwayland-egl \
  xdg-desktop-portal xdg-desktop-portal-gtk
```

Arch, Manjaro :

```sh
sudo pacman -S --needed mesa libx11 libxcursor libxrandr libxi \
  libxkbcommon libxkbcommon-x11 wayland xdg-desktop-portal xdg-desktop-portal-gtk
```

Sous KDE, `xdg-desktop-portal-kde` remplace avantageusement
`xdg-desktop-portal-gtk` ; sous GNOME, `xdg-desktop-portal-gnome` est en
général déjà installé.

## 3. Installer

```sh
tar xzf sprite-editor-*-linux-x86_64.tar.gz
cd sprite-editor-*-linux-x86_64
./install.sh                         # pour vous seul, dans ~/.local
# ou : sudo ./install.sh --prefix /usr/local   (pour tous les utilisateurs)
```

Si `~/.local/bin` n'est pas dans votre `PATH`, le script indique la ligne
à ajouter à `~/.profile`. On peut aussi lancer les programmes directement
depuis le dossier décompressé, sans rien installer : `./bin/sprite-editor`.

Désinstaller : `./uninstall.sh` (même `--prefix` que pour l'installation).
Vos projets `.rsprite` et vos exports ne sont jamais touchés.

## 4. Premiers pas

```sh
sprite-editor                    # ouvre l'éditeur
sprite-editor mon-projet.rsprite # ouvre un projet
sprite-cli profiles              # machines et modes disponibles, avec leur statut
sprite-cli exporters             # formats d'export (statut de vérification de chacun)
sprite-cli new --help            # créer un projet en ligne de commande
sprite-cli export mon-projet.rsprite --format zx-basic --out build/
```

**Langue** : l'éditeur démarre en anglais ; choisissez français, allemand ou
espagnol dans *File > Preferences* (le choix est enregistré dans
`~/.config/sprite-editor/config.toml`). `sprite-cli` suit ce choix, ou
l'option `--lang fr` / la variable `SPRITE_EDITOR_LANG=fr`.

Le manuel utilisateur (`share/doc/manuel-utilisateur.pdf`, installé dans
`~/.local/share/doc/sprite-editor/`) décrit l'interface, les contraintes de
chaque machine, les exports et contient des tutoriels complets.

## 5. Compiler depuis les sources

À faire si les binaires ne démarrent pas (glibc trop ancienne) ou pour une
autre architecture. Il faut **Rust 1.88 ou plus récent** et un éditeur de
liens C ; aucune bibliothèque de développement n'est nécessaire (les
bibliothèques graphiques sont chargées à l'exécution).

```sh
# Rust par rustup (sans droits administrateur) :
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# éditeur de liens C : build-essential (Debian/Ubuntu), gcc (Fedora),
# base-devel (Arch)

tar xzf sprite-editor-*-src.tar.gz
cd sprite-editor-*-src
cargo build --release -p sprite-app -p sprite-cli
# binaires : target/release/sprite-editor et target/release/sprite-cli
```

Le paragraphe 2 (paquets d'exécution) s'applique de la même façon. Les
manuels PDF sont fournis déjà compilés ; les recompiler demande TeX Live
(`scripts/build-manuals.sh`, paquets listés en tête du script).

## 6. Facultatif : émulateurs, assembleurs, compilateurs

Rien de ce qui suit n'est nécessaire pour **éditer** ni pour **exporter**.
Pendant le développement, des émulateurs ont servi à vérifier que chaque
export fonctionne réellement sur la machine visée (outil `sprite-verify`,
réservé aux développeurs) ; pour vous, c'est à vous de choisir votre
émulateur préféré, ou une vraie machine d'époque, pour lancer les programmes
exportés.

**Assembleurs**, seulement pour réassembler les sources `.asm` des exports
`*-asm` (les exports fournissent déjà les données et, souvent, un binaire
d'exemple prêt à charger) :

| Assembleur | Exports |
|---|---|
| sjasmplus | Z80 (Spectrum, CPC, SAM Coupé, MSX, Enterprise, Next) ; Intel 8080 (DAI, option `--i8080`) |
| vasm (`vasm6502_oldstyle`, `vasm6809_oldstyle`, `vasmm68k_mot`, `vasmarm_std`, `vasmx86_std`) | 6502 (Oric, Apple //e), 6809 (Thomson), 68000/68008 (Atari, Amiga, QL), ARM2 (Archimedes), x86 (PC VGA) |
| ca65/ld65 (cc65) | 65816 (Apple IIGS) |

**Compilateurs**, seulement pour utiliser les exports en code source :
`code-c` (un compilateur C), `code-rust` (Rust), `code-python` (Python 3).

**Émulateurs** (à titre indicatif, ceux qui ont servi aux vérifications) :
ZX Spectrum : Fuse, ZXSEC ; Amstrad CPC : cpcec ; Commodore 64 : VICE ;
MSX : openMSX, msxec ; SAM Coupé : SimCoupe ; Oric : Oricutron ; Thomson :
dcmoto ; Sinclair QL : sQLux ; Atari ST/STE/Falcon : Hatari ; Amiga :
FS-UAE ; ZX Spectrum Next : CSpect ; PC VGA : DOSBox ; Apple //e et IIGS,
Archimedes, Enterprise, DAI : MAME. Les ROM des machines ne sont pas
fournies : utilisez celles que vous possédez légalement.

## 7. Dépannage

- **« version `GLIBC_2.xx' not found »** : glibc trop ancienne ;
  compilez depuis les sources (§ 5).
- **La fenêtre ne s'ouvre pas** (erreur OpenGL, EGL ou « no display ») :
  installez les paquets du § 2 ; sur une machine virtuelle, activez
  l'accélération 3D ou installez Mesa (rendu logiciel `llvmpipe`).
- **Les boîtes « Ouvrir » / « Enregistrer » ne s'affichent pas** :
  installez `xdg-desktop-portal` et un portail adapté au bureau
  (`-gtk`, `-kde` ou `-gnome`), puis fermez et rouvrez la session.
- **L'éditeur n'apparaît pas dans le menu** : fermez et rouvrez la session,
  ou lancez `update-desktop-database ~/.local/share/applications`.

Licence : MIT ou Apache-2.0, au choix (voir `Cargo.toml` du projet).
