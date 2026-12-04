//! Vérification ZX Spectrum Next : `next-sprites` + programme `.nex` dans
//! l'émulateur **CSpect** (sous mono).
//!
//! Le programme d'exemple ([`next_example_nex`], sjasmplus `SAVENEX`)
//! écrit une palette **différente de la palette par défaut** (pour prouver
//! son chargement), les motifs et les attributs, puis affiche les sprites
//! sur un écran ULA noir. Positions choisies pour couvrir le coin supérieur
//! gauche de l'écran ULA (32, 32), une position quelconque, le bit X8
//! (x ≥ 256) et un recouvrement (le sprite de numéro supérieur est devant).
//!
//! CSpect est lancé avec `-w1 -zxnext -nodelay -sound -tv` dans le
//! répertoire de travail ; la touche F5 (XTest) écrit une capture
//! `<nom>_AAAA_MM_JJ___H_M_S.png` de 640×512 (surface 320×256 avec bordure,
//! pixels doublés) dans le répertoire courant ; l'écran ULA 256×192 commence
//! en (32, 32) de la surface. Le processus est ensuite tué (`kill -9`).
//! CSpect n'écrit aucun fichier de configuration sans l'option `-r`.

use crate::capture::{activate_window, send_keys};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef};
use sprite_formats::asm::{NextExample, NextSprite, next_example_nex};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::{PhysicalPalette, default_palette};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// CSpect : variable `CSPECT`, sinon `~/Logiciels/ZXNext/CSpect.exe`.
pub(crate) fn find_cspect() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CSPECT") {
        return Some(PathBuf::from(p));
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/ZXNext/CSpect.exe");
    p.exists().then_some(p)
}

