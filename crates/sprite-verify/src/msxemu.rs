//! Exécution d'une cartouche MSX dans **msxec** ou **openMSX** et lecture
//! de l'écran 256×192 capturé.
//!
//! - msxec : fenêtre X11 capturée (zoom 100 %), écran agrandi ×2 à partir
//!   de (64, 48) ;
//! - openMSX : script Tcl (`after time … { screenshot -raw … ; exit }`),
//!   capture **brute** 320×240 sans post-traitement, écran 256×192 à
//!   partir de (32, 24) (bordures de 32 et 24 pixels, machines C-BIOS
//!   NTSC). openMSX est lancé avec un `HOME` jetable et
//!   `save_settings_on_exit off` : la configuration de l'utilisateur n'est
//!   pas touchée.

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use sprite_core::Rgba8;
use sprite_formats::png_io::decode_png;
use sprite_render::Image;
use std::path::Path;
use std::process::{Command, Stdio};

/// Émulateur MSX.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsxEmu {
    /// msxec (`~/Logiciels/cpcec/msxec`).
    Msxec,
    /// openMSX (machines C-BIOS fournies avec openMSX).
    OpenMsx,
}

impl MsxEmu {
    /// Nom affiché.
    pub fn name(self) -> &'static str {
        match self {
            Self::Msxec => "msxec",
            Self::OpenMsx => "openMSX",
        }
    }

    /// Émulateurs disponibles.
    pub fn available() -> Vec<Self> {
        let mut v = Vec::new();
        if find_cpcec("msxec").is_some() {
            v.push(Self::Msxec);
        }
        if crate::has("openmsx") {
            v.push(Self::OpenMsx);
        }
        v
    }
}

/// Écran capturé.
pub struct Shot {
    img: Image,
    origin: (u32, u32),
    scale: u32,
    /// Émulateur qui a produit la capture.
    pub emu: MsxEmu,
    /// Description de l'exécution (émulateur, machine).
    pub label: String,
}

impl Shot {
    /// Couleur du pixel MSX `(x, y)` (0 ≤ x < 256, 0 ≤ y < 192).
    pub fn get(&self, x: u32, y: u32) -> Option<Rgba8> {
        let s = self.scale;
        self.img
            .get(self.origin.0 + x * s + s / 2, self.origin.1 + y * s)
    }
}

/// Exécute la cartouche `rom` (dans `dir`) et capture l'écran ; `msx2`
/// choisit la machine (msxec `-m1`/`-m0`, C-BIOS MSX2/MSX1).
///
/// # Erreurs
/// Émulateur introuvable, échec du lancement ou de la capture.
pub fn capture(emu: MsxEmu, dir: &Path, rom: &str, msx2: bool) -> Result<Shot, String> {
    let tag = format!(
        "{}-{}",
        emu.name().to_lowercase(),
        if msx2 { "msx2" } else { "msx1" }
    );
    let cap = dir.join(format!("capture-{tag}.png"));
    match emu {
        MsxEmu::Msxec => {
            let msxec = find_cpcec("msxec").ok_or("msxec introuvable")?;
            let mut cmd = Command::new(&msxec);
            cmd.args([if msx2 { "-m1" } else { "-m0" }, "-O", "-S", "-+"])
                .arg(dir.join(rom));
            if let Some(parent) = msxec.parent() {
                cmd.current_dir(parent);
            }
            run_and_capture(&mut cmd, "msxec", if msx2 { 7 } else { 6 }, &cap)?;
            let img = decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            Ok(Shot {
                img,
                origin: (64, 48),
                scale: 2,
                emu,
                label: format!(
                    "msxec {} ({})",
                    if msx2 { "-m1" } else { "-m0" },
                    msxec.display()
                ),
            })
        }
        MsxEmu::OpenMsx => {
            let machine = if msx2 { "C-BIOS_MSX2" } else { "C-BIOS_MSX1" };
            capture_openmsx(dir, rom, machine, &tag, 6, None)
        }
    }
}

/// Exécute la cartouche `rom` dans openMSX sur la machine `machine`
/// (capture au bout de `secs` secondes, ROM système éventuelles comme pour
/// [`openmsx_raw_with`]) et renvoie l'écran 256×192 (machines NTSC,
/// écran en (32, 24) de la capture brute).
///
/// # Erreurs
/// Échec du lancement ou de la capture.
pub fn capture_openmsx(
    dir: &Path,
    rom: &str,
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
) -> Result<Shot, String> {
    let img = openmsx_raw_with(dir, rom, machine, tag, secs, systemroms)?;
    Ok(Shot {
        img,
        origin: (32, 24),
        scale: 1,
        emu: MsxEmu::OpenMsx,
        label: format!("{}, machine {machine}", openmsx_version()),
    })
}

/// Exécute `rom` dans openMSX (machine `machine`, `HOME` jetable,
/// configuration non sauvegardée) et renvoie la capture **brute** 320×240,
/// prise au bout de `secs` secondes. Si `systemroms` est fourni, ce
/// répertoire de ROM système est rendu visible dans le `HOME` jetable (lien `~/.openMSX/share/systemroms`) : les
/// machines commerciales (turbo R…) en ont besoin, pas C-BIOS.
///
/// # Erreurs
/// Échec du lancement, capture absente ou de taille inattendue.
pub fn openmsx_raw_with(
    dir: &Path,
    rom: &str,
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
) -> Result<Image, String> {
    openmsx_capture(
        dir,
        ("-cart", &dir.join(rom)),
        machine,
        tag,
        secs,
        systemroms,
        false,
    )
}

