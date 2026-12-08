//! Vérification GW-BASIC : programmes `pc-gwbasic` exécutés par
//! **GW-BASIC 3.23** dans **DOSBox** (`machine=cga` ou `machine=ega`).
//!
//! `GWBASIC.EXE` est lu **en place** dans l'image de la disquette d'origine
//! (FAT12, variable `GWBASIC_DISK`, sinon
//! `~/Emulations/PC/Microsoft GW-Basic 3.23 (5.25)/disk1.img`), copié dans
//! le dossier temporaire de la vérification (`target/verify/gwbasic/…/c`)
//! le temps d'un lancement, puis effacé ; il n'entre jamais dans le dépôt.
//!
//! Chaque cas exporte un projet de test (`exemple=non`), ajoute au
//! programme des lignes qui dessinent un fond varié (bandes de `LINE …,BF`
//! dans les modes graphiques, attributs par `POKE` en 160×100) puis
//! enchaînent des appels aux sous-programmes *afficher* et *restaurer*
//! (sprite permanent avec `T=255`, affichages sauvés puis restaurés dans
//! deux tampons, positions au pixel non alignées), lance
//! `GWBASIC PROG.BAS` dans DOSBox (même configuration que les cibles `cga`
//! et `ega`), capture la fenêtre et la compare pixel par pixel à un modèle
//! calculé depuis les pixels du projet (indépendant de l'encodeur) :
//!
//! - **160×100** : deux sprites (13×10 sur 3 frames, 6×4 sur 2), deux
//!   tampons ; fenêtre de 640×400, chaque pixel en 4×4 points ;
//! - **320×200** : les six jeux de couleurs (palettes 0 et 1, mode 5 par
//!   `SCREEN 1,1`, avec et sans intensité par `OUT &H3D9`), DATA en
//!   hexadécimal et en décimal, 30 frames (choix de l'image sur deux lignes
//!   `ON … GOSUB`) ;
//! - **0Dh** (`SCREEN 7`, palette du BIOS) et **10h** (`SCREEN 9`, palette
//!   quelconque par `PALETTE`) : deux sprites, deux tampons ;
//! - **exemple** : le programme tel que l'utilisateur le reçoit (exemple
//!   compris), en 320×200 et en 160×100 ; la capture doit contenir une
//!   frame du premier sprite à la hauteur de l'exemple, sur fond uni,
//!   à une position quelconque du trajet (trois essais).
//!
//! La variable `GWBASIC_PROBE=<programme.bas>` lance un programme
//! quelconque à la place des cas (essais ; `GWBASIC_MACHINE`, `cga` par
//! défaut, et `GWBASIC_WAIT`, en secondes), capture dans `sonde.png`.

use crate::cga::{compare, dosbox_version, launch_dosbox};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Point, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::cga::{PALETTES, PHYSICAL};
use sprite_hardware::profiles::ega::PHYSICAL64;
use std::path::{Path, PathBuf};

/// Image de la disquette de GW-BASIC 3.23 : variable `GWBASIC_DISK`, sinon
/// `~/Emulations/PC/Microsoft GW-Basic 3.23 (5.25)/disk1.img`.
fn disk_image() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("GWBASIC_DISK") {
        return Ok(PathBuf::from(p));
    }
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    Ok(Path::new(&home).join("Emulations/PC/Microsoft GW-Basic 3.23 (5.25)/disk1.img"))
}

/// `GWBASIC.EXE`, lu en place dans l'image FAT12 de la disquette.
fn interpreter() -> Result<Vec<u8>, String> {
    let disk = disk_image()?;
    let img = std::fs::read(&disk).map_err(|e| format!("{} : {e}", disk.display()))?;
    sprite_formats::native::fat12::read_files(&img)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("GWBASIC.EXE"))
        .map(|(_, b)| b)
        .ok_or_else(|| format!("GWBASIC.EXE absent de {}", disk.display()))
}

/// Lance `GWBASIC PROG.BAS` (texte `bas`) dans DOSBox (`machine`), capture
/// la fenêtre après `wait` secondes dans `cap`. La copie de `GWBASIC.EXE`
/// (dossier temporaire `c`) est effacée après usage, même en cas d'échec.
fn run_gwbasic(dir: &Path, bas: &[u8], machine: &str, cap: &Path, wait: u64) -> Result<(), String> {
    let c = dir.join("c");
    std::fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    std::fs::write(c.join("PROG.BAS"), bas).map_err(|e| e.to_string())?;
    let exe = c.join("GWBASIC.EXE");
    std::fs::write(&exe, interpreter()?).map_err(|e| e.to_string())?;
    let result = launch_dosbox(dir, &c, machine, "GWBASIC PROG.BAS", cap, wait);
    std::fs::remove_file(&exe).map_err(|e| e.to_string())?;
    result
}

