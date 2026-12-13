//! Vérification Acorn Electron : programmes BBC BASIC de l'export
//! `electron-basic` (ADR-091), **tapés au clavier** ou chargés depuis la
//! cassette `.uef` exportée (`LOAD` ou `CHAIN`), dans **MAME** 0.264 sans
//! fenêtre (pilote `electron` : Electron seul, avec Plus 1, avec Plus 3),
//! puis lancés ; capture comparée pixel par pixel à l'écran attendu.
//!
//! ROM : celles de la cible `electron` (jeux de MAME lus en place par
//! `-rompath`, voir [`crate::electron::rom_dir`]).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : à 4 s de temps émulé, sortie de
//! texte relevée par une sonde de lecture sur le point d'entrée de
//! `WRCHV` (`&020E`, chaque caractère envoyé à `OSWRCH`), `*TAPE` avec le
//! Plus 3 ; programme **tapé** ligne par ligne (`natkeyboard` ; après chaque
//! ligne, attente que `TOP` change, puis 0,5 s) ou **chargé** par `LOAD
//! "NOM"` (cas à lignes de test) ou `CHAIN "NOM"` (cas sans lignes de test :
//! la commande documentée, qui lance le programme), attente que `TOP −
//! PAGE` atteigne la taille du programme ; mémoire de `PAGE` à `TOP − 1`
//! copiée et comparée au programme tokenisé par l'éditeur ; frappe des
//! lignes de test (codes de `USR` rangés par `?&C0n=USR(C%)` en `&0C00`) et
//! de `RUN` ; quand le pointeur du texte du BASIC (`&0B`/`&0C`) reste 30
//! images dans la ligne de la boucle finale, copie des codes, capture et
//! sortie ; arrêt anticipé si le texte affiché depuis le lancement contient ` at line ` (erreur
//! du BASIC), le message des `DATA` ou le message de refus attendu, ou si
//! le BASIC revient au mode direct (pointeur dans le tampon `&0700`).
//!
//! Attendu : programme simulé (`MODE` : écran à 0, bandes `GCOL`/`MOVE`/
//! `DRAW`, affectations de `S%`, `F%`, `X%`, `Y%` et appels `USR(C%)`),
//! écran du mode (modèle `native::electron::Screen`, qui reproduit
//! `electron_draw`) et codes calculés indépendamment du bloc de code
//! machine ; couleurs = palette du projet (posée par `VDU 19`).
//!
//! `ELECTRON_BASIC_CASE` = étiquette : un seul cas.

