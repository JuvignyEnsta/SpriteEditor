//! Vérification de l'export `plus4-basic` (BASIC 3.5 du Plus/4 et du C16)
//! dans VICE (`xplus4`, ROM de l'utilisateur, voir [`crate::plus4`]).
//!
//! 1. La table des mots-clés du tokeniseur est comparée à celle de la ROM
//!    BASIC (jetons `$80`–`$FD`).
//! 2. **Cas pilotés** (C16 et Plus/4, haute résolution et multicolore,
//!    `memoire=16` et `memoire=64`) : le programme exporté sans exemple
//!    (`.bas`) voit sa ligne `END` remplacée par un `GOTO` vers des lignes
//!    ajoutées : fond rempli par `POKE` (attributs de tout l'écran, motif du
//!    bitmap sur les lignes de cellules 0 à 12), puis appels du
//!    sous-programme *afficher* (deux frames, tampons, sprite posé sur un
//!    autre, bords droit et bas de l'écran, appels hors de l'écran, frame ou
//!    sprite inexistants ignorés) et de *restaurer*, puis boucle sans fin.
//!    Le texte est tokenisé par l'éditeur, lancé par VICE, et **tout
//!    l'écran 320×200** de la capture est comparé au modèle
//!    [`sprite_formats::native::plus4::Screen`] (mêmes opérations).
//! 3. **Exemple livré** : sur le C16, le plus long programme que
//!    l'exporteur accepte en `memoire=16` (frames ajoutées jusqu'au refus) ;
//!    sur le Plus/4, le projet de test multicolore avec les options par
//!    défaut (un tampon : le sprite se déplace). Seules deux lignes changent
//!    : l'attente d'une touche devient un compteur de tours et la sortie
//!    une boucle sans fin, pour que la capture tombe sur un état connu. La
//!    frame attendue doit être exacte à la cellule attendue.
//!
//! Sonde : la variable `PLUS4_BASIC_PROBE=<programme.bas>` lance un
//! programme quelconque (texte petcat, tokenisé par l'éditeur) à la place
//! des cas ; `PLUS4_BASIC_MODEL` (`c16pal` par défaut, ou `plus4pal`) et
//! `PLUS4_BASIC_CYCLES` (40 000 000 par défaut) ; capture dans `sonde.png`.

use crate::plus4::{Roms, classify, find_roms, launch, test_project, write_vpl};
use crate::{Outcome, has, work_dir};
use sprite_core::{Ink, Point, Project, Size, SpriteRef, Transparency};
use sprite_formats::export::{
    ExportOptions, ExportScope, OutputFile, PLUS4_BACKGROUND, PLUS4_PATTERN, run_export_with,
    write_outputs,
};
use sprite_formats::native::plus4::{
    Plus4Mode, Screen, cells, encode_frame, normalize, shared_registers,
};
use sprite_formats::native::plus4_prg;
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::{ColorContext, find_mode};
use sprite_render::Image;
use std::path::Path;

/// Lignes de cellules couvertes par le motif du fond (2 à 5) : le reste de
/// l'écran est celui que laisse `GRAPHIC n,1` (bitmap nul).
const BAND: std::ops::Range<u32> = 2..6;

/// Octets de luminance et de couleur de la bande (« bit à 1 » = `$34`,
/// « bit à 0 » = `$6A`), différents de ceux de l'écran effacé.
const BAND_ATTR: (u8, u8) = (0x63, 0x4A);

/// Cycles des cas pilotés (chargement, remplissage par `POKE`,
/// affichages ; environ 85 s de machine, le programme finit dans une
/// boucle sans fin).
const CASE_CYCLES: u64 = 150_000_000;

/// Table des mots-clés lue dans la ROM BASIC : suite de mots dont le
/// dernier caractère a le bit 7 à 1, commençant par `END` et `FOR`, finie
/// par un octet nul. Rend les mots en minuscules (convention petcat).
fn rom_keywords(rom: &[u8]) -> Option<Vec<String>> {
    let start = rom.windows(5).position(|w| w == b"EN\xC4FO")?;
    let mut out = Vec::new();
    let mut word = String::new();
    for &b in &rom[start..] {
        if b == 0 {
            break;
        }
        word.push(char::from(b & 0x7F).to_ascii_lowercase());
        if b & 0x80 != 0 {
            out.push(std::mem::take(&mut word));
        }
    }
    Some(out)
}

