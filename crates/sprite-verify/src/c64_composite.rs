//! Vérification C64 : sprite **composé** (`c64/hw-composite`, ADR-055) exporté
//! par `c64-raw` et affiché dans VICE.
//!
//! Le sprite de test superpose trois couches : un contour haute résolution
//! **devant** (sprite 0), un corps multicolore (sprite 1) et une couche haute
//! résolution **derrière** (sprite 2), visible seulement là où le corps est
//! transparent. Le programme `.prg` contient une ligne BASIC `10 SYS2061`,
//! un chargeur 6502 assemblé à la main (octets commentés) et les trois
//! blocs de 64 octets exportés, placés en `$2000`, `$2040` et `$2080`
//! (pointeurs 128 à 130). Les registres viennent du manifeste de l'export :
//! `$D01C` (bit du corps multicolore), `$D025`/`$D026`, `$D027+n`, même X et
//! même Y pour les trois sprites.
//!
//! L'écran capturé (`x64sc -exitscreenshot`) est comparé pixel par pixel à
//! **l'image composée éditée** (rendu du mode composé, indépendant de la
//! décomposition), à deux positions : X = 160 (pair) et X = 161 (impair).
//! La seconde éprouve le point (a) du § 2.2 de la proposition : la
//! coordonnée X d'un sprite multicolore est en pixels haute résolution, si
//! bien que le corps reste aligné sur les couches haute résolution même à
//! une abscisse impaire.

use crate::{Outcome, has, work_dir};
use sprite_core::{HwColor, LayerKind, LayerStack, Point, Project, Px, Rgba8, Size, SpriteRef};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::c64::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::process::{Command, Stdio};

/// Ordonnée du sprite (registres $D001, $D003, $D005).
const SPRITE_Y: u8 = 150;
/// Couleurs : $D025 (index 1), $D027+1 (index 2, corps), $D026 (index 3).
const MC0: u32 = 2; // rouge
const BODY: u32 = 5; // vert
const MC1: u32 = 7; // jaune
/// Couleur du contour devant (index 4, sprite 0).
const OUTLINE: u32 = 1; // blanc
/// Couleur de la couche derrière (index 5, sprite 2).
const BEHIND: u32 = 3; // cyan

/// Index de l'image composée au point (x, y) du motif de test : valide par
/// construction (une paire multicolore ne contient que sa valeur ou le
/// contour, qui est devant ; la couche de derrière n'occupe que des paires
/// sans valeur multicolore).
pub(crate) fn pattern(x: i32, y: i32) -> Px {
    let pair = x / 2;
    let m = ((pair + y) % 5) as Px; // 0 à 4 ; 4 → paire transparente
    if (x * 3 + y) % 7 == 0 {
        4
    } else if (1..=3).contains(&m) {
        m
    } else if (x + y) % 3 == 0 {
        5
    } else {
        0
    }
}

/// Projet de test : un sprite composé de trois couches (contour devant,
/// corps multicolore, couche derrière).
pub fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("c64", "hw-composite").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    pal.entries[1] = HwColor(MC0);
    pal.entries[2] = HwColor(BODY);
    pal.entries[3] = HwColor(MC1);
    pal.entries[4] = HwColor(OUTLINE);
    pal.entries[5] = HwColor(BEHIND);
    let mut p = Project::new(
        "verif-c64-compose",
        "c64",
        "hw-composite",
        pal,
        Size::new(24, 21),
        0,
    )
    .map_err(|e| e.to_string())?;
    let s = &mut p.sheets[0].sprites[0];
    s.layers = Some(LayerStack::new([
        LayerKind::C64Hires { slot: 1 },
        LayerKind::C64Multicolor,
        LayerKind::C64Hires { slot: 2 },
    ]));
    let f = &mut s.animations[0].frames[0];
    for pt in Size::new(24, 21).rect().points() {
        f.pixels.set(pt, pattern(pt.x, pt.y));
    }
    Ok(p)
}

