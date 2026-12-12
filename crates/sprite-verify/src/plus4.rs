//! Vérification Commodore Plus/4 et C16 (TED) : `plus4-bitmap` +
//! `plus4-asm` dans VICE (`xplus4`), modes haute résolution et multicolore,
//! modèles Plus/4 (64 Ko, ROM de fonctions) et C16 (16 Ko).
//!
//! Le programme d'exemple exporté (`exemple.s` + `plus4_draw.s` + données)
//! est assemblé par `vasm6502_oldstyle` en `.prg`, lancé par VICE en mode
//! rapide (`-autostart`, injection), et l'écran est capturé à la sortie
//! (`-limitcycles`, `-exitscreenshot`). VICE reçoit la palette du profil
//! (fichier `.vpl` écrit dans le répertoire de travail, 128 entrées, noir
//! répété pour la teinte 0) sans filtre : chaque pixel de la capture se
//! classe exactement parmi les 121 couleurs.
//!
//! Attendu, indépendant de l'émulateur : le modèle d'écran
//! [`sprite_formats::native::plus4::Screen`] (fond rempli comme le programme,
//! puis frame affichée aux positions du programme) ; tout l'écran 320×200 est
//! comparé, et chaque pixel opaque du sprite doit avoir sa couleur.
//!
//! **ROM** (jamais copiées dans le dépôt) : variable `PLUS4_ROMS` (un
//! répertoire ou une archive `.zip`), sinon `~/.local/share/vice/PLUS4`,
//! sinon les archives `~/Emulations/commodore/*.zip` dont le nom contient
//! « BIOS » et « Plus-4 » (ou « Plus4 »). Les fichiers sont reconnus à leur
//! numéro de pièce : noyau 318004 (PAL) ou 318005 (NTSC), BASIC 318006,
//! ROM de fonctions 317053 (basse) et 317054 (haute) ; noms de VICE
//! `kernal`, `basic`, `3plus1lo`, `3plus1hi` acceptés aussi. Une archive est
//! extraite par `unzip` dans `target/verify/plus4/roms` (ou
//! `target/verify/plus4-basic/roms` pour [`crate::plus4_basic`], qui partage
//! ce mécanisme), supprimé à la fin de chaque exécution, réussie ou non. Le C16 n'emploie que le noyau et le
//! BASIC (`-model c16pal`, 16 Ko).

use crate::{Outcome, has, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, PLUS4_BACKGROUND, PLUS4_PATTERN, run_export};
use sprite_formats::native::plus4::{Plus4Mode, Screen, cells};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::plus4::{PALETTE, model_rgb};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Registres communs du test multicolore : `$FF15` = bleu foncé luminance
/// 3, `$FF16` = jaune luminance 5 (jamais noirs : le noir repère la bordure).
const FF15: u32 = 0x3E;
const FF16: u32 = 0x57;
/// Marqueurs des registres communs dans la description des cellules.
const SH0: u32 = 0x100;
const SH1: u32 = 0x101;

/// Cellules du sprite de test (3 × 2 cellules) : pour chaque cellule, 5
/// valeurs, le pixel `(dx, dy)` prenant la valeur `(3·dx + 2·dy + dx·dy) mod
/// 5` ; `None` = transparent. Haute résolution : deux couleurs, une seule
/// (avec trous), aucune, noir et blanc, deux couleurs opaques, une couleur
/// avec trous.
const HIRES: [[Option<u32>; 5]; 6] = [
    [Some(0x32), Some(0x67), Some(0x67), None, Some(0x32)],
    [Some(0x45), None, Some(0x45), None, Some(0x45)],
    [None; 5],
    [Some(0x00), Some(0x71), Some(0x71), Some(0x00), Some(0x71)],
    [Some(0x5D), Some(0x48), Some(0x5D), Some(0x5D), Some(0x48)],
    [Some(0x34), None, None, Some(0x34), Some(0x34)],
];
/// Multicolore : les deux registres et deux couleurs propres, une couleur
/// propre et `$FF16`, aucune, noir et blanc, `$FF15` seul, deux couleurs
/// propres et `$FF16`.
const MULTI: [[Option<u32>; 5]; 6] = [
    [Some(SH0), Some(SH1), Some(0x32), Some(0x63), None],
    [Some(0x45), Some(SH1), Some(0x45), None, Some(0x45)],
    [None; 5],
    [Some(0x00), Some(0x71), Some(0x71), Some(0x00), Some(0x71)],
    [Some(SH0), None, Some(SH0), Some(SH0), None],
    [Some(0x5B), Some(0x6F), Some(SH1), Some(0x5B), Some(0x6F)],
];

