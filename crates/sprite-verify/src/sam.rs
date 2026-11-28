//! Vérification SAM Coupé : `sam-linear` (masqué) + CLUT + routine Z80
//! `sam_draw_masked` dans l'émulateur **SimCoupe**.
//!
//! Le programme d'exemple ([`sam_example_sbt`], fichier `.sbt` chargé en
//! `&8000` et lancé par SimCoupe) écrit la CLUT, remplit l'écran MODE 4
//! (page 4) d'un octet de fond, affiche le sprite en deux positions puis
//! s'arrête (`DI : HALT`). SimCoupe est lancé avec un `HOME` jetable (la
//! configuration de l'utilisateur n'est jamais touchée) ; la touche F7
//! (`SaveSSX`) écrit l'**écran brut** (`simcNNNN.ssx` : 24 576 octets de
//! mémoire écran MODE 4 suivis des 16 valeurs de CLUT), comparé **octet par
//! octet** au modèle attendu. Aucune capture de fenêtre n'est nécessaire.

use crate::capture::send_keys;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::sam_example_sbt;
use sprite_formats::export::{ExportScope, run_export};
use sprite_hardware::model::default_palette;
use sprite_hardware::{ColorContext, find_mode};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Positions de test (ligne, colonne d'octet) : un coin, une position au
/// milieu et une près du bord droit.
const POSITIONS: [(u8, u8); 3] = [(0, 0), (77, 45), (170, 119)];
/// Octet de fond (pixels CLUT 3 et 12).
const FILL: u8 = 0x3C;
/// Taille du sprite.
const SIZE: Size = Size::new(16, 16);

/// Projet de test : motif utilisant les 16 entrées, avec des pixels
/// transparents.
pub(crate) fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("sam-coupe", "sw-mode4").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-sam",
        "sam-coupe",
        "sw-mode4",
        default_palette(mode),
        SIZE,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x + pt.y * 5) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x * 3 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Écran attendu après le programme (24 576 octets).
fn expected_screen(data: &[u8], wb: usize, h: usize) -> Vec<u8> {
    let mut mem = vec![FILL; 24576];
    for &(y0, xb0) in &POSITIONS {
        let mut i = 0;
        for row in 0..h {
            for c in 0..wb {
                let (m, d) = (data[i], data[i + 1]);
                i += 2;
                let a = (y0 as usize + row) * 128 + xb0 as usize + c;
                mem[a] = (mem[a] & m) | d;
            }
        }
    }
    mem
}

