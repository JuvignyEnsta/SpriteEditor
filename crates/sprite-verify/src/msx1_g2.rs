//! Vérification MSX1 : **Graphic II** logiciel (`msx1/sw-graphic2`,
//! SCREEN 2, ADR-079), cartouche `msx1-g2-rom` exportée, dans **msxec**
//! (`-m0`) et **openMSX** (C-BIOS MSX1) ; cas ajoutés à la cible `msx1`.
//!
//! Mêmes projets que les cas 4 et 5 de la cible `adam` ([`crate::adam`]),
//! créés pour le MSX1 :
//!
//! 1. sprite 24×16 : segments de 8×1 à deux couleurs (contrainte du mode),
//!    à une couleur trouée, transparents puis à deux couleurs trouées,
//!    affiché deux fois sur le fond rayé de l'exemple (masque), dont une à
//!    une ligne non multiple de 8 ;
//! 2. sprite 8×56 affiché en (colonne 2, ligne 16) et (5, 21) : il franchit
//!    la limite entre le premier et le deuxième tiers de l'écran
//!    (ligne 64), où la table des motifs passe au bloc suivant de 2 Ko.
//!
//! Modèle : écran Graphic II de [`sprite_formats::native::tms_graphic2::Screen`]
//! (indépendant de l'émulateur), dont les pixels opaques de la dernière
//! copie sont en outre comparés aux couleurs éditées. Les palettes de
//! msxec et d'openMSX ne sont pas celle de MAME retenue par l'éditeur : la
//! comparaison associe à chaque code attendu la couleur capturée la plus
//! fréquente, puis compte **tous** les pixels qui s'en écartent et exige
//! que deux codes différents aient deux couleurs différentes (comparaison
//! exacte à une permutation de palette près). Les données `.g2s` de la
//! cartouche doivent en outre être identiques à celles de `tms-graphic2`
//! pour le même projet sur l'ADAM (même VDP, même format).

use crate::adam::{Expected, g2_project, g2_screen, g2_tall, g2_wide};
use crate::msxemu::{MsxEmu, Shot, capture};
use sprite_core::{Project, Size};
use sprite_formats::export::{
    ExportScope, TMS_G2_BACKGROUND, TMS_G2_BACKGROUND_COLOUR, run_export,
};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Couleur capturée (r, g, b).
type Rgb = (u8, u8, u8);

/// Premier écart : (x, y, code attendu, couleur capturée).
type Mismatch = (u32, u32, u8, Rgb);

/// Résultat de la comparaison d'une capture : pixels différents, premier
/// écart (x, y, code attendu, RGB capturé), couleur retenue par code et
/// codes confondus (même couleur capturée).
struct Mapped {
    mismatches: usize,
    first: Option<Mismatch>,
    colours: BTreeMap<u8, Rgb>,
    merged: Vec<(u8, u8)>,
}

/// Compare `shot` à l'écran attendu à une permutation de palette près.
fn compare_mapped(shot: &Shot, screen: &Expected) -> Mapped {
    let rgb = |x: u32, y: u32| shot.get(x, y).map_or((0, 0, 0), |c| (c.r, c.g, c.b));
    let mut votes: BTreeMap<u8, BTreeMap<(u8, u8, u8), usize>> = BTreeMap::new();
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            *votes.entry(want).or_default().entry(rgb(x, y)).or_default() += 1;
        }
    }
    let colours: BTreeMap<u8, (u8, u8, u8)> = votes
        .iter()
        .filter_map(|(&code, v)| v.iter().max_by_key(|(_, n)| **n).map(|(c, _)| (code, *c)))
        .collect();
    let mut merged = Vec::new();
    for (&a, ca) in &colours {
        for (&b, cb) in colours.range(a + 1..) {
            if ca == cb {
                merged.push((a, b));
            }
        }
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            let got = rgb(x, y);
            if colours.get(&want) != Some(&got) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    Mapped {
        mismatches,
        first,
        colours,
        merged,
    }
}

