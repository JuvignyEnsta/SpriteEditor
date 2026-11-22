//! Vérification Spectrum : `zx-linear` + `zx_draw_masked` dans Fuse.

use crate::{Outcome, has, work_dir};
use sprite_core::{Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::zx_example_program;
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::{decode_png, encode_png};
use sprite_hardware::model::default_palette;
use sprite_hardware::{ColorContext, find_mode};
use sprite_render::Image;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const W: u32 = 24;
const H: u32 = 16;
/// Positions de test : (ligne écran, colonne) — alignée, puis au pixel près.
const POSITIONS: [(u8, u8); 2] = [(16, 2), (101, 20)];

/// Couleur Spectrum normalisée : (couleur 0–7, bright) avec noir = (0, false).
type Zx = (u8, bool);

fn norm(code: u32) -> Zx {
    let c = (code & 7) as u8;
    if c == 0 {
        (0, false)
    } else {
        (c, code & 8 != 0)
    }
}

/// Projet de test : sprite 24×16 masqué, deux couleurs de même luminosité
/// par bloc, pixels transparents en motif.
pub fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-zx",
        "zx-spectrum",
        "sw-attr8x8",
        default_palette(mode),
        Size::new(W, H),
        0,
    )
    .map_err(|e| e.to_string())?;
    let pairs: [[u32; 2]; 6] = [[2, 6], [9, 14], [4, 7], [11, 13], [0, 10], [5, 3]];
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in Size::new(W, H).rect().points() {
        let cell = (pt.y / 8 * 3 + pt.x / 8) as usize;
        let colour = pairs[cell][((pt.x * 3 + pt.y) % 2) as usize];
        f.paint(pt, Ink::Color(colour), Transparency::Mask);
        if (pt.x + 2 * pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Modèle de l'écran après exécution du programme d'exemple (indépendant
/// du Z80) : fond rayé + application des octets exportés.
fn expected_screen(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut bitmap = vec![0u8; 256 * 192 / 8];
    let mut attrs = vec![0x38u8; 768];
    let idx = |x_byte: usize, y: usize| y * 32 + x_byte; // modèle linéaire
    for y in 0..192 {
        for xb in 0..32 {
            bitmap[idx(xb, y)] = if y % 2 == 0 { 0xAA } else { 0x55 };
        }
    }
    let wb = (W / 8) as usize;
    for &(y0, col) in &POSITIONS {
        let mut i = 0;
        for row in 0..H as usize {
            for c in 0..wb {
                let (m, g) = (data[i], data[i + 1]);
                i += 2;
                let b = &mut bitmap[idx(col as usize + c, y0 as usize + row)];
                *b = (*b & m) | g;
            }
        }
        let arow0 = (y0 / 8) as usize;
        for r in 0..(H as usize).div_ceil(8) {
            for c in 0..wb {
                attrs[(arow0 + r) * 32 + col as usize + c] = data[i];
                i += 1;
            }
        }
    }
    (bitmap, attrs)
}

fn zx_at(bitmap: &[u8], attrs: &[u8], x: usize, y: usize) -> Zx {
    let bit = bitmap[y * 32 + x / 8] & (0x80 >> (x % 8)) != 0;
    let a = attrs[(y / 8) * 32 + x / 8];
    let bright = a & 0x40 != 0;
    let c = if bit { a & 7 } else { (a >> 3) & 7 };
    norm(c as u32 + if bright { 8 } else { 0 })
}

/// Classe une couleur de capture Fuse (niveaux ≈ 0xC5 normal, 0xFF brillant).
fn classify(c: Rgba8) -> Zx {
    let on = |v: u8| v > 0x60;
    let colour = (on(c.g) as u8) << 2 | (on(c.r) as u8) << 1 | on(c.b) as u8;
    let bright = c.r.max(c.g).max(c.b) >= 0xE8;
    norm(colour as u32 + if bright { 8 } else { 0 })
}

fn zx_rgb(z: Zx) -> Rgba8 {
    let level = if z.1 { 0xFF } else { 0xC5 };
    let c = z.0;
    Rgba8::rgb(
        if c & 2 != 0 { level } else { 0 },
        if c & 4 != 0 { level } else { 0 },
        if c & 1 != 0 { level } else { 0 },
    )
}

/// Capture le contenu de la fenêtre X11 dont le nom de classe est `class`.
pub fn capture_window(class: &str, out: &Path) -> Result<(), String> {
    let tree = Command::new("xwininfo")
        .args(["-root", "-tree"])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&tree.stdout);
    let needle = format!("(\"{class}\" \"{class}\")");
    let id = text
        .lines()
        .find(|l| l.contains(&needle))
        .and_then(|l| l.split_whitespace().next())
        .ok_or_else(|| format!("fenêtre {class} introuvable"))?
        .to_owned();
    let info = Command::new("xwininfo")
        .args(["-id", &id])
        .output()
        .map_err(|e| e.to_string())?;
    let info = String::from_utf8_lossy(&info.stdout);
    let get = |key: &str| -> Option<i64> {
        info.lines()
            .find(|l| l.trim_start().starts_with(key))
            .and_then(|l| l.rsplit(':').next())
            .and_then(|v| v.trim().parse().ok())
    };
    let (x, y, w, h) = (
        get("Absolute upper-left X").ok_or("position X")?,
        get("Absolute upper-left Y").ok_or("position Y")?,
        get("Width").ok_or("largeur")?,
        get("Height").ok_or("hauteur")?,
    );
    // La fenêtre SDL n'est pas lisible directement : on découpe l'écran.
    let status = Command::new("import")
        .args(["-window", "root", "-crop", &format!("{w}x{h}+{x}+{y}")])
        .arg(out)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("échec de la capture (import)".into());
    }
    Ok(())
}

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    for tool in ["sjasmplus", "fuse-sdl", "import", "xwininfo"] {
        if !has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let rom = "/usr/share/spectrum-roms/opense.rom";
    if !Path::new(rom).exists() {
        return Err(format!("ROM absente : {rom} (paquet spectrum-roms)"));
    }
    let dir = work_dir("spectrum")?;
    let project = test_project()?;
    let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").ok_or("profil absent")?;
    let files =
        run_export(&project, "zx-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let zxs = files
        .iter()
        .find(|f| f.name.ends_with(".zxs"))
        .ok_or("pas de .zxs")?;
    let data = &zxs.bytes;
    std::fs::write(dir.join("sprite.zxs"), data).map_err(|e| e.to_string())?;
    let asm = zx_example_program(
        "sprite.zxs",
        "verif.sna",
        (W / 8) as u8,
        H as u8,
        &POSITIONS,
    );
    std::fs::write(dir.join("verif.asm"), &asm).map_err(|e| e.to_string())?;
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

    // Écran attendu et contrôle « l'export = le dessin ».
    let (bitmap, attrs) = expected_screen(data);
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (y0, col0) = POSITIONS[0];
    let mut drawing_mismatch = 0;
    for p in Size::new(W, H).rect().points() {
        if frame.is_opaque(p, mode.transparency) {
            let want = norm(ctx.codes[frame.pixels.get(p).unwrap_or(0) as usize].0);
            let got = zx_at(
                &bitmap,
                &attrs,
                col0 as usize * 8 + p.x as usize,
                y0 as usize + p.y as usize,
            );
            if want != got {
                drawing_mismatch += 1;
            }
        }
    }

    // Exécution dans Fuse et capture.
    let mut child = Command::new("fuse-sdl")
        .args([
            "--no-sound",
            "--machine",
            "48",
            "--rom-48",
            rom,
            "--snapshot",
        ])
        .arg(dir.join("verif.sna"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(4));
    let cap = dir.join("capture-fuse.png");
    let captured = capture_window("fuse-sdl", &cap);
    // Fin de l'émulateur quel que soit le résultat de la capture ; une erreur
    // ici signifie qu'il s'est déjà arrêté.
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let scale = (img.size.width / 320).max(1);
    let (bx, by) = (32 * scale, 24 * scale);
    let mut expected_img = Image::new(Size::new(256, 192), Rgba8::BLACK);
    let mut diff = Image::new(Size::new(256, 192), Rgba8::BLACK);
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..192usize {
        for x in 0..256usize {
            let want = zx_at(&bitmap, &attrs, x, y);
            expected_img.set(x as u32, y as u32, zx_rgb(want));
            let got = img
                .get(
                    bx + x as u32 * scale + scale / 2,
                    by + y as u32 * scale + scale / 2,
                )
                .map(classify);
            if got != Some(want) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
                diff.set(x as u32, y as u32, Rgba8::rgb(255, 0, 0));
            }
        }
    }
    let write_png = |name: &str, im: &Image| -> Result<(), String> {
        let bytes = encode_png(im).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(name), bytes).map_err(|e| e.to_string())
    };
    write_png("attendu.png", &expected_img)?;
    write_png("differences.png", &diff)?;
    let fuse_version = Command::new("fuse-sdl")
        .arg("--version")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .unwrap_or_default();
    let mut details = vec![
        format!("émulateur : {fuse_version} (ROM OpenSE, machine 48K)"),
        format!("sprite {W}×{H} masqué, positions (ligne, colonne) : {POSITIONS:?}"),
        format!("export zx-linear : {} octets", data.len()),
        format!("contrôle dessin ↔ données exportées : {drawing_mismatch} écart(s)"),
        format!("comparaison écran Fuse ↔ attendu (256×192) : {mismatches} pixel(s) différent(s)"),
        format!("fichiers : {}", dir.display()),
    ];
    if let Some((x, y, w, g)) = first {
        details.push(format!(
            "premier écart en ({x}, {y}) : attendu {w:?}, capturé {g:?}"
        ));
    }
    Ok(Outcome {
        name: "spectrum",
        ok: mismatches == 0 && drawing_mismatch == 0,
        details,
    })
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
    fn classify_fuse_levels() {
        assert_eq!(classify(Rgba8::rgb(0, 0, 197)), (1, false));
        assert_eq!(classify(Rgba8::rgb(255, 0, 0)), (2, true));
        assert_eq!(classify(Rgba8::rgb(0, 0, 0)), (0, false));
        assert_eq!(zx_rgb((6, true)), Rgba8::rgb(255, 255, 0));
    }
}
