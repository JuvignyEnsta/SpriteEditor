//! Vérification des sprites relatifs du ZX Spectrum Next (ADR-058) :
//! `next-sprites` en mode composé + programme `.nex` dans **CSpect** (même
//! lancement que la cible `next`, voir [`crate::next::capture_nex`]).
//!
//! Deux programmes (le générateur `.nex` de l'export, avec des attributs
//! choisis par la vérification) :
//!
//! - **4 bits** : palette des sprites entièrement réécrite (256 entrées, les
//!   16 tranches distinctes) ;
//!   - G1 : image 32×32 exportée, groupe composite, offsets de palette 0, 1,
//!     2 et 3 (un par tuile) ; attributs de [`NextGroupExport::attributes`]
//!     (identiques, au placement près, au fichier `.att` exporté) ;
//!   - G2 : même groupe en **unifié** avec le miroir X de l'ancre (le
//!     groupe entier est retourné autour de la tuile de l'ancre) ;
//!   - G3 : même groupe unifié agrandi ×2 en X et en Y par l'ancre (les
//!     décalages des relatifs sont doublés) ;
//!   - G4 : groupe **composite** de deux tuiles dont l'ancre a le miroir X :
//!     seule l'ancre est retournée (en composite, l'ancre ne transmet ni
//!     miroir ni agrandissement) ;
//!   - H1, H2 : relatifs aux décalages extrêmes −128 et +127 en X et en Y
//!     (point marqué « non vérifié » avant cette cible) ;
//!   - sprite 0 : un relatif **avant toute ancre**, qui ne doit pas être
//!     affiché (l'ancre est remise à zéro au début de chaque ligne,
//!     `anchor_vis <= '0'` en `S_START` dans `sprites.vhd`).
//! - **8 bits** : G5, image 48×32 exportée dont une tuile vide est omise
//!   (5 sprites) ; G6, la même en unifié avec le miroir Y de l'ancre ; H3,
//!   une ancre invisible et son relatif (le relatif hérite de l'invisibilité).
//!
//! Le modèle de l'écran attendu suit les règles de `sprites.vhd` (dépôt
//! ZX Next FPGA, voir `docs/hardware/verification.md`, `[next-relative]`) et
//! dessine chaque tuile depuis l'**image composée** du projet, sans passer
//! par l'encodeur : position de l'ancre + décalage (signé sur 8 bits, étendu
//! puis multiplié par l'agrandissement de l'ancre en unifié, modulo 512),
//! miroirs, agrandissement, couleur `palette[16·offset + quartet]` en
//! 4 bits. Les écarts sont comptés par zone (un rectangle par groupe) pour
//! désigner la règle en défaut.

use crate::next::{capture_nex, find_cspect};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, LayerStack, Point, Project, Rgba8, Size, SpriteRef};
use sprite_formats::asm::{NextExample, next_example_nex_attrs};
use sprite_formats::export::{ExportScope, NextGroupExport, NextTileExport, run_export};
use sprite_formats::native::next::{anchor_attributes, relative_attributes};
use sprite_hardware::compose::{next_stack, next_tiles};
use sprite_hardware::find_mode;
use sprite_hardware::model::{PhysicalPalette, default_palette};
use std::path::Path;
use std::process::Command;

/// Écran ULA dans la surface 320×256 des sprites : x de 32 à 287, y de 32 à
/// 223 (les sprites sont découpés au bord de l'écran ULA, `$15` bit 1 = 0).
const ULA: (i32, i32, i32, i32) = (32, 32, 288, 224);

/// Tuile du modèle : pixels de l'image composée (index de la palette
/// logique), indexés `[v][u]`.
type Tile = [[u32; 16]; 16];

/// Tuile de la pile (colonne, ligne, offset) et ses pixels.
type PlacedTile = ((u8, u8, u8), Tile);

