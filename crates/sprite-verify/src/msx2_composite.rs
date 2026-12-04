//! Vérification MSX2 : sprites **composés** du mode 2 (`msx2/hw-composite`,
//! ADR-057), plans superposés ou combinés par OU (bit CC) du V9938, dans
//! **msxec** (`-m1`) et **openMSX** (C-BIOS MSX2 ; cas 1 aussi sur C-BIOS
//! MSX2+ et, si ses ROM système sont présentes, sur le turbo R).
//!
//! Deux cas :
//!
//! 1. **Cartouche d'exemple** (`msx2-rom` en mode composé, la cartouche
//!    fournie à l'utilisateur, assemblée par sjasmplus) : un objet de quatre
//!    plans combinés par OU à codes fixes 1, 2, 4 et 8 (les 15 codes), un
//!    objet de trois plans en OU à codes choisis ligne par ligne et un objet
//!    de trois plans superposés. L'écran capturé est comparé pixel par pixel
//!    à **l'image composée éditée** (couleur de chaque code, indépendamment
//!    de la décomposition), aux positions de [`composite_rom_layout`]. Les
//!    pixels de code 1 ont la couleur du fond de la cartouche (registre 7 =
//!    1) : ils ne sont pas discriminés.
//! 2. **Limite de 8 sprites par ligne et plan de base vide** (motifs et
//!    couleurs `msx2-sprites`, table d'attributs écrite ici, fond de code 0) :
//!    l'objet P de quatre plans en OU (1, 2, 4, 8) en (40, 100), dont le plan
//!    de base (code 1) n'a **aucun pixel** sur ses quatre premières lignes,
//!    l'objet Q de quatre plans en OU en (80, 108) et un sprite simple E
//!    (un plan) en (120, 112). Sur les lignes 112 à 115, neuf sprites
//!    couvrent la ligne, dont six à CC = 1. L'écran attendu suit la règle
//!    retenue (les plans à CC = 1 comptent dans les 8 sprites de la ligne :
//!    E, 9ᵉ plan, disparaît ; sur une ligne où le motif du plan de base est
//!    vide, les plans à CC = 1 restent affichés). Le rapport donne le nombre
//!    de pixels où les règles concurrentes (« les plans à CC = 1 ne comptent
//!    pas » ; « un plan à CC = 1 n'est affiché que là où le plan de base a un
//!    pixel ») donneraient un autre écran : le cas départage bien les règles.
//!    Les lignes en surcharge doivent être celles du diagnostic
//!    `scene.per-line` de la scène équivalente.

use crate::msxemu::{MsxEmu, Shot, capture};
use crate::{Outcome, work_dir};
use sprite_core::{
    HwColor, LayerStack, Placement, Point, Project, Px, Rgba8, Scene, Size, Sprite, V9938Combine,
};
use sprite_formats::asm::msx2_example_rom;
use sprite_formats::export::{ExportScope, composite_rom_layout, run_export};
use sprite_formats::native::msx1::decode_pattern;
use sprite_hardware::compose::{V9938_CC, v9938_or_stack};
use sprite_hardware::find_mode;
use sprite_hardware::model::PhysicalPalette;
use std::path::Path;
use std::process::Command;

/// Palette de test (R, G, B de 0 à 7) : 16 couleurs bien séparées.
const PALETTE: [(u32, u32, u32); 16] = [
    (0, 0, 0),
    (1, 1, 4),
    (0, 0, 7),
    (0, 7, 0),
    (7, 0, 0),
    (0, 7, 7),
    (7, 0, 7),
    (7, 7, 0),
    (7, 7, 7),
    (3, 3, 3),
    (4, 0, 0),
    (0, 4, 0),
    (2, 5, 7),
    (7, 4, 0),
    (4, 7, 4),
    (5, 2, 7),
];

