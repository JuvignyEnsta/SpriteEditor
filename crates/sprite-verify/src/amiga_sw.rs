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
//! Chaque mode est vérifié avec les deux routines : `amiga_draw_masked`
//! (68000) et `amiga_blit_masked` (blitter, données recopiées en mémoire
//! Chip). Les modes à 6 bitplans couvrent l'**Extra Half-Brite** (palette de
//! test dont les 64 couleurs, demi-teintes comprises, sont distinctes ;
//! sprite utilisant les 62 premiers index) et le **HAM6** (sprite en
//! couleur directe : couleurs de base après chaque pixel transparent, puis
//! modifications du rouge, du vert et du bleu). L'écran capturé est comparé
//! en RVB (± 4 par composante) au modèle : couleur des registres, de leurs
//! demi-teintes (`(code >> 1) & $777`) ou couleur HAM attendue.
//!
//! Contrôles complémentaires : décodage inverse du `.bob` (et des
//! opérations HAM6) et lecture du fichier `.iff` par `ilbmtoppm` (Netpbm),
//! décodeur indépendant qui gère `CAMG` EHB et HAM.

use crate::amiga::{bootblock_checksum, find_fsuae, find_kickstart, find_vasm};
use crate::capture::{capture_window, close_windows};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{AmigaExample, amiga_example};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::amiga_planar::{decode_frame, decode_ham};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::ham::{HamMode, HamOp, code_of, rgba_of};
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::amiga::{half_brite, is_hires, palette_registers, planes};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

const SIZE: Size = Size::new(48, 20);

struct Case {
    machine: &'static str,
    mode: &'static str,
    /// Routine au blitter (sinon 68000).
    blitter: bool,
}

const fn case(machine: &'static str, mode: &'static str, blitter: bool) -> Case {
    Case {
        machine,
        mode,
        blitter,
    }
}

