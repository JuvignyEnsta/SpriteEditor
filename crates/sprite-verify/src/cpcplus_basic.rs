//! Vérification de l'export **`cpcplus-basic`** (Locomotive BASIC 1.1,
//! sprites de l'ASIC par `POKE`, ADR-062) dans **cpcec** en mode Plus
//! (`-m3`), avec la **cartouche système** (`cpcplus.rom` : BASIC 1.1 et
//! AMSDOS), comme les cibles `cpcplus` et `cpc-basic`.
//!
//! Le programme exporté est placé sur une disquette (`cpc_dsk`) ; cpcec
//! choisit le BASIC dans le menu de la cartouche (F1) puis tape
//! `RUN"SPRITES`. Les cas déterministes sont exportés sans exemple
//! (`exemple=non`) et complétés de lignes qui fixent l'écran (`MODE 1`,
//! encre 0 et bordure noires) et appellent les sous-programmes du
//! programme (*afficher*, *cacher*) ; la capture (Xephyr, voir
//! [`crate::capture`]) est comparée **à tout l'écran attendu** (640 × 200
//! pixels du mode 2, fond noir partout ailleurs que sur le sprite), au point
//! près : la position absolue, l'octet fort de X (X ≥ 256), le raccord des
//! tuiles et l'effacement des frames cachées sont donc contrôlés.
//!
//! Le cas `exemple` lance le programme tel que l'utilisateur le reçoit
//! (exemple compris : frames enchaînées et déplacement) ; l'objet y bouge,
//! la capture est donc comparée à l'une des deux frames à la position où
//! l'objet est repéré, sur la ligne attendue.
//!
//! Ce que cette cible établit dans l'émulateur, avec la vraie cartouche :
//! le déverrouillage par `OUT &BC00` depuis le BASIC, la connexion
//! (`OUT &7F00,&B8`) et la déconnexion (`&A0`) de la page des registres,
//! le fait que le firmware et le BASIC ne la retirent pas entre deux
//! instructions (tous les `POKE` d'un chargement atteignent l'ASIC), le
//! retour de la RAM en `&4000` après `&A0` (octet `&A5` relu intact), le
//! plus grand programme possible (16 tuiles) sous `MEMORY &3FFF`, et le
//! format des couleurs (`RRRRBBBB`, `0000GGGG`).

use crate::capture::run_and_capture;
use crate::cpc::{ORIGIN, find_cpcec};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::cpc_dsk::{DskFile, basic_ascii, build};
use sprite_formats::png_io::decode_png;
use sprite_hardware::compose::tile_grid;
use sprite_hardware::model::{PhysicalPalette, default_palette};
use sprite_hardware::profiles::cpcplus::{is_composite_mode, x_magnification};
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

/// Fond : encre 0 et bordure noires (`INK 0,0`, `BORDER 0`).
const BACKGROUND: u32 = 0x000;

/// Un cas : étiquette, mode, taille de l'image, tuiles retirées de la pile,
/// nombre de frames, appels (frame, x, y) du sous-programme *afficher*
/// (le dernier fixe l'état attendu), exemple de l'export lancé.
struct Case {
    tag: &'static str,
    mode: &'static str,
    size: (u32, u32),
    omitted: &'static [(u8, u8)],
    frames: u32,
    calls: &'static [(u32, i32, i32)],
    example: bool,
}