/// Projet de test : deux frames, palette modifiée.
fn test_project(mode_id: &str) -> Result<Project, String> {
    let four = mode_id == "hw-sprite-4bit";
    let (_, mode) = find_mode("spectrum-next", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    if !four {
        // Entrées 0–31 : couleurs différentes de l'identité RGB332.
        for i in 0..32u32 {
            pal.entries[i as usize] = HwColor((i * 37 + 100) % 512);
        }
    }
    let transparent = if four { 3 } else { 0xE3 };
    let mut p = Project::new(
        "verif-next",
        "spectrum-next",
        mode_id,
        pal,
        Size::new(16, 16),
        transparent,
    )
    .map_err(|e| e.to_string())?;
    p.sheets[0].sprites[0].animations[0]
        .duplicate_frame(0)
        .map_err(|e| e.to_string())?;
    for fi in 0..2 {
        let f = p
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(fi))
            .map_err(|e| e.to_string())?;
        for pt in Size::new(16, 16).rect().points() {
            let v = if four {
                [0u32, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
                    [((pt.x + pt.y * 2 + fi as i32) % 15) as usize]
            } else {
                ((pt.x + pt.y * 3 + fi as i32 * 7) % 32) as u32
            };
            f.paint(pt, Ink::Color(v), mode.transparency);
            if (pt.x + pt.y + fi as i32) % 6 == 0 {
                f.paint(pt, Ink::Erase, mode.transparency);
            }
        }
    }
    Ok(p)
}

fn run_mode(dir: &Path, cspect: &Path, mode_id: &str) -> Result<(bool, Vec<String>), String> {
    let four = mode_id == "hw-sprite-4bit";
    let tag = if four { "4bit" } else { "8bit" };
    let (_, mode) = find_mode("spectrum-next", mode_id).ok_or("profil absent")?;
    let project = test_project(mode_id)?;
    let files =
        run_export(&project, "next-sprites", &ExportScope::Project).map_err(|e| e.to_string())?;
    let spr = &files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?
        .bytes;
    let nxp = &files
        .iter()
        .find(|f| f.name.ends_with(".nxp"))
        .ok_or("pas de .nxp")?
        .bytes;
    std::fs::write(dir.join(format!("{tag}.spr")), spr).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.nxp")), nxp).map_err(|e| e.to_string())?;
    // Sprites : (x, y, motif) ; 1 recouvre 0 ; 3 utilise X8.
    let sprites = [
        NextSprite {
            x: 32,
            y: 32,
            pattern: 0,
        },
        NextSprite {
            x: 40,
            y: 40,
            pattern: 1,
        },
        NextSprite {
            x: 150,
            y: 97,
            pattern: 0,
        },
        NextSprite {
            x: 272,
            y: 208,
            pattern: 1,
        },
    ];
    let offset = if four { 2 } else { 0 };
    let nex = format!("verif{tag}.nex");
    let src = next_example_nex(&NextExample {
        patterns: &format!("{tag}.spr"),
        pattern_bytes: spr.len(),
        palette: &format!("{tag}.nxp"),
        palette_entries: nxp.len() / 2,
        four_bit: four,
        palette_offset: offset,
        nex: &nex,
        sprites: &sprites,
        border: 0,
    });
    let asm = format!("verif-{tag}.asm");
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

    // Modèle de l'écran ULA (256×192) : noir, sprites 0 → 3 (le dernier devant).
    let phys = PhysicalPalette::Rgb {
        r_bits: 3,
        g_bits: 3,
        b_bits: 3,
    };
    let codes = &project.palettes[0].entries;
    let colour = |v: u32| {
        codes
            .get(v as usize)
            .and_then(|c| phys.to_rgba(*c))
            .unwrap_or(Rgba8::BLACK)
    };
    let mut screen = vec![Rgba8::BLACK; 256 * 192];
    for s in &sprites {
        let f = project
            .frame(SpriteRef::new(0, 0).anim(0).frame(s.pattern as usize))
            .map_err(|e| e.to_string())?;
        for p in Size::new(16, 16).rect().points() {
            if f.is_opaque(p, mode.transparency) {
                let (x, y) = (i32::from(s.x) - 32 + p.x, i32::from(s.y) - 32 + p.y);
                if (0..256).contains(&x) && (0..192).contains(&y) {
                    // Pixel 4 bits : la couleur est l'entrée offset × 16 + quartet de
                    // la palette des sprites, où le programme a écrit les 16 couleurs.
                    screen[(y * 256 + x) as usize] = colour(f.pixels.get(p).unwrap_or(0));
                }
            }
        }
    }

    let (cap, img) = capture_nex(dir, cspect, &nex)?;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..192u32 {
        for x in 0..256u32 {
            let want = screen[(y * 256 + x) as usize];
            let got = img.get((x + 32) * 2, (y + 32) * 2).unwrap_or(Rgba8::BLACK);
            if want.distance2(got) > 3 * 12 * 12 {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{} : 2 motifs, 4 sprites {:?}{}",
            mode.name,
            sprites
                .iter()
                .map(|s| (s.x, s.y, s.pattern))
                .collect::<Vec<_>>(),
            if four {
                ", offset de palette 2"
            } else {
                ", palette 0–31 modifiée"
            }
        ),
        format!(
            "  capture {}",
            cap.file_name().and_then(|n| n.to_str()).unwrap_or("")
        ),
        format!("  écran ULA CSpect ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute le programme `nex` (dans `dir`) dans CSpect, sur l'affichage
/// isolé de [`crate::capture::on_display`], et retourne la capture F5
/// (640×512 : surface 320×256, pixels doublés ; l'écran ULA commence en
/// (64, 64) de la capture).
pub(crate) fn capture_nex(
    dir: &Path,
    cspect: &Path,
    nex: &str,
) -> Result<(PathBuf, sprite_render::Image), String> {
    let mut child = crate::capture::on_display("mono")?
        .arg(cspect)
        .args(["-w1", "-zxnext", "-nodelay", "-sound", "-tv"])
        .arg(dir.join(nex))
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stem = nex.trim_end_matches(".nex").to_owned();
    let find_capture = || -> Option<PathBuf> {
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&format!("{stem}_")) && n.ends_with(".png"))
            })
            .max()
    };
    sleep(Duration::from_secs(4));
    // La fenêtre de CSpect (classe X11 « mono-sgen ») ne reçoit pas toujours
    // le focus à l'ouverture : activation, puis F5, jusqu'à trois essais.
    let mut cap = None;
    let mut last_err = String::new();
    for _ in 0..3 {
        let sent = activate_window(dir, "mono-sgen").and_then(|()| {
            sleep(Duration::from_secs(1));
            send_keys(dir, &["F5"])
        });
        if let Err(e) = sent {
            last_err = e;
        }
        sleep(Duration::from_secs(2));
        cap = find_capture();
        if cap.is_some() {
            break;
        }
    }
    // Arrêt forcé : CSpect ne se ferme pas tout seul (SIGKILL de l'enfant).
    let _ = child.kill();
    let _ = child.wait();
    let cap = cap.ok_or_else(|| format!("capture CSpect absente (F5 non reçu ?) {last_err}"))?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (640, 512) {
        return Err(format!(
            "capture CSpect de {}×{} (640×512 attendu)",
            img.size.width, img.size.height
        ));
    }
    Ok((cap, img))
}

/// Exécute la vérification Spectrum Next (8 et 4 bits).
pub fn run() -> Result<Outcome, String> {
    for tool in ["mono", "sjasmplus", "python3"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let cspect = find_cspect().ok_or("CSpect introuvable (variable CSPECT)")?;
    let dir = work_dir("next")?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : CSpect ({}) sous mono",
        cspect.display()
    )];
    for mode in ["hw-sprite-8bit", "hw-sprite-4bit"] {
        let (good, d) = run_mode(&dir, &cspect, mode)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "next",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for m in ["hw-sprite-8bit", "hw-sprite-4bit"] {
            let p = test_project(m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
