//! Vérification CPC Plus dans **cpcec** en mode Plus (`-m3`), au moyen de
//! cartouches `.cpr` générées (sjasmplus).
//!
//! - Sprites matériels (`cpcplus-asic`) : le sprite 0 est affiché avec
//!   chacun des trois agrandissements (×1, ×2, ×4) ; il est repéré dans la
//!   capture puis comparé pixel par pixel (un pixel de sprite ×1 = un pixel
//!   mode 2 = un pixel de la fenêtre ; chaque ligne occupe deux lignes de la
//!   fenêtre).
//! - Modes logiciels 0, 1, 2 (`cpc-linear` + `cpc_draw_masked`, cartouche
//!   [`cpcplus_sw_example_cpr`]) : encres de l'ASIC en `&6400`, fond à motif,
//!   sprite en deux positions dont une qui franchit une rangée de caractères ;
//!   l'écran entier de la capture est comparé au modèle de la mémoire écran,
//!   comme pour la cible `cpc`.

use crate::capture::run_and_capture;
use crate::cpc::{FILL, ORIGIN, POSITIONS, find_cpcec, screen_addr};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{CpcPlusSwExample, cpcplus_example_cpr, cpcplus_sw_example_cpr};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::cpc::{CpcMode, decode_byte};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::{PhysicalPalette, default_palette};
use sprite_hardware::profiles::cpcplus::magnification_register;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

const BACKGROUND: u16 = 0x444;

fn test_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    // Couleurs bien distinctes du fond gris.
    for (i, c) in [0xF00u32, 0x0F0, 0x00F, 0xFF0, 0x0FF, 0xF0F, 0xFFF]
        .iter()
        .enumerate()
    {
        pal.entries[i + 1] = HwColor(*c);
    }
    let mut p = Project::new(
        "verif-cpcplus",
        "cpc-plus",
        mode_id,
        pal,
        Size::new(16, 16),
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in Size::new(16, 16).rect().points() {
        let v = ((pt.x + pt.y * 2) % 8) as u32; // 0 = transparent, 1..7
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    Ok(p)
}

fn rgb12(c: u32) -> Rgba8 {
    let phys = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };
    phys.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK)
}

fn run_mode(
    dir: &Path,
    cpcec: &Path,
    mode_id: &str,
    xmag: u32,
) -> Result<(bool, Vec<String>), String> {
    let project = test_project(mode_id)?;
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let files =
        run_export(&project, "cpcplus-asic", &ExportScope::Project).map_err(|e| e.to_string())?;
    let asp = &files
        .iter()
        .find(|f| f.name.ends_with(".asp"))
        .ok_or("pas de .asp")?
        .bytes;
    let pal = &files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .ok_or("pas de .pal")?
        .bytes;
    let tag = mode_id.trim_start_matches("hw-sprite-");
    std::fs::write(dir.join(format!("sprite-{tag}.asp")), asp).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("sprite-{tag}.pal")), pal).map_err(|e| e.to_string())?;
    let mag = magnification_register(mode_id).ok_or("agrandissement inconnu")?;
    let asm = cpcplus_example_cpr(
        &format!("sprite-{tag}.asp"),
        &format!("sprite-{tag}.pal"),
        &format!("verif-{tag}.cpr"),
        BACKGROUND,
        200,
        80,
        mag,
    );
    std::fs::write(dir.join(format!("verif-{tag}.asm")), asm).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", &format!("verif-{tag}.asm")])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    let cap = dir.join(format!("capture-cpcec-plus-{tag}.png"));
    let mut cmd = Command::new(cpcec);
    cmd.args(["-m3", "-O", "-S", "-+"])
        .arg(dir.join(format!("verif-{tag}.cpr")));
    if let Some(parent) = cpcec.parent() {
        cmd.current_dir(parent);
    }
    run_and_capture(&mut cmd, "cpcec", 6, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let mut candidates: Vec<u32> = ctx.codes.iter().skip(1).map(|c| c.0).collect();
    candidates.push(BACKGROUND as u32);
    let classify = |c: Rgba8| {
        candidates
            .iter()
            .copied()
            .min_by_key(|&k| rgb12(k).distance2(c))
            .unwrap_or(0)
    };
    // Repérage : boîte englobante des pixels qui ne sont pas du fond.
    let bg = rgb12(BACKGROUND as u32);
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if let Some(c) = img.get(x, y)
                && c.distance2(bg) > 3000
                && c != Rgba8::BLACK
            {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((a, b, cc, d)) => (a.min(x), b.min(y), cc.max(x), d.max(y)),
                });
            }
        }
    }
    let (x0, y0, x1, y1) = bbox.ok_or("sprite introuvable dans la capture")?;
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let first_col = (0..16)
        .find(|&x| (0..16).any(|y| frame.is_opaque(Point::new(x, y), mode.transparency)))
        .unwrap_or(0) as u32;
    let first_row = (0..16)
        .find(|&y| (0..16).any(|x| frame.is_opaque(Point::new(x, y), mode.transparency)))
        .unwrap_or(0) as u32;
    let (ox, oy) = (
        x0.saturating_sub(first_col * xmag),
        y0.saturating_sub(first_row * 2),
    );
    let mut mismatches = 0;
    let mut first = None;
    for py in 0..16u32 {
        for px in 0..16u32 {
            let p = Point::new(px as i32, py as i32);
            let want = if frame.is_opaque(p, mode.transparency) {
                ctx.codes[frame.pixels.get(p).unwrap_or(0) as usize].0
            } else {
                BACKGROUND as u32
            };
            for dx in 0..xmag {
                let got = img.get(ox + px * xmag + dx, oy + py * 2).map(classify);
                if got != Some(want) {
                    mismatches += 1;
                    first.get_or_insert((px, py, want, got));
                }
            }
        }
    }
    let size_ok = x1 - x0 < 16 * xmag && y1 - y0 < 32;
    let mut details = vec![
        format!("{mode_id} (registre &{mag:02X}) : sprite repéré en ({x0}, {y0})–({x1}, {y1})"),
        format!("  comparaison pixel par pixel : {mismatches} écart(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart : {f:?}"));
    }
    Ok((mismatches == 0 && size_ok, details))
}

