//! Vérification de l'export BASIC V1.1 du DAI (`dai-basic`) dans **MAME**
//! (pilote `dai`, ROM `dai.zip` fournie par l'utilisateur, sans fenêtre).
//!
//! Le programme exporté (sans exemple, DATA hexadécimales ou décimales) est
//! complété : son `END` devient un saut vers des lignes ajoutées qui
//! affichent le sprite sans sauvegarde, puis un peu plus bas avec
//! sauvegarde du fond (tampon 0), restaurent ce fond (deux fois : la
//! seconde ne doit rien faire), l'affichent ailleurs, l'appellent hors de
//! l'image (à droite, en bas) et hors table (sprite 5, frame 7), puis
//! posent un témoin (`POKE B+6,77`) et bouclent. Un script Lua tape le
//! texte (`natkeyboard`, attente de 0,05 s émulée après chaque caractère
//! et de 1,5 s après chaque retour chariot : le BASIC perd les touches
//! frappées pendant qu'il range une ligne ; un cas en échec est repris une
//! fois, le premier échec restant dans le rapport), attend le témoin et vide la mémoire. On compare alors **octet
//! par octet** les champs de toute l'image de la liste d'affichage (créée
//! par `MODE`) au modèle, les octets de mode des lignes, les registres
//! (`COLORG`) en 4 couleurs, et le bloc chargé aux `DATA` ; la fenêtre de
//! texte ne doit porter aucun message d'erreur. Le rendu des champs par le
//! générateur graphique est vérifié par ailleurs (`sprite-verify dai`).
//! Enfin, le programme **avec** exemple est lancé : aucune erreur, bloc
//! intact, sprite affiché (ou fond restauré) au centre.

use crate::dai::{prepare_roms, test_project};
use crate::{Outcome, work_dir};
use sprite_core::Transparency;
use sprite_formats::basic::dai::{IMAGE_TOP, Resolution};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::dai::encode_frame;
use sprite_hardware::profiles::dai::layout;
use std::path::Path;
use std::process::{Command, Stdio};

/// Script Lua (MAME 0.264) : tape `$DAI_TXT` (« ~ » : attente de 1 s),
/// puis attend que l'octet `$DAI_MARK` vaille 77 (ou `$DAI_WAIT` secondes
/// sans témoin), vide la mémoire dans `$DAI_OUT` et quitte.
const RUN_LUA: &str = r#"-- sprite-verify : saisie d'un programme BASIC du DAI.
local f = assert(io.open(os.getenv("DAI_TXT"), "rb")); local text = f:read("*a"); f:close()
local mark = tonumber(os.getenv("DAI_MARK") or "")
local after = tonumber(os.getenv("DAI_WAIT") or "5")
local limit = tonumber(os.getenv("DAI_LIMIT") or "3000")
D = D or { step = 0, i = 1, wait = 4 }
local kb = manager.machine.natkeyboard
local mem = manager.machine.devices[":maincpu"].spaces["program"]
local function dump()
  local o = assert(io.open(os.getenv("DAI_OUT"), "wb"))
  for a = 0, 0xFFFF do o:write(string.char(mem:read_u8(a))) end
  o:close()
  local tf = assert(io.open(os.getenv("DAI_OUT") .. ".t", "w"))
  tf:write(string.format("%.1f %.1f", D.run or 0, manager.machine.time:as_double()))
  tf:close()
  manager.machine:exit()
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if t > limit then dump(); return end
  if D.step == 0 and t >= D.wait and not kb.is_posting then
    if D.i > #text then
      D.step = 1; D.wait = t + after; D.run = t
    else
      local c = text:sub(D.i, D.i); D.i = D.i + 1
      if c == "~" then D.wait = t + 1
      else
        kb:post(c)
        D.wait = t + (c == "\r" and 1.5 or 0.05)
      end
    end
  elseif D.step == 1 then
    if mark then
      if mem:read_u8(mark) == 77 then D.step = 2; D.wait = t + 0.5 end
    elseif t >= D.wait then dump()
    end
  elseif D.step == 2 and t >= D.wait then dump()
  end
end)
"#;

/// Modes vérifiés, avec la forme des DATA.
const CASES: [(&str, bool); 7] = [
    ("sw-352-16", false),
    ("sw-352-4", false),
    ("sw-176-16", false),
    ("sw-176-4", false),
    ("sw-88-16", false),
    ("sw-88-4", false),
    ("sw-352-16", true),
];

