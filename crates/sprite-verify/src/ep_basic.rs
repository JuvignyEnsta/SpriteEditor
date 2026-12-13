//! Vérification de l'export IS-BASIC de l'Enterprise (`ep-basic`) dans
//! **MAME** (pilote `ep128`, ROM `ep128.zip` et cartouche IS-BASIC 2.1
//! `ep64_cart:basic`, sans fenêtre).
//!
//! Le programme exporté (sans exemple) est complété : son `END` devient un
//! saut vers des lignes ajoutées qui affichent le sprite sans sauvegarde,
//! puis un peu plus bas avec sauvegarde du fond (tampon 0), restaurent ce
//! fond (deux fois : la seconde ne doit rien faire), l'affichent ailleurs,
//! l'appellent hors de la page (à droite, en bas) et hors table (sprite 5,
//! frame 7) en contrôlant la valeur rendue par `USR` (0 : affiché, 1 :
//! refusé ; sinon `STOP`), puis posent un témoin (`POKE B+9,77`) et
//! bouclent. Un script Lua tape le texte (`natkeyboard`, attente de 1,5 s
//! émulée après chaque retour chariot), repère le bloc dans la page 0 par
//! une signature de `ep_draw_masked`, attend le témoin, vide la mémoire du
//! Z80 et les quatre segments vidéo (`&FC`–`&FF`, par le port `&B3`) et
//! capture l'écran. On vérifie que l'adresse de page relevée par le
//! préambule (`@@SIZE`, `@@ADDR`) est le LD1 d'une ligne de la LPT d'EXOS au
//! bon octet de mode, que la palette de la LPT est celle de `SET PALETTE`,
//! puis on compare **octet par octet** toute la page au modèle ; enfin la
//! capture est comparée pixel par pixel aux couleurs attendues (palette,
//! FIXBIAS de `SET BIAS` en 16 couleurs), l'origine verticale de la page
//! étant recherchée. La saisie attend 0,05 s après chaque caractère ; un
//! cas en échec est repris une fois (frappe perdue), le premier échec
//! restant dans le rapport.

use crate::enterprise::{cache_dir, driver, mame_rgb, rom_path, test_project};
use crate::{Outcome, work_dir};
use sprite_core::Transparency;
use sprite_formats::basic::enterprise::{EB_CODE, PAGE_LINES};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::enterprise::{encode_frame, lpt_palette};
use sprite_formats::png_io::decode_png;
use sprite_hardware::profiles::enterprise::{EpModel, NickDisplay, fixbias, layout};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Signature de `ep_draw_masked` (`push bc ; push hl ; ld b,c ; ld a,(hl) ;
/// and (ix+0) ; or (ix+1)`), qui ne contient aucune adresse relogée.
const SIGNATURE: [u8; 10] = [0xC5, 0xE5, 0x41, 0x7E, 0xDD, 0xA6, 0x00, 0xDD, 0xB6, 0x01];

/// Script Lua (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : saisie d'un programme IS-BASIC.
local f = assert(io.open(os.getenv("EP_TXT"), "rb")); local text = f:read("*a"); f:close()
local out = os.getenv("EP_OUT")
local sig = {}
for h in os.getenv("EP_SIG"):gmatch("%x%x") do sig[#sig + 1] = tonumber(h, 16) end
local sigofs = tonumber(os.getenv("EP_SIGOFS"))
local after = tonumber(os.getenv("EP_WAIT") or "0")
local limit = tonumber(os.getenv("EP_LIMIT") or "3000")
D = D or { step = 0, i = 1, wait = 6, scan = 0 }
local kb = manager.machine.natkeyboard
local cpu = manager.machine.devices[":u1"]
local mem = cpu.spaces["program"]
local io = cpu.spaces["io"]
local function base()
  for a = 0, 0x3FFF - #sig do
    local ok = true
    for k = 1, #sig do
      if mem:read_u8(a + k - 1) ~= sig[k] then ok = false; break end
    end
    if ok then return a - sigofs end
  end
  return nil
end
local function dump()
  local o = assert(_G.io.open(out, "wb"))
  for a = 0, 0xFFFF do o:write(string.char(mem:read_u8(a))) end
  o:close()
  local tf = assert(_G.io.open(out .. ".t", "w"))
  tf:write(string.format("%.1f %.1f %d %d %d %d %d", D.run or 0, manager.machine.time:as_double(), D.base or -1,
    io:read_u8(0xB0), io:read_u8(0xB1), io:read_u8(0xB2), io:read_u8(0xB3)))
  tf:close()
  manager.machine.video:snapshot()
  local p3 = io:read_u8(0xB3)
  local v = assert(_G.io.open(out .. ".vid", "wb"))
  for seg = 0xFC, 0xFF do
    io:write_u8(0xB3, seg)
    for a = 0xC000, 0xFFFF do v:write(string.char(mem:read_u8(a))) end
  end
  v:close()
  io:write_u8(0xB3, p3)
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
  elseif D.step == 1 and t >= D.scan then
    D.scan = t + 1
    if after > 0 then
      if t >= D.wait then D.base = base() or -1; dump() end
    else
      D.base = D.base or base()
      if D.base and mem:read_u8(D.base + 9) == 77 then D.step = 2; D.wait = t + 0.5 end
    end
  elseif D.step == 2 and t >= D.wait then dump()
  end
end)
"#;