const CASES: [Case; 14] = [
    case("amiga-ocs", "sw-lores32", false),
    case("amiga-ocs", "sw-lores16", false),
    case("amiga-ocs", "sw-hires16", false),
    case("amiga-aga", "sw-lores256", false),
    case("amiga-ocs", "sw-ehb", false),
    case("amiga-ocs", "sw-ham6", false),
    case("amiga-aga", "sw-ham8", false),
    case("amiga-ocs", "sw-lores32", true),
    case("amiga-ocs", "sw-lores16", true),
    case("amiga-ocs", "sw-hires16", true),
    case("amiga-aga", "sw-lores256", true),
    case("amiga-ocs", "sw-ehb", true),
    case("amiga-ocs", "sw-ham6", true),
    case("amiga-aga", "sw-ham8", true),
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

/// Palette EHB de test : 32 registres puis leurs demi-teintes, les 64
/// couleurs étant toutes distinctes (le repère, index 63, est unique).
fn ehb_palette() -> Vec<HwColor> {
    let mut base: Vec<u32> = Vec::new();
    let mut k = 0u32;
    while base.len() < 32 {
        let c = (k * 0x3A7 + 0x125) & 0xFFF;
        let all: Vec<u32> = base.iter().flat_map(|&b| [b, half_brite(b)]).collect();
        if c != half_brite(c) && !all.contains(&c) && !all.contains(&half_brite(c)) {
            base.push(c);
        }
        k += 1;
    }
    let halves: Vec<u32> = base.iter().map(|&c| half_brite(c)).collect();
    base.into_iter().chain(halves).map(HwColor).collect()
}

/// Variante HAM d'un mode logiciel Amiga, s'il en a une.
fn ham_of(mode: &str) -> Option<HamMode> {
    match mode {
        "sw-ham6" => Some(HamMode::Ham6),
        "sw-ham8" => Some(HamMode::Ham8),
        _ => None,
    }
}

/// Index du fond et des repères d'un mode (les deux derniers registres de
/// base en HAM).
fn fill_and_mark(mode: &str) -> Result<(usize, usize), String> {
    let n = match ham_of(mode) {
        Some(ham) => ham.base_entries(),
        None => 1usize << planes(mode).ok_or("mode logiciel attendu")?,
    };
    Ok((n - 2, n - 1))
}

/// Valeur de pixel d'un registre de base (fond, repères) : l'index, ou
/// `index << 2` en HAM8.
fn register_value(mode: &str, index: usize) -> u8 {
    match ham_of(mode) {
        Some(ham) => HamOp::Base(index as u8).value(ham),
        None => index as u8,
    }
}

/// Projet de test : 48×20. Modes indexés : index 0 … n−3 (n−2 = fond,
/// n−1 = repères). HAM : registres de base 0 … n−3 après chaque pixel
/// transparent et une fois sur quatre, sinon une composante modifiée
/// (rouge, vert, bleu tour à tour, donnée variable) ; registre n−2 = fond,
/// n−1 = repères (jamais produit par le sprite).
pub fn test_project(machine: &str, mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode(machine, mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    let ham = mode.ham();
    pal.entries = if let Some(h) = ham {
        test_palette(machine == "amiga-aga", h.base_entries())
    } else if mode_id == "sw-ehb" {
        ehb_palette()
    } else {
        test_palette(
            machine == "amiga-aga",
            1usize << planes(mode_id).ok_or("mode logiciel attendu")?,
        )
    };
    let codes: Vec<u32> = pal.entries.iter().map(|c| c.0).collect();
    let fill_value = sprite_hardware::model::default_fill(mode);
    let mut p = Project::new("verif-amiga-sw", machine, mode_id, pal, SIZE, fill_value)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let (fill, mark) = fill_and_mark(mode_id)?;
    for y in 0..SIZE.height as i32 {
        let mut prev: Option<u32> = None;
        for x in 0..SIZE.width as i32 {
            let pt = Point::new(x, y);
            if (x * 2 + y) % 5 == 0 {
                f.paint(pt, Ink::Erase, Transparency::Mask);
                prev = None;
                continue;
            }
            let Some(h) = ham else {
                let v = ((x * 7 + y * 3) as usize % fill) as u32;
                f.paint(pt, Ink::Color(v), Transparency::Mask);
                continue;
            };
            let base = codes[(x * 7 + y * 3) as usize % fill];
            let code = match prev {
                Some(c) if (x + y) % 4 != 0 => {
                    let v = ((x * 5 + y * 3) as u32 & ((1 << h.data_bits()) - 1)) as u8;
                    let op = match (x + y) % 3 {
                        0 => HamOp::Red(v),
                        1 => HamOp::Green(v),
                        _ => HamOp::Blue(v),
                    };
                    let m = op.apply(h, Some(c), &codes).unwrap_or(base);
                    if m == codes[mark] { base } else { m }
                }
                _ => base,
            };
            prev = Some(code);
            f.paint(
                pt,
                Ink::Color(rgba_of(h, code).to_u32()),
                Transparency::Mask,
            );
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
    let routine = if case.blitter { "blitter" } else { "68000" };
    let tag = if case.blitter {
        format!("{}-blit", case.mode)
    } else {
        case.mode.to_owned()
    };
    let tag = tag.as_str();
    let np = planes(case.mode).ok_or("mode")?;
    let hires = is_hires(case.mode);
    let (fill, mark) = fill_and_mark(case.mode)?;
    let width: u32 = if hires { 640 } else { 320 };
    let project = test_project(case.machine, case.mode)?;
    let (_, mode) = find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let ham = mode.ham();
    let physical = mode.color.physical();
    // Couleur affichée de chaque entrée de palette (registres, demi-teintes
    // EHB, registres de base HAM).
    let rgb: Vec<Rgba8> = project.palettes[0]
        .entries
        .iter()
        .map(|c| physical.to_rgba(*c).unwrap_or(Rgba8::BLACK))
        .collect();
    let base: Vec<u32> = project.palettes[0].entries.iter().map(|c| c.0).collect();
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
    // Couleur attendue de chaque pixel du sprite (`None` = transparent).
    let drawing: Vec<Option<Rgba8>> = SIZE
        .rect()
        .points()
        .map(|p| {
            frame.is_opaque(p, Transparency::Mask).then(|| {
                let v = frame.pixels.get(p).unwrap_or(0);
                if let Some(h) = ham {
                    rgba_of(h, code_of(h, Rgba8::from_u32(v)))
                } else {
                    rgb.get(v as usize).copied().unwrap_or(Rgba8::BLACK)
                }
            })
        })
        .collect();
    let values = decode_frame(&bob, SIZE.width, SIZE.height, np).map_err(|e| e.to_string())?;
    let decoded: Vec<Option<Rgba8>> = if let Some(h) = ham {
        decode_ham(h, &values, SIZE.width, &base)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|c| c.map(|c| rgba_of(h, c)))
            .collect()
    } else {
        values
            .iter()
            .map(|v| v.map(|i| rgb.get(i as usize).copied().unwrap_or(Rgba8::BLACK)))
            .collect()
    };
    let data_diff = decoded.iter().zip(&drawing).filter(|(a, b)| a != b).count();

    // Décodeur indépendant : ilbmtoppm (gère CAMG EHB et HAM6). Pas en
    // HAM8 : ilbmtoppm y lit le contrôle dans les 2 bits **forts** de la
    // valeur (`rawrow >> hambits`), alors que Denise le lit dans les plans 1
    // et 2 (bits faibles, WinUAE `decode_ham_pixel_aga`) ; voir
    // `[amiga-ham-ehb]` dans docs/hardware/verification.md.
    let ham8 = ham == Some(HamMode::Ham8);
    let iff_check = if crate::has("ilbmtoppm") && !ham8 {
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
                        d.is_some_and(|c| {
                            px.get(i * 3..i * 3 + 3).is_none_or(|g| {
                                let got = Rgba8::rgb(g[0], g[1], g[2]);
                                if ham.is_some() {
                                    // ilbmtoppm ne remplace que les 4 bits forts
                                    // de la composante 8 bits (il garde les 4
                                    // bits faibles du pixel précédent) : on
                                    // compare la valeur 12 bits du matériel.
                                    (got.r >> 4, got.g >> 4, got.b >> 4)
                                        != (c.r >> 4, c.g >> 4, c.b >> 4)
                                } else {
                                    !close(got, c)
                                }
                            })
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
        registers: palette_registers(case.mode).ok_or("mode")? as u16,
        ham: ham.is_some(),
        blitter: case.blitter,
        words: (SIZE.width / 16) as u16,
        height: SIZE.height as u16,
        hires,
        aga,
        fill: register_value(case.mode, fill),
        marks: &marks,
        mark_index: register_value(case.mode, mark),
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

    // Écran attendu (couleurs).
    let mut screen = vec![rgb[fill]; (width * 256) as usize];
    for &(x, y) in &marks {
        screen[(u32::from(y) * width + u32::from(x)) as usize] = rgb[mark];
    }
    for &(x0, y0) in &positions {
        for (i, d) in drawing.iter().enumerate() {
            if let Some(c) = d {
                let p = Point::new(i as i32 % SIZE.width as i32, i as i32 / SIZE.width as i32);
                let (x, y) = (u32::from(x0) + p.x as u32, u32::from(y0) + p.y as u32);
                screen[(y * width + x) as usize] = *c;
            }
        }
    }
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256u32 {
        for x in 0..width {
            let px = (ox + (f64::from(x) + 0.5) * sx) as u32;
            let py = (oy + (f64::from(y) + 0.5) * sy) as u32;
            let got = img.get(px, py);
            let want = screen[(y * width + x) as usize];
            if !got.is_some_and(|g| close(g, want)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    let mut details = vec![
        format!(
            "{} / {} (routine {routine}) : {np} bitplans, sprite 48×20 en {positions:?}, fond index {fill}, repères index {mark}",
            case.machine, case.mode
        ),
        format!(
            "  contrôle dessin ↔ décodage du .bob{} : {data_diff} écart(s)",
            ham.map(|h| format!(" (opérations {})", h.label())).unwrap_or_default()
        ),
        match iff_check {
            Some(d) => format!(
                "  contrôle dessin ↔ .iff lu par ilbmtoppm{} : {d} écart(s)",
                if ham.is_some() {
                    " (quartets forts, 12 bits)"
                } else {
                    ""
                }
            ),
            None if ham8 => "  .iff non relu par ilbmtoppm : convention HAM8 différente (contrôle dans les bits forts)".into(),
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

/// Couleurs égales à ± 4 par composante (arrondis de l'émulateur).
fn close(a: Rgba8, b: Rgba8) -> bool {
    a.r.abs_diff(b.r) <= 4 && a.g.abs_diff(b.g) <= 4 && a.b.abs_diff(b.b) <= 4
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
    // AMIGA_SW_ROUTINE = blitter ou 68000 : une seule des deux routines.
    let routine = std::env::var("AMIGA_SW_ROUTINE").ok();
    let mut ok = true;
    let mut details = Vec::new();
    for case in CASES
        .iter()
        .filter(|c| only.as_deref().is_none_or(|m| m == c.mode))
        .filter(|c| {
            routine
                .as_deref()
                .is_none_or(|r| (r == "blitter") == c.blitter)
        })
    {
        match run_case(&dir, &fsuae, &vasm, case) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!(
                    "{} / {} (routine {}) : erreur : {e}",
                    case.machine,
                    case.mode,
                    if case.blitter { "blitter" } else { "68000" }
                ));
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
