//! Vérification Dragon 32 et Dragon 64 : programmes Dragon BASIC de
//! l'export `dragon-basic` (ADR-089), **tapés au clavier** ou chargés par
//! `CLOAD` depuis la cassette `.cas` exportée, dans **MAME** 0.264 sans
//! fenêtre (pilotes `dragon32` et `dragon64`), puis lancés par `RUN` ;
//! capture comparée pixel par pixel à l'écran attendu.
//!
//! ROM : celles de la cible `dragon` (jeux de MAME lus en place par
//! `-rompath`, voir [`crate::dragon::rom_dir`]). Cartouche DragonDOS
//! branchée par défaut (comme la cible `dragon`) ; un cas la retire
//! (`-ext ""`) pour vérifier la lecture de l'écran dans `BEGGRP`.
//!
//! Déroulement (script Lua [`RUN_LUA`]) : simulation PAL coupée
//! (`Artifacting` = `Off`, voir la cible `dragon`) ; à 4 s de temps émulé,
//! `EXEC 48000` puis 6 s d'attente pour le mode 64K du Dragon 64 ;
//! programme **tapé** ligne par ligne (`natkeyboard` ; après chaque ligne,
//! attente que `VARTAB` change, c'est-à-dire que la ligne soit rangée, puis
//! 1,5 s pendant lesquelles le BASIC refait les liens des lignes suivantes :
//! le clavier n'est lu que quand le BASIC attend une saisie, et les touches
//! frappées entre-temps sont perdues, mesuré) ou **chargé** par `CLOAD"NOM"`
//! (attente que `VARTAB − TXTTAB` atteigne la taille du programme) ;
//! mémoire de `TXTTAB` à `VARTAB` − 1 copiée et comparée au programme
//! tokenisé par l'éditeur (liens recalculés pour le `TXTTAB` mesuré) ;
//! frappe des lignes de test (codes de `USR0` rangés par `POKE` dans
//! l'écran texte, en `$05E0`, invisible en mode graphique), puis de `RUN` ;
//! quand `CURLIN` (`$68`) vaut la ligne de la boucle finale pendant 30
//! images, copie des codes, capture et sortie ; arrêt anticipé si l'écran
//! texte montre une erreur (` ERROR`, message des `DATA`) ou si le BASIC
//! revient au mode direct (`CURLIN` = `$FFFF`). Cas de refus : programme
//! `memoire=64` lancé en mode 32K, fin quand le message attendu apparaît
//! dans l'écran texte (après `END`, `CURLIN` garde le numéro de la ligne,
//! mesuré : il ne vaut pas `$FFFF`).
//!
//! Attendu : programme simulé (`PCLS`, bandes `COLOR`/`LINE`, `POKE B+2`,
//! `POKE B+3`, `USR0(…)` dont l'argument est évalué), écran du mode
//! (modèle `native::dragon::Screen`, qui reproduit `dragon_draw`) et codes
//! calculés indépendamment du bloc de code machine ; couleurs du BASIC
//! converties selon la règle mesurée (`(c − 1) AND 3` en 4 couleurs, `c AND
//! 1` en 2 couleurs).
//!
//! Mode sonde : celui de la cible `dragon` (`DRAGON_PROBE`).
//! `DRAGON_BASIC_CASE` = étiquette : un seul cas.