/// Modes vérifiés, avec la forme des DATA.
const CASES: [(&str, bool); 9] = [
    ("sw-pixel2", false),
    ("sw-pixel4", false),
    ("sw-pixel16", false),
    ("sw-pixel256", false),
    ("sw-lpixel2", false),
    ("sw-lpixel4", false),
    ("sw-lpixel16", false),
    ("sw-lpixel256", false),
    ("sw-pixel4", true),
];

/// Nom de la ROM de la cartouche dans la liste `ep64_cart` de MAME.
const CART_ROM: &str = "9128ds-0237_enter08-46-a.u1";
/// CRC32 attendu de la cartouche IS-BASIC 2.1.
const CART_CRC: u32 = 0x683C_F455;
/// Archive TOSEC qui la contient.
const CART_TOSEC: &str = "BASIC Interpreter v2.1 (1985)(Intelligent Software)[a].zip";

/// CRC32 (IEEE) d'un tampon.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Cartouche IS-BASIC : `roms/ep64_cart/basic.zip` du cache, sinon
/// construite (outils `unzip` et `zip`) depuis l'archive TOSEC
/// [`CART_TOSEC`] cherchée sous `EP_CARTPATH`, `~/Emulations/ElanEnterprise`
/// et `~/Téléchargements` ; CRC contrôlé.
fn prepare_cart(roms: &Path, dir: &Path) -> Result<(), String> {
    let target = roms.join("ep64_cart/basic.zip");
    if target.exists() {
        return Ok(());
    }
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut roots: Vec<PathBuf> = std::env::var("EP_CARTPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    roots.extend([
        home.join("Emulations/ElanEnterprise"),
        home.join("Téléchargements"),
    ]);
    let found = roots.iter().find_map(|r| {
        let out = Command::new("find")
            .arg(r)
            .args(["-name", CART_TOSEC])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .map(PathBuf::from)
    });
    let src = found.ok_or(format!(
        "cartouche IS-BASIC introuvable ({CART_TOSEC}, variable EP_CARTPATH)"
    ))?;
    let work = dir.join("cartouche");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let out = Command::new("unzip")
        .args(["-o", "-q", "-d"])
        .arg(&work)
        .arg(&src)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("unzip : {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = std::fs::read_dir(&work)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "bin"))
        .ok_or("archive TOSEC sans .bin")?;
    let bytes = std::fs::read(&bin).map_err(|e| e.to_string())?;
    if crc32(&bytes) != CART_CRC {
        return Err(format!(
            "cartouche de CRC {:08x} au lieu de {CART_CRC:08x}",
            crc32(&bytes)
        ));
    }
    std::fs::write(work.join(CART_ROM), &bytes).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(roms.join("ep64_cart")).map_err(|e| e.to_string())?;
    let target = std::path::absolute(&target).map_err(|e| e.to_string())?;
    let out = Command::new("zip")
        .arg("-q")
        .arg(&target)
        .arg(CART_ROM)
        .current_dir(&work)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("zip : {}", String::from_utf8_lossy(&out.stderr)));
    }
    Ok(())
}

/// Résultat d'une exécution : mémoire du Z80, RAM vidéo (adresses Nick),
/// adresse du bloc, durée émulée de RUN au vidage, capture.
struct Run {
    mem: Vec<u8>,
    vid: Vec<u8>,
    base: Option<usize>,
    elapsed: f64,
    capture: PathBuf,
    /// Ports de pagination `&B0`–`&B3` au vidage (programme BASIC en cours).
    pages: [u8; 4],
}

/// Machine émulée et chemin de ses ROM.
#[derive(Clone, Copy)]
struct Machine<'a> {
    model: EpModel,
    roms: &'a str,
}

/// Temps émulé accordé à une saisie (s) : la frappe par `natkeyboard`
/// prend environ 0,17 s par caractère et 1,5 s par retour chariot.
fn limit(typed: &str) -> u32 {
    let lines = typed.matches('\r').count();
    (600 + typed.len() / 4 + 2 * lines) as u32
}

