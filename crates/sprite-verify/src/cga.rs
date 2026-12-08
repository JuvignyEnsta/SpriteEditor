//! Vérification PC CGA : `cga-linear` + routines x86 `cga_text_draw_masked`
//! (160×100) et `cga_draw_masked` (320×200) dans l'émulateur **DOSBox**
//! (`machine=cga`).
//!
//! Chaque cas assemble le programme `.COM` d'exemple de `cga-asm`
//! ([`cga_example_com`], vasm `vasmx86_std`) avec les données de
//! `cga-linear`, le lance dans DOSBox (configuration et `HOME` jetables,
//! rendu `surface`, `scaler=none`, `aspect=false`, dans l'affichage Xephyr
//! isolé), capture la fenêtre et la compare pixel par pixel à un modèle de
//! la mémoire écran ([`cga::apply_masked`]) :
//!
//! - **160×100** : sprite 13×10 (16 couleurs, pixels transparents, largeur
//!   impaire) en trois positions sur un fond de cellules d'attribut `1Eh`
//!   (bleu à gauche, jaune à droite) ; DOSBox affiche ce mode texte en
//!   640×400, chaque pixel en 4×4 points ;
//! - **320×200** : sprite 25×20 (valeurs 0 à 3 et transparence) en trois
//!   positions sur un fond qui contient les quatre valeurs, une fois par
//!   jeu de couleurs (palettes 0 et 1 et mode 5, avec et sans intensité),
//!   chacun avec une autre couleur de fond ; fenêtre de 320×200.
//!
//! DOSBox n'émule pas la neige de la carte IBM : la synchronisation de la
//! routine du 160×100 est seulement exécutée (elle doit se terminer), pas
//! validée. La variable `CGA_PROBE=<source.s>` assemble et lance un source
//! quelconque à la place des cas (essais), capture dans `sonde.png`.

