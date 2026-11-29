//! Vérification des exports Applesoft de l'Apple //e (`a2-basic`, famille
//! A, et `a2-basic-ext`, famille B) dans **MAME** (pilote `apple2e`, slots
//! 4 et 6 vides : la machine démarre sur l'invite de l'Applesoft).
//!
//! Le programme exporté (sans exemple) est complété : son `END` devient un
//! saut vers des lignes ajoutées qui remplissent un fond à motif (`POKE`)
//! autour de deux positions, affichent la frame 0 puis la frame 1
//! (`CALL 24576` ou `&`), appellent la routine hors de l'écran, hors
//! table et avec un x démesuré (zones témoins), sauvent et restaurent le
//! fond (frame 0 affichée, frame 1 sauvée par-dessus, deux restaurations,
//! frame 1 sauvée plus bas et laissée), puis écrivent un témoin de fin en
//! `$0300` et bouclent. Le
//! texte est **saisi** par le clavier naturel de MAME
//! (`natkeyboard:post`), comme un utilisateur le collerait, suivi de
//! `RUN` ; le script Lua attend le témoin, prend la capture native
//! (560×192) et quitte. Modèles : haute résolution rendue par la copie de
//! l'algorithme NTSC de MAME (`ntsc_render_row`), basse et double basse
//! résolution par blocs (`NTSC_PALETTE`), comparés **exactement** à
//! l'écran entier.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, SpriteRef, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::apple2::{encode_frame, encode_lores};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::apple2::{
    NTSC_PALETTE, hgr_line_address, ntsc_render_row, text_row_address,
};
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::{Command, Stdio};

