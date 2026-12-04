//! Vérification Amiga AGA : `amiga-aga-sprite` (16, 32, 64 pixels, simples
//! et attachés, palette 24 bits) dans **FS-UAE** (A1200).
//!
//! Le bloc d'amorçage (vasm `vasmm68k_mot`) alloue de la mémoire Chip,
//! **lit les données depuis la disquette** (trackdisk : `CMD_READ` par
//! `DoIO`, à partir de l'octet 1024 : les structures de 64 pixels ne
//! tiennent pas dans les 1024 octets du bloc), coupe le moteur, prend le
//! contrôle de la machine, reloge les pointeurs et allume deux repères dans
//! un bitplan. La liste Copper règle `FMODE` (largeur des sprites),
//! `BPLCON4` (banques de couleurs ESPRM/OSPRM, valeurs différentes de
//! `$0011` pour les éprouver) et écrit les couleurs **sur 24 bits** :
//! `BPLCON3 = banque << 13 | $0C00` puis les mots des bits forts,
//! `BPLCON3 = banque << 13 | $0E00` (LOCT) puis les mots des bits faibles.
//!
//! Comme pour l'OCS : structure exportée telle quelle en (0, 0), copies aux
//! mots de contrôle réécrits ([`aga_control_words`]) en (37, 21) et
//! (250, 200) ; capture de la fenêtre dans l'affichage Xephyr isolé ;
//! échelle et origine déduites des repères ; comparaison RVB (± 3) des
//! 320×256 pixels.

use crate::amiga::{bootblock_checksum, find_fsuae, find_vasm};
use crate::capture::{capture_window, close_windows, on_display};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::amiga::{aga_control_words, decode_sprite_aga};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::amiga::aga::{fmode_sprite_bits, layout};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::Duration;

/// Couleur du fond (COLOR00, 24 bits).
pub(crate) const BACKGROUND: u32 = 0x10_24_38;
/// Couleur des deux repères (COLOR01, 24 bits).
pub(crate) const MARKER: u32 = 0x9A_6B_3C;
/// Pixels repères allumés dans le bitplan (échelle et origine de la capture).
pub(crate) const MARKS: [(u32, u32); 2] = [(0, 40), (319, 255)];
const MOVED: [(u32, u32); 2] = [(37, 21), (250, 200)];
const HEIGHT: u32 = 16;

/// Cas vérifiés : mode, valeur de BPLCON4.
const CASES: [(&str, u16); 4] = [
    ("hw-sprite-16", 0x0011),
    ("hw-sprite-32", 0x0011),
    ("hw-sprite-64", 0x0033),
    ("hw-sprite-attached-64", 0x0022),
];

/// Kickstart pour l'A1200 : variable `AMIGA_KICKSTART_AGA`, sinon une ROM
/// de 512 Kio version 40.x de `~/Emulations/Amiga/Bios`.
pub(crate) fn find_kickstart_aga() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AMIGA_KICKSTART_AGA") {
        return Some(PathBuf::from(p));
    }
    let dir = Path::new(&std::env::var("HOME").ok()?).join("Emulations/Amiga/Bios");
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| std::fs::read(p).is_ok_and(|d| d.len() == 524_288 && d[12] == 0 && d[13] == 40))
        .collect();
    found.sort();
    found.into_iter().next()
}

pub(crate) fn rgb(c: u32) -> Rgba8 {
    Rgba8::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Projet de test : palette 24 bits aux quartets faibles non nuls.
fn test_project(mode_id: &str) -> Result<Project, String> {
    let (width, _) = layout(mode_id).ok_or("mode AGA inconnu")?;
    let (_, mode) = find_mode("amiga-aga", mode_id).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate().skip(1) {
        let i = i as u32;
        *e = HwColor(
            ((i * 53 + 17) % 256) << 16 | ((i * 101 + 40) % 256) << 8 | ((i * 29 + 200) % 256),
        );
    }
    let n = pal.entries.len() as i32;
    let size = Size::new(width, HEIGHT);
    let mut p =
        Project::new("verif-aga", "amiga-aga", mode_id, pal, size, 0).map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let v = 1 + (pt.x + pt.y * 3) % (n - 1);
        f.paint(pt, Ink::Color(v as u32), Transparency::Index(0));
        if (pt.x * 2 + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Color(0), Transparency::Index(0));
        }
    }
    Ok(p)
}

