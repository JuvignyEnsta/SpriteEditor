//! Vérification Amiga OCS : `amiga-sprite` (sprites simples et attachés)
//! dans l'émulateur **FS-UAE** (Amiga 500, Kickstart 1.3).
//!
//! Un **bloc d'amorçage** de disquette (1 024 octets, 68000, assemblé par
//! vasm `vasmm68k_mot`) est généré pour chaque mode : il alloue 16 Kio de
//! mémoire Chip (`AllocMem`, `MEMF_CHIP | MEMF_CLEAR`), coupe interruptions
//! et DMA, recopie la liste Copper et les structures de sprites, reloge les
//! pointeurs (`BPL1PT`, `SPRxPT`), allume deux pixels repères dans un
//! bitplan (pour mesurer l'échelle de la fenêtre) et active le DMA Copper,
//! bitplan et sprites. Écran standard : `DIWSTRT = $2C81`,
//! `DIWSTOP = $2CC1`, `DDFSTRT = $38`, `DDFSTOP = $D0`, 1 bitplan,
//! `BPLCON2 = $24` (sprites devant le décor).
//!
//! Placements :
//! - la structure exportée **telle quelle** (position par défaut
//!   `HSTART = $80`, `VSTART = $2C` = coin supérieur gauche de l'écran) ;
//! - la même structure avec des mots de contrôle réécrits par
//!   [`control_words`] en (37, 21) (HSTART impair : bit H0 de `SPRxCTL`) et
//!   en (250, 200) (HSTART ≥ 256 et VSTOP ≥ 256 : bits 8).
//!
//! La fenêtre de FS-UAE est capturée (X11) ; l'échelle et l'origine sont
//! déduites des repères, puis les 320×256 pixels sont comparés au modèle.
//! FS-UAE est lancé avec un `base_dir` jetable et fermé par `xkill`.

use crate::capture::{capture_window, close_windows};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::amiga::{control_words, decode_attached, decode_sprite};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

/// Couleur de fond (COLOR00) et des repères du bitplan (COLOR01), absentes
/// des palettes de test.
pub(crate) const BACKGROUND: u16 = 0x124;
pub(crate) const MARKER: u16 = 0x963;
/// Repères du bitplan (pixels de l'écran 320×256).
pub(crate) const MARKS: [(u32, u32); 2] = [(0, 40), (319, 255)];
/// Placements réécrits (x, y) ; le placement par défaut est (0, 0).
const MOVED: [(u32, u32); 2] = [(37, 21), (250, 200)];
/// Taille de l'allocation Chip.
const CHIP_SIZE: u32 = 16384;

/// Recherche FS-UAE : variable `FSUAE`, puis `fs-uae`, puis
/// `fsuae.fs-uae` (paquet snap).
pub(crate) fn find_fsuae() -> Option<String> {
    if let Ok(p) = std::env::var("FSUAE") {
        return Some(p);
    }
    ["fs-uae", "fsuae.fs-uae"]
        .into_iter()
        .find(|c| crate::has(c))
        .map(str::to_owned)
}

/// Kickstart 1.3 : variable `AMIGA_KICKSTART`, sinon
/// `~/Emulations/Amiga/Bios/kick13.rom`.
pub(crate) fn find_kickstart() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AMIGA_KICKSTART") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var("HOME").ok()?;
    let p = Path::new(&home).join("Emulations/Amiga/Bios/kick13.rom");
    p.exists().then_some(p)
}

/// vasm (syntaxe Motorola) : variable `VASM`, `PATH`, puis
/// `~/Logiciels/vbcc/bin/vasmm68k_mot`.
pub(crate) fn find_vasm() -> Option<String> {
    if let Ok(p) = std::env::var("VASM") {
        return Some(p);
    }
    if crate::has("vasmm68k_mot") {
        return Some("vasmm68k_mot".into());
    }
    let home = std::env::var("HOME").ok()?;
    let p = Path::new(&home).join("Logiciels/vbcc/bin/vasmm68k_mot");
    p.exists().then(|| p.display().to_string())
}