use crate::electron::{compare, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::electron::{line_offset, tokenize};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::electron::{Screen, encode_frame, read_uef};
use sprite_hardware::profiles::electron::{Graphics, graphics_of};
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange ;
/// `@TAPE@` : `*TAPE` d'abord (Plus 3) ; `@LOAD@` : commande de chargement
/// (`LOAD` ou `CHAIN`, vide : programme tapé) ; `@NAME@` : nom sur la
/// cassette ; `@LEN@` : taille du programme ; `@ENDOFF@`/`@ENDLEN@` :
/// position et longueur de la ligne de la boucle finale depuis `PAGE` (0 :
/// refus attendu) ; `@LIMIT@` : temps émulé maximal.
const RUN_LUA: &str = r#"-- sprite-verify : programme BBC BASIC de l'Electron tapé ou chargé, puis lancé.
D = D or { step = 0, i = 1, wait = 4.0, n = 0, m = 0, posted = false, out = "" }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local TAPE, LOAD, NAME, LEN = @TAPE@, "@LOAD@", "@NAME@", @LEN@
local END_OFF, END_LEN = @ENDOFF@, @ENDLEN@
local MSG, DATA_MSG = "@MSG@", "@DATAMSG@"
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
local function page() return mem:read_u8(0x18) * 256 end
-- Frappe ligne par ligne : chaque ligne est postée, puis on attend la fin
-- de la frappe et que TOP change (ligne rangée), ou 3 s (commande).
local function typer(text, t)
  if kb.is_posting then D.wait = t + 0.3; return false end
  if t < D.wait then return false end
  if D.posted then
    if w(0x12) == D.top and t < D.wait + 3.0 then return false end
    D.posted = false; D.wait = t + 0.5; return false
  end
  if D.i > #text then return true end
  local e = text:find("\n", D.i, true) or (#text + 1)
  local line = text:sub(D.i, e - 1); D.i = e + 1
  D.top = w(0x12); D.posted = (line:match("^%d") ~= nil)
  kb:post(line .. "\r"); D.wait = t + 0.3
  return false
end
local function dump(name, a, n)
  local f = assert(io.open(out .. "/" .. name, "wb"))
  for k = 0, n - 1 do f:write(string.char(mem:read_u8(a + k))) end
  f:close()
end
local function fin(why, t)
  dump("res.bin", 0x0C00, 32)
  dump("zp.bin", 0x00, 32)
  local f = assert(io.open(out .. "/texte.txt", "w")); f:write(D.out); f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), PAGE=%04X, TOP=%04X, LOMEM=%04X, VARTOP=%04X, HIMEM=%04X, C%%=%04X, texte=%04X\n", why, t, D.run or 0, page(), w(0x12), w(0x00), w(0x02), w(0x06), w(0x040C), w(0x0B)))
  f:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if D.step == 9 then return end
  if t > @LIMIT@ then D.step = 9; fin("limite", t); return end
  kb.in_use = true
  if D.step == 0 then
    if t < 4.0 then return end
    local v = w(0x020E)
    D.tap = mem:install_read_tap(v, v, "wrch", function(offset, data, mask)
      local a = cpu.state["A"].value
      if a >= 32 and a < 127 then D.out = D.out .. string.char(a) elseif a == 13 then D.out = D.out .. "\n" end
      return data
    end)
    if TAPE then kb:post("*TAPE\r"); D.wait = t + 2.0 else D.wait = t end
    D.step = 1
  elseif D.step == 1 then
    if t < D.wait or kb.is_posting then return end
    if LOAD ~= "" then
      kb:post(LOAD .. ' "' .. NAME .. '"\r'); D.step = 2
      -- Texte relevé à partir du lancement (l'écho de la frappe contient
      -- les messages du programme).
      if LOAD == "CHAIN" then D.run = t; D.out = "" end
    else
      D.step = 3
    end
  elseif D.step == 2 then
    -- Chargement : programme complet quand TOP - PAGE = LEN.
    if not kb.is_posting and w(0x12) - page() == LEN then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 3 then
    if typer(text1, t) then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 4 and t >= D.wait then
    dump("prog.bin", page(), w(0x12) - page())
    D.i = 1; D.wait = t + 0.5
    if LOAD == "CHAIN" then D.step = 7 else D.step = 5 end
  elseif D.step == 5 then
    if typer(text2, t) then D.step = 6; D.wait = t + 0.6 end
  elseif D.step == 6 and t >= D.wait then
    for a = 0x0C00, 0x0C1F do mem:write_u8(a, 0xFF) end
    kb:post("RUN\r")
    D.run = t; D.step = 7; D.out = ""
  elseif D.step == 7 then
    local p = w(0x0B)
    local s = page() + END_OFF
    if END_LEN > 0 and p >= s and p < s + END_LEN then D.n = D.n + 1 else D.n = 0 end
    if p >= 0x0700 and p < 0x0800 and t > D.run + 2.0 then D.m = D.m + 1 else D.m = 0 end
    if D.n >= 30 then D.step = 9; fin("boucle finale atteinte", t); return end
    if D.m >= 30 then
      D.step = 9
      if MSG ~= "" and D.out:find(MSG, 1, true) then fin("message affiché", t) else fin("retour au mode direct", t) end
      return
    end
    if D.out:find(" at line ", 1, true) or D.out:find(DATA_MSG, 1, true) then D.step = 9; fin("erreur affichée", t) end
  end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 3000.0;

/// Message du programme quand la place manque (export en français).
const REFUSAL: &str = "MEMOIRE INSUFFISANTE";

/// Adresse des codes de `USR` rangés par les lignes de test (`&0C00`).
const RESULTS: u32 = 0x0C00;

/// Peinture d'une frame : valeur de pixel en `(x, y)`, `None` =
/// transparent.
type Paint = Box<dyn Fn(i32, i32) -> Option<u32>>;

/// Chargement du programme dans l'émulateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Texte `.bas` tapé au clavier.
    Typed,
    /// Cassette `.uef` chargée par `LOAD` (lignes de test ajoutées) ou
    /// `CHAIN` (sans lignes de test).
    Tape,
}

