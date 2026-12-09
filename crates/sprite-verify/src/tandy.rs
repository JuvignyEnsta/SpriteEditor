//! Vérification Tandy 1000 SL/TL/RL : `tandy-linear` + routine x86
//! `tandy_draw_masked` (Video II 640×200 en 16 couleurs) dans l'émulateur
//! **DOSBox-X** (`machine=tandy`).
//!
//! ## Portée
//!
//! Aucun émulateur ne reproduit ici un vrai SL/TL/RL : MAME (0.264 comme la
//! version de développement) n'émule pas ce mode (« Tandy 1000 640*200
//! secondary pixel organisation » est dans la liste des choses à faire de
//! `pc_t1t.cpp`), 86Box l'émule mais demande les ROM d'un SL/2, absentes,
//! et la machine `tandy` de DOSBox-X est un Tandy 1000 de la génération
//! EX/HX (BIOS de DOSBox-X) dont l'affichage 640×200×16 est une adaptation
//! (« hack », dit son code) : registre 5 du Video Array → mémoire linéaire
//! en `A000h`, 4 bits par pixel sur 640 points quand `3D8h` a les bits 0
//! et 4 et le registre 3 le bit 4. Ce contrôle confirme donc que le
//! programme d'exemple s'exécute, que la séquence de mise en route est
//! acceptée et que l'ordre des quartets, le pas de 320 octets et les
//! registres de palette `10h + valeur` donnent l'image attendue selon un
//! **second modèle**, indépendant de celui de 86Box sur lequel les règles
//! ont été relevées ; il ne vaut pas validation sur SL/TL/RL (statut
//! « validé par tests », ADR-071).
//!
//! ## Cas
//!
//! Chaque cas assemble le programme `.COM` d'exemple de `tandy-asm`
//! ([`tandy_example_com`], vasm `vasmx86_std`) avec les fichiers `.tdy` et
//! `.pal` de `tandy-linear`, le lance dans DOSBox-X (configuration et
//! `HOME` jetables, rendu `surface`, `scaler=none`, `aspect=false`, sans
//! menu, dans l'affichage Xephyr isolé), capture la fenêtre et la compare
//! pixel par pixel à un modèle de la mémoire écran
//! ([`tandy::apply_masked`]) :
//!
//! - **palette identité** : sprite 21×13 (16 couleurs, pixels
//!   transparents, largeur impaire) en trois positions, dont les bords
//!   droit et bas, sur un fond qui contient quatre valeurs ;
//! - **palette remappée** : même image, seize registres permutés.
//!
//! La variable `TANDY_PROBE=<source.s>` assemble et lance un source
//! quelconque à la place des cas (essais), capture dans `sonde.png`.

use crate::capture::{capture_window, find_window, on_display};
use crate::cga::{file, find_vasm};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{TandyExample, tandy_example_com};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::tandy::{self, Layout};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::cga::PHYSICAL;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Taille du sprite (largeur impaire : 11 octets d'écran par ligne).
const SIZE: Size = Size::new(21, 13);

/// Positions du sprite dans un écran de `width` pixels (x pair) : coin
/// supérieur gauche, milieu (ligne 93 : banque 1 en 320×200), bords droit
/// et bas (ligne 187 : banque 3) ; en 640×200 : (0, 0), (318, 93) et
/// (618, 187).
fn positions(width: u32) -> [(u16, u16); 3] {
    let w = width as u16;
    [(0, 0), (w / 2 - 2, 93), (w - 22, 187)]
}

/// Émulateur d'un cas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Emulator {
    /// DOSBox 0.74 (`machine=tandy` : Tandy 1000 d'origine, BIOS de DOSBox).
    Dosbox,
    /// DOSBox-X (`machine=tandy` : génération EX/HX).
    DosboxX,
}