/// Exporte `project` par `msx1-g2-rom` dans `dir` et assemble la cartouche ;
/// renvoie les données `.g2s` de la cartouche.
fn build(dir: &Path, project: &Project) -> Result<Vec<u8>, String> {
    let report = sprite_hardware::validate::validate_project(project);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    let files =
        run_export(project, "msx1-g2-rom", &ExportScope::Project).map_err(|e| e.to_string())?;
    let mut data = None;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
        if f.name.ends_with(".g2s") {
            data = Some(f.bytes.clone());
        }
    }
    let out = Command::new("sjasmplus")
        .args(["--nologo", "exemple.asm"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    data.ok_or_else(|| "pas de .g2s dans l'export msx1-g2-rom".into())
}

/// Données `tms-graphic2` du même projet converti vers le Coleco ADAM.
fn adam_data(project: &Project) -> Result<Vec<u8>, String> {
    let adam = convert_project(
        project,
        "coleco-adam",
        "sw-graphic2",
        ConversionOptions::default(),
    )
    .map_err(|e| e.to_string())?
    .project;
    let files =
        run_export(&adam, "tms-graphic2", &ExportScope::Project).map_err(|e| e.to_string())?;
    files
        .into_iter()
        .find(|f| f.name.ends_with(".g2s"))
        .map(|f| f.bytes)
        .ok_or_else(|| "pas de .g2s dans l'export tms-graphic2".into())
}

/// Les deux cas Graphic II, dans chaque émulateur de `emus` ; sous-répertoires
/// `g2-wide` et `g2-tall` de `dir`.
pub(crate) fn cases(
    dir: &Path,
    emus: &[MsxEmu],
    details: &mut Vec<String>,
) -> Result<bool, String> {
    let mut ok = true;
    for (n, tag, size, paint) in [
        (
            2,
            "g2-wide",
            Size::new(24, 16),
            g2_wide as fn(i32, i32) -> Option<u32>,
        ),
        (3, "g2-tall", Size::new(8, 56), g2_tall),
    ] {
        details.push(format!(
            "— cas {n} : sw-graphic2 (SCREEN 2), cartouche msx1-g2-rom, sprite {}×{} masqué sur fond rayé —",
            size.width, size.height
        ));
        let d = dir.join(tag);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let p = g2_project("msx1", size, paint)?;
        let data = build(&d, &p)?;
        let same = data == adam_data(&p)?;
        ok &= same;
        let (screen, opaque, wrong, positions) = g2_screen(&p)?;
        ok &= wrong == 0;
        details.push(format!(
            "  positions (colonne, ligne) {positions:?} ; fond : motifs ${:02X}/${:02X}, couleur ${:02X} ; pixels opaques de la 2ᵉ copie conformes à l'image éditée : {} sur {opaque} ; données .g2s identiques à tms-graphic2 (ADAM) : {}",
            TMS_G2_BACKGROUND[0],
            TMS_G2_BACKGROUND[1],
            TMS_G2_BACKGROUND_COLOUR,
            opaque - wrong,
            if same { "oui" } else { "NON" }
        ));
        for &emu in emus {
            let shot = capture(emu, &d, "exemple.rom", false)?;
            let m = compare_mapped(&shot, &screen);
            ok &= m.mismatches == 0 && m.merged.is_empty();
            details.push(format!("  émulateur : {}", shot.label));
            details.push(format!(
                "    écran ↔ modèle Graphic II (256×192, palette de l'émulateur) : {} pixel(s) différent(s), {} code(s) confondu(s)",
                m.mismatches,
                m.merged.len()
            ));
            details.push(format!("    couleurs capturées par code : {:?}", m.colours));
            if let Some(f) = m.first {
                details.push(format!(
                    "    premier écart (x, y, code attendu, RGB capturé) : {f:?}"
                ));
            }
        }
    }
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msx1_projects_are_compliant_and_match_the_adam_data() {
        for (size, paint) in [
            (Size::new(24, 16), g2_wide as fn(i32, i32) -> Option<u32>),
            (Size::new(8, 56), g2_tall),
        ] {
            let p = g2_project("msx1", size, paint).unwrap();
            assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
            let files = run_export(&p, "msx1-g2-rom", &ExportScope::Project).unwrap();
            let g2s = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
            assert_eq!(g2s.bytes, adam_data(&p).unwrap());
            let (_, opaque, wrong, positions) = g2_screen(&p).unwrap();
            assert!(opaque > 0 && wrong == 0 && positions.len() == 2);
        }
    }
}