/// Projet de test : un sprite de taille `size`, une frame, tuiles `tiles`
/// (colonne, ligne, offset), groupe composite ; pixels de `paint` (u, v) →
/// valeur ou `None` (transparent) ; palette entièrement réécrite.
fn test_project(
    mode_id: &str,
    size: Size,
    tiles: &[(u8, u8, u8)],
    paint: impl Fn(i32, i32, u8) -> Option<u32>,
) -> Result<Project, String> {
    let four = mode_id == "hw-composite-4bit";
    let (_, mode) = find_mode("spectrum-next", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        // Couleurs distinctes de la palette par défaut et loin du noir.
        let code = (i as u32 * 37 + 100) % 512;
        *e = HwColor(if code < 80 { code + 200 } else { code });
    }
    let transparent = if four { 3 } else { 0xE3 };
    let mut p = Project::new(
        "verif-next-rel",
        "spectrum-next",
        mode_id,
        pal,
        size,
        transparent,
    )
    .map_err(|e| e.to_string())?;
    let stack = next_stack(tiles, false);
    let offset_of = |x: i32, y: i32| {
        next_tiles(&stack)
            .into_iter()
            .find(|&(c, r, _)| i32::from(c) == x / 16 && i32::from(r) == y / 16)
            .map(|t| t.2)
    };
    let s = &mut p.sheets[0].sprites[0];
    s.layers = Some(stack.clone());
    let f = &mut s.animations[0].frames[0];
    for pt in size.rect().points() {
        if let Some(off) = offset_of(pt.x, pt.y)
            && let Some(v) = paint(pt.x, pt.y, off)
        {
            f.pixels.set(pt, v);
        }
    }
    Ok(p)
}