/// Projet de test : un sprite 16×16 utilisant toutes les couleurs.
fn test_project(mode_id: &str) -> Result<Project, String> {
    let (_, mode) = find_mode("amiga-ocs", mode_id).ok_or("profil absent")?;
    let mut p = Project::new(
        "verif-amiga",
        "amiga-ocs",
        mode_id,
        default_palette(mode),
        Size::new(16, 16),
        0,
    )
    .map_err(|e| e.to_string())?;
    let n = p.palettes[0].entries.len() as u32;
    if n == 4 {
        // Entrée 2 noire par défaut : couleur distinctive pour le test.
        p.palettes[0].entries[2] = HwColor(0x2A6);
    }
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in Size::new(16, 16).rect().points() {
        let v = 1 + ((pt.x + pt.y * 3) as u32) % (n - 1);
        f.paint(pt, Ink::Color(v), Transparency::Index(0));
        if (pt.x * 2 + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Color(0), Transparency::Index(0));
        }
    }
    Ok(p)
}

pub(crate) fn rgb12(c: u16) -> Rgba8 {
    let k = |v: u16| ((v & 15) * 17) as u8;
    Rgba8::new(k(c >> 8), k(c >> 4), k(c), 255)
}

/// Écrit un mot de 16 bits dans un vecteur d'octets gros-boutiste.
fn push_w(v: &mut Vec<u8>, w: u16) {
    v.extend(w.to_be_bytes());
}

/// Source vasm du bloc d'amorçage.
///
/// `channels[k]` = structure de sprite du canal `k` (ou `None`) ;
/// `colors` = COLOR00–COLOR31.
pub(crate) fn boot_source(channels: &[Option<Vec<u8>>; 8], colors: &[u16; 32]) -> String {
    let mut blob = Vec::new();
    let mut relocs: Vec<(u16, u16)> = Vec::new();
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
    ] {
        push_w(&mut blob, reg);
        push_w(&mut blob, val);
    }
    // Emplacements de pointeurs (relogés à l'exécution) : BPL1PT puis SPR0-7PT.
    let mut slots = Vec::new();
    for reg in std::iter::once(0xE0u16).chain((0..8).map(|k| 0x120 + 4 * k)) {
        slots.push(blob.len() as u16 + 2);
        for r in [reg, reg + 2] {
            push_w(&mut blob, r);
            push_w(&mut blob, 0);
        }
    }
    for (i, &c) in colors.iter().enumerate() {
        push_w(&mut blob, 0x180 + 2 * i as u16);
        push_w(&mut blob, c);
    }
    push_w(&mut blob, 0xFFFF);
    push_w(&mut blob, 0xFFFE);
    let mut targets = Vec::new();
    for ch in channels {
        targets.push(ch.as_ref().map(|s| {
            let at = blob.len() as u16;
            blob.extend(s);
            at
        }));
    }
    let null = blob.len() as u16;
    blob.extend([0u8; 4]);
    let bpl = (blob.len() as u16 + 7) & !7;
    relocs.push((slots[0], bpl));
    for (k, t) in targets.iter().enumerate() {
        relocs.push((slots[k + 1], t.unwrap_or(null)));
    }
    let marks: Vec<(u16, u16)> = MARKS
        .iter()
        .map(|&(x, y)| (bpl + (y * 40 + x / 8) as u16, 0x80 >> (x % 8)))
        .collect();
    let words = |v: &[u16]| {
        v.chunks(8)
            .map(|c| {
                let items: Vec<String> = c.iter().map(|w| format!("${w:04X}")).collect();
                format!("        dc.w {}\n", items.join(","))
            })
            .collect::<String>()
    };
    let blob_words: Vec<u16> = blob
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let flat = |v: &[(u16, u16)]| v.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<u16>>();
    let mut s = String::new();
    let _ = write!(
        s,
        r#"; Bloc d'amorçage de vérification (sprite-verify), vasmm68k_mot -Fbin.
        dc.b "DOS",0
        dc.l 0                  ; somme de contrôle (calculée ensuite)
        dc.l 880
start:  move.l  4.w,a6          ; ExecBase
        move.l  #{CHIP_SIZE},d0
        move.l  #$10002,d1      ; MEMF_CHIP | MEMF_CLEAR
        jsr     -198(a6)        ; AllocMem
        tst.l   d0
        beq.s   fail
        move.l  d0,a2
        lea     $dff000,a5
        move.w  #$7fff,$9a(a5)  ; INTENA : tout coupé
        move.w  #$7fff,$9c(a5)  ; INTREQ
        move.w  #$7fff,$96(a5)  ; DMACON : tout coupé
        lea     blob(pc),a0
        move.l  a2,a1
        move.w  #{}-1,d7
.cp:    move.w  (a0)+,(a1)+
        dbf     d7,.cp
        lea     relocs(pc),a0   ; (emplacement, cible) : pointeurs absolus
        move.w  #{}-1,d7
.rl:    move.w  (a0)+,d0
        moveq   #0,d1
        move.w  (a0)+,d1
        add.l   a2,d1
        swap    d1
        move.w  d1,0(a2,d0.w)
        swap    d1
        move.w  d1,4(a2,d0.w)
        dbf     d7,.rl
        lea     marks(pc),a0    ; pixels repères du bitplan
        move.w  #{}-1,d7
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
blob:
"#,
        blob_words.len(),
        relocs.len(),
        marks.len()
    );
    s.push_str(&words(&blob_words));
    s.push_str("relocs:\n");
    s.push_str(&words(&flat(&relocs)));
    s.push_str("marks:\n");
    s.push_str(&words(&flat(&marks)));
    s
}