/// Configuration de l'extension dans MAME (comme la cible `electron`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expansion {
    /// Aucune extension (`-exp ""`).
    Bare,
    /// Plus 1 seul (`-exp plus1`).
    Plus1,
    /// Plus 3 portant un Plus 1 (configuration par défaut du pilote).
    Plus3,
}

impl Expansion {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Bare => &["-exp", ""],
            Self::Plus1 => &["-exp", "plus1"],
            Self::Plus3 => &[],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Bare => "seul",
            Self::Plus1 => "plus1",
            Self::Plus3 => "plus3",
        }
    }
}

/// Une exécution : extension, chargement.
#[derive(Debug, Clone, Copy)]
struct Run {
    exp: Expansion,
    load: Load,
}

fn run(exp: Expansion, load: Load) -> Run {
    Run { exp, load }
}

/// Un cas : projet, options d'export, lignes de test (numérotées avant la
/// boucle finale), exécutions, refus attendu (place insuffisante).
struct Case {
    tag: &'static str,
    title: String,
    project: Project,
    options: Vec<&'static str>,
    tests: Vec<String>,
    runs: Vec<Run>,
    refused: bool,
}

/// Projet `electron` de plusieurs sprites (`specs` : taille et peinture de
/// chaque frame), palette `palette` (celle du mode si `None`).
fn project(
    mode_id: &str,
    palette: Option<&[u32]>,
    specs: &[(Size, Vec<Paint>)],
) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = crate::electron::project(mode_id, first.0, palette, |_, _| Some(0))?;
    if let Some(codes) = palette {
        p.palettes[0].entries = codes.iter().map(|&c| HwColor(c)).collect();
    }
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

fn graphics(p: &Project) -> Result<Graphics, String> {
    graphics_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode de l'Electron", p.mode))
}

/// Codes physiques posés par `VDU 19` : palette du premier sprite,
/// couleurs logiques absentes en noir (règle de l'export).
fn codes(p: &Project) -> Result<Vec<u32>, String> {
    let (_, mode) = find_mode("electron", &p.mode).ok_or("profil electron absent")?;
    let s = p.sheets[0].sprites.first().ok_or("aucun sprite")?;
    let mut codes: Vec<u32> = ColorContext::for_sprite(mode, p, s)
        .codes
        .iter()
        .map(|c| c.0)
        .collect();
    codes.resize(codes.len().max(graphics(p)?.colours() as usize), 0);
    Ok(codes)
}

