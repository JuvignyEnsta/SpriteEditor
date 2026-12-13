//! Vérification Atari 600XL et 800XL (ADR-086) : programmes `.xex` produits
//! par les exports `atari-pmg-asm` et `atari-bitmap-asm` (assemblés par
//! `vasm6502_oldstyle`), exécutés dans **MAME** 0.264 sans fenêtre
//! (pilotes `a800xl` et `a600xl`), capture comparée pixel par pixel à la
//! scène attendue.
//!
//! **ROM** : seuls trois fichiers de l'utilisateur sont lus, dans
//! `ATARI8_ROMS` ou `~/Emulations/Retrobios/retrobios/bios/Atari/400-800` :
//! `ROM_BASIC_B` (BASIC révision B, CRC `f0202fb3`, `co60302a.rom` pour
//! MAME), `ATARIXL.ROM` (OS du 800XL, révision 2, `1f9cd270`,
//! `co61598b.rom`) et `ROM_OS_BB00R1` (OS du 600XL, révision 1, `643bcc98`,
//! `co62024.rom`). Leur CRC est contrôlé, puis un répertoire temporaire de
//! **liens symboliques** aux noms de MAME est créé sous
//! `target/verify/atari8/roms` (passé en `-rompath`) et supprimé à la fin
//! (aucune copie).
//!
//! **Chargement** : MAME 0.264 n'a pas de chargement rapide de `.xex` pour
//! ces pilotes (`-listmedia` : disquettes et cartouches seulement) ; le
//! script Lua joue le rôle du chargeur (voir [`XEX_LUA`]) : les segments
//! sont écrits en mémoire, puis le programme part de `RUNAD`.
//!
//! **Comparaison** : la capture (335×239) couvre les horloges couleur 44 à
//! 211 (2 pixels par horloge) et les lignes de balayage 15 à 253 ; les
//! lignes 15 à 246 sont comparées (MAME laisse noire la ligne 247, que le
//! matériel affiche ; au-delà, retour de trame). Scène
//! attendue : écran bitmap (modèle `native::atari8::Screen`, qui reproduit
//! la routine `atari_draw` et concorde avec la peinture directe de l'image
//! éditée), bordure `COLBK`, joueurs par ordre de priorité (0 devant 1,
//! devant 2, devant 3, devant le cinquième joueur, devant le champ de jeu :
//! `PRIOR` = 1). Paire multicolore : MAME affiche sa couleur `EOR` (stylo
//! `$FF`) dans la zone commune au lieu du OU des deux registres
//! (désaccord documenté) ; la scène reprend la couleur de MAME, la couleur
//! réelle (OU) n'est validée que par les tests. ANTIC F : MAME prend le
//! fond et la teinte dans `COLBK` au lieu de `COLPF2` ; l'exemple écrit la
//! même valeur dans les deux registres.
//!
//! Mode sonde (mise au point) : `ATARI8_PROBE` = `.xex` lancé tel quel,
//! `ATARI8_DRIVER` (défaut `a800xl`), `ATARI8_LUA` = autre script,
//! `ATARI8_BOOT` = secondes avant l'injection.

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::{AtariContent, AtariExample, AtariPmPlacement, atari_example_xex};
use sprite_formats::export::{
    ATARI_PATTERN2, ATARI_PATTERN4, ATARI_PLAYFIELD, ExportOptions, ExportScope, OutputFile,
    atari_bitmap_colours, atari_example_positions, atari_pm_placements, run_export_with,
};
use sprite_formats::native::atari8::{
    Bitmap, Memory, PmObject, Screen, decode_player, encode_bitmap, encode_pair, encode_player,
    xex_segments,
};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::atari8::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264) : à `ATARI8_BOOT` secondes de temps
/// émulé (6 par défaut : l'OS a fini sa tentative de démarrage sur disque)
/// et hors section critique (`CRITIC`, `$42`, à 0), les segments du `.xex`
/// (`ATARI8_XEX`) sont écrits en mémoire et relus, puis le processeur part
/// de `RUNAD` (indicateurs I et D effacés, comme après le `JSR` d'un
/// chargeur : la notification d'image tombe pendant l'interruption de
/// balayage vertical). Dès que le processeur tourne 30 images sur la
/// boucle finale du programme d'exemple (`LDA #0`, `STA $4D`, `JMP`, repérée
/// dans les segments) ou sur un `JMP *`, capture et sortie.
pub(crate) const XEX_LUA: &str = r#"-- sprite-verify : fichier .xex injecté.
local f = assert(io.open(os.getenv("ATARI8_XEX"), "rb")); local x = f:read("*a"); f:close()
S = S or { step = 0, n = 0, boot = tonumber(os.getenv("ATARI8_BOOT") or "6"), hang = -1 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local function w16(i) return x:byte(i) + 256 * x:byte(i + 1) end
local function load()
  local i, run, segs, bad = 1, nil, 0, 0
  while i <= #x do
    if w16(i) == 0xFFFF then i = i + 2 end
    local a, e = w16(i), w16(i + 2); i = i + 4
    for k = 0, e - a do mem:write_u8(a + k, x:byte(i + k)) end
    for k = 0, e - a do
      if mem:read_u8(a + k) ~= x:byte(i + k) then bad = bad + 1 end
      -- Boucle finale : A9 00 85 4D 4C lo hi, le JMP visant le LDA.
      local h = a + k
      if k + 6 <= e - a and x:byte(i + k) == 0xA9 and x:byte(i + k + 1) == 0 and x:byte(i + k + 2) == 0x85
        and x:byte(i + k + 3) == 0x4D and x:byte(i + k + 4) == 0x4C and w16(i + k + 5) == h then S.hang = h end
    end
    if a <= 0x02E0 and e >= 0x02E1 then run = mem:read_u8(0x02E0) + 256 * mem:read_u8(0x02E1) end
    i = i + e - a + 1; segs = segs + 1
  end
  return run, segs, bad
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= S.boot and mem:read_u8(0x42) == 0 then
    local run, segs, bad = load()
    print(string.format("segments : %d, RUNAD = %04X, octets mal relus : %d, boucle finale = %04X", segs, run or 0, bad, S.hang & 0xFFFF))
    cpu.state["P"].value = cpu.state["P"].value & 0xF3
    cpu.state["PC"].value = run
    S.step = 1
  elseif S.step == 1 then
    local pc = cpu.state["PC"].value
    local jmp_self = mem:read_u8(pc) == 0x4C and mem:read_u8(pc + 1) == (pc & 0xFF) and mem:read_u8(pc + 2) == (pc >> 8)
    if jmp_self or (S.hang >= 0 and pc >= S.hang and pc <= S.hang + 6) then
      S.n = S.n + 1
    else
      S.n = 0
    end
    if S.n >= 30 or t > S.boot + 120 then
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 30)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"#;

