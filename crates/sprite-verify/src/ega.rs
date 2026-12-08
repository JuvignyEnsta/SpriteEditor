//! Vérification PC EGA : `ega-planar` + routine x86 `ega_draw_masked`
//! (modes 0Dh et 10h) dans l'émulateur **DOSBox** (`machine=ega`).
//!
//! Chaque cas assemble le programme `.COM` d'exemple de `ega-asm`
//! ([`ega_example_com`], vasm `vasmx86_std`) avec les données de
//! `ega-planar`, le lance dans DOSBox (configuration et `HOME` jetables,
//! rendu `surface`, `scaler=none`, `aspect=false`, dans l'affichage Xephyr
//! isolé ; voir `cga::run_dosbox`), capture la fenêtre et la compare pixel
//! par pixel à un modèle des quatre plans ([`ega::apply_masked`]) :
//!
//! - **0Dh** : sprite 21×13 (16 couleurs, pixels transparents, largeur non
//!   multiple de 8) en trois positions sur un fond qui contient huit
//!   valeurs différentes par octet, palette du BIOS (index = code RGBI) ;
//! - **0Dh, registres de palette remappés** : même image, seize registres
//!   chargés par `INT 10h`, `AX = 1002h`, avec des valeurs qui utilisent
//!   les bits 3 et 5 (couleurs secondaires) ; la couleur attendue suit la
//!   règle des modes 200 lignes ([`rgbi_of_200_line_register`] : seuls les
//!   bits 0 à 2 et le bit 4, intensité, comptent) ;
//! - **10h, palette par défaut** puis **10h, palette non triviale** (seize
//!   codes répartis sur les 64) : sprite 37×29 en trois positions.
//!
//! La variable `EGA_PROBE=<source.s>` assemble et lance un source quelconque
//! à la place des cas (essais), capture dans `sonde.png`.

use crate::cga::{compare, dosbox_version, file, run_dosbox};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{EgaExample, ega_example_com};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::ega;
use sprite_hardware::profiles::cga::PHYSICAL;
use sprite_hardware::profiles::ega::{DEFAULT_10H, PHYSICAL64, rgbi_of_200_line_register};
use std::path::Path;

/// Taille et positions du cas 0Dh (x multiple de 8, dans l'écran).
const SIZE_0DH: Size = Size::new(21, 13);
const POSITIONS_0DH: [(u16, u16); 3] = [(0, 0), (136, 93), (296, 187)];
/// Taille et positions des cas 10h.
const SIZE_10H: Size = Size::new(37, 29);
const POSITIONS_10H: [(u16, u16); 3] = [(0, 0), (304, 161), (600, 321)];
/// Fond, octet de chacun des plans 0 à 3 : huit valeurs par octet d'écran.
const FILL: [u8; 4] = [0x55, 0x33, 0x0F, 0x96];
/// Registres de palette du cas 0Dh remappé : bits 3 et 5 (couleurs
/// secondaires, ignorées en 200 lignes) mêlés aux bits 0 à 2 et 4.
const REMAP_0DH: [u8; 16] = [
    0x38, 0x07, 0x3F, 0x28, 0x10, 0x15, 0x2A, 0x0F, 0x31, 0x22, 0x1C, 0x08, 0x20, 0x3B, 0x16, 0x05,
];

/// Palette non triviale du 10h : seize codes distincts (pas de 23 modulo
/// 64, premier avec 64), dans un ordre sans rapport avec les index.
fn scrambled_10h() -> Vec<u32> {
    (0..16).map(|i| (i * 23 + 5) % 64).collect()
}