fn push_w(v: &mut Vec<u8>, w: u16) {
    v.extend(w.to_be_bytes());
}

fn align(v: &mut Vec<u8>, n: usize) {
    while !v.len().is_multiple_of(n) {
        v.push(0);
    }
}

/// Blob (liste Copper + structures, lu depuis la disquette), relogements
/// et repères.
pub(crate) struct Layout {
    blob: Vec<u8>,
    relocs: Vec<(u16, u16)>,
    marks: Vec<(u16, u16)>,
    chip: u32,
}

/// Liste Copper (`FMODE`, `BPLCON4`, couleurs 24 bits par banque) et
/// structures des 8 canaux (`None` : structure nulle), alignées sur 8 octets.
pub(crate) fn build(
    channels: &[Option<Vec<u8>>; 8],
    colours: &BTreeMap<u16, u32>,
    fmode: u16,
    bplcon4: u16,
    width: u32,
) -> Layout {
    let mut blob = Vec::new();
    for (reg, val) in [
        (0x100, 0x1200),
        (0x102, 0),
        (0x104, 0x24),
        (0x108, 0),
        (0x10A, 0),
        (0x8E, 0x2C81),
        (0x90, 0x2CC1),
        (0x92, 0x38),
        (0x94, 0xD0),
        (0x1FC, fmode),
        (0x10C, bplcon4),
    ] {
        push_w(&mut blob, reg);
        push_w(&mut blob, val);
    }
    let mut slots = Vec::new();
    for reg in std::iter::once(0xE0u16).chain((0..8).map(|k| 0x120 + 4 * k)) {
        slots.push(blob.len() as u16 + 2);
        for r in [reg, reg + 2] {
            push_w(&mut blob, r);
            push_w(&mut blob, 0);
        }
    }
    // Couleurs 24 bits : par banque, bits forts (LOCT = 0) puis faibles (LOCT = 1).
    let banks: std::collections::BTreeSet<u16> = colours.keys().map(|r| r / 32).collect();
    for bank in banks {
        for (loct, part) in [(0u16, 4u32), (0x0200, 0)] {
            push_w(&mut blob, 0x106);
            push_w(&mut blob, bank << 13 | 0x0C00 | loct);
            for (&reg, &c) in colours.iter().filter(|(r, _)| **r / 32 == bank) {
                let nib = |v: u32| ((v >> part) & 15) as u16;
                push_w(&mut blob, 0x180 + 2 * (reg % 32));
                push_w(&mut blob, nib(c >> 16) << 8 | nib(c >> 8) << 4 | nib(c));
            }
        }
    }
    push_w(&mut blob, 0x106);
    push_w(&mut blob, 0x0C00);
    push_w(&mut blob, 0xFFFF);
    push_w(&mut blob, 0xFFFE);
    let unit = (width / 8) as usize;
    let mut targets = Vec::new();
    for ch in channels {
        targets.push(ch.as_ref().map(|s| {
            align(&mut blob, 8);
            let at = blob.len() as u16;
            blob.extend(s);
            at
        }));
    }
    align(&mut blob, 8);
    let null = blob.len() as u16;
    blob.extend(vec![0u8; 4 * unit.max(2)]);
    align(&mut blob, 512);
    let bpl = blob.len() as u16;
    let mut relocs = vec![(slots[0], bpl)];
    for (k, t) in targets.iter().enumerate() {
        relocs.push((slots[k + 1], t.unwrap_or(null)));
    }
    let marks = MARKS
        .iter()
        .map(|&(x, y)| (bpl + (y * 40 + x / 8) as u16, 0x80 >> (x % 8)))
        .collect();
    let chip = (bpl as u32 + 10240 + 1023) & !1023;
    Layout {
        blob,
        relocs,
        marks,
        chip,
    }
}