/// Fichiers de ROM de l'utilisateur (nom sur disque, nom attendu par MAME,
/// CRC32, pilotes) : BASIC révision B, OS du 800XL (révision 2), OS du
/// 600XL (révision 1). Seuls ces trois fichiers sont lus.
pub(crate) const ROMS: [(&str, &str, u32, &[&str]); 3] = [
    (
        "ROM_BASIC_B",
        "co60302a.rom",
        0xF020_2FB3,
        &["a800xl", "a600xl"],
    ),
    ("ATARIXL.ROM", "co61598b.rom", 0x1F9C_D270, &["a800xl"]),
    ("ROM_OS_BB00R1", "co62024.rom", 0x643B_CC98, &["a600xl"]),
];

/// Répertoire des ROM de l'utilisateur.
pub(crate) fn rom_source() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("ATARI8_ROMS") {
        return Ok(PathBuf::from(p));
    }
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    Ok(home.join("Emulations/Retrobios/retrobios/bios/Atari/400-800"))
}

/// Répertoire temporaire de liens symboliques aux noms de MAME, supprimé à
/// la fin de l'exécution (`Drop`).
pub(crate) struct RomLinks {
    dir: PathBuf,
}

impl RomLinks {
    /// Crée `base/roms/<pilote>/<nom MAME>` → fichier de l'utilisateur, après
    /// contrôle du CRC32.
    pub(crate) fn create(base: &Path) -> Result<Self, String> {
        let src = rom_source()?;
        let dir = base.join("roms");
        let links = Self { dir: dir.clone() };
        for (file, mame, crc, drivers) in ROMS {
            let path = std::path::absolute(src.join(file)).map_err(|e| e.to_string())?;
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let got = sprite_formats::native::rp6502::crc32(&bytes);
            if got != crc {
                return Err(format!(
                    "{} : CRC {got:08X} au lieu de {crc:08X}",
                    path.display()
                ));
            }
            for d in drivers {
                let sub = dir.join(d);
                std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
                std::os::unix::fs::symlink(&path, sub.join(mame)).map_err(|e| e.to_string())?;
            }
        }
        Ok(links)
    }