/// Comme [`openmsx_raw_with`], avec une **disquette** (`-diska`, image
/// `.dsk` ou répertoire) au lieu d'une cartouche : le Disk BASIC lance
/// `AUTOEXEC.BAS` au démarrage.
///
/// # Erreurs
/// Échec du lancement, capture absente ou de taille inattendue.
pub fn openmsx_raw_disk(
    dir: &Path,
    disk: &Path,
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
) -> Result<Image, String> {
    openmsx_capture(dir, ("-diska", disk), machine, tag, secs, systemroms, false)
}

/// Comme [`openmsx_raw_with`] (ROM système éventuelles), mais capture brute
/// **double** (`screenshot -raw -doublesize`, 640×480) : une colonne de la
/// capture par pixel des modes de 512 colonnes (SCREEN 6 et 7), deux par
/// pixel des modes de 256 ; chaque ligne occupe deux lignes.
///
/// # Erreurs
/// Échec du lancement, capture absente ou de taille inattendue.
pub fn openmsx_raw_double(
    dir: &Path,
    rom: &str,
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
) -> Result<Image, String> {
    openmsx_capture(
        dir,
        ("-cart", &dir.join(rom)),
        machine,
        tag,
        secs,
        systemroms,
        true,
    )
}

fn openmsx_capture(
    dir: &Path,
    media: (&str, &Path),
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
    doublesize: bool,
) -> Result<Image, String> {
    let cap = dir.join(format!("capture-{tag}.png"));
    let home = dir.join(format!("home-{tag}"));
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    if let Some(roms) = systemroms {
        let share = home.join(".openMSX/share");
        std::fs::create_dir_all(&share).map_err(|e| e.to_string())?;
        let link = share.join("systemroms");
        if std::fs::symlink_metadata(&link).is_err() {
            std::os::unix::fs::symlink(roms, &link).map_err(|e| e.to_string())?;
        }
    }
    let cap_abs = std::path::absolute(&cap).map_err(|e| e.to_string())?;
    let info_abs =
        std::path::absolute(dir.join(format!("info-{tag}.txt"))).map_err(|e| e.to_string())?;
    let script = dir.join(format!("{tag}.tcl"));
    // Relevé du processeur actif (Z80 ou R800) et du réglage des accès
    // trop rapides à la VRAM au moment de la capture (`info-<tag>.txt`).
    std::fs::write(
        &script,
        format!(
            "set save_settings_on_exit off\nafter time {secs} {{ catch {{ set f [open {{{}}} w] ; puts $f \"cpu [get_active_cpu]\" ; puts $f \"too_fast_vram_access [set too_fast_vram_access]\" ; close $f }} ; screenshot -raw{} {{{}}} ; exit }}\n",
            info_abs.display(),
            if doublesize { " -doublesize" } else { "" },
            cap_abs.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .arg((secs + 34).to_string())
        .args(["openmsx", "-machine", machine, media.0])
        .arg(media.1)
        .arg("-script")
        .arg(&script)
        .env("HOME", &home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("openMSX s'est terminé en erreur ({status})"));
    }
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| format!("capture openMSX absente : {e}"))?)
            .map_err(|e| e.to_string())?;
    let want = if doublesize { (640, 480) } else { (320, 240) };
    if (img.size.width, img.size.height) != want {
        return Err(format!(
            "capture openMSX de {}×{} au lieu de {}×{}",
            img.size.width, img.size.height, want.0, want.1
        ));
    }
    Ok(img)
}

/// Lance la disquette `disk` dans openMSX (machine `machine`, ROM système
/// éventuelles comme pour [`openmsx_raw_with`]) et renvoie, au bout de
/// `secs` secondes émulées (`throttle off` : sans attendre le temps réel),
/// les 128 Kio du débogable `VRAM` d'openMSX. Ce débogable suit l'ordre
/// des **adresses logiques** du VDP, y compris en Graphic 6 et 7 où la
/// mémoire physique entrelace deux bancs (constaté : en SCREEN 8, l'octet
/// écrit par `VPOKE 4612` est à l'offset 4612).
///
/// # Erreurs
/// Échec du lancement ou fichier de VRAM absent.
pub fn openmsx_disk_vram(
    dir: &Path,
    disk: &Path,
    machine: &str,
    tag: &str,
    secs: u32,
    systemroms: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let home = dir.join(format!("home-{tag}"));
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    if let Some(roms) = systemroms {
        let share = home.join(".openMSX/share");
        std::fs::create_dir_all(&share).map_err(|e| e.to_string())?;
        let link = share.join("systemroms");
        if std::fs::symlink_metadata(&link).is_err() {
            std::os::unix::fs::symlink(roms, &link).map_err(|e| e.to_string())?;
        }
    }
    let out =
        std::path::absolute(dir.join(format!("vram-{tag}.bin"))).map_err(|e| e.to_string())?;
    let script = dir.join(format!("{tag}.tcl"));
    std::fs::write(
        &script,
        format!(
            "set save_settings_on_exit off\nset throttle off\nafter time {secs} {{ set f [open {{{}}} w] ; fconfigure $f -translation binary ; puts -nonewline $f [debug read_block VRAM 0 0x20000] ; close $f ; exit }}\n",
            out.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .arg((secs + 60).to_string())
        .args(["openmsx", "-machine", machine, "-diska"])
        .arg(disk)
        .arg("-script")
        .arg(&script)
        .env("HOME", &home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("openMSX s'est terminé en erreur ({status})"));
    }
    std::fs::read(&out).map_err(|e| format!("VRAM openMSX absente : {e}"))
}

/// Première ligne de `openmsx -v`.
pub fn openmsx_version() -> String {
    Command::new("openmsx")
        .arg("-v")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .unwrap_or_default()
}