/// Appel ajouté au programme.
#[derive(Debug, Clone, Copy)]
enum Op {
    /// `T=t:S=s:F=f:X=x:Y=y:GOSUB afficher`.
    Show {
        s: usize,
        f: usize,
        x: u32,
        y: u32,
        t: u32,
    },
    /// `T=t:GOSUB restaurer`.
    Restore { t: u32 },
}

/// Un cas de vérification.
struct Case {
    tag: &'static str,
    machine: &'static str,
    mode: &'static str,
    /// Codes de la palette (CGA 320×200 : fond puis jeu ; 10h : 16 codes ;
    /// vide : palette par défaut du mode).
    codes: Vec<u32>,
    /// Sprites : taille et nombre de frames.
    sprites: Vec<(Size, usize)>,
    options: Vec<&'static str>,
    ops: Vec<Op>,
    /// Programme livré, exemple compris (pas d'appels ajoutés).
    example: bool,
    /// Nombre de frames du premier sprite porté au plus grand que l'export
    /// accepte (limite de mémoire de GW-BASIC) ; les appels emploient la
    /// première, la dernière et celle du milieu.
    fill_memory: bool,
}

impl Case {
    fn dosbox(&self) -> &'static str {
        if self.machine == "pc-ega" {
            "ega"
        } else {
            "cga"
        }
    }
    fn text(&self) -> bool {
        self.mode == "sw-160x100"
    }
    fn screen(&self) -> (u32, u32) {
        match self.mode {
            "sw-160x100" => (160, 100),
            "sw-mode10h" => (640, 350),
            _ => (320, 200),
        }
    }
    fn colors(&self) -> u32 {
        if self.mode == "sw-320x200" { 4 } else { 16 }
    }
}

/// Index du pixel (`x`, `y`) de la frame `f` du sprite `s` (`None` :
/// transparent), sur `n` couleurs.
fn value(s: usize, f: usize, x: u32, y: u32, n: u32) -> Option<u32> {
    let (s, f) = (s as u32, f as u32);
    if (x * 2 + y * 3 + f + s).is_multiple_of(7) {
        None
    } else {
        Some((x * 5 + y * 3 + x / 7 + 3 * f + 5 * s) % n)
    }
}

/// Projet de test du cas.
fn project(case: &Case) -> Result<Project, String> {
    let (_, mode) = sprite_hardware::find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let pal = if case.codes.is_empty() {
        sprite_hardware::model::default_palette(mode)
    } else {
        Palette::new("p", case.codes.iter().copied().map(HwColor).collect())
    };
    let first = case.sprites.first().ok_or("aucun sprite")?.0;
    let mut p = Project::new("verif-gw", case.machine, case.mode, pal, first, 0)
        .map_err(|e| e.to_string())?;
    for (i, &(size, _)) in case.sprites.iter().enumerate().skip(1) {
        p.sheets[0]
            .sprites
            .push(sprite_core::Sprite::new(format!("s{i}"), size, 0).map_err(|e| e.to_string())?);
    }
    let n = case.colors();
    for (s, &(size, frames)) in case.sprites.iter().enumerate() {
        let anim = &mut p.sheets[0].sprites[s].animations[0];
        for _ in 1..frames {
            anim.duplicate_frame(0).map_err(|e| e.to_string())?;
        }
        for f in 0..frames {
            let frame = p
                .frame_mut(SpriteRef::new(0, s).anim(0).frame(f))
                .map_err(|e| e.to_string())?;
            for pt in size.rect().points() {
                match value(s, f, pt.x as u32, pt.y as u32, n) {
                    Some(v) => frame.paint(pt, Ink::Color(v), Transparency::Mask),
                    None => frame.paint(pt, Ink::Erase, Transparency::Mask),
                };
            }
        }
    }
    Ok(p)
}

/// Numéro de la ligne qui contient `code`.
fn line_of(text: &str, code: &str) -> Option<u32> {
    text.lines()
        .find(|l| l.contains(code))
        .and_then(|l| l.split(' ').next())
        .and_then(|n| n.parse().ok())
}