/// Lance MAME sur le texte `typed`, vide la mémoire dans `out`.
fn run_mame(
    dir: &Path,
    roms: &Path,
    tag: &str,
    typed: &str,
    mark: Option<u16>,
    wait: u32,
) -> Result<(Vec<u8>, f64), String> {
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let txt = std::path::absolute(run.join("saisie.txt")).map_err(|e| e.to_string())?;
    std::fs::write(&txt, typed).map_err(|e| e.to_string())?;
    let out = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let status = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "900", "mame", "dai", "-noreadconfig", "-rompath"])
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
        .env("DAI_TXT", &txt)
        .env("DAI_OUT", &out)
        .env("DAI_MARK", mark.map(|m| m.to_string()).unwrap_or_default())
        .env("DAI_WAIT", wait.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let mem = std::fs::read(&out).map_err(|e| format!("mémoire MAME absente ({e}, {status})"))?;
    if mem.len() != 0x10000 {
        return Err(format!("mémoire MAME de {} octets", mem.len()));
    }
    // Durée émulée entre la fin de la saisie (RUN) et le vidage.
    let times = std::fs::read_to_string(run.join("memoire.bin.t")).unwrap_or_default();
    let t: Vec<f64> = times
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let elapsed = if t.len() == 2 { t[1] - t[0] } else { 0.0 };
    Ok((mem, elapsed))
}

/// Lignes de caractères de la liste d'affichage (texte de la fenêtre).
fn text_lines(mem: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut a = 0xBFFFusize;
    let mut scans = 0;
    while a > 0x4000 && scans < 640 {
        let (m, c) = (mem[a], mem[a - 1]);
        let fields = [11, 22, 44, 66][usize::from(m >> 4 & 3)];
        let len = if c & 0x40 == 0 { 4 } else { 2 + 2 * fields };
        if c & 0x40 != 0 && m & 0x40 != 0 {
            let s: String = (0..fields)
                .map(|k| mem[a - 2 - 2 * k])
                .map(|b| {
                    if (32..127).contains(&b) {
                        b as char
                    } else {
                        ' '
                    }
                })
                .collect();
            lines.push(s.trim().to_owned());
        }
        scans += 2 * (usize::from(m & 15) + 1);
        a -= len;
    }
    lines
}

/// Messages d'erreur du BASIC ou du programme dans la fenêtre de texte.
fn errors(mem: &[u8]) -> Vec<String> {
    text_lines(mem)
        .into_iter()
        .filter(|l| {
            [
                "ERROR", "INVALID", "ERREUR", "TROP", "STOP", "COMPLEX", "MISMATCH", "RANGE",
                "WITHOUT",
            ]
            .iter()
            .any(|w| l.contains(w))
        })
        .collect()
}

/// Champs (haut, bas) de toute l'image, ligne par ligne.
fn image(mem: &[u8], res: Resolution) -> Vec<(u8, u8)> {
    let (fields, bpl) = (res.fields() as usize, res.bytes_per_line() as usize);
    let mut out = Vec::with_capacity(fields * res.lines() as usize);
    for y in 0..res.lines() as usize {
        let l = usize::from(IMAGE_TOP) - y * bpl;
        for i in 0..fields {
            out.push((mem[l - 2 - 2 * i], mem[l - 3 - 2 * i]));
        }
    }
    out
}

/// Octets du bloc relus dans les `DATA` hexadécimales du programme.
fn data_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.split_once(" DATA \"").map(|(_, r)| r)
            && let Some((hex, _)) = rest.split_once('"')
        {
            out.extend(
                (0..hex.len() / 2)
                    .filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()),
            );
        } else if let Some((_, rest)) = line.split_once(" DATA ") {
            let v: Vec<u16> = rest.split(',').filter_map(|x| x.parse().ok()).collect();
            if v.len() > 2 {
                out.extend(v[1..v.len() - 1].iter().map(|&b| b as u8));
            }
        }
    }
    out
}

/// Écrit le sprite `frame` (3 octets par champ) dans le modèle.
fn draw(
    screen: &mut [(u8, u8)],
    fields: usize,
    frame: &[u8],
    (w, h): (usize, usize),
    (y0, f0): (usize, usize),
) {
    let mut i = 0;
    for row in 0..h {
        for c in 0..w {
            let (m, hi, lo) = (frame[i], frame[i + 1], frame[i + 2]);
            i += 3;
            let k = (y0 + row) * fields + f0 + c;
            let (sh, sl) = screen[k];
            screen[k] = ((sh & m) | hi, (sl & m) | lo);
        }
    }
}

fn call(sprite: u32, x: u32, y: u32, frame: u32, slot: u32) -> String {
    format!(
        "POKE B+6,{sprite}:POKE B+7,{}:POKE B+8,{}:POKE B+9,{y}:POKE B+10,{frame}:POKE B+11,{slot}:CALLM B",
        x / 256,
        x % 256
    )
}