use crate::dragon::{compare, launch, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::dragon::{CAS_TXTTAB, tokenize};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::dragon::{Screen, encode_frame, read_cas};
use sprite_hardware::profiles::dragon::{Graphics, graphics_of};
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange ;
/// `@K64@` : `EXEC 48000` d'abord ;
/// `@CLOAD@` : nom de la cassette à charger (vide : programme tapé) ;
/// `@LEN@` : taille du programme ; `@END@` : ligne de la boucle finale
/// (0 : refus attendu, fin quand le BASIC revient au mode direct) ;
/// `@LIMIT@` : temps émulé maximal.
const RUN_LUA: &str = r#"-- sprite-verify : programme Dragon BASIC tapé ou chargé, puis lancé.
D = D or { step = 0, i = 1, wait = 4.0, n = 0, posted = false }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local K64, CLOAD, LEN, END_LINE = @K64@, "@CLOAD@", @LEN@, @END@
local MSG, DATA_MSG = "@MSG@", "@DATAMSG@"
local function w(a) return mem:read_u8(a) * 256 + mem:read_u8(a + 1) end
-- Frappe ligne par ligne : chaque ligne est postée, puis on attend la fin
-- de la frappe et que VARTAB change (ligne rangée), ou 3 s (commande).
local function typer(text, t)
  if kb.is_posting then D.wait = t + 0.3; return false end
  if t < D.wait then return false end
  if D.posted then
    if w(0x1B) == D.vt and t < D.wait + 3.0 then return false end
    -- Ligne rangée : le BASIC refait ensuite les liens de toutes les
    -- lignes qui suivent et ne lit pas le clavier pendant ce temps.
    D.posted = false; D.wait = t + 1.5; return false
  end
  if D.i > #text then return true end
  local e = text:find("\n", D.i, true) or (#text + 1)
  local line = text:sub(D.i, e - 1); D.i = e + 1
  D.vt = w(0x1B); D.posted = (line:match("^%d") ~= nil)
  kb:post(line .. "\r"); D.wait = t + 0.3
  return false
end
-- Écran texte ($0400-$05FF) en ASCII : codes du VDG ramenés à 6 bits.
local function screen()
  local c = {}
  for a = 0x0400, 0x05DF do
    local b = mem:read_u8(a) & 0x3F
    if b < 0x20 then b = b + 0x40 end
    c[#c + 1] = string.char(b)
  end
  return table.concat(c)
end
local function dump(name, a, n)
  local f = assert(io.open(out .. "/" .. name, "wb"))
  for k = 0, n - 1 do f:write(string.char(mem:read_u8(a + k))) end
  f:close()
end
local function fin(why, t)
  dump("res.bin", 0x05E0, 32)
  dump("texte.bin", 0x0400, 512)
  local f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), CURLIN=%d, TXTTAB=%04X, MEMSIZ=%04X, BEGGRP=%04X\n", why, t, D.run or 0, w(0x68), w(0x19), w(0x27), w(0xBA)))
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
    for _, f in pairs(manager.machine.ioport.ports[":vdg:artifacting"].fields) do f.user_value = 0 end
    if K64 then kb:post("EXEC 48000\r"); D.wait = t + 6.0 else D.wait = t end
    D.step = 1
  elseif D.step == 1 then
    if t < D.wait or kb.is_posting then return end
    if CLOAD ~= "" then kb:post('CLOAD"' .. CLOAD .. '"\r'); D.step = 2 else D.step = 3 end
  elseif D.step == 2 then
    -- CLOAD : programme complet quand VARTAB - TXTTAB = LEN.
    if not kb.is_posting and w(0x1B) - w(0x19) == LEN then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 3 then
    if typer(text1, t) then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 4 and t >= D.wait then
    local tx = w(0x19)
    dump("prog.bin", tx, w(0x1B) - tx)
    local f = assert(io.open(out .. "/txttab.txt", "w")); f:write(string.format("%d\n", tx)); f:close()
    D.i = 1; D.step = 5; D.wait = t + 0.5
  elseif D.step == 5 then
    if typer(text2, t) then D.step = 6; D.wait = t + 0.6 end
  elseif D.step == 6 and t >= D.wait then
    for a = 0x05E0, 0x05FF do mem:write_u8(a, 0xFF) end
    D.run = t; D.step = 7
  elseif D.step == 7 then
    local cur = w(0x68)
    if END_LINE > 0 and cur == END_LINE then D.n = D.n + 1
    elseif cur == 0xFFFF and t > D.run + 2.0 then D.m = (D.m or 0) + 1
    else D.n = 0; D.m = 0 end
    if D.n >= 30 then D.step = 9; fin("boucle finale atteinte", t) end
    if (D.m or 0) >= 30 then D.step = 9; fin("retour au mode direct", t) end
    -- Une fois par seconde : message attendu (refus) ou d'erreur dans
    -- l'écran texte (le BASIC s'arrête, CURLIN garde la dernière ligne).
    if D.step == 7 and t > D.run + 2.0 and t >= (D.look or 0) then
      D.look = t + 1.0
      local txt = screen()
      if MSG ~= "" and txt:find(MSG, 1, true) then D.step = 9; fin("message affiché", t)
      elseif txt:find(" ERROR", 1, true) or txt:find(DATA_MSG, 1, true) then D.step = 9; fin("erreur affichée", t) end
    end
  end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 6000.0;

/// Message du programme `memoire=64` lancé en mode 32K (export en
/// français).
const REFUSAL: &str = "MODE 64K REQUIS (EXEC 48000)";

/// Adresse des codes de `USR0` rangés par les lignes de test (`$05E0`,
/// bas de l'écran texte).
const RESULTS: u32 = 0x05E0;

/// Peinture d'une frame : valeur de pixel en `(x, y)`, `None` =
/// transparent.
type Paint = Box<dyn Fn(i32, i32) -> Option<u32>>;

/// Chargement du programme dans l'émulateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Texte `.bas` tapé au clavier.
    Typed,
    /// Cassette `.cas` chargée par `CLOAD`.
    Cload,
}