/// Fond des modes graphiques : bandes verticales de 3 pixels (couleur
/// `(x / 3) mod n`) coupées toutes les 7 lignes par deux lignes de couleur
/// `(5 (y / 7) + 3) mod n`.
fn background(x: u32, y: u32, n: u32) -> u32 {
    if y % 7 < 2 {
        ((y / 7) * 5 + 3) % n
    } else {
        (x / 3) % n
    }
}

/// Instructions BASIC qui tracent [`background`].
fn background_statements(w: u32, h: u32, n: u32) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..w.div_ceil(3) {
        let x = 3 * i;
        out.push(format!(
            "LINE ({x},0)-({},{}),{},BF",
            (x + 2).min(w - 1),
            h - 1,
            i % n
        ));
    }
    for j in 0..h.div_ceil(7) {
        let y = 7 * j;
        out.push(format!(
            "LINE (0,{y})-({},{}),{},BF",
            w - 1,
            (y + 1).min(h - 1),
            (j * 5 + 3) % n
        ));
    }
    out
}

/// Attribut de fond de la cellule `c` de la rangée `r` (160×100), posé par
/// `POKE I,((I\2) MOD 16)*16+((I\160) MOD 16)`.
fn text_background(c: u32, r: u32) -> u8 {
    (((80 * r + c) % 16) * 16 + r % 16) as u8
}

/// Zone sauvée par un tampon : x, y, largeur, hauteur, valeurs.
type Saved = (u32, u32, u32, u32, Vec<u8>);

/// Modèle de l'écran (valeur de pixel : index en mode graphique, code RGBI
/// en 160×100) : fond, puis les appels.
fn model(case: &Case, project: &Project) -> Result<Vec<u8>, String> {
    let (w, h) = case.screen();
    let mut screen: Vec<u8> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if case.text() {
                let a = text_background(x / 2, y);
                if x % 2 == 0 { a >> 4 } else { a & 15 }
            } else {
                background(x, y, case.colors()) as u8
            }
        })
        .collect();
    let mut slots: Vec<Option<Saved>> = vec![None; 16];
    for op in &case.ops {
        match *op {
            Op::Show { s, f, x, y, t } => {
                let sprite = project
                    .sprite(SpriteRef::new(0, s))
                    .map_err(|e| e.to_string())?;
                let frame = &sprite.animations[0].frames[f];
                let size = sprite.size;
                let sw = if case.text() {
                    2 * size.width.div_ceil(2)
                } else {
                    size.width
                };
                if (t as usize) < slots.len() {
                    let mut saved = Vec::new();
                    for yy in y..y + size.height {
                        for xx in x..x + sw {
                            saved.push(screen[(yy * w + xx) as usize]);
                        }
                    }
                    slots[t as usize] = Some((x, y, sw, size.height, saved));
                }
                for pt in size.rect().points() {
                    if frame.is_opaque(pt, Transparency::Mask) {
                        let v = frame.pixels.get(pt).unwrap_or(0);
                        let (xx, yy) = (x + pt.x as u32, y + pt.y as u32);
                        screen[(yy * w + xx) as usize] = v as u8;
                    }
                }
            }
            Op::Restore { t } => {
                if let Some((x, y, sw, sh, saved)) = slots[t as usize].take() {
                    let mut k = 0;
                    for yy in y..y + sh {
                        for xx in x..x + sw {
                            screen[(yy * w + xx) as usize] = saved[k];
                            k += 1;
                        }
                    }
                }
            }
        }
    }
    Ok(screen)
}

/// Couleur affichée d'une valeur de pixel du modèle.
fn color_of(case: &Case, project: &Project, v: u8) -> Rgba8 {
    let code = match case.mode {
        "sw-160x100" | "sw-mode0dh" => u32::from(v),
        _ => project.palettes[0]
            .entries
            .get(usize::from(v))
            .map_or(0, |c| c.0),
    };
    let rgba = if case.mode == "sw-mode10h" {
        PHYSICAL64.to_rgba(HwColor(code))
    } else {
        PHYSICAL.to_rgba(HwColor(code))
    };
    rgba.unwrap_or(Rgba8::BLACK)
}