/// Compare la table de la ROM à celle du tokeniseur.
fn check_keywords(roms: &Roms) -> Result<(bool, Vec<String>), String> {
    let rom = std::fs::read(&roms.basic).map_err(|e| e.to_string())?;
    let found = rom_keywords(&rom).ok_or("table des mots-clés introuvable dans la ROM BASIC")?;
    let ours = plus4_prg::keywords_v35();
    let mut details = vec![format!(
        "table des mots-clés de la ROM BASIC : {} mots (tokeniseur : {})",
        found.len(),
        ours.len()
    )];
    let mut ok = found.len() >= ours.len();
    for (i, w) in ours.iter().enumerate() {
        if found.get(i).map(String::as_str) != Some(*w) {
            ok = false;
            details.push(format!(
                "  jeton ${:02X} : ROM {:?}, tokeniseur {w:?}",
                0x80 + i,
                found.get(i)
            ));
        }
    }
    if found.len() > ours.len() {
        details.push(format!(
            "  mots de la ROM au-delà de $FD : {:?}",
            &found[ours.len()..]
        ));
    }
    Ok((ok, details))
}

/// Un appel du programme piloté.
#[derive(Debug, Clone, Copy)]
enum Call {
    /// `s`, `f`, `c`, `r`, `t`, puis *afficher*.
    Show {
        s: i32,
        f: i32,
        c: i32,
        r: i32,
        t: i32,
    },
    /// `t`, puis *restaurer*.
    Restore { t: i32 },
}

/// Raccourci pour [`Call::Show`].
const fn show(s: i32, f: i32, c: i32, r: i32, t: i32) -> Call {
    Call::Show { s, f, c, r, t }
}

/// Appels des cas pilotés (sprite de 3 × 2 cellules, 2 frames, 2 tampons) :
/// deux affichages avec tampon, un troisième posé en partie sur le
/// deuxième (masque sur sprite), restauration du premier, bords droit et
/// bas (colonnes 37–39, lignes 23–24), sprite à cheval sur la fin de la
/// bande de motif (lignes 5 et 6),
/// puis trois appels ignorés (colonne 38 : dépasse la colonne 39 ; frame 2
/// et sprite 1 inexistants).
const CALLS: [Call; 9] = [
    show(0, 0, 2, 2, 0),
    show(0, 1, 10, 3, 1),
    show(0, 0, 11, 4, -1),
    Call::Restore { t: 0 },
    show(0, 1, 37, 23, -1),
    show(0, 0, 20, 5, -1),
    show(0, 0, 38, 0, -1),
    show(0, 2, 25, 15, -1),
    show(1, 0, 25, 15, -1),
];

/// Projet de test à deux frames : celle de `sprite-verify plus4` et son
/// miroir horizontal (cellules permutées, contraintes respectées).
fn two_frame_project(mode: Plus4Mode) -> Result<Project, String> {
    let mut p = test_project(mode)?;
    let fr0 = SpriteRef::new(0, 0).anim(0).frame(0);
    let inks: Vec<(Point, Ink)> = {
        let f = p.frame(fr0).map_err(|e| e.to_string())?;
        let size = f.size();
        size.rect()
            .points()
            .map(|pt| {
                let src = Point::new(size.width as i32 - 1 - pt.x, pt.y);
                let ink = if f.is_opaque(src, Transparency::Mask) {
                    Ink::Color(f.pixels.get(src).unwrap_or(0))
                } else {
                    Ink::Erase
                };
                (pt, ink)
            })
            .collect()
    };
    p.sheets[0].sprites[0].animations[0]
        .duplicate_frame(0)
        .map_err(|e| e.to_string())?;
    let f1 = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(1))
        .map_err(|e| e.to_string())?;
    for (pt, ink) in inks {
        f1.paint(pt, ink, Transparency::Mask);
    }
    Ok(p)
}

