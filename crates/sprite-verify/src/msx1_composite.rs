//! Vérification MSX1 : sprites **composés** (`msx1/hw-composite`, ADR-056),
//! plans monochromes superposés du TMS9918A, dans **msxec** (`-m0`) et
//! **openMSX** (C-BIOS MSX1).
//!
//! Quatre cas :
//!
//! 1. **Cartouche d'exemple** (`msx1-rom` en mode composé, la cartouche
//!    fournie à l'utilisateur, assemblée par sjasmplus) : un objet de trois
//!    plans et un objet de deux plans dans un ordre de pile permuté. L'écran
//!    capturé est comparé pixel par pixel à **l'image composée éditée**
//!    (couleurs effectives de chaque index, indépendamment de la
//!    décomposition), aux positions de [`composite_rom_layout`].
//! 2. **Limite de 4 sprites par ligne** (motifs `msx1-patterns`, table
//!    d'attributs écrite ici) : l'objet de trois plans A en (40, 100), dont
//!    les plans n'ont des pixels que sur leurs **8 premières lignes**, et
//!    l'objet de deux plans B en (48, 108), plans 3 et 4. Sur les lignes 108
//!    à 115, cinq sprites couvrent la ligne alors que A n'y a aucun pixel :
//!    l'écran attendu suit la règle retenue par l'éditeur (un sprite compte
//!    sur toute sa plage verticale, motif vide compris ; seuls les 4 premiers
//!    sont affichés). Le rapport donne aussi le nombre de pixels où la règle
//!    concurrente (« seuls les sprites dont la ligne de motif a des pixels
//!    comptent ») donnerait un autre écran : le cas départage bien les deux
//!    règles. Les lignes en surcharge doivent être celles du diagnostic
//!    `scene.per-line` de la scène équivalente.
//! 3. **Grille × couches** (ADR-074, cartouche `msx1-rom` exportée) : un
//!    carré de 32×32 sur un plan (4 tuiles de 16×16), une bande de 64×16 sur
//!    un plan (4 sprites sur chacune de ses lignes) et un objet de 32×16 dont
//!    les plans de couleurs différentes occupent des zones différentes (plan
//!    1 à gauche, plan 2 à droite, plan 3 derrière, à cheval sur les deux
//!    tuiles : 4 sprites par ligne). L'écran est comparé pixel par pixel aux
//!    images composées éditées, aux positions de [`grid_rom_layout`].
//! 4. **Octet Y = 208 (&D0)** (motifs `msx1-patterns` de la bande, table
//!    écrite ici) : quatre sprites visibles numérotés après un sprite dont
//!    l'octet Y vaut 208 (ligne du haut 209, hors écran) ; l'écran attendu
//!    est vide (la valeur arrête la lecture de la table, MSX2 Technical
//!    Handbook, ch. 4, § 5.2.2). Contre-épreuve : avec l'octet Y 209, les
//!    quatre sprites sont affichés. C'est la règle du diagnostic
//!    `scene.tms-y208` et de la substitution 208 → 209 du BASIC.

use crate::msxemu::{MsxEmu, capture};
use crate::{Outcome, work_dir};
use sprite_core::{
    HwColor, LayerKind, LayerStack, Placement, Point, Project, Px, Rgba8, Scene, Size, Sprite,
};
use sprite_formats::asm::{MsxSprite, msx1_example_rom};
use sprite_formats::export::{ExportScope, composite_rom_layout, grid_rom_layout, run_export};
use sprite_formats::native::msx1::decode_pattern;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::msx1::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

/// Couleur de fond du cas 2 (bleu foncé).
const BACKDROP: u32 = 4;
/// Couleur de fond de la cartouche d'exemple exportée (noir).
const ROM_BACKDROP: u32 = 1;
/// Positions du cas 2 : objet A (3 plans) puis objet B (2 plans).
const A_AT: (u8, u8) = (40, 100);
const B_AT: (u8, u8) = (48, 108);

/// Index de l'objet A au point (x, y) : trois plans, pixels sur les huit
/// premières lignes seulement (index 0 à 3).
fn pattern_a(x: i32, y: i32, rows: i32) -> Px {
    if y >= rows {
        return 0;
    }
    match (x * 5 + y * 3) % 7 {
        0 | 1 => 1,
        2 | 3 => 2,
        4 => 3,
        _ => 0,
    }
}