/// Lignes ajoutées après le programme : fond, appels, boucle d'arrêt.
fn extra_lines(case: &Case, show: u32, restore: Option<u32>) -> Result<Vec<String>, String> {
    let (w, h) = case.screen();
    let mut statements = if case.text() {
        vec![
            "DEF SEG=&HB800:FOR I=1 TO 15999 STEP 2:POKE I,((I\\2) MOD 16)*16+((I\\160) MOD 16):NEXT"
                .to_owned(),
        ]
    } else {
        background_statements(w, h, case.colors())
    };
    for op in &case.ops {
        statements.push(match *op {
            Op::Show { s, f, x, y, t } => format!("T={t}:S={s}:F={f}:X={x}:Y={y}:GOSUB {show}"),
            Op::Restore { t } => format!(
                "T={t}:GOSUB {}",
                restore.ok_or("restaurer : sous-programme absent")?
            ),
        });
    }
    let mut lines = Vec::new();
    let mut line = 60000;
    let mut cur = String::new();
    for st in statements {
        if !cur.is_empty() && cur.len() + st.len() + 1 > 230 {
            lines.push(format!("{line} {cur}"));
            line += 1;
            cur.clear();
        }
        if !cur.is_empty() {
            cur.push(':');
        }
        cur.push_str(&st);
    }
    if !cur.is_empty() {
        lines.push(format!("{line} {cur}"));
        line += 1;
    }
    // Mémoire restante, relevée dans FRE.TXT (dossier C: de DOSBox).
    lines.push(format!(
        "{line} OPEN \"O\",#1,\"FRE.TXT\":PRINT #1,FRE(0):CLOSE #1"
    ));
    line += 1;
    lines.push(format!("{line} GOTO {line}"));
    Ok(lines)
}

/// Pixels d'une capture (`w`×`h` pixels de `scale` points).
fn load_capture(cap: &Path, w: u32, h: u32, scale: u32) -> Result<Vec<Rgba8>, String> {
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
    Ok((0..w * h)
        .map(|i| {
            img.get((i % w) * scale, (i / w) * scale)
                .unwrap_or(Rgba8::BLACK)
        })
        .collect())
}

fn close(a: Rgba8, b: Rgba8) -> bool {
    a.r.abs_diff(b.r) <= 4 && a.g.abs_diff(b.g) <= 4 && a.b.abs_diff(b.b) <= 4
}

