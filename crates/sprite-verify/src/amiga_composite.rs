//! Vérification des **colonnes de paires attachées juxtaposées** de l'Amiga
//! OCS/ECS (mode `amiga-ocs/hw-composite`, ADR-061) dans **FS-UAE**
//! (Amiga 500, Kickstart 1.3), avec le bloc d'amorçage et la capture de la
//! cible `amiga` ([`crate::amiga`] : écran standard `DIWSTRT = $2C81`,
//! 1 bitplan à deux pixels repères, sprites devant le décor, affichage isolé
//! dans Xephyr).
//!
//! Chaque cas est un projet dont l'image est découpée en colonnes de 16
//! pixels ; l'export **`amiga-sprite`** est pris tel quel : pour la frame 0,
//! la colonne de rang `r` de la pile donne la structure du sprite pair `2r`
//! puis celle du sprite impair `2r + 1` (bit ATTACH), à `HSTART = $80 +
//! 16·colonne`, `VSTART = $2C`. Le bloc d'amorçage pointe `SPR(2r)PT` et
//! `SPR(2r+1)PT` sur ces structures et charge les registres 17–31 avec la
//! palette du sprite. La capture est comparée pixel par pixel à l'écran
//! attendu (image composée à sa place, sur le fond et les repères).
//!
//! Cas :
//!
//! - **2 colonnes** (32×12) : l'objet exporté tel quel en (0, 0) sur les
//!   paires 0 et 1, et une copie sur les paires 2 et 3 dont les mots de
//!   contrôle sont réécrits en (117, 201) : `HSTART` impair (bit H0 de
//!   `SPRxCTL`), première colonne à `HSTART` = 245 et seconde à 261 (bit H8
//!   dans `SPRxPOS` pour la seconde seulement), `VSTART` = 245 et `VSTOP` =
//!   257 (bit 1 de `SPRxCTL`) ;
//! - **4 colonnes** (64×12) : les 8 canaux DMA sur les mêmes lignes ;
//! - **4 colonnes dont une omise** (64×12, colonne 2 vide retirée de la
//!   pile) : 3 paires, la troisième à `HSTART + 48`, la case omise reste
//!   transparente.
//!
//! La hauteur de 12 lignes tient dans le bloc d'amorçage de 1 024 octets
//! (8 structures de 56 octets, liste Copper et code compris).

use crate::amiga::{
    BACKGROUND, MARKER, boot_source, build_adf, compare_screen, find_fsuae, find_kickstart,
    find_vasm, run_fsuae,
};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::amiga::{control_words, decode_attached};
use sprite_hardware::compose::{stack_tiles, tile_grid};
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::Path;

/// Cas : étiquette, largeur de l'image (hauteur [`HEIGHT`]), colonnes
/// retirées de la pile (vides), copie déplacée (x, y) sur les paires
/// libres.
type Case = (&'static str, u32, &'static [u8], Option<(u32, u32)>);

/// Hauteur des objets de test.
const HEIGHT: u32 = 12;

/// Cas vérifiés.
const CASES: [Case; 3] = [
    ("2-colonnes", 32, &[], Some((117, 201))),
    ("4-colonnes", 64, &[], None),
    ("4-colonnes-omise", 64, &[2], None),
];

/// Index du point (`x`, `y`) de l'image composée ; 0 = transparent. Le
/// motif dépend de la colonne : un décalage de colonne se voit.
fn value(x: u32, y: u32) -> u32 {
    if (x * 3 + y).is_multiple_of(7) {
        0
    } else {
        (x + 2 * y + x / 16 * 5) % 15 + 1
    }
}

/// Projet de test : palette par défaut (15 couleurs distinctes du fond et
/// des repères), colonnes de la grille complète moins `omitted`, pixels
/// nuls dans leurs cases.
fn test_project(width: u32, omitted: &[u8]) -> Result<Project, String> {
    let (_, mode) = find_mode("amiga-ocs", "hw-composite").ok_or("profil absent")?;
    let rule = mode.composition.ok_or("mode sans composition")?;
    let size = Size::new(width, HEIGHT);
    let mut p = Project::new(
        "verif-amiga-colonnes",
        "amiga-ocs",
        "hw-composite",
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    let mut stack = tile_grid(rule, size);
    stack
        .layers
        .retain(|l| l.kind.tile().is_none_or(|(c, _)| !omitted.contains(&c)));
    p.sheets[0].sprites[0].layers = Some(stack);
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        if omitted.contains(&((pt.x / 16) as u8)) {
            continue;
        }
        let v = value(pt.x as u32, pt.y as u32);
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
    }
    Ok(p)
}

/// Copie d'une structure dont les mots de contrôle sont réécrits pour la
/// position (x, y) de l'écran (bit ATTACH conservé).
fn moved(s: &[u8], x: u32, y: u32) -> Vec<u8> {
    let mut v = s.to_vec();
    let (pos, ctl) = control_words(0x80 + x as u16, 0x2C + y as u16, HEIGHT as u16);
    v[0..2].copy_from_slice(&pos.to_be_bytes());
    let attach = u16::from(v[3]) & 0x80;
    v[2..4].copy_from_slice(&((ctl & 0xFF7F) | attach).to_be_bytes());
    v
}