fn run_case(
    dir: &Path,
    roms: &Path,
    mode_id: &str,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let res = Resolution::from_fields(l.fields).ok_or("résolution sans MODE")?;
    let tag = format!(
        "{}{}",
        mode_id.trim_start_matches("sw-"),
        if decimal { "-dec" } else { "" }
    );
    let project = test_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let frame = encode_frame(
        &project.sheets[0].sprites[0].animations[0].frames[0],
        l.sixteen,
        Transparency::Mask,
    )
    .map_err(|e| e.to_string())?;
    let (w, h) = (size.width as usize / 8, size.height as usize);
    let fields = res.fields() as usize;
    let lines = res.lines() as usize;
    let data = if decimal { "data=decimal" } else { "data=hex" };
    let options = ExportOptions::parse(vec!["exemple=non", data]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "dai-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let base = res.org();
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
    let mut prog = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {}\n", last + 10),
        1,
    );

    // Lignes de test et modèle.
    let p1 = (10usize, 2usize);
    let p2 = (13usize, 3usize);
    let p3 = (lines / 2, fields / 2);
    let mut tests = vec![
        call(0, 8 * p1.1 as u32 + 5, p1.0 as u32, 0, 255),
        call(0, 8 * p2.1 as u32, p2.0 as u32, 0, 0),
        "POKE B+11,0:CALLM B+3".to_owned(),
        "POKE B+11,0:CALLM B+3".to_owned(),
        call(0, 8 * p3.1 as u32 + 7, p3.0 as u32, 0, 255),
        call(0, 8 * (fields as u32 - 1), 30, 0, 255),
        call(0, 16, (lines - h + 1) as u32, 0, 255),
        call(5, 16, 2, 0, 255),
        call(0, 16, 2, 7, 255),
        "POKE B+6,77".to_owned(),
    ];
    let n0 = last + 10;
    let stop = n0 + 10 * tests.len() as u32;
    tests.push(format!("GOTO {stop}"));
    for (i, t) in tests.iter().enumerate() {
        prog.push_str(&format!("{} {t}\n", n0 + 10 * i as u32));
    }
    std::fs::write(dir.join(format!("{tag}.bas")), &prog).map_err(|e| e.to_string())?;
    let typed = format!("~ {}RUN\r", prog.replace('\n', "\r"));
    let (mem, elapsed) = run_mame(dir, roms, &tag, &typed, Some(base + 6), 20)?;
    std::fs::write(dir.join(format!("{tag}.mem")), &mem).map_err(|e| e.to_string())?;

    let mut details = vec![format!(
        "{mode_id} (MODE {}) : sprite {}×{} ; DATA {} ; B = {base} ; RUN → témoin : {elapsed:.1} s émulées",
        res.mode_number(l.sixteen),
        size.width,
        size.height,
        if decimal {
            "décimales"
        } else {
            "hexadécimales"
        }
    )];
    let mut ok = true;
    let errs = errors(&mem);
    if !errs.is_empty() || mem[usize::from(base) + 6] != 77 {
        ok = false;
        details.push(format!(
            "  programme interrompu (témoin {}) : {:?}",
            mem[usize::from(base) + 6],
            errs
        ));
    }
    // Octets de mode des lignes de l'image et registres.
    let mode_byte = (if l.sixteen { 0x80 } else { 0 }) | (l.mode_byte() & 0x30) | l.repeat;
    let bad_modes = (0..lines)
        .filter(|y| mem[usize::from(IMAGE_TOP) - y * res.bytes_per_line() as usize] != mode_byte)
        .count();
    details.push(format!(
        "  octets de mode (&{mode_byte:02X}) : {bad_modes} ligne(s) différente(s) sur {lines}"
    ));
    ok &= bad_modes == 0;
    if !l.sixteen {
        let ctx = sprite_hardware::ColorContext::for_sprite(
            sprite_hardware::find_mode("dai", mode_id)
                .ok_or("profil absent")?
                .1,
            &project,
            &project.sheets[0].sprites[0],
        );
        let regs: Vec<u8> = (0..4).map(|r| mem[0xBFFE - 4 * r] & 0x3F).collect();
        let want: Vec<u8> = (0..4)
            .map(|r| (r as u8) << 4 | (ctx.codes[r].0 & 15) as u8)
            .collect();
        details.push(format!(
            "  registres (contrôle & 3F) : {regs:02X?}, attendus {want:02X?}"
        ));
        ok &= regs == want;
    }
    // Bloc chargé.
    let block = data_bytes(&text);
    let start = usize::from(base) + res.code().len() - block.len();
    let got = &mem[start..start + block.len()];
    let code_at = block.len() - res.code().len();
    // Variables du préambule (paramètres, adresses de travail) exclues.
    let differs = (0..block.len())
        .filter(|&i| !(code_at + 6..code_at + 12).contains(&i))
        .filter(|&i| !(code_at + 19..code_at + 26).contains(&i))
        .filter(|&i| got[i] != block[i])
        .count();
    details.push(format!(
        "  bloc relu ({} octets en {start}) : {differs} octet(s) différent(s)",
        block.len()
    ));
    ok &= differs == 0;
    // Image.
    let screen = image(&mem, res);
    let fill = screen[0];
    let mut model = vec![fill; fields * lines];
    draw(&mut model, fields, &frame, (w, h), p1);
    draw(&mut model, fields, &frame, (w, h), p3);
    let diff: Vec<usize> = (0..model.len())
        .filter(|&k| model[k] != screen[k])
        .collect();
    details.push(format!(
        "  image ({} champs × {lines} lignes, fond &{:02X}&{:02X}) : {} champ(s) différent(s){}",
        fields,
        fill.0,
        fill.1,
        diff.len(),
        diff.first()
            .map(|&k| format!(
                ", premier (ligne {}, champ {}) : {:02X?} au lieu de {:02X?}",
                k / fields,
                k % fields,
                screen[k],
                model[k]
            ))
            .unwrap_or_default()
    ));
    ok &= diff.is_empty();
    Ok((ok, details))
}