/// Source vasm du bloc d'amorçage qui charge et reloge `l`.
pub(crate) fn boot_source(l: &Layout) -> String {
    let words = |v: &[u16]| {
        v.chunks(8)
            .map(|c| {
                let items: Vec<String> = c.iter().map(|w| format!("${w:04X}")).collect();
                format!("        dc.w {}\n", items.join(","))
            })
            .collect::<String>()
    };
    let flat = |v: &[(u16, u16)]| v.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<u16>>();
    let mut s = String::new();
    let _ = write!(
        s,
        r#"; Bloc d'amorçage AGA (sprite-verify) : charge la suite de la disquette.
        dc.b "DOS",0
        dc.l 0
        dc.l 880
start:  move.l  a1,a3           ; IOStdReq du trackdisk
        move.l  4.w,a6
        move.l  #{chip},d0
        move.l  #$10002,d1      ; MEMF_CHIP | MEMF_CLEAR
        jsr     -198(a6)        ; AllocMem
        tst.l   d0
        beq     fail
        move.l  d0,a2
        move.l  a3,a1
        move.w  #2,28(a1)       ; io_Command = CMD_READ
        move.l  #{len},36(a1)   ; io_Length
        move.l  a2,40(a1)       ; io_Data
        move.l  #1024,44(a1)    ; io_Offset
        jsr     -456(a6)        ; DoIO
        tst.b   d0
        bne     fail
        move.l  a3,a1
        move.w  #9,28(a1)       ; TD_MOTOR : arrêt
        clr.l   36(a1)
        jsr     -456(a6)
        lea     $dff000,a5
        move.w  #$7fff,$9a(a5)
        move.w  #$7fff,$9c(a5)
        move.w  #$7fff,$96(a5)
        lea     relocs(pc),a0
        move.w  #{nrel}-1,d7
.rl:    move.w  (a0)+,d0
        moveq   #0,d1
        move.w  (a0)+,d1
        add.l   a2,d1
        swap    d1
        move.w  d1,0(a2,d0.w)
        swap    d1
        move.w  d1,4(a2,d0.w)
        dbf     d7,.rl
        lea     marks(pc),a0
        move.w  #{nmark}-1,d7
.mk:    move.w  (a0)+,d0
        move.w  (a0)+,d1
        or.b    d1,0(a2,d0.w)
        dbf     d7,.mk
        move.l  a2,$80(a5)      ; COP1LC
        move.w  d0,$88(a5)      ; COPJMP1
        move.w  #$83a0,$96(a5)  ; DMAEN | BPLEN | COPEN | SPREN
loop:   bra.s   loop
fail:   move.w  #$0f00,$dff180
        bra.s   fail
        even
relocs:
"#,
        chip = l.chip,
        len = l.blob.len(),
        nrel = l.relocs.len(),
        nmark = l.marks.len()
    );
    s.push_str(&words(&flat(&l.relocs)));
    s.push_str("marks:\n");
    s.push_str(&words(&flat(&l.marks)));
    s
}

