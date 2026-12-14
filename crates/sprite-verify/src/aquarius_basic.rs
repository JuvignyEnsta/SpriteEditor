//! Vérification Mattel Aquarius et Aquarius II : programmes BASIC de
//! l'export `aquarius-basic` (ADR-100), **tapés au clavier** ou chargés par
//! `CLOAD` depuis la cassette `.caq` exportée, dans **MAME** 0.264 sans
//! fenêtre (pilotes `aquarius`, ROM S2 et S1, et `aquarius2`), puis lancés
//! par `RUN` ; capture comparée pixel par pixel à l'écran attendu.
//!
//! ROM : celles de la cible `aquarius` (lues en place par `-rompath`,
//! `aquarius2` par le lien symbolique temporaire de
//! [`crate::aquarius::Aquarius2Link`], supprimé à la fin de l'exécution).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : `RETURN` à « Press RETURN key to
//! start », puis programme **tapé** ligne par ligne (`natkeyboard` ; après
//! chaque ligne, attente que `VARTAB` (`$38D6`) change, puis 0,5 s) ou
//! **chargé** par `CLOAD"NOM"` (`RETURN` à « Press `<PLAY>` », lecture de la
//! cassette, attente que `VARTAB − TXTTAB` atteigne la taille attendue) ;
//! mémoire de `TXTTAB` à `VARTAB − 1` copiée et comparée au programme
//! tokenisé par l'éditeur pour le `TXTTAB` de la ROM ; frappe des lignes de
//! test (codes `R` rangés par `POKE` dans l'espace des chaînes, que le
//! programme n'emploie pas : 16 octets sous `MEMSIZ`, remplis de 255 par la
//! première ligne de test), puis de `RUN` ; quand `CURLIN` (`$384D`) vaut
//! la ligne de la boucle finale pendant 30 images, copie des codes, capture
//! et sortie ; arrêt anticipé si l'écran montre un message (refus attendu,
//! « Error », message des `DATA`) ou si le BASIC revient au mode direct.
//!
//! Attendu : programme simulé (remplissage du fond, appels `GOSUB` avec
//! leurs `S`, `F`, `X`, `Y`), écran calculé par le modèle
//! (`native::aquarius::Screen`) avec les frames encodées par l'encodeur de
//! `aquarius-blocks`, indépendamment du programme ; codes calculés d'après
//! la règle du sous-programme ; `MEMSIZ` après le `CLEAR` du programme.
//!
//! `AQUARIUS_BASIC_CASE` = étiquette : un seul cas. `AQUARIUS_BASIC_PAD` =
//! octets de `REM` ajoutés au cas `limite` (sonde de la marge réelle).

use crate::alice_basic::{end_line, file, file_path, number, parse_listing, test_lines};
use crate::aquarius::{Aquarius2Link, Machine, aquarius2_zip, compare, rom_dir, romset_ok};
use crate::dragon::launch;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::aquarius::{CLOAD_SLACK, MAX_TEXT_LINE};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::aquarius::{Memory, Screen, encode_frame, program_bytes, read_caq};
use sprite_hardware::profiles::aquarius::color_byte;
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange ;
/// `@CLOAD@` : nom de la cassette à charger (vide : programme tapé) ;
/// `@LOADED@` : `VARTAB − TXTTAB` attendu après `CLOAD` ; `@END@` : ligne de
/// la boucle finale (0 : refus attendu) ; `@RES@` : adresse des codes ;
/// `@LIMIT@` : temps émulé maximal ; `@MSG@` : message de refus attendu ;
/// `@DATAMSG@` : message des `DATA`.
const RUN_LUA: &str = r#"-- sprite-verify : programme Aquarius tapé ou chargé, puis lancé.
D = D or { step = 0, i = 1, wait = 0, n = 0, m = 0, posted = false }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local CLOAD, LOADED, END_LINE, RES = "@CLOAD@", @LOADED@, @END@, @RES@
local MSG, DATA_MSG = "@MSG@", "@DATAMSG@"
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
-- Frappe ligne par ligne : chaque ligne est postée, puis on attend la fin
-- de la frappe et que VARTAB change (ligne rangée), ou 3 s (commande).
local function typer(text, t)
  if kb.is_posting then D.wait = t + 0.3; return false end
  if t < D.wait then return false end
  if D.posted then
    if w(0x38D6) == D.vt and t < D.wait + 3.0 then return false end
    D.posted = false; D.wait = t + 0.5; return false
  end
  if D.i > #text then return true end
  local e = text:find("\n", D.i, true) or (#text + 1)
  local line = text:sub(D.i, e - 1); D.i = e + 1
  D.vt = w(0x38D6); D.posted = (line:match("^%d") ~= nil)
  if line == "RUN" then D.run = t end
  kb:post(line .. "\r"); D.wait = t + 0.3
  return false
end
-- Texte de l'écran (rangées 0 à 24) ; « | » entre les rangées.
local function screen()
  local c = {}
  for row = 0, 24 do
    for x = 0, 39 do
      local b = mem:read_u8(0x3000 + 40 * row + x)
      if b >= 32 and b < 127 then c[#c + 1] = string.char(b) else c[#c + 1] = "." end
    end
    c[#c + 1] = "|"
  end
  return table.concat(c)
end
local function dump(name, a, n)
  local f = assert(io.open(out .. "/" .. name, "wb"))
  for k = 0, n - 1 do f:write(string.char(mem:read_u8(a + k))) end
  f:close()
end
local function fin(why, t)
  if RES > 0 then dump("res.bin", RES, 16) end
  local f = assert(io.open(out .. "/texte.txt", "w")); f:write(screen()); f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), CURLIN=%d, TXTTAB=%04X, VARTAB=%04X, ARYEND=%04X, pile=%04X, MEMSIZ=%d, SP=%04X\n",
    why, t, D.run or 0, w(0x384D), w(0x384F), w(0x38D6), w(0x38DA), w(0x384B), w(0x38AD), cpu.state["SP"].value))
  f:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