    /// Chemin à passer à `-rompath`.
    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for RomLinks {
    fn drop(&mut self) {
        // Liens seulement (aucune ROM copiée) : un échec laisse des liens
        // morts sous target/, sans conséquence.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Lance MAME (`driver`) sans fenêtre avec le `.xex` `xex` injecté ; sortie
/// standard dans `run/sortie.txt`.
pub(crate) fn launch(
    run: &Path,
    roms: &Path,
    driver: &str,
    lua: &str,
    xex: &Path,
) -> Result<std::process::ExitStatus, String> {
    let xex = std::path::absolute(xex).map_err(|e| e.to_string())?;
    launch_env(run, roms, driver, lua, &[("ATARI8_XEX", xex.as_path())])
}

/// Lance MAME (`driver`) sans fenêtre avec le script `lua` et les variables
/// d'environnement `env` (chemins lus par le script) ; sortie standard dans
/// `run/sortie.txt`.
pub(crate) fn launch_env(
    run: &Path,
    roms: &Path,
    driver: &str,
    lua: &str,
    env: &[(&str, &Path)],
) -> Result<std::process::ExitStatus, String> {
    let _ = std::fs::remove_dir_all(run); // exécution précédente : à refaire
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let script = run.join("run.lua");
    std::fs::write(&script, lua).map_err(|e| e.to_string())?;
    let out = std::fs::File::create(run.join("sortie.txt")).map_err(|e| e.to_string())?;
    let err = std::fs::File::create(run.join("erreurs.txt")).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("timeout");
    for (name, path) in env {
        cmd.env(name, std::path::absolute(path).map_err(|e| e.to_string())?);
    }
    crate::headless(&mut cmd)
        .args([
            "-k",
            "5",
            "300",
            "mame",
            driver,
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(run.join("cfg"))
        .arg("-nvram_directory")
        .arg(run.join("nvram"))
        .arg("-snapshot_directory")
        .arg(run.join("snap"))
        .arg("-homepath")
        .arg(run.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
        ])
        .arg("-autoboot_script")
        .arg(&script)
        .args(["-autoboot_delay", "0"])
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .status()
        .map_err(|e| e.to_string())
}

/// Largeur et hauteur de la capture de MAME 0.264 (pilotes `a800xl` et
/// `a600xl`).
pub(crate) const CAPTURE: (u32, u32) = (335, 239);

/// Horloge couleur de la colonne 0 de la capture (2 pixels de capture par
/// horloge couleur ; le champ de jeu normal, `HPOS` 48, commence en x = 8).
pub(crate) const CAPTURE_HPOS: u32 = 44;

/// Ligne de balayage de la ligne 0 de la capture (le champ de jeu de 192
/// lignes, lignes 32 à 223, commence en y = 17).
pub(crate) const CAPTURE_SCANLINE: u32 = 15;

/// Couleur de MAME 0.264 pour la zone commune d'une paire multicolore
/// (stylo `EOR` = `$FF`, `gtia.cpp` : `SETCOL_B(EOR, 0xff)`) : MAME n'émule
/// pas le OU des deux registres.
pub(crate) const MAME_EOR_RGB: (u8, u8, u8) = (0xFF, 0xFF, 0x9D);

/// Lignes de balayage comparées : 8 (première ligne lue par ANTIC) à 246.
/// MAME 0.264 laisse noire la ligne 247 (ligne 232 de la capture), pourtant
/// affichée par le matériel (*Altirra Hardware Reference Manual*, 6.2 :
/// lignes 8 à 247) : elle n'est pas comparée.
pub(crate) const FIRST_SCANLINE: u32 = 8;

/// Dernière ligne de balayage comparée (voir [`FIRST_SCANLINE`]).
pub(crate) const LAST_SCANLINE: u32 = 246;

/// Couleur MAME d'un registre (valeur paire = stylo de même numéro).
pub(crate) fn rgb_of(code: u8) -> Option<(u8, u8, u8)> {
    PALETTE
        .iter()
        .find(|p| p.code == u32::from(code & 0xFE))
        .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
}

/// Objet placé, avec ses octets (une frame `atari-player` sans la hauteur).
#[derive(Debug, Clone)]
pub(crate) struct Placed {
    pub(crate) place: AtariPmPlacement,
    pub(crate) rows: Vec<u8>,
}

/// Couleur attendue d'un pixel de la capture : `None` hors des lignes de
/// balayage comparées ([`FIRST_SCANLINE`] à [`LAST_SCANLINE`]).
pub(crate) enum Pixel {
    Code(u8),
    Eor,
}

/// Scène attendue : écran bitmap (registres `colours`), objets.
pub(crate) struct Scene<'a> {
    pub(crate) screen: &'a Screen,
    pub(crate) colours: [u8; 5],
    pub(crate) objects: &'a [Placed],
    pub(crate) double_line: bool,
    pub(crate) multicolor: bool,
}

impl Scene<'_> {
    /// Couleur du champ de jeu ou de la bordure en (horloge couleur, demi
    /// horloge, ligne de balayage).
    fn playfield(&self, hpos: u32, half: u32, scan: u32) -> u8 {
        let b = self.screen.bitmap;
        if !(32..224).contains(&scan) || !(48..208).contains(&hpos) {
            return self.colours[0];
        }
        let row = (scan - 32) / b.scanlines_per_line();
        if b.ppb == 8 {
            let v = self.screen.value(2 * (hpos - 48) + half, row);
            let (bg, lum) = (self.colours[3], self.colours[2]);
            if v == 0 {
                bg
            } else {
                (bg & 0xF0) | (lum & 0x0E)
            }
        } else {
            let v = self.screen.value(hpos - 48, row);
            [
                self.colours[0],
                self.colours[1],
                self.colours[2],
                self.colours[3],
            ][usize::from(v)]
        }
    }

    /// Bit allumé de l'objet `o` en (horloge couleur, ligne de balayage).
    fn lit(&self, o: &Placed, hpos: u32, scan: u32) -> bool {
        let k = if self.double_line { scan / 2 } else { scan };
        let Some(r) = k.checked_sub(u32::from(o.place.y)) else {
            return false;
        };
        let Some(&bits) = o.rows.get(r as usize) else {
            return false;
        };
        let factor = match (o.place.object, o.place.size) {
            (PmObject::Fifth, _) | (_, 0 | 2) => 1,
            (_, 1) => 2,
            _ => 4,
        };
        let Some(dx) = hpos.checked_sub(u32::from(o.place.hpos)) else {
            return false;
        };
        dx < 8 * factor && bits & (0x80 >> (dx / factor)) != 0
    }

    /// Couleur attendue du pixel de capture `(cx, cy)`.
    pub(crate) fn pixel(&self, cx: u32, cy: u32) -> Option<Pixel> {
        let scan = cy + CAPTURE_SCANLINE;
        if !(FIRST_SCANLINE..=LAST_SCANLINE).contains(&scan) {
            return None;
        }
        let hpos = CAPTURE_HPOS + cx / 2;
        let player = |n: u8| {
            self.objects
                .iter()
                .find(|o| o.place.object == PmObject::Player(n) && self.lit(o, hpos, scan))
        };
        for pair in [0u8, 2] {
            let (a, b) = (player(pair), player(pair + 1));
            match (a, b) {
                (Some(_), Some(_)) if self.multicolor => return Some(Pixel::Eor),
                (Some(o), _) | (None, Some(o)) => return Some(Pixel::Code(o.place.colour)),
                (None, None) => {}
            }
        }
        if let Some(o) = self
            .objects
            .iter()
            .find(|o| o.place.object == PmObject::Fifth && self.lit(o, hpos, scan))
        {
            return Some(Pixel::Code(o.place.colour));
        }
        Some(Pixel::Code(self.playfield(hpos, cx % 2, scan)))
    }
}

/// Compare la capture `png` à la scène ; retourne (écarts, premier écart).
pub(crate) fn compare(png: &Path, scene: &Scene<'_>) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != CAPTURE {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {}×{}",
            img.size.width, img.size.height, CAPTURE.0, CAPTURE.1
        ));
    }
    let mut bad = 0;
    let mut first = None;
    for cy in 0..CAPTURE.1 {
        for cx in 0..CAPTURE.0 {
            let Some(want) = scene.pixel(cx, cy) else {
                continue;
            };
            let want_rgb = match want {
                Pixel::Code(c) => rgb_of(c),
                Pixel::Eor => Some(MAME_EOR_RGB),
            };
            let got = img.get(cx, cy).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != want_rgb {
                bad += 1;
                first.get_or_insert_with(|| {
                    format!("({cx}, {cy}) : attendu {want_rgb:?}, capturé {got:?}")
                });
            }
        }
    }
    Ok((bad, first))
}