/// Encres de test des modes logiciels : couleurs 12 bits bien distinctes,
/// hors des 27 couleurs du CPC (niveaux 0, 7, 15) pour prouver que les
/// encres de l'ASIC sont appliquées.
const SW_INKS: [u32; 16] = [
    0x123, 0xE41, 0x3C2, 0x25D, 0xDD3, 0x3DD, 0xC3C, 0xEEE, 0x952, 0x29A, 0x5B8, 0xA4B, 0x8E4,
    0x48E, 0xB95, 0x6A1,
];

/// Projet de test d'un mode logiciel (motif, pixels transparents).
fn sw_test_project(mode_id: &str, size: Size) -> Result<Project, String> {
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    let pens = pal.entries.len();
    for (i, e) in pal.entries.iter_mut().enumerate() {
        *e = HwColor(SW_INKS[i]);
    }
    let mut p = Project::new("verif-cpcplus-sw", "cpc-plus", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = ((pt.x / 2 + pt.y * 3) as u32) % pens as u32;
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

fn run_sw_mode(dir: &Path, cpcec: &Path, mode_num: u8) -> Result<(bool, Vec<String>), String> {
    let (mode_id, size, cmode) = match mode_num {
        0 => ("sw-mode0", Size::new(16, 16), CpcMode::Mode0),
        1 => ("sw-mode1", Size::new(16, 16), CpcMode::Mode1),
        _ => ("sw-mode2", Size::new(32, 16), CpcMode::Mode2),
    };
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let project = sw_test_project(mode_id, size)?;
    let files =
        run_export(&project, "cpc-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".cpcs"))
        .ok_or("pas de .cpcs")?
        .bytes;
    let pal = &files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .ok_or("pas de .pal")?
        .bytes;
    let ppb = cmode.pixels_per_byte();
    let wb = size.width / ppb;
    let frame_len = (wb * size.height * 2) as usize;
    let frame_data = data.get(..frame_len).ok_or("données incomplètes")?;
    let data_name = format!("sw-mode{mode_num}.cpcs");
    let pal_name = format!("sw-mode{mode_num}.pal");
    std::fs::write(dir.join(&data_name), frame_data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&pal_name), pal).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let cpr = format!("verif-sw-mode{mode_num}.cpr");
    let asm = cpcplus_sw_example_cpr(&CpcPlusSwExample {
        data: &data_name,
        palette: &pal_name,
        inks: ctx.codes.len() as u8,
        cpr: &cpr,
        mode: mode_num,
        fill: FILL,
        width_bytes: wb as u8,
        height: size.height as u8,
        positions: &POSITIONS,
    });
    let asm_name = format!("verif-sw-mode{mode_num}.asm");
    std::fs::write(dir.join(&asm_name), asm).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", &asm_name])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Modèle de la mémoire écran après le programme.
    let mut mem = vec![FILL; 0x4000];
    for &(y0, xb0) in &POSITIONS {
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..wb {
                let (m, d) = (frame_data[i], frame_data[i + 1]);
                i += 2;
                let a = screen_addr(y0 as u32 + row, xb0 as u32 + c);
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    let pen_colour = |pen: u32| ctx.codes.get(pen as usize).map_or(0, |c| c.0);
    let expected = |x: u32, y: u32| -> u32 {
        let byte = mem[screen_addr(y, x / ppb)];
        pen_colour(decode_byte(cmode, byte)[(x % ppb) as usize])
    };

    // Contrôle « dessin = données » à la position alignée.
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (y0, xb0) = POSITIONS[0];
    let mut drawing = 0;
    for p in size.rect().points() {
        if frame.is_opaque(p, mode.transparency) {
            let want = pen_colour(frame.pixels.get(p).unwrap_or(0));
            if expected(xb0 as u32 * ppb + p.x as u32, y0 as u32 + p.y as u32) != want {
                drawing += 1;
            }
        }
    }

    // Exécution et capture.
    let cap = dir.join(format!("capture-cpcec-plus-sw-mode{mode_num}.png"));
    let mut cmd = Command::new(cpcec);
    cmd.args(["-m3", "-O", "-S", "-+"]).arg(dir.join(&cpr));
    if let Some(parent) = cpcec.parent() {
        cmd.current_dir(parent);
    }
    run_and_capture(&mut cmd, "cpcec", 6, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let candidates: Vec<u32> = ctx.codes.iter().map(|c| c.0).collect();
    let classify = |c: Rgba8| {
        candidates
            .iter()
            .copied()
            .min_by_key(|&k| rgb12(k).distance2(c))
            .unwrap_or(0)
    };
    let pw = 1u32 << (2 - mode_num.min(2));
    let width_px = 640 / pw;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..200u32 {
        for x in 0..width_px {
            let want = expected(x, y);
            let got = img
                .get(ORIGIN.0 + x * pw + pw / 2, ORIGIN.1 + y * 2)
                .map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    // Les encres de l'ASIC sont bien appliquées : la couleur capturée de
    // l'encre 0 (fond hors sprite) est la couleur 12 bits demandée.
    let bg_pen = decode_byte(cmode, FILL)[0];
    let bg_code = pen_colour(bg_pen);
    let bg_seen = img
        .get(ORIGIN.0 + 600 / pw * pw + pw / 2, ORIGIN.1 + 380)
        .map(|c| rgb12(bg_code).distance2(c));
    let mut details = vec![
        format!(
            "{mode_id} : sprite {}×{} masqué, positions (ligne, octet) {POSITIONS:?}, {} encres de l'ASIC",
            size.width,
            size.height,
            ctx.codes.len()
        ),
        format!("  contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        format!("  écran cpcec ↔ attendu ({width_px}×200) : {mismatches} pixel(s) différent(s)"),
        format!(
            "  encre {bg_pen} du fond : &{bg_code:03X} demandé, écart de couleur capturée {bg_seen:?}"
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0, details))
}

/// Exécute la vérification CPC Plus (sprites ×1, ×2, ×4 ; modes logiciels
/// 0, 1, 2).
pub fn run() -> Result<Outcome, String> {
    let cpcec = find_cpcec("cpcec").ok_or("cpcec introuvable")?;
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let dir = work_dir("cpcplus")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {} (-m3, Plus)", cpcec.display())];
    for (mode_id, xmag) in [
        ("hw-sprite-x1", 1),
        ("hw-sprite-x2", 2),
        ("hw-sprite-x4", 4),
    ] {
        let (good, d) = run_mode(&dir, &cpcec, mode_id, xmag)?;
        ok &= good;
        details.extend(d);
    }
    for m in 0..3u8 {
        let (good, d) = run_sw_mode(&dir, &cpcec, m)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpcplus",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sw_test_projects_are_compliant() {
        for (m, size) in [
            ("sw-mode0", Size::new(16, 16)),
            ("sw-mode1", Size::new(16, 16)),
            ("sw-mode2", Size::new(32, 16)),
        ] {
            let p = sw_test_project(m, size).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
