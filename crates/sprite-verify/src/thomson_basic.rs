//! Vérification de l'export BASIC 1.0 Thomson (`thomson-basic`) dans
//! **dcmoto** (wine, Xephyr isolé, pilotage à la souris), sur MO5, TO8
//! (attributs, bitmap 4, bitmap 16) et TO9.
//!
//! Le programme exporté (sans exemple) est complété : son `END` devient un
//! saut vers des lignes ajoutées qui remplissent tout l'écran d'un fond
//! connu (`POKE` dans les banques forme puis couleur, choisies par le bit 0
//! de `$A7C0` ou `$E7C3`), affichent la frame 0 puis la frame 1,
//! appellent la routine hors de l'écran (à droite, en bas, x démesuré) et
//! hors table (sprite 5, frame 7) sur des zones témoins, sauvent et
//! restaurent le fond (frame 0, frame 1 sauvée un peu plus bas, deux
//! restaurations, frame 1 sauvée plus bas et laissée), puis bouclent. Le
//! texte est **tapé par dcmoto** (Fichier, Simuler le clavier, depuis le
//! presse-papiers de l'affichage isolé) après le démarrage à froid et, sur
//! TO8 et TO9, la touche du menu qui lance le BASIC 1.0. L'écran est capturé
//! toutes les 10 s et comparé au modèle (rendu comme dans
//! [`crate::thomson`]) jusqu'à l'égalité ou au délai, sur tout l'écran.