/// Une exécution : pilote, chargement, cartouche DragonDOS, mode 64K.
#[derive(Debug, Clone, Copy)]
struct Run {
    driver: &'static str,
    load: Load,
    dos: bool,
    k64: bool,
}

/// Un cas : projet, options d'export, lignes de test (numérotées avant la
/// boucle finale), exécutions, refus attendu (programme `memoire=64` en
/// mode 32K).
struct Case {
    tag: &'static str,
    title: String,
    project: Project,
    options: Vec<&'static str>,
    tests: Vec<&'static str>,
    runs: Vec<Run>,
    refused: bool,
}

fn run(driver: &'static str, load: Load) -> Run {
    Run {
        driver,
        load,
        dos: true,
        k64: false,
    }
}

/// Projet `dragon` de plusieurs sprites (`specs` : taille et peinture de
/// chaque frame).
fn project(mode_id: &str, specs: &[(Size, Vec<Paint>)]) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = crate::dragon::project(mode_id, first.0, |_, _| Some(0))?;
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
    graphics_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode du Dragon", p.mode))
}

/// Frames encodées de chaque sprite (encodeur `dragon-bitmap`,
/// indépendamment du bloc exporté).
fn frames_of(p: &Project) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let (_, mode) = find_mode("dragon", &p.mode).ok_or("profil dragon absent")?;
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
fn test_lines(tests: &[&str], end: u32) -> String {
    let first = end - tests.len() as u32;
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{} {t}\n", first + i as u32))
        .collect()
}

/// Valeur d'une expression des lignes produites ou de test : nombres
/// (signe, décimales, exposant `E`), `+`, `-`, `*`, `/`, parenthèses ;
/// `None` pour une chaîne (`"…"`).
fn eval(e: &str) -> Result<Option<f64>, String> {
    let e = e.trim();
    if e.starts_with('"') {
        return Ok(None);
    }
    let bytes: Vec<char> = e.chars().filter(|c| *c != ' ').collect();
    let mut pos = 0usize;
    let v = sum(&bytes, &mut pos)?;
    if pos != bytes.len() {
        return Err(format!("expression « {e} »"));
    }
    Ok(Some(v))
}

fn sum(s: &[char], pos: &mut usize) -> Result<f64, String> {
    let mut v = product(s, pos)?;
    while let Some(&c) = s.get(*pos) {
        match c {
            '+' => {
                *pos += 1;
                v += product(s, pos)?;
            }
            '-' => {
                *pos += 1;
                v -= product(s, pos)?;
            }
            _ => break,
        }
    }
    Ok(v)
}

fn product(s: &[char], pos: &mut usize) -> Result<f64, String> {
    let mut v = atom(s, pos)?;
    while let Some(&c) = s.get(*pos) {
        match c {
            '*' => {
                *pos += 1;
                v *= atom(s, pos)?;
            }
            '/' => {
                *pos += 1;
                v /= atom(s, pos)?;
            }
            _ => break,
        }
    }
    Ok(v)
}