/// Frames encodées (format `plus4-bitmap`) du sprite 0.
fn encoded_frames(project: &Project, mode: Plus4Mode) -> Result<Vec<Vec<u8>>, String> {
    let (_, profile) = find_mode("plus4", &project.mode).ok_or("profil absent")?;
    let sprite = &project.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(profile, project, sprite);
    sprite.animations[0]
        .frames
        .iter()
        .map(|f| encode_frame(mode, &ctx, f).map_err(|e| e.to_string()))
        .collect()
}

/// Exporte `plus4-basic` avec `options` ; rend le texte `.bas` et les
/// fichiers.
fn export(project: &Project, options: &[&str]) -> Result<(String, Vec<OutputFile>), String> {
    let opts = ExportOptions::parse(options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(project, "plus4-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    Ok((String::from_utf8_lossy(&bas.bytes).into_owned(), files))
}

/// Numéro de la première ligne dont le texte commence par `start` (ou vaut
/// `start`).
fn line_of(text: &str, start: &str) -> Option<u32> {
    text.lines().find_map(|l| {
        let (n, body) = l.split_once(' ')?;
        body.starts_with(start).then(|| n.parse().ok()).flatten()
    })
}

/// Ligne mémoire du manifeste (programme, variables, table).
fn manifest_memory(files: &[OutputFile]) -> String {
    files
        .iter()
        .filter(|f| f.name.ends_with(".manifest.txt"))
        .find_map(|f| {
            String::from_utf8_lossy(&f.bytes)
                .lines()
                .find(|l| l.contains("BASIC 3.5,"))
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

/// Boîte de l'écran dans la capture : pixels non noirs (bordure noire ;
/// fond et couleurs communes du test jamais noirs).
fn screen_box(img: &Image) -> Option<(u32, u32, u32, u32)> {
    let mut bbox: Option<(u32, u32, u32, u32)> = None;
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| classify(c) != 0) {
                bbox = Some(match bbox {
                    None => (x, y, x, y),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x), d.max(y)),
                });
            }
        }
    }
    bbox
}

/// Copie des cellules `(c, r)`–`(c + cw − 1, r + ch − 1)` de `from` dans
/// `to` (bitmap et attributs) : modèle de *restaurer*.
fn copy_cells(from: &Screen, to: &mut Screen, c: u32, r: u32, cw: u32, ch: u32) {
    for rr in r..r + ch {
        for cc in c..c + cw {
            let a = (320 * rr + 8 * cc) as usize;
            to.bitmap[a..a + 8].copy_from_slice(&from.bitmap[a..a + 8]);
            let q = (40 * rr + cc) as usize;
            to.lum[q] = from.lum[q];
            to.col[q] = from.col[q];
        }
    }
}

/// Programme exporté dont la ligne `end` saute en 60000, suivi des lignes
/// `extra` (60000, 60010…) et d'une boucle sans fin. Les lignes faites d'un
/// seul `REM` (commentaires de tête, jamais visées par un `GOTO`) sont
/// retirées : sans effet sur l'exécution, elles laissent la place des
/// lignes ajoutées dans les 2 047 octets du C16.
fn driven_program(text: &str, end: u32, extra: &[String]) -> String {
    let mut program = String::new();
    for l in text.lines() {
        if l.split_once(' ')
            .is_some_and(|(_, body)| body.starts_with("rem "))
        {
            continue;
        }
        if l.split_once(' ').and_then(|(n, _)| n.parse::<u32>().ok()) == Some(end) {
            program.push_str(&format!("{end} goto 60000\n"));
        } else {
            program.push_str(l);
            program.push('\n');
        }
    }
    let mut n = 60000;
    for e in extra {
        program.push_str(&format!("{n} {e}\n"));
        n += 10;
    }
    program.push_str(&format!("{n} goto {n}\n"));
    program
}

/// Un cas piloté : modèle de VICE, mode, option `memoire`, frames et
/// tampons exportés.
#[derive(Debug, Clone, Copy)]
struct Case {
    model: &'static str,
    mode: Plus4Mode,
    memory: &'static str,
    frames: usize,
    slots: usize,
}

