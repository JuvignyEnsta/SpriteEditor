//! Vérification C64 : `c64-raw` (sprites haute résolution et multicolore)
//! dans VICE.
//!
//! Le programme `.prg` contient une ligne BASIC `10 SYS2061`, un chargeur
//! 6502 (assemblé à la main ci-dessous, octets commentés) et le bloc de 64
//! octets exporté, placé en `$2000` (pointeur de sprite 128). VICE est lancé
//! en mode rapide avec `-limitcycles` et `-exitscreenshot` : il écrit une
//! capture à la sortie, sans interaction.

use crate::{Outcome, has, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::c64::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::process::{Command, Stdio};

/// Position du sprite (registres $D000/$D001).
const SPRITE_X: u8 = 160;
const SPRITE_Y: u8 = 150;
/// Couleurs : $D025 (index 1), $D027 (index 2, propre), $D026 (index 3).
const MC0: u32 = 2; // rouge
const OWN: u32 = 5; // vert
const MC1: u32 = 7; // jaune

/// Projet de test : sprite multicolore 12×21 utilisant les quatre motifs.
pub fn test_project(multicolor: bool) -> Result<Project, String> {
    let mode_id = if multicolor {
        "hw-multicolor"
    } else {
        "hw-hires"
    };
    let (_, mode) = find_mode("c64", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    pal.entries = if multicolor {
        vec![HwColor(0), HwColor(MC0), HwColor(OWN), HwColor(MC1)]
    } else {
        vec![HwColor(0), HwColor(OWN)]
    };
    let (w, colours) = if multicolor { (12, 4) } else { (24, 2) };
    let mut p = Project::new("verif-c64", "c64", mode_id, pal, Size::new(w, 21), 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in Size::new(w, 21).rect().points() {
        let v = ((pt.x + pt.y * 2) % 5) as u32 % colours;
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    Ok(p)
}

/// Programme `.prg` : BASIC `10 SYS2061`, chargeur 6502, données en $2000.
pub fn build_prg(block: &[u8; 64], multicolor: bool) -> Vec<u8> {
    let mut prg: Vec<u8> = vec![0x01, 0x08]; // adresse de chargement $0801
    // Ligne BASIC : lien $080B, numéro 10, SYS (jeton $9E), "2061", fin.
    prg.extend([
        0x0B, 0x08, 0x0A, 0x00, 0x9E, b'2', b'0', b'6', b'1', 0x00, 0x00, 0x00,
    ]);
    let sta = |addr: u16| [0x8D, addr as u8, (addr >> 8) as u8]; // STA abs
    let lda = |v: u8| [0xA9, v]; // LDA #imm
    let mut code: Vec<u8> = vec![0x78]; // SEI
    code.extend(lda(0x80));
    code.extend(sta(0x07F8)); // pointeur du sprite 0 → $2000
    code.extend(lda(SPRITE_X));
    code.extend(sta(0xD000));
    code.extend(lda(SPRITE_Y));
    code.extend(sta(0xD001));
    code.extend(lda(0x00));
    for reg in [0xD010, 0xD017, 0xD01D, 0xD020, 0xD021] {
        code.extend(sta(reg)); // X bit 8, pas d'agrandissement, bordure et fond noirs
    }
    code.extend(lda(OWN as u8));
    code.extend(sta(0xD027));
    code.extend(lda(MC0 as u8));
    code.extend(sta(0xD025));
    code.extend(lda(MC1 as u8));
    code.extend(sta(0xD026));
    code.extend(lda(u8::from(multicolor)));
    code.extend(sta(0xD01C)); // sprite 0 multicolore ou haute résolution
    code.extend(lda(0x01));
    code.extend(sta(0xD015)); // sprite 0 activé
    let here: u16 = 0x080D + code.len() as u16;
    code.extend([0x4C, here as u8, (here >> 8) as u8]); // JMP sur place
    prg.extend(code);
    // Remplissage jusqu'à $2000 (adresse de chargement $0801 = index 2).
    let target = 2 + (0x2000 - 0x0801);
    prg.resize(target, 0);
    prg.extend_from_slice(block);
    prg
}

/// Index de la couleur VICE la plus proche, parmi les couleurs utilisées.
fn classify(c: Rgba8, candidates: &[u32]) -> u32 {
    // VICE est lancé avec la palette externe « Pepto », identique à celle du
    // profil : la couleur la plus proche est exacte.
    candidates
        .iter()
        .copied()
        .min_by_key(|&code| PALETTE[code as usize].rgb.distance2(c))
        .unwrap_or(0)
}

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    if !has("x64sc") {
        return Err("outil manquant : x64sc (VICE)".into());
    }
    let dir = work_dir("c64")?;
    let multi = run_mode(&dir, true)?;
    let hires = run_mode(&dir, false)?;
    let mut details = vec!["— multicolore 12×21 —".to_owned()];
    details.extend(multi.details);
    details.push("— haute résolution 24×21 —".into());
    details.extend(hires.details);
    Ok(Outcome {
        name: "c64",
        ok: multi.ok && hires.ok,
        details,
    })
}

fn run_mode(dir: &std::path::Path, multicolor: bool) -> Result<Outcome, String> {
    let (lw, pw): (u32, u32) = if multicolor { (12, 2) } else { (24, 1) };
    let project = test_project(multicolor)?;
    let (_, mode) = find_mode(
        "c64",
        if multicolor {
            "hw-multicolor"
        } else {
            "hw-hires"
        },
    )
    .ok_or("profil absent")?;
    let files =
        run_export(&project, "c64-raw", &ExportScope::Project).map_err(|e| e.to_string())?;
    let spr = files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?;
    let block: [u8; 64] = spr
        .bytes
        .get(..64)
        .and_then(|b| b.try_into().ok())
        .ok_or("bloc incomplet")?;
    let prg = dir.join(if multicolor {
        "verif-multicolore.prg"
    } else {
        "verif-hires.prg"
    });
    std::fs::write(&prg, build_prg(&block, multicolor)).map_err(|e| e.to_string())?;
    let cap = dir.join(if multicolor {
        "capture-vice-multicolore.png"
    } else {
        "capture-vice-hires.png"
    });
    let status = crate::capture::on_display("x64sc")?
        .args([
            "-default",
            "-warp",
            "-sounddev",
            "dummy",
            "-autostartprgmode",
            "1",
            // Palette externe « Pepto » (identique au profil) sans filtre CRT :
            // la capture contient alors exactement les couleurs du profil.
            "-VICIIextpal",
            "-VICIIpalette",
            "pepto-pal.vpl",
            "-VICIIfilter",
            "0",
            "-limitcycles",
            "8000000",
            "-exitscreenshot",
        ])
        .arg(&cap)
        .arg("-autostart")
        .arg(&prg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    // VICE quitte avec un code non nul quand -limitcycles est atteint : on
    // juge sur la présence de la capture.
    let _ = status;
    let img = decode_png(&std::fs::read(&cap).map_err(|e| format!("capture absente : {e}"))?)
        .map_err(|e| e.to_string())?;
    // Repérage : boîte englobante des pixels proches des couleurs du sprite.
    let colours = [MC0, OWN, MC1];
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            let Some(c) = img.get(x, y) else { continue };
            let k = classify(c, &[0, 14, MC0, OWN, MC1]);
            if c != Rgba8::BLACK && colours.contains(&k) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((a, b, cc, d)) => (a.min(x), b.min(y), cc.max(x), d.max(y)),
                });
            }
        }
    }
    let (x0, y0, x1, y1) = bbox.ok_or("sprite introuvable dans la capture")?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    // Le sprite peut commencer par des pixels transparents : on recale sur
    // le premier pixel opaque attendu.
    let first_opaque_col = (0..lw as i32)
        .find(|&x| {
            (0..21).any(|y| frame.is_opaque(sprite_core::Point::new(x, y), mode.transparency))
        })
        .unwrap_or(0) as u32;
    let first_opaque_row = (0..21)
        .find(|&y| {
            (0..lw as i32)
                .any(|x| frame.is_opaque(sprite_core::Point::new(x, y), mode.transparency))
        })
        .unwrap_or(0) as u32;
    let ox = x0.saturating_sub(first_opaque_col * pw);
    let oy = y0.saturating_sub(first_opaque_row);
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..21u32 {
        for x in 0..lw {
            let p = sprite_core::Point::new(x as i32, y as i32);
            let want = if frame.is_opaque(p, mode.transparency) {
                ctx.codes[frame.pixels.get(p).unwrap_or(0) as usize].0
            } else {
                0 // fond noir
            };
            for dx in 0..pw {
                let got = img
                    .get(ox + x * pw + dx, oy + y)
                    .map(|c| classify(c, &[0, MC0, OWN, MC1]));
                if got != Some(want) {
                    mismatches += 1;
                    first.get_or_insert((x, y, want, got));
                }
            }
        }
    }
    let vice_version = Command::new("x64sc")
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
    let mut details = vec![
        format!("émulateur : {vice_version}"),
        if multicolor {
            format!(
                "sprite multicolore 12×21 en ({SPRITE_X}, {SPRITE_Y}), couleurs $D025={MC0} $D027={OWN} $D026={MC1}"
            )
        } else {
            format!(
                "sprite haute résolution 24×21 en ({SPRITE_X}, {SPRITE_Y}), couleur $D027={OWN}"
            )
        },
        format!(
            "capture {}×{}, sprite repéré en ({x0}, {y0})–({x1}, {y1})",
            img.size.width, img.size.height
        ),
        format!("comparaison pixel par pixel : {mismatches} écart(s)"),
        format!("fichiers : {}", dir.display()),
    ];
    if let Some(f) = first {
        details.push(format!("premier écart : {f:?}"));
    }
    Ok(Outcome {
        name: "c64",
        ok: mismatches == 0 && (x1 - x0 + 1) <= 24 && (y1 - y0 + 1) <= 21,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prg_layout() {
        let prg = build_prg(&[0xAA; 64], true);
        assert_eq!(&prg[0..2], &[0x01, 0x08]);
        assert_eq!(prg[2 + 2], 0x0A); // numéro de ligne 10
        assert_eq!(prg[2 + 0x080D - 0x0801], 0x78); // SEI à 2061
        assert_eq!(prg.len(), 2 + (0x2000 - 0x0801) + 64);
        assert_eq!(prg[prg.len() - 1], 0xAA);
    }

    #[test]
    fn test_project_is_compliant() {
        for m in [true, false] {
            let p = test_project(m).unwrap();
            assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        }
        let p = test_project(true).unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
    }
}