use crate::capture::{capture_window, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{CgaExample, cga_example_com};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::cga;
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::cga::{PALETTES, PHYSICAL};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// vasm x86 : variable `VASMX86`, `PATH`, puis `~/Logiciels/vbcc/bin`.
pub(crate) fn find_vasm() -> Option<String> {
    if let Ok(p) = std::env::var("VASMX86") {
        return Some(p);
    }
    if crate::has("vasmx86_std") {
        return Some("vasmx86_std".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasmx86_std");
    p.exists().then(|| p.display().to_string())
}

/// Assemble `src` en `VERIF.COM`, le lance dans DOSBox (`machine`) et
/// capture la fenêtre dans `cap`.
pub(crate) fn run_dosbox(dir: &Path, src: &str, machine: &str, cap: &Path) -> Result<(), String> {
    let vasm = find_vasm().ok_or("vasmx86_std introuvable (variable VASMX86)")?;
    let c = dir.join("c");
    std::fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("verif.s"), src).map_err(|e| e.to_string())?;
    let out = Command::new(&vasm)
        .args(["-quiet", "-Fbin", "-o", "c/VERIF.COM", "verif.s"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    launch_dosbox(dir, &c, machine, "VERIF.COM", cap, 5)
}

/// Lance DOSBox (`machine`) avec `c` comme lecteur `C:`, exécute la
/// commande `command`, attend `wait` secondes, capture la fenêtre dans
/// `cap` puis arrête DOSBox. Configuration et `HOME` jetables dans `dir`.
pub(crate) fn launch_dosbox(
    dir: &Path,
    c: &Path,
    machine: &str,
    command: &str,
    cap: &Path,
    wait: u64,
) -> Result<(), String> {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let conf = dir.join("dosbox.conf");
    std::fs::write(
        &conf,
        format!(
            "[sdl]\nfullscreen=false\noutput=surface\nautolock=false\n[render]\naspect=false\nscaler=none\nframeskip=0\n[dosbox]\nmachine={machine}\n[cpu]\ncycles=max\n[mixer]\nnosound=true\n[autoexec]\nmount c \"{}\"\nc:\n{command}\n",
            std::path::absolute(c).map_err(|e| e.to_string())?.display()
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
    sleep(Duration::from_secs(wait));
    let captured = capture_window("dosbox", cap);
    // DOSBox ne se termine jamais seul (programme en boucle) : on l'arrête
    // après la capture ; un échec signifie qu'il s'est déjà terminé, et
    // c'est le résultat de la capture qui compte.
    let _ = child.kill();
    let _ = child.wait();
    captured
}

/// Taille et positions du cas 160×100 (x pair, dans l'écran).
const TEXT_SIZE: Size = Size::new(13, 10);
const TEXT_POSITIONS: [(u16, u16); 3] = [(0, 0), (64, 41), (146, 90)];
/// Attribut de fond du cas 160×100 (bleu | jaune).
const TEXT_FILL: u8 = 0x1E;
/// Taille et positions du cas 320×200 (x multiple de 4, dans l'écran).
const MODE4_SIZE: Size = Size::new(25, 20);
const MODE4_POSITIONS: [(u16, u16); 3] = [(0, 0), (132, 77), (292, 180)];
/// Fond du 320×200 : octets 1Bh (valeurs 0, 1, 2, 3) et E4h (3, 2, 1, 0).
const MODE4_FILL: u16 = 0xE41B;
/// Couleur de fond (valeur 0) essayée avec chacun des six jeux.
const BACKGROUNDS: [u32; 6] = [1, 0, 9, 4, 8, 14];

/// Projet de test 160×100 : 16 couleurs et pixels transparents.
fn text_project() -> Result<Project, String> {
    let (_, mode) = sprite_hardware::find_mode("pc-cga", "sw-160x100").ok_or("profil absent")?;
    let pal = sprite_hardware::model::default_palette(mode);
    let mut p = Project::new("verif-cga", "pc-cga", "sw-160x100", pal, TEXT_SIZE, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in TEXT_SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x * 5 + pt.y * 3) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Projet de test 320×200 avec le jeu `set` et le fond `background`.
fn mode4_project(set: usize, background: u32) -> Result<Project, String> {
    let codes = std::iter::once(background)
        .chain(PALETTES[set].codes.iter().copied())
        .map(HwColor)
        .collect();
    let mut p = Project::new(
        "verif-cga",
        "pc-cga",
        "sw-320x200",
        Palette::new("p", codes),
        MODE4_SIZE,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in MODE4_SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x + pt.y * 3 + pt.x / 5) % 4) as u32),
            Transparency::Mask,
        );
        if (pt.x * 2 + pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Fichier de l'export dont le nom se termine par `ext`.
pub(crate) fn file<'a>(
    files: &'a [sprite_formats::export::OutputFile],
    ext: &str,
) -> Result<&'a [u8], String> {
    files
        .iter()
        .find(|f| f.name.ends_with(ext))
        .map(|f| f.bytes.as_slice())
        .ok_or_else(|| format!("pas de {ext}"))
}

fn rgbi(code: u8) -> Rgba8 {
    PHYSICAL
        .to_rgba(HwColor(u32::from(code)))
        .unwrap_or(Rgba8::BLACK)
}

/// Compare la capture `cap` (`w`×`h`, `scale` points par pixel) à
/// `want(x, y)` ; nombre d'écarts et premier écart.
pub(crate) fn compare(
    cap: &Path,
    w: u32,
    h: u32,
    scale: u32,
    want: impl Fn(u32, u32) -> Rgba8,
) -> Result<(usize, Option<String>), String> {
    let img =
        decode_png(&std::fs::read(cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (w * scale, h * scale) {
        return Err(format!(
            "fenêtre DOSBox de {}×{} ({}×{} attendu)",
            img.size.width,
            img.size.height,
            w * scale,
            h * scale
        ));
    }
    let (mut n, mut first) = (0, None);
    for y in 0..h * scale {
        for x in 0..w * scale {
            let e = want(x / scale, y / scale);
            let g = img.get(x, y).unwrap_or(Rgba8::BLACK);
            if e.r.abs_diff(g.r) > 4 || e.g.abs_diff(g.g) > 4 || e.b.abs_diff(g.b) > 4 {
                n += 1;
                first.get_or_insert(format!(
                    "({}, {}) attendu {e:?}, capturé {g:?}",
                    x / scale,
                    y / scale
                ));
            }
        }
    }
    Ok((n, first))
}

/// Cas 160×100.
fn text_case(dir: &Path) -> Result<(usize, Vec<String>), String> {
    let dir = dir.join("160x100");
    std::fs::create_dir_all(dir.join("c")).map_err(|e| e.to_string())?;
    let project = text_project()?;
    let files =
        run_export(&project, "cga-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = file(&files, ".cgt")?;
    std::fs::write(dir.join("sprite.cgt"), data).map_err(|e| e.to_string())?;
    let src = cga_example_com(&CgaExample {
        text: true,
        data: "sprite.cgt",
        palette: "",
        width: TEXT_SIZE.width as u16,
        height: TEXT_SIZE.height as u16,
        fill: u16::from(TEXT_FILL) << 8,
        positions: &TEXT_POSITIONS,
        wait_key: false,
    });
    let mut screen: Vec<u8> = (0..16000)
        .map(|i| if i % 2 == 0 { 0xDE } else { TEXT_FILL })
        .collect();
    let cells = TEXT_SIZE.width.div_ceil(2) as usize;
    for &(x0, y0) in &TEXT_POSITIONS {
        cga::apply_masked(&mut screen, data, cells, 2, |r| {
            cga::text_attr_offset(u32::from(x0), u32::from(y0) + r as u32)
        });
    }
    let cap = dir.join("capture-dosbox.png");
    run_dosbox(&dir, &src, "cga", &cap)?;
    let (n, first) = compare(&cap, 160, 100, 4, |x, y| {
        let a = screen[cga::text_attr_offset(x, y)];
        rgbi(if x % 2 == 0 { a >> 4 } else { a & 15 })
    })?;
    let mut details = vec![format!(
        "  160×100 : sprite {}×{} masqué (16 couleurs), positions {TEXT_POSITIONS:?} : {n} pixel(s) différent(s)",
        TEXT_SIZE.width, TEXT_SIZE.height
    )];
    if let Some(f) = first {
        details.push(format!("    premier écart : {f}"));
    }
    Ok((n, details))
}

/// Cas 320×200 avec le jeu `set`.
fn mode4_case(dir: &Path, set: usize) -> Result<(usize, Vec<String>), String> {
    let dir = dir.join(format!("320x200-jeu{set}"));
    std::fs::create_dir_all(dir.join("c")).map_err(|e| e.to_string())?;
    let background = BACKGROUNDS[set];
    let project = mode4_project(set, background)?;
    let files =
        run_export(&project, "cga-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = file(&files, ".cgs")?;
    let pal = file(&files, ".pal")?;
    std::fs::write(dir.join("sprite.cgs"), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.pal"), pal).map_err(|e| e.to_string())?;
    let src = cga_example_com(&CgaExample {
        text: false,
        data: "sprite.cgs",
        palette: "sprite.pal",
        width: MODE4_SIZE.width as u16,
        height: MODE4_SIZE.height as u16,
        fill: MODE4_FILL,
        positions: &MODE4_POSITIONS,
        wait_key: false,
    });
    let mut screen: Vec<u8> = (0..0x4000)
        .map(|i| (MODE4_FILL >> (8 * (i % 2))) as u8)
        .collect();
    let per_row = MODE4_SIZE.width.div_ceil(4) as usize;
    for &(x0, y0) in &MODE4_POSITIONS {
        cga::apply_masked(&mut screen, data, per_row, 1, |r| {
            cga::mode4_offset(u32::from(x0), u32::from(y0) + r as u32)
        });
    }
    let codes: Vec<u8> = std::iter::once(background)
        .chain(PALETTES[set].codes.iter().copied())
        .map(|c| c as u8)
        .collect();
    let cap = dir.join("capture-dosbox.png");
    run_dosbox(&dir, &src, "cga", &cap)?;
    let (n, first) = compare(&cap, 320, 200, 1, |x, y| {
        let b = screen[cga::mode4_offset(x, y)];
        rgbi(codes[usize::from(b >> (6 - 2 * (x % 4)) & 3)])
    })?;
    let mut details = vec![format!(
        "  320×200, {} (mode BIOS {}, 3D9h = {:02X}h, fond {background}) : {n} pixel(s) différent(s)",
        sprite_i18n::t(PALETTES[set].name),
        pal[0],
        pal[1]
    )];
    if let Some(f) = first {
        details.push(format!("    premier écart : {f}"));
    }
    Ok((n, details))
}

/// Version de DOSBox (première ligne « DOSBox … » de `--version`).
pub(crate) fn dosbox_version(dir: &Path) -> String {
    Command::new("dosbox")
        .arg("--version")
        .env("HOME", dir)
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
        .unwrap_or_default()
}

/// Exécute la vérification CGA.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("dosbox") {
        return Err("outil manquant : dosbox".into());
    }
    let dir = work_dir("cga")?;
    if let Ok(probe) = std::env::var("CGA_PROBE") {
        let src = std::fs::read_to_string(&probe).map_err(|e| e.to_string())?;
        let cap = dir.join("sonde.png");
        run_dosbox(&dir, &src, "cga", &cap)?;
        return Ok(Outcome {
            name: "cga",
            ok: true,
            details: vec![format!("sonde : {}", cap.display())],
        });
    }
    let mut details = vec![format!(
        "émulateur : {} (machine cga)",
        dosbox_version(&dir)
    )];
    let mut total = 0;
    let (n, d) = text_case(&dir)?;
    total += n;
    details.extend(d);
    for set in 0..PALETTES.len() {
        let (n, d) = mode4_case(&dir, set)?;
        total += n;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "cga",
        ok: total == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        let p = text_project().unwrap();
        assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        assert_eq!(BACKGROUNDS.len(), PALETTES.len());
        for (set, &background) in BACKGROUNDS.iter().enumerate() {
            let p = mode4_project(set, background).unwrap();
            assert!(!sprite_hardware::validate::validate_project(&p).has_errors());
        }
        for &(x, y) in &TEXT_POSITIONS {
            assert!(x % 2 == 0 && u32::from(x) + TEXT_SIZE.width.div_ceil(2) * 2 <= 160);
            assert!(u32::from(y) + TEXT_SIZE.height <= 100);
        }
        for &(x, y) in &MODE4_POSITIONS {
            assert!(x % 4 == 0 && u32::from(x) + MODE4_SIZE.width.div_ceil(4) * 4 <= 320);
            assert!(u32::from(y) + MODE4_SIZE.height <= 200);
        }
    }
}