/// Fond de la cartouche d'exemple exportée (registre 7).
const ROM_BACKDROP: u32 = 1;
/// Fond du cas 2 (code 0 : entrée 0, noir).
const BACKDROP: u32 = 0;
/// Positions du cas 2 : P (4 plans), Q (4 plans), E (1 plan).
const P_AT: (u8, u8) = (40, 100);
const Q_AT: (u8, u8) = (80, 108);
const E_AT: (u8, u8) = (120, 112);

/// Couleur RVB d'un code de la palette de test.
fn rgb(code: u32) -> Rgba8 {
    let phys = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    };
    let (r, g, b) = PALETTE[(code & 15) as usize];
    phys.to_rgba(HwColor(r << 6 | g << 3 | b))
        .unwrap_or(Rgba8::BLACK)
}

/// Code le plus proche parmi les candidats.
fn classify(c: Rgba8, candidates: &[u32]) -> u32 {
    candidates
        .iter()
        .copied()
        .min_by_key(|&k| rgb(k).distance2(c))
        .unwrap_or(0)
}

/// Objet A : OU de quatre plans à codes fixes, tous les codes 1 à 15.
fn pattern_or_fixed(x: i32, y: i32) -> Px {
    let v = (x * 7 + y * 5) % 17;
    if v > 15 { 0 } else { v as Px }
}

/// Codes de l'objet B (trois par ligne) : les pixels sont des OU de ces
/// codes, si bien que la ligne est représentable par trois plans en OU à
/// codes libres (la décomposition peut en choisir d'autres).
const FREE_CODES: [[u8; 3]; 16] = [
    [1, 6, 8],
    [2, 5, 8],
    [3, 4, 8],
    [1, 2, 12],
    [5, 10, 0],
    [9, 6, 0],
    [3, 12, 0],
    [7, 8, 0],
    [1, 14, 0],
    [2, 4, 9],
    [6, 9, 0],
    [4, 11, 0],
    [8, 3, 4],
    [10, 5, 0],
    [12, 1, 2],
    [15, 0, 0],
];

/// Objet B : sur la ligne `y`, OU des codes de `FREE_CODES[y]` choisis par les
/// bits de `x % 8` (pixel transparent si le OU est nul).
fn pattern_or_free(x: i32, y: i32) -> Px {
    let codes = FREE_CODES[y as usize % 16];
    let s = x % 8;
    (0..3)
        .filter(|k| s & (1 << k) != 0)
        .fold(0, |v, k| v | Px::from(codes[k]))
}

/// Objet C : trois couleurs par ligne, superposition de trois plans.
fn pattern_overlay(x: i32, y: i32) -> Px {
    if (x + y) % 5 == 0 {
        return 0;
    }
    [2 + y % 5, 7 + y % 4, 11 + y % 3][(x % 3) as usize] as Px
}

/// Objet P du cas 2 : OU de quatre plans, codes pairs seulement (plan de base
/// de code 1 vide) sur les quatre premières lignes.
fn pattern_p(x: i32, y: i32) -> Px {
    let v = pattern_or_fixed(x, y + 3);
    if y < 4 { v & !1 } else { v }
}

/// Sprite E du cas 2 : une couleur par ligne.
fn pattern_e(x: i32, y: i32) -> Px {
    if (x + y) % 3 == 0 {
        0
    } else {
        2 + (y % 13) as Px
    }
}

/// Sprite d'essai : nom, pile de plans (`None` : sprite simple) et motif
/// (code de couleur du pixel `(x, y)`).
type Object<'a> = (&'a str, Option<LayerStack>, fn(i32, i32) -> Px);