/// Projet `atari-xl` d'un sprite `size` en `mode_id`, pixels `paint(x, y)`
/// (index, `None` = transparent), palette `palette` (ou celle du mode).
pub(crate) fn project(
    mode_id: &str,
    size: Size,
    palette: Option<&[u32]>,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("atari-xl", mode_id).ok_or("profil atari-xl absent")?;
    let mut pal = default_palette(mode);
    if let Some(codes) = palette {
        pal.entries = codes.iter().map(|&c| HwColor(c)).collect();
    }
    let mut p =
        Project::new("Atari", "atari-xl", mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let ink = paint(pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
        f.paint(pt, ink, mode.transparency);
    }
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

/// Exporte `p` par `exporter` avec `options` dans `dir` et assemble
/// `exemple.s` en `exemple.xex` ; retourne les fichiers exportés.
fn build_export(
    dir: &Path,
    p: &Project,
    exporter: &str,
    options: &[&str],
) -> Result<Vec<OutputFile>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions::parse(options.iter().copied()).map_err(|e| e.to_string())?;
    let files =
        run_export_with(p, exporter, &ExportScope::Project, &opts).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir)?;
    Ok(files)
}

/// Assemble `exemple.s` de `dir` en `exemple.xex` et le relit.
fn assemble(dir: &Path) -> Result<(), String> {
    let vasm =
        crate::oric::find_vasm6502().ok_or("vasm6502_oldstyle introuvable (variable VASM6502)")?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", "exemple.xex", "exemple.s"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let xex = std::fs::read(dir.join("exemple.xex")).map_err(|e| e.to_string())?;
    xex_segments(&xex).map_err(|e| e.to_string())?;
    Ok(())
}