/// Script Lua : saisie du programme touche par touche, attente du
/// témoin `$0300 = 123`.
const RUN_LUA: &str = r#"-- sprite-verify : saisie d'un programme Applesoft, touche par touche.
-- Le clavier de l'Apple //e ne retient qu'une touche (bit 7 de $C000 tant
-- que le programme ne l'a pas lue en touchant $C010) : une touche envoyée
-- avant la lecture de la précédente l'écraserait. On n'envoie donc la
-- touche suivante qu'une fois la file vide et le bit 7 retombé.
local f = assert(io.open(os.getenv("A2_BAS"), "r")); local text = f:read("*a"); f:close()
text = text .. "RUN\n"
B = B or { step = 0, i = 1, t = 0 }
local kb = manager.machine.natkeyboard
local mem = manager.machine.devices[":maincpu"].spaces["program"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if B.step == 0 and t >= 3 then
    B.step = 1
  elseif B.step == 1 then
    if not kb.is_posting and (mem:read_u8(0xC000) & 0x80) == 0 then
      if B.i > #text then B.step = 2 else
        kb:post(text:sub(B.i, B.i)); B.i = B.i + 1
      end
    end
  elseif B.step == 2 and mem:read_u8(0x300) == 123 then
    B.step = 3; B.t = t
  elseif B.step == 3 and t >= B.t + 0.5 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  elseif t >= 3000 then
    print("délai dépassé"); manager.machine:exit()
  end
end)
"#;

/// Octets de fond (colonnes paires, impaires) en haute résolution ; fond
/// des basses résolutions (principale, auxiliaire).
const HGR_FILL: (u8, u8) = (0xAA, 0xD5);
const LORES_FILL: (u8, u8) = (0x5A, 0x3C);

/// Un cas : exporteur et mode.
fn run_case(
    dir: &Path,
    roms: &Path,
    id: &str,
    mode_id: &str,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let amp = id == "a2-basic-ext";
    let hgr = mode_id == "sw-hgr";
    let double = mode_id == "sw-dlgr";
    let tag = format!(
        "{}-{}",
        if amp { "b" } else { "a" },
        mode_id.trim_start_matches("sw-")
    );
    let (_, mode) = find_mode("apple2e", mode_id).ok_or("profil absent")?;
    let mut project: Project = if hgr {
        crate::apple2::test_project()?
    } else {
        crate::apple2::lores_project(mode_id)?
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

    // Géométrie : colonnes (octets de la mémoire principale) et lignes (ou
    // rangées) du sprite ; positions (ligne ou rangée, colonne).
    let codes = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]).codes;
    let frames: Vec<Vec<u8>> = project.sheets[0].sprites[0].animations[0]
        .frames
        .iter()
        .map(|f| {
            if hgr {
                encode_frame(f, &codes, mode.transparency)
            } else {
                encode_lores(f, double, mode.transparency)
            }
        })
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let (w, h) = if hgr {
        (2 * size.width / 7, size.height)
    } else if double {
        (size.width / 2, size.height.div_ceil(2))
    } else {
        (size.width, size.height.div_ceil(2))
    };
    let positions: [(u32, u32); 2] = if hgr {
        [(20, 4), (101, 20)]
    } else {
        [(3, 4), (13, 20)]
    };
    // Rectangles remplis : positions, puis témoins des appels hors écran
    // (à droite, en bas).
    let (rows, cols) = if hgr { (192, 40) } else { (24, 40) };
    let pad = if hgr { 2 } else { 1 };
    let mut rects: Vec<(u32, u32, u32, u32)> = positions
        .iter()
        .map(|&(r, c)| (r - pad, r + h + pad - 1, c - 2, c + w + 1))
        .collect();
    let right = cols - w + 2;
    let (r_mid, r_low) = if hgr { (60, 186) } else { (8, 22) };
    rects.push((r_mid, (r_mid + h).min(rows - 1), right - 4, cols - 1));
    rects.push((r_low, rows - 1, 0, w + 1));
    // Témoins des appels hors table (sprite 5, frame 7) et d'un x démesuré
    // (au-delà de 255 colonnes : 896 points en haute résolution, qui
    // donnerait la colonne 0 si le doublement débordait).
    let (r_tab, c_tab) = if hgr { (140, 10) } else { (17, 30) };
    rects.push((r_tab - pad, r_tab + h + pad - 1, c_tab - 2, c_tab + w + 1));
    let r_big = if hgr { 40 } else { 8 };
    rects.push((r_big, r_big + h, 0, w + 1));
    // Zone du fond : frame 0 affichée en (bg), frame 1 sauvée par-dessus
    // un peu plus bas, restaurée deux fois (la seconde ne fait rien), puis
    // frame 1 sauvée `span` plus bas et laissée.
    let (bg, shift, span) = if hgr {
        ((120, 28), 4, h + 6)
    } else {
        ((2, 14), 1, h + 2)
    };
    rects.push((
        bg.0 - pad,
        bg.0 + span + h + pad - 1,
        bg.1 - 2,
        bg.1 + w + 1,
    ));
    // Coordonnées des appels : x en points logiques (haute résolution) ou
    // en blocs ; y en lignes ou en blocs.
    let to_x = |c: u32| {
        if hgr {
            c / 2 * 7
        } else if double {
            2 * c
        } else {
            c
        }
    };
    let to_y = |r: u32| if hgr { r } else { 2 * r };
    // Affichage du sprite `n` (tampon 255 : sans sauvegarde du fond).
    let call = |n: u32, x: u32, y: u32, f: u32, slot: u8| {
        if amp {
            if slot == 255 {
                format!("& {n},{x},{y},{f}")
            } else {
                format!("& {n},{x},{y},{f},{slot}")
            }
        } else {
            format!(
                "POKE 24582,{n} : POKE 24583,{} : POKE 24584,{} : POKE 24585,{y} : POKE 24586,{f} : POKE 24587,{slot} : CALL 24576",
                x % 256,
                x / 256
            )
        }
    };
    let show = |x: u32, y: u32, f: u32| call(0, x, y, f, 255);
    let restore = if amp {
        "& 0".to_owned()
    } else {
        "POKE 24587,0 : CALL 24579".to_owned()
    };
    let addr = if hgr {
        "B = 8192 + 1024 * (Y - 8 * INT (Y / 8)) + 128 * (INT (Y / 8) - 8 * INT (Y / 64)) + 40 * INT (Y / 64)"
    } else {
        "B = 1024 + 128 * (Y - 8 * INT (Y / 8)) + 40 * INT (Y / 8)"
    };
    let mut extra = Vec::new();
    let mut line = last + 10;
    let mut push = |t: String| {
        extra.push(format!("{line} {t}"));
        line += 10;
    };
    for &(r0, r1, k0, k1) in &rects {
        if hgr {
            push(format!(
                "FOR Y = {r0} TO {r1} : {addr} : FOR X = {k0} TO {k1} : POKE B + X,{} + {} * (X - 2 * INT (X / 2)) : NEXT X,Y",
                HGR_FILL.0,
                i32::from(HGR_FILL.1) - i32::from(HGR_FILL.0)
            ));
        } else {
            push(format!(
                "FOR Y = {r0} TO {r1} : {addr} : FOR X = {k0} TO {k1} : POKE B + X,{} : NEXT X,Y",
                LORES_FILL.0
            ));
            if double {
                push(format!(
                    "POKE 49153,0 : POKE 49237,0 : FOR Y = {r0} TO {r1} : {addr} : FOR X = {k0} TO {k1} : POKE B + X,{} : NEXT X,Y : POKE 49236,0 : POKE 49152,0",
                    LORES_FILL.1
                ));
            }
        }
    }
    for (f, &(r, c)) in positions.iter().enumerate() {
        push(show(to_x(c), to_y(r), f as u32));
    }
    push(show(to_x(right), to_y(r_mid), 0));
    push(show(0, to_y(r_low), 0));
    push(call(5, to_x(c_tab), to_y(r_tab), 0, 255));
    push(show(to_x(c_tab), to_y(r_tab), 7));
    push(show(if hgr { 896 } else { 300 }, to_y(r_big), 0));
    push(show(to_x(bg.1), to_y(bg.0), 0));
    push(call(0, to_x(bg.1), to_y(bg.0 + shift), 1, 0));
    push(restore.clone());
    push(restore);
    push(call(0, to_x(bg.1), to_y(bg.0 + span), 1, 0));
    push("POKE 768,123".into());
    extra.push(format!("{line} GOTO {line}"));
    let program = format!("{text}{}\n", extra.join("\n"));
    let bas =
        std::path::absolute(dir.join(format!("verif-{tag}.bas"))).map_err(|e| e.to_string())?;
    std::fs::write(&bas, &program).map_err(|e| e.to_string())?;

    // Modèle de la mémoire écran.
    let mut main = vec![0u8; 8192];
    let mut aux = vec![0u8; 1024];
    let at = |r: u32, c: u32| -> usize {
        if hgr {
            (hgr_line_address(r) - 0x2000 + c) as usize
        } else {
            (text_row_address(r) - 0x400 + c) as usize
        }
    };
    for &(r0, r1, k0, k1) in &rects {
        for r in r0..=r1 {
            for c in k0..=k1 {
                if hgr {
                    main[at(r, c)] = if c % 2 == 0 { HGR_FILL.0 } else { HGR_FILL.1 };
                } else {
                    main[at(r, c)] = LORES_FILL.0;
                    if double {
                        aux[at(r, c)] = LORES_FILL.1;
                    }
                }
            }
        }
    }
    let draws = [
        (0, positions[0]),
        (1, positions[1]),
        (0, bg),
        (1, (bg.0 + span, bg.1)),
    ];
    for &(f, (r0, c0)) in &draws {
        let wu = w as usize;
        let per_row = frames[f].len() / h as usize;
        for (r, row) in frames[f].chunks_exact(per_row).enumerate() {
            let base = at(r0 + r as u32, c0);
            let apply = |mem: &mut Vec<u8>, plane: &[u8]| {
                for k in 0..wu {
                    mem[base + k] = (mem[base + k] & plane[k]) | plane[wu + k];
                }
            };
            if double {
                apply(&mut aux, &row[..2 * wu]);
                apply(&mut main, &row[2 * wu..]);
            } else {
                apply(&mut main, row);
            }
        }
    }

    // MAME : saisie, exécution, capture.
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let cap = run.join("snap/apple2e/0000.png");
    // Capture d'une exécution précédente : effacée (absence permise).
    let _ = std::fs::remove_file(&cap);
    let status = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "900", "mame", "apple2e", "-sl4", "", "-sl6", ""])
        .args(["-noreadconfig", "-rompath"])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(run.join("cfg"))
        .arg("-nvram_directory")
        .arg(run.join("nvram"))
        .arg("-snapshot_directory")
        .arg(run.join("snap"))
        .arg("-homepath")
        .arg(run.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
        ])
        .arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("A2_BAS", &bas)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (560, 192) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de 560×192",
            img.size.width, img.size.height
        ));
    }
    let (mut mismatches, mut first) = (0, None);
    if hgr {
        for y in 0..192u32 {
            let a = (hgr_line_address(y) - 0x2000) as usize;
            let row = ntsc_render_row(&main[a..a + 40]);
            for (x, &i) in row.iter().enumerate() {
                let c = NTSC_PALETTE[i as usize];
                let got = img.get(x as u32, y).map(|p| (p.r, p.g, p.b));
                if got != Some((c.r, c.g, c.b)) {
                    mismatches += 1;
                    first.get_or_insert((x as u32, y, got));
                }
            }
        }
    } else {
        for b in 0..48u32 {
            let (tr, shift) = (b / 2, 4 * (b % 2));
            for col in 0..40u32 {
                let a = (text_row_address(tr) - 0x400 + col) as usize;
                let nib = |m: &[u8]| (m[a] >> shift) & 0x0F;
                let cols: Vec<u8> = if double {
                    let ca = nib(&aux);
                    let ca = (ca << 1 | ca >> 3) & 0x0F;
                    [vec![ca; 7], vec![nib(&main); 7]].concat()
                } else {
                    vec![nib(&main); 14]
                };
                for (k, &ci) in cols.iter().enumerate() {
                    let want = NTSC_PALETTE[ci as usize];
                    for dy in 0..4 {
                        let (x, y) = (col * 14 + k as u32, 4 * b + dy);
                        let got = img.get(x, y).map(|p| (p.r, p.g, p.b));
                        if got != Some((want.r, want.g, want.b)) {
                            mismatches += 1;
                            first.get_or_insert((x, y, got));
                        }
                    }
                }
            }
        }
    }
    let mut details = vec![format!(
        "{id} {mode_id}{} : frames 0 et 1 en (ligne ou rangée, colonne) {positions:?}, appels hors écran, hors table et x démesuré, fond sauvé et restauré deux fois en {bg:?} ; écran MAME ↔ modèle (560×192) : {mismatches} point(s) différent(s)",
        if decimal { " (DATA décimales)" } else { "" }
    )];
    if let Some(f) = first {
        details.push(format!("  premier écart (x, y, capturé) : {f:?}"));
    }
    Ok((mismatches == 0, details))
}

/// Exécute la vérification des exports Applesoft.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let dir = work_dir("a2-basic")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/apple2");
    let roms =
        std::path::absolute(crate::apple2::prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let mut ok = true;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version} (apple2e, slots 4 et 6 vides, saisie par le clavier naturel)"
    )];
    for id in ["a2-basic", "a2-basic-ext"] {
        for mode_id in ["sw-hgr", "sw-lgr", "sw-dlgr"] {
            // Un cas en DATA décimales : famille B, double basse résolution.
            let decimal = id == "a2-basic-ext" && mode_id == "sw-dlgr";
            match run_case(&dir, &roms, id, mode_id, decimal) {
                Ok((good, d)) => {
                    ok &= good;
                    details.extend(d);
                }
                Err(e) => {
                    ok = false;
                    details.push(format!("{id} {mode_id} : erreur : {e}"));
                }
            }
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "a2-basic",
        ok,
        details,
    })
}