/// Cas vérifiés.
const CASES: [Case; 6] = [
    // Sprite simple ×2, X ≥ 256 (octet fort de la position).
    Case {
        tag: "simple-x2",
        mode: "hw-sprite-x2",
        size: (16, 16),
        omitted: &[],
        frames: 1,
        calls: &[(0, 300, 60)],
        example: false,
    },
    // Méta-sprite 32×32 à ×1 : 4 tuiles.
    Case {
        tag: "meta-32x32-x1",
        mode: "hw-composite-x1",
        size: (32, 32),
        omitted: &[],
        frames: 1,
        calls: &[(0, 200, 80)],
        example: false,
    },
    // Méta-sprite 48×32 à ×4, tuile (2, 1) omise : 5 tuiles.
    Case {
        tag: "meta-48x32-x4-omise",
        mode: "hw-composite-x4",
        size: (48, 32),
        omitted: &[(2, 1)],
        frames: 1,
        calls: &[(0, 260, 100)],
        example: false,
    },
    // 16 tuiles (méta-sprite 64×64 à ×1) : les 16 sprites de l'ASIC, plus
    // grand programme possible (MEMORY &3FFF).
    Case {
        tag: "meta-64x64-x1-16-tuiles",
        mode: "hw-composite-x1",
        size: (64, 64),
        omitted: &[],
        frames: 1,
        calls: &[(0, 288, 68)],
        example: false,
    },
    // Animation : méta-sprite 32×16 à ×2 (2 tuiles) en 2 frames ; frame 0,
    // frame 1 au même endroit, puis déplacement : seule la frame 1 reste,
    // à la seconde position.
    Case {
        tag: "animation-2-frames",
        mode: "hw-composite-x2",
        size: (32, 16),
        omitted: &[],
        frames: 2,
        calls: &[(0, 100, 40), (1, 100, 40), (1, 420, 150)],
        example: false,
    },
    // Programme livré, exemple compris (frames enchaînées, déplacement).
    Case {
        tag: "exemple",
        mode: "hw-composite-x2",
        size: (32, 16),
        omitted: &[],
        frames: 2,
        calls: &[],
        example: true,
    },
];

fn rgb12(c: u32) -> Rgba8 {
    let phys = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };
    phys.to_rgba(HwColor(c)).unwrap_or(Rgba8::BLACK)
}

/// Index du point (`x`, `y`) de la frame `f` (0 = transparent) : motif qui
/// rend visibles les raccords de tuiles et distingue les frames.
fn value(x: u32, y: u32, f: u32) -> u32 {
    if (x * 3 + y + f).is_multiple_of(11) {
        0
    } else {
        (x + 2 * y + x / 16 * 3 + 3 * f) % 7 + 1
    }
}

/// Projet de test : couleurs vives, distinctes du fond noir ; en mode
/// méta-sprite, grille de tuiles moins `omitted` (cases laissées vides).
fn test_project(case: &Case) -> Result<Project, String> {
    let (_, mode) = find_mode("cpc-plus", case.mode).ok_or("profil absent")?;
    let size = Size::new(case.size.0, case.size.1);
    let mut pal = default_palette(mode);
    for (i, c) in [0xF00u32, 0x0F0, 0x00F, 0xFF0, 0x0FF, 0xF0F, 0xFFF]
        .iter()
        .enumerate()
    {
        pal.entries[i + 1] = HwColor(*c);
    }
    let mut p = Project::new("verif-cpcplus-basic", "cpc-plus", case.mode, pal, size, 0)
        .map_err(|e| e.to_string())?;
    if let Some(rule) = mode.composition {
        let mut stack = tile_grid(rule, size);
        stack.layers.retain(|l| {
            l.kind
                .tile()
                .is_none_or(|(c, r)| !case.omitted.contains(&(c, r)))
        });
        p.sheets[0].sprites[0].layers = Some(stack);
    }
    let anim = &mut p.sheets[0].sprites[0].animations[0];
    for _ in 1..case.frames {
        anim.duplicate_frame(0).map_err(|e| e.to_string())?;
    }
    for f in 0..case.frames {
        let frame = p
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(f as usize))
            .map_err(|e| e.to_string())?;
        for pt in size.rect().points() {
            let cell = ((pt.x / 16) as u8, (pt.y / 16) as u8);
            let v = if case.omitted.contains(&cell) {
                0
            } else {
                value(pt.x as u32, pt.y as u32, f)
            };
            frame.paint(pt, Ink::Color(v), Transparency::Index(0));
        }
    }
    Ok(p)
}

/// Numéro de la ligne du sous-programme *afficher* (repérée par son code,
/// indépendant de la langue des commentaires).
fn show_line(text: &str) -> Option<u32> {
    text.lines()
        .find(|l| l.contains(" OUT &7F00,&B8:FOR n=b(s,f) TO"))
        .and_then(|l| l.split(' ').next())
        .and_then(|n| n.parse().ok())
}