/// Lance `exemple.xex` de `dir` sur `driver` et compare à la scène.
fn run_case(
    dir: &Path,
    roms: &Path,
    driver: &str,
    scene: &Scene<'_>,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(format!("mame-{driver}"));
    let start = std::time::Instant::now();
    let status = launch(&run, roms, driver, XEX_LUA, &dir.join("exemple.xex"))?;
    let out = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let fin = out
        .lines()
        .find(|l| l.starts_with("fin"))
        .unwrap_or("fin : absente")
        .to_owned();
    let load = out
        .lines()
        .find(|l| l.starts_with("segments"))
        .unwrap_or("segments : ?")
        .to_owned();
    let (bad, first) = compare(&run.join(format!("snap/{driver}/0000.png")), scene)
        .map_err(|e| format!("{e} ({status})"))?;
    let ok = bad == 0 && fin.contains("boucle finale = true") && load.contains("mal relus : 0");
    let mut lines = vec![format!(
        "  MAME {driver} : capture {}×{} ↔ modèle (lignes de balayage {CAPTURE_SCANLINE} à {LAST_SCANLINE}) : {bad} pixel(s) différent(s) ({load} ; {fin} ; {:.0} s)",
        CAPTURE.0,
        CAPTURE.1,
        start.elapsed().as_secs_f64()
    )];
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    Ok((ok, lines))
}

/// Écran attendu d'un exemple bitmap : modèle de l'écran (octets exportés
/// appliqués comme par la routine) comparé à la peinture directe.
fn bitmap_screen(p: &Project, bitmap: Bitmap, positions: &[(u16, u8)]) -> Result<Screen, String> {
    let (_, mode) = find_mode("atari-xl", &p.mode).ok_or("profil atari-xl absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let frame = &sprite.animations[0].frames[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes = encode_bitmap(&cc, frame, bitmap).map_err(|e| e.to_string())?;
    let pattern = if bitmap.ppb == 8 {
        ATARI_PATTERN2
    } else {
        ATARI_PATTERN4
    };
    let mut screen = Screen::filled(bitmap, pattern);
    let mut direct = screen.clone();
    let size = frame.size();
    for &(x, y) in positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let drawn = screen.draw(&bytes, x, y).map_err(|e| e.to_string())?;
        let accepted = x + size.width <= bitmap.width && y + size.height <= bitmap.lines;
        if drawn != accepted {
            return Err(format!(
                "position ({x}, {y}) : modèle et règle de la routine diffèrent"
            ));
        }
        if !accepted {
            continue;
        }
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                let v = frame.pixels.get(pt).ok_or("pixel hors du sprite")? as u8;
                let (px, py) = (x + pt.x as u32, y + pt.y as u32);
                let at = (py * 40 + px / bitmap.ppb) as usize;
                let bpp = bitmap.bpp();
                let shift = bpp * (bitmap.ppb - 1 - px % bitmap.ppb);
                let mask = ((1u8 << bpp) - 1) << shift;
                direct.bytes[at] = (direct.bytes[at] & !mask) | (v << shift);
            }
        }
    }
    if direct != screen {
        return Err("modèle de l'écran et peinture directe diffèrent".into());
    }
    Ok(screen)
}

