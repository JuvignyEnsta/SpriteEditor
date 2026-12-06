//! Vérification Atari ST : `atari-planar` + routine 68000 `st_draw_masked`
//! dans l'émulateur **Hatari** (ST, TOS fournie par l'utilisateur).
//!
//! Le programme d'exemple ([`st_example_prg`], `vasmm68k_mot -Ftos`) est
//! placé dans le dossier `AUTO` d'une **disquette FAT12 de 720 Ko** générée
//! ici ([`floppy_image`]) : la TOS 1.02 disponible ne prend pas en charge
//! le disque dur émulé de Hatari (TOS 1.04 requise). Le programme règle la
//! résolution et la palette par XBIOS, remplit l'écran d'un motif de
//! bitplans, affiche le sprite en trois positions (dont deux non alignées
//! sur 16 pixels, pour éprouver le décalage) puis boucle.
//!
//! Hatari est piloté par sa console (`hconsole`, socket de contrôle) :
//! attente, raccourci `screenshot` (fichier `grab0001.png`, 640×400 : un
//! pixel basse résolution = 2×2, un pixel moyenne résolution = 1×2), puis
//! `kill`. `HOME` jetable : la configuration de l'utilisateur n'est pas lue
//! ni modifiée.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{StExample, st_example_prg};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Motif de fond : mots de plans répétés (8 octets).
const FILL: [u32; 2] = [0x0F0F_33CC, 0x5555_00FF];
/// Taille du sprite de test.
const SIZE: Size = Size::new(32, 16);

/// Répertoires où chercher les images TOS, dans l'ordre :
/// `~/Emulations/Atari`, puis `/media/<utilisateur>/SHARE/bios/atarist`.
fn tos_dirs() -> Vec<PathBuf> {
    let Ok(home) = std::env::var("HOME") else {
        return Vec::new();
    };
    let home = Path::new(&home);
    let mut dirs = vec![home.join("Emulations/Atari")];
    if let Some(user) = home.file_name() {
        dirs.push(Path::new("/media").join(user).join("SHARE/bios/atarist"));
    }
    dirs
}

/// Première image TOS de [`tos_dirs`] dont la version (octets 2–3) est dans
/// `versions`, par ordre de répertoire puis de nom.
fn find_tos_in_dirs(versions: std::ops::Range<u16>) -> Option<PathBuf> {
    tos_dirs().into_iter().find_map(|dir| {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e.eq_ignore_ascii_case("img"))
                    && std::fs::metadata(p)
                        .is_ok_and(|m| matches!(m.len(), 196_608 | 262_144 | 524_288))
                    && tos_version(p).is_some_and(|v| versions.contains(&v))
            })
            .collect();
        found.sort();
        found.into_iter().next()
    })
}

/// TOS : variable `ATARI_TOS`, sinon `tos.img` du premier répertoire de
/// [`tos_dirs`] qui en contient une.
pub(crate) fn find_tos() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ATARI_TOS") {
        return Some(PathBuf::from(p));
    }
    tos_dirs()
        .into_iter()
        .map(|d| d.join("tos.img"))
        .find(|p| p.exists())
}

/// Version d'une image TOS (octets 2–3, ex. `0x0206`).
pub(crate) fn tos_version(path: &Path) -> Option<u16> {
    let mut head = [0u8; 4];
    use std::io::Read;
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    Some(u16::from_be_bytes([head[2], head[3]]))
}

/// Première image TOS 1.06 à 2.xx (STE et Mega STE ; EmuTOS s'annonce
/// aussi 2.06) de [`tos_dirs`]. Les TOS 3.x (TT) et 4.x (Falcon) ne
/// démarrent pas un STE.
pub(crate) fn find_ste_tos() -> Option<PathBuf> {
    find_tos_in_dirs(0x0106..0x0300)
}

