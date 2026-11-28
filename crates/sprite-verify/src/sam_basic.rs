//! Vérification des exports SAM BASIC (`sam-basic`, famille A, et
//! `sam-basic-ext`, famille B) dans **SimCoupe** (ROM 3.0, SAMDOS intégré).
//!
//! Le programme exporté (sans exemple) est complété par des lignes placées
//! **après tout le programme** : la partie principale doit donc traverser
//! les `DATA` et, en famille B, les définitions de procédures (que la ROM
//! saute) pour les atteindre. Elles remplissent un fond à motif (`POKE`
//! dans la page écran lue dans `CUSCRNP`, bitmap et attributs) autour des
//! zones, affichent la frame 0 puis la frame 1, appellent la routine hors
//! de l'écran (à droite, en bas, x démesuré) et hors table (sprite 5,
//! frame 7) sur des zones témoins, sauvent et restaurent le fond (frame 0,
//! frame 1 sauvée par-dessus un peu plus bas, deux restaurations, frame 1
//! sauvée plus bas et laissée), puis bouclent. Le programme est tokenisé
//! par l'éditeur et placé sur une disquette `.mgt` (fichier `auto`) ;
//! `BOOT` est tapé au démarrage : SimCoupe fournit SAMDOS, qui charge et
//! lance le programme. La mémoire écran brute et la CLUT (`SaveSSX`) sont
//! relues toutes les 10 secondes et comparées **octet par octet** au modèle
//! jusqu'à l'égalité ou au délai. Fond du modèle hors des zones : l'octet
//! majoritaire du bitmap et des attributs (ce que laissent `MODE` et
//! `CLS`).