/// Somme de contrôle d'un bloc d'amorçage (addition 32 bits avec report
/// de retenue, puis complément), placée à l'octet 4.
pub(crate) fn bootblock_checksum(block: &mut [u8; 1024]) {
    block[4..8].fill(0);
    let mut sum: u32 = 0;
    for c in block.chunks_exact(4) {
        let (s, carry) = sum.overflowing_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
        sum = s + carry as u32;
    }
    block[4..8].copy_from_slice(&(!sum).to_be_bytes());
}

/// Écran attendu (couleurs 12 bits) et ensemble des couleurs utilisées.
fn expected_screen(pixels: &[u32], colors: &[u16; 32], attached: bool) -> Vec<u16> {
    let mut screen = vec![BACKGROUND; 320 * 256];
    for &(x, y) in &MARKS {
        screen[(y * 320 + x) as usize] = MARKER;
    }
    // Du moins prioritaire au plus prioritaire : (250, 200), (37, 21), (0, 0).
    let places = [MOVED[1], MOVED[0], (0, 0)];
    for (k, &(x0, y0)) in places.iter().enumerate() {
        // Registres de couleur de la paire utilisée (simple : paire 3 - k).
        let base = if attached { 16 } else { 16 + 4 * (2 - k) };
        for (i, &v) in pixels.iter().enumerate() {
            if v != 0 {
                let (x, y) = (x0 + i as u32 % 16, y0 + i as u32 / 16);
                if x < 320 && y < 256 {
                    screen[(y * 320 + x) as usize] = colors[base + v as usize];
                }
            }
        }
    }
    screen
}