/// Exécute la vérification SAM Coupé.
pub fn run() -> Result<Outcome, String> {
    for tool in ["simcoupe", "sjasmplus", "python3"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("sam")?;
    let project = test_project()?;
    let (_, mode) = find_mode("sam-coupe", "sw-mode4").ok_or("profil absent")?;
    let files =
        run_export(&project, "sam-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".sam4"))
        .ok_or("pas de .sam4")?
        .bytes;
    let clut = &files
        .iter()
        .find(|f| f.name.ends_with(".clut"))
        .ok_or("pas de .clut")?
        .bytes;
    let wb = (SIZE.width / 2) as usize;
    let h = SIZE.height as usize;
    std::fs::write(dir.join("sprite.sam4"), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.clut"), clut).map_err(|e| e.to_string())?;
    let asm = sam_example_sbt(
        "sprite.sam4",
        "sprite.clut",
        "verif.sbt",
        FILL,
        wb as u8,
        h as u8,
        &POSITIONS,
    );
    std::fs::write(dir.join("verif.asm"), asm).map_err(|e| e.to_string())?;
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

    // Contrôle « dessin = données » : l'écran attendu, décodé avec la CLUT,
    // redonne les couleurs du sprite à la première position.
    let screen = expected_screen(data, wb, h);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let mut drawing = 0;
    for p in SIZE.rect().points() {
        let byte = screen[p.y as usize * 128 + p.x as usize / 2];
        let pen = if p.x % 2 == 0 { byte >> 4 } else { byte & 15 };
        let want = if frame.is_opaque(p, mode.transparency) {
            frame.pixels.get(p).unwrap_or(0) as u8
        } else if p.x % 2 == 0 {
            FILL >> 4
        } else {
            FILL & 15
        };
        let code_ok =
            ctx.codes.get(pen as usize).map(|c| c.0) == ctx.codes.get(want as usize).map(|c| c.0);
        if pen != want || !code_ok {
            drawing += 1;
        }
    }

    // SimCoupe avec un HOME jetable.
    let home = dir.join("home");
    let outdir = dir.join("out");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
    let sbt = dir
        .join("verif.sbt")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut child = crate::capture::on_display("simcoupe")?
        .env("HOME", &home)
        .args([
            "-firstrun",
            "0",
            "-visiblearea",
            "0",
            "-smooth",
            "0",
            "-outpath",
        ])
        .arg(&outdir)
        .args(["-fkeys", "F7=SaveSSX,F10=ExitApp"])
        .arg(&sbt)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(9));
    let keys = send_keys(&dir, &["F7"]);
    sleep(Duration::from_secs(2));
    // Fermeture : F10, puis arrêt forcé si nécessaire.
    let _ = send_keys(&dir, &["F10"]);
    sleep(Duration::from_secs(1));
    let _ = child.kill();
    let _ = child.wait();
    keys?;
    // SimCoupe numérote toutes ses captures (simc0000.png, simc0001.ssx…).
    let ssx_path = std::fs::read_dir(&outdir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "ssx"))
        .ok_or("capture SSX absente : la fenêtre de SimCoupe avait-elle le focus ?")?;
    let ssx = std::fs::read(&ssx_path).map_err(|e| {
        format!("capture SSX absente ({e}) : la fenêtre de SimCoupe avait-elle le focus ?")
    })?;
    let mut want = screen.clone();
    want.extend_from_slice(clut);
    let diff =
        ssx.iter().zip(&want).filter(|(a, b)| a != b).count() + ssx.len().abs_diff(want.len());
    let first = ssx.iter().zip(&want).position(|(a, b)| a != b);
    let mut details = vec![
        format!("émulateur : SimCoupe (HOME jetable {})", home.display()),
        format!(
            "sprite {}×{} masqué, MODE 4, positions (ligne, octet) {POSITIONS:?}, fond &{FILL:02X}",
            SIZE.width, SIZE.height
        ),
        format!("  contrôle dessin ↔ données exportées : {drawing} écart(s)"),
        format!(
            "  écran SSX ({} octets) ↔ attendu ({} octets = écran + CLUT) : {diff} octet(s) différent(s)",
            ssx.len(),
            want.len()
        ),
    ];
    if let Some(i) = first {
        details.push(format!(
            "  premier écart à l'octet {i} : attendu {:02X}, lu {:02X}",
            want[i], ssx[i]
        ));
    }
    let mut ok = diff == 0 && drawing == 0;
    for n in 1..=3u8 {
        match run_mode(&dir, n) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("MODE {n} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "sam",
        ok,
        details,
    })
}

/// CLUT de test des MODE 1 à 3 : 16 codes distincts, différents de la
/// palette par défaut.
const MODE_CLUT: [u32; 16] = [
    2, 21, 40, 59, 78, 97, 116, 7, 9, 30, 49, 68, 87, 106, 125, 15,
];

/// Projet de test d'un MODE 1, 2 ou 3.
pub(crate) fn mode_project(n: u8) -> Result<Project, String> {
    let mode_id = format!("sw-mode{n}");
    let (_, mode) = find_mode("sam-coupe", &mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        *e = sprite_core::HwColor(MODE_CLUT[i]);
    }
    let size = Size::new(16, 16);
    let mut p = Project::new("verif-sam", "sam-coupe", &mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = match n {
            // Bloc 8×8 (MODE 1) ou cellule 8×1 (MODE 2) : deux index de la même moitié.
            1 | 2 => {
                let cell = if n == 1 {
                    (pt.x / 8 + pt.y / 8 * 2) as u32
                } else {
                    (pt.x / 8 + pt.y * 2) as u32
                };
                let half = (cell % 2) * 8;
                let (a, b) = (half + cell % 7, half + (cell * 3 + 1) % 8);
                let (a, b) = if a == b {
                    (a, half + (a + 1) % 8)
                } else {
                    (a, b)
                };
                if (pt.x + pt.y) % 3 == 0 { a } else { b }
            }
            _ => ((pt.x + pt.y * 3) % 4) as u32,
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x * 2 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Adresse (relative à la page écran) d'un octet de bitmap en MODE 1
/// (disposition du Spectrum).
pub(crate) fn mode1_addr(y: usize, xb: usize) -> usize {
    (y & 0xC0) << 5 | (y & 7) << 8 | (y & 0x38) << 2 | xb
}

/// Vérifie un MODE 1, 2 ou 3 : mémoire brute (SSX) et écran rendu (PNG).
fn run_mode(dir: &std::path::Path, n: u8) -> Result<(bool, Vec<String>), String> {
    use sprite_formats::asm::{SamModeExample, sam_mode_example_sbt};
    use sprite_hardware::profiles::sam::PALETTE;
    let project = mode_project(n)?;
    let files =
        run_export(&project, "sam-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(&format!(".sam{n}")))
        .ok_or("données absentes")?
        .bytes
        .clone();
    let clut = files
        .iter()
        .find(|f| f.name.ends_with(".clut"))
        .ok_or("pas de .clut")?
        .bytes
        .clone();
    let tag = format!("mode{n}");
    std::fs::write(dir.join(format!("{tag}.dat")), &data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.clut")), &clut).map_err(|e| e.to_string())?;
    let (h, wb) = (16usize, if n == 3 { 4usize } else { 2 });
    let positions: [(u8, u8); 3] = match n {
        1 => [(0, 0), (80, 13), (176, 30)],
        2 => [(0, 0), (77, 13), (176, 30)],
        _ => [(0, 0), (77, 45), (176, 124)],
    };
    let (fill, fill_attr) = (if n == 3 { 0x1B } else { 0x55 }, 0x0Eu8);
    let src = sam_mode_example_sbt(&SamModeExample {
        mode: n,
        data: &format!("{tag}.dat"),
        palette: &format!("{tag}.clut"),
        sbt: &format!("{tag}.sbt"),
        fill,
        fill_attr,
        width_bytes: wb as u8,
        height: h as u8,
        positions: &positions,
    });
    std::fs::write(dir.join(format!("{tag}.asm")), src).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", &format!("{tag}.asm")])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Modèle de la mémoire écran (bitmap, attributs) après le programme.
    let (bitmap_len, attr_len) = match n {
        1 => (6144, 768),
        2 => (6144, 6144),
        _ => (24576, 0),
    };
    let mut bitmap = vec![fill; bitmap_len];
    let mut attrs = vec![fill_attr; attr_len];
    for &(y0, xb0) in &positions {
        let (y0, xb0) = (y0 as usize, xb0 as usize);
        match n {
            1 => {
                for r in 0..h {
                    for c in 0..wb {
                        let (m, d) = (data[(r * wb + c) * 2], data[(r * wb + c) * 2 + 1]);
                        let a = mode1_addr(y0 + r, xb0 + c);
                        bitmap[a] = (bitmap[a] & m) | d;
                    }
                }
                let base = h * wb * 2;
                for br in 0..h.div_ceil(8) {
                    for c in 0..wb {
                        attrs[(y0 / 8 + br) * 32 + xb0 + c] = data[base + br * wb + c];
                    }
                }
            }
            2 => {
                for r in 0..h {
                    for c in 0..wb {
                        let d = &data[(r * wb + c) * 4..][..4];
                        let a = (y0 + r) * 32 + xb0 + c;
                        bitmap[a] = (bitmap[a] & d[0]) | d[1];
                        if d[0] != 0xFF {
                            attrs[a] = (attrs[a] & d[3]) | d[2];
                        }
                    }
                }
            }
            _ => {
                for r in 0..h {
                    for c in 0..wb {
                        let (m, d) = (data[(r * wb + c) * 2], data[(r * wb + c) * 2 + 1]);
                        let a = (y0 + r) * 128 + xb0 + c;
                        bitmap[a] = (bitmap[a] & m) | d;
                    }
                }
            }
        }
    }
    // Écran rendu attendu : index de CLUT par pixel.
    let width = if n == 3 { 512 } else { 256 };
    let pixel = |x: usize, y: usize| -> usize {
        match n {
            1 | 2 => {
                let (b, a) = if n == 1 {
                    (bitmap[mode1_addr(y, x / 8)], attrs[(y / 8) * 32 + x / 8])
                } else {
                    (bitmap[y * 32 + x / 8], attrs[y * 32 + x / 8])
                };
                let bright = usize::from(a >> 6 & 1) * 8;
                if b & (0x80 >> (x % 8)) != 0 {
                    (a & 7) as usize + bright
                } else {
                    (a >> 3 & 7) as usize + bright
                }
            }
            // MODE 3 : la valeur de pixel v affiche l'entrée [0, 2, 1, 3][v].
            _ => {
                sprite_formats::native::sam::MODE3_PIXEL_OF_ENTRY
                    [(bitmap[y * 128 + x / 4] >> (6 - 2 * (x % 4)) & 3) as usize]
                    as usize
            }
        }
    };

    // SimCoupe : F7 (écran brut) puis F9 (image rendue), HOME jetable.
    let home = dir.join(format!("home-{tag}"));
    let outdir = dir.join(format!("out-{tag}"));
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
    let sbt = dir
        .join(format!("{tag}.sbt"))
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut child = crate::capture::on_display("simcoupe")?
        .env("HOME", &home)
        .args([
            "-firstrun",
            "0",
            "-visiblearea",
            "0",
            "-smooth",
            "0",
            "-outpath",
        ])
        .arg(&outdir)
        .args(["-fkeys", "F7=SaveSSX,F9=SavePNG,F10=ExitApp"])
        .arg(&sbt)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(9));
    let keys = send_keys(dir, &["F7", "F9"]);
    sleep(Duration::from_secs(2));
    let _ = send_keys(dir, &["F10"]);
    sleep(Duration::from_secs(1));
    let _ = child.kill();
    let _ = child.wait();
    keys?;
    let find = |ext: &str| {
        std::fs::read_dir(&outdir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == ext))
    };
    let ssx =
        std::fs::read(find("ssx").ok_or("capture SSX absente")?).map_err(|e| e.to_string())?;
    let mut want = bitmap.clone();
    want.extend_from_slice(&attrs);
    if n == 3 {
        // SimCoupe n'enregistre que 4 entrées en MODE 3, dans l'ordre des
        // valeurs de pixel : entrées 0, 2, 1, 3.
        want.extend([clut[0], clut[2], clut[1], clut[3]]);
    } else {
        want.extend_from_slice(&clut);
    }
    let mem_diff =
        ssx.iter().zip(&want).filter(|(a, b)| a != b).count() + ssx.len().abs_diff(want.len());
    let img = sprite_formats::png_io::decode_png(
        &std::fs::read(find("png").ok_or("capture PNG absente")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let (sx, sy) = (
        (img.size.width as usize / width).max(1),
        (img.size.height as usize / 192).max(1),
    );
    let (mut px_diff, mut first) = (0, None);
    for y in 0..192usize {
        for x in 0..width {
            let entry = pixel(x, y);
            let want = PALETTE[MODE_CLUT[entry] as usize].rgb;
            let got = img
                .get((x * sx) as u32, (y * sy) as u32)
                .unwrap_or(sprite_core::Rgba8::BLACK);
            if want.distance2(got) > 3 * 6 * 6 {
                px_diff += 1;
                first.get_or_insert((x, y, entry, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "MODE {n} : sprite 16×16 masqué, positions (ligne, octet) {positions:?}, CLUT personnalisée"
        ),
        format!(
            "  mémoire SSX ({} octets) ↔ attendu ({} octets) : {mem_diff} octet(s) différent(s)",
            ssx.len(),
            want.len()
        ),
        format!(
            "  écran rendu PNG {}×{} ↔ attendu ({width}×192) : {px_diff} pixel(s) différent(s)",
            img.size.width, img.size.height
        ),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, entrée de CLUT, attendu, capturé) : {f:?}"
        ));
    }
    Ok((mem_diff == 0 && px_diff == 0, details))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_is_compliant() {
        let p = test_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
    }

    #[test]
    fn positions_fit_on_screen() {
        for (y, xb) in POSITIONS {
            assert!(y as u32 + SIZE.height <= 192 && xb as u32 + SIZE.width / 2 <= 128);
        }
    }
}
