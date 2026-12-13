//! Vérification Atari 600XL et 800XL : programmes Atari BASIC de l'export
//! `atari-basic` (ADR-087), **tapés au clavier** dans **MAME** 0.264 sans
//! fenêtre (pilotes `a800xl` et `a600xl`, BASIC révision B intégré), puis
//! lancés par `RUN` ; capture comparée pixel par pixel à la scène
//! attendue.
//!
//! ROM : celles de la cible `atari8` ([`crate::atari8::RomLinks`] : CRC
//! contrôlés, liens symboliques temporaires sous `target/verify`, supprimés
//! à la fin).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : à 8 s de temps émulé (l'OS a
//! renoncé au disque, le BASIC attend une ligne), frappe du texte
//! `_lst.txt` exporté (`natkeyboard`, une touche toutes les 0,06 s, 0,8 s
//! après chaque retour) ; copie de la mémoire du programme (`VNTP` à
//! `STARP`) et des pointeurs, comparés au fichier `.BAS` exporté ; pour
//! certains cas, `SAVE "C:"` : les écritures CIO du canal 7 sont relevées
//! par une sonde de lecture sur `CIOV` (`$E456`) et comparées au `.BAS` ;
//! puis frappe des lignes de test (codes rendus par `USR` rangés en page 6
//! par `POKE`, lignes numérotées juste avant la boucle finale) et de `RUN`.
//! Quand la ligne en cours (`STMCUR`) a été la boucle finale à 30 images,
//! copie de la page 6, capture et sortie.
//!
//! Attendu : programme simulé (instructions `POKE`, `USR(B,…)`, bandes
//! `FOR … COLOR … PLOT … DRAWTO`, lues dans le texte exporté et les lignes
//! de test), écran du mode (modèle `native::atari8::Screen`, qui reproduit
//! `atari_draw`), joueurs (zone effacée puis frame copiée, position
//! horizontale) et codes `R` calculés indépendamment du bloc de code
//! machine. Mêmes exceptions que la cible `atari8` : ligne de balayage 247
//! non comparée, zone commune d'une paire multicolore à la couleur `EOR` de
//! MAME.
//!
//! Mode sonde (mise au point) : `ATARI_BASIC_PROBE` = fichier de texte tapé
//! tel quel (`ATARI_BASIC_DRIVER`, défaut `a800xl`), mémoire entière copiée
//! dans `mem.bin` après `AB_AFTER` secondes, appels CIO dans `cio.txt`.
//! `ATARI_BASIC_CASE` = étiquette : un seul cas.