/// Assemble le bloc d'amorçage de `l`, écrit la disquette, lance FS-UAE
/// (A1200) dans l'affichage isolé et renvoie la capture de sa fenêtre.
pub(crate) fn emulate(
    dir: &Path,
    tag: &str,
    fsuae: &str,
    kick: &Path,
    vasm: &str,
    l: &Layout,
) -> Result<sprite_render::Image, String> {
    let src = format!("{tag}.s");
    std::fs::write(dir.join(&src), boot_source(l)).map_err(|e| e.to_string())?;
    let bin = format!("{tag}.bin");
    let out = std::process::Command::new(vasm)
        .args(["-quiet", "-Fbin", "-o", &bin, &src])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("vasm : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let code = std::fs::read(dir.join(&bin)).map_err(|e| e.to_string())?;
    if code.len() > 1024 {
        return Err(format!("bloc d'amorçage de {} octets (> 1024)", code.len()));
    }
    let mut block = [0u8; 1024];
    block[..code.len()].copy_from_slice(&code);
    bootblock_checksum(&mut block);
    let mut adf = block.to_vec();
    adf.extend(&l.blob);
    if adf.len() > 901_120 {
        return Err(format!("disquette de {} octets (> 880 Kio)", adf.len()));
    }
    adf.resize(901_120, 0);
    let adf_path =
        std::path::absolute(dir.join(format!("{tag}.adf"))).map_err(|e| e.to_string())?;
    std::fs::write(&adf_path, adf).map_err(|e| e.to_string())?;

    // FS-UAE A1200 dans l'affichage isolé.
    let base = std::path::absolute(dir.join(format!("fsuae-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    close_windows("fs-uae");
    let mut child = on_display(fsuae)?
        .arg(format!("--base_dir={}", base.display()))
        .arg("--amiga_model=A1200")
        .arg(format!("--kickstart_file={}", kick.display()))
        .arg(format!("--floppy_drive_0={}", adf_path.display()))
        .args([
            "--floppy_drive_speed=0",
            "--floppy_drive_volume=0",
            "--fullscreen=0",
            "--initial_input_grab=0",
            "--automatic_input_grab=0",
            "--zoom=640x512+border",
            "--window_width=960",
            "--window_height=768",
            "--texture_filter=nearest",
            "--keep_aspect=1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(22));
    let cap = dir.join(format!("capture-{tag}.png"));
    let captured = capture_window("fs-uae", &cap);
    close_windows("fs-uae");
    // L'émulateur est peut-être déjà fermé par `close_windows` : l'échec de
    // `kill` est sans conséquence.
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Premier écart d'une comparaison : (x, y, couleur attendue, capturée).
pub(crate) type Mismatch = (u32, u32, Rgba8, Rgba8);

/// Compare la capture `img` à l'écran attendu (320×256 couleurs 24 bits) :
/// échelle et origine déduites des repères [`MARKS`], tolérance de ± 3 par
/// composante ; renvoie le nombre de pixels différents et le premier écart.
pub(crate) fn compare(
    img: &sprite_render::Image,
    screen: &[u32],
    tag: &str,
) -> Result<(usize, Option<Mismatch>), String> {
    let marker = rgb(MARKER);
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| c.distance2(marker) < 40) {
                minx = minx.min(x);
                miny = miny.min(y);
                maxx = maxx.max(x);
                maxy = maxy.max(y);
            }
        }
    }
    if minx == u32::MAX {
        return Err(format!("{tag} : repères introuvables dans la capture"));
    }
    let (m0, m1) = (MARKS[0], MARKS[1]);
    let sx = f64::from(maxx + 1 - minx) / f64::from(m1.0 + 1 - m0.0);
    let sy = f64::from(maxy + 1 - miny) / f64::from(m1.1 + 1 - m0.1);
    let ox = f64::from(minx) - f64::from(m0.0) * sx;
    let oy = f64::from(miny) - f64::from(m0.1) * sy;
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256u32 {
        for x in 0..320u32 {
            let px = (ox + (f64::from(x) + 0.5) * sx) as u32;
            let py = (oy + (f64::from(y) + 0.5) * sy) as u32;
            let got = img.get(px, py).unwrap_or(Rgba8::BLACK);
            let w = rgb(screen[(y * 320 + x) as usize]);
            if w.r.abs_diff(got.r) > 3 || w.g.abs_diff(got.g) > 3 || w.b.abs_diff(got.b) > 3 {
                mismatches += 1;
                first.get_or_insert((x, y, w, got));
            }
        }
    }
    Ok((mismatches, first))
}

/// Registre de couleur du pixel `v` d'un sprite du canal `channel`.
pub(crate) fn register(channel: usize, v: u32, attached: bool, bplcon4: u16) -> u16 {
    let esprm = (bplcon4 >> 4 & 15) as u32;
    let osprm = (bplcon4 & 15) as u32;
    let r = if attached {
        osprm * 16 + v
    } else {
        let bank = if channel.is_multiple_of(2) {
            esprm
        } else {
            osprm
        };
        bank * 16 + (channel as u32 / 2) * 4 + v
    };
    r as u16
}

fn run_case(
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    vasm: &str,
    mode_id: &str,
    bplcon4: u16,
) -> Result<(bool, Vec<String>), String> {
    let (width, attached) = layout(mode_id).ok_or("mode AGA inconnu")?;
    let project = test_project(mode_id)?;
    let files = run_export(&project, "amiga-aga-sprite", &ExportScope::Project)
        .map_err(|e| e.to_string())?;
    let spr = &files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?
        .bytes;
    let unit = (width / 8) as usize;
    let len = (HEIGHT as usize + 2) * 2 * unit;
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let want: Vec<u32> = frame.pixels.data().to_vec();
    let decoded: Vec<u32> = if attached {
        let (_, lo) = decode_sprite_aga(&spr[..len], width).map_err(|e| e.to_string())?;
        let (_, hi) = decode_sprite_aga(&spr[len..2 * len], width).map_err(|e| e.to_string())?;
        lo.iter().zip(&hi).map(|(l, h)| l | h << 2).collect()
    } else {
        decode_sprite_aga(&spr[..len], width)
            .map_err(|e| e.to_string())?
            .1
    };
    let drawing = decoded.iter().zip(&want).filter(|(a, b)| a != b).count();

    let moved = |s: &[u8], (x, y): (u32, u32)| {
        let mut v = s.to_vec();
        let (pos, ctl) = aga_control_words(4 * (0x80 + x as u16), 0x2C + y as u16, HEIGHT as u16);
        let att = v[unit + 1] & 0x80;
        v[0..2].copy_from_slice(&pos.to_be_bytes());
        v[unit..unit + 2].copy_from_slice(&(ctl | u16::from(att)).to_be_bytes());
        v
    };
    let mut channels: [Option<Vec<u8>>; 8] = Default::default();
    let places = [(0u32, 0u32), MOVED[0], MOVED[1]];
    for (k, &pl) in places.iter().enumerate() {
        if attached {
            let (even, odd) = (&spr[..len], &spr[len..2 * len]);
            channels[2 * k] = Some(if k == 0 {
                even.to_vec()
            } else {
                moved(even, pl)
            });
            channels[2 * k + 1] = Some(if k == 0 { odd.to_vec() } else { moved(odd, pl) });
        } else {
            channels[2 * k] = Some(if k == 0 {
                spr[..len].to_vec()
            } else {
                moved(&spr[..len], pl)
            });
        }
    }
    // Couleurs : fond, repères, puis registres des sprites selon BPLCON4.
    let pal: Vec<u32> = project.palettes[0].entries.iter().map(|c| c.0).collect();
    let mut colours = BTreeMap::new();
    colours.insert(0u16, BACKGROUND);
    colours.insert(1u16, MARKER);
    for (k, _) in places.iter().enumerate() {
        for (v, &c) in pal.iter().enumerate().skip(1) {
            colours.insert(register(2 * k, v as u32, attached, bplcon4), c);
        }
    }
    let l = build(
        &channels,
        &colours,
        fmode_sprite_bits(width),
        bplcon4,
        width,
    );
    let tag = format!("aga-{}", mode_id.trim_start_matches("hw-sprite-"));
    let img = emulate(dir, &tag, fsuae, kick, vasm, &l)?;
    // Écran attendu (24 bits).
    let mut screen = vec![BACKGROUND; 320 * 256];
    for &(x, y) in &MARKS {
        screen[(y * 320 + x) as usize] = MARKER;
    }
    for (k, &(x0, y0)) in places.iter().enumerate().rev() {
        for (i, &v) in want.iter().enumerate() {
            if v != 0 {
                let (x, y) = (x0 + i as u32 % width, y0 + i as u32 / width);
                if x < 320 && y < 256 {
                    screen[(y * 320 + x) as usize] =
                        colours[&register(2 * k, v, attached, bplcon4)];
                }
            }
        }
    }
    let (mismatches, first) = compare(&img, &screen, &tag)?;
    let mut details = vec![
        format!(
            "{mode_id} : FMODE ${:04X}, BPLCON4 ${bplcon4:04X}, sprite {width}×{HEIGHT} en (0, 0) [tel qu'exporté], {:?}, {:?}",
            fmode_sprite_bits(width),
            MOVED[0],
            MOVED[1]
        ),
        format!("  contrôle dessin ↔ décodage des données exportées : {drawing} écart(s)"),
        format!(
            "  écran FS-UAE ↔ attendu (320×256, couleurs 24 bits) : {mismatches} pixel(s) différent(s)"
        ),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0, details))
}

/// Exécute la vérification Amiga AGA.
pub fn run() -> Result<Outcome, String> {
    let fsuae = find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE)")?;
    let kick = find_kickstart_aga()
        .ok_or("Kickstart 3.x (40.x, 512 Kio) introuvable (variable AMIGA_KICKSTART_AGA)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    let dir = work_dir("aga")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {fsuae} (A1200, {})", kick.display())];
    for (mode, bplcon4) in CASES {
        let (good, d) = run_case(&dir, &fsuae, &kick, &vasm, mode, bplcon4)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "aga",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers() {
        // BPLCON4 par défaut : canal 0 → 17–19, canal 2 → 21–23 ; attaché → 17–31.
        assert_eq!(register(0, 1, false, 0x0011), 17);
        assert_eq!(register(2, 3, false, 0x0011), 23);
        assert_eq!(register(4, 2, false, 0x0033), 48 + 8 + 2);
        assert_eq!(register(2, 15, true, 0x0022), 47);
    }

    #[test]
    fn test_projects_are_compliant() {
        for (m, _) in CASES {
            let p = test_project(m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
