//! Vérification des **colonnes de paires attachées juxtaposées** de l'Amiga
//! AGA (modes `amiga-aga/hw-composite-16/32/64`, ADR-063) dans **FS-UAE**
//! (A1200, Kickstart 3.x), avec le bloc d'amorçage, la liste Copper et la
//! capture de la cible `aga` ([`crate::aga`] : données lues depuis la
//! disquette, `FMODE` et `BPLCON4` réglés par le Copper, couleurs 24 bits
//! écrites par `BPLCON3`/LOCT, affichage isolé dans Xephyr).
//!
//! Chaque cas est un projet dont l'image est découpée en colonnes de la
//! largeur `W` du mode ; l'export **`amiga-aga-sprite`** est pris tel quel
//! (avec l'option `osprm` du cas) : pour la frame 0, la colonne de rang `r`
//! de la pile donne la structure du sprite pair `2r` puis celle du sprite
//! impair `2r + 1` (bit ATTACH), à `HSTART35 = $200 + 4·W·colonne`,
//! `VSTART = $2C`. Le bloc d'amorçage pointe `SPR(2r)PT` et `SPR(2r+1)PT`
//! sur ces structures ; la liste Copper règle `FMODE` (bits 3–2 selon `W`)
//! et `BPLCON4`, puis charge la palette du sprite dans les registres
//! `OSPRM × 16 + 1…15`. La capture est comparée pixel par pixel à l'écran
//! attendu (image composée à sa place, sur le fond et les repères).
//!
//! Cas :
//!
//! - **2 colonnes de 32 pixels** (64×12, `FMODE = $4`) : l'objet tel
//!   qu'exporté en (0, 0) sur les paires 0 et 1, et une copie sur les paires
//!   2 et 3 dont les mots de contrôle sont réécrits en (117, 201) (bit SH2,
//!   `VSTOP` = 257 : bit EV8) ; `BPLCON4 = $0032` (OSPRM = 2 : registres
//!   33–47, ESPRM = 3 sans effet sur les paires attachées), export avec
//!   `osprm=2` ;
//! - **4 colonnes de 64 pixels** (256×12, `FMODE = $C`) : les 8 canaux DMA
//!   sur les mêmes lignes, `BPLCON4 = $0011` ;
//! - **4 colonnes de 64 pixels dont une omise** (colonne 2 vide retirée de
//!   la pile) : 3 paires, la troisième à `HSTART35 + 4·192` ; `BPLCON4 =
//!   $0013`, export avec `osprm=3` ;
//! - **2 colonnes de 16 pixels** (32×12, `FMODE = 0`) et copie en (250, 33).

use crate::aga::{
    BACKGROUND, MARKER, MARKS, build, compare, emulate, find_kickstart_aga, register,
};
use crate::amiga::{find_fsuae, find_vasm};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::amiga::{aga_control_words, decode_sprite_aga};
use sprite_hardware::compose::{stack_tiles, tile_grid};
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::amiga::aga::fmode_sprite_bits;
use std::collections::BTreeMap;
use std::path::Path;

/// Hauteur des objets de test.
const HEIGHT: u32 = 12;

/// Cas vérifié.
struct Case {
    /// Étiquette (noms de fichiers).
    tag: &'static str,
    /// Largeur des colonnes (`FMODE`).
    column: u32,
    /// Largeur de l'image.
    width: u32,
    /// Colonnes retirées de la pile (vides).
    omitted: &'static [u8],
    /// Copie déplacée (x, y) sur les paires libres.
    copy: Option<(u32, u32)>,
    /// Valeur de `BPLCON4` écrite par le Copper ; OSPRM (bits 3–0) est passé
    /// à l'export par l'option `osprm`.
    bplcon4: u16,
}

/// Cas vérifiés.
const CASES: [Case; 4] = [
    Case {
        tag: "aga-colonnes-32x2",
        column: 32,
        width: 64,
        omitted: &[],
        copy: Some((117, 201)),
        bplcon4: 0x0032,
    },
    Case {
        tag: "aga-colonnes-64x4",
        column: 64,
        width: 256,
        omitted: &[],
        copy: None,
        bplcon4: 0x0011,
    },
    Case {
        tag: "aga-colonnes-64x4-omise",
        column: 64,
        width: 256,
        omitted: &[2],
        copy: None,
        bplcon4: 0x0013,
    },
    Case {
        tag: "aga-colonnes-16x2",
        column: 16,
        width: 32,
        omitted: &[],
        copy: Some((250, 33)),
        bplcon4: 0x0011,
    },
];