use crate::atari8::{
    CAPTURE, FIRST_SCANLINE, LAST_SCANLINE, Pixel, Placed, RomLinks, Scene, compare, launch_env,
    project as one_sprite_project,
};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, Sprite};
use sprite_formats::asm::AtariPmPlacement;
use sprite_formats::basic::atari8::{DIRECT_LINE, LOMEM};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::atari8::{
    Bitmap, PmObject, Screen, decode_player, encode_bitmap, encode_pair, encode_player,
};
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de sonde : frappe du texte `AB_TEXT`, attente, copie de la
/// mémoire.
const PROBE_LUA: &str = r#"-- sprite-verify : sonde Atari BASIC.
P = P or { step = 0, i = 1, wait = tonumber(os.getenv("AB_BOOT") or "8") }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = os.getenv("AB_OUT")
local f = assert(io.open(os.getenv("AB_TEXT"), "rb")); local text = f:read("a"); f:close()
local after = tonumber(os.getenv("AB_AFTER") or "20")
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
local cio = assert(io.open(out .. "/cio.txt", "w"))
tapcio = mem:install_read_tap(0xE456, 0xE456, "ciov", function(offset, data, mask)
  local x = cpu.state["X"].value
  local cmd, buf, len = mem:read_u8(0x342 + x), w(0x344 + x), w(0x348 + x)
  local s = string.format("IOCB %d CMD %02X BUF %04X LEN %d :", x // 16, cmd, buf, len)
  if cmd == 0x0B or cmd == 0x09 or cmd == 0x03 then
    for k = 0, math.min(len, 4096) - 1 do s = s .. string.format(" %02X", mem:read_u8(buf + k)) end
  end
  cio:write(s .. "\n"); cio:flush()
  return data
end)
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  kb.in_use = true
  if P.step == 0 then
    if t < P.wait or kb.is_posting then return end
    if P.i > #text then P.step = 1; P.wait = t + after; return end
    local c = text:sub(P.i, P.i); P.i = P.i + 1
    if c == "\n" then kb:post("\r"); P.wait = t + 0.8 else kb:post(c); P.wait = t + 0.06 end
  elseif P.step == 1 and t >= P.wait then
    local g = assert(io.open(out .. "/mem.bin", "wb"))
    for a = 0, 0xFFFF do g:write(string.char(mem:read_u8(a))) end
    g:close()
    print(string.format("t=%.1f PC=%04X LOMEM=%04X VNTP=%04X VNTD=%04X VVTP=%04X STMTAB=%04X STMCUR=%04X STARP=%04X RUNSTK=%04X MEMTOPB=%04X RAMTOP=%02X RAMSIZ=%02X MEMTOP=%04X MEMLO=%04X APPMHI=%04X SAVMSC=%04X SDLST=%04X",
      t, cpu.state["PC"].value, w(0x80), w(0x82), w(0x84), w(0x86), w(0x88), w(0x8A), w(0x8C), w(0x8E), w(0x90), mem:read_u8(0x6A), mem:read_u8(0x2E4), w(0x2E5), w(0x2E7), w(0x0E), w(0x58), w(0x230)))
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Script Lua de pilotage (MAME 0.264) ; `@END@` = ligne de la boucle
/// finale, `@SAVE@` = `true` pour relever un `SAVE "C:"`, `@LIMIT@` =
/// temps émulé maximal.
const RUN_LUA: &str = r#"-- sprite-verify : programme Atari BASIC tapé puis lancé.
A = A or { step = 0, i = 1, wait = 8.0, n = 0, save = {}, closed = false, ready = false, tries = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = os.getenv("AB_OUT")
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text3 = rd("saisie1.txt"), rd("saisie3.txt")
local END_LINE, SAVE = @END@, @SAVE@
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
tapcio = mem:install_read_tap(0xE456, 0xE456, "ciov", function(offset, data, mask)
  if A.step < 2 or A.step > 4 then return data end
  local x = cpu.state["X"].value
  local cmd = mem:read_u8(0x342 + x)
  if x == 0x70 and cmd == 0x0B then
    local buf, len = w(0x344 + x), w(0x348 + x)
    local t = {}
    for k = 0, len - 1 do t[#t + 1] = string.char(mem:read_u8(buf + k)) end
    A.save[#A.save + 1] = table.concat(t)
  elseif x == 0x70 and cmd == 0x0C and #A.save > 0 then
    A.closed = true
  elseif x == 0 and cmd == 0x05 and A.closed then
    A.ready = true
  end
  return data
end)
local function typer(text, t)
  if t < A.wait or kb.is_posting then return false end
  if A.i > #text then return true end
  local c = text:sub(A.i, A.i); A.i = A.i + 1
  if c == "\n" then kb:post("\r"); A.wait = t + 0.8 else kb:post(c); A.wait = t + 0.06 end
  return false
end
local function fin(why, t)
  local f = assert(io.open(out .. "/res.bin", "wb"))
  for a = 0x600, 0x61F do f:write(string.char(mem:read_u8(a))) end
  f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), ligne %d, RAMTOP=%d, SAVMSC=%d, SDLST=%d, ERRSAV=%d\n", why, t, A.run or 0, w(w(0x8A)), mem:read_u8(0x6A), w(0x58), w(0x230), mem:read_u8(0xC3)))
  f:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if A.step == 9 then return end
  if t > @LIMIT@ then A.step = 9; fin("limite", t); return end
  kb.in_use = true
  if A.step == 0 then
    if typer(text1, t) then A.step = 1; A.wait = t + 1.0 end
  elseif A.step == 1 and t >= A.wait then
    local vntp, starp = w(0x82), w(0x8C)
    local f = assert(io.open(out .. "/prog.bin", "wb"))
    for a = vntp, starp - 1 do f:write(string.char(mem:read_u8(a))) end
    f:close()
    f = assert(io.open(out .. "/pointeurs.txt", "w"))
    for _, a in ipairs({ 0x80, 0x82, 0x84, 0x86, 0x88, 0x8A, 0x8C }) do f:write(string.format("%d\n", w(a))) end
    f:close()
    A.i = 1; A.wait = t + 0.5
    if SAVE then A.step = 2 else A.step = 5 end
  elseif A.step == 2 then
    if typer('SAVE "C:"\n', t) then A.step = 3; A.wait = t + 3.0 end
  elseif A.step == 3 then
    -- C: ouvert en écriture : deux bips, puis une touche pour démarrer.
    if #A.save > 0 then A.step = 4
    elseif t >= A.wait and not kb.is_posting and A.tries < 5 then kb:post("\r"); A.tries = A.tries + 1; A.wait = t + 3.0 end
  elseif A.step == 4 then
    if A.ready then
      local f = assert(io.open(out .. "/save.bin", "wb"))
      for _, s in ipairs(A.save) do f:write(s) end
      f:close()
      A.step = 5; A.i = 1; A.wait = t + 1.0
    end
  elseif A.step == 5 then
    if t >= A.wait then
      for a = 0x600, 0x61F do mem:write_u8(a, 0xFF) end
      A.step = 6
    end
  elseif A.step == 6 then
    if typer(text3, t) then A.step = 7; A.run = t end
  elseif A.step == 7 then
    -- GOTO parcourt la table depuis le début : STMCUR n'est pas sur la
    -- boucle à chaque image ; 30 images sur la boucle suffisent.
    if w(w(0x8A)) == END_LINE then A.n = A.n + 1 end
    if A.n >= 30 then A.step = 9; fin("boucle finale atteinte", t) end
  end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 3000.0;

/// Pilotes MAME.
const BOTH: &[&str] = &["a800xl", "a600xl"];
const XL: &[&str] = &["a800xl"];

/// Peinture d'une frame : index de couleur en `(x, y)`, `None` =
/// transparent.
type Paint = Box<dyn Fn(i32, i32) -> Option<u32>>;

/// Un sprite du projet de test : taille, peinture de chaque frame,
/// couleur propre de l'entrée 1 (joueurs).
struct SpriteSpec {
    size: Size,
    frames: Vec<Paint>,
    own: Option<u32>,
}

/// Un cas : projet, options d'export, instructions de test (numérotées
/// avant la boucle finale), `SAVE "C:"`, pilotes.
struct Case {
    tag: &'static str,
    title: &'static str,
    project: Project,
    options: Vec<&'static str>,
    tests: Vec<&'static str>,
    save: bool,
    drivers: &'static [&'static str],
}

/// Projet `atari-xl` de plusieurs sprites (`specs`) en `mode_id`.
fn project(
    mode_id: &str,
    palette: Option<&[u32]>,
    specs: &[SpriteSpec],
) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = one_sprite_project(mode_id, first.size, palette, |_, _| Some(0))?;
    let (_, mode) = find_mode("atari-xl", mode_id).ok_or("profil atari-xl absent")?;
    let t = mode.transparency;
    let sheet = &mut p.sheets[0];
    sheet.sprites.clear();
    for (n, spec) in specs.iter().enumerate() {
        let mut s = Sprite::new(format!("S{n}"), spec.size, 0).map_err(|e| e.to_string())?;
        if let Some(c) = spec.own {
            s.own_colors.insert(1, HwColor(c));
        }
        let anim = &mut s.animations[0];
        for _ in 1..spec.frames.len() {
            anim.duplicate_frame(0).map_err(|e| e.to_string())?;
        }
        for (frame, paint) in anim.frames.iter_mut().zip(&spec.frames) {
            for pt in spec.size.rect().points() {
                frame.paint(pt, paint(pt.x, pt.y).map_or(Ink::Erase, Ink::Color), t);
            }
        }
        sheet.sprites.push(s);
    }
    p.assign_ids();
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

/// Frames encodées de chaque sprite (encodeurs `atari-pmg` et
/// `atari-bitmap`, indépendamment du bloc exporté).
fn frames_of(p: &Project) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let (_, mode) = find_mode("atari-xl", &p.mode).ok_or("profil atari-xl absent")?;
    p.sheets[0]
        .sprites
        .iter()
        .map(|s| {
            let cc = ColorContext::for_sprite(mode, p, s);
            s.animations[0]
                .frames
                .iter()
                .map(|f| match Bitmap::of_mode(&p.mode) {
                    Some(b) => encode_bitmap(&cc, f, b),
                    None if p.mode == "hw-multicolor" => encode_pair(&cc, f),
                    None => encode_player(&cc, f),
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
        .collect()
}

/// Lignes numérotées d'un texte BASIC (une ligne retapée remplace
/// l'ancienne).
fn parse_listing(text: &str, out: &mut BTreeMap<u32, String>) -> Result<(), String> {
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let (n, rest) = l.split_once(' ').ok_or_else(|| format!("ligne « {l} »"))?;
        let n: u32 = n.parse().map_err(|_| format!("numéro « {n} »"))?;
        out.insert(n, rest.to_owned());
    }
    Ok(())
}

/// Numéro de la boucle finale `N POKE 77,0:GOTO N`.
fn end_line(listing: &BTreeMap<u32, String>) -> Result<u32, String> {
    listing
        .iter()
        .find(|(n, l)| l.ends_with(&format!(":GOTO {n}")))
        .map(|(n, _)| *n)
        .ok_or_else(|| "boucle finale absente".into())
}

/// Lignes de test numérotées juste avant la boucle finale `end`.
fn test_lines(tests: &[&str], end: u32) -> String {
    let first = end - tests.len() as u32;
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{} {t}\n", first + i as u32))
        .collect()
}

/// Effets attendus d'un programme : registres écrits par `POKE`, appels de
/// `USR` (adresse de rangement du résultat, arguments après `B`), bandes
/// (première ligne, dernière ligne, modulo de `COLOR`).
#[derive(Debug, Default)]
struct Simulated {
    pokes: BTreeMap<u32, u32>,
    calls: Vec<(Option<u32>, Vec<u32>)>,
    stripes: Option<(u32, u32, u32)>,
}

/// Arguments de `USR(B,…)` (sans `B`) ; `None` si ce n'est pas un appel.
fn usr_args(e: &str) -> Option<Result<Vec<u32>, String>> {
    let inner = e.strip_prefix("USR(B")?.strip_suffix(')')?;
    Some(
        inner
            .split(',')
            .skip(1)
            .map(|a| a.parse().map_err(|_| format!("argument « {a} »")))
            .collect(),
    )
}

/// Exécution simulée du programme jusqu'à la boucle finale (conditions
/// `IF` supposées fausses : mémoire suffisante, somme des `DATA` juste).
fn simulate(listing: &BTreeMap<u32, String>, end: u32) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    for line in listing.range(..end).map(|(_, l)| l) {
        if line.starts_with("REM ") || line.starts_with("IF ") || line.starts_with("DATA ") {
            continue;
        }
        let stmts: Vec<&str> = line.split(':').collect();
        if let (Some(f), Some(c)) = (
            stmts.first().and_then(|s| s.strip_prefix("FOR I=")),
            stmts.get(1).filter(|s| s.starts_with("COLOR ")),
        ) {
            let bad = || format!("bandes : « {line} »");
            let (a, b) = f.split_once(" TO ").ok_or_else(bad)?;
            let k = c.rsplit('*').next().and_then(|v| v.parse().ok());
            sim.stripes = Some((
                a.parse().map_err(|_| bad())?,
                b.parse().map_err(|_| bad())?,
                k.ok_or_else(bad)?,
            ));
            continue;
        }
        for s in stmts {
            if let Some(rest) = s.strip_prefix("POKE ") {
                let (a, v) = rest.split_once(',').ok_or("POKE")?;
                let Ok(a) = a.parse::<u32>() else {
                    continue; // POKE B+I,A : chargement du bloc
                };
                match usr_args(v) {
                    Some(args) => sim.calls.push((Some(a), args?)),
                    None => {
                        if let Ok(v) = v.parse() {
                            sim.pokes.insert(a, v);
                        }
                    }
                }
            } else if let Some(args) = s.strip_prefix("R=").and_then(usr_args) {
                sim.calls.push((None, args?));
            }
        }
    }
    Ok(sim)
}

/// Scène attendue et codes `R` rangés en page 6 (adresse → code).
struct Expected {
    screen: Screen,
    colours: [u8; 5],
    objects: Vec<Placed>,
    multicolor: bool,
    results: BTreeMap<u32, u8>,
}

/// Effet attendu d'un appel `USR(B,S,F,X,Y)` (sprites logiciels) : code R.
fn draw_call(screen: &mut Screen, frames: &[Vec<Vec<u8>>], args: &[u32]) -> Result<u8, String> {
    let &[s, f, x, y] = args else {
        return Ok(3);
    };
    let Some(bytes) = frames.get(s as usize).and_then(|v| v.get(f as usize)) else {
        return Ok(2);
    };
    if y > 255 {
        return Ok(1);
    }
    let drawn = screen.draw(bytes, x, y).map_err(|e| e.to_string())?;
    Ok(if drawn { 0 } else { 1 })
}

/// Effet attendu d'un appel `USR(B)` ou `USR(B,S,F,N,X,Y)` (joueurs) :
/// code R.
fn pm_call(
    objects: &mut BTreeMap<u8, Placed>,
    frames: &[Vec<Vec<u8>>],
    args: &[u32],
    multicolor: bool,
    double_line: bool,
    reg: &dyn Fn(u32) -> u8,
) -> Result<u8, String> {
    if args.is_empty() {
        objects.clear();
        return Ok(0);
    }
    let &[s, f, n, x, y] = args else {
        return Ok(3);
    };
    let Some(bytes) = frames.get(s as usize).and_then(|v| v.get(f as usize)) else {
        return Ok(2);
    };
    let n_ok = if multicolor { n == 0 || n == 2 } else { n <= 4 };
    if x > 255 || !n_ok {
        return Ok(3);
    }
    let (h, _) = decode_player(bytes).map_err(|e| e.to_string())?;
    let zone = if double_line { 128 } else { 256 };
    if y > 255 || y + h > zone {
        return Ok(1);
    }
    let halves: Vec<&[u8]> = if multicolor {
        let (a, b) = bytes.split_at(bytes.len() / 2);
        vec![a, b]
    } else {
        vec![bytes]
    };
    for (k, half) in halves.into_iter().enumerate() {
        let obj = (n + k as u32) as u8;
        let (_, rows) = decode_player(half).map_err(|e| e.to_string())?;
        let (object, colour, size) = if obj == 4 {
            (PmObject::Fifth, reg(711), 0)
        } else {
            (
                PmObject::Player(obj),
                reg(704 + u32::from(obj)),
                reg(53256 + u32::from(obj)),
            )
        };
        objects.insert(
            obj,
            Placed {
                place: AtariPmPlacement {
                    object,
                    data_offset: 0,
                    hpos: x as u8,
                    y: y as u8,
                    size,
                    colour,
                },
                rows: rows.to_vec(),
            },
        );
    }
    Ok(0)
}

/// Calcule l'écran, les joueurs et les codes `R` d'après la simulation.
fn expected(p: &Project, sim: &Simulated, double_line: bool) -> Result<Expected, String> {
    let frames = frames_of(p)?;
    let bitmap = Bitmap::of_mode(&p.mode);
    // Sous les joueurs : GRAPHICS 7 (comme `Kind::screen`).
    let geometry = bitmap.unwrap_or(Bitmap {
        ppb: 4,
        width: 160,
        lines: 96,
        antic: 0x0D,
    });
    let mut screen = Screen {
        bitmap: geometry,
        bytes: vec![0; geometry.screen_bytes() as usize],
    };
    if let Some((a, b, k)) = sim.stripes {
        for row in a..=b {
            let v = (row % k) as u8;
            let byte = match (geometry.ppb, v) {
                (8, 0) => 0,
                (8, _) => 0xFF,
                _ => v * 0x55,
            };
            let at = (row * 40) as usize;
            screen
                .bytes
                .get_mut(at..at + 40)
                .ok_or("bandes hors de l'écran")?
                .fill(byte);
        }
    }
    let reg = |a: u32| sim.pokes.get(&a).map_or(0, |&v| v as u8);
    let multicolor = p.mode == "hw-multicolor";
    let mut objects = BTreeMap::new();
    let mut results = BTreeMap::new();
    for (target, args) in &sim.calls {
        let code = match bitmap {
            Some(_) => draw_call(&mut screen, &frames, args)?,
            None => pm_call(&mut objects, &frames, args, multicolor, double_line, &reg)?,
        };
        if let Some(t) = target {
            results.insert(*t, code);
        }
    }
    Ok(Expected {
        screen,
        colours: [reg(712), reg(708), reg(709), reg(710), reg(711)],
        objects: objects.into_values().collect(),
        multicolor,
        results,
    })
}

/// Exporte le cas dans `dir` ; retourne les fichiers.
fn export(dir: &Path, c: &Case) -> Result<Vec<OutputFile>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&c.project, "atari-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    Ok(files)
}

/// Fichier exporté de suffixe `suffix`.
fn file<'a>(files: &'a [OutputFile], suffix: &str) -> Result<&'a OutputFile, String> {
    files
        .iter()
        .find(|f| f.name.ends_with(suffix))
        .ok_or_else(|| format!("fichier {suffix} absent"))
}