/// Frames encodées de chaque sprite (encodeur `electron-bitmap`,
/// indépendamment du bloc exporté).
fn frames_of(p: &Project) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let (_, mode) = find_mode("electron", &p.mode).ok_or("profil electron absent")?;
    let g = graphics(p)?;
    p.sheets[0]
        .sprites
        .iter()
        .map(|s| {
            let cc = ColorContext::for_sprite(mode, p, s);
            s.animations[0]
                .frames
                .iter()
                .map(|f| encode_frame(&cc, f, g))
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

/// Numéro de la boucle finale `N GOTO N` (0 sans exemple).
fn end_line(listing: &BTreeMap<u32, String>) -> u32 {
    listing
        .iter()
        .find(|(n, l)| **l == format!("GOTO {n}"))
        .map_or(0, |(n, _)| *n)
}

/// Lignes de test numérotées juste avant la boucle finale `end`.
fn test_lines(tests: &[String], end: u32) -> String {
    let first = end - tests.len() as u32;
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{} {t}\n", first + i as u32))
        .collect()
}

/// Effets attendus d'un programme : mode, bandes (première ligne, dernière
/// ligne), appels (adresse de rangement du code, `S%`, `F%`, `X%`, `Y%`).
#[derive(Debug, Default, PartialEq)]
struct Simulated {
    mode: Option<u8>,
    stripes: Option<(u32, u32)>,
    calls: Vec<(Option<u32>, [i64; 4])>,
}

/// Exécution simulée jusqu'à la boucle finale (conditions `IF` supposées
/// fausses : place suffisante, somme des `DATA` juste).
fn simulate(listing: &BTreeMap<u32, String>, end: u32) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    let mut vars = [0i64; 4];
    for line in listing.range(..end).map(|(_, l)| l) {
        if line.starts_with("REM ") || line.starts_with("IF ") || line.starts_with("DATA ") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("FOR I%=")
            .filter(|l| l.contains(":GCOL "))
        {
            let bad = || format!("bandes : « {line} »");
            let range = rest.split(':').next().ok_or_else(bad)?;
            let (a, b) = range.split_once(" TO ").ok_or_else(bad)?;
            sim.stripes = Some((a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?));
            continue;
        }
        for s in line.split(':') {
            let value = |v: &str| v.parse::<i64>().map_err(|_| format!("« {s} »"));
            if let Some(m) = s.strip_prefix("MODE ") {
                sim.mode = Some(m.parse().map_err(|_| format!("« {s} »"))?);
            } else if let Some(v) = s.strip_prefix("S%=") {
                vars[0] = value(v)?;
            } else if let Some(v) = s.strip_prefix("F%=") {
                vars[1] = value(v)?;
            } else if let Some(v) = s.strip_prefix("X%=") {
                vars[2] = value(v)?;
            } else if let Some(v) = s.strip_prefix("Y%=") {
                vars[3] = value(v)?;
            } else if s.contains("USR(C%)") {
                let target = match s.strip_prefix("?&") {
                    Some(r) => Some(
                        r.split_once('=')
                            .and_then(|(a, _)| u32::from_str_radix(a, 16).ok())
                            .ok_or_else(|| format!("« {s} »"))?,
                    ),
                    None => None,
                };
                sim.calls.push((target, vars));
            }
        }
    }
    Ok(sim)
}

/// Écran attendu (valeurs de pixel) et codes rangés (adresse → code).
struct Expected {
    screen: Screen,
    results: BTreeMap<u32, u8>,
}

/// Code attendu de `USR(C%)` et effet sur l'écran (règles du point
/// d'entrée : `X%` hors de 0–65535 ou `Y%` hors de 0–255 → 3 ; sprite ou
/// frame inexistant → 2 ; frame hors de l'écran → 1, rien d'écrit).
fn call(screen: &mut Screen, frames: &[Vec<Vec<u8>>], v: [i64; 4]) -> Result<u8, String> {
    let [s, f, x, y] = v;
    if !(0..65536).contains(&x) || !(0..256).contains(&y) {
        return Ok(3);
    }
    let Some(bytes) = usize::try_from(s)
        .ok()
        .and_then(|s| frames.get(s))
        .and_then(|fs| usize::try_from(f).ok().and_then(|f| fs.get(f)))
    else {
        return Ok(2);
    };
    let drawn = screen
        .draw(bytes, x as u32, y as u32)
        .map_err(|e| e.to_string())?;
    Ok(u8::from(!drawn))
}

/// Calcule l'écran et les codes d'après la simulation.
fn expected(p: &Project, sim: &Simulated) -> Result<Expected, String> {
    let g = graphics(p)?;
    if sim.mode != Some(g.mode) {
        return Err(format!("MODE {:?} au lieu de {}", sim.mode, g.mode));
    }
    let frames = frames_of(p)?;
    let mut screen = Screen::filled(g, [0; 8]);
    if let Some((a, b)) = sim.stripes {
        for row in a..=b {
            let v = row % g.colours();
            let byte = (0..g.ppb).fold(0u8, |acc, px| acc | g.pixel_bits(px, v));
            for col in 0..g.columns {
                let at = g.offset(col, row) as usize;
                *screen.bytes.get_mut(at).ok_or("bandes hors de l'écran")? = byte;
            }
        }
    }
    let mut results = BTreeMap::new();
    for &(target, v) in &sim.calls {
        let code = call(&mut screen, &frames, v)?;
        if let Some(t) = target {
            results.insert(t, code);
        }
    }
    Ok(Expected { screen, results })
}

/// Fichier exporté de suffixe `suffix`.
fn file<'a>(files: &'a [OutputFile], suffix: &str) -> Result<&'a OutputFile, String> {
    files
        .iter()
        .find(|f| f.name.ends_with(suffix))
        .ok_or_else(|| format!("fichier {suffix} absent"))
}

/// Exporte le cas dans `dir` ; retourne les fichiers.
fn export(dir: &Path, c: &Case) -> Result<Vec<OutputFile>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&c.project, "electron-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    Ok(files)
}