/// Objets d'un exemple de joueurs (placements de l'export, octets encodés).
fn player_objects(p: &Project, double_line: bool) -> Result<Vec<Placed>, String> {
    let (_, mode) = find_mode("atari-xl", &p.mode).ok_or("profil atari-xl absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let frame = &sprite.animations[0].frames[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let multicolor = p.mode == "hw-multicolor";
    let data = if multicolor {
        encode_pair(&cc, frame)
    } else {
        encode_player(&cc, frame)
    }
    .map_err(|e| e.to_string())?;
    let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
    let h = frame.size().height;
    let places = atari_pm_placements(multicolor, double_line, h, data.len(), &codes)
        .map_err(|e| e.to_string())?;
    places
        .into_iter()
        .map(|place| {
            let at = usize::from(place.data_offset);
            let (_, rows) = decode_player(&data[at..]).map_err(|e| e.to_string())?;
            Ok(Placed {
                place,
                rows: rows.to_vec(),
            })
        })
        .collect()
}

/// Sprite 8×24 de joueur : cadre, diagonales et trous.
fn player_case(x: i32, y: i32) -> Option<u32> {
    Some(u32::from(
        y == 0 || y == 23 || x == 0 || x == 7 || (x + y) % 3 == 0,
    ))
}

/// Paire 8×24 : bandes des index 1 à 3 et trous.
fn pair_case(x: i32, y: i32) -> Option<u32> {
    Some(((x / 2 + y / 3) % 4) as u32)
}

/// Sprite 16×16 à 4 couleurs : cadre, bandes, trous.
fn bitmap_case1(x: i32, y: i32) -> Option<u32> {
    if (x - 8).abs() + (y - 8).abs() <= 2 || (x + y) % 7 == 3 {
        None
    } else if x == 0 || y == 0 || x == 15 || y == 15 {
        Some(3)
    } else {
        Some(((x + 2 * y) / 2 % 4) as u32)
    }
}

/// Sprite 13×9 : diagonales, coins transparents ; `colours` index.
fn bitmap_case2(colours: u32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if (x == 0 || x == 12) && (y == 0 || y == 8) || (x * 5 + y * 3) % 11 == 0 {
            None
        } else {
            Some(((x + y) as u32) % colours)
        }
    }
}

/// Positions du cas des bords (écran `b`, sprite 13×9) : quatre coins,
/// bord droit avec décalage, puis deux positions refusées.
fn edge_positions(b: Bitmap) -> Vec<(u16, u8)> {
    let (r, bot) = (b.width - 13, b.lines - 9);
    [
        (0, 0),
        (r, 0),
        (0, bot),
        (r, bot),
        (r - 5, 40),
        (r + 1, 20),
        (60, bot + 1),
    ]
    .iter()
    .map(|&(x, y)| (x as u16, y as u8))
    .collect()
}

/// Un cas de joueurs : étiquette, titre, projet, options, pilotes.
struct PmCase {
    tag: &'static str,
    title: &'static str,
    project: Project,
    options: &'static [&'static str],
    drivers: &'static [&'static str],
}

/// Un cas bitmap : étiquette, titre, projet, options, positions imposées,
/// pilotes.
struct BitmapCase {
    tag: &'static str,
    title: &'static str,
    project: Project,
    options: &'static [&'static str],
    custom: Option<Vec<(u16, u8)>>,
    drivers: &'static [&'static str],
}

const BOTH: &[&str] = &["a800xl", "a600xl"];
const XL: &[&str] = &["a800xl"];

