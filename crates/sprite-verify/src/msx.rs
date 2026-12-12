//! Vérification MSX1 (TMS9918) : `msx1-patterns` dans l'émulateur
//! **msxec** (modèle MSX de 1983, `-m0`) et **openMSX** (C-BIOS MSX1).
//!
//! Une cartouche d'exemple (sjasmplus) programme le VDP en Graphic 1,
//! sprites 16×16, copie les motifs exportés et place trois sprites de deux
//! couleurs, dont deux qui se chevauchent (le sprite de plus petit numéro
//! est devant). Capture de l'écran : voir [`crate::msxemu`].
//!
//! La cible comprend aussi deux cas Graphic II (SCREEN 2) : cartouches
//! `msx1-g2-rom` exportées, voir [`crate::msx1_g2`] (ADR-079).

use crate::msxemu::{MsxEmu, capture};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, Sprite, SpriteRef, Transparency};
use sprite_formats::asm::{MsxSprite, msx1_example_rom};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::msx1::decode_pattern;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::msx1::PALETTE;
use std::process::Command;

const BACKDROP: u8 = 4;
const COLOURS: [u32; 2] = [8, 3]; // rouge moyen, vert clair

/// Projet de test : deux sprites 16×16 de couleurs propres différentes.
pub fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("msx1", "hw-sprite").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-msx1",
        "msx1",
        "hw-sprite",
        default_palette(mode),
        Size::new(16, 16),
        0,
    )
    .map_err(|e| e.to_string())?;
    let mut b = Sprite::new("b", Size::new(16, 16), 0).map_err(|e| e.to_string())?;
    b.id = p.next_sprite_id();
    p.sheets[0].sprites.push(b);
    for (i, colour) in COLOURS.iter().enumerate() {
        let s = &mut p.sheets[0].sprites[i];
        s.own_colors.insert(1, HwColor(*colour));
        let f = &mut s.animations[0].frames[0];
        for pt in Size::new(16, 16).rect().points() {
            let on = if i == 0 {
                (pt.x * pt.y + pt.x) % 3 != 0
            } else {
                (pt.x + 2 * pt.y) % 4 < 2
            };
            if on {
                f.paint(pt, Ink::Color(1), Transparency::Index(0));
            }
        }
    }
    Ok(p)
}

fn classify(c: Rgba8, candidates: &[u32]) -> u32 {
    candidates
        .iter()
        .copied()
        .min_by_key(|&k| PALETTE[k as usize].rgb.distance2(c))
        .unwrap_or(0)
}

/// Exécute la vérification MSX1.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    let dir = work_dir("msx1")?;
    let project = test_project()?;
    let files =
        run_export(&project, "msx1-patterns", &ExportScope::Project).map_err(|e| e.to_string())?;
    let pat = &files
        .iter()
        .find(|f| f.name.ends_with(".pat"))
        .ok_or("pas de .pat")?
        .bytes;
    std::fs::write(dir.join("motifs.pat"), pat).map_err(|e| e.to_string())?;
    // Sprites : (x, y, motif, couleur) ; le premier est devant.
    let sprites: Vec<MsxSprite> = vec![
        (40, 30, 0, COLOURS[0] as u8),
        (48, 38, 4, COLOURS[1] as u8),
        (180, 120, 0, COLOURS[1] as u8),
    ];
    std::fs::write(
        dir.join("verif.asm"),
        msx1_example_rom("motifs.pat", "verif.rom", true, BACKDROP, &sprites),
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
    // Écran attendu : fond R7, sprites du dernier au premier (le premier devant).
    let mut screen = vec![BACKDROP as u32; 256 * 192];
    for &(x, y, patn, col) in sprites.iter().rev() {
        let start = patn as usize * 8;
        let (size, bits) = decode_pattern(&pat[start..start + 32]).map_err(|e| e.to_string())?;
        for p in size.rect().points() {
            if bits[(p.y as u32 * size.width + p.x as u32) as usize] == 1 {
                let (sx, sy) = (x as i32 + p.x, y as i32 + p.y);
                if (0..256).contains(&sx) && (0..192).contains(&sy) {
                    screen[(sy * 256 + sx) as usize] = col as u32;
                }
            }
        }
    }
    // Contrôle « dessin = motif exporté » pour le premier sprite.
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let mut drawing = 0;
    for p in Size::new(16, 16).rect().points() {
        let opaque = frame.is_opaque(p, Transparency::Index(0));
        let shown = screen[((30 + p.y) * 256 + 40 + p.x) as usize] == COLOURS[0];
        if opaque != shown {
            drawing += 1;
        }
    }
    let candidates = [BACKDROP as u32, COLOURS[0], COLOURS[1]];
    let mut details = vec![
        "— cas 1 : hw-sprite, motifs msx1-patterns —".into(),
        format!("3 sprites 16×16 (x, y, motif, couleur) : {sprites:?} ; fond {BACKDROP}"),
        format!("contrôle dessin ↔ motif exporté : {drawing} écart(s)"),
    ];
    let mut ok = drawing == 0;
    let emus = MsxEmu::available();
    if emus.is_empty() {
        return Err("aucun émulateur MSX (msxec ou openmsx)".into());
    }
    for &emu in &emus {
        let shot = capture(emu, &dir, "verif.rom", false)?;
        let mut mismatches = 0;
        let mut first = None;
        for y in 0..192u32 {
            for x in 0..256u32 {
                let want = screen[(y * 256 + x) as usize];
                let got = shot.get(x, y).map(|c| classify(c, &candidates));
                if got != Some(want) {
                    mismatches += 1;
                    first.get_or_insert((x, y, want, got));
                }
            }
        }
        ok &= mismatches == 0;
        details.push(format!("émulateur : {}", shot.label));
        details.push(format!(
            "  écran ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)"
        ));
        if let Some(f) = first {
            details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
        }
    }
    // Graphic II logiciel (SCREEN 2, ADR-079) : cartouches msx1-g2-rom.
    ok &= crate::msx1_g2::cases(&dir, &emus, &mut details)?;
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "msx1",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_project_is_compliant() {
        let p = super::test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
    }
}