/// Programme `.prg` : BASIC `10 SYS2061`, chargeur 6502, blocs en $2000.
///
/// `colors[n]` est la couleur `$D027+n` du sprite `n` ; `multicolor` le
/// masque `$D01C` ; `x` l'abscisse commune (bit 8 dans `$D010`).
pub fn build_prg(blocks: &[u8], colors: &[u8], multicolor: u8, x: u16) -> Vec<u8> {
    let n = colors.len();
    let mut prg: Vec<u8> = vec![0x01, 0x08]; // adresse de chargement $0801
    // Ligne BASIC : lien $080B, numéro 10, SYS (jeton $9E), "2061", fin.
    prg.extend([
        0x0B, 0x08, 0x0A, 0x00, 0x9E, b'2', b'0', b'6', b'1', 0x00, 0x00, 0x00,
    ]);
    let sta = |addr: u16| [0x8D, addr as u8, (addr >> 8) as u8]; // STA abs
    let lda = |v: u8| [0xA9, v]; // LDA #imm
    let mut code: Vec<u8> = vec![0x78]; // SEI
    let enabled = ((1u16 << n) - 1) as u8;
    for (k, &c) in colors.iter().enumerate() {
        let k16 = k as u16;
        code.extend(lda(0x80 + k as u8));
        code.extend(sta(0x07F8 + k16)); // pointeur du sprite k → $2000 + 64k
        code.extend(lda(x as u8));
        code.extend(sta(0xD000 + 2 * k16)); // X (8 bits de poids faible)
        code.extend(lda(SPRITE_Y));
        code.extend(sta(0xD001 + 2 * k16)); // Y
        code.extend(lda(c));
        code.extend(sta(0xD027 + k16)); // couleur propre
    }
    code.extend(lda(if x > 255 { enabled } else { 0 }));
    code.extend(sta(0xD010)); // bit 8 de X, commun aux couches
    code.extend(lda(0x00));
    for reg in [0xD017, 0xD01D, 0xD01B, 0xD020, 0xD021] {
        // Pas d'agrandissement, priorité sur le décor commune, bordure et
        // fond noirs.
        code.extend(sta(reg));
    }
    code.extend(lda(MC0 as u8));
    code.extend(sta(0xD025));
    code.extend(lda(MC1 as u8));
    code.extend(sta(0xD026));
    code.extend(lda(multicolor));
    code.extend(sta(0xD01C)); // couches multicolores
    code.extend(lda(enabled));
    code.extend(sta(0xD015)); // sprites 0 à n−1 activés
    let here: u16 = 0x080D + code.len() as u16;
    code.extend([0x4C, here as u8, (here >> 8) as u8]); // JMP sur place
    prg.extend(code);
    // Remplissage jusqu'à $2000 (adresse de chargement $0801 = index 2).
    let target = 2 + (0x2000 - 0x0801);
    prg.resize(target, 0);
    prg.extend_from_slice(blocks);
    prg
}

/// Code VICE (palette « Pepto », identique au profil) le plus proche, parmi
/// les candidats.
fn classify(c: Rgba8, candidates: &[u32]) -> u32 {
    candidates
        .iter()
        .copied()
        .min_by_key(|&code| PALETTE[code as usize].rgb.distance2(c))
        .unwrap_or(0)
}

/// Exécute la vérification aux deux abscisses.
pub fn run() -> Result<Outcome, String> {
    if !has("x64sc") {
        return Err("outil manquant : x64sc (VICE)".into());
    }
    let dir = work_dir("c64-composite")?;
    let mut details = Vec::new();
    let mut ok = true;
    for x in [160u16, 161] {
        let o = run_at(&dir, x)?;
        details.push(format!("— X = {x} —"));
        details.extend(o.details);
        ok &= o.ok;
    }
    Ok(Outcome {
        name: "c64-composite",
        ok,
        details,
    })
}

