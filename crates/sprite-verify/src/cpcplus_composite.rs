//! Vérification des **méta-sprites du CPC Plus** (tranche 7, ADR-060) dans
//! **cpcec** en mode Plus (`-m3`).
//!
//! Chaque cas est un projet en mode `hw-composite-x1/x2/x4` dont l'image est
//! découpée en tuiles 16×16 (une tuile = un sprite de l'ASIC). La cartouche
//! est celle de l'export **`cpcplus-cpr`** tel que l'utilisateur le reçoit
//! (`exemple.asm`, assemblé par sjasmplus) : elle copie les tuiles de la
//! première frame dans les sprites 0, 1… et place chacun à l'origine de
//! l'objet plus `16·agrandissement·colonne` pixels du mode 2 et
//! `16·rangée` lignes. La capture (Xephyr, voir [`crate::capture`]) est
//! comparée pixel par pixel à l'image composée : un pixel de sprite ×k
//! couvre k pixels de la fenêtre en largeur (un pixel du mode 2 chacun) et
//! deux lignes de la fenêtre.
//!
//! Points tranchés :
//!
//! - **unité de X** : les tuiles ne se raccordent sans trou ni chevauchement
//!   que si X est compté en pixels du mode 2 (×1, ×2 et ×4) ; Y en lignes ;
//! - **tuile omise** : la case d'une tuile vide retirée de la pile reste
//!   transparente (sprites restants seuls) ;
//! - **sprites par ligne** : un méta-sprite de 256×16 (16 tuiles côte à côte,
//!   les 16 sprites de l'ASIC sur les mêmes lignes) est affiché en entier
//!   par cpcec. C'est le comportement de l'**émulateur** ; la documentation
//!   de l'ASIC (Arnold V Specs Revised) ne mentionne aucune limite par
//!   ligne, et aucun essai sur matériel n'a été fait.

use crate::capture::run_and_capture;
use crate::cpc::find_cpcec;
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export, write_outputs};
use sprite_formats::png_io::decode_png;
use sprite_hardware::compose::{stack_tiles, tile_grid};
use sprite_hardware::model::{PhysicalPalette, default_palette};
use sprite_hardware::profiles::cpcplus::x_magnification;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

/// Fond de la cartouche d'exemple (`cpcplus-cpr` : encre 0 et bordure noires).
const BACKGROUND: u32 = 0x000;

/// Cas : étiquette, mode, taille de l'image, tuiles retirées de la pile
/// (vides).
type Case = (&'static str, &'static str, (u32, u32), &'static [(u8, u8)]);

/// Cas vérifiés.
const CASES: [Case; 4] = [
    ("x1", "hw-composite-x1", (48, 32), &[(2, 1)]),
    ("x2", "hw-composite-x2", (48, 32), &[(2, 1)]),
    ("x4", "hw-composite-x4", (48, 32), &[(2, 1)]),
    ("ligne-16", "hw-composite-x1", (256, 16), &[]),
];

fn rgb12(c: u32) -> Rgba8 {
    let phys = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };
    phys.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK)
}

/// Index du point (`x`, `y`) de l'image composée (coordonnées globales : un
/// décalage de tuile se voit aux raccords) ; 0 = transparent.
fn value(x: u32, y: u32) -> u32 {
    if (x * 3 + y).is_multiple_of(11) {
        0
    } else {
        (x + 2 * y + x / 16 * 3) % 7 + 1
    }
}