/// Index de l'objet B au point (x, y) : deux plans sur toutes les lignes ;
/// le plan 2 a des pixels sur chaque ligne.
fn pattern_b(x: i32, y: i32) -> Px {
    match (x + 2 * y) % 5 {
        0 | 1 => 2,
        2 => 1,
        _ => 0,
    }
}

/// Projet de test : objet A de trois plans (`a_rows` premières lignes
/// peintes), objet B de deux plans (pile `b_stack`).
pub fn test_project(a_rows: i32, b_stack: [u8; 2]) -> Result<Project, String> {
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    // Plans 1 à 3 : rouge moyen, vert clair, blanc.
    for (i, c) in [(1, 8), (2, 3), (3, 15)] {
        pal.entries[i] = HwColor(c);
    }
    let mut p = Project::new(
        "verif-msx1-compose",
        "msx1",
        "hw-composite",
        pal,
        Size::new(16, 16),
        0,
    )
    .map_err(|e| e.to_string())?;
    let mut b = Sprite::new("b", Size::new(16, 16), 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    // Couleur propre du plan 1 de B : jaune foncé.
    b.own_colors.insert(1, HwColor(10));
    p.sheets[0].sprites.push(b);
    let a = &mut p.sheets[0].sprites[0];
    a.name = "a".into();
    a.layers = Some(LayerStack::new(
        (1..=3).map(|slot| LayerKind::TmsPlane { slot }),
    ));
    for pt in Size::new(16, 16).rect().points() {
        a.animations[0].frames[0]
            .pixels
            .set(pt, pattern_a(pt.x, pt.y, a_rows));
    }
    let b = &mut p.sheets[0].sprites[1];
    b.layers = Some(LayerStack::new(
        b_stack.map(|slot| LayerKind::TmsPlane { slot }),
    ));
    for pt in Size::new(16, 16).rect().points() {
        b.animations[0].frames[0]
            .pixels
            .set(pt, pattern_b(pt.x, pt.y));
    }
    Ok(p)
}

/// Projet de grille × couches (cas 3 et 4, et `msx-basic-composite`) :
/// « carre » 32×32 sur le plan 2, « bande » 64×16 sur le plan 1, « zones »
/// 32×16 de trois plans (plan 1 sur la tuile de gauche, plan 2 sur celle de
/// droite, plan 3 derrière, à cheval sur les deux). Tuiles de 16×16
/// partout (taille globale des sprites).
pub fn grid_project() -> Result<Project, String> {
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, c) in [(1, 8), (2, 3), (3, 15)] {
        pal.entries[i] = HwColor(c);
    }
    let mut p = Project::new(
        "verif-msx1-grille",
        "msx1",
        "hw-composite",
        pal,
        Size::new(32, 32),
        0,
    )
    .map_err(|e| e.to_string())?;
    type Paint = fn(i32, i32) -> Px;
    let objects: [(&str, Size, &[u8], Paint); 3] = [
        ("carre", Size::new(32, 32), &[2], |x, y| {
            // Contour et diagonale : les quatre tuiles sont occupées.
            Px::from(x == 0 || y == 0 || x == 31 || y == 31 || x == y || (x + y) % 7 == 0) * 2
        }),
        ("bande", Size::new(64, 16), &[1], |x, y| {
            Px::from((x * 3 + y * 5) % 4 < 2)
        }),
        ("zones", Size::new(32, 16), &[1, 2, 3], |x, y| {
            if (12..20).contains(&x) && (4..12).contains(&y) && (x + y) % 2 == 0 {
                3
            } else if x < 12 && (x + y) % 3 == 0 {
                1
            } else if x >= 20 && (x * y) % 5 < 2 {
                2
            } else {
                0
            }
        }),
    ];
    p.sheets[0].sprites.clear();
    for (name, size, slots, paint) in objects {
        let mut s = Sprite::new(name, size, 0).map_err(|e| e.to_string())?;
        s.id = p.next_sprite_id();
        s.layers = Some(LayerStack::new(
            slots.iter().map(|&slot| LayerKind::TmsPlane { slot }),
        ));
        for pt in size.rect().points() {
            s.animations[0].frames[0].pixels.set(pt, paint(pt.x, pt.y));
        }
        p.sheets[0].sprites.push(s);
    }
    Ok(p)
}