fn atom(s: &[char], pos: &mut usize) -> Result<f64, String> {
    match s.get(*pos) {
        Some('-') => {
            *pos += 1;
            Ok(-atom(s, pos)?)
        }
        Some('(') => {
            *pos += 1;
            let v = sum(s, pos)?;
            if s.get(*pos) != Some(&')') {
                return Err("parenthèse".into());
            }
            *pos += 1;
            Ok(v)
        }
        _ => {
            let start = *pos;
            while let Some(&c) = s.get(*pos) {
                let exp = c == 'E';
                let sign = (c == '-' || c == '+') && s.get(*pos - 1) == Some(&'E');
                if c.is_ascii_digit() || c == '.' || exp || sign {
                    *pos += 1;
                } else {
                    break;
                }
            }
            let t: String = s[start..*pos].iter().collect();
            t.parse().map_err(|_| format!("nombre « {t} »"))
        }
    }
}

/// Effets attendus d'un programme : couleur de `PCLS`, bandes (première
/// ligne, dernière ligne), appels (adresse de rangement du résultat, état
/// `S`, `F`, argument).
#[derive(Debug, Default, PartialEq)]
struct Simulated {
    pcls: Option<u32>,
    stripes: Option<(u32, u32)>,
    calls: Vec<(Option<u32>, u32, u32, Option<f64>)>,
}

/// Argument de `USR0(…)` dans `s` (instruction entière) ; `None` si ce
/// n'est pas un appel.
fn usr_arg(s: &str) -> Option<&str> {
    s.split_once("USR0(")?.1.strip_suffix(')')
}