/// Saisie et exécution dans MAME ; `sigofs` : position de la signature
/// [`SIGNATURE`] par rapport au début du bloc cherché.
fn run_mame(
    dir: &Path,
    m: Machine<'_>,
    tag: &str,
    typed: &str,
    wait: u32,
    sigofs: Option<usize>,
) -> Result<Run, String> {
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let txt = std::path::absolute(run.join("saisie.txt")).map_err(|e| e.to_string())?;
    std::fs::write(&txt, typed).map_err(|e| e.to_string())?;
    let out = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let sig_at = match sigofs {
        Some(at) => at,
        None => EB_CODE
            .windows(SIGNATURE.len())
            .position(|w| w == SIGNATURE)
            .ok_or("signature absente du préambule")?,
    };
    let sig: String = SIGNATURE.iter().map(|b| format!("{b:02X}")).collect();
    let status = crate::headless(&mut Command::new("timeout"))
        .args(["-k", "5", "900", "mame", driver(m.model), "-cart", "basic"])
        .args([
            "-noreadconfig",
            "-hashpath",
            "/usr/share/games/mame/hash",
            "-rompath",
        ])
        .arg(m.roms)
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
        .env("EP_TXT", &txt)
        .env("EP_OUT", &out)
        .env("EP_SIG", sig)
        .env("EP_SIGOFS", sig_at.to_string())
        .env("EP_WAIT", wait.to_string())
        .env("EP_LIMIT", limit(typed).to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let mem = std::fs::read(&out).map_err(|e| format!("mémoire MAME absente ({e}, {status})"))?;
    let vid = std::fs::read(run.join("memoire.bin.vid")).map_err(|e| e.to_string())?;
    if mem.len() != 0x10000 || vid.len() != 0x10000 {
        return Err("vidage MAME incomplet".into());
    }
    let times = std::fs::read_to_string(run.join("memoire.bin.t")).unwrap_or_default();
    let t: Vec<f64> = times
        .split_whitespace()
        .filter_map(|v| v.parse().ok())
        .collect();
    let elapsed = if t.len() >= 2 { t[1] - t[0] } else { 0.0 };
    let base = t.get(2).filter(|&&b| b >= 0.0).map(|&b| b as usize);
    let mut pages = [0u8; 4];
    for (k, p) in pages.iter_mut().enumerate() {
        *p = t.get(3 + k).map_or(0, |&v| v as u8);
    }
    Ok(Run {
        mem,
        vid,
        base,
        elapsed,
        capture: run.join(format!("snap/{}/0000.png", driver(m.model))),
        pages,
    })
}

/// Lignes d'un appel (une instruction par ligne, comme le programme
/// exporté) et contrôle de la valeur rendue.
fn call(sprite: u32, x: u32, y: u32, frame: u32, slot: u32, want: u32) -> [String; 8] {
    [
        format!("POKE B+9,{sprite}"),
        format!("POKE B+10,{}", x % 256),
        format!("POKE B+11,{}", x / 256),
        format!("POKE B+12,{y}"),
        format!("POKE B+13,{frame}"),
        format!("POKE B+14,{slot}"),
        "Z=USR(B,0)".into(),
        format!("IF Z<>{want} THEN STOP"),
    ]
}

/// Écrit un sprite (masque, donnée par octet) dans le modèle de la page.
fn draw(
    page: &mut [u8],
    bpl: usize,
    frame: &[u8],
    (w, h): (usize, usize),
    (y0, c0): (usize, usize),
) {
    let mut i = 0;
    for row in 0..h {
        for c in 0..w {
            let k = (y0 + row) * bpl + c0 + c;
            page[k] = (page[k] & frame[i]) | frame[i + 1];
            i += 2;
        }
    }
}

fn run_case(
    dir: &Path,
    m: Machine<'_>,
    mode_id: &str,
    decimal: bool,
) -> Result<(bool, Vec<String>), String> {
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let (_, mode) = find_mode("enterprise", mode_id).ok_or("profil absent")?;
    let hires = l.display == NickDisplay::Pixel;
    let ppb = l.pixels_per_byte as usize;
    let bpl = if hires { 80usize } else { 40 };
    let tag = format!(
        "{}{}",
        mode_id.trim_start_matches("sw-"),
        if decimal { "-dec" } else { "" }
    );
    let project = test_project(mode_id)?;
    let sprite = &project.sheets[0].sprites[0];
    let size = sprite.size;
    let frame = encode_frame(
        &sprite.animations[0].frames[0],
        l.pixels_per_byte,
        Transparency::Mask,
    )
    .map_err(|e| e.to_string())?;
    let (w, h) = (size.width as usize / ppb, size.height as usize);
    let lines = PAGE_LINES as usize;
    let data = if decimal { "data=decimal" } else { "data=hex" };
    let options = ExportOptions::parse(vec!["exemple=non", data]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "ep-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("END"))
        .ok_or("ligne END introuvable")?;
    let number: u32 = end_line
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("numéro de END")?;
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let n0 = last + 10;
    let mut prog = text.replacen(
        &format!("{end_line}\n"),
        &format!("{number} GOTO {n0}\n"),
        1,
    );

    // Lignes de test (positions en (ligne, colonne d'octet)) et modèle.
    let p1 = (10usize, 2usize);
    let p2 = (13usize, 3usize);
    let p3 = (lines / 2, bpl / 2 - w);
    let px = |c: usize| (c * ppb) as u32;
    let mut tests: Vec<String> = Vec::new();
    tests.extend(call(0, px(p1.1), p1.0 as u32, 0, 255, 0));
    tests.extend(call(0, px(p2.1), p2.0 as u32, 0, 0, 0));
    for _ in 0..2 {
        tests.push("POKE B+14,0".into());
        tests.push("Z=USR(B+3,0)".into());
    }
    tests.extend(call(0, px(p3.1) + (ppb as u32 - 1), p3.0 as u32, 0, 255, 0));
    tests.extend(call(0, px(bpl - w + 1), 30, 0, 255, 1));
    tests.extend(call(0, 0, (lines - h + 1) as u32, 0, 255, 1));
    tests.extend(call(5, 0, 2, 0, 255, 1));
    tests.extend(call(0, 0, 2, 7, 255, 1));
    tests.push("POKE B+9,77".into());
    let stop = n0 + 10 * tests.len() as u32;
    tests.push(format!("GOTO {stop}"));
    for (i, t) in tests.iter().enumerate() {
        prog.push_str(&format!("{} {t}\n", n0 + 10 * i as u32));
    }
    std::fs::write(dir.join(format!("{tag}.bas")), &prog).map_err(|e| e.to_string())?;
    let typed = format!("~~~ \r{}RUN\r", prog.replace('\n', "\r"));
    let r = run_mame(dir, m, &tag, &typed, 0, None)?;
    std::fs::write(dir.join(format!("{tag}.mem")), &r.mem).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{tag}.vid")), &r.vid).map_err(|e| e.to_string())?;

    let mut details = vec![format!(
        "{mode_id} (GRAPHICS {} {}) : sprite {}×{} ; DATA {} ; RUN → témoin : {:.1} s émulées",
        if hires { "HIRES" } else { "LORES" },
        [2, 4, 16, 256][l.colour_mode as usize],
        size.width,
        size.height,
        if decimal {
            "décimales"
        } else {
            "hexadécimales"
        },
        r.elapsed
    )];
    let Some(base) = r.base.filter(|&b| r.mem[b + 9] == 77) else {
        details.push(format!(
            "  programme interrompu (bloc {:?}) : témoin absent",
            r.base
        ));
        return Ok((false, details));
    };
    let mut ok = true;
    // Page relevée par le préambule et LPT d'EXOS.
    let vbase = usize::from(u16::from_le_bytes([r.mem[base + 20], r.mem[base + 21]]));
    let mode_byte = l.mode_byte();
    let rows: Vec<usize> = (0..0x1000)
        .map(|k| k * 16)
        .filter(|&a| r.vid[a + 1] == mode_byte)
        .collect();
    let row0 = rows
        .iter()
        .find(|&&a| usize::from(u16::from_le_bytes([r.vid[a + 4], r.vid[a + 5]])) == vbase);
    details.push(format!(
        "  bloc en &{base:04X}, page relevée en &{vbase:04X} : {}",
        match row0 {
            Some(a) =>
                format!("LD1 de la ligne de LPT en &{a:04X} (octet de mode &{mode_byte:02X})"),
            None => "aucune ligne de LPT ne commence là".into(),
        }
    ));
    ok &= row0.is_some();
    let ctx = ColorContext::for_sprite(mode, &project, sprite);
    let palette = lpt_palette(&ctx.codes);
    if l.colour_mode < 3
        && let Some(&a) = row0
    {
        let got = &r.vid[a + 8..a + 16];
        details.push(format!(
            "  palette de la LPT : {got:02X?}, attendue {palette:02X?}"
        ));
        ok &= got == palette;
    }
    // Page octet par octet.
    let page = &r.vid[vbase..vbase + bpl * lines];
    let fill = page[0];
    let mut model = vec![fill; bpl * lines];
    draw(&mut model, bpl, &frame, (w, h), p1);
    draw(&mut model, bpl, &frame, (w, h), p3);
    let diff: Vec<usize> = (0..model.len()).filter(|&k| model[k] != page[k]).collect();
    details.push(format!(
        "  page ({bpl} octets × {lines} lignes, fond &{fill:02X}) : {} octet(s) différent(s){}",
        diff.len(),
        diff.first()
            .map(|&k| format!(
                ", premier (ligne {}, octet {}) : &{:02X} au lieu de &{:02X}",
                k / bpl,
                k % bpl,
                page[k],
                model[k]
            ))
            .unwrap_or_default()
    ));
    ok &= diff.is_empty();
    // Capture : couleurs affichées (palette, FIXBIAS) ; origine verticale
    // recherchée, origine horizontale de la marge gauche 11 (x = 64).
    let raw: Vec<u32> = ctx.codes.iter().map(|c| c.0).collect();
    let bias = fixbias(&raw).unwrap_or(0);
    let colour = |byte: u8, k: usize| -> u8 {
        let v = sprite_formats::native::enterprise::pixel_value(byte, ppb as u32, k as u32);
        match l.colour_mode {
            3 => byte,
            2 if v >= 8 => bias << 3 | (v as u8 - 8),
            _ => palette[v as usize],
        }
    };
    let img = decode_png(&std::fs::read(&r.capture).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let pw = 640 / (bpl * ppb);
    let mut best = (usize::MAX, 0usize);
    for y0 in 0..=(img.size.height as usize).saturating_sub(lines) {
        let mut bad = 0;
        for y in 0..lines {
            for x in 0..bpl * ppb {
                let want = mame_rgb(colour(model[y * bpl + x / ppb], x % ppb));
                let got = img.get((64 + x * pw + pw / 2) as u32, (y0 + y) as u32);
                if got.map(|c| (c.r, c.g, c.b)) != Some((want.r, want.g, want.b)) {
                    bad += 1;
                }
            }
            if bad >= best.0 {
                break;
            }
        }
        if bad < best.0 {
            best = (bad, y0);
        }
    }
    details.push(format!(
        "  capture ({} × {lines} pixels, origine y = {}) : {} pixel(s) différent(s){}",
        bpl * ppb,
        best.1,
        best.0,
        if l.colour_mode == 2 {
            format!(" ; FIXBIAS {bias}")
        } else {
            String::new()
        }
    ));
    ok &= best.0 == 0;
    Ok((ok, details))
}

/// Programme avec exemple : il tourne, bloc intact, centre conforme.
fn run_example(dir: &Path, m: Machine<'_>) -> Result<(bool, Vec<String>), String> {
    let mode_id = "sw-pixel4";
    let project = test_project(mode_id)?;
    let sprite = &project.sheets[0].sprites[0];
    let frame = encode_frame(&sprite.animations[0].frames[0], 4, Transparency::Mask)
        .map_err(|e| e.to_string())?;
    let files = run_export_with(
        &project,
        "ep-basic",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    std::fs::write(dir.join("exemple.bas"), &text).map_err(|e| e.to_string())?;
    let typed = format!("~~~ \r{}RUN\r", text.replace('\n', "\r"));
    let r = run_mame(dir, m, "exemple", &typed, 120, None)?;
    let Some(base) = r.base else {
        return Ok((false, vec!["exemple : bloc introuvable".into()]));
    };
    let vbase = usize::from(u16::from_le_bytes([r.mem[base + 20], r.mem[base + 21]]));
    let (w, h) = (sprite.size.width as usize / 4, sprite.size.height as usize);
    let lines = PAGE_LINES as usize;
    let at = ((lines - h) / 2, (320 - sprite.size.width as usize) / 2 / 4);
    let page = &r.vid[vbase..vbase + 80 * lines];
    let blank = vec![page[0]; page.len()];
    let mut drawn = blank.clone();
    draw(&mut drawn, 80, &frame, (w, h), at);
    let state = if page == drawn.as_slice() {
        "sprite affiché"
    } else if page == blank.as_slice() {
        "fond restauré"
    } else {
        "page non conforme"
    };
    let ok = vbase != 0 && state != "page non conforme";
    Ok((
        ok,
        vec![format!(
            "exemple ({mode_id}, fond sauvegardé, vidage 120 s après RUN) : bloc en &{base:04X}, page en &{vbase:04X}, centre : {state}"
        )],
    ))
}

/// Exécute la vérification de `ep-basic` sur l'Enterprise 128.
pub fn run() -> Result<Outcome, String> {
    run_model(EpModel::Ep128)
}

/// Exécute la vérification de `ep-basic` sur l'Enterprise 64 (pilote
/// `ep64`, EXOS 2.0, même cartouche).
pub fn run_ep64() -> Result<Outcome, String> {
    run_model(EpModel::Ep64)
}

fn run_model(model: EpModel) -> Result<Outcome, String> {
    for tool in ["mame", "unzip", "zip"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let name = match model {
        EpModel::Ep64 => "ep-basic-ep64",
        EpModel::Ep128 => "ep-basic",
    };
    let dir = work_dir(name)?;
    let cache = cache_dir();
    let roms = rom_path(&cache, model)?;
    prepare_cart(
        &std::path::absolute(cache.join("roms")).map_err(|e| e.to_string())?,
        &dir,
    )?;
    let m = Machine { model, roms: &roms };
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : MAME {version}, pilote {}, cartouche IS-BASIC 2.1 (ep64_cart:basic) ; programme tapé (natkeyboard)",
        driver(model)
    )];
    // Mise au point : EP_BASIC_ONLY=sw-pixel4 (ou « exemple », « mesures »)
    // limite les cas.
    let only = std::env::var("EP_BASIC_ONLY").ok();
    // Mise au point : EP_BASIC_TEXT (lignes séparées par « | ») est tapé tel
    // quel, puis l'écran est capturé 30 s plus tard (rien n'est vérifié).
    if let Ok(text) = std::env::var("EP_BASIC_TEXT") {
        let typed = format!("~~~ \r{}\r", text.replace('|', "\r"));
        let r = run_mame(&dir, m, "saisie", &typed, 30, Some(0))?;
        details.push(format!(
            "saisie libre : pages {:02X?}, capture {}",
            r.pages,
            r.capture.display()
        ));
        return Ok(Outcome {
            name,
            ok: false,
            details,
        });
    }
    if let Ok(spec) = std::env::var("EP_BASIC_MEASURE") {
        details.extend(measure_env(&dir, m, &spec)?);
        return Ok(Outcome {
            name,
            ok: false,
            details,
        });
    }
    if model == EpModel::Ep64 && only.as_deref().is_none_or(|o| o == "mesures") {
        let (good, d) = probe(&dir, m)?;
        ok &= good;
        details.extend(d);
    }
    if model == EpModel::Ep64 && only.as_deref().is_none_or(|o| o == "limite") {
        let (good, d) = limit_cases(&dir, m)?;
        ok &= good;
        details.extend(d);
    }
    for (mode_id, decimal) in CASES {
        if only.as_deref().is_some_and(|o| o != mode_id) {
            continue;
        }
        let (mut good, mut d) = run_case(&dir, m, mode_id, decimal)?;
        if !good {
            // Une frappe perdue pendant la saisie fait échouer un cas : il
            // est repris une fois, et l'échec reste consigné.
            details.extend(d.iter().map(|l| format!("  (1er essai) {l}")));
            (good, d) = run_case(&dir, m, mode_id, decimal)?;
            d.insert(0, "  second essai :".into());
        }
        ok &= good;
        details.extend(d);
    }
    if only.as_deref().is_none_or(|o| o == "exemple") {
        let (good, d) = run_example(&dir, m)?;
        ok &= good;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome { name, ok, details })
}

/// Valeur de 24 bits rangée par la sonde (poids faible d'abord).
fn word24(mem: &[u8], at: usize) -> u32 {
    u32::from(mem[at]) | u32::from(mem[at + 1]) << 8 | u32::from(mem[at + 2]) << 16
}

/// Mesure de la mémoire de l'IS-BASIC pendant un programme exporté
/// (options `exemple=non`, `fonds=0` et `extra`) : une ligne `Q=FREE`
/// est ajoutée juste avant `GRAPHICS` (bloc chargé et relogé), et le `END` devient un saut vers des lignes qui
/// relèvent `R=FREE` (bloc chargé, `GRAPHICS` ouvert, page relevée), rangent
/// Q et R (24 bits) en B+10 et B+13 puis posent le témoin. Rend Q, R, la
/// taille du texte, celle du bloc, les pages et la durée émulée (`None` si
/// le programme n'atteint pas le témoin).
struct Measure {
    free: Option<(u32, u32)>,
    text_len: usize,
    lines: usize,
    blob_len: usize,
    pages: [u8; 4],
    elapsed: f64,
}

fn measure(
    dir: &Path,
    m: Machine<'_>,
    tag: &str,
    project: &sprite_core::Project,
    extra: &[&str],
) -> Result<Measure, String> {
    let mut opts = vec!["exemple=non", "fonds=0"];
    opts.extend_from_slice(extra);
    let options = ExportOptions::parse(opts).map_err(|e| e.to_string())?;
    let files = run_export_with(project, "ep-basic", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
    let blob_len: usize = text
        .lines()
        .find_map(|l| {
            l.split_once(" ALLOCATE ")
                .and_then(|(_, n)| n.trim().parse().ok())
        })
        .ok_or("ALLOCATE introuvable")?;
    let end_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("END"))
        .ok_or("ligne END introuvable")?;
    let number: u32 = end_line
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("numéro de END")?;
    let last: u32 = text
        .lines()
        .last()
        .and_then(|l| l.split_whitespace().next())
        .and_then(|n| n.parse().ok())
        .ok_or("dernier numéro de ligne")?;
    let n0 = last + 10;
    // Q : juste avant GRAPHICS (bloc chargé et relogé ; ALLOCATE efface
    // les variables, une mesure placée avant lui serait perdue).
    let graphics_line = text
        .lines()
        .find(|l| l.split_whitespace().nth(1) == Some("GRAPHICS"))
        .ok_or("ligne GRAPHICS introuvable")?;
    let graphics_no: u32 = graphics_line
        .split_whitespace()
        .next()
        .and_then(|n| n.parse().ok())
        .ok_or("numéro de GRAPHICS")?;
    let prog = text
        .replacen(
            &format!("{end_line}\n"),
            &format!("{number} GOTO {n0}\n"),
            1,
        )
        .replacen(
            &format!("{graphics_line}\n"),
            &format!("{} Q=FREE\n{graphics_line}\n", graphics_no - 1),
            1,
        );
    let mut prog = prog;
    let mut tail = vec!["R=FREE".to_string()];
    for (v, at) in [("Q", 10), ("R", 13)] {
        tail.push(format!("POKE B+{at},MOD({v},256)"));
        tail.push(format!("POKE B+{},MOD(INT({v}/256),256)", at + 1));
        tail.push(format!("POKE B+{},INT({v}/65536)", at + 2));
    }
    tail.push("POKE B+9,77".into());
    let stop = n0 + 10 * tail.len() as u32;
    tail.push(format!("GOTO {stop}"));
    for (i, t) in tail.iter().enumerate() {
        prog.push_str(&format!("{} {t}\n", n0 + 10 * i as u32));
    }
    std::fs::write(dir.join(format!("{tag}.bas")), &prog).map_err(|e| e.to_string())?;
    let typed = format!("~~~ \r{}RUN\r", prog.replace('\n', "\r"));
    let r = run_mame(dir, m, tag, &typed, 0, None)?;
    let free = r
        .base
        .filter(|&b| r.mem[b + 9] == 77)
        .map(|b| (word24(&r.mem, b + 10), word24(&r.mem, b + 13)));
    Ok(Measure {
        free,
        text_len: text.len(),
        lines: text.lines().count(),
        blob_len,
        pages: r.pages,
        elapsed: r.elapsed,
    })
}

/// Mesures de la mémoire de l'IS-BASIC sur un programme exporté ordinaire
/// (HIRES 4, sprite 16×16, une frame) : `FREE` au début du programme et
/// après `GRAPHICS`, segments en pages 0 à 3.
fn probe(dir: &Path, m: Machine<'_>) -> Result<(bool, Vec<String>), String> {
    let project = test_project("sw-pixel4")?;
    let r = measure(dir, m, "mesures", &project, &[])?;
    let Some((q, after)) = r.free else {
        return Ok((false, vec!["mesures : témoin absent".into()]));
    };
    Ok((
        true,
        vec![format!(
            "mesures (IS-BASIC 2.1, {}, HIRES 4) : texte de {} caractères ({} lignes), bloc de {} octets ; FREE = {q} avant GRAPHICS (bloc chargé), {after} après GRAPHICS ; pages 0–3 = segments {:02X?} ; {:.0} s émulées",
            m.model.name(),
            r.text_len,
            r.lines,
            r.blob_len,
            r.pages,
            r.elapsed
        )],
    ))
}

/// Nombre de frames ajoutées au-delà de la limite pour la contre-épreuve
/// (chaque frame de 16×16 en HIRES 4 ajoute 128 octets au bloc et environ
/// 330 caractères au texte).
const OVER_FRAMES: u32 = 4;

/// Plus grand nombre de frames (sprite 16×16, HIRES 4) que l'export
/// `memoire=64` accepte (sans exemple, sans tampon de fond).
fn limit_frames() -> Result<u32, String> {
    let options = ExportOptions::parse(["exemple=non", "fonds=0", "memoire=64"])
        .map_err(|e| e.to_string())?;
    for n in 1..=200 {
        let p = sized_project("sw-pixel4", sprite_core::Size::new(16, 16), n)?;
        if run_export_with(&p, "ep-basic", &ExportScope::Project, &options).is_err() {
            return Ok(n - 1);
        }
    }
    Err("aucune limite trouvée jusqu'à 200 frames".into())
}

/// Cas proches de la limite de l'Enterprise 64 : le plus grand programme
/// accepté par `memoire=64` tourne (témoin atteint, `FREE` avant `GRAPHICS`
/// au moins égal à l'estimation et au minimum mesuré) ; une frame de plus
/// est refusée par l'export ; contre-épreuve : avec [`OVER_FRAMES`] frames
/// de plus, exporté en `memoire=128`, le programme ne doit **pas** atteindre
/// le témoin sur l'Enterprise 64 (« Insufficient memory » à `GRAPHICS`).
fn limit_cases(dir: &Path, m: Machine<'_>) -> Result<(bool, Vec<String>), String> {
    use sprite_formats::basic::enterprise::{EP64_GRAPHICS_MIN, ep64_estimate};
    let n = limit_frames()?;
    let size = sprite_core::Size::new(16, 16);
    let mut ok = true;
    let mut details = Vec::new();
    // Accepté.
    let p = sized_project("sw-pixel4", size, n)?;
    let r = measure(dir, m, "limite", &p, &["memoire=64"])?;
    let est = ep64_estimate(r.text_len, r.blob_len);
    let good = r
        .free
        .is_some_and(|(q, _)| i64::from(q) >= est && q as usize >= EP64_GRAPHICS_MIN);
    ok &= good;
    details.push(format!(
        "limite acceptée (memoire=64) : sw-pixel4 16×16, {n} frames, texte {} car., bloc {} ; FREE avant GRAPHICS estimé {est}, mesuré {} (minimum {EP64_GRAPHICS_MIN}) : {}",
        r.text_len,
        r.blob_len,
        r.free.map_or("—".into(), |(q, _)| q.to_string()),
        if good { "programme exécuté" } else { "ÉCART" }
    ));
    // Refusé par l'export.
    let p = sized_project("sw-pixel4", size, n + 1)?;
    let options = ExportOptions::parse(["exemple=non", "fonds=0", "memoire=64"])
        .map_err(|e| e.to_string())?;
    let refused = run_export_with(&p, "ep-basic", &ExportScope::Project, &options);
    let good = matches!(&refused, Err(e) if e.to_string().contains("Enterprise 64"));
    ok &= good;
    details.push(format!(
        "limite refusée (memoire=64) : {} frames : {}",
        n + 1,
        match refused {
            Err(e) => e.to_string(),
            Ok(_) => "ÉCART : export accepté".into(),
        }
    ));
    // Contre-épreuve dans l'émulateur.
    let over = n + OVER_FRAMES;
    let p = sized_project("sw-pixel4", size, over)?;
    let r = measure(dir, m, "depassement", &p, &["memoire=128"])?;
    let good = r.free.is_none();
    ok &= good;
    details.push(format!(
        "contre-épreuve (échec attendu) : {over} frames exportées en memoire=128, texte {} car., bloc {}, FREE estimé {} : {}",
        r.text_len,
        r.blob_len,
        ep64_estimate(r.text_len, r.blob_len),
        if good {
            "témoin absent, le programme s'arrête (capture mame-depassement)"
        } else {
            "ÉCART : le programme a tourné"
        }
    ));
    Ok((ok, details))
}

/// Mise au point : `EP_BASIC_MEASURE=mode,largeur,hauteur,frames[,option…]`
/// mesure un programme de cette taille (résultat dans le rapport, rien n'est
/// vérifié).
fn measure_env(dir: &Path, m: Machine<'_>, spec: &str) -> Result<Vec<String>, String> {
    let parts: Vec<&str> = spec.split(',').collect();
    let (&[mode, w, h, frames], extra) = parts.split_at(4.min(parts.len())) else {
        return Err("EP_BASIC_MEASURE=mode,largeur,hauteur,frames[,option=valeur…]".into());
    };
    let num = |v: &str| v.parse::<u32>().map_err(|e| e.to_string());
    let project = sized_project(mode, sprite_core::Size::new(num(w)?, num(h)?), num(frames)?)?;
    let r = measure(dir, m, "mesure", &project, extra)?;
    Ok(vec![format!(
        "mesure {spec} : texte {} car. ({} lignes), bloc {} ; FREE {:?} ; pages {:02X?} ; {:.0} s",
        r.text_len, r.lines, r.blob_len, r.free, r.pages, r.elapsed
    )])
}

/// Projet de test de taille et de nombre de frames imposés (copies de la
/// première frame).
fn sized_project(
    mode_id: &str,
    size: sprite_core::Size,
    frames: u32,
) -> Result<sprite_core::Project, String> {
    use sprite_core::SpriteRef;
    let mut p = crate::enterprise::test_project_sized(mode_id, Some(size))?;
    let first = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?
        .clone();
    let anim = &mut p.sheets[0].sprites[0].animations[0];
    for _ in 1..frames {
        anim.frames.push(first.clone());
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    #[test]
    fn crc32_reference() {
        assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn signature_is_unique_and_unrelocated() {
        use sprite_formats::basic::enterprise::{EB_CODE, EB_RELOC};
        let at: Vec<usize> = EB_CODE
            .windows(super::SIGNATURE.len())
            .enumerate()
            .filter(|(_, w)| *w == super::SIGNATURE)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(at.len(), 1);
        let range = at[0]..at[0] + super::SIGNATURE.len();
        assert!(
            EB_RELOC
                .iter()
                .all(|&o| !range.contains(&o) && !range.contains(&(o + 1)))
        );
    }
}