use crate::capture::{on_display, send_keys};
use crate::sam::{mode_project, mode1_addr, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::{sam, sam_basic};
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Octets de fond du bitmap (colonnes paires, impaires) et des attributs.
const FILL: (u8, u8) = (0x5A, 0xC3);
const FILL_ATTR: u8 = 0x0E;

/// Géométrie de la mémoire écran d'un mode : longueur du bitmap, des
/// attributs, octets par ligne.
fn layout(mode: u8) -> (usize, usize, usize) {
    match mode {
        1 => (6144, 768, 32),
        2 => (6144, 6144, 32),
        _ => (24576, 0, 128),
    }
}

/// Position d'un octet de bitmap (relative à la page écran).
fn bitmap_at(mode: u8, y: usize, xb: usize) -> usize {
    match mode {
        1 => mode1_addr(y, xb),
        2 => y * 32 + xb,
        _ => y * 128 + xb,
    }
}

/// Applique une frame (format `sam-linear` du mode) au modèle.
fn apply(
    mode: u8,
    screen: (&mut [u8], &mut [u8]),
    data: &[u8],
    size: (usize, usize),
    at: (usize, usize),
) {
    let (bitmap, attrs) = screen;
    let (wb, h) = size;
    let (y0, xb0) = at;
    for r in 0..h {
        for c in 0..wb {
            let a = bitmap_at(mode, y0 + r, xb0 + c);
            match mode {
                2 => {
                    let d = &data[(r * wb + c) * 4..][..4];
                    bitmap[a] = (bitmap[a] & d[0]) | d[1];
                    if d[0] != 0xFF {
                        attrs[a] = (attrs[a] & d[3]) | d[2];
                    }
                }
                _ => {
                    let (m, d) = (data[(r * wb + c) * 2], data[(r * wb + c) * 2 + 1]);
                    bitmap[a] = (bitmap[a] & m) | d;
                }
            }
        }
    }
    if mode == 1 {
        let base = h * wb * 2;
        for br in 0..h.div_ceil(8) {
            for c in 0..wb {
                attrs[(y0 / 8 + br) * 32 + xb0 + c] = data[base + br * wb + c];
            }
        }
    }
}

/// Mesure d'une capture : octets différents, premier écart (position,
/// attendu, lu), taille de la capture.
type Measure = (usize, Option<(usize, u8, u8)>, usize);

/// Un cas : mode, famille, DATA décimales ou non.
fn run_case(dir: &Path, mode: u8, id: &str, decimal: bool) -> Result<(bool, Vec<String>), String> {
    let ext = id == "sam-basic-ext";
    let tag = format!(
        "{}{mode}{}",
        if ext { "b" } else { "a" },
        if decimal { "-dec" } else { "" }
    );
    let mut project = if mode == 4 {
        test_project()?
    } else {
        mode_project(mode)?
    };
    let size = project.sheets[0].sprites[0].size;
    let mut f1 = project
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    for pt in size.rect().points() {
        if (pt.x + pt.y) % 3 == 0 {
            f1.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    project.sheets[0].sprites[0].animations[0].frames.push(f1);
    let mut opts = vec!["exemple=non"];
    if decimal {
        opts.push("data=decimal");
    }
    let options = ExportOptions::parse(opts).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, id, &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(
        &files
            .iter()
            .find(|f| f.name.ends_with(".bas"))
            .ok_or("pas de .bas")?
            .bytes,
    )
    .into_owned();
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;

    // Frames : même encodage que le bloc exporté (format sam-linear du
    // mode, masqué).
    let encode = |f: &sprite_core::Frame| -> Result<Vec<u8>, String> {
        match mode {
            1 => sam::encode_mode1(f, Transparency::Mask),
            2 => sam::encode_mode2(f, Transparency::Mask),
            3 => sam::encode_mode3(f, Transparency::Mask),
            _ => sam::encode_frame(f, true, Transparency::Mask),
        }
        .map_err(|e| e.to_string())
    };
    let anim = &project.sheets[0].sprites[0].animations[0].frames;
    let frames = [encode(&anim[0])?, encode(&anim[1])?];
    let (wb, h) = match mode {
        4 => (size.width as usize / 2, size.height as usize),
        3 => (size.width as usize / 4, size.height as usize),
        _ => (size.width as usize / 8, size.height as usize),
    };

    // Géométrie (ligne, colonne d'octet) et coordonnées des appels.
    let (bmp_len, attr_len, bpl) = layout(mode);
    let ppb = match mode {
        4 => 2,
        3 => 4,
        _ => 8,
    };
    let wide = bpl == 128;
    let positions: [(usize, usize); 2] = if wide {
        [(20, 10), (101, 60)]
    } else {
        [(16, 2), (96, 14)]
    };
    let (bg, shift, span) = if wide {
        ((40usize, 90usize), 4, h + 6)
    } else {
        ((40, 26), 8, h + 8)
    };
    let mut rects: Vec<(usize, usize, usize, usize)> = positions
        .iter()
        .map(|&(r, c)| (r - 2, r + h + 1, c - 2, c + wb + 1))
        .collect();
    let right = bpl - wb + 1; // colonne + largeur = octets par ligne + 1
    rects.push((58, 58 + h + 1, right - 4, bpl - 1));
    let bottom = 193 - h;
    rects.push((bottom - 2, 191, 0, wb + 3));
    let tab = if wide { (140usize, 30usize) } else { (136, 22) };
    rects.push((tab.0 - 2, tab.0 + h + 1, tab.1 - 2, tab.1 + wb + 1));
    // x démesuré : une colonne mal refusée déborderait au début de la ligne
    // suivante.
    rects.push((78, 78 + h + 2, 0, wb + 3));
    rects.push((bg.0 - 2, bg.0 + span + h + 1, bg.1 - 2, bg.1 + wb + 1));
    let call = |n: usize, x: usize, y: usize, f: usize, slot: Option<u8>| match (ext, slot) {
        (false, None) => format!("CALL b,{n},{x},{y},{f}"),
        (false, Some(t)) => format!("CALL b,{n},{x},{y},{f},{t}"),
        (true, None) => format!("sprite {n},{x},{y},{f}"),
        (true, Some(t)) => format!("spritef {t},{n},{x},{y},{f}"),
    };
    let restore = if ext { "efface 0" } else { "CALL b,0" };
    let mut extra = Vec::new();
    let mut line = last + 10;
    let mut push = |t: String| {
        extra.push(format!("{line} {t}"));
        line += 10;
    };
    push("LET s=((PEEK 23160) BAND 31)+1: LET s=s*16384".into());
    for &(r0, r1, k0, k1) in &rects {
        let addr = match mode {
            1 => "s+(y BAND 192)*32+(y BAND 7)*256+(y BAND 56)*4+x".to_owned(),
            _ => format!("s+y*{bpl}+x"),
        };
        push(format!(
            "FOR y={r0} TO {r1}: FOR x={k0} TO {k1}: POKE {addr},{}+{}*(x BAND 1): NEXT x: NEXT y",
            FILL.0,
            FILL.1 - FILL.0
        ));
        match mode {
            1 => push(format!(
                "FOR y={} TO {}: FOR x={k0} TO {k1}: POKE s+6144+y*32+x,{FILL_ATTR}: NEXT x: NEXT y",
                r0 / 8,
                r1 / 8
            )),
            2 => push(format!(
                "FOR y={r0} TO {r1}: FOR x={k0} TO {k1}: POKE s+8192+y*32+x,{FILL_ATTR}: NEXT x: NEXT y"
            )),
            _ => {}
        }
    }
    for (f, &(r, c)) in positions.iter().enumerate() {
        push(call(0, ppb * c, r, f, None));
    }
    push(call(0, ppb * right, 60, 0, None));
    push(call(0, ppb, bottom, 0, None));
    push(call(0, ppb * (bpl + 5), 80, 0, None));
    push(call(5, ppb * tab.1, tab.0, 0, None));
    push(call(0, ppb * tab.1, tab.0, 7, None));
    push(call(0, ppb * bg.1, bg.0, 0, None));
    push(call(0, ppb * bg.1, bg.0 + shift, 1, Some(0)));
    push(restore.into());
    push(restore.into());
    push(call(0, ppb * bg.1, bg.0 + span, 1, Some(0)));
    extra.push(format!("{line} GO TO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &program).map_err(|e| e.to_string())?;
    let procs: &[&str] = if ext {
        &sprite_formats::basic::sam::PROCEDURES
    } else {
        &[]
    };
    let tokens = sam_basic::tokenize(&program, procs).map_err(|e| e.to_string())?;
    let first: u16 = program
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(10);
    let disk =
        std::path::absolute(dir.join(format!("verif-{tag}.mgt"))).map_err(|e| e.to_string())?;
    std::fs::write(
        &disk,
        sam_basic::mgt("auto", &tokens, Some(first)).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    // Modèle : bitmap, attributs, puis CLUT telle que l'enregistre SaveSSX.
    let mut bitmap = vec![0u8; bmp_len];
    let mut attrs = vec![0u8; attr_len];
    let mut fixed = vec![false; bmp_len + attr_len];
    for &(r0, r1, k0, k1) in &rects {
        for r in r0..=r1 {
            for c in k0..=k1 {
                let a = bitmap_at(mode, r, c);
                bitmap[a] = if c % 2 == 0 { FILL.0 } else { FILL.1 };
                fixed[a] = true;
                let at = match mode {
                    1 => Some((r / 8) * 32 + c),
                    2 => Some(a),
                    _ => None,
                };
                if let Some(at) = at {
                    attrs[at] = FILL_ATTR;
                    fixed[bmp_len + at] = true;
                }
            }
        }
    }
    let draws = [
        (0usize, positions[0]),
        (1, positions[1]),
        (0, bg),
        (1, (bg.0 + span, bg.1)),
    ];
    let mut touched_b = bitmap.clone();
    let mut touched_a = attrs.clone();
    for &(f, (r, c)) in &draws {
        apply(
            mode,
            (&mut touched_b, &mut touched_a),
            &frames[f],
            (wb, h),
            (r, c),
        );
    }
    let (_, profile) = find_mode("sam-coupe", &format!("sw-mode{mode}")).ok_or("profil absent")?;
    let codes: Vec<u8> = ColorContext::for_sprite(profile, &project, &project.sheets[0].sprites[0])
        .codes
        .iter()
        .map(|c| (c.0 & 0x7F) as u8)
        .collect();
    let clut: Vec<u8> = if mode == 3 {
        vec![codes[0], codes[2], codes[1], codes[3]]
    } else {
        codes.iter().take(16).copied().collect()
    };

    // SimCoupe : HOME jetable, BOOT, captures SSX périodiques.
    let home = dir.join(format!("home-{tag}"));
    let outdir = dir.join(format!("out-{tag}"));
    let _ = std::fs::remove_dir_all(&outdir); // absence permise
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
    let mut child = on_display("simcoupe")?
        .env("HOME", &home)
        .args([
            "-firstrun",
            "0",
            "-visiblearea",
            "0",
            "-smooth",
            "0",
            "-outpath",
        ])
        .arg(&outdir)
        .args(["-fkeys", "F8=SaveSSX,F10=ExitApp", "-disk1"])
        .arg(&disk)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(5));
    let typed = send_keys(dir, &["Return", "b", "o", "o", "t", "Return"]);
    let started = Instant::now();
    let mut result: Result<Measure, String> = Err("aucune capture SSX".into());
    let mut taken = 0;
    while typed.is_ok() && started.elapsed() < Duration::from_secs(300) {
        sleep(Duration::from_secs(10));
        if send_keys(dir, &["F8"]).is_err() {
            continue;
        }
        sleep(Duration::from_secs(1));
        let path = outdir.join(format!("simc{taken:04}.ssx"));
        let Ok(ssx) = std::fs::read(&path) else {
            continue;
        };
        taken += 1;
        // Fond hors des zones : octet majoritaire (bitmap, attributs).
        let major = |s: &[u8], fixed: &[bool]| {
            let mut n = [0usize; 256];
            for (b, f) in s.iter().zip(fixed) {
                if !f {
                    n[usize::from(*b)] += 1;
                }
            }
            (0..256).max_by_key(|&i| n[i]).unwrap_or(0) as u8
        };
        let mut want_b = touched_b.clone();
        let mut want_a = touched_a.clone();
        if ssx.len() >= bmp_len + attr_len {
            let mb = major(&ssx[..bmp_len], &fixed[..bmp_len]);
            let ma = major(&ssx[bmp_len..bmp_len + attr_len], &fixed[bmp_len..]);
            // Les affichages sont tous dans les zones témoins.
            for (i, b) in want_b.iter_mut().enumerate() {
                if !fixed[i] {
                    *b = mb;
                }
            }
            for (i, a) in want_a.iter_mut().enumerate() {
                if !fixed[bmp_len + i] {
                    *a = ma;
                }
            }
        }
        let mut want = want_b;
        want.extend(want_a);
        want.extend(&clut);
        let diff =
            ssx.iter().zip(&want).filter(|(a, b)| a != b).count() + ssx.len().abs_diff(want.len());
        let first = ssx
            .iter()
            .zip(&want)
            .position(|(a, b)| a != b)
            .map(|i| (i, want[i], ssx[i]));
        result = Ok((diff, first, ssx.len()));
        if diff == 0 {
            break;
        }
    }
    let _ = send_keys(dir, &["F10"]); // fermeture : arrêt forcé ensuite
    sleep(Duration::from_secs(1));
    let _ = child.kill(); // déjà terminé : erreur sans conséquence
    let _ = child.wait();
    typed?;
    let (diff, first, len) = result?;
    let mut details = vec![format!(
        "{id} MODE {mode}{} : frames 0 et 1 en (ligne, octet) {positions:?}, appels hors écran (droite, bas, x démesuré) et hors table, fond sauvé et restauré deux fois en {bg:?} ; mémoire SSX ({len} octets) ↔ modèle : {diff} octet(s) différent(s) après {} s",
        if decimal { " (DATA décimales)" } else { "" },
        started.elapsed().as_secs()
    )];
    if let Some((i, w, g)) = first {
        details.push(format!(
            "  premier écart à l'octet {i} : attendu {w:02X}, lu {g:02X}"
        ));
    }
    Ok((diff == 0, details))
}

/// Exécute la vérification des exports SAM BASIC.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("simcoupe") {
        return Err("outil manquant : simcoupe".into());
    }
    let dir = work_dir("sam-basic")?;
    let mut ok = true;
    let mut details = vec![
        "émulateur : SimCoupe (ROM 3.0, SAMDOS intégré, HOME jetable) ; disquette .mgt tokenisée par l'éditeur".to_owned(),
    ];
    for (mode, id, decimal) in [
        (4, "sam-basic", false),
        (4, "sam-basic-ext", false),
        (3, "sam-basic", false),
        (2, "sam-basic", false),
        (1, "sam-basic", false),
        (1, "sam-basic-ext", true),
    ] {
        match run_case(&dir, mode, id, decimal) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{id} MODE {mode} : erreur : {e}"));
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "sam-basic",
        ok,
        details,
    })
}