/// Exécution simulée jusqu'à la boucle finale (conditions `IF` supposées
/// fausses : mémoire suffisante, somme des `DATA` juste).
fn simulate(listing: &BTreeMap<u32, String>, end: u32) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    let (mut sprite, mut frame) = (0u32, 0u32);
    for line in listing.range(..end).map(|(_, l)| l) {
        if line.starts_with("REM ") || line.starts_with("IF ") || line.starts_with("DATA ") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("FOR I=")
            .filter(|l| l.contains(":COLOR "))
        {
            let bad = || format!("bandes : « {line} »");
            let range = rest.split(':').next().ok_or_else(bad)?;
            let (a, b) = range.split_once(" TO ").ok_or_else(bad)?;
            sim.stripes = Some((a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?));
            continue;
        }
        for s in line.split(':') {
            if let Some(c) = s.strip_prefix("PCLS ") {
                sim.pcls = Some(c.parse().map_err(|_| format!("PCLS « {s} »"))?);
            } else if let Some(v) = s.strip_prefix("POKE B+2,") {
                sprite = v.parse().map_err(|_| format!("« {s} »"))?;
            } else if let Some(v) = s.strip_prefix("POKE B+3,") {
                frame = v.parse().map_err(|_| format!("« {s} »"))?;
            } else if let Some(arg) = usr_arg(s) {
                let target = match s.strip_prefix("POKE ") {
                    Some(r) => Some(
                        r.split_once(',')
                            .and_then(|(a, _)| a.parse().ok())
                            .ok_or_else(|| format!("« {s} »"))?,
                    ),
                    None => None,
                };
                sim.calls.push((target, sprite, frame, eval(arg)?));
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

/// Code attendu de `USR0` et effet sur l'écran.
fn call(
    screen: &mut Screen,
    frames: &[Vec<Vec<u8>>],
    sprite: u32,
    frame: u32,
    arg: Option<f64>,
) -> Result<u8, String> {
    let Some(v) = arg.filter(|v| *v >= 0.0 && *v < 65536.0 && v.fract() == 0.0) else {
        return Ok(3);
    };
    let Some(bytes) = frames
        .get(sprite as usize)
        .and_then(|f| f.get(frame as usize))
    else {
        return Ok(2);
    };
    let v = v as u32;
    let drawn = screen
        .draw(bytes, v % 256, v / 256)
        .map_err(|e| e.to_string())?;
    Ok(u8::from(!drawn))
}

/// Calcule l'écran et les codes d'après la simulation.
fn expected(p: &Project, sim: &Simulated) -> Result<Expected, String> {
    let g = graphics(p)?;
    let frames = frames_of(p)?;
    // Règle des couleurs du BASIC mesurée dans MAME.
    let value = |c: u32| -> u8 {
        if g.ppb == 4 {
            (c.wrapping_sub(1) & 3) as u8
        } else {
            (c & 1) as u8
        }
    };
    let fill = |v: u8| -> u8 { if g.ppb == 4 { v * 0x55 } else { v * 0xFF } };
    let bg = fill(value(sim.pcls.ok_or("PCLS absent")?));
    let mut screen = Screen::filled(g, [bg, bg]);
    if let Some((a, b)) = sim.stripes {
        let bpl = g.bytes_per_line() as usize;
        for row in a..=b {
            let v = (row & if g.ppb == 4 { 3 } else { 1 }) as u8;
            let at = row as usize * bpl;
            screen
                .bytes
                .get_mut(at..at + bpl)
                .ok_or("bandes hors de l'écran")?
                .fill(fill(v));
        }
    }
    let mut results = BTreeMap::new();
    for &(target, s, f, arg) in &sim.calls {
        let code = call(&mut screen, &frames, s, f, arg)?;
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
    let files = run_export_with(&c.project, "dragon-basic", &ExportScope::Project, &opts)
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
    cas_name: String,
    cas_len: usize,
    end: u32,
    tests: String,
    want: Option<Expected>,
    graphics: Graphics,
}

fn prepare(c: &Case, files: &[OutputFile]) -> Result<Prepared, String> {
    let text = String::from_utf8_lossy(&file(files, ".bas")?.bytes).into_owned();
    let cas = read_cas(&file(files, ".cas")?.bytes).map_err(|e| e.to_string())?;
    if cas.file_type != 0 || cas.data != tokenize(&text, CAS_TXTTAB).map_err(|e| e.to_string())? {
        return Err("cassette : programme différent du texte tokenisé".into());
    }
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let end = end_line(&listing);
    let (tests, want) = if c.refused {
        (String::new(), None)
    } else {
        if end == 0 {
            return Err("boucle finale absente".into());
        }
        let tests = test_lines(&c.tests, end);
        parse_listing(&tests, &mut listing)?;
        let sim = simulate(&listing, end)?;
        (tests, Some(expected(&c.project, &sim)?))
    };
    Ok(Prepared {
        text,
        cas_name: cas.name,
        cas_len: cas.data.len(),
        end,
        tests,
        want,
        graphics: graphics(&c.project)?,
    })
}

/// Texte affiché par le BASIC dans l'écran texte (`$0400`–`$05FF`),
/// caractères ramenés à leurs 6 bits de poids faible (codes du VDG).
fn screen_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| char::from((b & 0x3F) | if b & 0x3F < 0x20 { 0x40 } else { 0 }))
        .collect()
}

/// Lance un cas selon `r` ; retourne (succès, lignes du rapport).
fn run_case(
    dir: &Path,
    roms: &Path,
    r: Run,
    c: &Case,
    pre: &Prepared,
) -> Result<(bool, Vec<String>), String> {
    let label = format!(
        "{}{}{}{}",
        r.driver,
        if r.k64 { "-64k" } else { "" },
        if r.dos { "" } else { "-sansdos" },
        if r.load == Load::Cload { "-cload" } else { "" }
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
        .replace("@K64@", if r.k64 { "true" } else { "false" })
        .replace(
            "@CLOAD@",
            if r.load == Load::Cload {
                &pre.cas_name
            } else {
                ""
            },
        )
        .replace("@LEN@", &pre.cas_len.to_string())
        .replace("@END@", &if c.refused { 0 } else { pre.end }.to_string())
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
    let cas = file_path(dir, ".cas")?;
    let extra: &[&str] = if r.dos { &[] } else { &["-ext", ""] };
    let start = std::time::Instant::now();
    let status = launch(&mame, roms, r.driver, &lua, Some(&cas), extra)?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut lines = Vec::new();
    // 1. Programme en mémoire = programme tokenisé par l'éditeur, liens
    // recalculés pour le TXTTAB mesuré.
    let prog = read("prog.bin")?;
    let txttab: u16 = String::from_utf8_lossy(&read("txttab.txt")?)
        .trim()
        .parse()
        .map_err(|_| "TXTTAB illisible".to_string())?;
    let want_prog = tokenize(&pre.text, txttab).map_err(|e| e.to_string())?;
    let same_prog = prog == want_prog;
    let mut ok = same_prog;
    lines.push(format!(
        "  {label} : programme {} ({} octets en ${txttab:04X}) {} au programme tokenisé par l'éditeur",
        if r.load == Load::Cload {
            format!("chargé par CLOAD\"{}\"", pre.cas_name)
        } else {
            format!("tapé ({} lignes)", pre.text.lines().count())
        },
        prog.len(),
        if same_prog { "identique" } else { "DIFFÉRENT" }
    ));
    if c.refused {
        let text = screen_text(&read("texte.bin")?);
        let shown = text.contains(REFUSAL);
        ok &= shown && fin.starts_with("message");
        lines.push(format!(
            "  {label} : {fin} ; message « {REFUSAL} » {} dans l'écran texte ({:.0} s)",
            if shown { "affiché" } else { "ABSENT" },
            start.elapsed().as_secs_f64()
        ));
        return Ok((ok, lines));
    }
    let want = pre.want.as_ref().ok_or("attendu absent")?;
    if !fin.starts_with("boucle") {
        ok = false;
        let text = screen_text(&read("texte.bin")?);
        let rows: Vec<&str> = text
            .as_bytes()
            .chunks(32)
            .filter_map(|r| std::str::from_utf8(r).ok())
            .map(str::trim_end)
            .filter(|r| !r.is_empty())
            .collect();
        lines.push(format!("  {label} : écran texte : {}", rows.join(" | ")));
    }
    // 2. Codes de USR0.
    let res = read("res.bin").unwrap_or_default();
    if !want.results.is_empty() {
        let mut codes_ok = true;
        let got: Vec<String> = want
            .results
            .iter()
            .map(|(&addr, &code)| {
                let g = res.get((addr - RESULTS) as usize).copied();
                codes_ok &= g == Some(code);
                format!("{addr}:{code}/{}", g.map_or("?".into(), |g| g.to_string()))
            })
            .collect();
        ok &= codes_ok;
        lines.push(format!(
            "  {label} : codes de USR0 (adresse:attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 3. Écran.
    let g = pre.graphics;
    let codes = g.codes();
    let screen: Vec<u32> = (0..g.lines * g.width)
        .map(|i| codes[usize::from(want.screen.value(i % g.width, i / g.width))])
        .collect();
    let (bad, first) = compare(
        &mame.join(format!("snap/{}/0000.png", r.driver)),
        g,
        &screen,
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
/// converti en PMODE 3, CSS 0 avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "dragon",
        "sw-pmode3-css0",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Projet `sw-pmode4-css0` d'un sprite `w`×`h` (une frame) dont le
/// programme `memoire=32` laisse le moins de place libre : pour chaque
/// largeur de 8 à 64, la plus grande hauteur acceptée (recherche
/// dichotomique), puis la largeur qui laisse le moins de place (cas
/// « limite ») ; retourne aussi cette place.
fn limit_project() -> Result<(Project, usize), String> {
    let make = |w: u32, h: u32| {
        project(
            "sw-pmode4-css0",
            &[(Size::new(w, h), vec![paint_large(2, w as i32, h as i32)])],
        )
    };
    let mut best: Option<(usize, u32, u32)> = None;
    for w in 8..=64 {
        let (mut lo, mut hi) = (0u32, 193u32);
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if spare_of(&make(w, mid)?).is_ok() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        if lo == 0 {
            continue;
        }
        let spare = spare_of(&make(w, lo)?)?;
        if best.is_none_or(|(s, _, _)| spare < s) {
            best = Some((spare, w, lo));
        }
    }
    let (spare, w, h) = best.ok_or("aucun projet limite")?;
    Ok((make(w, h)?, spare))
}

/// Place libre annoncée par le manifeste de l'export (options par
/// défaut) ; erreur si l'export est refusé.
fn spare_of(p: &Project) -> Result<usize, String> {
    let files = run_export_with(
        p,
        "dragon-basic",
        &ExportScope::Project,
        &ExportOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let manifest = String::from_utf8_lossy(&file(&files, ".manifest.txt")?.bytes).into_owned();
    manifest
        .lines()
        .find_map(|l| {
            let i = l.find(" octet(s) libre(s) avec DragonDOS")?;
            l[..i].rsplit(' ').next()?.parse().ok()
        })
        .ok_or_else(|| "place libre absente du manifeste".into())
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    let both_codes = vec![
        "POKE B+2,9:POKE 1504,USR0(8+256*100):POKE B+2,0:POKE B+3,9:POKE 1505,USR0(8+256*100)",
        "POKE B+3,1:POKE 1506,USR0(-1):POKE 1507,USR0(0.5):POKE 1508,USR0(65536):POKE 1509,USR0(1E9)",
        "POKE 1510,USR0(65535):POKE 1511,USR0(250+256*100):POKE 1512,USR0(20+256*190)",
        "POKE B+2,1:POKE B+3,0:POKE 1513,USR0(0):POKE 1514,USR0(243+256*183)",
    ];
    let (limit, spare) = limit_project()?;
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en PMODE 3, CSS 0 (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            runs: vec![run("dragon32", Load::Typed)],
            refused: false,
        },
        Case {
            tag: "pmode4-css1",
            title: "PMODE 4, CSS 1 : sprites 16×16 (2 frames) et 13×9, décalages 0, 3, 5, 7, codes de USR0 (sprite et frame inexistants, arguments refusés, hors de l'écran, coin)".into(),
            project: project(
                "sw-pmode4-css1",
                &[
                    (Size::new(16, 16), vec![paint(2, 0), paint(2, 5)]),
                    (Size::new(13, 9), vec![paint(2, 2)]),
                ],
            )?,
            options: vec![],
            tests: both_codes.clone(),
            runs: vec![run("dragon32", Load::Typed), run("dragon64", Load::Cload)],
            refused: false,
        },
        Case {
            tag: "pmode1-css0-sansdos",
            title: "PMODE 1, CSS 0 (128×96, 4 couleurs) : 13×9 (2 frames), codes de USR0, sans DragonDOS (écran en $0600)".into(),
            project: project(
                "sw-pmode1-css0",
                &[(Size::new(13, 9), vec![paint(4, 1), paint(4, 7)])],
            )?,
            options: vec![],
            tests: vec![
                "POKE B+3,2:POKE 1504,USR0(4+256*4):POKE B+3,1:POKE 1505,USR0(116+256*80):POKE 1506,USR0(115+256*87)",
                "POKE 1507,USR0(115+256*88):POKE 1508,USR0(\"A\"):POKE 1509,USR0(1)",
            ],
            runs: vec![
                Run {
                    driver: "dragon32",
                    load: Load::Typed,
                    dos: false,
                    k64: false,
                },
                run("dragon64", Load::Cload),
            ],
            refused: false,
        },
        Case {
            tag: "pmode3-css1",
            title: "PMODE 3, CSS 1 : 16×16 et 13×9 (3 frames), numérotation 100 de 5 en 5".into(),
            project: project(
                "sw-pmode3-css1",
                &[
                    (Size::new(16, 16), vec![paint(4, 3)]),
                    (Size::new(13, 9), vec![paint(4, 0), paint(4, 4), paint(4, 9)]),
                ],
            )?,
            options: vec!["ligne=100", "pas=5"],
            tests: vec![],
            runs: vec![run("dragon32", Load::Cload)],
            refused: false,
        },
        Case {
            tag: "pmode0-css1",
            title: "PMODE 0, CSS 1 (128×96, 2 couleurs) : 13×9 (2 frames)".into(),
            project: project(
                "sw-pmode0-css1",
                &[(Size::new(13, 9), vec![paint(2, 4), paint(2, 8)])],
            )?,
            options: vec![],
            tests: vec![],
            runs: vec![run("dragon64", Load::Typed)],
            refused: false,
        },
        Case {
            tag: "pmode2-css0",
            title: "PMODE 2, CSS 0 (128×192, 2 couleurs) : 16×16 (2 frames)".into(),
            project: project(
                "sw-pmode2-css0",
                &[(Size::new(16, 16), vec![paint(2, 6), paint(2, 1)])],
            )?,
            options: vec![],
            tests: vec![],
            runs: vec![run("dragon32", Load::Cload)],
            refused: false,
        },
        Case {
            tag: "pmode4-64k",
            title: "PMODE 4 : 40×32 (2 frames, bloc de 6 Ko, refusé avec memoire=32), memoire=64, EXEC 48000 puis CLOAD".into(),
            project: project(
                "sw-pmode4-css0",
                &[(
                    Size::new(40, 32),
                    vec![paint_large(2, 40, 32), paint(2, 3)],
                )],
            )?,
            options: vec!["memoire=64"],
            tests: vec!["POKE B+3,1:POKE 1504,USR0(200+256*150):POKE 1505,USR0(217+256*150)"],
            runs: vec![Run {
                driver: "dragon64",
                load: Load::Cload,
                dos: true,
                k64: true,
            }],
            refused: false,
        },
        Case {
            tag: "refus-32k",
            title: "programme memoire=64 en mode 32K : refus par le test de la mémoire".into(),
            project: project("sw-pmode3-css0", &[(Size::new(8, 8), vec![paint(4, 2)])])?,
            options: vec!["memoire=64"],
            tests: vec![],
            runs: vec![run("dragon32", Load::Typed), run("dragon64", Load::Cload)],
            refused: true,
        },
        Case {
            tag: "limite",
            title: format!(
                "PMODE 4, memoire=32 : programme au plus près de la limite ({spare} octet(s) libre(s) annoncé(s))"
            ),
            project: limit,
            options: vec![],
            tests: vec![],
            runs: vec![run("dragon32", Load::Cload)],
            refused: false,
        },
    ])
}

/// Cible `dragon-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("dragon-basic")?;
    let only = std::env::var("DRAGON_BASIC_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; programmes tapés au clavier (natkeyboard) ou chargés par CLOAD ; Artifacting = Off",
        roms.display()
    )];
    let mut ok = true;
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
            details.extend(lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "dragon-basic",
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
            let files =
                run_export_with(&c.project, "dragon-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            if let Some(w) = &pre.want {
                assert_eq!(w.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            }
            assert!(
                pre.tests.lines().all(|l| l.len() <= 249),
                "{} : ligne de test trop longue",
                c.tag
            );
        }
    }

    /// Le cas 64K est refusé en 32 Ko ; le cas limite tient de justesse.
    #[test]
    fn memory_cases_are_where_they_should_be() {
        let cs = cases().unwrap();
        let k64 = cs.iter().find(|c| c.tag == "pmode4-64k").unwrap();
        let opts = ExportOptions::parse(["memoire=32"]).unwrap();
        assert!(
            run_export_with(&k64.project, "dragon-basic", &ExportScope::Project, &opts).is_err()
        );
        let (_, spare) = limit_project().unwrap();
        assert!(spare < 128, "{spare}");
    }

    #[test]
    fn expressions_and_simulation() {
        assert_eq!(eval("8+256*6").unwrap(), Some(1544.0));
        assert_eq!(eval("-1").unwrap(), Some(-1.0));
        assert_eq!(eval("1E9").unwrap(), Some(1e9));
        assert_eq!(eval("0.5").unwrap(), Some(0.5));
        assert_eq!(eval("\"A\"").unwrap(), None);
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 PMODE 3,1:SCREEN 1,0:PCLS 1\n20 FOR I=6 TO 9:COLOR (I AND 3)+1:LINE(0,I)-(255,I),PSET:NEXT I\n30 POKE B+2,0:POKE B+3,1:R=USR0(8+256*6)\n38 POKE 1504,USR0(-1)\n40 GOTO 40\n50 DATA 1,2\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing), 40);
        let sim = simulate(&listing, 40).unwrap();
        assert_eq!(
            sim,
            Simulated {
                pcls: Some(1),
                stripes: Some((6, 9)),
                calls: vec![(None, 0, 1, Some(1544.0)), (Some(1504), 0, 1, Some(-1.0))],
            }
        );
        assert_eq!(test_lines(&["A", "B"], 40), "38 A\n39 B\n");
        assert!(screen_text(&[0x4D, 0x0F, 0x44]).starts_with("MOD"));
    }
}