/// Programme avec exemple : aucune erreur, bloc intact, centre conforme.
fn run_example(dir: &Path, roms: &Path) -> Result<(bool, Vec<String>), String> {
    let mode_id = "sw-176-16";
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let res = Resolution::from_fields(l.fields).ok_or("résolution sans MODE")?;
    let project = test_project(mode_id)?;
    let size = project.sheets[0].sprites[0].size;
    let frame = encode_frame(
        &project.sheets[0].sprites[0].animations[0].frames[0],
        l.sixteen,
        Transparency::Mask,
    )
    .map_err(|e| e.to_string())?;
    let files = run_export_with(
        &project,
        "dai-basic",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    std::fs::write(dir.join("exemple.bas"), &text).map_err(|e| e.to_string())?;
    let typed = format!("~ {}RUN\r", text.replace('\n', "\r"));
    let (mem, _) = run_mame(dir, roms, "exemple", &typed, None, 90)?;
    let errs = errors(&mem);
    let block = data_bytes(&text);
    let base = usize::from(res.org());
    let start = base + res.code().len() - block.len();
    let code_at = block.len() - res.code().len();
    let differs = (0..block.len())
        .filter(|&i| !(code_at + 6..code_at + 12).contains(&i))
        .filter(|&i| !(code_at + 19..code_at + 26).contains(&i))
        .filter(|&i| mem[start + i] != block[i])
        .count();
    let fields = res.fields() as usize;
    let (w, h) = (size.width as usize / 8, size.height as usize);
    let at = (
        (res.lines() as usize - h) / 2,
        (8 * fields - size.width as usize) / 2 / 8,
    );
    let screen = image(&mem, res);
    let fill = screen[0];
    let blank = vec![fill; screen.len()];
    let mut drawn = blank.clone();
    draw(&mut drawn, fields, &frame, (w, h), at);
    let state = if screen == drawn {
        "sprite affiché"
    } else if screen == blank {
        "fond restauré"
    } else {
        "image non conforme"
    };
    let ok = errs.is_empty() && differs == 0 && state != "image non conforme";
    Ok((
        ok,
        vec![format!(
            "exemple ({mode_id}, fond sauvegardé, vidage 90 s après RUN) : erreurs {errs:?}, bloc : {differs} octet(s) différent(s), centre : {state}"
        )],
    ))
}

/// Exécute la vérification de `dai-basic`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let dir = work_dir("dai-basic")?;
    let cache = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/dai");
    let roms = std::path::absolute(prepare_roms(&cache)?).map_err(|e| e.to_string())?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : MAME {version}, pilote dai, BASIC V1.1 ; programme tapé (natkeyboard)"
    )];
    for (mode_id, decimal) in CASES {
        let (mut good, mut d) = run_case(&dir, &roms, mode_id, decimal)?;
        if !good {
            // Une frappe perdue pendant la saisie fait échouer un cas : il
            // est repris une fois, et l'échec reste consigné.
            details.extend(d.iter().map(|l| format!("  (1er essai) {l}")));
            (good, d) = run_case(&dir, &roms, mode_id, decimal)?;
            d.insert(0, "  second essai :".into());
        }
        ok &= good;
        details.extend(d);
    }
    let (good, d) = run_example(&dir, &roms)?;
    ok &= good;
    details.extend(d);
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "dai-basic",
        ok,
        details,
    })
}