/// En-tête d'un fichier `.BAS` (7 mots, relatifs à `LOMEM`) et mémoire du
/// programme (`VNTP` à `STARP`).
fn read_bas(bytes: &[u8]) -> Result<([u16; 7], &[u8]), String> {
    if bytes.len() < 14 {
        return Err("fichier .BAS tronqué".into());
    }
    let mut h = [0u16; 7];
    for (i, w) in h.iter_mut().enumerate() {
        *w = u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
    }
    Ok((h, &bytes[14..]))
}

/// Décalage de la ligne `number` dans la mémoire `memory` d'un `.BAS`
/// (relative à `VNTP`).
fn line_offset(memory: &[u8], header: [u16; 7], number: u32) -> Option<usize> {
    let mut at = usize::from(header[4].checked_sub(header[1])?);
    loop {
        let n = u32::from(u16::from_le_bytes([*memory.get(at)?, *memory.get(at + 1)?]));
        if n == number {
            return Some(at);
        }
        let len = usize::from(*memory.get(at + 2)?);
        if len == 0 || n >= 0x8000 {
            return None;
        }
        at += len;
    }
}

/// Préparation d'un cas : texte, `.BAS`, boucle finale, lignes de test,
/// résultat attendu.
struct Prepared<'a> {
    text: String,
    bas: &'a [u8],
    end: u32,
    tests: String,
    want: Expected,
}