/// Vérification MSX2 (V9938, sprites mode 2) : `msx2-sprites` dans msxec
/// (`-m1`) et openMSX (C-BIOS MSX2), cartouche en Graphic 4 (SCREEN 5, 192 lignes).
pub mod msx2 {
    use crate::msxemu::{MsxEmu, Shot, capture, capture_openmsx};
    use crate::{Outcome, work_dir};
    use sprite_core::{HwColor, Ink, Project, Rgba8, Size, Sprite, SpriteRef, Transparency};
    use sprite_formats::asm::msx2_example_rom;
    use sprite_formats::export::{ExportScope, run_export};
    use sprite_formats::native::msx2::decode;
    use sprite_hardware::model::{PhysicalPalette, default_palette};
    use sprite_hardware::{ColorContext, find_mode};
    use std::path::Path;
    use std::process::Command;

    const BACKDROP: u8 = 4;

    /// Exécute la cartouche `rom` de `dir` sur `machine` (`msx2` : msxec et
    /// openMSX C-BIOS MSX2 ; `msx2plus` : openMSX C-BIOS MSX2+ ;
    /// `msx-turbo-r` : openMSX Panasonic FS-A1GT ou FS-A1ST, ROM système
    /// requises) et renvoie les captures. `tag` distingue les fichiers.
    pub(crate) fn shots(
        dir: &Path,
        rom: &str,
        machine: &str,
        tag: &str,
    ) -> Result<Vec<Shot>, String> {
        match machine {
            "msx2" => MsxEmu::available()
                .into_iter()
                .map(|emu| capture(emu, dir, rom, true))
                .collect(),
            "msx2plus" => Ok(vec![capture_openmsx(
                dir,
                rom,
                "C-BIOS_MSX2+",
                &format!("openmsx-{tag}"),
                6,
                None,
            )?]),
            "msx-turbo-r" => {
                let (m, roms) = crate::msx2plus::turbo_r_machine()?;
                // Logo et initialisation du BIOS turbo R plus longs.
                Ok(vec![capture_openmsx(
                    dir,
                    rom,
                    &m,
                    &format!("openmsx-{tag}"),
                    15,
                    Some(&roms),
                )?])
            }
            other => Err(format!("machine MSX inattendue : {other}")),
        }
    }