fn run_case(
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    vasm: &str,
    (tag, width, omitted, copy): Case,
) -> Result<(bool, Vec<String>), String> {
    let project = test_project(width, omitted)?;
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
    let files =
        run_export(&project, "amiga-sprite", &ExportScope::Project).map_err(|e| e.to_string())?;
    let spr = &files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?
        .bytes;
    let len = (4 + 4 * HEIGHT + 4) as usize;
    if spr.len() < 2 * cols.len() * len {
        return Err(format!("{tag} : .spr de {} octets", spr.len()));
    }
    let frame = &sprite.animations[0].frames[0];

    // Décodeur inverse : chaque paire redonne sa colonne de l'image.
    let mut drawing = 0;
    for (r, &c) in cols.iter().enumerate() {
        let even = &spr[2 * r * len..(2 * r + 1) * len];
        let odd = &spr[(2 * r + 1) * len..(2 * r + 2) * len];
        let decoded = decode_attached(even, odd).map_err(|e| e.to_string())?;
        for (i, &v) in decoded.iter().enumerate() {
            let p = Point::new(i32::from(c) * 16 + (i % 16) as i32, (i / 16) as i32);
            if frame.pixels.get(p) != Some(v) {
                drawing += 1;
            }
        }
    }

    // Couleurs : COLOR00 fond, COLOR01 repères, 17–31 la palette du sprite.
    let mut colors = [0u16; 32];
    colors[0] = BACKGROUND;
    colors[1] = MARKER;
    let pal: Vec<u16> = project.palettes[0]
        .entries
        .iter()
        .map(|c| c.0 as u16)
        .collect();
    colors[17..32].copy_from_slice(&pal[1..16]);
    if pal.contains(&MARKER) || pal.contains(&BACKGROUND) {
        return Err("couleur de test présente dans la palette".into());
    }
    let mut channels: [Option<Vec<u8>>; 8] = Default::default();
    for r in 0..cols.len() {
        channels[2 * r] = Some(spr[2 * r * len..(2 * r + 1) * len].to_vec());
        channels[2 * r + 1] = Some(spr[(2 * r + 1) * len..(2 * r + 2) * len].to_vec());
    }
    // Copie déplacée sur les paires suivantes (colonne c en x + 16·c).
    let mut places = vec![(0u32, 0u32)];
    if let Some((x, y)) = copy {
        let first = cols.len();
        if 2 * (first + cols.len()) > 8 {
            return Err(format!("{tag} : pas assez de canaux pour la copie"));
        }
        for (r, &c) in cols.iter().enumerate() {
            let dx = 16 * u32::from(c);
            let even = &spr[2 * r * len..(2 * r + 1) * len];
            let odd = &spr[(2 * r + 1) * len..(2 * r + 2) * len];
            channels[2 * (first + r)] = Some(moved(even, x + dx, y));
            channels[2 * (first + r) + 1] = Some(moved(odd, x + dx, y));
        }
        places.push((x, y));
    }
    let adf = build_adf(dir, tag, vasm, &boot_source(&channels, &colors))?;
    let img = run_fsuae(dir, tag, fsuae, kick, &adf)?;

    // Écran attendu : fond, repères, puis l'objet à chacune de ses places
    // (les places ne se recouvrent pas).
    let mut screen = vec![BACKGROUND; 320 * 256];
    for &(x, y) in &crate::amiga::MARKS {
        screen[(y * 320 + x) as usize] = MARKER;
    }
    for &(x0, y0) in &places {
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0) as usize;
            let (x, y) = (x0 + p.x as u32, y0 + p.y as u32);
            if v != 0 && x < 320 && y < 256 {
                screen[(y * 320 + x) as usize] = colors[16 + v];
            }
        }
    }
    let cap = dir.join(format!("capture-fsuae-{tag}.png"));
    let cmp = compare_screen(&img, &screen, &cap)?;
    let (sx, sy, ox, oy) = cmp.scale;
    let pairs: Vec<String> = cols
        .iter()
        .enumerate()
        .map(|(r, c)| format!("colonne {c} → sprites {}+{}", 2 * r, 2 * r + 1))
        .collect();
    let mut details = vec![
        format!(
            "{tag} : objet {width}×{HEIGHT}, {} paire(s) attachée(s) [{}], position (0, 0) [structures exportées telles quelles]{}",
            cols.len(),
            pairs.join(", "),
            copy.map(|(x, y)| format!(", copie en ({x}, {y}) sur les paires suivantes"))
                .unwrap_or_default()
        ),
        format!("  contrôle dessin ↔ décodage des paires exportées : {drawing} écart(s)"),
        format!("  échelle mesurée : {sx:.3} × {sy:.3}, origine ({ox:.1}, {oy:.1})"),
        format!(
            "  écran FS-UAE ↔ attendu (320×256) : {} pixel(s) différent(s)",
            cmp.mismatches
        ),
    ];
    if let Some(f) = cmp.first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((cmp.mismatches == 0 && drawing == 0, details))
}

/// Exécute la vérification des colonnes attachées (2, 4 et 4 dont une
/// omise).
pub fn run() -> Result<Outcome, String> {
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let kick = find_kickstart().ok_or("Kickstart 1.3 introuvable (variable AMIGA_KICKSTART)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("amiga-composite")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {fsuae} (A500, {})", kick.display())];
    for case in CASES {
        let (good, d) = run_case(&dir, &fsuae, &kick, &vasm, case)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "amiga-composite",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_use_the_expected_columns() {
        for (tag, width, omitted, _) in CASES {
            let p = test_project(width, omitted).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{tag}"
            );
            let cols = stack_tiles(p.sheets[0].sprites[0].layers.as_ref().unwrap()).len();
            assert_eq!(cols, (width / 16) as usize - omitted.len(), "{tag}");
        }
    }
}