/// Pixels 4 bits : quartet de 0 à 15 sauf 3, motif asymétrique (le miroir
/// se voit), trous transparents ; valeur `16·offset + quartet`.
fn paint4(u: i32, v: i32, off: u8) -> Option<u32> {
    const NIBBLES: [u32; 15] = [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    if (u + 2 * v) % 7 == 0 {
        return None;
    }
    Some(u32::from(off) * 16 + NIBBLES[((u * 3 + v * 5 + i32::from(off)) % 15) as usize])
}

/// Pixels 8 bits : index de 0 à 255 sauf `$E3`, trous transparents ; la
/// tuile (2, 1) d'une image 48×32 reste vide (omise).
fn paint8(u: i32, v: i32, _off: u8) -> Option<u32> {
    if (u + 3 * v) % 5 == 0 || (u >= 32 && v >= 16) {
        return None;
    }
    let x = ((u * 7 + v * 13 + 1) % 256) as u32;
    Some(if x == 0xE3 { 0x42 } else { x })
}

/// Tuiles d'une image (ordre de la pile), extraites de la frame 0.
fn tiles_of(p: &Project) -> Result<Vec<PlacedTile>, String> {
    let s = p.sprite(SpriteRef::new(0, 0)).map_err(|e| e.to_string())?;
    let f = &s.animations[0].frames[0];
    let stack: &LayerStack = s.layers.as_ref().ok_or("pile absente")?;
    Ok(next_tiles(stack)
        .into_iter()
        .map(|t| {
            let mut tile = [[0u32; 16]; 16];
            for (v, row) in tile.iter_mut().enumerate() {
                for (u, px) in row.iter_mut().enumerate() {
                    let pt = Point::new(
                        i32::from(t.0) * 16 + u as i32,
                        i32::from(t.1) * 16 + v as i32,
                    );
                    *px = f.pixels.get(pt).unwrap_or(0);
                }
            }
            (t, tile)
        })
        .collect())
}

/// Écran attendu (surface 320×256 entière ; seul l'écran ULA est comparé).
struct Model {
    screen: Vec<Rgba8>,
    colours: Vec<Rgba8>,
    four: bool,
}

impl Model {
    fn new(p: &Project, four: bool) -> Self {
        let phys = PhysicalPalette::Rgb {
            r_bits: 3,
            g_bits: 3,
            b_bits: 3,
        };
        let colours = p.palettes[0]
            .entries
            .iter()
            .map(|c| phys.to_rgba(*c).unwrap_or(Rgba8::BLACK))
            .collect();
        Self {
            screen: vec![Rgba8::BLACK; 320 * 256],
            colours,
            four,
        }
    }

    /// Dessine une tuile en `(x, y)` (coordonnées de 9 bits, modulo 512),
    /// miroirs `xm`/`ym`, agrandissement `scale`, offset de palette `off`
    /// (4 bits : couleur `16·off + quartet`, quartet 3 transparent ; 8 bits :
    /// index brut, `$E3` transparent).
    #[allow(clippy::too_many_arguments)]
    fn tile(&mut self, tile: &Tile, x: i32, y: i32, xm: bool, ym: bool, scale: i32, off: u8) {
        for (v, row) in tile.iter().enumerate() {
            for (u, &px) in row.iter().enumerate() {
                let index = if self.four {
                    if px & 15 == 3 {
                        continue;
                    }
                    usize::from(off) * 16 + (px & 15) as usize
                } else {
                    if px == 0xE3 {
                        continue;
                    }
                    px as usize
                };
                let colour = self.colours.get(index).copied().unwrap_or(Rgba8::BLACK);
                let (u, v) = (u as i32, v as i32);
                let du = if xm { 15 - u } else { u };
                let dv = if ym { 15 - v } else { v };
                for k in 0..scale {
                    for l in 0..scale {
                        let sx = (x + du * scale + k).rem_euclid(512);
                        let sy = (y + dv * scale + l).rem_euclid(512);
                        if (ULA.0..ULA.2).contains(&sx) && (ULA.1..ULA.3).contains(&sy) {
                            self.screen[(sy * 320 + sx) as usize] = colour;
                        }
                    }
                }
            }
        }
    }
}

/// Zone de comptage des écarts.
struct Zone {
    name: &'static str,
    rect: (i32, i32, i32, i32),
}

/// Attributs (5 octets, commentaire) et zones d'un programme.
struct Program {
    attrs: Vec<([u8; 5], String)>,
    zones: Vec<Zone>,
}

/// Groupe d'attributs construit à partir des tuiles exportées.
fn group(tiles: &[PlacedTile], size: Size, unified: bool) -> NextGroupExport {
    NextGroupExport {
        label: String::new(),
        size,
        unified,
        tiles: tiles
            .iter()
            .enumerate()
            .map(|(i, ((c, r, o), _))| NextTileExport {
                pattern: i as u8,
                at: Point::new(i32::from(*c) * 16, i32::from(*r) * 16),
                palette_offset: *o,
            })
            .collect(),
    }
}

/// Programme 4 bits (voir la documentation du module).
fn program4(m: &mut Model, tiles: &[PlacedTile]) -> Program {
    let mut attrs = Vec::new();
    let mut zones = Vec::new();
    let size = Size::new(32, 32);
    let tile = |i: usize| &tiles[i].1;
    // Sprite 0 : relatif sans ancre (dx = dy = 0), jamais affiché.
    attrs.push((
        relative_attributes(0, 0, 0, true, 0),
        "relatif avant toute ancre (invisible)".to_owned(),
    ));
    // G1 : composite, offsets 0 à 3, coin en (40, 40).
    let g = group(tiles, size, false);
    for (i, a) in g.attributes(40, 40, true).into_iter().enumerate() {
        attrs.push((a, format!("G1 composite, tuile {i}")));
    }
    for ((c, r, o), t) in tiles {
        m.tile(
            t,
            40 + i32::from(*c) * 16,
            40 + i32::from(*r) * 16,
            false,
            false,
            1,
            *o,
        );
    }
    zones.push(Zone {
        name: "G1 composite, offsets 0 à 3",
        rect: (40, 40, 72, 72),
    });
    // G2 : unifié, miroir X de l'ancre (attr2 bit 3) ; ancre en (120, 40).
    let g = group(tiles, size, true);
    for (i, mut a) in g.attributes(120, 40, true).into_iter().enumerate() {
        if i == 0 {
            a[2] |= 0x08;
        }
        attrs.push((a, format!("G2 unifié, miroir X, tuile {i}")));
    }
    for ((c, r, o), t) in tiles {
        m.tile(
            t,
            120 - i32::from(*c) * 16,
            40 + i32::from(*r) * 16,
            true,
            false,
            1,
            *o,
        );
    }
    zones.push(Zone {
        name: "G2 unifié, miroir X de l'ancre",
        rect: (104, 40, 136, 72),
    });
    // G3 : unifié, ancre agrandie ×2 en X et en Y (attr4 XX = YY = 01).
    for (i, mut a) in g.attributes(200, 40, true).into_iter().enumerate() {
        if i == 0 {
            a[4] |= 0x08 | 0x02;
        }
        attrs.push((a, format!("G3 unifié, ×2, tuile {i}")));
    }
    for ((c, r, o), t) in tiles {
        m.tile(
            t,
            200 + i32::from(*c) * 32,
            40 + i32::from(*r) * 32,
            false,
            false,
            2,
            *o,
        );
    }
    zones.push(Zone {
        name: "G3 unifié, agrandissement ×2 de l'ancre",
        rect: (200, 40, 264, 104),
    });
    // G4 : composite de deux tuiles, ancre avec miroir X : seule l'ancre est
    // retournée, le relatif reste à +16 sans miroir.
    let g4 = group(&tiles[..2], Size::new(32, 16), false);
    for (i, mut a) in g4.attributes(40, 120, true).into_iter().enumerate() {
        if i == 0 {
            a[2] |= 0x08;
        }
        attrs.push((a, format!("G4 composite, ancre en miroir X, tuile {i}")));
    }
    m.tile(tile(0), 40, 120, true, false, 1, tiles[0].0.2);
    m.tile(tile(1), 56, 120, false, false, 1, tiles[1].0.2);
    zones.push(Zone {
        name: "G4 composite, miroir de l'ancre non transmis",
        rect: (40, 120, 72, 136),
    });
    // H1 : ancre (170, 180), relatifs (−128, 0) et (0, −128).
    let (o0, o1) = (tiles[0].0.2, tiles[1].0.2);
    attrs.push((
        anchor_attributes(170, 180, 0, true, o0, false),
        "H1 ancre".into(),
    ));
    attrs.push((
        relative_attributes(-128, 0, 1, true, o1),
        "H1 relatif (−128, 0)".into(),
    ));
    attrs.push((
        relative_attributes(0, -128, 1, true, o1),
        "H1 relatif (0, −128)".into(),
    ));
    m.tile(tile(0), 170, 180, false, false, 1, o0);
    m.tile(tile(1), 42, 180, false, false, 1, o1);
    m.tile(tile(1), 170, 52, false, false, 1, o1);
    zones.push(Zone {
        name: "H1 relatif (−128, 0)",
        rect: (42, 180, 58, 196),
    });
    zones.push(Zone {
        name: "H1 relatif (0, −128)",
        rect: (170, 52, 186, 68),
    });
    // H2 : ancre (140, 60), relatifs (+127, 0) et (0, +127).
    attrs.push((
        anchor_attributes(140, 60, 0, true, o0, false),
        "H2 ancre".into(),
    ));
    attrs.push((
        relative_attributes(127, 0, 1, true, o1),
        "H2 relatif (+127, 0)".into(),
    ));
    attrs.push((
        relative_attributes(0, 127, 1, true, o1),
        "H2 relatif (0, +127)".into(),
    ));
    m.tile(tile(0), 140, 60, false, false, 1, o0);
    m.tile(tile(1), 267, 60, false, false, 1, o1);
    m.tile(tile(1), 140, 187, false, false, 1, o1);
    zones.push(Zone {
        name: "H2 relatif (+127, 0)",
        rect: (267, 60, 283, 76),
    });
    zones.push(Zone {
        name: "H2 relatif (0, +127)",
        rect: (140, 187, 156, 203),
    });
    Program { attrs, zones }
}

/// Programme 8 bits (voir la documentation du module).
fn program8(m: &mut Model, tiles: &[PlacedTile]) -> Program {
    let mut attrs = Vec::new();
    let mut zones = Vec::new();
    let size = Size::new(48, 32);
    // G5 : composite, tuile (2, 1) omise ; coin en (40, 40).
    let g = group(tiles, size, false);
    for (i, a) in g.attributes(40, 40, false).into_iter().enumerate() {
        attrs.push((a, format!("G5 composite, tuile {i}")));
    }
    for ((c, r, _), t) in tiles {
        m.tile(
            t,
            40 + i32::from(*c) * 16,
            40 + i32::from(*r) * 16,
            false,
            false,
            1,
            0,
        );
    }
    zones.push(Zone {
        name: "G5 composite 8 bits, tuile omise",
        rect: (40, 40, 88, 72),
    });
    // G6 : unifié, miroir Y de l'ancre (attr2 bit 2) ; ancre en (120, 120).
    let g = group(tiles, size, true);
    for (i, mut a) in g.attributes(120, 120, false).into_iter().enumerate() {
        if i == 0 {
            a[2] |= 0x04;
        }
        attrs.push((a, format!("G6 unifié, miroir Y, tuile {i}")));
    }
    for ((c, r, _), t) in tiles {
        m.tile(
            t,
            120 + i32::from(*c) * 16,
            120 - i32::from(*r) * 16,
            false,
            true,
            1,
            0,
        );
    }
    zones.push(Zone {
        name: "G6 unifié, miroir Y de l'ancre",
        rect: (120, 104, 168, 136),
    });
    // H3 : ancre invisible (attr3 bit 7 = 0) et son relatif : rien d'affiché.
    let mut a = anchor_attributes(200, 150, 0, false, 0, false);
    a[3] &= 0x7F;
    attrs.push((a, "H3 ancre invisible".into()));
    attrs.push((relative_attributes(16, 0, 1, false, 0), "H3 relatif".into()));
    zones.push(Zone {
        name: "H3 ancre invisible",
        rect: (200, 150, 232, 166),
    });
    Program { attrs, zones }
}

/// Exporte, assemble, exécute et compare un programme ; retourne (succès,
/// détails).
fn run_case(dir: &Path, cspect: &Path, four: bool) -> Result<(bool, Vec<String>), String> {
    let (mode_id, tag) = if four {
        ("hw-composite-4bit", "4bit")
    } else {
        ("hw-composite-8bit", "8bit")
    };
    let project = if four {
        test_project(
            mode_id,
            Size::new(32, 32),
            &[(0, 0, 0), (1, 0, 1), (0, 1, 2), (1, 1, 3)],
            paint4,
        )?
    } else {
        test_project(
            mode_id,
            Size::new(48, 32),
            &[(0, 0, 0), (1, 0, 0), (2, 0, 0), (0, 1, 0), (1, 1, 0)],
            paint8,
        )?
    };
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!("projet de test non conforme ({tag})"));
    }
    let files =
        run_export(&project, "next-sprites", &ExportScope::Project).map_err(|e| e.to_string())?;
    let file = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or_else(|| format!("pas de {ext}"))
    };
    let (spr, nxp, att) = (file(".spr")?, file(".nxp")?, file(".att")?);
    let tiles = tiles_of(&project)?;
    // Les attributs vérifiés sont ceux du fichier .att, au placement près.
    let size = project.sheets[0].sprites[0].size;
    if group(&tiles, size, false).attributes(0, 0, four).concat() != att {
        return Err(format!(".att exporté ≠ attributs du groupe ({tag})"));
    }
    std::fs::write(dir.join(format!("{tag}.spr")), &spr).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.nxp")), &nxp).map_err(|e| e.to_string())?;
    let mut model = Model::new(&project, four);
    let program = if four {
        program4(&mut model, &tiles)
    } else {
        program8(&mut model, &tiles)
    };
    let nex = format!("verifrel{tag}.nex");
    let src = next_example_nex_attrs(
        &NextExample {
            patterns: &format!("{tag}.spr"),
            pattern_bytes: spr.len(),
            palette: &format!("{tag}.nxp"),
            palette_entries: nxp.len() / 2,
            four_bit: four,
            palette_offset: 0,
            nex: &nex,
            sprites: &[],
            border: 0,
        },
        &program.attrs,
    );
    let asm = format!("verif-rel-{tag}.asm");
    std::fs::write(dir.join(&asm), src).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", "--zxnext", &asm])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    let (cap, img) = capture_nex(dir, cspect, &nex)?;
    let mut zone_counts = vec![0usize; program.zones.len()];
    let (mut mismatches, mut first) = (0, None);
    for y in ULA.1..ULA.3 {
        for x in ULA.0..ULA.2 {
            let want = model.screen[(y * 320 + x) as usize];
            let got = img.get(x as u32 * 2, y as u32 * 2).unwrap_or(Rgba8::BLACK);
            if want.distance2(got) > 3 * 12 * 12 {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
                for (z, n) in program.zones.iter().zip(zone_counts.iter_mut()) {
                    let (x0, y0, x1, y1) = z.rect;
                    if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                        *n += 1;
                    }
                }
            }
        }
    }
    let mut details = vec![
        format!(
            "{tag} : {} sprites matériels, {} motifs, palette de {} entrées réécrite",
            program.attrs.len(),
            tiles.len(),
            nxp.len() / 2
        ),
        format!(
            "  capture {}",
            cap.file_name().and_then(|n| n.to_str()).unwrap_or("")
        ),
    ];
    for (z, n) in program.zones.iter().zip(&zone_counts) {
        details.push(format!("  {} : {n} pixel(s) différent(s)", z.name));
    }
    details.push(format!(
        "  écran ULA CSpect ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)"
    ));
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des sprites relatifs du Spectrum Next.
pub fn run() -> Result<Outcome, String> {
    for tool in ["mono", "sjasmplus", "python3"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let cspect = find_cspect().ok_or("CSpect introuvable (variable CSPECT)")?;
    let dir = work_dir("next-composite")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : CSpect ({}) sous mono",
        cspect.display()
    )];
    for four in [true, false] {
        let (good, d) = run_case(&dir, &cspect, four)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "next-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_draw_every_group() {
        let p4 = test_project(
            "hw-composite-4bit",
            Size::new(32, 32),
            &[(0, 0, 0), (1, 0, 1), (0, 1, 2), (1, 1, 3)],
            paint4,
        )
        .unwrap();
        let p8 = test_project(
            "hw-composite-8bit",
            Size::new(48, 32),
            &[(0, 0, 0), (1, 0, 0), (2, 0, 0), (0, 1, 0), (1, 1, 0)],
            paint8,
        )
        .unwrap();
        for (p, four) in [(&p4, true), (&p8, false)] {
            assert!(!sprite_hardware::validate::validate_project(p).has_errors());
            let tiles = tiles_of(p).unwrap();
            let mut m = Model::new(p, four);
            let prog = if four {
                program4(&mut m, &tiles)
            } else {
                program8(&mut m, &tiles)
            };
            assert!(prog.attrs.len() * 5 <= 255);
            // Les tuiles sont asymétriques : un miroir mal appliqué se voit.
            for (_, t) in &tiles {
                let mut a = Model::new(p, four);
                let mut b = Model::new(p, four);
                a.tile(t, 40, 40, false, false, 1, 0);
                b.tile(t, 40, 40, true, false, 1, 0);
                assert_ne!(a.screen, b.screen);
                b = Model::new(p, four);
                b.tile(t, 40, 40, false, true, 1, 0);
                assert_ne!(a.screen, b.screen);
            }
            // Chaque groupe visible dessine des pixels dans sa zone ; les
            // zones « invisibles » restent noires.
            for z in &prog.zones {
                let (x0, y0, x1, y1) = z.rect;
                let lit = (y0..y1)
                    .flat_map(|y| (x0..x1).map(move |x| (x, y)))
                    .filter(|&(x, y)| m.screen[(y * 320 + x) as usize] != Rgba8::BLACK)
                    .count();
                assert_eq!(lit == 0, z.name.contains("invisible"), "{}", z.name);
            }
        }
    }
}
