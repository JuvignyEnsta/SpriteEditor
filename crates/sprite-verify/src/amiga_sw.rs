//! Vérification des modes logiciels Amiga : `amiga-planar` et le programme
//! d'exemple d'`amiga-asm` dans **FS-UAE** (A500 + Kickstart 1.3 pour
//! l'OCS, A1200 + Kickstart 3.x pour l'AGA).
//!
//! Le programme d'exemple (code relogeable, assemblé par vasm avec `-Fbin`)
//! est placé sur la disquette à partir de l'octet 1024 ; un bloc
//! d'amorçage le lit (trackdisk, `CMD_READ` par `DoIO`), arrête le moteur
//! et l'appelle. Le programme remplit l'écran, allume deux pixels repères
//! (index réservé) et dessine le sprite en trois positions, dont deux qui
//! se chevauchent et des abscisses quelconques (décalage de 0 à 15 bits).
//! La fenêtre de FS-UAE est capturée dans l'affichage Xephyr isolé ;
//! l'échelle et l'origine sont déduites des repères, puis chaque pixel de
//! l'écran (320 ou 640 × 256) est comparé au modèle.
//!
//! Contrôles complémentaires : décodage inverse du `.bob` et lecture du
//! fichier `.iff` par `ilbmtoppm` (Netpbm), décodeur indépendant.