/// Projet de test : sprite de 3 × 2 cellules (24×16 en haute résolution,
/// 12×16 en multicolore).
pub fn test_project(mode: Plus4Mode) -> Result<Project, String> {
    let (mode_id, design) = match mode {
        Plus4Mode::Hires => ("sw-hires", &HIRES),
        Plus4Mode::Multicolor => ("sw-multicolor", &MULTI),
    };
    let (_, profile) = find_mode("plus4", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(profile);
    let skip = if mode == Plus4Mode::Multicolor {
        pal.entries[0] = HwColor(FF15);
        pal.entries[1] = HwColor(FF16);
        2
    } else {
        0
    };
    let index = |code: u32| -> Result<u32, String> {
        match code {
            SH0 => Ok(0),
            SH1 => Ok(1),
            _ => pal.entries[skip..]
                .iter()
                .position(|c| c.0 == code)
                .map(|i| (i + skip) as u32)
                .ok_or_else(|| format!("couleur ${code:02X} absente")),
        }
    };
    let cw = mode.cell_width();
    let size = Size::new(3 * cw, 16);
    let mut inks = Vec::new();
    for pt in size.rect().points() {
        let (dx, dy) = (pt.x as u32 % cw, pt.y as u32 % 8);
        let cell = (pt.y as u32 / 8) * 3 + pt.x as u32 / cw;
        let slot = (3 * dx + 2 * dy + dx * dy) % 5;
        let ink = match design[cell as usize][slot as usize] {
            Some(code) => Ink::Color(index(code)?),
            None => Ink::Erase,
        };
        inks.push((pt, ink));
    }
    let mut p =
        Project::new("verif-plus4", "plus4", mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for (pt, ink) in inks {
        f.paint(pt, ink, Transparency::Mask);
    }
    Ok(p)
}

/// ROM trouvées : noyau, BASIC, fonctions basse et haute (absentes : C16
/// seulement), origine, répertoire temporaire à supprimer.
pub(crate) struct Roms {
    pub(crate) kernal: PathBuf,
    pub(crate) basic: PathBuf,
    pub(crate) function: Option<(PathBuf, PathBuf)>,
    pub(crate) origin: String,
    temp: Option<PathBuf>,
}

impl Drop for Roms {
    fn drop(&mut self) {
        if let Some(t) = &self.temp {
            // Copie temporaire des ROM : elle ne doit pas survivre à
            // l'exécution ; une erreur ici est signalée sans interrompre.
            if let Err(e) = std::fs::remove_dir_all(t) {
                eprintln!("plus4 : suppression de {} impossible : {e}", t.display());
            }
        }
    }
}

/// Fichier d'un répertoire dont le nom contient l'une des clés.
fn find_rom(files: &[PathBuf], keys: &[&str]) -> Option<PathBuf> {
    files
        .iter()
        .find(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            keys.iter().any(|k| {
                if k.chars().all(|c| c.is_ascii_digit()) {
                    name.contains(k)
                } else {
                    name == *k || name.starts_with(&format!("{k}."))
                }
            }) && std::fs::metadata(p).is_ok_and(|m| m.len() == 16_384)
        })
        .cloned()
}

/// ROM d'un répertoire, `None` si le noyau ou le BASIC manque.
fn roms_in(dir: &Path, origin: String, temp: Option<PathBuf>) -> Option<Roms> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    files.sort();
    let kernal = find_rom(&files, &["318004", "318005", "kernal"]);
    let basic = find_rom(&files, &["318006", "basic"]);
    let (Some(kernal), Some(basic)) = (kernal, basic) else {
        if let Some(t) = temp {
            // Extraction inutilisable : on la retire aussitôt.
            if let Err(e) = std::fs::remove_dir_all(&t) {
                eprintln!("plus4 : suppression de {} impossible : {e}", t.display());
            }
        }
        return None;
    };
    let function =
        find_rom(&files, &["317053", "3plus1lo"]).zip(find_rom(&files, &["317054", "3plus1hi"]));
    Some(Roms {
        kernal,
        basic,
        function,
        origin,
        temp,
    })
}