/// Cas pilotés : en `memoire=16` (table dans l'écran texte, 2 047 octets
/// de BASIC), une frame et un tampon, sur le C16 et sur le Plus/4 ; en
/// `memoire=64` (Plus/4, table sous `$FD00`), deux frames et deux tampons.
const CASES: [Case; 5] = [
    Case {
        model: "c16pal",
        mode: Plus4Mode::Hires,
        memory: "16",
        frames: 1,
        slots: 1,
    },
    Case {
        model: "c16pal",
        mode: Plus4Mode::Multicolor,
        memory: "16",
        frames: 1,
        slots: 1,
    },
    Case {
        model: "plus4pal",
        mode: Plus4Mode::Hires,
        memory: "64",
        frames: 2,
        slots: 2,
    },
    Case {
        model: "plus4pal",
        mode: Plus4Mode::Multicolor,
        memory: "64",
        frames: 2,
        slots: 2,
    },
    Case {
        model: "plus4pal",
        mode: Plus4Mode::Multicolor,
        memory: "16",
        frames: 1,
        slots: 1,
    },
];

/// Exécute un cas piloté.
fn run_case(dir: &Path, roms: &Roms, vpl: &Path, case: &Case) -> Result<Outcome, String> {
    let Case {
        model,
        mode,
        memory,
        frames: nf,
        slots: nt,
    } = *case;
    let multi = mode == Plus4Mode::Multicolor;
    let tag = format!(
        "{model}-{}-memoire{memory}",
        if multi { "multicolore" } else { "hires" }
    );
    let project = two_frame_project(mode)?;
    let mut frames = encoded_frames(&project, mode)?;
    frames.truncate(nf);
    let options = [
        "exemple=non".to_owned(),
        format!("fonds={nt}"),
        format!("memoire={memory}"),
        format!("frames=0-{}", nf - 1),
    ];
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let (text, files) = export(&project, &options)?;
    let show_line = line_of(&text, "if s<0 or s>=ns").ok_or("ligne afficher introuvable")?;
    let restore_line = line_of(&text, "if t<0 or t>=nt").ok_or("ligne restaurer introuvable")?;
    let end = line_of(&text, "end").ok_or("ligne END introuvable")?;
    // Fond : écran effacé par GRAPHIC n,1 avec les couleurs de tracé du
    // programme (COLOR 1 = $51, COLOR 0 ou 2 = $26), soit luminance $25 et
    // couleur $16 dans chaque cellule, bitmap nul (relevé, voir
    // `[ted-basic]`) ; puis bande de motif aux attributs différents.
    let pat = PLUS4_PATTERN[usize::from(multi)];
    let (lum, col) = PLUS4_BACKGROUND;
    let (b0, b1) = (BAND.start, BAND.end);
    let mut extra = vec![
        format!(
            "for a={} to {}:poke a,{}:poke a+1024,{}:next",
            6144 + 40 * b0,
            6144 + 40 * b1 - 1,
            BAND_ATTR.0,
            BAND_ATTR.1
        ),
        format!(
            "for a={} to {} step 2:poke a,{}:poke a+1,{}:next",
            8192 + 320 * b0,
            8192 + 320 * b1 - 1,
            pat[0],
            pat[1]
        ),
    ];
    let regs = if multi {
        let (_, profile) = find_mode("plus4", &project.mode).ok_or("profil absent")?;
        let ctx = ColorContext::for_sprite(profile, &project, &project.sheets[0].sprites[0]);
        shared_registers(&ctx.codes)
    } else {
        (0, 0)
    };
    let mut want = Screen::filled([0; 8], lum, col, regs.0, regs.1);
    for i in (320 * b0) as usize..(320 * b1) as usize {
        want.bitmap[i] = pat[i % 2];
    }
    for q in (40 * b0) as usize..(40 * b1) as usize {
        want.lum[q] = BAND_ATTR.0;
        want.col[q] = BAND_ATTR.1;
    }
    let sprite = &project.sheets[0].sprites[0];
    let (cw, ch) = cells(mode, sprite.size);
    let mut slots: Vec<Option<(Screen, u32, u32)>> = vec![None; nt];
    // Appels lus dans des DATA (s = 9 : restaurer), pour que le programme
    // de vérification tienne dans la mémoire du C16.
    let mut data = Vec::new();
    for call in CALLS {
        match call {
            Call::Show { s, f, c, r, t } => {
                data.push(format!("{s},{f},{c},{r},{t}"));
                let valid = s == 0
                    && (0..frames.len() as i32).contains(&f)
                    && c >= 0
                    && r >= 0
                    && c as u32 + cw <= 40
                    && r as u32 + ch <= 25;
                if valid {
                    if (0..nt as i32).contains(&t) {
                        slots[t as usize] = Some((want.clone(), c as u32, r as u32));
                    }
                    want.draw(&frames[f as usize], cw, ch, c as u32, r as u32)
                        .map_err(|e| e.to_string())?;
                }
            }
            Call::Restore { t } => {
                data.push(format!("9,0,0,0,{t}"));
                if let Some((saved, c, r)) = slots.get_mut(t as usize).and_then(Option::take) {
                    copy_cells(&saved, &mut want, c, r, cw, ch);
                }
            }
        }
    }
    extra.push(format!(
        "for n=1 to {}:read s,f,c,r,t:if s<9 then gosub {show_line}",
        CALLS.len()
    ));
    extra.push(format!("if s=9 then gosub {restore_line}"));
    extra.push("next".to_owned());
    for chunk in data.chunks(5) {
        extra.push(format!("data {}", chunk.join(",")));
    }
    let program = driven_program(&text, end, &extra);
    let case = dir.join(&tag);
    std::fs::create_dir_all(&case).map_err(|e| e.to_string())?;
    write_outputs(&case, &files).map_err(|e| e.to_string())?;
    std::fs::write(case.join("verification.bas"), &program).map_err(|e| e.to_string())?;
    let prg = case.join("verification.prg");
    std::fs::write(
        &prg,
        plus4_prg::tokenize(&program).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let cap = case.join("capture-vice.png");
    launch(roms, vpl, model, &prg, &cap, CASE_CYCLES)?;
    let img =
        decode_png(&std::fs::read(&cap).map_err(|e| format!("{tag} : capture absente : {e}"))?)
            .map_err(|e| e.to_string())?;
    let (x0, y0, x1, y1) = screen_box(&img).ok_or_else(|| format!("{tag} : écran introuvable"))?;
    let pw = 8 / mode.cell_width();
    let lw = 320 / pw;
    let mut diff = 0;
    let mut first = None;
    for y in 0..200 {
        for x in 0..lw {
            let w = want.pixel(mode, x, y);
            for dx in 0..pw {
                let got = img.get(x0 + x * pw + dx, y0 + y).map(classify);
                if got != Some(w) {
                    diff += 1;
                    first.get_or_insert((x, y, w, got));
                }
            }
        }
    }
    let size_ok = x1 - x0 + 1 == 320 && y1 - y0 + 1 == 200;
    let mut details = vec![
        format!(
            "— {tag} : sprite {}×{} ({cw}×{ch} cellules), {nf} frame(s), {nt} tampon(s){} —",
            sprite.size.width,
            sprite.size.height,
            if multi {
                format!(", $FF15 = ${:02X}, $FF16 = ${:02X}", regs.0, regs.1)
            } else {
                String::new()
            }
        ),
        format!("  {}", manifest_memory(&files)),
        format!(
            "  {} appels (afficher, restaurer, bords, appels ignorés) ; écran {}×{} en ({x0}, {y0}){}",
            CALLS.len(),
            x1 - x0 + 1,
            y1 - y0 + 1,
            if size_ok { "" } else { " : taille inattendue" }
        ),
        format!("  écran entier contre le modèle : {diff} écart(s)"),
    ];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, obtenu) : {f:?}"));
    }
    Ok(Outcome {
        name: "plus4-basic",
        ok: size_ok && diff == 0,
        details,
    })
}