/// Code TMS9918 le plus proche parmi les candidats.
fn classify(c: Rgba8, candidates: &[u32]) -> u32 {
    candidates
        .iter()
        .copied()
        .min_by_key(|&k| PALETTE[k as usize].rgb.distance2(c))
        .unwrap_or(0)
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

/// Compare une capture à l'écran attendu (codes TMS9918) ; retourne le
/// nombre d'écarts et le premier.
fn compare(
    shot: &crate::msxemu::Shot,
    screen: &[u32],
    candidates: &[u32],
) -> (usize, Option<Mismatch>) {
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            let got = shot.get(x, y).map(|c| classify(c, candidates));
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    (mismatches, first)
}

/// Exécute les deux cas dans les émulateurs disponibles.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let emus = MsxEmu::available();
    if emus.is_empty() {
        return Err("aucun émulateur MSX (msxec ou openmsx)".into());
    }
    let dir = work_dir("msx1-composite")?;
    let mut details = Vec::new();
    let mut ok = true;
    let rom_dir = dir.join("exemple");
    std::fs::create_dir_all(&rom_dir).map_err(|e| e.to_string())?;
    details.push("— cas 1 : cartouche d'exemple msx1-rom (mode composé) —".into());
    ok &= example_rom(&rom_dir, &emus, &mut details)?;
    let line_dir = dir.join("limite");
    std::fs::create_dir_all(&line_dir).map_err(|e| e.to_string())?;
    details.push("— cas 2 : limite de 4 sprites par ligne —".into());
    ok &= line_limit(&line_dir, &emus, &mut details)?;
    let grid_dir = dir.join("grille");
    std::fs::create_dir_all(&grid_dir).map_err(|e| e.to_string())?;
    details.push("— cas 3 : grille × couches, cartouche d'exemple msx1-rom —".into());
    ok &= grid_rom(&grid_dir, &emus, &mut details)?;
    details.push("— cas 4 : octet Y = 208 (&D0) dans la table d'attributs —".into());
    for (y_byte, tag) in [(208u8, "y208"), (209, "y209")] {
        let d = dir.join(tag);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        ok &= y_terminator(&d, &emus, y_byte, &mut details)?;
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "msx1-composite",
        ok,
        details,
    })
}

/// Cas 1 : la cartouche exportée affiche les images composées éditées.
fn example_rom(dir: &Path, emus: &[MsxEmu], details: &mut Vec<String>) -> Result<bool, String> {
    let project = test_project(16, [2, 1])?;
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(&project, "msx1-rom", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir, "exemple.asm")?;
    let planes: Vec<usize> = project
        .sprites()
        .map(|(_, s)| s.layers.as_ref().map_or(1, LayerStack::len))
        .collect();
    let layout = composite_rom_layout(&planes, 16, 4);
    if layout.len() != 2 {
        return Err(format!("disposition inattendue : {layout:?}"));
    }
    let mut screen = vec![ROM_BACKDROP; 256 * 192];
    let mut used = vec![ROM_BACKDROP];
    for ((_, sprite), &(x, y)) in project.sprites().zip(&layout) {
        let ctx = ColorContext::for_sprite(mode, &project, sprite);
        let frame = &sprite.animations[0].frames[0];
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0);
            if v != 0 {
                let code = ctx.codes[v as usize].0;
                used.push(code);
                let (sx, sy) = (u32::from(x) + p.x as u32, u32::from(y) + p.y as u32);
                screen[(sy * 256 + sx) as usize] = code;
            }
        }
    }
    used.sort_unstable();
    used.dedup();
    details.push(format!(
        "objets : A (plans 1, 2, 3) en {:?}, B (pile plan 2, plan 1) en {:?} ; couleurs utilisées {used:?}, fond {ROM_BACKDROP}",
        layout[0], layout[1]
    ));
    let mut ok = true;
    for &emu in emus {
        let shot = capture(emu, dir, "exemple.rom", false)?;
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
    Ok(ok)
}