fn prepare<'a>(c: &Case, files: &'a [OutputFile]) -> Result<Prepared<'a>, String> {
    let text = String::from_utf8_lossy(&file(files, "_lst.txt")?.bytes).into_owned();
    let bas = &file(files, ".BAS")?.bytes;
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let end = end_line(&listing)?;
    let tests = test_lines(&c.tests, end);
    // Lignes de test insérées avant la boucle finale : chacune déplace la
    // fin du programme (de la boucle à STARP) ; une taille multiple de 256
    // déclencherait le défaut de la révision B (module
    // `sprite_formats::basic::atari8`).
    let (header, memory) = read_bas(bas)?;
    let tail = line_offset(memory, header, end)
        .map(|at| memory.len() - at)
        .ok_or_else(|| format!("ligne {end} absente du .BAS"))?;
    if !c.tests.is_empty() && tail % 256 == 0 {
        return Err(format!(
            "cas {} : insertion avant la ligne {end} : {tail} octets déplacés, multiple de 256 (défaut de la révision B) ; changer le cas",
            c.tag
        ));
    }
    parse_listing(&tests, &mut listing)?;
    let sim = simulate(&listing, end)?;
    let double_line = c.options.contains(&"lignes=2");
    let want = expected(&c.project, &sim, double_line)?;
    Ok(Prepared {
        text,
        bas,
        end,
        tests,
        want,
    })
}