fn pm_cases() -> Result<Vec<PmCase>, String> {
    Ok(vec![
        PmCase {
            tag: "joueurs-16k",
            title: "joueurs 0 à 3 (×1, ×2, ×4, ×1) et cinquième joueur, 8×24, simple ligne, memoire=16",
            project: project(
                "hw-player",
                Size::new(8, 24),
                Some(&[0x00, 0x1A]),
                player_case,
            )?,
            options: &["memoire=16"],
            drivers: BOTH,
        },
        PmCase {
            tag: "joueurs-double",
            title: "joueurs 8×24 en double ligne (48 lignes de balayage), memoire=64",
            project: project(
                "hw-player",
                Size::new(8, 24),
                Some(&[0x00, 0x86]),
                player_case,
            )?,
            options: &["lignes=2"],
            drivers: XL,
        },
        PmCase {
            tag: "paires",
            title: "deux paires multicolores 8×24 (×1, ×2), memoire=16 ; zone commune : couleur EOR de MAME",
            project: project("hw-multicolor", Size::new(8, 24), None, pair_case)?,
            options: &["memoire=16"],
            drivers: BOTH,
        },
    ])
}

fn bitmap_cases() -> Result<Vec<BitmapCase>, String> {
    let gr15 = Bitmap::of_mode("sw-gr15").ok_or("sw-gr15")?;
    Ok(vec![
        BitmapCase {
            tag: "gr15-16k",
            title: "ANTIC E (GRAPHICS 15), 16×16 à 4 couleurs et trous, décalages 0 à 3, memoire=16",
            project: project(
                "sw-gr15",
                Size::new(16, 16),
                Some(&[0x00, 0x46, 0xCA, 0x1E]),
                bitmap_case1,
            )?,
            options: &["memoire=16"],
            custom: None,
            drivers: BOTH,
        },
        BitmapCase {
            tag: "gr15-bords",
            title: "ANTIC E, 13×9 aux bords (les deux dernières positions refusées), memoire=64",
            project: project("sw-gr15", Size::new(13, 9), None, bitmap_case2(4))?,
            options: &[],
            custom: Some(edge_positions(gr15)),
            drivers: XL,
        },
        BitmapCase {
            tag: "gr7",
            title: "ANTIC D (GRAPHICS 7), 13×9, memoire=64",
            project: project(
                "sw-gr7",
                Size::new(13, 9),
                Some(&[0x92, 0x28, 0xCA, 0x0E]),
                bitmap_case2(4),
            )?,
            options: &[],
            custom: None,
            drivers: XL,
        },
        BitmapCase {
            tag: "gr8",
            title: "ANTIC F (GRAPHICS 8), 24×20, décalages 0, 3, 5, 7, memoire=64",
            project: project("sw-gr8", Size::new(24, 20), Some(&[0x94, 0x9E]), |x, y| {
                bitmap_case2(2)(x % 13, y % 9)
            })?,
            options: &[],
            custom: None,
            drivers: XL,
        },
    ])
}