fn run_case(dir: &Path, cpcec: &Path, case: &Case) -> Result<(bool, Vec<String>), String> {
    let (_, mode) = find_mode("cpc-plus", case.mode).ok_or("profil absent")?;
    let xmag = x_magnification(case.mode).ok_or("agrandissement inconnu")?;
    let project = test_project(case)?;
    let report = sprite_hardware::validate::validate_project(&project);
    if report.has_errors() {
        return Err(format!("{} : projet de test non conforme", case.tag));
    }
    let opts: &[&str] = if case.example { &[] } else { &["exemple=non"] };
    let options = ExportOptions::parse(opts.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "cpcplus-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    let text = String::from_utf8_lossy(&bas.bytes).replace("\r\n", "\n");
    let show = show_line(&text).ok_or("sous-programme afficher introuvable")?;
    let mut program = text.clone();
    if !case.example {
        // &A5 rangé en RAM à &4000 (page retirée) doit s'y retrouver après
        // les appels, qui connectent puis retirent la page : sinon la
        // lecture rendrait le quartet d'un pixel de sprite (5) et le
        // message, affiché à l'écran, ferait échouer la comparaison.
        let mut extra = vec!["30000 MODE 1:BORDER 0:INK 0,0:POKE &4000,&A5".to_owned()];
        let mut line = 30010;
        for &(f, x, y) in case.calls {
            extra.push(format!("{line} s=0:f={f}:x={x}:y={y}:GOSUB {show}"));
            line += 10;
        }
        extra.push(format!(
            "{line} IF PEEK(&4000)<>&A5 THEN PRINT\"RMR2 &A0 ?\""
        ));
        line += 10;
        extra.push(format!("{line} GOTO {line}"));
        program = format!("{text}{}\n", extra.join("\n"));
    }
    let out = dir.join(case.tag);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    std::fs::write(out.join("verif.bas"), &program).map_err(|e| e.to_string())?;
    let ascii = basic_ascii(&program);
    let dsk = build(&[DskFile {
        name: "SPRITES.BAS",
        bytes: &ascii,
    }])
    .map_err(|e| e.to_string())?;
    let dsk_path = out.join("verif.dsk");
    std::fs::write(&dsk_path, dsk).map_err(|e| e.to_string())?;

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
    let (w, h) = case.size;
    let frames: Vec<_> = (0..case.frames as usize)
        .map(|f| project.frame(SpriteRef::new(0, 0).anim(0).frame(f)))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    // Couleur attendue du point (X en pixels du mode 2, Y en lignes) de la
    // frame `f` placée en (ox, oy).
    let at = |f: usize, ox: i32, oy: i32, x: i32, y: i32| -> u32 {
        let (px, py) = ((x - ox).div_euclid(xmag as i32), y - oy);
        if x < ox || px >= w as i32 || py < 0 || py >= h as i32 {
            return BACKGROUND;
        }
        let p = Point::new(px, py);
        if frames[f].is_opaque(p, mode.transparency) {
            ctx.codes[frames[f].pixels.get(p).unwrap_or(0) as usize].0
        } else {
            BACKGROUND
        }
    };
    // Chargement : 256 POKE par sprite de l'ASIC ; dans cpcec, 16 tuiles
    // sont chargées un peu avant 54 s après le lancement, démarrage compris
    // (à 54 s, écran effacé mais sprite pas encore affiché).
    let asic_sprites = text
        .lines()
        .filter(|l| l.contains(" DATA \""))
        .count()
        .saturating_sub(1)
        / 4;
    let secs = 20 + 3 * asic_sprites as u64;
    let mut details = Vec::new();
    let attempts = if case.example { 3 } else { 1 };
    for attempt in 1..=attempts {
        let cap = out.join(format!("capture-{attempt}.png"));
        let mut cmd = Command::new(cpcec);
        cmd.args(["-m3", "-O", "-S", "-+"]).arg(&dsk_path);
        if let Some(parent) = cpcec.parent() {
            cmd.current_dir(parent);
        }
        run_and_capture(&mut cmd, "cpcec", secs, &cap)?;
        let img = decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let got = |x: i32, y: i32| {
            img.get(ORIGIN.0 + x as u32, ORIGIN.1 + 2 * y as u32)
                .map(classify)
        };
        let (frame, ox, oy) = if case.example {
            // Objet repéré : premier point non noir de l'écran ; la frame
            // affichée est celle qui correspond à cette position.
            let mut found = None;
            'scan: for y in 0..200 {
                for x in 0..640 {
                    if got(x, y).is_some_and(|c| c != BACKGROUND) {
                        found = Some((x, y));
                        break 'scan;
                    }
                }
            }
            let Some((x, y)) = found else {
                details.push(format!(
                    "{} : essai {attempt}, aucun sprite à l'écran",
                    case.tag
                ));
                continue;
            };
            let oy = (200 - h as i32) / 2;
            let best = (0..frames.len())
                .flat_map(|f| {
                    let first = (0..h as i32)
                        .flat_map(|py| (0..w as i32).map(move |px| (px, py)))
                        .find(|&(px, py)| {
                            frames[f].is_opaque(Point::new(px, py), mode.transparency)
                        });
                    first.map(|(px, py)| (f, x - px * xmag as i32, y - py))
                })
                .filter(|&(_, _, y0)| y0 == oy)
                .min_by_key(|&(f, ox, oy)| mismatches(&got, |x, y| at(f, ox, oy, x, y)).0);
            match best {
                Some(b) => b,
                None => {
                    details.push(format!(
                        "{} : essai {attempt}, objet hors de la ligne attendue ({x}, {y})",
                        case.tag
                    ));
                    continue;
                }
            }
        } else {
            let &(f, x, y) = case.calls.last().ok_or("aucun appel")?;
            (f as usize, x, y)
        };
        let (count, first) = mismatches(&got, |x, y| at(frame, ox, oy, x, y));
        let tiles_used = if is_composite_mode(case.mode) {
            format!(
                "{} tuile(s) par frame",
                sprite.layers.as_ref().map_or(0, |s| s.layers.len())
            )
        } else {
            "sprite simple".into()
        };
        details.push(format!(
            "{} ({}, {w}×{h}, {tiles_used}, {} frame(s), omises {:?}) : {} ; écran entier comparé (640×200) : {count} écart(s), frame {frame} attendue en ({ox}, {oy})",
            case.tag,
            case.mode,
            case.frames,
            case.omitted,
            if case.example {
                format!("exemple livré, essai {attempt}")
            } else {
                format!(
                    "appels {:?}, RAM &4000 relue intacte après &A0, capture {secs} s après le lancement de cpcec",
                    case.calls
                )
            }
        ));
        if let Some(f) = first {
            details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
        }
        if count == 0 {
            return Ok((true, details));
        }
    }
    Ok((false, details))
}