fn run_at(dir: &std::path::Path, x: u16) -> Result<Outcome, String> {
    let project = test_project()?;
    let (_, mode) = find_mode("c64", "hw-composite").ok_or("profil absent")?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(&project, "c64-raw", &ExportScope::Project).map_err(|e| e.to_string())?;
    let spr = files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?;
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .and_then(|f| String::from_utf8(f.bytes.clone()).ok())
        .ok_or("pas de manifeste")?;
    if spr.bytes.len() != 3 * 64 {
        return Err(format!("{} octets au lieu de 192", spr.bytes.len()));
    }
    // $D01C attendu d'après le manifeste (corps multicolore = sprite 1).
    if !manifest.contains("$D01C = %00000010") {
        return Err("manifeste : $D01C inattendu".into());
    }
    let prg = dir.join(format!("verif-compose-x{x}.prg"));
    let colors = [OUTLINE as u8, BODY as u8, BEHIND as u8];
    std::fs::write(&prg, build_prg(&spr.bytes, &colors, 0b010, x)).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("export.manifest.txt"), &manifest).map_err(|e| e.to_string())?;
    let cap = dir.join(format!("capture-vice-x{x}.png"));
    let status = crate::capture::on_display("x64sc")?
        .args([
            "-default",
            "-warp",
            "-sounddev",
            "dummy",
            "-autostartprgmode",
            "1",
            // Palette externe « Pepto » (identique au profil) sans filtre CRT.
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
    let used = [MC0, BODY, MC1, OUTLINE, BEHIND];
    let mut candidates = vec![0, 14];
    candidates.extend(used);
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for xx in 0..img.size.width {
            let Some(c) = img.get(xx, y) else { continue };
            if c != Rgba8::BLACK && used.contains(&classify(c, &candidates)) {
                bbox = Some(match bbox {
                    None => (xx, y, xx, y),
                    Some((a, b, cc, d)) => (a.min(xx), b.min(y), cc.max(xx), d.max(y)),
                });
            }
        }
    }
    let (x0, y0, x1, y1) = bbox.ok_or("sprite introuvable dans la capture")?;
    // Le motif a un pixel opaque en (0, 0) : la boîte commence à l'origine.
    let sprite = &project.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(mode, &project, sprite);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let mut compare = vec![0];
    compare.extend(used);
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..21u32 {
        for xx in 0..24u32 {
            let p = Point::new(xx as i32, y as i32);
            let want = if frame.is_opaque(p, mode.transparency) {
                ctx.codes[frame.pixels.get(p).unwrap_or(0) as usize].0
            } else {
                0 // fond noir
            };
            let got = img.get(x0 + xx, y0 + y).map(|c| classify(c, &compare));
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((xx, y, want, got));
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
        format!(
            "sprite composé 24×21 en ({x}, {SPRITE_Y}) : sprite 0 contour haute résolution devant ($D027={OUTLINE}), sprite 1 corps multicolore ($D025={MC0} $D028={BODY} $D026={MC1}, $D01C=%010), sprite 2 haute résolution derrière ($D029={BEHIND})"
        ),
        format!(
            "capture {}×{}, sprite repéré en ({x0}, {y0})–({x1}, {y1})",
            img.size.width, img.size.height
        ),
        format!("comparaison pixel par pixel avec l'image composée éditée : {mismatches} écart(s)"),
        format!("fichiers : {}", dir.display()),
    ];
    if let Some(f) = first {
        details.push(format!("premier écart (x, y, attendu, obtenu) : {f:?}"));
    }
    Ok(Outcome {
        name: "c64-composite",
        ok: mismatches == 0 && (x1 - x0 + 1) <= 24 && (y1 - y0 + 1) <= 21,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant_and_uses_every_layer() {
        let p = test_project().unwrap();
        let report = sprite_hardware::validate::validate_project(&p);
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let f = &p.sheets[0].sprites[0].animations[0].frames[0];
        for v in 0..=5 {
            assert!(f.pixels.data().contains(&v), "index {v} absent");
        }
        // Pixel opaque à l'origine (repérage de la capture).
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(4));
    }

    #[test]
    fn prg_layout() {
        let prg = build_prg(&[0xAA; 192], &[1, 5, 3], 0b010, 161);
        assert_eq!(&prg[0..2], &[0x01, 0x08]);
        assert_eq!(prg[2 + 0x080D - 0x0801], 0x78); // SEI à 2061
        assert_eq!(prg.len(), 2 + (0x2000 - 0x0801) + 192);
        // Premier pointeur : LDA #$80 / STA $07F8.
        let code = &prg[2 + 0x080D - 0x0801..];
        assert_eq!(&code[1..6], &[0xA9, 0x80, 0x8D, 0xF8, 0x07]);
    }
}