/// Extrait une archive dans `target/verify/plus4/roms`.
fn roms_from_zip(zip: &Path, work: &Path) -> Option<Roms> {
    if !has("unzip") {
        return None;
    }
    let temp = work.join("roms");
    std::fs::create_dir_all(&temp).ok()?;
    let ok = Command::new("unzip")
        .args(["-qq", "-o", "-j"])
        .arg(zip)
        .arg("-d")
        .arg(&temp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        // Archive illisible : rien à garder.
        if let Err(e) = std::fs::remove_dir_all(&temp) {
            eprintln!("plus4 : suppression de {} impossible : {e}", temp.display());
        }
        return None;
    }
    roms_in(&temp, zip.display().to_string(), Some(temp.clone()))
}

/// Recherche des ROM (voir le module).
pub(crate) fn find_roms(work: &Path) -> Result<Roms, String> {
    let from = |p: &Path| -> Option<Roms> {
        if p.is_dir() {
            roms_in(p, p.display().to_string(), None)
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            roms_from_zip(p, work)
        } else {
            None
        }
    };
    if let Some(v) = std::env::var_os("PLUS4_ROMS") {
        return from(Path::new(&v)).ok_or_else(|| {
            format!(
                "PLUS4_ROMS = {} : noyau (318004/318005) ou BASIC (318006) introuvable",
                Path::new(&v).display()
            )
        });
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME non défini")?);
    if let Some(r) = from(&home.join(".local/share/vice/PLUS4")) {
        return Ok(r);
    }
    let dir = home.join("Emulations/commodore");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|it| {
            it.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    let n = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    n.to_ascii_lowercase().ends_with(".zip")
                        && n.contains("BIOS")
                        && (n.contains("Plus-4") || n.contains("Plus4"))
                })
                .collect()
        })
        .unwrap_or_default();
    zips.sort();
    zips.iter().find_map(|z| from(z)).ok_or_else(|| {
        "ROM du Plus/4 introuvables : variable PLUS4_ROMS (répertoire ou .zip), \
         ~/.local/share/vice/PLUS4 ou ~/Emulations/commodore/*BIOS*Plus-4*.zip"
            .into()
    })
}

/// Palette VICE (`.vpl`) du profil : 128 entrées `luminance × 16 + teinte`.
pub(crate) fn write_vpl(path: &Path) -> Result<(), String> {
    let mut s = String::from(
        "# Palette TED du profil plus4 de l'éditeur de sprites rétro (modèle calculé)\n",
    );
    for lum in 0..8u8 {
        for hue in 0..16u8 {
            let c = model_rgb(hue, lum);
            s.push_str(&format!("{:02x} {:02x} {:02x}\n", c.r, c.g, c.b));
        }
    }
    std::fs::write(path, s).map_err(|e| e.to_string())
}

/// Code TED le plus proche d'une couleur de la capture.
pub(crate) fn classify(c: Rgba8) -> u32 {
    PALETTE
        .iter()
        .min_by_key(|p| p.rgb.distance2(c))
        .map_or(0, |p| p.code)
}

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    if !has("xplus4") {
        return Err("outil manquant : xplus4 (VICE)".into());
    }
    let vasm =
        crate::oric::find_vasm6502().ok_or("vasm6502_oldstyle introuvable (variable VASM6502)")?;
    let dir = work_dir("plus4")?;
    let roms = find_roms(&dir)?;
    let vpl = dir.join("ted-profil.vpl");
    write_vpl(&vpl)?;
    let vice_version = Command::new("xplus4")
        .arg("-version")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .unwrap_or_default();
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut details = vec![
        format!("émulateur : {vice_version}"),
        format!("ROM : {}", roms.origin),
        format!(
            "  noyau {}, BASIC {}{}",
            name(&roms.kernal),
            name(&roms.basic),
            roms.function
                .as_ref()
                .map_or(String::new(), |(lo, hi)| format!(
                    ", fonctions {} / {}",
                    name(lo),
                    name(hi)
                ))
        ),
    ];
    let mut ok = true;
    let mut cases = vec![
        ("plus4pal", Plus4Mode::Hires),
        ("plus4pal", Plus4Mode::Multicolor),
        ("c16pal", Plus4Mode::Hires),
        ("c16pal", Plus4Mode::Multicolor),
    ];
    if roms.function.is_none() {
        details.push("ROM de fonctions absentes : modèle Plus/4 non vérifié".into());
        cases.retain(|c| c.0 == "c16pal");
    }
    for (model, mode) in cases {
        let r = run_case(&dir, &vasm, &roms, &vpl, model, mode)?;
        ok &= r.ok;
        details.extend(r.details);
    }
    details.push(format!("fichiers : {}", dir.display()));
    drop(roms);
    details.push("copie temporaire des ROM supprimée".into());
    Ok(Outcome {
        name: "plus4",
        ok,
        details,
    })
}