fn run_mode(
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    vasm: &str,
    mode_id: &str,
) -> Result<(bool, Vec<String>), String> {
    let attached = mode_id == "hw-sprite-attached";
    let tag = if attached { "attache" } else { "simple" };
    let project = test_project(mode_id)?;
    let files =
        run_export(&project, "amiga-sprite", &ExportScope::Project).map_err(|e| e.to_string())?;
    let spr = &files
        .iter()
        .find(|f| f.name.ends_with(".spr"))
        .ok_or("pas de .spr")?
        .bytes;
    let len = 4 + 16 * 4 + 4;
    let frame = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let want: Vec<u32> = frame.pixels.data().to_vec();

    // Contrôle « dessin = données » par le décodeur inverse.
    let decoded = if attached {
        decode_attached(&spr[..len], &spr[len..2 * len]).map_err(|e| e.to_string())?
    } else {
        decode_sprite(&spr[..len]).map_err(|e| e.to_string())?.1
    };
    let drawing = decoded.iter().zip(&want).filter(|(a, b)| a != b).count();

    // Couleurs : COLOR00 fond, COLOR01 repères, sprites selon le mode.
    let mut colors = [0u16; 32];
    colors[0] = BACKGROUND;
    colors[1] = MARKER;
    let pal: Vec<u16> = project.palettes[0]
        .entries
        .iter()
        .map(|c| c.0 as u16)
        .collect();
    if attached {
        colors[17..32].copy_from_slice(&pal[1..16]);
    } else {
        for pair in 0..4 {
            colors[17 + 4 * pair..20 + 4 * pair].copy_from_slice(&pal[1..4]);
        }
    }
    if pal.contains(&MARKER) || pal.contains(&BACKGROUND) {
        return Err("couleur de test présente dans la palette".into());
    }
    let moved = |s: &[u8], (x, y): (u32, u32)| {
        let mut v = s.to_vec();
        let (pos, ctl) = control_words(0x80 + x as u16, 0x2C + y as u16, 16);
        v[0..2].copy_from_slice(&pos.to_be_bytes());
        let attach = u16::from(v[3]) & 0x80;
        v[2..4].copy_from_slice(&((ctl & 0xFF7F) | attach).to_be_bytes());
        v
    };
    let mut channels: [Option<Vec<u8>>; 8] = Default::default();
    if attached {
        let (even, odd) = (&spr[..len], &spr[len..2 * len]);
        channels[0] = Some(even.to_vec());
        channels[1] = Some(odd.to_vec());
        channels[2] = Some(moved(even, MOVED[0]));
        channels[3] = Some(moved(odd, MOVED[0]));
        channels[4] = Some(moved(even, MOVED[1]));
        channels[5] = Some(moved(odd, MOVED[1]));
    } else {
        channels[0] = Some(spr[..len].to_vec());
        channels[2] = Some(moved(&spr[..len], MOVED[0]));
        channels[4] = Some(moved(&spr[..len], MOVED[1]));
    }
    let adf_path = build_adf(dir, tag, vasm, &boot_source(&channels, &colors))?;
    let img = run_fsuae(dir, tag, fsuae, kick, &adf_path)?;
    let screen = expected_screen(&want, &colors, attached);
    let cmp = compare_screen(&img, &screen, &dir.join(format!("capture-fsuae-{tag}.png")))?;
    let (sx, sy, ox, oy) = cmp.scale;
    let (mismatches, first) = (cmp.mismatches, cmp.first);
    let mut details = vec![
        format!(
            "{} : sprite 16×16, positions (0, 0) [structure exportée telle quelle], {:?}, {:?}",
            if attached {
                "sprites attachés (canaux 0+1, 2+3, 4+5)"
            } else {
                "sprite simple (canaux 0, 2, 4)"
            },
            MOVED[0],
            MOVED[1]
        ),
        format!("  contrôle dessin ↔ décodage des données exportées : {drawing} écart(s)"),
        format!("  échelle mesurée : {sx:.3} × {sy:.3}, origine ({ox:.1}, {oy:.1})"),
        format!("  écran FS-UAE ↔ attendu (320×256) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0 && drawing == 0, details))
}

/// Assemble le bloc d'amorçage `source` (vasm, `-Fbin`), le complète à
/// 1 024 octets, calcule sa somme de contrôle et écrit une disquette ADF
/// (`verif-<tag>.adf`, 901 120 octets) dans `dir`.
///
/// # Erreurs
/// Échec de vasm, bloc de plus de 1 024 octets, E/S.
pub(crate) fn build_adf(
    dir: &Path,
    tag: &str,
    vasm: &str,
    source: &str,
) -> Result<PathBuf, String> {
    let src = format!("boot-{tag}.s");
    std::fs::write(dir.join(&src), source).map_err(|e| e.to_string())?;
    let bin = format!("boot-{tag}.bin");
    let out = Command::new(vasm)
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
    adf.resize(901_120, 0);
    let adf_path =
        std::path::absolute(dir.join(format!("verif-{tag}.adf"))).map_err(|e| e.to_string())?;
    std::fs::write(&adf_path, adf).map_err(|e| e.to_string())?;
    Ok(adf_path)
}

/// Démarre FS-UAE (A500, Kickstart `kick`) sur la disquette `adf`, dans
/// l'affichage isolé de `sprite-verify` (Xephyr, [`crate::capture`]), avec
/// un `base_dir` jetable ; capture la fenêtre après 20 s
/// (`capture-fsuae-<tag>.png`), ferme l'émulateur et retourne l'image.
///
/// # Erreurs
/// Lancement, capture ou lecture de l'image impossibles.
pub(crate) fn run_fsuae(
    dir: &Path,
    tag: &str,
    fsuae: &str,
    kick: &Path,
    adf: &Path,
) -> Result<sprite_render::Image, String> {
    let base = std::path::absolute(dir.join(format!("fsuae-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    close_windows("fs-uae");
    let mut child = crate::capture::on_display(fsuae)?
        .arg(format!("--base_dir={}", base.display()))
        .arg("--amiga_model=A500")
        .arg(format!("--kickstart_file={}", kick.display()))
        .arg("--slow_memory=0")
        .arg(format!("--floppy_drive_0={}", adf.display()))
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
    sleep(Duration::from_secs(20));
    let cap = dir.join(format!("capture-fsuae-{tag}.png"));
    let captured = capture_window("fs-uae", &cap);
    close_windows("fs-uae");
    // Le lanceur snap se termine avec la fenêtre ; erreur ignorée s'il est
    // déjà terminé.
    let _ = child.kill();
    let _ = child.wait();
    captured?;
    decode_png(&std::fs::read(&cap).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// Résultat de la comparaison d'une capture FS-UAE à l'écran attendu.
pub(crate) struct ScreenComparison {
    /// Pixels de l'écran 320×256 différents.
    pub mismatches: usize,
    /// Premier écart : (x, y, attendu, capturé).
    pub first: Option<(u32, u32, String, Option<String>)>,
    /// Échelle et origine mesurées : (sx, sy, ox, oy).
    pub scale: (f64, f64, f64, f64),
}

/// Compare la capture `img` à l'écran attendu `screen` (320×256 couleurs
/// 12 bits) : l'origine et l'échelle de la fenêtre sont déduites des deux
/// pixels repères du bitplan ([`MARKS`]), puis chaque pixel de l'écran est
/// lu au centre de son rectangle et ramené à la couleur attendue la plus
/// proche. `cap` ne sert qu'aux messages.
///
/// # Erreurs
/// Repères introuvables.
pub(crate) fn compare_screen(
    img: &sprite_render::Image,
    screen: &[u16],
    cap: &Path,
) -> Result<ScreenComparison, String> {
    let marker = rgb12(MARKER);
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| c.distance2(marker) < 300) {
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
    let (m0, m1) = (MARKS[0], MARKS[1]);
    let sx = f64::from(maxx + 1 - minx) / f64::from(m1.0 + 1 - m0.0);
    let sy = f64::from(maxy + 1 - miny) / f64::from(m1.1 + 1 - m0.1);
    let ox = f64::from(minx) - f64::from(m0.0) * sx;
    let oy = f64::from(miny) - f64::from(m0.1) * sy;
    let mut used: Vec<u16> = screen.to_vec();
    used.sort_unstable();
    used.dedup();
    let (mut mismatches, mut first) = (0, None);
    for y in 0..256u32 {
        for x in 0..320u32 {
            let px = (ox + (f64::from(x) + 0.5) * sx) as u32;
            let py = (oy + (f64::from(y) + 0.5) * sy) as u32;
            let got = img
                .get(px, py)
                .and_then(|c| used.iter().copied().min_by_key(|&k| rgb12(k).distance2(c)));
            let w = screen[(y * 320 + x) as usize];
            if got != Some(w) {
                mismatches += 1;
                first.get_or_insert((x, y, format!("{w:03X}"), got.map(|g| format!("{g:03X}"))));
            }
        }
    }
    Ok(ScreenComparison {
        mismatches,
        first,
        scale: (sx, sy, ox, oy),
    })
}

/// Exécute la vérification Amiga (sprites simples et attachés).
pub fn run() -> Result<Outcome, String> {
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let kick = find_kickstart().ok_or("Kickstart 1.3 introuvable (variable AMIGA_KICKSTART)")?;
    let vasm = find_vasm().ok_or("vasmm68k_mot introuvable (variable VASM)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = work_dir("amiga")?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : {fsuae} (A500, {})", kick.display())];
    for mode in ["hw-sprite", "hw-sprite-attached"] {
        let (good, d) = run_mode(&dir, &fsuae, &kick, &vasm, mode)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "amiga",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_makes_block_valid() {
        let mut b = [0u8; 1024];
        b[..4].copy_from_slice(b"DOS\0");
        b[8..12].copy_from_slice(&880u32.to_be_bytes());
        b[12] = 0x4E;
        bootblock_checksum(&mut b);
        let mut sum: u32 = 0;
        for c in b.chunks_exact(4) {
            let (s, carry) = sum.overflowing_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
            sum = s + carry as u32;
        }
        assert_eq!(sum, 0xFFFF_FFFF);
    }

    #[test]
    fn test_projects_are_compliant() {
        for m in ["hw-sprite", "hw-sprite-attached"] {
            let p = test_project(m).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{m}"
            );
        }
    }
}