/// Projet de `frames` frames d'une cellule 8×8 (haute résolution), toutes
/// différentes, pour remplir la mémoire du C16.
fn cell_project(frames: usize) -> Result<Project, String> {
    let (_, profile) = find_mode("plus4", "sw-hires").ok_or("profil absent")?;
    let size = Size::new(8, 8);
    let mut p = Project::new(
        "verif-plus4-basic",
        "plus4",
        "sw-hires",
        default_palette(profile),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    for _ in 1..frames {
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .map_err(|e| e.to_string())?;
    }
    for k in 0..frames {
        let f = p
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(k))
            .map_err(|e| e.to_string())?;
        for pt in size.rect().points() {
            let ink = match (pt.x + 2 * pt.y + k as i32) % 4 {
                0 => Ink::Erase,
                2 => Ink::Color(3 + (k as u32 % 5)),
                _ => Ink::Color(9),
            };
            f.paint(pt, ink, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Exemple livré, arrêté après `turns` tours : la ligne d'attente d'une
/// touche (`get k$…`) devient un compteur de tours et la ligne de sortie
/// (`graphic 0:scnclr:end`) une boucle sans fin ; le reste est inchangé.
fn stopped_example(text: &str, turns: usize) -> Result<String, String> {
    let get = line_of(text, "get k$:if k$=\"\" then ").ok_or("ligne GET introuvable")?;
    let quit = line_of(text, "graphic 0:scnclr:end").ok_or("ligne de sortie introuvable")?;
    let mut out = String::new();
    for l in text.lines() {
        let n = l.split_once(' ').and_then(|(n, _)| n.parse::<u32>().ok());
        if n == Some(get) {
            let target = l.rsplit(' ').next().unwrap_or_default();
            out.push_str(&format!("{get} n=n+1:if n<{turns} then {target}\n"));
        } else if n == Some(quit) {
            out.push_str(&format!("{quit} goto {quit}\n"));
        } else {
            out.push_str(l);
            out.push('\n');
        }
    }
    Ok(out)
}

/// Colonne et frame affichées au tour `turns` de l'exemple (même calcul que
/// le programme : une cellule par frame, demi-tour aux bords, immobile sans
/// tampon).
fn example_place(cw: u32, frames: usize, slots: bool, turns: usize) -> (i64, usize) {
    let mut c = i64::from((40 - cw) / 2);
    let mut d = i64::from(40 - cw >= 2 && slots);
    for _ in 1..turns {
        c += d;
        if c < 0 || c + i64::from(cw) > 40 {
            d = -d;
            c += 2 * d;
        }
    }
    (c, (turns - 1) % frames)
}

/// Exemple livré (voir [`stopped_example`]) : la frame attendue doit être
/// exacte (tous ses pixels opaques) à la cellule attendue.
#[allow(clippy::too_many_arguments)] // paramètres distincts d'un même cas
fn run_example(
    dir: &Path,
    roms: &Roms,
    vpl: &Path,
    model: &str,
    tag: &str,
    project: &Project,
    options: &[&str],
    slots: bool,
) -> Result<Outcome, String> {
    let (text, files) = export(project, options)?;
    let (_, profile) = find_mode("plus4", &project.mode).ok_or("profil absent")?;
    let mode = Plus4Mode::from_mode_id(&project.mode).ok_or("mode inconnu")?;
    let sprite = &project.sheets[0].sprites[0];
    let ctx = ColorContext::for_sprite(profile, project, sprite);
    let (cw, ch) = cells(mode, sprite.size);
    let r0 = (25 - ch) / 2;
    let frames = &sprite.animations[0].frames;
    let turns = frames.len().min(4) + 1;
    let (c, k) = example_place(cw, frames.len(), slots, turns);
    let case = dir.join(tag);
    std::fs::create_dir_all(&case).map_err(|e| e.to_string())?;
    write_outputs(&case, &files).map_err(|e| e.to_string())?;
    let prg_file = files
        .iter()
        .find(|f| f.name.ends_with(".prg"))
        .ok_or("pas de .prg")?;
    // Le .prg livré doit être le texte tokenisé.
    let same = plus4_prg::tokenize(&text).map_err(|e| e.to_string())? == prg_file.bytes;
    let program = stopped_example(&text, turns)?;
    std::fs::write(case.join("verification.bas"), &program).map_err(|e| e.to_string())?;
    let prg = case.join("verification.prg");
    std::fs::write(
        &prg,
        plus4_prg::tokenize(&program).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let cap = case.join("capture-vice.png");
    launch(roms, vpl, model, &prg, &cap, CASE_CYCLES)?;
    let img = decode_png(&std::fs::read(&cap).map_err(|e| format!("{tag} : {e}"))?)
        .map_err(|e| e.to_string())?;
    let (x0, y0, _, _) = screen_box(&img).ok_or_else(|| format!("{tag} : écran introuvable"))?;
    let pw = 8 / mode.cell_width();
    let f = &frames[k];
    let mut opaque = 0;
    let mut diff = 0;
    for pt in sprite.size.rect().points() {
        if !f.is_opaque(pt, Transparency::Mask) {
            continue;
        }
        opaque += 1;
        let want = f
            .pixels
            .get(pt)
            .and_then(|v| ctx.codes.get(v as usize))
            .map_or(0, |c| normalize(c.0));
        let lx = c as u32 * mode.cell_width() + pt.x as u32;
        let ly = r0 * 8 + pt.y as u32;
        if img.get(x0 + lx * pw, y0 + ly).map(classify) != Some(want) {
            diff += 1;
        }
    }
    let details = vec![
        format!(
            "— {tag} : exemple livré, {} frame(s) de {}×{} ({cw}×{ch} cellules), options {options:?} —",
            frames.len(),
            sprite.size.width,
            sprite.size.height
        ),
        format!("  {}", manifest_memory(&files)),
        format!("  .prg identique au .bas tokenisé : {same}"),
        format!(
            "  arrêt après {turns} tours : frame {k} attendue en cellule ({c}, {r0}) ; pixels opaques ({opaque}) : {diff} écart(s)"
        ),
    ];
    Ok(Outcome {
        name: "plus4-basic",
        ok: same && opaque > 0 && diff == 0,
        details,
    })
}

/// Options du plus long programme pour le C16.
const LARGEST_OPTIONS: [&str; 2] = ["memoire=16", "fonds=0"];

/// Plus long programme accepté en `memoire=16` (frames d'une cellule
/// ajoutées jusqu'au refus) ; rend le projet et son nombre de frames.
fn largest_c16_project() -> Result<(Project, usize), String> {
    let mut best = None;
    for frames in 1..64 {
        let p = cell_project(frames)?;
        match export(&p, &LARGEST_OPTIONS) {
            Ok(_) => best = Some((p, frames)),
            Err(_) => break,
        }
    }
    best.ok_or_else(|| "aucun programme accepté pour le C16".into())
}

/// Exécute la vérification.
pub fn run() -> Result<Outcome, String> {
    if !has("xplus4") {
        return Err("outil manquant : xplus4 (VICE)".into());
    }
    let dir = work_dir("plus4-basic")?;
    let roms = find_roms(&dir)?;
    let vpl = dir.join("ted-profil.vpl");
    write_vpl(&vpl)?;
    let (kw_ok, mut details) = check_keywords(&roms)?;
    if let Ok(probe) = std::env::var("PLUS4_BASIC_PROBE") {
        let text = std::fs::read_to_string(&probe).map_err(|e| e.to_string())?;
        let model = std::env::var("PLUS4_BASIC_MODEL").unwrap_or_else(|_| "c16pal".into());
        let cycles = std::env::var("PLUS4_BASIC_CYCLES")
            .ok()
            .and_then(|c| c.parse().ok())
            .unwrap_or(40_000_000);
        let prg = dir.join("sonde.prg");
        std::fs::write(&prg, plus4_prg::tokenize(&text).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let cap = dir.join("sonde.png");
        launch(&roms, &vpl, &model, &prg, &cap, cycles)?;
        details.push(format!("sonde {model} : {}", cap.display()));
        drop(roms);
        details.push("copie temporaire des ROM supprimée".into());
        return Ok(Outcome {
            name: "plus4-basic",
            ok: kw_ok,
            details,
        });
    }
    details.insert(0, format!("ROM : {}", roms.origin));
    let mut ok = kw_ok;
    let mut cases = CASES.to_vec();
    if roms.function.is_none() {
        details.push("ROM de fonctions absentes : modèle Plus/4 non vérifié".into());
        cases.retain(|c| c.model == "c16pal");
    }
    for case in &cases {
        let r = run_case(&dir, &roms, &vpl, case)?;
        ok &= r.ok;
        details.extend(r.details);
    }
    let (big, frames) = largest_c16_project()?;
    let r = run_example(
        &dir,
        &roms,
        &vpl,
        "c16pal",
        &format!("c16pal-exemple-max-{frames}-frames"),
        &big,
        &LARGEST_OPTIONS,
        false,
    )?;
    ok &= r.ok;
    details.extend(r.details);
    if roms.function.is_some() {
        let p = two_frame_project(Plus4Mode::Multicolor)?;
        let r = run_example(
            &dir,
            &roms,
            &vpl,
            "plus4pal",
            "plus4pal-exemple-multicolore",
            &p,
            &[],
            true,
        )?;
        ok &= r.ok;
        details.extend(r.details);
    }
    details.push(format!("fichiers : {}", dir.display()));
    drop(roms);
    details.push("copie temporaire des ROM supprimée".into());
    Ok(Outcome {
        name: "plus4-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rom_keyword_table_is_parsed() {
        let mut rom = vec![0x12, 0x34];
        rom.extend(b"EN\xC4FO\xD2NEX\xD4");
        rom.push(0);
        assert_eq!(rom_keywords(&rom).unwrap(), ["end", "for", "next"]);
        assert!(rom_keywords(b"rien").is_none());
    }

    #[test]
    fn driven_cases_export_and_keep_their_subroutines() {
        for case in CASES {
            let p = two_frame_project(case.mode).unwrap();
            assert_eq!(encoded_frames(&p, case.mode).unwrap().len(), 2);
            {
                let opts = [
                    "exemple=non".to_owned(),
                    format!("fonds={}", case.slots),
                    format!("memoire={}", case.memory),
                    format!("frames=0-{}", case.frames - 1),
                ];
                let opts: Vec<&str> = opts.iter().map(String::as_str).collect();
                let (text, files) = export(&p, &opts).unwrap();
                assert!(line_of(&text, "if s<0 or s>=ns").is_some());
                assert!(line_of(&text, "if t<0 or t>=nt").is_some());
                let end = line_of(&text, "end").unwrap();
                let prog = driven_program(&text, end, &["print".to_owned()]);
                assert!(prog.contains(&format!("\n{end} goto 60000\n")));
                assert!(!prog.contains(" rem "));
                assert!(prog.ends_with("\n60000 print\n60010 goto 60010\n"));
                assert!(plus4_prg::tokenize(&prog).is_ok());
                assert!(manifest_memory(&files).contains("BASIC 3.5"));
            }
        }
    }

    #[test]
    fn example_is_stopped_and_its_place_computed() {
        let p = two_frame_project(Plus4Mode::Hires).unwrap();
        let (text, _) = export(&p, &[]).unwrap();
        let prog = stopped_example(&text, 3).unwrap();
        assert!(prog.contains("n=n+1:if n<3 then "));
        assert!(!prog.contains("get k$"));
        assert!(plus4_prg::tokenize(&prog).is_ok());
        // 3 cellules de large : départ en 18, une cellule par tour.
        assert_eq!(example_place(3, 2, true, 3), (20, 0));
        assert_eq!(example_place(3, 2, false, 3), (18, 0));
        // Demi-tour au bord droit : 38 cellules de large, 1, 2, puis 1, 0.
        assert_eq!(example_place(38, 1, true, 2), (2, 0));
        assert_eq!(example_place(38, 1, true, 3), (1, 0));
        assert_eq!(example_place(38, 1, true, 4), (0, 0));
    }

    #[test]
    fn largest_c16_program_is_just_under_the_limit() {
        let (p, frames) = largest_c16_project().unwrap();
        assert!(frames >= 2, "{frames}");
        assert!(export(&p, &LARGEST_OPTIONS).is_ok());
        let more = cell_project(frames + 1).unwrap();
        assert!(export(&more, &LARGEST_OPTIONS).is_err());
    }
}