use crate::amiga::{bootblock_checksum, find_fsuae, find_kickstart, find_vasm};
use crate::capture::{capture_window, close_windows};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{AmigaExample, amiga_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::amiga_planar::decode_frame;
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::{ColorModel, default_palette};
use sprite_hardware::profiles::amiga::{is_hires, planes};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const SIZE: Size = Size::new(48, 20);

struct Case {
    machine: &'static str,
    mode: &'static str,
}

const CASES: [Case; 4] = [
    Case {
        machine: "amiga-ocs",
        mode: "sw-lores32",
    },
    Case {
        machine: "amiga-ocs",
        mode: "sw-lores16",
    },
    Case {
        machine: "amiga-ocs",
        mode: "sw-hires16",
    },
    Case {
        machine: "amiga-aga",
        mode: "sw-lores256",
    },
];

/// Palette de test : couleurs toutes distinctes.
fn test_palette(aga: bool, n: usize) -> Vec<HwColor> {
    let mut out: Vec<HwColor> = Vec::new();
    let mut k = 0u32;
    while out.len() < n {
        let c = if aga {
            ((k * 53 + 17) % 256) << 16 | ((k * 101 + 40) % 256) << 8 | ((k * 29 + 200) % 256)
        } else {
            (k * 0x3A7 + 0x125) & 0xFFF
        };
        if !out.contains(&HwColor(c)) {
            out.push(HwColor(c));
        }
        k += 1;
    }
    out
}

/// Projet de test : 48×20, index 0 … n−3 (n−2 = fond, n−1 = repères).
pub fn test_project(machine: &str, mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let n = 1usize << planes(mode_id).ok_or("mode logiciel attendu")?;
    let mut pal = default_palette(mode);
    pal.entries = test_palette(machine == "amiga-aga", n);
    let mut p = Project::new("verif-amiga-sw", machine, mode_id, pal, SIZE, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in SIZE.rect().points() {
        let v = ((pt.x * 7 + pt.y * 3) as usize % (n - 2)) as u32;
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x * 2 + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Bloc d'amorçage : lit `len` octets (multiple de 512) depuis l'octet 1024
/// dans de la mémoire publique, arrête le moteur et appelle le programme.
fn loader_source(len: usize) -> String {
    format!(
        r#"; Bloc d'amorçage (sprite-verify) : charge et lance le programme.
        dc.b "DOS",0
        dc.l 0
        dc.l 880
start:  move.l  a1,a3           ; IOStdReq du trackdisk
        move.l  4.w,a6
        move.l  #{len},d0
        moveq   #1,d1           ; MEMF_PUBLIC
        jsr     -198(a6)        ; AllocMem
        tst.l   d0
        beq.s   fail
        move.l  d0,a2
        move.l  a3,a1
        move.w  #2,28(a1)       ; CMD_READ
        move.l  #{len},36(a1)
        move.l  a2,40(a1)
        move.l  #1024,44(a1)
        jsr     -456(a6)        ; DoIO
        tst.b   d0
        bne.s   fail
        move.l  a3,a1
        move.w  #9,28(a1)       ; TD_MOTOR : arrêt
        clr.l   36(a1)
        jsr     -456(a6)
        jsr     (a2)
loop:   bra.s   loop
fail:   move.w  #$0f00,$dff180
        bra.s   fail
"#
    )
}

fn assemble(vasm: &str, dir: &Path, src: &str, out: &str, format: &str) -> Result<Vec<u8>, String> {
    let r = Command::new(vasm)
        .args(["-quiet", format, "-nosym", "-o", out, src])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(format!(
            "vasm {src} : {}",
            String::from_utf8_lossy(&r.stderr)
        ));
    }
    std::fs::read(dir.join(out)).map_err(|e| e.to_string())
}

/// Lit un PPM binaire (P6) produit par `ilbmtoppm`.
fn read_ppm(data: &[u8]) -> Option<(u32, u32, &[u8])> {
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 {
        while data.get(i)?.is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while !data.get(i)?.is_ascii_whitespace() {
            i += 1;
        }
        fields.push(std::str::from_utf8(&data[start..i]).ok()?);
    }
    (fields[0] == "P6" && fields[3] == "255").then_some(())?;
    let (w, h) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    Some((w, h, data.get(i + 1..)?))
}

fn run_case(
    dir: &Path,
    fsuae: &str,
    vasm: &str,
    case: &Case,
) -> Result<(bool, Vec<String>), String> {
    let aga = case.machine == "amiga-aga";
    let kick = if aga {
        crate::aga::find_kickstart_aga().ok_or("Kickstart 3.x introuvable (AMIGA_KICKSTART_AGA)")?
    } else {
        find_kickstart().ok_or("Kickstart 1.3 introuvable (AMIGA_KICKSTART)")?
    };
    let tag = case.mode;
    let np = planes(case.mode).ok_or("mode")?;
    let hires = is_hires(case.mode);
    let n = 1usize << np;
    let (fill, mark) = (n - 2, n - 1);
    let width: u32 = if hires { 640 } else { 320 };
    let project = test_project(case.machine, case.mode)?;
    let (_, mode) = find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let ColorModel::Indexed { physical, .. } = mode.color else {
        return Err("mode indexé attendu".into());
    };
    let rgb: Vec<Rgba8> = project.palettes[0]
        .entries
        .iter()
        .map(|c| physical.to_rgba(*c).unwrap_or(Rgba8::BLACK))
        .collect();
    let files =
        run_export(&project, "amiga-planar", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| f.bytes.clone())
            .ok_or(format!("pas de {ext}"))
    };
    let (bob, pal, iff) = (get(".bob")?, get(".pal")?, get(".iff")?);
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let drawing: Vec<Option<u32>> = SIZE
        .rect()
        .points()
        .map(|p| {
            frame
                .is_opaque(p, Transparency::Mask)
                .then(|| frame.pixels.get(p).unwrap_or(0))
        })
        .collect();
    let decoded = decode_frame(&bob, SIZE.width, SIZE.height, np).map_err(|e| e.to_string())?;
    let data_diff = decoded.iter().zip(&drawing).filter(|(a, b)| a != b).count();

    // Décodeur indépendant : ilbmtoppm.
    let iff_check = if crate::has("ilbmtoppm") {
        std::fs::write(dir.join(format!("{tag}.iff")), &iff).map_err(|e| e.to_string())?;
        let out = Command::new("ilbmtoppm")
            .arg(dir.join(format!("{tag}.iff")))
            .stderr(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        match read_ppm(&out.stdout) {
            Some((w, h, px)) if (w, h) == (SIZE.width, SIZE.height) => {
                let diff = drawing
                    .iter()
                    .enumerate()
                    .filter(|(i, d)| {
                        d.is_some_and(|v| {
                            let c = rgb[v as usize];
                            px.get(i * 3..i * 3 + 3) != Some(&[c.r, c.g, c.b][..])
                        })
                    })
                    .count();
                Some(diff)
            }
            _ => return Err("ilbmtoppm : sortie illisible".into()),
        }
    } else {
        None
    };

    // Programme : fond, repères, sprite en trois positions.
    let k = if hires { 2 } else { 1 };
    let positions = [(37 * k, 21), (45 * k, 30), (250 * k, 200)];
    let marks = [(0u16, 40u16), (width as u16 - 1, 255)];
    std::fs::write(dir.join(format!("{tag}.bob")), &bob).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.pal")), &pal).map_err(|e| e.to_string())?;
    let src = amiga_example(&AmigaExample {
        data: &format!("{tag}.bob"),
        palette: &format!("{tag}.pal"),
        planes: np as u8,
        words: (SIZE.width / 16) as u16,
        height: SIZE.height as u16,
        hires,
        aga,
        fill: fill as u8,
        marks: &marks,
        mark_index: mark as u8,
        positions: &positions,
        wait_mouse: false,
    });
    std::fs::write(dir.join(format!("{tag}.s")), src).map_err(|e| e.to_string())?;
    let mut payload = assemble(
        vasm,
        dir,
        &format!("{tag}.s"),
        &format!("{tag}.bin"),
        "-Fbin",
    )?;
    payload.resize(payload.len().div_ceil(512) * 512, 0);
    std::fs::write(
        dir.join(format!("boot-{tag}.s")),
        loader_source(payload.len()),
    )
    .map_err(|e| e.to_string())?;
    let code = assemble(
        vasm,
        dir,
        &format!("boot-{tag}.s"),
        &format!("boot-{tag}.bin"),
        "-Fbin",
    )?;
    let mut block = [0u8; 1024];
    block
        .get_mut(..code.len())
        .ok_or("bloc d'amorçage trop grand")?
        .copy_from_slice(&code);
    bootblock_checksum(&mut block);
    let mut adf = block.to_vec();
    adf.extend(&payload);
    adf.resize(901_120, 0);
    let adf_path =
        std::path::absolute(dir.join(format!("verif-{tag}.adf"))).map_err(|e| e.to_string())?;
    std::fs::write(&adf_path, adf).map_err(|e| e.to_string())?;

    // FS-UAE.
    let base = std::path::absolute(dir.join(format!("fsuae-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    close_windows("fs-uae");
    let mut child = crate::capture::on_display(fsuae)?
        .arg(format!("--base_dir={}", base.display()))
        .arg(format!(
            "--amiga_model={}",
            if aga { "A1200" } else { "A500" }
        ))
        .arg(format!("--kickstart_file={}", kick.display()))
        .arg("--slow_memory=0")
        // Haute résolution : échelle entière (2 × 4) pour échantillonner
        // chaque pixel de 70 ns sans ambiguïté.
        .args(if hires {
            [
                "--zoom=640x512",
                "--window_width=1280",
                "--window_height=1024",
            ]
        } else {
            [
                "--zoom=640x512+border",
                "--window_width=960",
                "--window_height=768",
            ]
        })
        .arg(format!("--floppy_drive_0={}", adf_path.display()))
        .args([
            "--floppy_drive_speed=0",
            "--floppy_drive_volume=0",
            "--fullscreen=0",
            "--initial_input_grab=0",
            "--automatic_input_grab=0",
            "--texture_filter=nearest",
            "--keep_aspect=1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(if aga { 25 } else { 20 }));
    let cap = dir.join(format!("capture-fsuae-{tag}.png"));
    let captured = capture_window("fs-uae", &cap);
    close_windows("fs-uae");
    // Le lanceur snap se termine avec la fenêtre ; erreur ignorée s'il est
    // déjà terminé.
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;

    // Repères → origine et échelle.
    let marker = rgb[mark];
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| c.distance2(marker) < 30) {
                minx = minx.min(x);
                miny = miny.min(y);
                maxx = maxx.max(x);
                maxy = maxy.max(y);
            }
        }
    }
    if minx == u32::MAX {
        return Err(format!("repères introuvables dans {}", cap.display()));
    }
    let (m0, m1) = (marks[0], marks[1]);
    let sx = f64::from(maxx + 1 - minx) / f64::from(m1.0 + 1 - m0.0);
    let sy = f64::from(maxy + 1 - miny) / f64::from(m1.1 + 1 - m0.1);
    let ox = f64::from(minx) - f64::from(m0.0) * sx;
    let oy = f64::from(miny) - f64::from(m0.1) * sy;

    // Écran attendu (index).
    let mut screen = vec![fill as u32; (width * 256) as usize];
    for &(x, y) in &marks {
        screen[(u32::from(y) * width + u32::from(x)) as usize] = mark as u32;
    }
    for &(x0, y0) in &positions {
        for (i, d) in drawing.iter().enumerate() {
            if let Some(v) = d {
                let p = Point::new(i as i32 % SIZE.width as i32, i as i32 / SIZE.width as i32);
                let (x, y) = (u32::from(x0) + p.x as u32, u32::from(y0) + p.y as u32);
                screen[(y * width + x) as usize] = *v;
            }
        }
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256u32 {
        for x in 0..width {
            let px = (ox + (f64::from(x) + 0.5) * sx) as u32;
            let py = (oy + (f64::from(y) + 0.5) * sy) as u32;
            let got = img
                .get(px, py)
                .map(|c| (0..n).min_by_key(|&i| rgb[i].distance2(c)).unwrap_or(0));
            let w = screen[(y * width + x) as usize] as usize;
            if got.map(|g| rgb[g]) != Some(rgb[w]) {
                mismatches += 1;
                first.get_or_insert((x, y, w, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{} / {} : {np} bitplans, sprite 48×20 en {positions:?}, fond index {fill}, repères index {mark}",
            case.machine, case.mode
        ),
        format!("  contrôle dessin ↔ décodage du .bob : {data_diff} écart(s)"),
        match iff_check {
            Some(d) => format!("  contrôle dessin ↔ .iff lu par ilbmtoppm : {d} écart(s)"),
            None => "  ilbmtoppm absent : .iff non relu".into(),
        },
        format!(
            "  émulateur : {fsuae} ({}, {})",
            if aga { "A1200" } else { "A500" },
            kick.display()
        ),
        format!("  échelle mesurée : {sx:.3} × {sy:.3}, origine ({ox:.1}, {oy:.1})"),
        format!("  écran FS-UAE ↔ attendu ({width}×256) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    let ok = mismatches == 0 && data_diff == 0 && iff_check.unwrap_or(0) == 0;
    Ok((ok, details))
}

/// Exécute la vérification des modes logiciels Amiga.
pub fn run() -> Result<Outcome, String> {
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("amiga-sw")?;
    let only = std::env::var("AMIGA_SW_MODE").ok();
    let mut ok = true;
    let mut details = Vec::new();
    for case in CASES
        .iter()
        .filter(|c| only.as_deref().is_none_or(|m| m == c.mode))
    {
        match run_case(&dir, &fsuae, &vasm, case) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{} / {} : erreur : {e}", case.machine, case.mode));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "amiga-sw",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_projects_are_compliant() {
        for c in &super::CASES {
            let p = super::test_project(c.machine, c.mode).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} {}: {r:?}", c.machine, c.mode);
        }
    }
}