/// vasm 68000 (même recherche que pour l'Amiga).
fn find_vasm() -> Option<String> {
    if let Ok(p) = std::env::var("VASM") {
        return Some(p);
    }
    if crate::has("vasmm68k_mot") {
        return Some("vasmm68k_mot".into());
    }
    let p = Path::new(&std::env::var("HOME").ok()?).join("Logiciels/vbcc/bin/vasmm68k_mot");
    p.exists().then(|| p.display().to_string())
}

/// Console de Hatari (`hconsole`).
pub(crate) fn find_hconsole() -> Option<PathBuf> {
    [
        "/usr/share/hatari/hconsole/hconsole.py",
        "/usr/local/share/hatari/hconsole/hconsole.py",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|p| p.exists())
}

/// Image de disquette double face 720 Ko (FAT12, 2 secteurs par cluster,
/// 112 entrées de répertoire, 3 secteurs par FAT) contenant
/// `\AUTO\<name>` : TOS exécute au démarrage les programmes du dossier
/// `AUTO`. `name` est au format 8.3 en majuscules.
pub fn floppy_image(name: &str, prg: &[u8]) -> Result<Vec<u8>, String> {
    let (base, ext) = name.split_once('.').ok_or("nom 8.3 attendu")?;
    if base.len() > 8 || ext.len() > 3 || prg.len() > 700 * 1024 {
        return Err("nom ou taille de programme invalide".into());
    }
    let mut short = [b' '; 11];
    short[..base.len()].copy_from_slice(base.as_bytes());
    short[8..8 + ext.len()].copy_from_slice(ext.as_bytes());
    let mut img = vec![0u8; 1440 * 512];
    // Secteur d'amorçage (non exécutable) et BPB.
    img[0..2].copy_from_slice(&[0xEB, 0x34]);
    img[2..8].copy_from_slice(b"Loader");
    img[8..11].copy_from_slice(&[0x12, 0x34, 0x56]);
    let bpb: [(usize, u16); 10] = [
        (11, 512),  // octets par secteur
        (14, 1),    // secteurs réservés
        (17, 112),  // entrées du répertoire racine
        (19, 1440), // secteurs
        (22, 3),    // secteurs par FAT
        (24, 9),    // secteurs par piste
        (26, 2),    // faces
        (28, 0),    // secteurs cachés
        (0, 0),
        (0, 0),
    ];
    for (off, v) in bpb.into_iter().filter(|&(o, _)| o != 0) {
        img[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }
    img[13] = 2; // secteurs par cluster
    img[16] = 2; // nombre de FAT
    img[21] = 0xF9; // descripteur de média
    let mut fat = vec![0u8; 3 * 512];
    let mut set = |n: usize, v: u16| {
        let o = n * 3 / 2;
        if n.is_multiple_of(2) {
            fat[o] = v as u8;
            fat[o + 1] = (fat[o + 1] & 0xF0) | ((v >> 8) as u8 & 0x0F);
        } else {
            fat[o] = (fat[o] & 0x0F) | ((v as u8 & 0x0F) << 4);
            fat[o + 1] = (v >> 4) as u8;
        }
    };
    set(0, 0xFF9);
    set(1, 0xFFF);
    set(2, 0xFFF); // dossier AUTO
    let clusters = prg.len().div_ceil(1024).max(1);
    for i in 0..clusters {
        set(
            3 + i,
            if i + 1 == clusters {
                0xFFF
            } else {
                (4 + i) as u16
            },
        );
    }
    for start in [512, 4 * 512] {
        img[start..start + fat.len()].copy_from_slice(&fat);
    }
    let entry = |name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
        let mut e = [0u8; 32];
        e[..11].copy_from_slice(name);
        e[11] = attr;
        e[26..28].copy_from_slice(&cluster.to_le_bytes());
        e[28..32].copy_from_slice(&size.to_le_bytes());
        e
    };
    let root = 7 * 512;
    img[root..root + 32].copy_from_slice(&entry(b"AUTO       ", 0x10, 2, 0));
    let cluster = |n: usize| 14 * 512 + (n - 2) * 1024;
    let d = cluster(2);
    img[d..d + 32].copy_from_slice(&entry(b".          ", 0x10, 2, 0));
    img[d + 32..d + 64].copy_from_slice(&entry(b"..         ", 0x10, 0, 0));
    img[d + 64..d + 96].copy_from_slice(&entry(&short, 0, 3, prg.len() as u32));
    img[cluster(3)..cluster(3) + prg.len()].copy_from_slice(prg);
    Ok(img)
}