/// Projet `msx2/hw-composite` 16×16 dont les sprites sont donnés par
/// (nom, pile, motif).
fn project_of(objects: &[Object]) -> Result<Project, String> {
    let (_, mode) = find_mode("msx2", "hw-composite").ok_or("profil absent")?;
    let mut pal = sprite_hardware::model::default_palette(mode);
    for (i, &(r, g, b)) in PALETTE.iter().enumerate() {
        pal.entries[i] = HwColor(r << 6 | g << 3 | b);
    }
    let mut p = Project::new(
        "verif-msx2-compose",
        "msx2",
        "hw-composite",
        pal,
        Size::new(16, 16),
        0,
    )
    .map_err(|e| e.to_string())?;
    p.sheets[0].sprites.clear();
    for (name, stack, pattern) in objects {
        let mut s = Sprite::new(*name, Size::new(16, 16), 0).map_err(|e| e.to_string())?;
        s.id = p.next_sprite_id();
        s.layers = stack.clone();
        for pt in Size::new(16, 16).rect().points() {
            s.animations[0].frames[0]
                .pixels
                .set(pt, pattern(pt.x, pt.y));
        }
        p.sheets[0].sprites.push(s);
    }
    Ok(p)
}

/// Pile de `n` plans d'une technique (codes libres ou superposition).
fn uniform(n: u8, combine: V9938Combine) -> LayerStack {
    LayerStack::new((1..=n).map(|slot| sprite_core::LayerKind::V9938Plane { slot, combine }))
}

/// Projet du cas 1 : objets A (OU 1, 2, 4, 8), B (OU à codes libres, 3
/// plans), C (superposition, 3 plans).
pub fn example_project() -> Result<Project, String> {
    project_of(&[
        ("a-ou-fixe", Some(v9938_or_stack()), pattern_or_fixed),
        (
            "b-ou-libre",
            Some(uniform(3, V9938Combine::OrFree)),
            pattern_or_free,
        ),
        (
            "c-superposition",
            Some(uniform(3, V9938Combine::Overlay)),
            pattern_overlay,
        ),
    ])
}

/// Projet du cas 2 : objets P et Q (OU 1, 2, 4, 8) et sprite simple E.
pub fn line_project() -> Result<Project, String> {
    project_of(&[
        ("p", Some(v9938_or_stack()), pattern_p),
        ("q", Some(v9938_or_stack()), pattern_or_fixed),
        ("e", None, pattern_e),
    ])
}

/// Assemble `asm` (dans `dir`) avec sjasmplus.
fn assemble(dir: &Path, asm: &str) -> Result<(), String> {
    let out = Command::new("sjasmplus")
        .args(["--nologo", asm])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ))
    }
}

/// Premier écart : (x, y, code attendu, code capturé).
type Mismatch = (u32, u32, u32, Option<u32>);

/// Compare une capture à l'écran attendu (codes) ; nombre d'écarts et
/// premier écart.
fn compare(shot: &Shot, screen: &[u32], candidates: &[u32]) -> (usize, Option<Mismatch>) {
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            let got = shot.get(x, y).map(|c| classify(c, candidates));
            if got.map(rgb) != Some(rgb(want)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    (mismatches, first)
}

/// Exécute les deux cas.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let emus = MsxEmu::available();
    if emus.is_empty() {
        return Err("aucun émulateur MSX (msxec ou openmsx)".into());
    }
    let dir = work_dir("msx2-composite")?;
    let mut details = Vec::new();
    let rom_dir = dir.join("exemple");
    std::fs::create_dir_all(&rom_dir).map_err(|e| e.to_string())?;
    details.push("— cas 1 : cartouche d'exemple msx2-rom (mode composé) —".into());
    let mut ok = example_rom(&rom_dir, &emus, &mut details)?;
    let line_dir = dir.join("limite");
    std::fs::create_dir_all(&line_dir).map_err(|e| e.to_string())?;
    details
        .push("— cas 2 : 8 sprites par ligne (plans à CC = 1 compris), plan de base vide —".into());
    ok &= line_limit(&line_dir, &emus, &mut details)?;
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "msx2-composite",
        ok,
        details,
    })
}