/// Index du point (`x`, `y`) de l'image composée ; 0 = transparent. Le
/// motif dépend de la colonne : un décalage de colonne se voit.
fn value(x: u32, y: u32, column: u32) -> u32 {
    if (x * 3 + y).is_multiple_of(7) {
        0
    } else {
        (x + 2 * y + x / column * 5) % 15 + 1
    }
}

/// Projet de test : palette 24 bits aux quartets faibles non nuls (distincte
/// du fond et des repères), colonnes de la grille complète moins `omitted`,
/// pixels nuls dans leurs cases.
fn test_project(case: &Case) -> Result<Project, String> {
    let mode_id = format!("hw-composite-{}", case.column);
    let (_, mode) = find_mode("amiga-aga", &mode_id).ok_or("profil absent")?;
    let rule = mode.composition.ok_or("mode sans composition")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate().skip(1) {
        let i = i as u32;
        *e = HwColor(
            ((i * 61 + 23) % 256) << 16 | ((i * 97 + 51) % 256) << 8 | ((i * 37 + 190) % 256),
        );
    }
    let size = Size::new(case.width, HEIGHT);
    let mut p = Project::new("verif-aga-colonnes", "amiga-aga", &mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let mut stack = tile_grid(rule, size);
    stack.layers.retain(|l| {
        l.kind
            .tile()
            .is_none_or(|(c, _)| !case.omitted.contains(&c))
    });
    p.sheets[0].sprites[0].layers = Some(stack);
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        if case.omitted.contains(&((pt.x as u32 / case.column) as u8)) {
            continue;
        }
        let v = value(pt.x as u32, pt.y as u32, case.column);
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    Ok(p)
}

/// Copie d'une structure AGA dont les mots de contrôle sont réécrits pour la
/// position (x, y) de l'écran en pixels basse résolution (bit ATTACH
/// conservé).
fn moved(s: &[u8], unit: usize, x: u32, y: u32) -> Vec<u8> {
    let mut v = s.to_vec();
    let (pos, ctl) = aga_control_words(4 * (0x80 + x as u16), 0x2C + y as u16, HEIGHT as u16);
    let attach = v[unit + 1] & 0x80;
    v[0..2].copy_from_slice(&pos.to_be_bytes());
    v[unit..unit + 2].copy_from_slice(&(ctl | u16::from(attach)).to_be_bytes());
    v
}

fn run_case(
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    vasm: &str,
    case: &Case,
) -> Result<(bool, Vec<String>), String> {
    let tag = case.tag;
    let project = test_project(case)?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!("{tag} : projet de test non conforme ({report:?})"));
    }
    let sprite = &project.sheets[0].sprites[0];
    let cols: Vec<u8> = sprite
        .layers
        .as_ref()
        .map(|s| stack_tiles(s).into_iter().map(|(c, _)| c).collect())
        .unwrap_or_default();
    let osprm = case.bplcon4 & 15;
    let options =
        ExportOptions::parse([format!("osprm={osprm}").as_str()]).map_err(|e| e.to_string())?;
    let files = run_export_with(
        &project,
        "amiga-aga-sprite",
        &ExportScope::Project,
        &options,
    )
    .map_err(|e| e.to_string())?;
    let spr = &files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?
        .bytes;
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .ok_or("pas de manifeste")?;
    let fmode = fmode_sprite_bits(case.column);
    let expected = [
        format!("FMODE bits 3–2 = ${fmode:04X}"),
        format!("banque OSPRM = {osprm} (BPLCON4 = ${:04X}", 0x0010 | osprm),
    ];
    let manifest_ok = expected.iter().all(|e| manifest.contains(e.as_str()));
    let unit = (case.column / 8) as usize;
    let len = (HEIGHT as usize + 2) * 2 * unit;
    if spr.len() < 2 * cols.len() * len {
        return Err(format!("{tag} : .spr de {} octets", spr.len()));
    }
    let frame = &sprite.animations[0].frames[0];
    let structure = |k: usize| &spr[k * len..(k + 1) * len];

    // Décodeur inverse : chaque paire redonne sa colonne de l'image.
    let mut drawing = 0;
    for (r, &c) in cols.iter().enumerate() {
        let (_, lo) =
            decode_sprite_aga(structure(2 * r), case.column).map_err(|e| e.to_string())?;
        let (_, hi) =
            decode_sprite_aga(structure(2 * r + 1), case.column).map_err(|e| e.to_string())?;
        for (i, (l, h)) in lo.iter().zip(&hi).enumerate() {
            let w = case.column as usize;
            let p = Point::new(
                (u32::from(c) * case.column) as i32 + (i % w) as i32,
                (i / w) as i32,
            );
            if frame.pixels.get(p) != Some(l | h << 2) {
                drawing += 1;
            }
        }
    }

    let mut channels: [Option<Vec<u8>>; 8] = Default::default();
    for r in 0..cols.len() {
        channels[2 * r] = Some(structure(2 * r).to_vec());
        channels[2 * r + 1] = Some(structure(2 * r + 1).to_vec());
    }
    // Copie déplacée sur les paires suivantes (colonne c en x + W·c).
    let mut places = vec![(0u32, 0u32)];
    if let Some((x, y)) = case.copy {
        let first = cols.len();
        if 2 * (first + cols.len()) > 8 {
            return Err(format!("{tag} : pas assez de canaux pour la copie"));
        }
        for (r, &c) in cols.iter().enumerate() {
            let dx = case.column * u32::from(c);
            channels[2 * (first + r)] = Some(moved(structure(2 * r), unit, x + dx, y));
            channels[2 * (first + r) + 1] = Some(moved(structure(2 * r + 1), unit, x + dx, y));
        }
        places.push((x, y));
    }
    // Couleurs : fond, repères, puis la palette du sprite dans la banque
    // OSPRM (registres de toutes les paires attachées).
    let pal: Vec<u32> = project.palettes[0].entries.iter().map(|c| c.0).collect();
    if pal.contains(&MARKER) || pal.contains(&BACKGROUND) {
        return Err("couleur de test présente dans la palette".into());
    }
    let mut colours = BTreeMap::new();
    colours.insert(0u16, BACKGROUND);
    colours.insert(1u16, MARKER);
    for (v, &c) in pal.iter().enumerate().skip(1) {
        // Paire attachée : registre OSPRM × 16 + v quel que soit le canal.
        colours.insert(register(0, v as u32, true, case.bplcon4), c);
    }
    let l = build(&channels, &colours, fmode, case.bplcon4, case.column);
    let img = emulate(dir, tag, fsuae, kick, vasm, &l)?;

    // Écran attendu : fond, repères, puis l'objet à chacune de ses places
    // (les places ne se recouvrent pas).
    let mut screen = vec![BACKGROUND; 320 * 256];
    for &(x, y) in &MARKS {
        screen[(y * 320 + x) as usize] = MARKER;
    }
    for &(x0, y0) in &places {
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0);
            let (x, y) = (x0 + p.x as u32, y0 + p.y as u32);
            if v != 0 && x < 320 && y < 256 {
                screen[(y * 320 + x) as usize] = colours[&register(0, v, true, case.bplcon4)];
            }
        }
    }
    let (mismatches, first) = compare(&img, &screen, tag)?;
    let pairs: Vec<String> = cols
        .iter()
        .enumerate()
        .map(|(r, c)| format!("colonne {c} → sprites {}+{}", 2 * r, 2 * r + 1))
        .collect();
    let mut details = vec![
        format!(
            "{tag} : objet {}×{HEIGHT} en colonnes de {} (FMODE ${fmode:04X}, BPLCON4 ${:04X}, export osprm={osprm}), {} paire(s) attachée(s) [{}], position (0, 0) [structures exportées telles quelles]{}",
            case.width,
            case.column,
            case.bplcon4,
            cols.len(),
            pairs.join(", "),
            case.copy
                .map(|(x, y)| format!(", copie en ({x}, {y}) sur les paires suivantes"))
                .unwrap_or_default()
        ),
        format!("  contrôle dessin ↔ décodage des paires exportées : {drawing} écart(s)"),
        format!(
            "  manifeste (FMODE, banque OSPRM, BPLCON4) : {}",
            if manifest_ok {
                "conforme"
            } else {
                "NON CONFORME"
            }
        ),
        format!(
            "  écran FS-UAE ↔ attendu (320×256, couleurs 24 bits) : {mismatches} pixel(s) différent(s)"
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0 && manifest_ok, details))
}

/// Exécute la vérification des colonnes attachées AGA.
pub fn run() -> Result<Outcome, String> {
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let kick = find_kickstart_aga()
        .ok_or("Kickstart 3.x (40.x, 512 Kio) introuvable (variable AMIGA_KICKSTART_AGA)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("aga-composite")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {fsuae} (A1200, {})", kick.display())];
    for case in &CASES {
        let (good, d) = run_case(&dir, &fsuae, &kick, &vasm, case)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "aga-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_use_the_expected_columns() {
        for case in &CASES {
            let p = test_project(case).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{}",
                case.tag
            );
            let cols = stack_tiles(p.sheets[0].sprites[0].layers.as_ref().unwrap()).len();
            assert_eq!(
                cols,
                (case.width / case.column) as usize - case.omitted.len(),
                "{}",
                case.tag
            );
            // OSPRM ≠ 0 : les registres des sprites ne recouvrent pas le fond
            // ni les repères (registres 0 et 1).
            assert_ne!(case.bplcon4 & 15, 0, "{}", case.tag);
        }
    }
}