/// Copie du cas avec le plus grand nombre de frames du premier sprite que
/// l'export accepte, et les appels correspondants.
fn largest(case: &Case) -> Result<Case, String> {
    let with = |n: usize| {
        let mut sprites = case.sprites.clone();
        sprites[0].1 = n;
        Case {
            tag: case.tag,
            machine: case.machine,
            mode: case.mode,
            codes: case.codes.clone(),
            sprites,
            options: case.options.clone(),
            ops: Vec::new(),
            example: false,
            fill_memory: false,
        }
    };
    let accepted = |n: usize| -> Result<bool, String> {
        let mut opts = case.options.clone();
        opts.push("exemple=non");
        let options = ExportOptions::parse(opts.iter().copied()).map_err(|e| e.to_string())?;
        Ok(run_export_with(
            &project(&with(n))?,
            "pc-gwbasic",
            &ExportScope::Project,
            &options,
        )
        .is_ok())
    };
    let (mut lo, mut hi) = (1, 2);
    while accepted(hi)? {
        lo = hi;
        hi *= 2;
    }
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if accepted(mid)? {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mut c = with(lo);
    c.ops = vec![
        Op::Show {
            s: 0,
            f: 0,
            x: 3,
            y: 2,
            t: 255,
        },
        Op::Show {
            s: 0,
            f: lo - 1,
            x: 141,
            y: 81,
            t: 0,
        },
        Op::Show {
            s: 1,
            f: 1,
            x: 150,
            y: 90,
            t: 1,
        },
        Op::Restore { t: 1 },
        Op::Restore { t: 0 },
        Op::Show {
            s: 0,
            f: lo / 2,
            x: 277,
            y: 167,
            t: 0,
        },
        Op::Show {
            s: 1,
            f: 0,
            x: 290,
            y: 175,
            t: 255,
        },
    ];
    Ok(c)
}

/// Cas déterministe : écran attendu comparé point par point.
fn run_case(dir: &Path, case: &Case) -> Result<(usize, Vec<String>), String> {
    let out = dir.join(case.tag);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let filled;
    let case = if case.fill_memory {
        filled = largest(case)?;
        &filled
    } else {
        case
    };
    let project = project(case)?;
    if sprite_hardware::validate::validate_project(&project).has_errors() {
        return Err(format!("{} : projet de test non conforme", case.tag));
    }
    let mut opts = case.options.clone();
    if !case.example {
        opts.push("exemple=non");
    }
    let options = ExportOptions::parse(opts.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "pc-gwbasic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    let text = String::from_utf8(bas.bytes.clone()).map_err(|e| e.to_string())?;
    let show = line_of(&text, " IF S<0 OR S>=NS THEN RETURN").ok_or("afficher introuvable")?;
    let restore = line_of(&text, " IF T<0 OR T>=NT THEN RETURN");
    let (w, h) = case.screen();
    let scale = if case.text() { 4 } else { 1 };
    if case.example {
        return run_example(&out, case, &project, &text);
    }
    let mut program = text.clone();
    for l in extra_lines(case, show, restore)? {
        program.push_str(&l);
        program.push_str("\r\n");
    }
    std::fs::write(out.join("verif.bas"), &program).map_err(|e| e.to_string())?;
    let screen = model(case, &project)?;
    let cap = out.join("capture-dosbox.png");
    // Chargement des DATA : environ une seconde par 5 000 caractères de
    // programme dans DOSBox (cycles=max), en plus du démarrage.
    let wait = 8 + program.len() as u64 / 5000;
    run_gwbasic(&out, program.as_bytes(), case.dosbox(), &cap, wait)?;
    let (n, first) = compare(&cap, w, h, scale, |x, y| {
        color_of(case, &project, screen[(y * w + x) as usize])
    })?;
    let lines = program.lines().count();
    let free = std::fs::read_to_string(out.join("c/FRE.TXT"))
        .map(|t| t.chars().filter(char::is_ascii_digit).collect::<String>())
        .unwrap_or_else(|_| "?".into());
    let mut details = vec![format!(
        "  {} : {} ({} lignes, {} octets exportés + {} de vérification, DATA {}, FRE(0) = {free} à la fin) : {n} pixel(s) différent(s)",
        case.tag,
        describe(case, &project),
        lines,
        text.len(),
        program.len() - text.len(),
        if text.contains("DATA \"") {
            "hex"
        } else {
            "décimal"
        }
    )];
    if let Some(f) = first {
        details.push(format!("    premier écart : {f}"));
    }
    Ok((n, details))
}

/// Description courte d'un cas (rapport).
fn describe(case: &Case, project: &Project) -> String {
    let sprites: Vec<String> = case
        .sprites
        .iter()
        .map(|(s, f)| format!("{}×{}×{f}", s.width, s.height))
        .collect();
    let calls = case.ops.len();
    let pal = match case.mode {
        "sw-320x200" => PALETTES
            .iter()
            .position(|p| {
                p.codes
                    .iter()
                    .zip(project.palettes[0].entries.iter().skip(1))
                    .all(|(a, b)| *a == b.0)
            })
            .map_or(String::new(), |i| {
                format!(
                    ", {}, fond {}",
                    sprite_i18n::t(PALETTES[i].name),
                    project.palettes[0].entries[0].0
                )
            }),
        "sw-mode10h" => format!(
            ", palette {:?}",
            project.palettes[0]
                .entries
                .iter()
                .map(|c| c.0)
                .collect::<Vec<_>>()
        ),
        _ => String::new(),
    };
    format!(
        "{}/{}, sprites {} (l×h×frames){pal}, {calls} appels",
        case.machine,
        case.mode,
        sprites.join(", ")
    )
}

/// Cas « exemple » : la capture doit montrer une frame du premier sprite
/// sur fond uni, à la hauteur de l'exemple, quelque part sur son trajet.
fn run_example(
    out: &Path,
    case: &Case,
    project: &Project,
    text: &str,
) -> Result<(usize, Vec<String>), String> {
    let (w, h) = case.screen();
    let scale = if case.text() { 4 } else { 1 };
    let sprite = project
        .sprite(SpriteRef::new(0, 0))
        .map_err(|e| e.to_string())?;
    let size = sprite.size;
    let span = if case.text() {
        2 * size.width.div_ceil(2)
    } else {
        size.width
    };
    let y0 = (h - size.height) / 2;
    let step = if case.text() { 2 } else { 4 };
    std::fs::write(out.join("verif.bas"), text).map_err(|e| e.to_string())?;
    let bg = color_of(case, project, 0);
    let mut best = (usize::MAX, 0, 0);
    let mut attempt = 0;
    while attempt < 3 && best.0 != 0 {
        attempt += 1;
        let cap = out.join(format!("capture-{attempt}.png"));
        run_gwbasic(out, text.as_bytes(), case.dosbox(), &cap, 10)?;
        let got = load_capture(&cap, w, h, scale)?;
        for (f, frame) in sprite.animations[0].frames.iter().enumerate() {
            for x0 in (0..=w - span).step_by(step) {
                let mut n = 0;
                for y in 0..h {
                    for x in 0..w {
                        let inside = (x0..x0 + size.width).contains(&x)
                            && (y0..y0 + size.height).contains(&y);
                        let p = Point::new((x as i32) - x0 as i32, (y as i32) - y0 as i32);
                        let want = if inside && frame.is_opaque(p, Transparency::Mask) {
                            color_of(case, project, frame.pixels.get(p).unwrap_or(0) as u8)
                        } else {
                            bg
                        };
                        if !close(want, got[(y * w + x) as usize]) {
                            n += 1;
                        }
                    }
                }
                if n < best.0 {
                    best = (n, f, x0);
                }
            }
        }
    }
    Ok((
        best.0,
        vec![format!(
            "  {} : programme livré (exemple), {} : frame {} en ({}, {y0}), essai {attempt} : {} pixel(s) différent(s)",
            case.tag,
            describe(case, project),
            best.1,
            best.2,
            best.0
        )],
    ))
}

/// Appels des cas déterministes : sprite permanent, affichage sauvé puis
/// restauré, affichage sauvé laissé, second tampon sauvé et restauré,
/// recouvrement final sans sauvegarde. `pos` : cinq positions.
fn ops(pos: [(u32, u32); 5], frames: [usize; 2], second: bool) -> Vec<Op> {
    let s2 = usize::from(second);
    vec![
        Op::Show {
            s: 0,
            f: 0,
            x: pos[0].0,
            y: pos[0].1,
            t: 255,
        },
        Op::Show {
            s: 0,
            f: frames[0],
            x: pos[1].0,
            y: pos[1].1,
            t: 0,
        },
        Op::Restore { t: 0 },
        Op::Show {
            s: s2,
            f: frames[1],
            x: pos[2].0,
            y: pos[2].1,
            t: 0,
        },
        Op::Show {
            s: 0,
            f: 1,
            x: pos[3].0,
            y: pos[3].1,
            t: 1,
        },
        Op::Restore { t: 1 },
        Op::Show {
            s: s2,
            f: 0,
            x: pos[4].0,
            y: pos[4].1,
            t: 255,
        },
    ]
}

/// Palette CGA 320×200 : fond puis jeu `set`.
fn cga_codes(set: usize, background: u32) -> Vec<u32> {
    std::iter::once(background)
        .chain(PALETTES[set].codes.iter().copied())
        .collect()
}

fn cases() -> Vec<Case> {
    let s = Size::new;
    vec![
        Case {
            tag: "160x100",
            machine: "pc-cga",
            mode: "sw-160x100",
            codes: Vec::new(),
            sprites: vec![(s(13, 10), 3), (s(6, 4), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(0, 0), (64, 41), (70, 45), (76, 48), (146, 96)],
                [2, 1],
                true,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-p0i",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(1, 1),
            sprites: vec![(s(25, 20), 3), (s(7, 5), 2)],
            options: vec!["fonds=2", "data=hex"],
            ops: ops(
                [(1, 0), (130, 77), (133, 79), (141, 83), (313, 195)],
                [2, 1],
                true,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-m5",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(4, 9),
            sprites: vec![(s(25, 20), 3), (s(7, 5), 2)],
            options: vec!["fonds=2", "data=decimal"],
            ops: ops(
                [(3, 1), (150, 90), (155, 93), (160, 95), (300, 180)],
                [1, 0],
                true,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-p1-30f",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(2, 4),
            sprites: vec![(s(6, 4), 30)],
            options: vec!["fonds=2"],
            ops: ops(
                [(2, 2), (101, 50), (157, 99), (159, 101), (314, 196)],
                [24, 29],
                false,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-p0",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(0, 14),
            sprites: vec![(s(11, 9), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(5, 7), (60, 60), (63, 61), (66, 63), (309, 191)],
                [1, 0],
                false,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-p1i",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(3, 0),
            sprites: vec![(s(11, 9), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(9, 3), (200, 100), (201, 104), (207, 105), (300, 190)],
                [1, 0],
                false,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "320x200-m5i",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(5, 8),
            sprites: vec![(s(11, 9), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(7, 11), (90, 20), (95, 22), (99, 25), (305, 185)],
                [1, 0],
                false,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "0dh",
            machine: "pc-ega",
            mode: "sw-mode0dh",
            codes: Vec::new(),
            sprites: vec![(s(21, 13), 3), (s(9, 7), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(1, 0), (130, 93), (137, 96), (141, 99), (311, 193)],
                [2, 1],
                true,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "10h",
            machine: "pc-ega",
            mode: "sw-mode10h",
            codes: (0..16).map(|i| (i * 23 + 5) % 64).collect(),
            sprites: vec![(s(37, 29), 2), (s(11, 6), 2)],
            options: vec!["fonds=2"],
            ops: ops(
                [(3, 0), (300, 160), (305, 170), (317, 175), (629, 344)],
                [1, 1],
                true,
            ),
            example: false,
            fill_memory: false,
        },
        Case {
            tag: "memoire",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(3, 1),
            sprites: vec![(s(40, 30), 1), (s(7, 5), 2)],
            options: vec!["fonds=2"],
            ops: Vec::new(),
            example: false,
            fill_memory: true,
        },
        Case {
            tag: "exemple-320x200",
            machine: "pc-cga",
            mode: "sw-320x200",
            codes: cga_codes(3, 1),
            sprites: vec![(s(16, 12), 3)],
            options: Vec::new(),
            ops: Vec::new(),
            example: true,
            fill_memory: false,
        },
        Case {
            tag: "exemple-160x100",
            machine: "pc-cga",
            mode: "sw-160x100",
            codes: Vec::new(),
            sprites: vec![(s(12, 8), 3)],
            options: Vec::new(),
            ops: Vec::new(),
            example: true,
            fill_memory: false,
        },
    ]
}

/// Exécute la vérification GW-BASIC.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("dosbox") {
        return Err("outil manquant : dosbox".into());
    }
    let dir = work_dir("gwbasic")?;
    if let Ok(probe) = std::env::var("GWBASIC_PROBE") {
        let bas = std::fs::read(&probe).map_err(|e| e.to_string())?;
        let machine = std::env::var("GWBASIC_MACHINE").unwrap_or_else(|_| "cga".into());
        let wait = std::env::var("GWBASIC_WAIT")
            .ok()
            .and_then(|w| w.parse().ok())
            .unwrap_or(6);
        let cap = dir.join("sonde.png");
        let r = run_gwbasic(&dir, &bas, &machine, &cap, wait);
        return Ok(Outcome {
            name: "gwbasic",
            ok: true,
            details: vec![format!("sonde : {} ({r:?})", cap.display())],
        });
    }
    // Vérifie la présence de l'interpréteur avant de lancer les cas.
    let size = interpreter()?.len();
    let mut details = vec![
        format!("émulateur : {} (machines cga et ega)", dosbox_version(&dir)),
        format!(
            "interpréteur : GWBASIC.EXE ({size} octets) lu dans {}",
            disk_image()?.display()
        ),
    ];
    let wanted = std::env::var("GWBASIC_CASE").ok();
    let mut total = 0;
    for case in cases() {
        if wanted.as_deref().is_some_and(|w| w != case.tag) {
            continue;
        }
        let (n, d) = run_case(&dir, &case)?;
        total += n;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "gwbasic",
        ok: total == 0,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for case in cases() {
            let p = project(&case).unwrap();
            assert!(
                !sprite_hardware::validate::validate_project(&p).has_errors(),
                "{}",
                case.tag
            );
            let (w, h) = case.screen();
            for op in &case.ops {
                if let Op::Show { s, x, y, .. } = *op {
                    let size = case.sprites[s].0;
                    let span = if case.text() {
                        assert_eq!(x % 2, 0, "{}", case.tag);
                        2 * size.width.div_ceil(2)
                    } else {
                        size.width
                    };
                    assert!(x + span <= w && y + size.height <= h, "{}", case.tag);
                }
            }
            let model = model(&case, &p).unwrap();
            assert_eq!(model.len(), (w * h) as usize);
        }
    }

    #[test]
    fn extra_lines_fit_gw_basic() {
        for case in cases() {
            for l in extra_lines(&case, 70, Some(130)).unwrap() {
                assert!(l.len() <= 255, "{}", l);
            }
        }
    }
}