/// Écran attendu des images composées éditées de `project` (frame 0), le
/// haut de chaque objet à la position donnée, sur le fond `backdrop` ;
/// renvoie aussi les couleurs employées.
pub(crate) fn composed_screen(
    project: &Project,
    positions: &[(u8, u8)],
    backdrop: u32,
) -> Result<(Vec<u32>, Vec<u32>), String> {
    let (_, mode) = find_mode(&project.machine, &project.mode).ok_or("profil absent")?;
    let mut screen = vec![backdrop; 256 * 192];
    let mut used = vec![backdrop];
    for ((_, sprite), &(x, y)) in project.sprites().zip(positions) {
        let ctx = ColorContext::for_sprite(mode, project, sprite);
        let frame = &sprite.animations[0].frames[0];
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0);
            let (sx, sy) = (u32::from(x) + p.x as u32, u32::from(y) + p.y as u32);
            if v != 0 && sx < 256 && sy < 192 {
                let code = ctx.codes[v as usize].0;
                used.push(code);
                screen[(sy * 256 + sx) as usize] = code;
            }
        }
    }
    used.sort_unstable();
    used.dedup();
    Ok((screen, used))
}

/// Cas 3 : la cartouche exportée d'une grille × couches affiche les images
/// composées éditées.
fn grid_rom(dir: &Path, emus: &[MsxEmu], details: &mut Vec<String>) -> Result<bool, String> {
    let project = grid_project()?;
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(&project, "msx1-rom", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    assemble(dir, "exemple.asm")?;
    let objects: Vec<(u32, Vec<usize>, usize)> = project
        .sprites()
        .map(|(_, s)| {
            (
                s.size.width,
                sprite_hardware::compose::channels_per_row(mode, s),
                sprite_hardware::compose::channels(mode, s),
            )
        })
        .collect();
    let layout = grid_rom_layout(&objects, 4);
    if layout.len() != objects.len() {
        return Err(format!("disposition inattendue : {layout:?}"));
    }
    let (screen, used) = composed_screen(&project, &layout, ROM_BACKDROP)?;
    let counts: Vec<usize> = objects.iter().map(|o| o.2).collect();
    details.push(format!(
        "objets : carre 32×32 (1 plan), bande 64×16 (1 plan), zones 32×16 (3 plans) en {layout:?} ; sprites matériels {counts:?} ; couleurs {used:?}, fond {ROM_BACKDROP}"
    ));
    let mut ok = true;
    for &emu in emus {
        let shot = capture(emu, dir, "exemple.rom", false)?;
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
    Ok(ok)
}

/// Cas 4 : sprite 0 d'octet Y `y_byte` (hors écran), puis les quatre tuiles
/// de la bande en (40, 80). Avec 208, l'écran attendu est vide.
fn y_terminator(
    dir: &Path,
    emus: &[MsxEmu],
    y_byte: u8,
    details: &mut Vec<String>,
) -> Result<bool, String> {
    let mut project = grid_project()?;
    // La bande seule : 4 tuiles de 16×16, motifs 0, 4, 8, 12.
    project.sheets[0].sprites.retain(|s| s.name == "bande");
    let files =
        run_export(&project, "msx1-patterns", &ExportScope::Project).map_err(|e| e.to_string())?;
    let pat = &files
        .iter()
        .find(|f| f.name.ends_with(".pat"))
        .ok_or("pas de .pat")?
        .bytes;
    if pat.len() != 4 * 32 {
        return Err(format!("{} octets de motifs au lieu de 128", pat.len()));
    }
    std::fs::write(dir.join("motifs.pat"), pat).map_err(|e| e.to_string())?;
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let colour = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]).codes[1].0;
    // `msx1_example_rom` écrit l'octet Y = ligne − 1.
    let mut sprites: Vec<MsxSprite> = vec![(100, y_byte.wrapping_add(1), 0, colour as u8)];
    for c in 0..4u8 {
        sprites.push((40 + 16 * c, 80, 4 * c, colour as u8));
    }
    std::fs::write(
        dir.join("verif.asm"),
        msx1_example_rom("motifs.pat", "verif.rom", true, BACKDROP as u8, &sprites),
    )
    .map_err(|e| e.to_string())?;
    assemble(dir, "verif.asm")?;
    let (shown, _) = composed_screen(&project, &[(40, 80)], BACKDROP)?;
    let screen = if y_byte == 208 {
        vec![BACKDROP; 256 * 192]
    } else {
        shown
    };
    let candidates = [BACKDROP.min(colour), BACKDROP.max(colour)];
    let mut ok = true;
    details.push(format!(
        "sprite 0 d'octet Y {y_byte} (&{y_byte:02X}) en x = 100, puis 4 sprites (bande 64×16) en (40, 80) : attendu {}",
        if y_byte == 208 {
            "aucun sprite affiché"
        } else {
            "la bande affichée"
        }
    ));
    for &emu in emus {
        let shot = capture(emu, dir, "verif.rom", false)?;
        let (mismatches, first) = compare(&shot, &screen, &candidates);
        ok &= mismatches == 0;
        details.push(format!(
            "  {} : {mismatches} pixel(s) différent(s)",
            shot.label
        ));
        if let Some(f) = first {
            details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
        }
    }
    Ok(ok)
}