/// Projet de test : `size`, couleurs 0 à 15 et pixels transparents.
fn project(mode: &str, codes: &[u32], size: Size) -> Result<Project, String> {
    let mut p = Project::new(
        "verif-ega",
        "pc-ega",
        mode,
        Palette::new("p", codes.iter().copied().map(HwColor).collect()),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x * 5 + pt.y * 3 + pt.x / 7) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 6 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Un cas : projet `project`, registres `palette` (fichier `.pal`
/// éventuel), couleur d'une valeur de pixel `color`.
struct Case<'a> {
    name: &'a str,
    label: String,
    project: Project,
    palette: Option<Vec<u8>>,
    color: Box<dyn Fn(u8) -> Rgba8 + 'a>,
}

fn run_case(dir: &Path, case: Case<'_>) -> Result<(usize, Vec<String>), String> {
    let dir = dir.join(case.name);
    std::fs::create_dir_all(dir.join("c")).map_err(|e| e.to_string())?;
    let mode10h = case.project.mode == "sw-mode10h";
    let (size, positions, row_bytes, lines): (Size, &[(u16, u16)], usize, u32) = if mode10h {
        (SIZE_10H, &POSITIONS_10H, ega::ROW_BYTES_10H, 350)
    } else {
        (SIZE_0DH, &POSITIONS_0DH, ega::ROW_BYTES_0DH, 200)
    };
    let files = run_export(&case.project, "ega-planar", &ExportScope::Project)
        .map_err(|e| e.to_string())?;
    let data = file(&files, ".egs")?;
    std::fs::write(dir.join("sprite.egs"), data).map_err(|e| e.to_string())?;
    if let Some(pal) = &case.palette {
        std::fs::write(dir.join("sprite.pal"), pal).map_err(|e| e.to_string())?;
    }
    let src = ega_example_com(&EgaExample {
        mode10h,
        data: "sprite.egs",
        palette: case.palette.as_ref().map(|_| "sprite.pal"),
        width: size.width as u16,
        height: size.height as u16,
        fill: FILL,
        positions,
        wait_key: false,
    });
    let len = row_bytes * lines as usize;
    let mut planes = FILL.map(|b| vec![b; len]);
    let width_bytes = size.width.div_ceil(8) as usize;
    for &(x, y) in positions {
        let start = ega::offset(row_bytes, u32::from(x), u32::from(y));
        ega::apply_masked(&mut planes, data, width_bytes, row_bytes, start);
    }
    let cap = dir.join("capture-dosbox.png");
    run_dosbox(&dir, &src, "ega", &cap)?;
    let w = 8 * row_bytes as u32;
    let (n, first) = compare(&cap, w, lines, 1, |x, y| {
        (case.color)(ega::pixel_value(&planes, row_bytes, x, y))
    })?;
    let mut details = vec![format!(
        "  {} : sprite {}×{} masqué, positions {positions:?} : {n} pixel(s) différent(s)",
        case.label, size.width, size.height
    )];
    if let Some(f) = first {
        details.push(format!("    premier écart : {f}"));
    }
    Ok((n, details))
}

fn rgbi(code: u32) -> Rgba8 {
    PHYSICAL.to_rgba(HwColor(code)).unwrap_or(Rgba8::BLACK)
}

fn rgb64(code: u32) -> Rgba8 {
    PHYSICAL64.to_rgba(HwColor(code)).unwrap_or(Rgba8::BLACK)
}

fn hex(regs: &[u8]) -> String {
    regs.iter()
        .map(|v| format!("{v:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cas de la vérification.
fn cases() -> Result<Vec<Case<'static>>, String> {
    let identity: Vec<u32> = (0..16).collect();
    let scrambled = scrambled_10h();
    let scrambled_regs: Vec<u8> = scrambled.iter().map(|&c| c as u8).collect();
    let default_regs: Vec<u8> = DEFAULT_10H.iter().map(|&c| c as u8).collect();
    Ok(vec![
        Case {
            name: "0dh",
            label: "0Dh, palette du BIOS".into(),
            project: project("sw-mode0dh", &identity, SIZE_0DH)?,
            palette: None,
            color: Box::new(|v| rgbi(u32::from(v))),
        },
        Case {
            name: "0dh-remap",
            label: format!("0Dh, registres {}", hex(&REMAP_0DH)),
            project: project("sw-mode0dh", &identity, SIZE_0DH)?,
            palette: Some(REMAP_0DH.to_vec()),
            color: Box::new(|v| rgbi(rgbi_of_200_line_register(REMAP_0DH[usize::from(v)]))),
        },
        Case {
            name: "10h",
            label: format!("10h, palette par défaut {}", hex(&default_regs)),
            project: project("sw-mode10h", DEFAULT_10H, SIZE_10H)?,
            palette: Some(default_regs),
            color: Box::new(|v| rgb64(DEFAULT_10H[usize::from(v)])),
        },
        Case {
            name: "10h-palette",
            label: format!("10h, palette {}", hex(&scrambled_regs)),
            project: project("sw-mode10h", &scrambled, SIZE_10H)?,
            palette: Some(scrambled_regs),
            color: Box::new(move |v| rgb64(scrambled[usize::from(v)])),
        },
    ])
}

/// Exécute la vérification EGA.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("dosbox") {
        return Err("outil manquant : dosbox".into());
    }
    let dir = work_dir("ega")?;
    if let Ok(probe) = std::env::var("EGA_PROBE") {
        let src = std::fs::read_to_string(&probe).map_err(|e| e.to_string())?;
        let cap = dir.join("sonde.png");
        run_dosbox(&dir, &src, "ega", &cap)?;
        return Ok(Outcome {
            name: "ega",
            ok: true,
            details: vec![format!("sonde : {}", cap.display())],
        });
    }
    let mut details = vec![format!(
        "émulateur : {} (machine ega)",
        dosbox_version(&dir)
    )];
    let mut total = 0;
    for case in cases()? {
        let (n, d) = run_case(&dir, case)?;
        total += n;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "ega",
        ok: total == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for case in cases().unwrap() {
            let report = sprite_hardware::validate::validate_project(&case.project);
            assert!(!report.has_errors(), "{}", case.name);
        }
        let mut seen = scrambled_10h();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 16);
        // Le cas remappé n'est probant que si la règle des 200 lignes
        // change la couleur de nombreux registres par rapport à leur
        // lecture en 64 couleurs (28h : magenta foncé → noir ; 10h : vert
        // foncé → gris foncé).
        let differing = REMAP_0DH
            .iter()
            .filter(|&&v| rgb64(u32::from(v)) != rgbi(rgbi_of_200_line_register(v)))
            .count();
        assert_eq!(differing, 11);
        for &(x, y) in &POSITIONS_0DH {
            assert!(x % 8 == 0 && u32::from(x) + SIZE_0DH.width.div_ceil(8) * 8 <= 320);
            assert!(u32::from(y) + SIZE_0DH.height <= 200);
        }
        for &(x, y) in &POSITIONS_10H {
            assert!(x % 8 == 0 && u32::from(x) + SIZE_10H.width.div_ceil(8) * 8 <= 640);
            assert!(u32::from(y) + SIZE_10H.height <= 350);
        }
    }
}