/// Cas 1 : la cartouche exportée affiche les images composées éditées.
fn example_rom(dir: &Path, emus: &[MsxEmu], details: &mut Vec<String>) -> Result<bool, String> {
    let project = example_project()?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(&project, "msx2-rom", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir, "exemple.asm")?;
    let planes: Vec<usize> = project
        .sprites()
        .map(|(_, s)| s.layers.as_ref().map_or(1, LayerStack::len))
        .collect();
    let layout = composite_rom_layout(&planes, 16, 8);
    if layout.len() != 3 {
        return Err(format!("disposition inattendue : {layout:?}"));
    }
    let mut screen = vec![ROM_BACKDROP; 256 * 192];
    let mut used = vec![ROM_BACKDROP];
    for ((_, sprite), &(x, y)) in project.sprites().zip(&layout) {
        let frame = &sprite.animations[0].frames[0];
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0);
            if v != 0 {
                used.push(v);
                let (sx, sy) = (u32::from(x) + p.x as u32, u32::from(y) + p.y as u32);
                screen[(sy * 256 + sx) as usize] = v;
            }
        }
    }
    used.sort_unstable();
    used.dedup();
    details.push(format!(
        "objets : A (4 plans, OU codes 1, 2, 4, 8) en {:?}, B (3 plans, OU codes par ligne) en {:?}, C (3 plans superposés) en {:?} ; codes employés {used:?} ; pixels de code 1 = couleur du fond (non discriminés)",
        layout[0], layout[1], layout[2]
    ));
    let mut ok = true;
    for &emu in emus {
        let shot = capture(emu, dir, "exemple.rom", true)?;
        let (mismatches, first) = compare(&shot, &screen, &used);
        ok &= mismatches == 0;
        details.push(format!("émulateur : {}", shot.label));
        details.push(format!(
            "  écran ↔ images composées éditées (256×192) : {mismatches} pixel(s) différent(s)"
        ));
        if let Some(f) = first {
            details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
        }
    }
    // Même cartouche sur MSX2+ (C-BIOS) et turbo R (ROM système requises) :
    // mêmes sprites du V9958, résultat informatif.
    for machine in ["msx2plus", "msx-turbo-r"] {
        match crate::msx::msx2::shots(dir, "exemple.rom", machine, &format!("compose-{machine}")) {
            Ok(shots) => {
                for shot in shots {
                    let (mismatches, first) = compare(&shot, &screen, &used);
                    ok &= mismatches == 0;
                    details.push(format!("émulateur : {}", shot.label));
                    details.push(format!(
                        "  écran ↔ images composées éditées : {mismatches} pixel(s) différent(s)"
                    ));
                    if let Some(f) = first {
                        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
                    }
                }
            }
            Err(e) => details.push(format!("{machine} : non exécuté ({e})")),
        }
    }
    Ok(ok)
}

/// Plan placé : position, motif 16×16 (bits) et octet de couleur par ligne.
struct Plane {
    x: i32,
    y: i32,
    bits: Vec<u32>,
    attrs: [u8; 16],
}

/// Règle d'affichage simulée.
#[derive(Clone, Copy, PartialEq)]
enum Rule {
    /// Règle retenue (openMSX) : les 8 premiers plans de la ligne, CC = 1
    /// compris ; un plan à CC = 1 s'affiche dès qu'un plan à CC = 0 le
    /// précède sur la ligne.
    Retained,
    /// Concurrente : les plans à CC = 1 ne comptent pas dans les 8.
    CcNotCounted,
    /// Concurrente : un plan à CC = 1 ne s'affiche que là où un plan qui le
    /// précède a un pixel (recouvrement seulement).
    OverlapOnly,
}