/// Projet de test : toutes les couleurs du mode et des pixels transparents.
fn test_project(machine: &str, mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    if machine == "atari-ste" {
        // Niveaux impairs (bit de poids faible à 1) : leur codage STE diffère
        // de celui de l'ST, ce qui éprouve l'ordre des bits des quartets.
        for (i, e) in pal.entries.iter_mut().enumerate() {
            let i = i as u32;
            let (r, g, b) = (((i * 7 + 1) % 16) | 1, (i * 3 + 5) % 16, 15 - i % 16);
            *e = sprite_core::HwColor(r << 8 | g << 4 | b);
        }
    }
    let n = pal.entries.len() as i32;
    let mut p =
        Project::new("verif-atari", machine, mode_id, pal, SIZE, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        f.paint(
            pt,
            Ink::Color(((pt.x / 2 + pt.y * 3) % n) as u32),
            Transparency::Mask,
        );
        if (pt.x + 2 * pt.y) % 7 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Index du fond en (x, y) d'après le motif répété tous les 8 octets.
fn background(x: u32, planes: u32) -> u32 {
    let words = [
        (FILL[0] >> 16) as u16,
        FILL[0] as u16,
        (FILL[1] >> 16) as u16,
        FILL[1] as u16,
    ];
    let col = (x / 16) as usize;
    let bit = 0x8000u16 >> (x % 16);
    (0..planes as usize)
        .map(|n| u32::from(words[(col * planes as usize + n) % 4] & bit != 0) << n)
        .sum()
}

fn run_mode(
    dir: &Path,
    tos: &Path,
    vasm: &str,
    hconsole: &Path,
    machine: &str,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    let ste = machine == "atari-ste";
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let med = mode_id == "sw-med";
    let (planes, width, rez) = if med {
        (2u32, 640u32, 1u8)
    } else {
        (4, 320, 0)
    };
    let positions: [(u16, u16); 3] = if med {
        [(0, 0), (37, 21), (590, 180)]
    } else {
        [(0, 0), (37, 21), (270, 180)]
    };
    let project = test_project(machine, mode_id)?;
    let files =
        run_export(&project, "atari-planar", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".stp"))
        .ok_or("pas de .stp")?
        .bytes;
    let pal = &files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .ok_or("pas de .pal")?
        .bytes;
    let tag = format!(
        "{}-{}",
        if ste { "ste" } else { "st" },
        mode_id.trim_start_matches("sw-")
    );
    std::fs::write(dir.join(format!("{tag}.stp")), data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.pal")), pal).map_err(|e| e.to_string())?;
    let src = st_example_prg(&StExample {
        data: &format!("{tag}.stp"),
        palette: &format!("{tag}.pal"),
        prg: "VERIF.PRG",
        rez,
        planes: planes as u8,
        groups: (SIZE.width / 16) as u16,
        height: SIZE.height as u16,
        fill: FILL,
        positions: &positions,
        wait_key: false,
    });
    let asm = format!("verif-{tag}.s");
    std::fs::write(dir.join(&asm), src).map_err(|e| e.to_string())?;
    let prg_name = format!("verif-{tag}.prg");
    let out = Command::new(vasm)
        .args(["-quiet", "-Ftos", "-o", &prg_name, &asm])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let prg = std::fs::read(dir.join(&prg_name)).map_err(|e| e.to_string())?;
    let floppy =
        std::path::absolute(dir.join(format!("verif-{tag}.st"))).map_err(|e| e.to_string())?;
    std::fs::write(&floppy, floppy_image("VERIF.PRG", &prg)?).map_err(|e| e.to_string())?;

    // Modèle de l'écran : fond, puis sprite aux positions (dans l'ordre).
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let mut screen: Vec<u32> = (0..200 * width)
        .map(|i| background(i % width, planes))
        .collect();
    for &(x0, y0) in &positions {
        for p in SIZE.rect().points() {
            if frame.is_opaque(p, mode.transparency) {
                let (x, y) = (u32::from(x0) + p.x as u32, u32::from(y0) + p.y as u32);
                screen[(y * width + x) as usize] = frame.pixels.get(p).unwrap_or(0);
            }
        }
    }

    // Hatari piloté par hconsole.
    let home = dir.join(format!("home-{tag}"));
    let shots =
        std::path::absolute(dir.join(format!("captures-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let script = dir.join(format!("hconsole-{tag}.txt"));
    std::fs::write(&script, "sleep 14\nscreenshot\nsleep 2\nkill\n").map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .args(["-s", "KILL", "90", "python3", "-I"])
        .arg(hconsole)
        .arg(&script)
        .args(["--exit", "--", "--tos"])
        .arg(tos)
        .args([
            "--machine",
            if ste { "ste" } else { "st" },
            "--monitor",
            "rgb",
            "--disk-a",
        ])
        .arg(&floppy)
        .args(["--fast-boot", "on", "--sound", "off", "--screenshot-dir"])
        .arg(&shots)
        .args([
            "--borders",
            "off",
            "--zoom",
            "1",
            "--statusbar",
            "off",
            "--drive-led",
            "off",
            "--crop",
            "on",
            "--confirm-quit",
            "off",
            "-w",
        ])
        .env("HOME", &home)
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = shots.join("grab0001.png");
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture Hatari absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    let (sx, sy) = (img.size.width / width, img.size.height / 200);
    if sx == 0 || sy == 0 {
        return Err(format!(
            "capture de {}×{} inattendue",
            img.size.width, img.size.height
        ));
    }
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    // Couleurs telles que Hatari les affiche : niveau STE v (4 bits) → v × 17 ;
    // niveau ST v (3 bits) → 2v × 17 (le ST est traité comme un STE au bit de
    // poids faible nul). Comparaison RVB stricte (± 4 par composante) : une
    // erreur d'ordre des bits STE décale le niveau d'au moins un cran (17).
    let level = |c: u32, shift: u32| -> u8 {
        if ste {
            ((c >> shift & 15) * 17) as u8
        } else {
            ((c >> shift & 7) * 2 * 17) as u8
        }
    };
    let rgb: Vec<Rgba8> = ctx
        .codes
        .iter()
        .map(|c| {
            let (rs, gs) = if ste { (8, 4) } else { (6, 3) };
            Rgba8::rgb(level(c.0, rs), level(c.0, gs), level(c.0, 0))
        })
        .collect();
    let close = |a: Rgba8, b: Rgba8| {
        a.r.abs_diff(b.r) <= 4 && a.g.abs_diff(b.g) <= 4 && a.b.abs_diff(b.b) <= 4
    };
    let (mut mismatches, mut first) = (0, None);
    for y in 0..200u32 {
        for x in 0..width {
            let want = rgb[screen[(y * width + x) as usize] as usize];
            let got = img.get(x * sx + sx / 2, y * sy).unwrap_or(Rgba8::BLACK);
            if !close(want, got) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{} — {} : sprite {}×{} masqué ({planes} plans), positions {positions:?}, fond de bitplans",
            if ste { "STE" } else { "ST" },
            mode.name,
            SIZE.width,
            SIZE.height
        ),
        format!(
            "  capture Hatari {}×{} (pixel = {sx}×{sy})",
            img.size.width, img.size.height
        ),
        format!("  écran Hatari ↔ attendu ({width}×200) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// TOS du Falcon : variable `ATARI_TOS_FALCON`, sinon la première image
/// TOS 4.x de [`tos_dirs`].
fn find_falcon_tos() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ATARI_TOS_FALCON") {
        return Some(PathBuf::from(p));
    }
    find_tos_in_dirs(0x0400..0x0500)
}

/// Vérification Falcon (320×240 VGA) : 256 couleurs ou couleur vraie.
fn run_falcon(
    dir: &Path,
    tos: &Path,
    vasm: &str,
    hconsole: &Path,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    use sprite_formats::asm::{FalconExample, falcon_example_prg};
    let tc = mode_id == "sw-tc";
    let (_, mode) = find_mode("atari-falcon", mode_id).ok_or("profil absent")?;
    let size = Size::new(32, 16);
    let mut pal = default_palette(mode);
    if !tc {
        for i in 16..80u32 {
            pal.entries[i as usize] = sprite_core::HwColor(
                ((i * 5) % 64) << 12 | ((i * 11 + 7) % 64) << 6 | ((i * 23 + 3) % 64),
            );
        }
    }
    let mut project = Project::new("verif-falcon", "atari-falcon", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    {
        let f = project
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
            .map_err(|e| e.to_string())?;
        for pt in size.rect().points() {
            let v = if tc {
                use sprite_hardware::model::expand_level;
                Rgba8::rgb(
                    expand_level((pt.x % 32) as u32, 5),
                    expand_level(((pt.y * 4 + pt.x) % 64) as u32, 6),
                    expand_level(((pt.x * pt.y) % 32) as u32, 5),
                )
                .to_u32()
            } else {
                16 + ((pt.x / 2 + pt.y * 3) % 64) as u32
            };
            f.paint(pt, Ink::Color(v), Transparency::Mask);
            if (pt.x + 2 * pt.y) % 7 == 0 {
                f.paint(pt, Ink::Erase, Transparency::Mask);
            }
        }
    }
    let files =
        run_export(&project, "falcon-sprite", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = files
        .iter()
        .find(|f| f.name.ends_with(if tc { ".ftc" } else { ".fp8" }))
        .ok_or("données absentes")?
        .bytes
        .clone();
    let tag = format!("falcon-{}", mode_id.trim_start_matches("sw-"));
    std::fs::write(dir.join(format!("{tag}.dat")), &data).map_err(|e| e.to_string())?;
    let pal_bytes = files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .map(|f| f.bytes.clone());
    if let Some(p) = &pal_bytes {
        std::fs::write(dir.join(format!("{tag}.pal")), p).map_err(|e| e.to_string())?;
    }
    let fill: u32 = if tc { 0x1234_8C51 } else { 0x0F0F_33CC };
    let positions: [(u16, u16); 3] = [(0, 0), (37, 21), (270, 220)];
    let pal_name = format!("{tag}.pal");
    let src = falcon_example_prg(&FalconExample {
        data: &format!("{tag}.dat"),
        palette: (!tc).then_some(pal_name.as_str()),
        true_colour: tc,
        width: if tc {
            size.width as u16
        } else {
            (size.width / 16) as u16
        },
        height: size.height as u16,
        fill,
        positions: &positions,
        wait_key: false,
    });
    let asm = format!("verif-{tag}.s");
    std::fs::write(dir.join(&asm), src).map_err(|e| e.to_string())?;
    let prg_name = format!("verif-{tag}.prg");
    let out = Command::new(vasm)
        .args(["-quiet", "-Ftos", "-o", &prg_name, &asm])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let prg = std::fs::read(dir.join(&prg_name)).map_err(|e| e.to_string())?;
    let floppy =
        std::path::absolute(dir.join(format!("verif-{tag}.st"))).map_err(|e| e.to_string())?;
    std::fs::write(&floppy, floppy_image("VERIF.PRG", &prg)?).map_err(|e| e.to_string())?;

    // Modèle de l'écran (couleurs 8 bits telles qu'affichées par Hatari).
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let codes = &project.palettes[0].entries;
    let index_rgb = |v: u32| {
        let c = codes.get(v as usize).map_or(0, |c| c.0);
        Rgba8::rgb(
            ((c >> 12 & 63) << 2) as u8,
            ((c >> 6 & 63) << 2) as u8,
            ((c & 63) << 2) as u8,
        )
    };
    let word_rgb = |w: u16| {
        Rgba8::rgb(
            ((w >> 11) << 3) as u8,
            (((w >> 5) & 63) << 2) as u8,
            ((w & 31) << 3) as u8,
        )
    };
    let mut screen = vec![Rgba8::BLACK; 320 * 240];
    for y in 0..240usize {
        for x in 0..320usize {
            screen[y * 320 + x] = if tc {
                let w = if x % 2 == 0 {
                    (fill >> 16) as u16
                } else {
                    fill as u16
                };
                word_rgb(w)
            } else {
                // 8 plans : 16 octets par groupe, le motif de 8 octets se répète.
                let words = [(fill >> 16) as u16, fill as u16];
                let bit = 0x8000u16 >> (x % 16);
                let v: u32 = (0..8)
                    .map(|n| u32::from(words[n % 2] & bit != 0) << n)
                    .sum();
                index_rgb(v)
            };
        }
    }
    for &(x0, y0) in &positions {
        for p in size.rect().points() {
            if frame.is_opaque(p, mode.transparency) {
                let v = frame.pixels.get(p).unwrap_or(0);
                let (x, y) = (x0 as usize + p.x as usize, y0 as usize + p.y as usize);
                screen[y * 320 + x] = if tc {
                    // Hatari affiche le mot RGB 565 décalé (r5 << 3…).
                    let c = Rgba8::from_u32(v);
                    word_rgb(
                        u16::from(c.r >> 3) << 11 | u16::from(c.g >> 2) << 5 | u16::from(c.b >> 3),
                    )
                } else {
                    index_rgb(v)
                };
            }
        }
    }

    let home = dir.join(format!("home-{tag}"));
    let shots =
        std::path::absolute(dir.join(format!("captures-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let script = dir.join(format!("hconsole-{tag}.txt"));
    std::fs::write(&script, "sleep 20\nscreenshot\nsleep 2\nkill\n").map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .args(["-s", "KILL", "90", "python3", "-I"])
        .arg(hconsole)
        .arg(&script)
        .args(["--exit", "--", "--tos"])
        .arg(tos)
        .args(["--machine", "falcon", "--monitor", "vga", "--disk-a"])
        .arg(&floppy)
        .args(["--fast-boot", "on", "--sound", "off", "--screenshot-dir"])
        .arg(&shots)
        .args([
            "--borders",
            "off",
            "--zoom",
            "1",
            "--statusbar",
            "off",
            "--drive-led",
            "off",
            "--crop",
            "on",
            "--confirm-quit",
            "off",
            "-w",
        ])
        .env("HOME", &home)
        .current_dir(dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = shots.join("grab0001.png");
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture Hatari absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    let (sx, sy) = (img.size.width / 320, img.size.height / 240);
    if sx == 0 || sy == 0 {
        return Err(format!(
            "capture de {}×{} inattendue",
            img.size.width, img.size.height
        ));
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..240u32 {
        for x in 0..320u32 {
            let want = screen[(y * 320 + x) as usize];
            let got = img.get(x * sx + sx / 2, y * sy).unwrap_or(Rgba8::BLACK);
            if want.r.abs_diff(got.r) > 4
                || want.g.abs_diff(got.g) > 4
                || want.b.abs_diff(got.b) > 4
            {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "Falcon — {} : sprite {}×{} masqué, positions {positions:?}",
            mode.name, size.width, size.height
        ),
        format!(
            "  capture Hatari {}×{} (pixel = {sx}×{sy})",
            img.size.width, img.size.height
        ),
        format!("  écran Hatari ↔ attendu (320×240) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification Atari ST (basse et moyenne résolution).
pub fn run() -> Result<Outcome, String> {
    if !crate::has("hatari") {
        return Err("outil manquant : hatari".into());
    }
    let tos = find_tos().ok_or("image TOS introuvable (variable ATARI_TOS)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    let hconsole = find_hconsole().ok_or("hconsole (Hatari) introuvable")?;
    let dir = work_dir("atari")?;
    let version = Command::new("hatari")
        .arg("--version")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .to_owned()
        })
        .unwrap_or_default();
    let mut ok = true;
    // STE : Hatari exige TOS ≥ 1.06 (ou EmuTOS) pour le mode STE ; avec une
    // TOS plus ancienne il repasse en ST. Variable ATARI_TOS_STE pour
    // vérifier aussi la palette 4096 couleurs.
    let ste_tos = std::env::var("ATARI_TOS_STE")
        .ok()
        .map(PathBuf::from)
        .or_else(find_ste_tos);
    let mut details = vec![format!("émulateur : {version}, TOS {}", tos.display())];
    for (machine, mode) in [("atari-st", "sw-low"), ("atari-st", "sw-med")] {
        let (good, d) = run_mode(&dir, &tos, &vasm, &hconsole, machine, mode)?;
        ok &= good;
        details.extend(d);
    }
    match &ste_tos {
        Some(t) => {
            details.push(format!(
                "TOS STE : {} (version {:04X})",
                t.display(),
                tos_version(t).unwrap_or(0)
            ));
            let (good, d) = run_mode(&dir, t, &vasm, &hconsole, "atari-ste", "sw-low")?;
            ok &= good;
            details.extend(d);
        }
        None => {
            ok = false;
            details.push(
                "STE non vérifié : Hatari exige une TOS ≥ 1.06 ou EmuTOS pour le mode STE (variable ATARI_TOS_STE)"
                    .into(),
            );
        }
    }
    match find_falcon_tos() {
        Some(t) => {
            details.push(format!(
                "TOS Falcon : {} (version {:04X})",
                t.display(),
                tos_version(&t).unwrap_or(0)
            ));
            for mode in ["sw-256", "sw-tc"] {
                let (good, d) = run_falcon(&dir, &t, &vasm, &hconsole, mode)?;
                ok &= good;
                details.extend(d);
            }
        }
        None => {
            // Comme pour le STE : une ROM manquante fait échouer la cible
            // (règle commune de sprite-verify).
            ok = false;
            details.push(
                "Falcon non vérifié : TOS 4.x introuvable (variable ATARI_TOS_FALCON)".into(),
            );
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "atari",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floppy_layout() {
        let img = floppy_image("VERIF.PRG", &[0x60, 0x1A, 1, 2]).unwrap();
        assert_eq!(img.len(), 737_280);
        assert_eq!(&img[11..13], &[0x00, 0x02]); // 512 octets par secteur
        assert_eq!(img[13], 2);
        assert_eq!(&img[7 * 512..7 * 512 + 11], b"AUTO       ");
        // FAT : clusters 2 et 3 en fin de chaîne.
        assert_eq!(&img[512..512 + 6], &[0xF9, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        let file = 14 * 512 + 1024;
        assert_eq!(&img[file..file + 4], &[0x60, 0x1A, 1, 2]);
    }

    #[test]
    fn background_pattern() {
        // Pixel 7 = bit 8 : 0F0F → 1, 33CC → 1, 5555 → 1, 00FF → 0.
        assert_eq!(background(7, 4), 7);
        assert_eq!(background(15, 4), 13); // plans 0, 2 et 3
    }

    #[test]
    fn test_projects_are_compliant() {
        for m in ["sw-low", "sw-med"] {
            let p = test_project("atari-st", m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