/// Plan placé : position, motif 16×16 (bits) et couleur.
struct Plane {
    x: i32,
    y: i32,
    bits: Vec<u32>,
    colour: u32,
}

/// Écran attendu : sur chaque ligne, seuls les 4 premiers plans **retenus**
/// par `counts` (plan, ligne du motif) sont affichés, le premier devant.
fn expected(planes: &[Plane], counts: impl Fn(&Plane, i32) -> bool) -> Vec<u32> {
    let mut screen = vec![BACKDROP; 256 * 192];
    for y in 0..192i32 {
        let active: Vec<&Plane> = planes
            .iter()
            .filter(|p| y >= p.y && y < p.y + 16 && counts(p, y - p.y))
            .take(4)
            .collect();
        for p in active.iter().rev() {
            let row = y - p.y;
            for dx in 0..16 {
                if p.bits[(row * 16 + dx) as usize] == 1 {
                    let x = p.x + dx;
                    if (0..256).contains(&x) {
                        screen[(y * 256 + x) as usize] = p.colour;
                    }
                }
            }
        }
    }
    screen
}

/// Cas 2 : cinq sprites sur les lignes 108 à 115, dont trois sans pixels.
fn line_limit(dir: &Path, emus: &[MsxEmu], details: &mut Vec<String>) -> Result<bool, String> {
    let mut project = test_project(8, [1, 2])?;
    let (_, mode) = find_mode("msx1", "hw-composite").ok_or("profil absent")?;
    let files =
        run_export(&project, "msx1-patterns", &ExportScope::Project).map_err(|e| e.to_string())?;
    let pat = &files
        .iter()
        .find(|f| f.name.ends_with(".pat"))
        .ok_or("pas de .pat")?
        .bytes;
    if pat.len() != 5 * 32 {
        return Err(format!("{} octets de motifs au lieu de 160", pat.len()));
    }
    std::fs::write(dir.join("motifs.pat"), pat).map_err(|e| e.to_string())?;
    // Plans dans l'ordre des motifs exportés : A (3), puis B (2).
    let mut sprites: Vec<MsxSprite> = Vec::new();
    let mut planes = Vec::new();
    let mut k = 0usize;
    for ((_, sprite), at) in project.sprites().zip([A_AT, B_AT]) {
        let ctx = ColorContext::for_sprite(mode, &project, sprite);
        let stack = sprite.layers.clone().ok_or("pile absente")?;
        for layer in &stack.layers {
            let index = layer.kind.indices()[0] as usize;
            let colour = ctx.codes[index].0;
            let (_, bits) = decode_pattern(&pat[k * 32..k * 32 + 32]).map_err(|e| e.to_string())?;
            sprites.push((at.0, at.1, (k * 4) as u8, colour as u8));
            planes.push(Plane {
                x: i32::from(at.0),
                y: i32::from(at.1),
                bits,
                colour,
            });
            k += 1;
        }
    }
    std::fs::write(
        dir.join("verif.asm"),
        msx1_example_rom("motifs.pat", "verif.rom", true, BACKDROP as u8, &sprites),
    )
    .map_err(|e| e.to_string())?;
    assemble(dir, "verif.asm")?;
    // Règle retenue : plage verticale ; règle concurrente : ligne de motif
    // non vide.
    let screen = expected(&planes, |_, _| true);
    let alternative = expected(&planes, |p, row| {
        (0..16).any(|dx| p.bits[(row * 16 + dx) as usize] == 1)
    });
    let discriminating = screen
        .iter()
        .zip(&alternative)
        .filter(|(a, b)| a != b)
        .count();
    // Lignes en surcharge selon la validation de scène de l'éditeur.
    let mut scene = Scene::new("limite", Size::new(256, 192));
    for (i, at) in [A_AT, B_AT].into_iter().enumerate() {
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
    // Lignes où la limite change l'écran (par rapport à un VDP sans limite).
    let unlimited = {
        let mut s = vec![BACKDROP; 256 * 192];
        for p in planes.iter().rev() {
            for row in 0..16 {
                for dx in 0..16 {
                    if p.bits[(row * 16 + dx) as usize] == 1 {
                        s[((p.y + row) * 256 + p.x + dx) as usize] = p.colour;
                    }
                }
            }
        }
        s
    };
    let differing_rows: Vec<i32> = (0..192)
        .filter(|&y| {
            (0..256).any(|x| screen[(y * 256 + x) as usize] != unlimited[(y * 256 + x) as usize])
        })
        .collect();
    let scene_ok = match (overloaded, differing_rows.first(), differing_rows.last()) {
        (Some(r), Some(&a), Some(&b)) => r.y <= a && b < r.y + r.height as i32,
        _ => false,
    };
    details.push(format!(
        "A (3 plans, pixels sur les lignes 0 à 7 du motif) en {A_AT:?}, B (2 plans) en {B_AT:?} : 5 sprites sur les lignes 108 à 115"
    ));
    details.push(format!(
        "validation de scène : scene.per-line sur {overloaded:?} ; lignes où le 5e plan disparaît : {}–{} ; cohérent : {scene_ok}",
        differing_rows.first().copied().unwrap_or(-1),
        differing_rows.last().copied().unwrap_or(-1)
    ));
    details.push(format!(
        "règle « motif vide compris » ↔ règle « seules les lignes de motif non vides comptent » : {discriminating} pixel(s) d'écart (cas discriminant)"
    ));
    let mut candidates: Vec<u32> = planes.iter().map(|p| p.colour).collect();
    candidates.push(BACKDROP);
    candidates.sort_unstable();
    candidates.dedup();
    let mut ok = scene_ok && discriminating > 0;
    for &emu in emus {
        let shot = capture(emu, dir, "verif.rom", false)?;
        let (mismatches, first) = compare(&shot, &screen, &candidates);
        let (alt, _) = compare(&shot, &alternative, &candidates);
        ok &= mismatches == 0;
        details.push(format!("émulateur : {}", shot.label));
        details.push(format!(
            "  écran ↔ règle retenue (plage verticale) : {mismatches} pixel(s) différent(s) ; ↔ règle concurrente : {alt}"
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
    fn test_projects_are_compliant_and_use_every_plane() {
        for (rows, stack) in [(16, [2, 1]), (8, [1, 2])] {
            let p = test_project(rows, stack).unwrap();
            let report = sprite_hardware::validate::validate_project(&p);
            assert!(!report.has_errors(), "{:?}", report.diagnostics);
            let a = &p.sheets[0].sprites[0].animations[0].frames[0];
            for v in 0..=3 {
                assert!(a.pixels.data().contains(&v), "index {v} absent");
            }
            let b = &p.sheets[0].sprites[1].animations[0].frames[0];
            // Le plan 2 de B a des pixels sur chaque ligne.
            for y in 0..16 {
                assert!((0..16).any(|x| b.pixels.get(Point::new(x, y)) == Some(2)));
            }
        }
        // Grille : conforme, 4 + 4 + 4 sprites matériels, 4 par ligne au plus.
        let g = grid_project().unwrap();
        let report = sprite_hardware::validate::validate_project(&g);
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        for (_, s) in g.sprites() {
            assert_eq!(sprite_hardware::compose::channels(mode, s), 4, "{}", s.name);
            let rows = sprite_hardware::compose::channels_per_row(mode, s);
            assert!(rows.iter().all(|&n| n <= 4), "{} : {rows:?}", s.name);
        }
        // Objet A du cas 2 : lignes 8 à 15 vides.
        let p = test_project(8, [1, 2]).unwrap();
        let a = &p.sheets[0].sprites[0].animations[0].frames[0];
        assert!((8..16).all(|y| (0..16).all(|x| a.pixels.get(Point::new(x, y)) == Some(0))));
    }
}