/// Préparation d'un cas : texte, cassette, boucle finale, lignes de test,
/// résultat attendu.
struct Prepared {
    text: String,
    tape_name: String,
    program: Vec<u8>,
    end: (usize, usize),
    tests: String,
    want: Option<Expected>,
    graphics: Graphics,
}

fn prepare(c: &Case, files: &[OutputFile]) -> Result<Prepared, String> {
    let text = String::from_utf8_lossy(&file(files, ".bas")?.bytes).into_owned();
    let tape = read_uef(&file(files, ".uef")?.bytes).map_err(|e| e.to_string())?;
    let program = tokenize(&text).map_err(|e| e.to_string())?;
    if tape.data != program || tape.exec & 0xFFFF != 0x8023 {
        return Err("cassette : programme différent du texte tokenisé".into());
    }
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let end = end_line(&listing);
    let (tests, want, end_pos) = if c.refused {
        (String::new(), None, (0, 0))
    } else {
        if end == 0 {
            return Err("boucle finale absente".into());
        }
        let tests = test_lines(&c.tests, end);
        parse_listing(&tests, &mut listing)?;
        let sim = simulate(&listing, end)?;
        // Position de la boucle finale dans le programme lancé (lignes de
        // test comprises).
        let full: String = listing.iter().map(|(n, l)| format!("{n} {l}\n")).collect();
        let run = tokenize(&full).map_err(|e| e.to_string())?;
        let pos = line_offset(&run, end).ok_or("boucle finale introuvable")?;
        (tests, Some(expected(&c.project, &sim)?), pos)
    };
    Ok(Prepared {
        text,
        tape_name: tape.name,
        program,
        end: end_pos,
        tests,
        want,
        graphics: graphics(&c.project)?,
    })
}