impl Emulator {
    fn label(self) -> &'static str {
        match self {
            Emulator::Dosbox => "DOSBox",
            Emulator::DosboxX => "DOSBox-X",
        }
    }

    fn run(self, dir: &Path, src: &str, machine: &str, cap: &Path) -> Result<(), String> {
        match self {
            Emulator::Dosbox => crate::cga::run_dosbox(dir, src, machine, cap),
            Emulator::DosboxX => run_dosbox_x(dir, src, machine, cap),
        }
    }
}
/// Fond : octets 5Ah et C3h (valeurs 5, 10, 12 et 3).
const FILL: u16 = 0xC35A;
/// Classes X11 essayées pour la fenêtre de DOSBox-X.
const CLASSES: [&str; 2] = ["dosbox-x", "DOSBox-X"];

/// Palette remappée : seize codes RGBI distincts (pas de 7 modulo 16).
fn scrambled() -> Vec<u32> {
    (0..16).map(|i| (i * 7 + 3) % 16).collect()
}

/// Projet de test du mode `mode` : couleurs 0 à 15 et pixels transparents.
fn project(mode: &str, codes: &[u32]) -> Result<Project, String> {
    let mut p = Project::new(
        "verif-tandy",
        "tandy-1000",
        mode,
        Palette::new("p", codes.iter().copied().map(HwColor).collect()),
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
            Ink::Color(((pt.x * 5 + pt.y * 3 + pt.x / 7) % 16) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 6 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Assemble `src` en `VERIF.COM`, le lance dans DOSBox-X (`machine`) et
/// capture la fenêtre dans `cap`.
fn run_dosbox_x(dir: &Path, src: &str, machine: &str, cap: &Path) -> Result<(), String> {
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
    let home = dir.join("home");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let conf = dir.join("dosbox-x.conf");
    std::fs::write(
        &conf,
        format!(
            "[sdl]\nfullscreen=false\noutput=surface\nautolock=false\nshowmenu=false\n[render]\naspect=false\nscaler=none\nframeskip=0\n[dosbox]\nmachine={machine}\nfastbioslogo=true\nstartbanner=false\n[cpu]\ncycles=max\n[mixer]\nnosound=true\n[autoexec]\nmount c \"{}\"\nc:\nVERIF.COM\n",
            std::path::absolute(&c).map_err(|e| e.to_string())?.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    let mut child = on_display("dosbox-x")?
        .arg("-conf")
        .arg(&conf)
        .env("HOME", &home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(8));
    let captured = match CLASSES.iter().find(|c| find_window(c).is_some()) {
        Some(class) => capture_window(class, cap),
        None => Err(format!(
            "fenêtre DOSBox-X introuvable (classes {CLASSES:?})"
        )),
    };
    // DOSBox-X ne se termine jamais seul (programme en boucle) : on l'arrête
    // après la capture ; un échec signifie qu'il s'est déjà terminé, et
    // c'est le résultat de la capture qui compte.
    let _ = child.kill();
    let _ = child.wait();
    captured
}

/// Résultat d'une comparaison : nombre d'écarts, premier écart, facteurs
/// d'agrandissement horizontal et vertical de la fenêtre.
type Comparison = (usize, Option<String>, (u32, u32));

/// Compare la capture `cap` (`width`×200 pixels, chacun agrandi d'un
/// facteur entier par axe) à `want(x, y)` ; nombre d'écarts, premier écart
/// et facteurs relevés.
fn compare(cap: &Path, width: u32, want: impl Fn(u32, u32) -> Rgba8) -> Result<Comparison, String> {
    let img =
        decode_png(&std::fs::read(cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let (w, h) = (img.size.width, img.size.height);
    if w == 0 || h == 0 || w % width != 0 || h % 200 != 0 {
        return Err(format!(
            "fenêtre de {w}×{h} (multiple de {width}×200 attendu)"
        ));
    }
    let (sx, sy) = (w / width, h / 200);
    let (mut n, mut first) = (0, None);
    for y in 0..h {
        for x in 0..w {
            let e = want(x / sx, y / sy);
            let g = img.get(x, y).unwrap_or(Rgba8::BLACK);
            if e.r.abs_diff(g.r) > 4 || e.g.abs_diff(g.g) > 4 || e.b.abs_diff(g.b) > 4 {
                n += 1;
                first.get_or_insert(format!(
                    "({}, {}) attendu {e:?}, capturé {g:?}",
                    x / sx,
                    y / sy
                ));
            }
        }
    }
    Ok((n, first, (sx, sy)))
}

fn rgbi(code: u32) -> Rgba8 {
    PHYSICAL.to_rgba(HwColor(code)).unwrap_or(Rgba8::BLACK)
}

/// Un cas : mode (`layout`), émulateur, nom, libellé et palette (codes
/// RGBI des registres 10h à 1Fh).
fn run_case(
    dir: &Path,
    layout: &'static Layout,
    emu: Emulator,
    name: &str,
    label: &str,
    codes: &[u32],
) -> Result<(usize, Vec<String>), String> {
    let dir = dir.join(name);
    std::fs::create_dir_all(dir.join("c")).map_err(|e| e.to_string())?;
    let p = project(layout.mode, codes)?;
    let files = run_export(&p, "tandy-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = file(&files, ".tdy")?;
    let pal = file(&files, ".pal")?;
    std::fs::write(dir.join("sprite.tdy"), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.pal"), pal).map_err(|e| e.to_string())?;
    let positions = positions(layout.width);
    let src = tandy_example_com(&TandyExample {
        layout,
        data: "sprite.tdy",
        palette: "sprite.pal",
        width: SIZE.width as u16,
        height: SIZE.height as u16,
        fill: FILL,
        positions: &positions,
        wait_key: false,
    });
    // Modèle : fenêtre remplie comme par le programme, puis les octets
    // exportés appliqués par le modèle de la routine.
    let mut screen: Vec<u8> = (0..layout.screen_bytes())
        .map(|i| FILL.to_le_bytes()[i % 2])
        .collect();
    let width_bytes = SIZE.width.div_ceil(2) as usize;
    for &(x, y) in &positions {
        layout.apply_masked(&mut screen, data, width_bytes, u32::from(x), u32::from(y));
    }
    let cap = dir.join(format!("capture-{}.png", emu.label().to_lowercase()));
    emu.run(&dir, &src, "tandy", &cap)?;
    let (n, first, (sx, sy)) = compare(&cap, layout.width, |x, y| {
        let v = layout.pixel_value(&screen, x, y);
        rgbi(u32::from(pal[usize::from(v)]))
    })?;
    let mut details = vec![format!(
        "  {}×200 (mode {:02X}h), {}, {label} : sprite {}×{} masqué, positions {positions:?}, fenêtre {sx}×{sy} points par pixel : {n} pixel(s) différent(s)",
        layout.width,
        layout.bios_mode,
        emu.label(),
        SIZE.width,
        SIZE.height
    )];
    if let Some(f) = first {
        details.push(format!("    premier écart : {f}"));
    }
    Ok((n, details))
}

/// Cas négatif : le même programme sur une machine `cga` (sans signature
/// Tandy) doit afficher son message et rendre la main **sans changer de
/// mode** : capture d'un écran texte gris sur noir, sans aucun pixel d'une
/// autre couleur (le fond du programme en contient quatre).
fn run_refusal(dir: &Path) -> Result<(bool, Vec<String>), String> {
    let dir = dir.join("refus-cga");
    std::fs::create_dir_all(dir.join("c")).map_err(|e| e.to_string())?;
    let p = project("sw-640x200", &(0..16).collect::<Vec<u32>>())?;
    let files = run_export(&p, "tandy-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.tdy"), file(&files, ".tdy")?).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("sprite.pal"), file(&files, ".pal")?).map_err(|e| e.to_string())?;
    let src = tandy_example_com(&TandyExample {
        layout: &tandy::LAYOUT_640,
        data: "sprite.tdy",
        palette: "sprite.pal",
        width: SIZE.width as u16,
        height: SIZE.height as u16,
        fill: FILL,
        positions: &positions(640),
        wait_key: false,
    });
    let cap = dir.join("capture-dosbox-x.png");
    run_dosbox_x(&dir, &src, "cga", &cap)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let (mut text, mut other) = (0usize, 0usize);
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            match img.get(x, y).unwrap_or(Rgba8::BLACK) {
                c if c == rgbi(0) => {}
                c if c == rgbi(7) => text += 1,
                _ => other += 1,
            }
        }
    }
    let ok = text > 0 && other == 0;
    Ok((
        ok,
        vec![format!(
            "  refus sur machine cga : {text} point(s) de texte gris, {other} point(s) d'une autre couleur ({})",
            if ok { "mode inchangé" } else { "ÉCHEC" }
        )],
    ))
}

/// Version de DOSBox-X (première ligne de `--version`).
fn version(dir: &Path) -> String {
    Command::new("dosbox-x")
        .arg("--version")
        .env("HOME", dir)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&[o.stdout, o.stderr].concat())
                .lines()
                .find(|l| l.starts_with("DOSBox-X version"))
                .unwrap_or("DOSBox-X")
                .split(',')
                .next()
                .unwrap_or("DOSBox-X")
                .to_owned()
        })
        .unwrap_or_default()
}

/// Exécute la vérification Tandy.
pub fn run() -> Result<Outcome, String> {
    for tool in ["dosbox", "dosbox-x"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("tandy")?;
    if let Ok(probe) = std::env::var("TANDY_PROBE") {
        let src = std::fs::read_to_string(&probe).map_err(|e| e.to_string())?;
        let cap = dir.join("sonde.png");
        run_dosbox_x(&dir, &src, "tandy", &cap)?;
        return Ok(Outcome {
            name: "tandy",
            ok: true,
            details: vec![format!("sonde : {}", cap.display())],
        });
    }
    let mut details = vec![
        format!(
            "émulateurs : {} (machine tandy, Tandy 1000 d'origine) ; {} (machine tandy, génération EX/HX)",
            crate::cga::dosbox_version(&dir),
            version(&dir)
        ),
        "portée : 160×200 (mode BIOS 08h) dans DOSBox, 320×200 (mode BIOS 09h) dans DOSBox et DOSBox-X (statut validé par émulateur) ; 640×200 (mode Video II) dans DOSBox-X seulement, second modèle, pas un SL/TL/RL (statut validé par tests). DOSBox-X émule le mode 08h comme un écran noir (génération EX/HX) : non testé.".into(),
    ];
    let identity: Vec<u32> = (0..16).collect();
    let remap = scrambled();
    let remap_label = format!(
        "palette remappée {}",
        remap.iter().map(|c| format!("{c:X}")).collect::<String>()
    );
    let mut total = 0;
    let cases = [
        (&tandy::LAYOUT_160, Emulator::Dosbox),
        (&tandy::LAYOUT_320, Emulator::Dosbox),
        (&tandy::LAYOUT_320, Emulator::DosboxX),
        (&tandy::LAYOUT_640, Emulator::DosboxX),
    ];
    for (layout, emu) in cases {
        for (name, label, codes) in [
            ("identite", "palette identité", &identity),
            ("remap", remap_label.as_str(), &remap),
        ] {
            let case = format!("{}-{}-{name}", layout.width, emu.label().to_lowercase());
            let (n, d) = run_case(&dir, layout, emu, &case, label, codes)?;
            total += n;
            details.extend(d);
        }
    }
    let (refused, d) = run_refusal(&dir)?;
    details.extend(d);
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "tandy",
        ok: total == 0 && refused,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for layout in [tandy::LAYOUT_160, tandy::LAYOUT_320, tandy::LAYOUT_640] {
            for codes in [(0..16).collect::<Vec<u32>>(), scrambled()] {
                let p = project(layout.mode, &codes).unwrap();
                let report = sprite_hardware::validate::validate_project(&p);
                assert!(!report.has_errors());
            }
            for (x, y) in positions(layout.width) {
                assert!(x % 2 == 0 && u32::from(x) + SIZE.width.div_ceil(2) * 2 <= layout.width);
                assert!(u32::from(y) + SIZE.height <= 200);
            }
        }
        assert_eq!(positions(640), [(0, 0), (318, 93), (618, 187)]);
        // Lignes 93 et 187 : banques 1 et 3 du 320×200, 1 et 1 du 160×200.
        assert_eq!((93 % 4, 187 % 4), (1, 3));
        let mut seen = scrambled();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 16);
    }
}