/// Programme d'exemple bitmap aux positions `positions` (cas des bords).
fn build_custom(dir: &Path, p: &Project, positions: &[(u16, u8)]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let (_, mode) = find_mode("atari-xl", &p.mode).ok_or("profil atari-xl absent")?;
    let bitmap = Bitmap::of_mode(&p.mode).ok_or("mode bitmap")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    let bytes =
        encode_bitmap(&cc, &sprite.animations[0].frames[0], bitmap).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bords.a8b"), bytes).map_err(|e| e.to_string())?;
    let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
    let asm = atari_example_xex(&AtariExample {
        memory: Memory::K64,
        bitmap,
        data: "bords.a8b",
        colours: atari_bitmap_colours(bitmap, &codes),
        pattern: if bitmap.ppb == 8 {
            ATARI_PATTERN2
        } else {
            ATARI_PATTERN4
        },
        content: AtariContent::Bitmap { positions },
    });
    std::fs::write(dir.join("exemple.s"), asm).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Mode sonde : `.xex` `ATARI8_PROBE` lancé tel quel (`ATARI8_DRIVER`,
/// défaut `a800xl` ; `ATARI8_LUA` : autre script).
fn probe(roms: &Path, dir: &Path, xex: &str) -> Result<Outcome, String> {
    let driver = std::env::var("ATARI8_DRIVER").unwrap_or_else(|_| "a800xl".into());
    let lua = match std::env::var("ATARI8_LUA") {
        Ok(p) => std::fs::read_to_string(p).map_err(|e| e.to_string())?,
        Err(_) => XEX_LUA.to_owned(),
    };
    let out = dir.join("sonde");
    let status = launch(&out, roms, &driver, &lua, Path::new(xex))?;
    Ok(Outcome {
        name: "atari8",
        ok: true,
        details: vec![format!("sonde : {} ({status})", out.display())],
    })
}

/// Cible `atari8`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let dir = work_dir("atari8")?;
    let links = RomLinks::create(&dir)?;
    let roms = links.path().to_path_buf();
    if let Ok(xex) = std::env::var("ATARI8_PROBE") {
        return probe(&roms, &dir, &xex);
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version} ; ROM de l'utilisateur (CRC contrôlés) par liens symboliques temporaires ; .xex injecté par script Lua"
    )];
    let mut ok = true;
    for c in pm_cases()? {
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        build_export(&d, &c.project, "atari-pmg-asm", c.options)?;
        let double_line = c.options.contains(&"lignes=2");
        let objects = player_objects(&c.project, double_line)?;
        let gr15 = Bitmap::of_mode("sw-gr15").ok_or("sw-gr15")?;
        let screen = Screen::filled(gr15, ATARI_PATTERN4);
        let fifth = objects
            .iter()
            .find(|o| o.place.object == PmObject::Fifth)
            .map_or(0, |o| o.place.colour);
        let scene = Scene {
            screen: &screen,
            colours: [
                ATARI_PLAYFIELD[0],
                ATARI_PLAYFIELD[1],
                ATARI_PLAYFIELD[2],
                ATARI_PLAYFIELD[3],
                fifth,
            ],
            objects: &objects,
            double_line,
            multicolor: c.project.mode == "hw-multicolor",
        };
        let places: Vec<String> = objects
            .iter()
            .map(|o| {
                format!(
                    "{:?} HPOS {} octet {}",
                    o.place.object, o.place.hpos, o.place.y
                )
            })
            .collect();
        details.push(format!("  objets : {}", places.join(", ")));
        for driver in c.drivers {
            let (good, lines) = run_case(&d, &roms, driver, &scene)?;
            ok &= good;
            details.extend(lines);
        }
    }
    for c in bitmap_cases()? {
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        let bitmap = Bitmap::of_mode(&c.project.mode).ok_or("mode bitmap")?;
        let size = c.project.sheets[0].sprites[0].size;
        let positions = match &c.custom {
            Some(pos) => {
                build_custom(&d, &c.project, pos)?;
                pos.clone()
            }
            None => {
                build_export(&d, &c.project, "atari-bitmap-asm", c.options)?;
                atari_example_positions(bitmap, size.width, size.height)
            }
        };
        let screen = bitmap_screen(&c.project, bitmap, &positions)?;
        let (_, mode) = find_mode("atari-xl", &c.project.mode).ok_or("profil")?;
        let cc = ColorContext::for_sprite(mode, &c.project, &c.project.sheets[0].sprites[0]);
        let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
        let scene = Scene {
            screen: &screen,
            colours: atari_bitmap_colours(bitmap, &codes),
            objects: &[],
            double_line: false,
            multicolor: false,
        };
        details.push(format!("  positions {positions:?}"));
        for driver in c.drivers {
            let (good, lines) = run_case(&d, &roms, driver, &scene)?;
            ok &= good;
            details.extend(lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    drop(links);
    Ok(Outcome {
        name: "atari8",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_scenes_are_consistent() {
        let pm = pm_cases().unwrap();
        for c in &pm {
            let objects = player_objects(&c.project, c.options.contains(&"lignes=2")).unwrap();
            assert_eq!(
                objects.len(),
                if c.project.mode == "hw-multicolor" {
                    4
                } else {
                    5
                }
            );
        }
        for c in bitmap_cases().unwrap() {
            let b = Bitmap::of_mode(&c.project.mode).unwrap();
            let s = c.project.sheets[0].sprites[0].size;
            let pos = c
                .custom
                .clone()
                .unwrap_or_else(|| atari_example_positions(b, s.width, s.height));
            bitmap_screen(&c.project, b, &pos).unwrap();
        }
        // Positions refusées : l'écran ne change pas.
        let gr15 = Bitmap::of_mode("sw-gr15").unwrap();
        let p = project("sw-gr15", Size::new(13, 9), None, bitmap_case2(4)).unwrap();
        let edges = edge_positions(gr15);
        assert_eq!(
            bitmap_screen(&p, gr15, &edges[5..]).unwrap(),
            Screen::filled(gr15, ATARI_PATTERN4)
        );
        // Géométrie de la capture : HPOS 48 en x = 8, ligne 32 en y = 17.
        assert_eq!(2 * (48 - CAPTURE_HPOS), 8);
        assert_eq!(32 - CAPTURE_SCANLINE, 17);
        assert_eq!(rgb_of(0x1A), Some((196, 177, 60)));
    }
}
