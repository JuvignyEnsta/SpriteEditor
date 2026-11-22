//! Vérification CPC Plus : `cpcplus-asic` dans **cpcec** en mode Plus
//! (`-m3`), au moyen d'une cartouche `.cpr` générée (sjasmplus).
//!
//! Le sprite matériel 0 est affiché avec chacun des trois agrandissements
//! (×1, ×2, ×4) ; il est repéré dans la capture puis comparé pixel par pixel
//! (un pixel de sprite ×1 = un pixel mode 2 = un pixel de la fenêtre ;
//! chaque ligne occupe deux lignes de la fenêtre).

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::cpcplus_example_cpr;
use sprite_formats::export::{ExportScope, run_export};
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

/// Exécute la vérification CPC Plus (×1, ×2, ×4).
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
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpcplus",
        ok,
        details,
    })
}