/// Lance un cas selon `r` ; retourne (succès, lignes du rapport).
fn run_case(
    dir: &Path,
    roms: &Path,
    r: Run,
    c: &Case,
    pre: &Prepared,
) -> Result<(bool, Vec<String>), String> {
    let load = match r.load {
        Load::Typed => "",
        Load::Tape if c.tests.is_empty() => "CHAIN",
        Load::Tape => "LOAD",
    };
    let label = format!(
        "electron-{}-{}",
        r.exp.label(),
        match load {
            "" => "frappe",
            "LOAD" => "load",
            _ => "chain",
        }
    );
    let io = dir.join(format!("io-{label}"));
    let mame = dir.join(format!("mame-{label}"));
    // Répertoires d'une exécution précédente : à refaire. Absence tolérée.
    let _ = std::fs::remove_dir_all(&io);
    let _ = std::fs::remove_dir_all(&mame);
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie1.txt"), &pre.text).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie2.txt"), &pre.tests).map_err(|e| e.to_string())?;
    let lua = RUN_LUA
        .replace(
            "@TAPE@",
            if r.exp == Expansion::Plus3 {
                "true"
            } else {
                "false"
            },
        )
        .replace("@LOAD@", load)
        .replace("@NAME@", &pre.tape_name)
        .replace("@LEN@", &pre.program.len().to_string())
        .replace("@ENDOFF@", &pre.end.0.to_string())
        .replace("@ENDLEN@", &pre.end.1.to_string())
        .replace("@LIMIT@", &format!("{LIMIT:.1}"))
        .replace("@MSG@", if c.refused { REFUSAL } else { "" })
        .replace("@DATAMSG@", "ERREUR DANS LES DATA")
        .replace(
            "@OUT@",
            &std::path::absolute(&io)
                .map_err(|e| e.to_string())?
                .display()
                .to_string(),
        );
    let uef = file_path(dir, ".uef")?;
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(&mame, roms, "electron", &lua, Some(&uef), r.exp.args())?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let shown = String::from_utf8_lossy(&read("texte.txt").unwrap_or_default()).into_owned();
    let mut lines = Vec::new();
    // 1. Programme en mémoire = programme tokenisé par l'éditeur.
    let prog = read("prog.bin")?;
    let same_prog = prog == pre.program;
    let mut ok = same_prog;
    lines.push(format!(
        "  {label} : programme {} ({} octets) {} au programme tokenisé par l'éditeur",
        if load.is_empty() {
            format!("tapé ({} lignes)", pre.text.lines().count())
        } else {
            format!("chargé par {load} \"{}\"", pre.tape_name)
        },
        prog.len(),
        if same_prog { "identique" } else { "DIFFÉRENT" }
    ));
    if c.refused {
        let seen = shown.contains(REFUSAL);
        ok &= seen && fin.starts_with("message");
        lines.push(format!(
            "  {label} : {fin} ; message « {REFUSAL} » {} ({:.0} s)",
            if seen { "affiché" } else { "ABSENT" },
            start.elapsed().as_secs_f64()
        ));
        return Ok((ok, lines));
    }
    let want = pre.want.as_ref().ok_or("attendu absent")?;
    if !fin.starts_with("boucle") {
        ok = false;
        let tail: String = shown.lines().rev().take(4).collect::<Vec<_>>().join(" | ");
        lines.push(format!("  {label} : texte affiché (fin) : {tail}"));
    }
    // 2. Codes de USR.
    let res = read("res.bin").unwrap_or_default();
    if !want.results.is_empty() {
        let mut codes_ok = true;
        let got: Vec<String> = want
            .results
            .iter()
            .map(|(&addr, &code)| {
                let g = res.get((addr - RESULTS) as usize).copied();
                codes_ok &= g == Some(code);
                format!(
                    "&{addr:X}:{code}/{}",
                    g.map_or("?".into(), |g| g.to_string())
                )
            })
            .collect();
        ok &= codes_ok;
        lines.push(format!(
            "  {label} : codes de USR (adresse:attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 3. Écran.
    let g = pre.graphics;
    let screen: Vec<u32> = (0..Graphics::LINES * g.width)
        .map(|i| want.screen.value(i % g.width, i / g.width))
        .collect();
    let (bad, first) = compare(
        &mame.join("snap/electron/0000.png"),
        g,
        &screen,
        &codes(&c.project)?,
    )
    .map_err(|e| format!("{e} ({status}) ; {fin}"))?;
    ok &= bad == 0;
    lines.push(format!(
        "  {label} : {fin} ; capture ↔ modèle : {bad} pixel(s) différent(s) ({:.0} s)",
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    Ok((ok, lines))
}

/// Chemin du fichier exporté de suffixe `suffix` dans `dir`.
fn file_path(dir: &Path, suffix: &str) -> Result<std::path::PathBuf, String> {
    std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with(suffix))
        .ok_or_else(|| format!("fichier {suffix} absent de {}", dir.display()))
}

/// Sprite : toutes les valeurs du mode, quelques trous.
fn paint(colours: u32, seed: i32) -> Paint {
    Box::new(move |x, y| {
        if (x * 5 + y * 3 + seed) % 11 == 0 {
            None
        } else {
            Some(((x + 2 * y + seed) as u32) % colours)
        }
    })
}

/// Grand sprite : damier de 8×8, bord transparent.
fn paint_large(colours: u32, w: i32, h: i32) -> Paint {
    Box::new(move |x, y| {
        if x < 2 || y < 2 || x > w - 3 || y > h - 3 {
            None
        } else {
            Some((x / 8 + 3 * (y / 8)) as u32 % colours)
        }
    })
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en mode 5 (écran en `&5800` : 18 Ko pour le programme ; ses
/// frames ne tiennent pas sous l'écran du mode 1) avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "electron",
        "sw-mode5",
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
    let files = run_export_with(p, "electron-basic", &ExportScope::Project, &opts)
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

/// Projet `sw-mode1` d'un sprite `w`×`h` (une frame) dont le programme
/// `memoire=cassette` laisse le moins de place libre : pour chaque largeur
/// de 8 à 40, la plus grande hauteur acceptée (recherche dichotomique),
/// puis la largeur qui laisse le moins de place ; retourne aussi cette
/// place.
fn limit_project() -> Result<(Project, usize), String> {
    let make = |w: u32, h: u32| {
        project(
            "sw-mode1",
            None,
            &[(Size::new(w, h), vec![paint_large(4, w as i32, h as i32)])],
        )
    };
    let mut best: Option<(usize, u32, u32)> = None;
    for w in 8..=40 {
        let (mut lo, mut hi) = (0u32, 257u32);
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

/// Lignes de test des codes pour un écran de largeur `width` : sprite et
/// frame inexistants (2), arguments refusés (3), hors de l'écran (1),
/// coins (0).
fn code_tests(width: u32) -> Vec<String> {
    vec![
        "S%=9:F%=0:X%=8:Y%=100:?&C00=USR(C%):S%=0:F%=9:?&C01=USR(C%):S%=-1:?&C02=USR(C%):S%=256:?&C03=USR(C%)".into(),
        "S%=0:F%=1:X%=-1:?&C04=USR(C%):X%=65536:?&C05=USR(C%):X%=8:Y%=256:?&C06=USR(C%):Y%=-1:?&C07=USR(C%)".into(),
        format!(
            "Y%=100:X%=65535:?&C08=USR(C%):X%={}:Y%=150:?&C09=USR(C%):X%=20:Y%=250:?&C0A=USR(C%)",
            width - 10
        ),
        format!(
            "S%=1:F%=0:X%=0:Y%=0:?&C0B=USR(C%):X%={}:Y%=245:?&C0C=USR(C%):F%=-1:?&C0D=USR(C%)",
            width - 13
        ),
    ]
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    use Expansion::{Bare, Plus1, Plus3};
    let (limit, spare) = limit_project()?;
    let refused = project(
        "sw-mode1",
        Some(&[4, 6, 1, 3]),
        &[(Size::new(16, 16), vec![paint_large(4, 16, 16), paint(4, 2)])],
    )?;
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en mode 5 (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            runs: vec![run(Bare, Load::Typed)],
            refused: false,
        },
        Case {
            tag: "mode1-codes",
            title: "mode 1, palette modifiée : sprites 16×16 (2 frames) et 13×11, décalages 0 à 3, codes de USR (sprite et frame inexistants, arguments refusés, hors de l'écran, coins)".into(),
            project: project(
                "sw-mode1",
                Some(&[4, 6, 1, 3]),
                &[
                    (Size::new(16, 16), vec![paint(4, 0), paint(4, 5)]),
                    (Size::new(13, 11), vec![paint(4, 2)]),
                ],
            )?,
            options: vec![],
            tests: code_tests(320),
            runs: vec![run(Bare, Load::Typed), run(Plus1, Load::Tape)],
            refused: false,
        },
        Case {
            tag: "mode2-plus3",
            title: "mode 2 (16 couleurs, palette modifiée avec doublons) : 9×7 (2 frames), memoire=plus3, codes de USR, Plus 3 (*TAPE, LOAD)".into(),
            project: project(
                "sw-mode2",
                Some(&[7, 6, 5, 4, 3, 2, 1, 0, 1, 3, 5, 7, 0, 2, 4, 6]),
                &[(Size::new(9, 7), vec![paint(16, 1), paint(16, 7)])],
            )?,
            options: vec!["memoire=plus3"],
            tests: vec![
                "F%=1:X%=151:Y%=100:?&C00=USR(C%):X%=152:?&C01=USR(C%):X%=146:Y%=249:?&C02=USR(C%):Y%=250:?&C03=USR(C%)".into(),
                "S%=1:?&C04=USR(C%):S%=0:F%=2:?&C05=USR(C%)".into(),
            ],
            runs: vec![run(Plus3, Load::Tape)],
            refused: false,
        },
        Case {
            tag: "mode0",
            title: "mode 0 (2 couleurs, palette modifiée) : 16×16 et 13×11 (2 frames), décalages 0, 3, 5, 7, numérotation 100 de 5 en 5, CHAIN".into(),
            project: project(
                "sw-mode0",
                Some(&[4, 3]),
                &[
                    (Size::new(16, 16), vec![paint(2, 3)]),
                    (Size::new(13, 11), vec![paint(2, 0), paint(2, 4)]),
                ],
            )?,
            options: vec!["ligne=100", "pas=5"],
            tests: vec![],
            runs: vec![run(Bare, Load::Tape)],
            refused: false,
        },
        Case {
            tag: "mode4",
            title: "mode 4 (2 couleurs, palette du démarrage) : 16×16 (2 frames), tapé, Plus 1".into(),
            project: project(
                "sw-mode4",
                None,
                &[(Size::new(16, 16), vec![paint(2, 6), paint(2, 1)])],
            )?,
            options: vec![],
            tests: vec![],
            runs: vec![run(Plus1, Load::Typed)],
            refused: false,
        },
        Case {
            tag: "mode5-plus3",
            title: "mode 5 (4 couleurs, palette modifiée) : 13×11 (3 frames), memoire=plus3, Plus 3 (*TAPE, CHAIN)".into(),
            project: project(
                "sw-mode5",
                Some(&[2, 0, 7, 5]),
                &[(Size::new(13, 11), vec![paint(4, 0), paint(4, 4), paint(4, 9)])],
            )?,
            options: vec!["memoire=plus3"],
            tests: vec![],
            runs: vec![run(Plus3, Load::Tape)],
            refused: false,
        },
        Case {
            tag: "refus-plus3",
            title: "mode 1, memoire=cassette, 16×16 (2 frames) : ne tient pas avec le PAGE du Plus 3, refus par le programme".into(),
            project: refused,
            options: vec![],
            tests: vec![],
            runs: vec![run(Plus3, Load::Tape)],
            refused: true,
        },
        Case {
            tag: "limite",
            title: format!(
                "mode 1, memoire=cassette : programme au plus près de la limite ({spare} octet(s) libre(s) annoncé(s))"
            ),
            project: limit,
            options: vec![],
            tests: vec![],
            runs: vec![run(Bare, Load::Tape)],
            refused: false,
        },
    ])
}

/// Cible `electron-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("electron-basic")?;
    let only = std::env::var("ELECTRON_BASIC_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; programmes tapés au clavier (natkeyboard) ou chargés par LOAD/CHAIN depuis la cassette .uef",
        roms.display()
    )];
    let mut ok = true;
    let mut runs = 0usize;
    for c in cases()? {
        if only.as_deref().is_some_and(|o| o != c.tag) {
            continue;
        }
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        let files = export(&d, &c)?;
        let pre = prepare(&c, &files)?;
        for &r in &c.runs {
            let (good, lines) = run_case(&d, &roms, r, &c, &pre)?;
            ok &= good;
            runs += 1;
            details.extend(lines);
        }
    }
    details.push(format!(
        "{runs} exécution(s) ; fichiers : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "electron-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque cas s'exporte, se simule et attend des codes quand il a des
    /// lignes de test ; les lignes de test restent dans la limite de
    /// frappe.
    #[test]
    fn cases_export_and_simulate() {
        for c in cases().unwrap() {
            let opts = ExportOptions::parse(c.options.iter().copied()).unwrap();
            let files = run_export_with(&c.project, "electron-basic", &ExportScope::Project, &opts)
                .unwrap();
            let pre = prepare(&c, &files).unwrap();
            if let Some(w) = &pre.want {
                assert_eq!(w.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            }
            assert!(
                pre.tests.lines().all(|l| l.len() <= 238),
                "{} : ligne de test trop longue",
                c.tag
            );
        }
    }

    /// Le cas refusé tient avec PAGE = &E00 mais pas avec le Plus 3 ; le
    /// cas limite tient de justesse.
    #[test]
    fn memory_cases_are_where_they_should_be() {
        let cs = cases().unwrap();
        let r = cs.iter().find(|c| c.tag == "refus-plus3").unwrap();
        assert!(spare_of(&r.project, &[]).is_ok());
        assert!(spare_of(&r.project, &["memoire=plus3"]).is_err());
        let (_, spare) = limit_project().unwrap();
        assert!(spare < 128, "{spare}");
    }

    #[test]
    fn simulation_and_codes() {
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 MODE 1\n20 FOR I%=5 TO 9:GCOL 0,I% MOD 4:MOVE 0,1020-4*I%:DRAW 1279,1020-4*I%:NEXT\n30 S%=0:F%=1:X%=8:Y%=5:R%=USR(C%) AND 255\n38 X%=-1:?&C00=USR(C%)\n40 GOTO 40\n50 DATA 0102\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing), 40);
        let sim = simulate(&listing, 40).unwrap();
        assert_eq!(
            sim,
            Simulated {
                mode: Some(1),
                stripes: Some((5, 9)),
                calls: vec![(None, [0, 1, 8, 5]), (Some(0xC00), [0, 1, -1, 5])],
            }
        );
        assert_eq!(test_lines(&["A".into(), "B".into()], 40), "38 A\n39 B\n");
    }
}