/// Lance `xplus4` (modèle `model` : `plus4pal` ou `c16pal`, ROM de
/// l'utilisateur, palette `vpl`) sur le `.prg` `prg` en démarrage
/// automatique (injection en mémoire puis `RUN`), mode rapide ; VICE
/// s'arrête au bout de `cycles` cycles et écrit sa capture dans `cap`.
///
/// # Erreurs
/// Affichage isolé indisponible, VICE impossible à lancer.
pub(crate) fn launch(
    roms: &Roms,
    vpl: &Path,
    model: &str,
    prg: &Path,
    cap: &Path,
    cycles: u64,
) -> Result<(), String> {
    let mut cmd = crate::capture::on_display("xplus4")?;
    cmd.args([
        "-default",
        "-model",
        model,
        "-warp",
        "-sounddev",
        "dummy",
        "-autostartprgmode",
        "1",
        "-TEDextpal",
        "-TEDpalette",
    ])
    .arg(vpl)
    .args(["-TEDfilter", "0", "-kernal"])
    .arg(&roms.kernal)
    .arg("-basic")
    .arg(&roms.basic);
    if model.starts_with("plus4")
        && let Some((lo, hi)) = &roms.function
    {
        cmd.arg("-functionlo").arg(lo).arg("-functionhi").arg(hi);
    }
    if model.starts_with("c16") {
        cmd.args(["-ramsize", "16"]);
    }
    let status = cmd
        .args(["-limitcycles", &cycles.to_string(), "-exitscreenshot"])
        .arg(cap)
        .arg("-autostart")
        .arg(prg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    // VICE quitte avec un code non nul quand -limitcycles est atteint : on
    // juge sur la capture.
    let _ = status;
    Ok(())
}

fn run_case(
    dir: &Path,
    vasm: &str,
    roms: &Roms,
    vpl: &Path,
    model: &str,
    mode: Plus4Mode,
) -> Result<Outcome, String> {
    let multi = mode == Plus4Mode::Multicolor;
    let tag = format!("{model}-{}", if multi { "multicolore" } else { "hires" });
    let project = test_project(mode)?;
    let files =
        run_export(&project, "plus4-asm", &ExportScope::Project).map_err(|e| e.to_string())?;
    let case = dir.join(&tag);
    std::fs::create_dir_all(&case).map_err(|e| e.to_string())?;
    sprite_formats::export::write_outputs(&case, &files).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with("_exemple.p4s"))
        .ok_or("pas de données d'exemple (frame trop grande ?)")?;
    let out = Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", "exemple.prg", "exemple.s"])
        .current_dir(&case)
        .output()
        .map_err(|e| format!("vasm : {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "assemblage : {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let prg = case.join("exemple.prg");
    let cap = case.join("capture-vice.png");
    launch(roms, vpl, model, &prg, &cap, 12_000_000)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| format!("{tag} : capture absente : {e}"))?)
            .map_err(|e| e.to_string())?;
    // Écran : boîte englobante des pixels non noirs (bordure noire, fond et
    // registres communs jamais noirs).
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| classify(c) != 0) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                });
            }
        }
    }
    let (x0, y0, x1, y1) = bbox.ok_or_else(|| format!("{tag} : écran introuvable"))?;
    // Modèle attendu.
    let (_, profile) = find_mode("plus4", &project.mode).ok_or("profil absent")?;
    let sprite = &project.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(profile, &project, sprite);
    let (cw, ch) = cells(mode, sprite.size);
    let pat = PLUS4_PATTERN[usize::from(multi)];
    let (ff15, ff16) = if multi {
        (FF15 as u8, FF16 as u8)
    } else {
        (0, 0)
    };
    let mut screen = Screen::filled(
        [
            pat[0], pat[1], pat[0], pat[1], pat[0], pat[1], pat[0], pat[1],
        ],
        PLUS4_BACKGROUND.0,
        PLUS4_BACKGROUND.1,
        ff15,
        ff16,
    );
    let positions = sprite_formats::export::plus4_example_positions(cw, ch);
    for &(c, r) in &positions {
        screen
            .draw(&data.bytes, cw, ch, u32::from(c), u32::from(r))
            .map_err(|e| e.to_string())?;
    }
    let pw = 8 / mode.cell_width(); // pixels de capture par pixel logique
    let lw = 320 / pw;
    let mut model_diff = 0;
    let mut first = None;
    for y in 0..200 {
        for x in 0..lw {
            let want = screen.pixel(mode, x, y);
            for dx in 0..pw {
                let got = img.get(x0 + x * pw + dx, y0 + y).map(classify);
                if got != Some(want) {
                    model_diff += 1;
                    first.get_or_insert((x, y, want, got));
                }
            }
        }
    }
    // Pixels opaques du sprite, directement contre la capture.
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let mut sprite_diff = 0;
    let mut opaque = 0;
    for &(c, r) in &positions {
        for pt in sprite.size.rect().points() {
            if !frame.is_opaque(pt, Transparency::Mask) {
                continue;
            }
            opaque += 1;
            let want = frame
                .pixels
                .get(pt)
                .and_then(|v| ctx.codes.get(v as usize))
                .map_or(0, |c| c.0);
            let lx = u32::from(c) * mode.cell_width() + pt.x as u32;
            let ly = u32::from(r) * 8 + pt.y as u32;
            if img.get(x0 + lx * pw, y0 + ly).map(classify) != Some(want) {
                sprite_diff += 1;
            }
        }
    }
    let size_ok = x1 - x0 + 1 == 320 && y1 - y0 + 1 == 200;
    let mut details = vec![
        format!(
            "— {tag} : sprite {}×{} ({cw}×{ch} cellules) en {:?}{} —",
            sprite.size.width,
            sprite.size.height,
            positions,
            if multi {
                format!(", $FF15 = ${FF15:02X}, $FF16 = ${FF16:02X}")
            } else {
                String::new()
            }
        ),
        format!(
            "capture {}×{}, écran repéré en ({x0}, {y0})–({x1}, {y1}){}",
            img.size.width,
            img.size.height,
            if size_ok { "" } else { " : taille inattendue" }
        ),
        format!("écran entier contre le modèle : {model_diff} écart(s)"),
        format!("pixels opaques du sprite ({opaque}) : {sprite_diff} écart(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("premier écart (x, y, attendu, obtenu) : {f:?}"));
    }
    Ok(Outcome {
        name: "plus4",
        ok: size_ok && model_diff == 0 && sprite_diff == 0 && opaque > 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_use_every_kind_of_cell() {
        for mode in [Plus4Mode::Hires, Plus4Mode::Multicolor] {
            let p = test_project(mode).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{mode:?} : {:?}", r.diagnostics);
            let files = run_export(&p, "plus4-asm", &ExportScope::Project).unwrap();
            assert!(files.iter().any(|f| f.name == "exemple.s"));
        }
    }

    #[test]
    fn vpl_has_128_entries_and_black_for_hue_0() {
        let dir = std::env::temp_dir().join(format!("vpl-plus4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.vpl");
        write_vpl(&p).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(lines.len(), 128);
        for lum in 0..8 {
            assert_eq!(lines[lum * 16], "00 00 00");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rom_names_are_recognised_by_part_number() {
        let dir = std::env::temp_dir().join(format!("roms-plus4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in [
            "[BIOS] Commodore Plus-4 - 318004-03 (Europe) (R3).u24",
            "[BIOS] Commodore Plus-4 - 318006-01 (Europe) (R3).u23",
            "3plus1lo",
        ] {
            std::fs::write(dir.join(n), vec![0u8; 16_384]).unwrap();
        }
        let r = roms_in(&dir, "t".into(), None).unwrap();
        assert!(r.kernal.to_string_lossy().contains("318004"));
        assert!(r.basic.to_string_lossy().contains("318006"));
        assert!(r.function.is_none(), "ROM de fonctions haute absente");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