    /// Projet de test pour `machine` (`msx2`, `msx2plus` ou `msx-turbo-r`,
    /// même mode `hw-sprite-m2`) : deux sprites 16×16, une couleur
    /// différente par ligne.
    pub fn test_project_for(machine: &str) -> Result<Project, String> {
        let (_, mode) = find_mode(machine, "hw-sprite-m2").ok_or("profil absent")?;
        let mut p = Project::new(
            "verif-msx2",
            machine,
            "hw-sprite-m2",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .map_err(|e| e.to_string())?;
        // Entrées personnalisées pour tester l'écriture de la palette.
        p.palettes[0].entries[13] = HwColor(7 << 6 | 2 << 3);
        p.palettes[0].entries[14] = HwColor(1 << 6 | 7 << 3 | 6);
        let mut b = Sprite::new("b", Size::new(16, 16), 0).map_err(|e| e.to_string())?;
        b.id = p.next_sprite_id();
        p.sheets[0].sprites.push(b);
        for i in 0..2usize {
            let f = &mut p.sheets[0].sprites[i].animations[0].frames[0];
            for pt in Size::new(16, 16).rect().points() {
                let colour = if i == 0 {
                    2 + (pt.y as u32 % 13)
                } else {
                    15 - (pt.y as u32 % 6)
                };
                if (pt.x * 3 + pt.y + i as i32) % 4 != 0 {
                    f.paint(pt, Ink::Color(colour), Transparency::Index(0));
                }
            }
        }
        Ok(p)
    }

    /// Exécute la vérification MSX2.
    pub fn run() -> Result<Outcome, String> {
        run_machine("msx2", "msx2")
    }

    /// Vérification des sprites matériels sur `machine` (voir [`shots`]),
    /// fichiers dans `target/verify/<name>`.
    ///
    /// # Erreurs
    /// Outils ou ROM système manquants, échec de l'émulateur.
    pub fn run_machine(machine: &str, name: &'static str) -> Result<Outcome, String> {
        if !crate::has("sjasmplus") {
            return Err("outil manquant : sjasmplus".into());
        }
        let dir = work_dir(name)?;
        let project = test_project_for(machine)?;
        let (_, mode) = find_mode(machine, "hw-sprite-m2").ok_or("profil absent")?;
        let files = run_export(&project, "msx2-sprites", &ExportScope::Project)
            .map_err(|e| e.to_string())?;
        let get = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .map(|f| f.bytes.clone())
                .ok_or(format!("pas de {ext}"))
        };
        let (pat, col, pal) = (get(".pat")?, get(".col")?, get(".pal")?);
        for (n, b) in [("s.pat", &pat), ("s.col", &col), ("s.pal", &pal)] {
            std::fs::write(dir.join(n), b).map_err(|e| e.to_string())?;
        }
        // (x, y, numéro de motif) : sprite 0, sprite 1 qui le chevauche, sprite 0 à nouveau.
        let placed: [(u8, u8, u8, usize); 3] = [(40, 30, 0, 0), (48, 38, 4, 1), (180, 120, 0, 0)];
        let sprites: Vec<(u8, u8, u8)> = placed.iter().map(|&(x, y, p, _)| (x, y, p)).collect();
        // La table de couleurs suit l'ordre des plans : on la reconstruit.
        let mut col_planes = Vec::new();
        for &(_, _, _, src) in &placed {
            col_planes.extend_from_slice(&col[src * 16..src * 16 + 16]);
        }
        std::fs::write(dir.join("s-plans.col"), &col_planes).map_err(|e| e.to_string())?;
        std::fs::write(
            dir.join("verif.asm"),
            msx2_example_rom(
                "s.pat",
                "s-plans.col",
                "s.pal",
                "verif.rom",
                BACKDROP,
                &sprites,
            ),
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
        let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
        let phys = PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 3,
        };
        let rgb = |idx: u32| {
            ctx.codes
                .get(idx as usize)
                .and_then(|c| phys.to_rgba(*c))
                .unwrap_or(Rgba8::BLACK)
        };
        // Écran attendu (index de palette).
        let mut screen = vec![BACKDROP as u32; 256 * 192];
        for (plane, &(x, y, patn, _)) in placed.iter().enumerate().rev() {
            let start = patn as usize * 8;
            let colours: [u8; 16] = col_planes[plane * 16..plane * 16 + 16]
                .try_into()
                .map_err(|_| "couleurs")?;
            let idx = decode(&pat[start..start + 32], &colours).map_err(|e| e.to_string())?;
            for (i, &v) in idx.iter().enumerate() {
                let (px, py) = ((i % 16) as u32, (i / 16) as u32);
                if v != 0 {
                    let (sx, sy) = (x as u32 + px, y as u32 + py);
                    if sx < 256 && sy < 192 {
                        screen[(sy * 256 + sx) as usize] = v;
                    }
                }
            }
        }
        // Contrôle « dessin = données » pour le sprite 0 en (40, 30).
        let frame = project
            .frame(SpriteRef::new(0, 0).anim(0).frame(0))
            .map_err(|e| e.to_string())?;
        let mut drawing = 0;
        for p in Size::new(16, 16).rect().points() {
            // Pixels opaques seulement : le sprite 1 est visible à travers les
            // pixels transparents du sprite 0.
            if frame.is_opaque(p, Transparency::Index(0))
                && screen[((30 + p.y) * 256 + 40 + p.x) as usize]
                    != frame.pixels.get(p).unwrap_or(0)
            {
                drawing += 1;
            }
        }
        let mut used: Vec<u32> = screen.clone();
        used.sort_unstable();
        used.dedup();
        let classify = |c: Rgba8| {
            used.iter()
                .copied()
                .min_by_key(|&k| rgb(k).distance2(c))
                .unwrap_or(0)
        };
        let mut details = vec![
            format!(
                "3 sprites mode 2 (x, y, motif) : {sprites:?} ; une couleur par ligne, palette personnalisée"
            ),
            format!("contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        ];
        let mut ok = drawing == 0;
        for shot in shots(&dir, "verif.rom", machine, name)? {
            let mut mismatches = 0;
            let mut first = None;
            for y in 0..192u32 {
                for x in 0..256u32 {
                    let want = screen[(y * 256 + x) as usize];
                    let got = shot.get(x, y).map(classify);
                    if got.map(rgb) != Some(rgb(want)) {
                        mismatches += 1;
                        first.get_or_insert((x, y, want, got));
                    }
                }
            }
            ok &= mismatches == 0;
            details.push(format!("émulateur : {}", shot.label));
            details.push(format!(
                "  écran ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)"
            ));
            if let Some(f) = first {
                details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
            }
        }
        details.push(format!("fichiers : {}", dir.display()));
        Ok(Outcome { name, ok, details })
    }

    /// Combinaison OU (bit CC) : le rendu de scène de l'éditeur doit
    /// coïncider avec l'écran émulé.
    pub fn run_or() -> Result<Outcome, String> {
        run_or_machine("msx2", "msx2-or")
    }

    /// Combinaison OU sur `machine` (voir [`shots`]), fichiers dans
    /// `target/verify/<name>`.
    ///
    /// # Erreurs
    /// Outils ou ROM système manquants, échec de l'émulateur.
    pub fn run_or_machine(machine: &str, name: &'static str) -> Result<Outcome, String> {
        use sprite_core::{Placement, Point, Scene};
        use sprite_render::{Background, render_scene};
        let dir = work_dir(name)?;
        let (_, mode) = find_mode(machine, "hw-sprite-m2").ok_or("profil absent")?;
        let mut p = Project::new(
            "verif-msx2-or",
            machine,
            "hw-sprite-m2",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .map_err(|e| e.to_string())?;
        let mut b = Sprite::new("b", Size::new(16, 16), 0).map_err(|e| e.to_string())?;
        b.id = p.next_sprite_id();
        p.sheets[0].sprites.push(b);
        for (i, v) in [(0usize, 5u32), (1, 10)] {
            let f = &mut p.sheets[0].sprites[i].animations[0].frames[0];
            for pt in Size::new(16, 16).rect().points() {
                if (pt.x + pt.y) % 3 != 0 {
                    f.paint(pt, Ink::Color(v), Transparency::Index(0));
                }
            }
        }
        let placed = [
            ((40, 30), 0usize, false),
            ((48, 38), 1, true),
            ((180, 120), 1, false),
        ];
        let mut sc = Scene::new("or", Size::new(256, 192));
        for &((x, y), s, combine) in &placed {
            sc.placements.push(Placement {
                sprite: p.sheets[0].sprites[s].id,
                anim: 0,
                frame: 0,
                at: Point::new(x, y),
                combine,
            });
        }
        p.scenes.push(sc);
        let files =
            run_export(&p, "msx2-sprites", &ExportScope::Project).map_err(|e| e.to_string())?;
        let get = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .map(|f| f.bytes.clone())
                .ok_or(format!("pas de {ext}"))
        };
        let (pat, col, pal) = (get(".pat")?, get(".col")?, get(".pal")?);
        // Table de couleurs de la scène exportée (ADR-057) : bit CC posé par
        // l'export sur le placement combiné ; contrôlée ici contre la table
        // des sprites.
        let planes = get("-scene1.col")?;
        let mut want = Vec::new();
        for &(_, s, combine) in &placed {
            want.extend(
                col[s * 16..s * 16 + 16]
                    .iter()
                    .map(|c| if combine { c | 0x40 } else { *c }),
            );
        }
        if planes != want {
            return Err("table de couleurs de la scène exportée inattendue".into());
        }
        for (n, b) in [("s.pat", &pat), ("s-plans.col", &planes), ("s.pal", &pal)] {
            std::fs::write(dir.join(n), b).map_err(|e| e.to_string())?;
        }
        let sprites: Vec<(u8, u8, u8)> = placed
            .iter()
            .map(|&((x, y), s, _)| (x as u8, y as u8, (s * 4) as u8))
            .collect();
        std::fs::write(
            dir.join("verif.asm"),
            msx2_example_rom(
                "s.pat",
                "s-plans.col",
                "s.pal",
                "verif.rom",
                BACKDROP,
                &sprites,
            ),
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
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let phys = PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 3,
        };
        let palette_rgb: Vec<Rgba8> = ctx
            .codes
            .iter()
            .map(|c| phys.to_rgba(*c).unwrap_or(Rgba8::BLACK))
            .collect();
        let expected = render_scene(
            &p,
            mode,
            0,
            Background::Solid(palette_rgb[BACKDROP as usize]),
        )
        .map_err(|e| e.to_string())?;
        let nearest = |c: Rgba8| {
            palette_rgb
                .iter()
                .copied()
                .min_by_key(|q| q.distance2(c))
                .unwrap_or(Rgba8::BLACK)
        };
        // Lignes où un sprite non combiné (CC = 0) est présent : la règle
        // d'affichage du sprite combiné y est la même pour les deux
        // émulateurs. Ailleurs, openMSX (modèle retenu) masque le sprite
        // combiné, msxec l'affiche : écarts comptés à part pour msxec,
        // erreurs pour openMSX.
        let cc0_line = |y: u32| {
            placed
                .iter()
                .any(|&((_, py), _, combine)| !combine && y >= py as u32 && y < py as u32 + 16)
        };
        let mut details = vec![
            "combinaison OU (bit CC) : sprite 1 combiné avec le sprite 0 (5 OU 10 = 15) ; table de couleurs de la scène exportée par msx2-sprites (bit CC posé)".to_owned(),
        ];
        let mut ok = true;
        for shot in shots(&dir, "verif.rom", machine, name)? {
            let emu = shot.emu;
            let (mut mismatches, mut divergent) = (0, 0);
            let mut first = None;
            for y in 0..192u32 {
                for x in 0..256u32 {
                    let want = expected.get(x, y).map(nearest);
                    let got = shot.get(x, y).map(nearest);
                    if want != got {
                        if cc0_line(y) || emu == MsxEmu::OpenMsx {
                            mismatches += 1;
                            first.get_or_insert((x, y, want, got));
                        } else {
                            divergent += 1;
                        }
                    }
                }
            }
            ok &= mismatches == 0;
            details.push(format!("émulateur : {}", shot.label));
            match emu {
                MsxEmu::OpenMsx => details.push(format!(
                    "  écran entier ↔ rendu de scène de l'éditeur : {mismatches} pixel(s) différent(s)"
                )),
                MsxEmu::Msxec => {
                    details.push(format!(
                        "  lignes avec un sprite CC = 0 (recouvrement compris) : {mismatches} pixel(s) différent(s)"
                    ));
                    details.push(format!(
                        "  lignes sans sprite CC = 0 : {divergent} pixel(s) affichés par msxec mais masqués par le modèle (règle d'openMSX) : divergence d'émulateurs documentée"
                    ));
                }
            }
            if let Some(f) = first {
                details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
            }
        }
        details.push(format!("fichiers : {}", dir.display()));
        Ok(Outcome { name, ok, details })
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn test_project_is_compliant() {
            for m in ["msx2", "msx2plus", "msx-turbo-r"] {
                let p = super::test_project_for(m).unwrap();
                assert!(
                    !sprite_hardware::validate::validate_project(&p).has_errors(),
                    "{m}"
                );
            }
        }
    }
}