/// Écran attendu (codes) selon `rule`.
fn expected(planes: &[Plane], rule: Rule) -> Vec<u32> {
    let mut screen = vec![BACKDROP; 256 * 192];
    for y in 0..192i32 {
        let mut counted = 0;
        let mut line: Vec<(&Plane, u8)> = Vec::new();
        for p in planes.iter().filter(|p| y >= p.y && y < p.y + 16) {
            let attr = p.attrs[(y - p.y) as usize];
            let cc = attr & V9938_CC != 0;
            if rule == Rule::CcNotCounted && cc {
                line.push((p, attr));
            } else if counted < 8 {
                counted += 1;
                line.push((p, attr));
            }
        }
        let Some(first) = line.iter().position(|(_, a)| a & V9938_CC == 0) else {
            continue;
        };
        let bit = |p: &Plane, x: i32| {
            let dx = x - p.x;
            (0..16).contains(&dx) && p.bits[((y - p.y) * 16 + dx) as usize] == 1
        };
        for x in 0..256i32 {
            for (i, (p, a)) in line.iter().enumerate().skip(first) {
                let code = u32::from(a & 15);
                if code == 0 || !bit(p, x) {
                    continue;
                }
                if rule == Rule::OverlapOnly && a & V9938_CC != 0 {
                    continue;
                }
                let mut colour = code;
                for (q, b) in line[i + 1..].iter().take_while(|(_, b)| b & V9938_CC != 0) {
                    if bit(q, x) {
                        colour |= u32::from(b & 15);
                    }
                }
                screen[(y * 256 + x) as usize] = colour;
                break;
            }
        }
    }
    screen
}