use crate::thomson::{DRIVER_PY, Env, draw, fill, find_dcmoto, pixel, setup, test_project};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Rgba8, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::thomson::{Format, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::thomson::{EF9369, PALETTE16};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Tient le presse-papiers de `$DISPLAY` (contenu d'un fichier) quelques
/// secondes, le temps que dcmoto le lise.
const CLIP_PY: &str = r#"import sys, time, tkinter
r = tkinter.Tk(); r.withdraw()
r.clipboard_clear(); r.clipboard_append(open(sys.argv[1], newline='').read()); r.update()
end = time.time() + float(sys.argv[2])
while time.time() < end:
    r.update(); time.sleep(0.05)
"#;

/// Cas : machine, mode, machine dcmoto, touche du menu (BASIC 1.0), DATA
/// décimales.
const CASES: [(&str, &str, &str, Option<&str>, bool); 6] = [
    ("thomson-mo5", "sw-attr8x1", "mo5", None, false),
    ("thomson-to8", "sw-attr8x1", "to8", Some("2"), false),
    ("thomson-to8", "sw-bitmap4", "to8", Some("2"), false),
    ("thomson-to8", "sw-bitmap16", "to8", Some("2"), false),
    ("thomson-to9", "sw-attr8x1", "to9", Some("4"), false),
    ("thomson-mo5", "sw-attr8x1", "mo5", None, true),
];

/// Mesure d'une capture : pixels différents, premier écart (x, y, attendu,
/// capturé).
type Measure = (usize, Option<(usize, usize, Rgba8, Rgba8)>);

/// Fait taper `text` par dcmoto (presse-papiers, mode `fast` ou `slow`).
fn type_text(env: &Env, dir: &Path, text: &str, mode: &str) -> Result<(), String> {
    let file = dir.join("clip.txt");
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    let script = dir.join("clip.py");
    std::fs::write(&script, CLIP_PY).map_err(|e| e.to_string())?;
    let mut holder = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .arg(&file)
        .arg("20")
        .env("DISPLAY", env.display)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    sleep(Duration::from_secs(1));
    let driven = env.drive(&["simkb", mode]);
    sleep(Duration::from_secs(2));
    let _ = holder.kill(); // déjà terminé : erreur sans conséquence
    let _ = holder.wait();
    driven
}

fn run_case(
    env: &Env,
    dir: &Path,
    case: (&str, &str, &str, Option<&str>, bool),
) -> Result<(bool, Vec<String>), String> {
    let (machine, mode_id, dcm, key, decimal) = case;
    let (format, _, _) = setup(machine, mode_id);
    let tag = format!(
        "{dcm}-{}{}",
        mode_id.trim_start_matches("sw-"),
        if decimal { "-dec" } else { "" }
    );
    let mut project = test_project(machine, mode_id)?;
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
    let files = run_export_with(&project, "thomson-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("END"))
        .ok_or("ligne END introuvable")?;
    let number = end_line.split_whitespace().next().unwrap_or("0");
    let text = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {}\n", last + 10),
        1,
    );

    // Frames (même encodage que le bloc), géométrie en (ligne, unité).
    let anim = &project.sheets[0].sprites[0].animations[0].frames;
    let frames: Vec<Vec<u8>> = anim
        .iter()
        .map(|f| encode_frame(f, format, Transparency::Mask))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let ppu = format.pixels_per_unit() as usize;
    let (w, h) = (size.width as usize / ppu, size.height as usize);
    let positions: [(usize, usize); 2] = [(20, 2), (101, 20)];
    let (bg, shift, span) = ((40usize, 28usize), 4, h + 6);
    let mut rects: Vec<(usize, usize, usize, usize)> = positions
        .iter()
        .map(|&(r, c)| (r - 2, r + h + 1, c - 2, c + w + 1))
        .collect();
    let right = 41 - w;
    rects.push((58, 58 + h + 1, right - 4, 39));
    let bottom = 201 - h;
    rects.push((bottom - 2, 199, 0, w + 3));
    rects.push((78, 78 + h + 2, 0, w + 3)); // x démesuré : débordement éventuel
    let tab = (140usize, 10usize);
    rects.push((tab.0 - 2, tab.0 + h + 1, tab.1 - 2, tab.1 + w + 1));
    rects.push((bg.0 - 2, bg.0 + span + h + 1, bg.1 - 2, bg.1 + w + 1));
    let (ff, fc) = fill(format);
    let (bank, screen) = if machine == "thomson-mo5" {
        ("&HA7C0", 0)
    } else {
        ("&HE7C3", 16384)
    };
    let call = |n: usize, x: usize, y: usize, f: usize, slot: u8| {
        format!(
            "POKE B+4,{n}:POKE B+5,{}:POKE B+6,{}:POKE B+7,{y}:POKE B+8,{f}:POKE B+9,{slot}:EXEC B",
            x / 256,
            x % 256
        )
    };
    let mut extra = Vec::new();
    let mut line = last + 10;
    let mut push = |t: String| {
        extra.push(format!("{line} {t}"));
        line += 10;
    };
    // Tout l'écran (banques forme puis couleur) : fond connu ; les zones
    // témoins ne sont que la géométrie des appels refusés.
    for (set, value) in [("OR 1", ff), ("AND 254", fc)] {
        push(format!("POKE {bank},PEEK({bank}) {set}"));
        push(format!(
            "FOR I={screen} TO {}:POKE I,{value}:NEXT I",
            screen + 7999
        ));
    }
    push(format!("POKE {bank},PEEK({bank}) OR 1"));
    for (f, &(r, c)) in positions.iter().enumerate() {
        push(call(0, ppu * c, r, f, 255));
    }
    push(call(0, ppu * right, 60, 0, 255));
    push(call(0, ppu, bottom, 0, 255));
    push(call(0, ppu * 45, 80, 0, 255));
    push(call(5, ppu * tab.1, tab.0, 0, 255));
    push(call(0, ppu * tab.1, tab.0, 7, 255));
    push(call(0, ppu * bg.1, bg.0, 0, 255));
    push(call(0, ppu * bg.1, bg.0 + shift, 1, 0));
    push("POKE B+9,0:EXEC B+2".into());
    push("POKE B+9,0:EXEC B+2".into());
    push(call(0, ppu * bg.1, bg.0 + span, 1, 0));
    extra.push(format!("{line} GOTO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    std::fs::write(dir.join(format!("verif-{tag}.bas")), &program).map_err(|e| e.to_string())?;

    // Modèle : fond sur tout l'écran, puis les affichages (les appels
    // refusés ne doivent rien changer dans leurs zones témoins).
    let mut form = vec![ff; 8000];
    let mut colour = vec![fc; 8000];
    debug_assert!(rects.iter().all(|r| r.1 < 200 && r.3 < 40));
    let draws = [
        (0usize, positions[0]),
        (1, positions[1]),
        (0, bg),
        (1, (bg.0 + span, bg.1)),
    ];
    for &(f, (r, c)) in &draws {
        draw(
            &mut form,
            &mut colour,
            &frames[f],
            format,
            w,
            h,
            (r as u8, c as u8),
        );
    }
    let codes = &project.palettes[0].entries;
    let to8 = machine == "thomson-to8" || machine == "thomson-to9";
    let rgb = |idx: u32| -> Rgba8 {
        if to8 {
            codes
                .get(idx as usize)
                .and_then(|c| EF9369.get(c.0 as usize))
                .map_or(Rgba8::BLACK, |p| p.rgb)
        } else {
            PALETTE16.get(idx as usize).map_or(Rgba8::BLACK, |p| p.rgb)
        }
    };
    let width = 40 * ppu;

    // dcmoto : démarrage à froid, BASIC 1.0, frappe du programme, captures.
    let mut emu = env
        .wine("wine")
        .arg(&env.exe)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut driven = env
        .drive(&["wait"])
        .and_then(|()| {
            sleep(Duration::from_secs(2));
            env.drive(&["machine", dcm])
        })
        .and_then(|()| env.drive(&["coldboot"]));
    sleep(Duration::from_secs(4));
    if let (Ok(()), Some(k)) = (&driven, key) {
        // Menu : touche envoyée deux fois, caractère par caractère (le TO9
        // ignore une touche trop précoce ; une seconde frappe arrivée dans
        // le BASIC, ligne « n » seule, est sans effet).
        sleep(Duration::from_secs(4));
        driven = type_text(env, dir, k, "slow");
        sleep(Duration::from_secs(4));
        if driven.is_ok() {
            driven = type_text(env, dir, k, "slow");
        }
        sleep(Duration::from_secs(5));
    }
    if driven.is_ok() {
        driven = type_text(
            env,
            dir,
            // Entrée doublée après RUN sur TO9, qui perd parfois la dernière
            // frappe (sur MO5, une frappe en trop n'est jamais lue : la boîte
            // de simulation resterait ouverte).
            &format!(
                "\r\n{}RUN\r\n{}",
                program.replace('\n', "\r\n"),
                if dcm == "to9" { "\r\n" } else { "" }
            ),
            "fast",
        );
    }
    let started = Instant::now();
    let mut closed = false;
    let cap = dir.join(format!("capture-{tag}.png"));
    let mut result: Result<Measure, String> = Err("aucune capture".into());
    while driven.is_ok() && started.elapsed() < Duration::from_secs(600) {
        sleep(Duration::from_secs(10));
        if !closed && started.elapsed() > Duration::from_secs(60) {
            // Après la frappe : boîte de simulation fermée si elle traîne
            // (elle recouvrirait l'écran) ; son absence n'est pas une erreur.
            let _ = env.drive(&["simclose"]);
            closed = true;
        }
        let ok = Command::new("import")
            .args(["-display", env.display, "-window", "root"])
            .arg(&cap)
            .status()
            .is_ok_and(|s| s.success());
        let geometry = Command::new("xwininfo")
            .args(["-display", env.display, "-root", "-tree"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let Some((wx, wy)) = geometry
            .lines()
            .find(|l| l.contains("Emulateur de tous les ordinateurs"))
            .and_then(|l| l.split_whitespace().last())
            .and_then(|g| {
                let mut it = g.trim_start_matches('+').split('+');
                Some((
                    it.next()?.parse::<u32>().ok()?,
                    it.next()?.parse::<u32>().ok()?,
                ))
            })
        else {
            continue;
        };
        let Ok(img) = std::fs::read(&cap)
            .map_err(|e| e.to_string())
            .and_then(|b| decode_png(&b).map_err(|e| e.to_string()))
        else {
            continue;
        };
        if !ok {
            continue;
        }
        let px_w = if format == Format::Bitmap16 { 4 } else { 2 };
        let at = |x: usize, y: usize| {
            img.get(wx + 18 + px_w * x as u32 + px_w / 2, wy + 37 + 2 * y as u32)
                .unwrap_or(Rgba8::BLACK)
        };
        let (mut mismatches, mut first) = (0, None);
        for y in 0..200 {
            for x in 0..width {
                let want = rgb(pixel(&form, &colour, format, x, y));
                let got = at(x, y);
                if want.r.abs_diff(got.r) > 6
                    || want.g.abs_diff(got.g) > 6
                    || want.b.abs_diff(got.b) > 6
                {
                    mismatches += 1;
                    first.get_or_insert((x, y, want, got));
                }
            }
        }
        result = Ok((mismatches, first));
        if mismatches == 0 {
            break;
        }
    }
    env.kill();
    let _ = emu.kill(); // déjà arrêté par wineserver -k : sans conséquence
    let _ = emu.wait();
    driven?;
    let (mismatches, first) = result?;
    let mut details = vec![format!(
        "{machine} {mode_id}{} : frames 0 et 1 en (ligne, unité) {positions:?}, appels hors écran (droite, bas, x démesuré) et hors table, fond sauvé et restauré deux fois en {bg:?} ; écran dcmoto ↔ modèle ({width}×200) : {mismatches} pixel(s) différent(s) après {} s",
        if decimal { " (DATA décimales)" } else { "" },
        started.elapsed().as_secs()
    )];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, attendu, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification de l'export BASIC 1.0 Thomson.
pub fn run() -> Result<Outcome, String> {
    for tool in [
        "Xephyr",
        "wine",
        "wineserver",
        "wineboot",
        "python3",
        "import",
        "xwininfo",
    ] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let exe_src = find_dcmoto().ok_or("dcmoto introuvable (variable DCMOTO)")?;
    let dir = work_dir("thomson-basic")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/thomson");
    let emu = cache.join("dcmoto");
    std::fs::create_dir_all(&emu).map_err(|e| e.to_string())?;
    let exe = exe_src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nom de dcmoto")?
        .to_owned();
    std::fs::copy(&exe_src, emu.join(&exe)).map_err(|e| e.to_string())?;
    if let Some(ini) = exe_src
        .parent()
        .map(|p| p.join("dcmoto.ini"))
        .filter(|p| p.exists())
    {
        std::fs::copy(ini, emu.join("dcmoto.ini")).map_err(|e| e.to_string())?;
    }
    // Aucune cartouche : dcmoto démarre sur le BASIC ou le menu.
    for e in std::fs::read_dir(&emu)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
    {
        if e.path().extension().is_some_and(|x| x == "rom") {
            std::fs::remove_file(e.path()).map_err(|e| e.to_string())?;
        }
    }
    let driver = dir.join("dcm_mouse.py");
    std::fs::write(&driver, DRIVER_PY).map_err(|e| e.to_string())?;
    let display = crate::capture::display()?;
    let env = Env {
        display,
        prefix: cache.join("wineprefix"),
        emu,
        exe,
        driver,
    };
    if !env.prefix.join("system.reg").exists() {
        env.wine("wineboot")
            .arg("-i")
            .status()
            .map_err(|e| e.to_string())?;
    }
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : {} sous wine, affichage Xephyr {display} (isolé du bureau) ; programme tapé par dcmoto (Simuler le clavier)",
        exe_src.display()
    )];
    // THOMSON_BASIC_ONLY=<machine dcmoto> : un seul cas (mise au point).
    let only = std::env::var("THOMSON_BASIC_ONLY").ok();
    for case in CASES {
        if only.as_deref().is_some_and(|m| m != case.2) {
            continue;
        }
        match run_case(&env, &dir, case) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{} {} : erreur : {e}", case.0, case.1));
            }
        }
    }
    env.kill();
    details.push("TO7/70 non vérifié : BASIC sur cartouche, absente de dcmoto (même programme que le TO8 en BASIC 1.0)".into());
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "thomson-basic",
        ok,
        details,
    })
}
