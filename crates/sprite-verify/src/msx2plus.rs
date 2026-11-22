//! Vérification MSX2+ SCREEN 12 (YJK) : `msx2plus-yjk` dans **openMSX**
//! (machine C-BIOS MSX2+).
//!
//! La cartouche d'exemple (`yjk_example_rom`) remplit l'écran d'un groupe
//! de fond, écrit une **ligne d'étalonnage** (ligne 0 : Y = 0…31, J = K = 0,
//! donc R = V = Y) puis dessine le sprite à plusieurs positions qui se
//! chevauchent. Capture brute 320×240 : l'écran 256×212 commence en
//! (36, 14). openMSX convertit les niveaux 5 bits en 8 bits de façon non
//! linéaire : la table est lue sur la ligne d'étalonnage (composante
//! rouge), puis **chaque pixel** de l'écran est comparé au modèle (couleurs
//! 5 bits du dessin de l'éditeur, du fond et de l'étalonnage) passé par
//! cette table.

use crate::msxemu::{openmsx_raw, openmsx_version};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{YjkExample, yjk_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_palette, expand_level};
use sprite_hardware::yjk::{self, Group};
use std::process::Command;

const ORIGIN: (u32, u32) = (36, 14);
const SIZE: Size = Size::new(32, 24);
/// (ligne, colonne de groupe), dans l'ordre de dessin.
const POSITIONS: [(u8, u8); 3] = [(60, 16), (70, 20), (180, 56)];

fn fill_group() -> Group {
    Group {
        j: 3,
        k: -4,
        y: vec![10, 12, 14, 16],
    }
}

/// Projet de test : 32×24, chrominance différente par groupe, groupes
/// transparents.
pub fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("msx2plus", "sw-yjk").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-msx2plus",
        "msx2plus",
        "sw-yjk",
        default_palette(mode),
        SIZE,
        Rgba8::BLACK.to_u32(),
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for y in 0..SIZE.height as i32 {
        for g in 0..(SIZE.width / 4) as i32 {
            let transparent = (g + y) % 5 == 0;
            let j = (g * 7 + y * 3) % 64 - 32;
            let k = (g * 5 + y * 11) % 64 - 32;
            for i in 0..4 {
                let pt = Point::new(g * 4 + i, y);
                if transparent {
                    f.paint(pt, Ink::Erase, Transparency::Mask);
                    continue;
                }
                let (r, gr, b) = yjk::to_rgb5((g * 4 + i + y * 3) % 32, j, k);
                let c = Rgba8::rgb(
                    expand_level(r.into(), 5),
                    expand_level(gr.into(), 5),
                    expand_level(b.into(), 5),
                );
                f.paint(pt, Ink::Color(c.to_u32()), Transparency::Mask);
            }
        }
    }
    Ok(p)
}

/// Exécute la vérification MSX2+.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    if !crate::has("openmsx") {
        return Err("outil manquant : openmsx".into());
    }
    let dir = work_dir("msx2plus")?;
    let project = test_project()?;
    let files =
        run_export(&project, "msx2plus-yjk", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(".yjk"))
        .ok_or("données absentes")?;
    std::fs::write(dir.join("s.yjk"), &data.bytes).map_err(|e| e.to_string())?;
    let fill = yjk::encode(&fill_group());
    std::fs::write(
        dir.join("verif.asm"),
        yjk_example_rom(&YjkExample {
            data: "s.yjk",
            rom: "verif.rom",
            groups: (SIZE.width / 4) as u8,
            height: SIZE.height as u8,
            fill,
            calibration: true,
            positions: &POSITIONS,
        }),
    )
    .map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", "verif.asm"])
        .current_dir(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Écran attendu en niveaux 5 bits.
    let fill_rgb = yjk::decode(fill);
    let mut screen: Vec<(u8, u8, u8)> = (0..256 * 212).map(|i| fill_rgb[i % 4]).collect();
    for gx in 0..8usize {
        let rgb = yjk::decode(std::array::from_fn(|i| ((gx * 4 + i) as u8) << 3));
        screen[gx * 4..gx * 4 + 4].copy_from_slice(&rgb);
    }
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for &(row, col) in &POSITIONS {
        for p in SIZE.rect().points() {
            if frame.is_opaque(p, Transparency::Mask) {
                let c = Rgba8::from_u32(frame.pixels.get(p).unwrap_or(0));
                let (sx, sy) = (col as usize * 4 + p.x as usize, row as usize + p.y as usize);
                screen[sy * 256 + sx] = (c.r >> 3, c.g >> 3, c.b >> 3);
            }
        }
    }

    let img = openmsx_raw(&dir, "verif.rom", "C-BIOS_MSX2+", "openmsx-msx2plus")?;
    let at = |x: u32, y: u32| img.get(ORIGIN.0 + x, ORIGIN.1 + y);
    let mut details = vec![
        format!(
            "sprite 32×24 YJK, positions (ligne, groupe) {POSITIONS:?}, fond J=3 K=−4, ligne 0 d'étalonnage"
        ),
        format!("émulateur : {}, machine C-BIOS_MSX2+", openmsx_version()),
    ];
    // Table des niveaux : composante rouge de la ligne 0 (R = Y).
    let table: Vec<u8> = (0..32).map(|x| at(x, 0).map_or(0, |c| c.r)).collect();
    let monotonic = table.windows(2).all(|w| w[0] < w[1]);
    details.push(format!("  niveaux 5 → 8 bits lus (ligne 0) : {table:?}"));
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..212u32 {
        for x in 0..256u32 {
            let (r, g, b) = screen[(y * 256 + x) as usize];
            let want = Rgba8::rgb(table[r as usize], table[g as usize], table[b as usize]);
            let got = at(x, y);
            if got.map(|c| (c.r, c.g, c.b)) != Some((want.r, want.g, want.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, (r, g, b), got.map(|c| (c.r, c.g, c.b))));
            }
        }
    }
    details.push(format!(
        "  table strictement croissante : {}",
        if monotonic { "oui" } else { "non" }
    ));
    details.push(format!(
        "  écran ↔ attendu (256×212) : {mismatches} pixel(s) différent(s)"
    ));
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, attendu 5 bits, capturé) : {f:?}"
        ));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "msx2plus",
        ok: monotonic && mismatches == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_project_is_compliant() {
        let p = super::test_project().unwrap();
        let r = sprite_hardware::validate::validate_project(&p);
        assert!(!r.has_errors(), "{:?}", r);
    }
}