/// Cas 2 : neuf sprites sur les lignes 112 à 115, plan de base vide.
fn line_limit(dir: &Path, emus: &[MsxEmu], details: &mut Vec<String>) -> Result<bool, String> {
    let mut project = line_project()?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(&project, "msx2-sprites", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or(format!("pas de {ext}"))
    };
    let (pat, col, pal) = (get(".pat")?, get(".col")?, get(".pal")?);
    if pat.len() != 9 * 32 || col.len() != 9 * 16 {
        return Err(format!(
            "{} octets de motifs et {} de couleurs au lieu de 288 et 144",
            pat.len(),
            col.len()
        ));
    }
    for (n, b) in [("s.pat", &pat), ("s.col", &col), ("s.pal", &pal)] {
        std::fs::write(dir.join(n), b).map_err(|e| e.to_string())?;
    }
    // Plans dans l'ordre exporté : P (4), Q (4), E (1).
    let ats = [P_AT, P_AT, P_AT, P_AT, Q_AT, Q_AT, Q_AT, Q_AT, E_AT];
    let mut planes = Vec::new();
    let mut sprites = Vec::new();
    for (k, &(x, y)) in ats.iter().enumerate() {
        let (_, bits) = decode_pattern(&pat[k * 32..k * 32 + 32]).map_err(|e| e.to_string())?;
        let attrs: [u8; 16] = col[k * 16..k * 16 + 16]
            .try_into()
            .map_err(|_| "couleurs")?;
        sprites.push((x, y, (k * 4) as u8));
        planes.push(Plane {
            x: i32::from(x),
            y: i32::from(y),
            bits,
            attrs,
        });
    }
    // Le plan de base de P est vide sur ses 4 premières lignes et les plans
    // à CC = 1 y ont des pixels : condition du cas.
    let empty_base = (0..4).all(|r| (0..16).all(|dx| planes[0].bits[r * 16 + dx] == 0))
        && (0..4).any(|r| (0..16).any(|dx| (1..4).any(|k| planes[k].bits[r * 16 + dx] == 1)));
    std::fs::write(
        dir.join("verif.asm"),
        msx2_example_rom(
            "s.pat",
            "s.col",
            "s.pal",
            "verif.rom",
            BACKDROP as u8,
            &sprites,
        ),
    )
    .map_err(|e| e.to_string())?;
    assemble(dir, "verif.asm")?;
    let screen = expected(&planes, Rule::Retained);
    let not_counted = expected(&planes, Rule::CcNotCounted);
    let overlap = expected(&planes, Rule::OverlapOnly);
    let differ = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(x, y)| x != y).count();
    let (d_count, d_overlap) = (differ(&screen, &not_counted), differ(&screen, &overlap));
    // Lignes en surcharge selon la validation de scène de l'éditeur.
    let mut scene = Scene::new("limite", Size::new(256, 192));
    for (i, at) in [P_AT, Q_AT, E_AT].into_iter().enumerate() {
        scene.placements.push(Placement {
            sprite: project.sheets[0].sprites[i].id,
            anim: 0,
            frame: 0,
            at: Point::new(i32::from(at.0), i32::from(at.1)),
            combine: false,
        });
    }
    project.scenes.push(scene);
    let diag = sprite_hardware::scene::validate_scene(&project, 0);
    let overloaded = diag
        .iter()
        .find(|d| d.code == "scene.per-line")
        .and_then(|d| d.location.region);
    let differing_rows: Vec<i32> = (0..192)
        .filter(|&y| {
            (0..256).any(|x| screen[(y * 256 + x) as usize] != not_counted[(y * 256 + x) as usize])
        })
        .collect();
    let scene_ok = match (overloaded, differing_rows.first(), differing_rows.last()) {
        (Some(r), Some(&a), Some(&b)) => r.y <= a && b < r.y + r.height as i32,
        _ => false,
    };
    details.push(format!(
        "P (4 plans OU, plan de base vide sur 4 lignes : {empty_base}) en {P_AT:?}, Q (4 plans OU) en {Q_AT:?}, E (1 plan) en {E_AT:?} : 9 sprites sur les lignes 112 à 115"
    ));
    details.push(format!(
        "validation de scène : scene.per-line sur {overloaded:?} ; lignes où E disparaît : {}–{} ; cohérent : {scene_ok}",
        differing_rows.first().copied().unwrap_or(-1),
        differing_rows.last().copied().unwrap_or(-1)
    ));
    details.push(format!(
        "règle retenue ↔ « CC = 1 hors des 8 » : {d_count} pixel(s) d'écart ; ↔ « CC = 1 affiché seulement sur un pixel d'un plan précédent » : {d_overlap} pixel(s) (cas discriminants)"
    ));
    let mut candidates: Vec<u32> = screen.clone();
    candidates.extend(&not_counted);
    candidates.extend(&overlap);
    candidates.sort_unstable();
    candidates.dedup();
    let mut ok = scene_ok && empty_base && d_count > 0 && d_overlap > 0;
    for &emu in emus {
        let shot = capture(emu, dir, "verif.rom", true)?;
        let (mismatches, first) = compare(&shot, &screen, &candidates);
        let (alt1, _) = compare(&shot, &not_counted, &candidates);
        let (alt2, _) = compare(&shot, &overlap, &candidates);
        ok &= mismatches == 0;
        details.push(format!("émulateur : {}", shot.label));
        details.push(format!(
            "  écran ↔ règle retenue : {mismatches} pixel(s) différent(s) ; ↔ « CC = 1 hors des 8 » : {alt1} ; ↔ « recouvrement seulement » : {alt2}"
        ));
        if let Some(f) = first {
            details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
        }
    }
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for p in [example_project().unwrap(), line_project().unwrap()] {
            let report = sprite_hardware::validate::validate_project(&p);
            assert!(!report.has_errors(), "{:?}", report.diagnostics);
        }
        // L'objet A emploie les 15 codes ; B a plus de 3 couleurs sur des
        // lignes (codes libres nécessaires) ; P a un plan de base vide sur ses
        // 4 premières lignes.
        let p = example_project().unwrap();
        let a = &p.sheets[0].sprites[0].animations[0].frames[0];
        for v in 1..16 {
            assert!(a.pixels.data().contains(&v), "code {v} absent");
        }
        let b = &p.sheets[0].sprites[1].animations[0].frames[0];
        let colours = |y: i32| {
            let mut v: Vec<Px> = (0..16)
                .filter_map(|x| b.pixels.get(Point::new(x, y)).filter(|&c| c != 0))
                .collect();
            v.sort_unstable();
            v.dedup();
            v.len()
        };
        assert!((0..16).any(|y| colours(y) > 4));
        let q = line_project().unwrap();
        let pf = &q.sheets[0].sprites[0].animations[0].frames[0];
        assert!(
            (0..4).all(|y| (0..16).all(|x| pf.pixels.get(Point::new(x, y)).unwrap_or(0) & 1 == 0))
        );
    }
}