local function body()
  local t = manager.machine.time:as_double()
  if D.step == 9 then return end
  if t > @LIMIT@ then D.step = 9; fin("limite", t); return end
  kb.in_use = true
  if D.step == 0 then
    if t >= 2.0 then kb:post('\r'); D.step = 1; D.wait = t + 2.0 end
  elseif D.step == 1 and t >= D.wait then
    local f = assert(io.open(out .. "/demarrage.txt", "w"))
    f:write(string.format("TXTTAB=%04X VARTAB=%04X MEMSIZ=%04X pile=%04X\n", w(0x384F), w(0x38D6), w(0x38AD), w(0x384B)))
    f:close()
    if CLOAD ~= "" then kb:post('CLOAD"' .. CLOAD .. '"\r'); D.step = 2
    else D.step = 3; D.wait = t end
  elseif D.step == 2 and not kb.is_posting then
    D.step = 20; D.wait = t + 1.0
  elseif D.step == 20 and t >= D.wait then
    kb:post('\r')
    for _, c in pairs(manager.machine.cassettes) do c:play() end
    D.step = 21
  elseif D.step == 21 and w(0x38D6) - w(0x384F) == LOADED then
    D.step = 4; D.wait = t + 1.0
  elseif D.step == 3 then
    if typer(text1, t) then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 4 and t >= D.wait then
    local tx = w(0x384F)
    dump("prog.bin", tx, w(0x38D6) - tx)
    local f = assert(io.open(out .. "/txttab.txt", "w")); f:write(string.format("%d\n", tx)); f:close()
    D.i = 1; D.step = 5; D.wait = t + 0.5
  elseif D.step == 5 then
    if typer(text2, t) then D.step = 7 end
  elseif D.step == 7 then
    local cur = w(0x384D)
    if END_LINE > 0 and cur == END_LINE then D.n = D.n + 1
    elseif cur == 0xFFFF and t > D.run + 2.0 then D.m = D.m + 1
    else D.n = 0; D.m = 0 end
    if D.n >= 30 then D.step = 9; fin("boucle finale atteinte", t); return end
    if t > D.run + 2.0 and t >= (D.look or 0) then
      D.look = t + 1.0
      local txt = screen()
      if MSG ~= "" and txt:find(MSG, 1, true) then D.step = 9; fin("message affiché", t); return
      elseif txt:find("Error", 1, true) or txt:find(DATA_MSG, 1, true) then D.step = 9; fin("erreur affichée", t); return end
    end
    if D.m >= 30 then D.step = 9; fin("retour au mode direct", t) end
  end
end
sub = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 20000.0;

/// Message des `DATA` (export en français).
const DATA_MESSAGE: &str = "ERREUR DANS LES DATA";

/// Première ligne de test : zone des codes remplie de 255 (`@R` = son
/// adresse).
const FILL_RESULTS: &str = "FOR K=0 TO 15:POKE @R+K,255:NEXT K";

/// Peinture d'une frame : code de couleur en `(x, y)`, `None` =
/// transparent.
type Paint = Box<dyn Fn(i32, i32) -> Option<u32>>;

/// Chargement du programme dans l'émulateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Texte `.bas` tapé au clavier.
    Typed,
    /// Cassette `.caq` chargée par `CLOAD`.
    Cload,
}

/// Un cas : projet, options d'export, lignes de test (numérotées avant la
/// boucle finale ; `@` = ligne du sous-programme, `@R` = adresse des codes),
/// exécutions, message de refus attendu.
struct Case {
    tag: &'static str,
    title: String,
    project: Project,
    options: Vec<&'static str>,
    tests: Vec<String>,
    runs: Vec<(Machine, Load)>,
    refusal: Option<String>,
}

/// Bloc (0 à 5) d'un point d'une cellule : rangées de 3, 2 et 3 lignes.
fn block_of(x: i32, y: i32) -> u32 {
    crate::aquarius::block_of(x, y) as u32
}