/// Projet de test : palette de couleurs distinctes du fond noir, tuiles de
/// la grille complète moins `omitted`, pixels nuls dans leurs cases.
fn test_project(mode_id: &str, size: Size, omitted: &[(u8, u8)]) -> Result<Project, String> {
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let rule = mode.composition.ok_or("mode sans composition")?;
    let mut pal = default_palette(mode);
    for (i, c) in [0xF00u32, 0x0F0, 0x00F, 0xFF0, 0x0FF, 0xF0F, 0xFFF]
        .iter()
        .enumerate()
    {
        pal.entries[i + 1] = HwColor(*c);
    }
    let mut p = Project::new("verif-cpcplus-meta", "cpc-plus", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let mut stack = tile_grid(rule, size);
    stack.layers.retain(|l| {
        l.kind
            .tile()
            .is_none_or(|(c, r)| !omitted.contains(&(c, r)))
    });
    p.sheets[0].sprites[0].layers = Some(stack);
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let cell = ((pt.x / 16) as u8, (pt.y / 16) as u8);
        if omitted.contains(&cell) {
            continue;
        }
        let v = value(pt.x as u32, pt.y as u32);
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    Ok(p)
}

fn run_case(
    dir: &Path,
    cpcec: &Path,
    (tag, mode_id, (w, h), omitted): Case,
) -> Result<(bool, Vec<String>), String> {
    let (_, mode) = find_mode("cpc-plus", mode_id).ok_or("profil absent")?;
    let xmag = x_magnification(mode_id).ok_or("agrandissement inconnu")?;
    let size = Size::new(w, h);
    let project = test_project(mode_id, size, omitted)?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!("{tag} : projet de test non conforme ({report:?})"));
    }
    let tiles = project.sheets[0].sprites[0]
        .layers
        .as_ref()
        .map_or(0, |s| stack_tiles(s).len());
    let out = dir.join(tag);
    let files =
        run_export(&project, "cpcplus-cpr", &ExportScope::Project).map_err(|e| e.to_string())?;
    write_outputs(&out, &files).map_err(|e| e.to_string())?;
    let asm = Command::new("sjasmplus")
        .args(["--nologo", "exemple.asm"])
        .current_dir(&out)
        .output()
        .map_err(|e| e.to_string())?;
    if !asm.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&asm.stdout)
        ));
    }
    let cap = out.join(format!("capture-cpcec-plus-meta-{tag}.png"));
    let mut cmd = Command::new(cpcec);
    cmd.args(["-m3", "-O", "-S", "-+"])
        .arg(out.join("exemple.cpr"));
    if let Some(parent) = cpcec.parent() {
        cmd.current_dir(parent);
    }
    run_and_capture(&mut cmd, "cpcec", 6, &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let sprite = &project.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(mode, &project, sprite);
    let mut candidates: Vec<u32> = ctx.codes.iter().skip(1).map(|c| c.0).collect();
    candidates.push(BACKGROUND);
    let classify = |c: Rgba8| {
        candidates
            .iter()
            .copied()
            .min_by_key(|&k| rgb12(k).distance2(c))
            .unwrap_or(0)
    };
    // Repérage : boîte englobante des pixels qui ne sont pas du fond noir.
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if let Some(c) = img.get(x, y)
                && c.distance2(Rgba8::BLACK) > 3000
            {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((a, b, cc, d)) => (a.min(x), b.min(y), cc.max(x), d.max(y)),
                });
            }
        }
    }
    let (x0, y0, x1, y1) = bbox.ok_or("méta-sprite introuvable dans la capture")?;
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let opaque =
        |x: u32, y: u32| frame.is_opaque(Point::new(x as i32, y as i32), mode.transparency);
    let cols: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| opaque(x, y))).collect();
    let rows: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
    let (Some(&c0), Some(&c1), Some(&r0), Some(&r1)) =
        (cols.first(), cols.last(), rows.first(), rows.last())
    else {
        return Err("image de test vide".into());
    };
    let (ox, oy) = (x0.saturating_sub(c0 * xmag), y0.saturating_sub(r0 * 2));
    let mut mismatches = 0;
    let mut first = None;
    for py in 0..h {
        for px in 0..w {
            let p = Point::new(px as i32, py as i32);
            let want = if opaque(px, py) {
                ctx.codes[frame.pixels.get(p).unwrap_or(0) as usize].0
            } else {
                BACKGROUND
            };
            for dx in 0..xmag {
                for dy in 0..2 {
                    let got = img.get(ox + px * xmag + dx, oy + py * 2 + dy).map(classify);
                    if got != Some(want) {
                        mismatches += 1;
                        first.get_or_insert((px, py, want, got));
                    }
                }
            }
        }
    }
    let size_ok = x1 - x0 + 1 == (c1 - c0 + 1) * xmag && y1 - y0 + 1 == (r1 - r0 + 1) * 2;
    let mut details = vec![
        format!(
            "{tag} ({mode_id}, {w}×{h}, {tiles} tuile(s), omises {omitted:?}) : méta-sprite repéré en ({x0}, {y0})–({x1}, {y1}), taille {}",
            if size_ok { "conforme" } else { "INATTENDUE" }
        ),
        format!(
            "  comparaison pixel par pixel ({} pixels de la fenêtre) : {mismatches} écart(s)",
            w * h * xmag * 2
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    if tag == "ligne-16" && mismatches == 0 && size_ok {
        details.push(
            "  16 sprites de l'ASIC sur les mêmes 16 lignes : tous affichés par cpcec (aucune limite par ligne dans l'émulateur)"
                .into(),
        );
    }
    Ok((mismatches == 0 && size_ok, details))
}

/// Exécute la vérification des méta-sprites du CPC Plus.
pub fn run() -> Result<Outcome, String> {
    let cpcec = find_cpcec("cpcec").ok_or("cpcec introuvable")?;
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let dir = work_dir("cpcplus-composite")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {} (-m3, Plus)", cpcec.display())];
    for case in CASES {
        let (good, d) = run_case(&dir, &cpcec, case)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpcplus-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for (tag, mode, (w, h), omitted) in CASES {
            let p = test_project(mode, Size::new(w, h), omitted).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{tag} : {r:?}");
            let files = run_export(&p, "cpcplus-cpr", &ExportScope::Project).unwrap();
            assert!(files.iter().any(|f| f.name == "exemple.asm"), "{tag}");
        }
    }
}
