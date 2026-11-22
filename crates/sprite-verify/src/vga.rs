//! Vérification PC VGA : `vga-linear` + routine x86 `vga_draw_masked` dans
//! l'émulateur **DOSBox** (mode 13h).
//!
//! Le programme `.COM` d'exemple ([`vga_example_com`], vasm `vasmx86_std`)
//! passe en mode 13h, écrit une palette DAC personnalisée (768 octets),
//! remplit l'écran d'un motif, affiche le sprite en trois positions puis
//! boucle. DOSBox est lancé avec une configuration jetable (rendu
//! `surface`, `scaler=none`, `aspect=false` : fenêtre de 320×200 à l'échelle
//! 1:1, programme lancé par `[autoexec]`) et un `HOME` jetable, dans
//! l'affichage Xephyr isolé ; sa fenêtre est capturée et comparée pixel par
//! pixel (couleurs DAC 6 bits étendues sur 8 bits, ± 4).

use crate::capture::{capture_window, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{VgaExample, vga_example_com};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_palette, expand_level};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const FILL: u16 = 0x1F10;
const POSITIONS: [(u16, u16); 3] = [(0, 0), (131, 77), (295, 180)];
const SIZE: Size = Size::new(25, 20);

/// vasm x86 : variable `VASMX86`, `PATH`, puis `~/Logiciels/vbcc/bin`.
fn find_vasm() -> Option<String> {
    if let Ok(p) = std::env::var("VASMX86") {
        return Some(p);
    }
    if crate::has("vasmx86_std") {
        return Some("vasmx86_std".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasmx86_std");
    p.exists().then(|| p.display().to_string())
}

/// Projet de test : 64 couleurs personnalisées, pixels transparents.
fn test_project() -> Result<Project, String> {
    let (_, mode) = find_mode("pc-vga", "sw-mode13h").ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for i in 32..96u32 {
        pal.entries[i as usize] =
            HwColor(((i * 7) % 64) << 12 | ((i * 13 + 5) % 64) << 6 | ((i * 29 + 11) % 64));
    }
    let mut p = Project::new("verif-vga", "pc-vga", "sw-mode13h", pal, SIZE, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(32 + ((pt.x * 3 + pt.y * 7) % 64) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Exécute la vérification VGA.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("dosbox") {
        return Err("outil manquant : dosbox".into());
    }
    let vasm = find_vasm().ok_or("vasmx86_std introuvable (variable VASMX86)")?;
    let dir = work_dir("vga")?;
    let project = test_project()?;
    let files =
        run_export(&project, "vga-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".vgs"))
        .ok_or("pas de .vgs")?
        .bytes;
    let pal = &files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .ok_or("pas de .pal")?
        .bytes;
    let c = dir.join("c");
    std::fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.vgs"), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.pal"), pal).map_err(|e| e.to_string())?;
    let src = vga_example_com(&VgaExample {
        data: "sprite.vgs",
        palette: "sprite.pal",
        width: SIZE.width as u16,
        height: SIZE.height as u16,
        fill: FILL,
        positions: &POSITIONS,
        wait_key: false,
    });
    std::fs::write(dir.join("verif.s"), src).map_err(|e| e.to_string())?;
    let out = Command::new(&vasm)
        .args(["-quiet", "-Fbin", "-o", "c/VERIF.COM", "verif.s"])
        .current_dir(&dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }

    // Modèle de l'écran.
    let mut screen: Vec<u8> = (0..64000)
        .map(|i| {
            if i % 2 == 0 {
                FILL as u8
            } else {
                (FILL >> 8) as u8
            }
        })
        .collect();
    let w = SIZE.width as usize;
    for &(x0, y0) in &POSITIONS {
        for (i, px) in data.chunks_exact(2).enumerate() {
            let (x, y) = (x0 as usize + i % w, y0 as usize + i / w);
            let a = y * 320 + x;
            screen[a] = (screen[a] & px[0]) | px[1];
        }
    }
    let rgb = |v: u8| {
        let d = &pal[v as usize * 3..v as usize * 3 + 3];
        Rgba8::rgb(
            expand_level(u32::from(d[0]), 6),
            expand_level(u32::from(d[1]), 6),
            expand_level(u32::from(d[2]), 6),
        )
    };

    // DOSBox (configuration et HOME jetables) dans l'affichage isolé.
    let home = dir.join("home");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let conf = dir.join("dosbox.conf");
    std::fs::write(
        &conf,
        format!(
            "[sdl]\nfullscreen=false\noutput=surface\nautolock=false\n[render]\naspect=false\nscaler=none\nframeskip=0\n[dosbox]\nmachine=svga_s3\n[cpu]\ncycles=max\n[mixer]\nnosound=true\n[autoexec]\nmount c \"{}\"\nc:\nVERIF.COM\n",
            std::path::absolute(&c).map_err(|e| e.to_string())?.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let mut child = on_display("dosbox")?
        .arg("-conf")
        .arg(&conf)
        .env("HOME", &home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(6));
    let cap = dir.join("capture-dosbox.png");
    let captured = capture_window("dosbox", &cap);
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (320, 200) {
        return Err(format!(
            "fenêtre DOSBox de {}×{} (320×200 attendu)",
            img.size.width, img.size.height
        ));
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200u32 {
        for x in 0..320u32 {
            let want = rgb(screen[(y * 320 + x) as usize]);
            let got = img.get(x, y).unwrap_or(Rgba8::BLACK);
            if want.r.abs_diff(got.r) > 4
                || want.g.abs_diff(got.g) > 4
                || want.b.abs_diff(got.b) > 4
            {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let version = Command::new("dosbox")
        .arg("--version")
        .env("HOME", &home)
        .output()
        .map(|o| {
            // DOSBox 0.74 écrit sa version sur la sortie d'erreur.
            let text = [o.stdout, o.stderr].concat();
            String::from_utf8_lossy(&text)
                .lines()
                .find(|l| l.starts_with("DOSBox"))
                .unwrap_or("DOSBox")
                .split(',')
                .next()
                .unwrap_or("DOSBox")
                .to_owned()
        })
        .unwrap_or_default();
    let mut details = vec![
        format!("émulateur : {version} (machine svga_s3, mode 13h)"),
        format!(
            "sprite {}×{} masqué, palette DAC personnalisée (entrées 32–95), positions {POSITIONS:?}",
            SIZE.width, SIZE.height
        ),
        format!("  écran DOSBox ↔ attendu (320×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "vga",
        ok: mismatches == 0,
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
}