/// Cellules de deux couleurs (encre et papier selon la cellule et la
/// graine), motif de blocs variable, une cellule sur `hole` transparente
/// (0 : aucune).
fn mosaic(seed: u32, hole: u32) -> Paint {
    Box::new(move |x, y| {
        let n = (x / 8) as u32 * 3 + (y / 8) as u32 * 5 + seed;
        if hole > 0 && n.is_multiple_of(hole) {
            return None;
        }
        let lit = (block_of(x, y) + n).is_multiple_of(3) || (n / 5 + block_of(x, y)) % 4 == 1;
        Some(if lit { n % 16 } else { (n / 3 + 9) % 16 })
    })
}

/// Projet `aquarius` de plusieurs sprites (`specs` : taille et peinture de
/// chaque frame).
fn project(specs: &[(Size, Vec<Paint>)]) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = crate::aquarius::project(first.0, |_, _| Some(0))?;
    let sheet = &mut p.sheets[0];
    sheet.sprites.clear();
    for (n, (size, paints)) in specs.iter().enumerate() {
        let mut s = Sprite::new(format!("S{n}"), *size, 0).map_err(|e| e.to_string())?;
        let anim = &mut s.animations[0];
        for _ in 1..paints.len() {
            anim.duplicate_frame(0).map_err(|e| e.to_string())?;
        }
        for (frame, paint) in anim.frames.iter_mut().zip(paints) {
            for pt in size.rect().points() {
                let ink = paint(pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
                frame.paint(pt, ink, Transparency::Mask);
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

/// Frames `.aqf` de chaque sprite (encodeur de `aquarius-blocks`,
/// indépendant du programme exporté), par sprite puis par frame.
type Frames = Vec<Vec<Vec<u8>>>;

fn encoded(p: &Project) -> Result<Frames, String> {
    let (_, mode) = find_mode("aquarius", "sw-blocks").ok_or("profil aquarius absent")?;
    p.sheets[0]
        .sprites
        .iter()
        .map(|s| {
            let cc = ColorContext::for_sprite(mode, p, s);
            s.animations[0]
                .frames
                .iter()
                .map(|f| encode_frame(&cc, f, Transparency::Mask))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
        .collect()
}

/// Première ligne du sous-programme d'affichage.
fn draw_line(listing: &BTreeMap<u32, String>) -> Result<u32, String> {
    listing
        .iter()
        .find(|(_, l)| l.starts_with("R=3:IF S<0"))
        .map(|(n, _)| *n)
        .ok_or_else(|| "sous-programme d'affichage absent".into())
}

/// `MEMSIZ` posé par le `CLEAR 50,M` du programme.
fn memsize(listing: &BTreeMap<u32, String>) -> Result<u32, String> {
    listing
        .values()
        .find_map(|l| l.strip_prefix("CLEAR 50,"))
        .and_then(|r| r.split(':').next())
        .ok_or("CLEAR absent")
        .and_then(|m| number(m).map(|v| v as u32).map_err(|_| "CLEAR illisible"))
        .map_err(str::to_owned)
}

/// Appel simulé : `S`, `F`, `X`, `Y`, adresse de rangement de `R`.
type Call = ([f64; 4], Option<u32>);

/// Effets attendus d'un programme : remplissage du fond, appels.
#[derive(Debug, Default, PartialEq)]
struct Simulated {
    background: bool,
    calls: Vec<Call>,
}

/// Exécution simulée jusqu'à la boucle finale (conditions `IF` de la
/// préparation supposées fausses : mémoire présente, somme juste).
fn simulate(
    listing: &BTreeMap<u32, String>,
    end: u32,
    d: u32,
    fill: &str,
) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    let mut vars = [0f64; 4];
    let gosub = format!("GOSUB {d}");
    for line in listing.range(..end).map(|(_, l)| l) {
        if line.starts_with("FOR J=0 TO 24:FOR I=0 TO 39:") {
            sim.background = true;
        }
        if line.starts_with("REM ") || line == fill || !line.contains(&gosub) {
            continue;
        }
        for st in line.split(':') {
            if let Some((name, v)) = st.split_once('=')
                && let Some(k) = ["S", "F", "X", "Y"].iter().position(|n| *n == name)
            {
                vars[k] = number(v)?;
            } else if st == gosub {
                sim.calls.push((vars, None));
            } else if let Some(r) = st.strip_prefix("POKE ").and_then(|r| r.strip_suffix(",R")) {
                let a = number(r)? as u32;
                if let Some(c) = sim.calls.last_mut() {
                    c.1 = Some(a);
                }
            } else {
                return Err(format!("instruction « {st} » non simulée"));
            }
        }
    }
    Ok(sim)
}

/// Code attendu du sous-programme pour `S`, `F`, `X`, `Y` et effet sur
/// l'écran (3 si un argument est négatif ou non entier, 2 si le sprite ou
/// la frame n'existe pas, 1 si la frame déborde).
fn call(screen: &mut Screen, frames: &Frames, v: [f64; 4]) -> Result<u8, String> {
    if v.iter().any(|x| *x < 0.0 || x.fract() != 0.0) {
        return Ok(3);
    }
    let Some(bytes) = frames.get(v[0] as usize).and_then(|f| f.get(v[1] as usize)) else {
        return Ok(2);
    };
    let (w, h) = (f64::from(bytes[0]), f64::from(bytes[1]));
    if v[2] + w > 40.0 || v[3] + h > 24.0 {
        return Ok(1);
    }
    if !screen
        .draw(bytes, v[2] as u8, v[3] as u8)
        .map_err(|e| e.to_string())?
    {
        return Err("modèle et règle du sous-programme diffèrent".into());
    }
    Ok(0)
}

/// Écran attendu (codes de couleur, 352×232) et codes rangés (adresse →
/// code).
struct Expected {
    screen: Vec<u8>,
    results: BTreeMap<u32, u8>,
}

fn expected(p: &Project, sim: &Simulated) -> Result<Expected, String> {
    if !sim.background {
        return Err("remplissage du fond absent".into());
    }
    let frames = encoded(p)?;
    let mut screen = Screen::new();
    for n in 0..1000usize {
        let c = ((n % 40 + n / 40) % 16) as u8;
        screen.chars[n] = 0xA0;
        screen.colors[n] = color_byte(c, c);
    }
    let mut results = BTreeMap::new();
    for &(v, target) in &sim.calls {
        let code = call(&mut screen, &frames, v)?;
        if let Some(t) = target {
            results.insert(t, code);
        }
    }
    Ok(Expected {
        screen: screen.render().map_err(|e| e.to_string())?,
        results,
    })
}

/// Exporte le cas dans `dir` ; retourne les fichiers.
fn export(dir: &Path, c: &Case) -> Result<Vec<OutputFile>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&c.project, "aquarius-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    Ok(files)
}

/// Lignes `(numéro, texte)` d'un listing.
fn numbered(listing: &BTreeMap<u32, String>) -> Vec<(u16, &str)> {
    listing
        .iter()
        .map(|(n, l)| (*n as u16, l.as_str()))
        .collect()
}

/// Ligne de test où `@R+k` (puis `@R`) devient l'adresse du code `k`.
fn results_address(line: &str, res: u32) -> String {
    let mut out = line.to_owned();
    for k in (1..16).rev() {
        out = out.replace(&format!("@R+{k}"), &(res + k).to_string());
    }
    out.replace("@R", &res.to_string())
}

/// Préparation d'un cas : texte, cassette, boucle finale, lignes de test,
/// résultat attendu.
struct Prepared {
    text: String,
    listing: BTreeMap<u32, String>,
    cas_name: String,
    program_len: usize,
    end: u32,
    memsize: u32,
    res: u32,
    tests: String,
    want: Option<Expected>,
}

fn prepare(c: &Case, files: &[OutputFile], pad: usize) -> Result<Prepared, String> {
    let mut text = String::from_utf8_lossy(&file(files, ".bas")?.bytes).into_owned();
    let tape = read_caq(&file(files, ".caq")?.bytes).map_err(|e| e.to_string())?;
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let tokens = program_bytes(
        sprite_hardware::profiles::aquarius::basic::TXTTAB_S2,
        &numbered(&listing),
    );
    // CLOAD range jusqu'au dixième octet nul : les trois derniers du
    // programme et sept de la fin de la cassette.
    if tape.data[..tape.data.len() - CLOAD_SLACK] != tokens[..] {
        return Err(format!(
            "cassette : programme différent du texte tokenisé ({} octets relus, {} attendus)",
            tape.data.len() - CLOAD_SLACK,
            tokens.len()
        ));
    }
    let end = end_line(&listing);
    if end == 0 {
        return Err("boucle finale absente".into());
    }
    let memsize = memsize(&listing)?;
    let res = memsize - 16;
    // Programme exporté seul (sans les lignes de test, tapées après le
    // chargement).
    let exported = listing.clone();
    if pad > 0 {
        // Sonde : une ligne REM de `pad` octets en mémoire juste avant la
        // boucle finale (texte seulement, cas tapé).
        let n = end - 1;
        let body = "X".repeat(pad.saturating_sub(5 + 2).min(MAX_TEXT_LINE - 12));
        text.push_str(&format!("{n} REM {body}\n"));
    }
    let (tests, want) = if c.refusal.is_some() {
        (String::new(), None)
    } else {
        let d = draw_line(&listing)?;
        let fill = FILL_RESULTS.replace("@R", &res.to_string());
        let mut all = Vec::new();
        if !c.tests.is_empty() {
            all.push(fill.clone());
            all.extend(c.tests.iter().map(|t| results_address(t, res)));
        }
        let tests = test_lines(&all, end, d);
        parse_listing(&tests, &mut listing)?;
        let sim = simulate(&listing, end, d, &fill)?;
        (tests, Some(expected(&c.project, &sim)?))
    };
    Ok(Prepared {
        text,
        listing: exported,
        cas_name: tape.name,
        program_len: tokens.len(),
        end,
        memsize,
        res,
        tests,
        want,
    })
}

/// Lance un cas sur `machine` ; retourne (succès, lignes du rapport).
fn run_case(
    dir: &Path,
    roms: &Path,
    (machine, load): (Machine, Load),
    c: &Case,
    pre: &Prepared,
) -> Result<(bool, Vec<String>), String> {
    let label = format!(
        "{}-{}k{}",
        machine.driver(),
        machine.memory().kib(),
        match (machine, load) {
            (Machine::S1(_), Load::Cload) => "-s1-cload",
            (Machine::S1(_), Load::Typed) => "-s1",
            (_, Load::Cload) => "-cload",
            (_, Load::Typed) => "",
        }
    );
    let io = dir.join(format!("io-{label}"));
    let mame = dir.join(format!("mame-{label}"));
    // Répertoires d'une exécution précédente : à refaire. Absence tolérée.
    let _ = std::fs::remove_dir_all(&io);
    let _ = std::fs::remove_dir_all(&mame);
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie1.txt"), &pre.text).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie2.txt"), format!("{}RUN\n", pre.tests))
        .map_err(|e| e.to_string())?;
    let lua = RUN_LUA
        .replace(
            "@CLOAD@",
            if load == Load::Cload {
                &pre.cas_name
            } else {
                ""
            },
        )
        .replace("@LOADED@", &(pre.program_len + CLOAD_SLACK).to_string())
        .replace(
            "@END@",
            &if c.refusal.is_some() { 0 } else { pre.end }.to_string(),
        )
        .replace(
            "@RES@",
            &if c.tests.is_empty() { 0 } else { pre.res }.to_string(),
        )
        .replace("@LIMIT@", &format!("{LIMIT:.1}"))
        .replace("@MSG@", c.refusal.as_deref().unwrap_or(""))
        .replace("@DATAMSG@", DATA_MESSAGE)
        .replace(
            "@OUT@",
            &std::path::absolute(&io)
                .map_err(|e| e.to_string())?
                .display()
                .to_string(),
        );
    let cas = file_path(dir, ".caq")?;
    let start = std::time::Instant::now();
    let args = machine.args();
    let status = launch(&mame, roms, machine.driver(), &lua, Some(&cas), &args)?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut lines = Vec::new();
    // 1. Programme en mémoire = programme tokenisé par l'éditeur pour le
    // TXTTAB de la ROM (CLOAD : sept octets nuls de plus).
    let prog = read("prog.bin").map_err(|e| format!("{e} ({status}) ; {fin}"))?;
    let txttab: u16 = String::from_utf8_lossy(&read("txttab.txt")?)
        .trim()
        .parse()
        .map_err(|_| "TXTTAB illisible".to_string())?;
    let mut typed = BTreeMap::new();
    parse_listing(&pre.text, &mut typed)?;
    let want_prog = program_bytes(
        txttab,
        &numbered(if load == Load::Typed {
            &typed
        } else {
            &pre.listing
        }),
    );
    let slack = if load == Load::Cload { CLOAD_SLACK } else { 0 };
    let same_prog = prog.len() == want_prog.len() + slack
        && prog[..want_prog.len()] == want_prog[..]
        && prog[want_prog.len()..].iter().all(|&b| b == 0);
    let mut ok = same_prog && txttab == machine.txttab();
    lines.push(format!(
        "  {label} : programme {} ({} octets en ${txttab:04X}{}) {} au programme tokenisé par l'éditeur",
        if load == Load::Cload {
            format!("chargé par CLOAD\"{}\"", pre.cas_name)
        } else {
            format!("tapé ({} lignes)", pre.text.lines().count())
        },
        want_prog.len(),
        if slack > 0 {
            format!(", VARTAB = TXTTAB + {}", prog.len())
        } else {
            String::new()
        },
        if same_prog { "identique" } else { "DIFFÉRENT" }
    ));
    let text = String::from_utf8_lossy(&read("texte.txt").unwrap_or_default()).into_owned();
    let rows: Vec<&str> = text
        .split('|')
        .map(|r| r.trim_matches('.').trim())
        .filter(|r| !r.is_empty())
        .collect();
    if let Some(msg) = &c.refusal {
        let shown = text.contains(msg.as_str());
        ok &= shown && fin.starts_with("message");
        lines.push(format!(
            "  {label} : {fin} ; message « {msg} » {} à l'écran ({:.0} s)",
            if shown { "affiché" } else { "ABSENT" },
            start.elapsed().as_secs_f64()
        ));
        return Ok((ok, lines));
    }
    let want = pre.want.as_ref().ok_or("attendu absent")?;
    if !fin.starts_with("boucle") {
        ok = false;
        lines.push(format!("  {label} : écran : {}", rows.join(" | ")));
    }
    // 2. MEMSIZ après le CLEAR du programme.
    let memsize_ok = fin.contains(&format!("MEMSIZ={},", pre.memsize));
    ok &= memsize_ok;
    // 3. Codes du sous-programme.
    if !want.results.is_empty() {
        let res = read("res.bin").unwrap_or_default();
        let mut codes_ok = true;
        let got: Vec<String> = want
            .results
            .iter()
            .map(|(&addr, &code)| {
                let g = res.get((addr - pre.res) as usize).copied();
                codes_ok &= g == Some(code);
                format!("{code}/{}", g.map_or("?".into(), |g| g.to_string()))
            })
            .collect();
        ok &= codes_ok;
        lines.push(format!(
            "  {label} : codes R (attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 4. Écran entier.
    let (bad, first) = compare(
        &mame.join(format!("snap/{}/0000.png", machine.driver())),
        &want.screen,
    )
    .map_err(|e| format!("{e} ({status}) ; {fin}"))?;
    ok &= bad == 0;
    lines.push(format!(
        "  {label} : {fin} ; MEMSIZ {} ; capture ↔ modèle : {bad} pixel(s) différent(s) ({:.0} s)",
        if memsize_ok { "conforme" } else { "DIFFÉRENT" },
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    Ok((ok, lines))
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en `aquarius`/`sw-blocks` avec réparation (comme `sprite-cli
/// convert --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "aquarius",
        "sw-blocks",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Place libre annoncée par le manifeste de l'export (`options`) ; erreur
/// si l'export est refusé.
fn spare_of(p: &Project, options: &[&str]) -> Result<usize, String> {
    let opts = ExportOptions::parse(options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(p, "aquarius-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    let manifest = String::from_utf8_lossy(&file(&files, ".manifest.txt")?.bytes).into_owned();
    manifest
        .lines()
        .find_map(|l| {
            let i = l.find(" octet(s) libre(s)")?;
            l[..i].rsplit(' ').next()?.parse().ok()
        })
        .ok_or_else(|| "place libre absente du manifeste".into())
}

/// Projet `memoire=4` dont le programme laisse le moins de place libre :
/// sprite de `w`×`h` cellules ; pour chaque largeur, la plus grande hauteur
/// acceptée, puis la largeur qui laisse le moins de place.
fn limit_project() -> Result<(Project, usize), String> {
    let make = |w: u32, h: u32| project(&[(Size::new(8 * w, 8 * h), vec![mosaic(4, 5)])]);
    let mut best: Option<(usize, u32, u32)> = None;
    for w in 1..=40 {
        let (mut lo, mut hi) = (0u32, 25u32);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if spare_of(&make(w, mid)?, &[]).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            continue;
        }
        let spare = spare_of(&make(w, lo)?, &[])?;
        if best.is_none_or(|(s, _, _)| spare < s) {
            best = Some((spare, w, lo));
        }
    }
    let (spare, w, h) = best.ok_or("aucun projet limite")?;
    Ok((make(w, h)?, spare))
}

/// Lignes de test des codes (`@` = ligne du sous-programme, `@R` = zone des
/// codes) pour un sprite 0 de `w`×`h` cellules et 2 frames, sprite 1 d'une
/// frame : 12 codes.
fn code_tests(w: u32, h: u32) -> Vec<String> {
    let (r, b) = (40 - w, 24 - h);
    vec![
        "S=9:F=0:X=0:Y=0:GOSUB @:POKE @R,R".into(),
        "S=0:F=9:GOSUB @:POKE @R+1,R".into(),
        "F=1:X=-1:GOSUB @:POKE @R+2,R:X=0.5:GOSUB @:POKE @R+3,R".into(),
        "X=0:S=0.5:GOSUB @:POKE @R+4,R:S=0:Y=-2:GOSUB @:POKE @R+5,R".into(),
        format!(
            "Y=0:X={}:GOSUB @:POKE @R+6,R:X=0:Y={}:GOSUB @:POKE @R+7,R",
            r + 1,
            b + 1
        ),
        format!("X={r}:Y={b}:GOSUB @:POKE @R+8,R:X=1E9:GOSUB @:POKE @R+9,R"),
        "S=1:F=0:X=0:Y=0:GOSUB @:POKE @R+10,R:F=1:GOSUB @:POKE @R+11,R".into(),
    ]
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    use Load::{Cload, Typed};
    use Machine::{S1, S2, Two};
    use Memory::{K4, K8, K20, K36};
    let (limit, spare) = limit_project()?;
    let full = Size::new(320, 192);
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en sw-blocks (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            runs: vec![(S2(K4), Typed), (Two(K4), Cload)],
            refusal: None,
        },
        Case {
            tag: "codes",
            title: "sw-blocks : 32×16 (2 frames) et 16×16, codes R (sprite et frame inexistants, arguments refusés, hors de l'écran, coins), memoire=4".into(),
            project: project(&[
                (Size::new(32, 16), vec![mosaic(0, 7), mosaic(3, 4)]),
                (Size::new(16, 16), vec![Box::new(crate::aquarius::case_small)]),
            ])?,
            options: vec![],
            tests: code_tests(4, 2),
            runs: vec![(S2(K4), Typed), (S1(K4), Cload), (Two(K4), Typed)],
            refusal: None,
        },
        Case {
            tag: "motifs",
            title: "sw-blocks : 64×64, les 64 motifs de blocs, 16 encres et 16 papiers ; numérotation 1000 de 5 en 5".into(),
            project: project(&[(
                Size::new(64, 64),
                vec![Box::new(crate::aquarius::case_patterns)],
            )])?,
            options: vec!["ligne=1000", "pas=5"],
            tests: vec![],
            runs: vec![(S1(K4), Cload), (Two(K4), Cload)],
            refusal: None,
        },
        Case {
            tag: "limite",
            title: format!(
                "sw-blocks, memoire=4 : programme au plus près de la limite ({spare} octet(s) libre(s) annoncé(s))"
            ),
            project: limit,
            options: vec![],
            tests: vec![],
            runs: vec![
                (Two(K4), Cload),
                (Two(K4), Typed),
                (S2(K4), Cload),
                (S1(K4), Cload),
            ],
            refusal: None,
        },
        Case {
            tag: "memoire-8",
            title: "sw-blocks : 320×64 (trop grand pour memoire=4), memoire=8 : cartouche de 4 Ko".into(),
            project: project(&[(Size::new(320, 64), vec![mosaic(1, 6)])])?,
            options: vec!["memoire=8"],
            tests: vec![],
            runs: vec![(S2(K8), Cload)],
            refusal: None,
        },
        Case {
            tag: "memoire-20",
            title: "sw-blocks : 320×192 (écran des sprites entier), memoire=20 : cartouche de 16 Ko".into(),
            project: project(&[(full, vec![mosaic(2, 7)])])?,
            options: vec!["memoire=20"],
            tests: vec![],
            runs: vec![(S2(K20), Cload), (Two(K20), Cload)],
            refusal: None,
        },
        Case {
            tag: "memoire-36",
            title: "sw-blocks : 320×192, 2 frames (trop grand pour memoire=20), memoire=36 : bloc au-delà de $7FFF, adresses négatives ; frame 1 par-dessus la frame 0".into(),
            project: project(&[(full, vec![mosaic(5, 0), mosaic(6, 3)])])?,
            options: vec!["memoire=36"],
            tests: vec!["S=0:F=1:X=0:Y=0:GOSUB @:POKE @R,R".into()],
            runs: vec![(S1(K36), Cload), (Two(K36), Cload)],
            refusal: None,
        },
        Case {
            tag: "refus-20k",
            title: "programme memoire=36 sur un Aquarius de 20 Ko : refus par le contrôle de la RAM".into(),
            project: project(&[(Size::new(16, 16), vec![mosaic(7, 5)])])?,
            options: vec!["memoire=36"],
            tests: vec![],
            runs: vec![(S2(K20), Cload)],
            refusal: Some("MEMOIRE INSUFFISANTE (36 KO REQUIS)".into()),
        },
        Case {
            tag: "refus-4k",
            title: "programme memoire=8 sur un Aquarius II de 4 Ko : refus par le contrôle de la RAM".into(),
            project: project(&[(Size::new(16, 16), vec![mosaic(8, 5)])])?,
            options: vec!["memoire=8"],
            tests: vec![],
            runs: vec![(Two(K4), Typed)],
            refusal: Some("MEMOIRE INSUFFISANTE (8 KO REQUIS)".into()),
        },
    ])
}

/// Refus de l'éditeur (sans émulateur) : projets trop grands pour la
/// mémoire visée ; retourne les lignes du rapport.
fn export_refusals() -> Result<(bool, Vec<String>), String> {
    let mut ok = true;
    let mut lines = vec!["— refus de l'éditeur (sans émulateur) —".to_owned()];
    let big = project(&[(Size::new(320, 192), vec![mosaic(2, 7)])])?;
    let two = project(&[(Size::new(320, 192), vec![mosaic(5, 0), mosaic(6, 3)])])?;
    for (p, opt, hint) in [
        (&big, "memoire=4", "memoire=8"),
        (&big, "memoire=8", "memoire=20"),
        (&two, "memoire=20", "memoire=36"),
    ] {
        let e = spare_of(p, &[opt]).err().unwrap_or_default();
        let good = e.contains("octets de trop") && e.contains(hint);
        ok &= good;
        lines.push(format!(
            "  {opt} : {} ({e})",
            if good {
                "refusé, piste donnée"
            } else {
                "NON REFUSÉ"
            }
        ));
    }
    Ok((ok, lines))
}

/// Cible `aquarius-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = std::path::absolute(work_dir("aquarius-basic")?).map_err(|e| e.to_string())?;
    let link = Aquarius2Link::create(&dir, &roms)?;
    let roms2: PathBuf = link.as_ref().map_or(roms.clone(), |l| l.rompath.clone());
    let rompath = |driver: &str| {
        if driver == "aquarius2" {
            roms2.clone()
        } else {
            roms.clone()
        }
    };
    let only = std::env::var("AQUARIUS_BASIC_CASE").ok();
    let pad: usize = std::env::var("AQUARIUS_BASIC_PAD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; programmes tapés au clavier (natkeyboard) ou chargés par CLOAD",
        roms.display()
    )];
    match &link {
        Some(l) => details.push(format!(
            "aquarius2 : -rompath {} (lien temporaire aquarius2.zip → {})",
            l.rompath.display(),
            aquarius2_zip(&roms).display()
        )),
        None => details.push(format!(
            "aquarius2 : {} absent, jeu du répertoire des ROM",
            aquarius2_zip(&roms).display()
        )),
    }
    let mut usable = BTreeMap::new();
    for driver in ["aquarius", "aquarius2"] {
        let (good, text) = romset_ok(&rompath(driver), driver);
        if !good {
            details.push(format!(
                "jeu {driver} refusé par mame -verifyroms : ses cas ne sont PAS exécutés ({text})"
            ));
        }
        usable.insert(driver, good);
    }
    let mut ok = true;
    let mut runs = 0usize;
    let mut skipped = 0usize;
    if only.is_none() {
        let (good, lines) = export_refusals()?;
        ok &= good;
        details.extend(lines);
    }
    for c in cases()? {
        if only.as_deref().is_some_and(|o| o != c.tag) {
            continue;
        }
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        let files = export(&d, &c)?;
        let pre = prepare(&c, &files, if c.tag == "limite" { pad } else { 0 })?;
        for &r in &c.runs {
            if !usable.get(r.0.driver()).copied().unwrap_or(false) {
                skipped += 1;
                details.push(format!(
                    "  {} : non exécuté (jeu de ROM refusé)",
                    r.0.label()
                ));
                continue;
            }
            let (good, lines) = run_case(&d, &rompath(r.0.driver()), r, &c, &pre)?;
            ok &= good;
            runs += 1;
            details.extend(lines);
        }
    }
    details.push(format!(
        "{runs} exécution(s), {skipped} non exécutée(s) ; fichiers : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "aquarius-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque cas s'exporte, se simule et attend des codes quand il a des
    /// lignes de test ; les lignes de test restent dans la limite de
    /// frappe et avant la boucle finale.
    #[test]
    fn cases_export_and_simulate() {
        for c in cases().unwrap() {
            let opts = ExportOptions::parse(c.options.iter().copied()).unwrap();
            let files = run_export_with(&c.project, "aquarius-basic", &ExportScope::Project, &opts)
                .unwrap();
            let pre = prepare(&c, &files, 0).unwrap();
            if let Some(w) = &pre.want {
                assert_eq!(w.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            }
            assert!(
                pre.tests.lines().all(|l| l.len() <= MAX_TEXT_LINE),
                "{} : ligne de test trop longue",
                c.tag
            );
        }
        let (good, lines) = export_refusals().unwrap();
        assert!(good, "{lines:?}");
    }

    /// Les cas de mémoire sont là où ils doivent être.
    #[test]
    fn memory_cases_are_where_they_should_be() {
        let cs = cases().unwrap();
        let get = |tag: &str| &cs.iter().find(|c| c.tag == tag).unwrap().project;
        assert!(spare_of(get("memoire-8"), &["memoire=4"]).is_err());
        assert!(spare_of(get("memoire-20"), &["memoire=8"]).is_err());
        assert!(spare_of(get("memoire-36"), &["memoire=20"]).is_err());
        let (_, spare) = limit_project().unwrap();
        assert!(spare < 60, "{spare}");
    }

    #[test]
    fn simulation_of_calls() {
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 FOR J=0 TO 24:FOR I=0 TO 39:A=12288+40*J+I:POKE A,160\n20 S=0:F=1:X=5:Y=2:GOSUB 100\n37 FOR K=0 TO 15:POKE 9,255:NEXT K\n38 S=9:GOSUB 100:POKE 12544,R:X=-1:GOSUB 100:POKE 12545,R\n40 GOTO 40\n100 R=3:IF S<0 OR F<0\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing), 40);
        assert_eq!(draw_line(&listing).unwrap(), 100);
        let sim = simulate(&listing, 40, 100, "FOR K=0 TO 15:POKE 9,255:NEXT K").unwrap();
        assert_eq!(
            sim,
            Simulated {
                background: true,
                calls: vec![
                    ([0.0, 1.0, 5.0, 2.0], None),
                    ([9.0, 1.0, 5.0, 2.0], Some(12544)),
                    ([9.0, 1.0, -1.0, 2.0], Some(12545)),
                ],
            }
        );
    }
}