/// Lance un cas sur `driver` ; retourne (succès, lignes du rapport).
fn run_case(
    dir: &Path,
    roms: &Path,
    driver: &str,
    c: &Case,
    files: &[OutputFile],
) -> Result<(bool, Vec<String>), String> {
    let pre = prepare(c, files)?;
    let (header, memory) = read_bas(pre.bas)?;
    let io = dir.join(format!("io-{driver}"));
    let mame = dir.join(format!("mame-{driver}"));
    // Répertoire d'échange vidé : un résultat d'une exécution précédente
    // ne doit pas être relu. Absence tolérée.
    let _ = std::fs::remove_dir_all(&io);
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie1.txt"), &pre.text).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie3.txt"), format!("{}RUN\n", pre.tests))
        .map_err(|e| e.to_string())?;
    let lua = RUN_LUA
        .replace("@END@", &pre.end.to_string())
        .replace("@SAVE@", if c.save { "true" } else { "false" })
        .replace("@LIMIT@", &format!("{LIMIT:.1}"));
    let start = std::time::Instant::now();
    let status = launch_env(&mame, roms, driver, &lua, &[("AB_OUT", io.as_path())])?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut ok = fin.starts_with("boucle");
    let mut lines = Vec::new();
    // 1. Programme tapé = fichier .BAS.
    let prog = read("prog.bin")?;
    let ptrs: Vec<u16> = String::from_utf8_lossy(&read("pointeurs.txt")?)
        .lines()
        .filter_map(|l| l.trim().parse::<u16>().ok())
        .map(|p| p.wrapping_sub(LOMEM))
        .collect();
    let same_prog = prog == memory;
    // STMCUR (mot 5) désigne la dernière ligne tapée en mémoire, la ligne
    // directe dans le fichier : non comparé.
    let same_ptrs = ptrs.len() == 7
        && [0usize, 1, 2, 3, 4, 6]
            .iter()
            .all(|&i| ptrs[i] == header[i]);
    ok &= same_prog && same_ptrs;
    lines.push(format!(
        "  {driver} : programme tapé ({} lignes) : mémoire VNTP–STARP de {} octets {} au fichier .BAS ; pointeurs LOMEM à STARP (sauf STMCUR) {}",
        pre.text.lines().count(),
        prog.len(),
        if same_prog { "identique" } else { "DIFFÉRENTE" },
        if same_ptrs { "identiques" } else { "DIFFÉRENTS" }
    ));
    // 2. SAVE "C:" : en-tête et mémoire jusqu'à la ligne directe (qui
    // contient l'instruction SAVE elle-même) = fichier .BAS.
    if c.save {
        let saved = read("save.bin")?;
        let (h2, data) = read_bas(&saved)?;
        let stmcur = usize::from(header[5].wrapping_sub(header[1]));
        let same = h2[..6] == header[..6]
            && data.get(..stmcur) == memory.get(..stmcur)
            && data.get(stmcur..stmcur + 2) == Some(&DIRECT_LINE[..2]);
        ok &= same;
        lines.push(format!(
            "  {driver} : SAVE \"C:\" (écritures CIO relevées) : {} octets ; en-tête LOMEM à STMCUR et mémoire jusqu'à la ligne directe {}",
            saved.len(),
            if same { "identiques au .BAS" } else { "DIFFÉRENTS du .BAS" }
        ));
    }
    // 3. Codes R rangés en page 6.
    let res = read("res.bin").unwrap_or_default();
    if !pre.want.results.is_empty() {
        let mut codes_ok = true;
        let got: Vec<String> = pre
            .want
            .results
            .iter()
            .map(|(&addr, &code)| {
                let g = res.get((addr - 0x600) as usize).copied();
                codes_ok &= g == Some(code);
                format!("{addr}:{code}/{}", g.map_or("?".into(), |g| g.to_string()))
            })
            .collect();
        ok &= codes_ok;
        lines.push(format!(
            "  {driver} : codes R (adresse:attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 4. Écran.
    let scene = Scene {
        screen: &pre.want.screen,
        colours: pre.want.colours,
        objects: &pre.want.objects,
        double_line: c.options.contains(&"lignes=2"),
        multicolor: pre.want.multicolor,
    };
    let (bad, first) = compare(&mame.join(format!("snap/{driver}/0000.png")), &scene)
        .map_err(|e| format!("{e} ({status}) ; {fin}"))?;
    ok &= bad == 0;
    let eor = pre.want.multicolor
        && (0..CAPTURE.1)
            .any(|cy| (0..CAPTURE.0).any(|cx| matches!(scene.pixel(cx, cy), Some(Pixel::Eor))));
    lines.push(format!(
        "  {driver} : {fin} ; capture ↔ scène (lignes de balayage {FIRST_SCANLINE} à {LAST_SCANLINE}) : {bad} pixel(s) différent(s){} ({:.0} s)",
        if eor {
            " ; zone commune attendue à la couleur EOR de MAME"
        } else {
            ""
        },
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    Ok((ok, lines))
}

/// Sprite logiciel : `colours` couleurs, quelques pixels transparents.
fn paint_bitmap(colours: u32, seed: i32) -> Paint {
    Box::new(move |x, y| {
        if (x * 5 + y * 3 + seed) % 11 == 0 {
            None
        } else {
            Some(((x + 2 * y + seed) as u32) % colours)
        }
    })
}

/// Joueur : cadre et diagonales.
fn paint_player(seed: i32) -> Paint {
    Box::new(move |x, y| {
        Some(u32::from(
            x == 0 || x == 7 || y == 0 || (x + y + seed) % 3 == 0,
        ))
    })
}

/// Paire multicolore : les quatre valeurs (3 = zone commune).
fn paint_pair(seed: i32) -> Paint {
    Box::new(move |x, y| Some(((x / 2 + y / 3 + seed) % 4) as u32))
}

fn spec(w: u32, h: u32, frames: Vec<Paint>, own: Option<u32>) -> SpriteSpec {
    SpriteSpec {
        size: Size::new(w, h),
        frames,
        own,
    }
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en GRAPHICS 15 avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "atari-xl",
        "sw-gr15",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en GRAPHICS 15 (réparé), options par défaut, programme exporté tapé tel quel",
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            save: false,
            drivers: XL,
        },
        Case {
            tag: "gr15",
            title: "GRAPHICS 15 : sprites 16×16 (2 frames) et 13×9, décalages 0 à 3, codes R, SAVE \"C:\", memoire=64",
            project: project(
                "sw-gr15",
                Some(&[0x00, 0x46, 0xCA, 0x1E]),
                &[
                    spec(16, 16, vec![paint_bitmap(4, 0), paint_bitmap(4, 5)], None),
                    spec(13, 9, vec![paint_bitmap(4, 2)], None),
                ],
            )?,
            options: vec![],
            tests: vec![
                "POKE 1536,USR(B,9,0,8,100):POKE 1537,USR(B,0,9,8,100):POKE 1538,USR(B,0,0,145,100)",
                "POKE 1539,USR(B,1,0,147,183):POKE 1540,USR(B,1,0,10,184):POKE 1541,USR(B,0,0)",
                "POKE 1542,USR(B,1,0,1,183):POKE 1543,USR(B,0,1,144,176):POKE 1544,USR(B,0,0,0,256)",
            ],
            save: true,
            drivers: XL,
        },
        Case {
            tag: "gr7-16k",
            title: "GRAPHICS 7 : sprite 13×9 (2 frames), memoire=16 (600XL de base)",
            project: project(
                "sw-gr7",
                Some(&[0x92, 0x28, 0xCA, 0x0E]),
                &[spec(
                    13,
                    9,
                    vec![paint_bitmap(4, 1), paint_bitmap(4, 7)],
                    None,
                )],
            )?,
            options: vec!["memoire=16"],
            tests: vec![
                "POKE 1536,USR(B,0,1,147,87):POKE 1537,USR(B,0,1,148,87):POKE 1538,USR(B,0,1,3,0)",
            ],
            save: false,
            drivers: BOTH,
        },
        Case {
            tag: "gr8",
            title: "GRAPHICS 8 : sprites 24×20 et 9×5 (3 frames), memoire=64",
            project: project(
                "sw-gr8",
                Some(&[0x94, 0x9E]),
                &[
                    spec(24, 20, vec![paint_bitmap(2, 0)], None),
                    spec(
                        9,
                        5,
                        vec![paint_bitmap(2, 3), paint_bitmap(2, 4), paint_bitmap(2, 6)],
                        None,
                    ),
                ],
            )?,
            options: vec![],
            tests: vec![
                "POKE 1536,USR(B,1,2,309,187):POKE 1537,USR(B,1,2,312,0):POKE 1538,USR(B,1,1,5,3)",
            ],
            save: false,
            drivers: XL,
        },
        Case {
            tag: "joueurs-16k",
            title: "joueurs 8×24 (3 frames) et 8×16 (2 frames) en joueurs 0 à 3 et missiles, simple ligne, codes R, SAVE \"C:\", memoire=16",
            project: project(
                "hw-player",
                Some(&[0x00, 0x1A]),
                &[
                    spec(
                        8,
                        24,
                        vec![paint_player(0), paint_player(1), paint_player(2)],
                        None,
                    ),
                    spec(8, 16, vec![paint_player(1), paint_player(2)], Some(0x86)),
                ],
            )?,
            options: vec!["memoire=16"],
            tests: vec![
                "POKE 1536,USR(B,9,0,0,60,40):POKE 1537,USR(B,0,0,5,60,40):POKE 1538,USR(B,0,0,0,256,40)",
                "POKE 1539,USR(B,0,0,0,60,233):POKE 1540,USR(B,0,0,0):POKE 1541,USR(B,1,1,3,192,231)",
            ],
            save: true,
            drivers: BOTH,
        },
        Case {
            tag: "joueurs-double",
            title: "joueurs 8×24 (2 frames) en double ligne, memoire=64",
            project: project(
                "hw-player",
                Some(&[0x00, 0x46]),
                &[spec(8, 24, vec![paint_player(0), paint_player(2)], None)],
            )?,
            options: vec!["lignes=2"],
            tests: vec!["POKE 1536,USR(B,0,1,2,100,105):POKE 1537,USR(B,0,1,2,100,104)"],
            save: false,
            drivers: XL,
        },
        Case {
            tag: "paires-16k",
            title: "paires multicolores 8×24 (2 frames), memoire=16 ; zone commune : couleur EOR de MAME",
            project: project(
                "hw-multicolor",
                None,
                &[spec(8, 24, vec![paint_pair(0), paint_pair(1)], None)],
            )?,
            options: vec!["memoire=16"],
            tests: vec!["POKE 1536,USR(B,0,0,1,60,40):POKE 1537,USR(B,0,0,4,60,40)"],
            save: false,
            drivers: BOTH,
        },
    ])
}

/// Mode sonde : texte `text` tapé tel quel.
fn probe(dir: &Path, roms: &Path, text: &str) -> Result<Outcome, String> {
    let driver = std::env::var("ATARI_BASIC_DRIVER").unwrap_or_else(|_| "a800xl".into());
    let run = dir.join("sonde");
    let status = launch_env(
        &run,
        roms,
        &driver,
        PROBE_LUA,
        &[("AB_TEXT", Path::new(text)), ("AB_OUT", &run)],
    )?;
    Ok(Outcome {
        name: "atari-basic",
        ok: true,
        details: vec![format!("sonde : {} ({status})", run.display())],
    })
}

/// Cible `atari-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes ou de CRC inattendu, export refusé, fichiers
/// de résultat absents.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let dir = work_dir("atari-basic")?;
    let links = RomLinks::create(&dir)?;
    let roms = links.path().to_path_buf();
    if let Ok(text) = std::env::var("ATARI_BASIC_PROBE") {
        return probe(&dir, &roms, &text);
    }
    let only = std::env::var("ATARI_BASIC_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, BASIC révision B intégré ; ROM de l'utilisateur (CRC contrôlés) par liens symboliques temporaires ; programmes tapés au clavier (natkeyboard)"
    )];
    let mut ok = true;
    for c in cases()? {
        if only.as_deref().is_some_and(|o| o != c.tag) {
            continue;
        }
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        let files = export(&d, &c)?;
        for driver in c.drivers {
            let (good, lines) = run_case(&d, &roms, driver, &c, &files)?;
            ok &= good;
            details.extend(lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    drop(links);
    Ok(Outcome {
        name: "atari-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque cas s'exporte, se simule et attend au moins un code R ; le
    /// fichier `.BAS` a un en-tête cohérent.
    #[test]
    fn cases_export_and_simulate() {
        for c in cases().unwrap() {
            let opts = ExportOptions::parse(c.options.iter().copied()).unwrap();
            let files =
                run_export_with(&c.project, "atari-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            assert_eq!(pre.want.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            assert!(
                pre.tests.lines().all(|l| l.len() <= 104),
                "{} : ligne de test trop longue",
                c.tag
            );
            let (h, m) = read_bas(pre.bas).unwrap();
            assert_eq!(
                h[1],
                sprite_formats::basic::atari8::VNTP - LOMEM,
                "{}",
                c.tag
            );
            assert_eq!(usize::from(h[6] - h[1]), m.len(), "{}", c.tag);
        }
    }

    /// Simulation : appels, bandes et `POKE` relevés ; codes calculés.
    #[test]
    fn simulation_of_a_small_program() {
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 POKE 712,0:POKE 708,40\n20 FOR I=6 TO 9:COLOR I-INT(I/4)*4:PLOT 0,I:DRAWTO 159,I:NEXT I\n30 R=USR(B,0,0,8,6)\n38 POKE 1536,USR(B,5,0,0,0)\n40 POKE 77,0:GOTO 40\n50 DATA 1,2\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing).unwrap(), 40);
        let sim = simulate(&listing, 40).unwrap();
        assert_eq!(sim.stripes, Some((6, 9, 4)));
        assert_eq!(sim.pokes.get(&708), Some(&40));
        assert_eq!(
            sim.calls,
            vec![(None, vec![0, 0, 8, 6]), (Some(1536), vec![5, 0, 0, 0])]
        );
        assert_eq!(test_lines(&["A", "B"], 40), "38 A\n39 B\n");
    }
}