/// Écarts entre la capture (`got`) et l'écran attendu (`want`) sur les
/// 640 × 200 points de l'écran : nombre et premier écart.
type Mismatch = (i32, i32, u32, Option<u32>);

fn mismatches(
    got: &impl Fn(i32, i32) -> Option<u32>,
    want: impl Fn(i32, i32) -> u32,
) -> (u32, Option<Mismatch>) {
    let mut n = 0;
    let mut first = None;
    for y in 0..200 {
        for x in 0..640 {
            let (w, g) = (want(x, y), got(x, y));
            if g != Some(w) {
                n += 1;
                first.get_or_insert((x, y, w, g));
            }
        }
    }
    (n, first)
}

/// Exécute la vérification de `cpcplus-basic`.
pub fn run() -> Result<Outcome, String> {
    let cpcec = find_cpcec("cpcec").ok_or("cpcec introuvable")?;
    let rom = cpcec.with_file_name("cpcplus.rom");
    if !rom.exists() {
        return Err(format!("cartouche système absente : {}", rom.display()));
    }
    let dir = work_dir("cpcplus-basic")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} (-m3, Plus, cartouche système {})",
        cpcec.display(),
        rom.display()
    )];
    for case in &CASES {
        let (good, d) = run_case(&dir, &cpcec, case)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cpcplus-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_export() {
        for case in &CASES {
            let p = test_project(case).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} : {r:?}", case.tag);
            let files = run_export_with(
                &p,
                "cpcplus-basic",
                &ExportScope::Project,
                &ExportOptions::parse(["exemple=non"]).unwrap(),
            )
            .unwrap();
            let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
            let text = String::from_utf8_lossy(&bas.bytes).replace("\r\n", "\n");
            assert!(show_line(&text).is_some(), "{}", case.tag);
        }
    }
}
