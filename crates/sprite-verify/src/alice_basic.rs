//! Vérification Matra Alice 32 et Alice 90 : programmes Micro Color BASIC
//! de l'export `alice-basic` (ADR-093), **tapés au clavier** ou chargés par
//! `CLOAD` depuis la cassette `.c10` exportée, dans **MAME** 0.264 sans
//! fenêtre (pilotes `alice32` et `alice90`), puis lancés par `RUN` ;
//! capture comparée pixel par pixel à l'écran attendu.
//!
//! ROM : celles de la cible `alice` (`alice32.zip` lu en place par
//! `-rompath`, voir [`crate::alice::rom_dir`]).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : à 4 s de temps émulé, programme
//! **tapé** ligne par ligne (`natkeyboard` ; après chaque ligne, attente que
//! `VARTAB` (`$95`) change, c'est-à-dire que la ligne soit rangée, puis 1 s)
//! ou **chargé** par `CLOAD"NOM"` (lecture lancée par le script : l'Alice
//! n'a pas de commande du moteur ; attente que `VARTAB − TXTTAB` atteigne
//! la taille du programme) ; mémoire de `TXTTAB` à `VARTAB − 1` copiée et
//! comparée au programme tokenisé par l'éditeur ; frappe des lignes de test
//! (codes `R` rangés par `POKE` en `$3100`, RAM que le BASIC n'emploie pas :
//! remplie de `$FF` avant `RUN`), puis de `RUN` ; pendant l'exécution, toute
//! écriture dans les registres de l'EF9345 (`$BF20`–`$BF2F`) est comptée et
//! l'écart minimal entre le lancement d'une commande (`$BF28`) et l'accès
//! suivant est mesuré (la routine n'attend pas `BUSY`) ; quand `CURLIN`
//! (`$E2`) vaut la ligne de la boucle finale pendant 30 images, copie des
//! codes, capture et sortie ; arrêt anticipé si l'écran (mémoire vidéo de
//! l'EF9345) montre une erreur (` ERROR`, message des `DATA`) ou si le
//! BASIC revient au mode direct (`CURLIN` = `$FFFF`). Cas de refus :
//! programme `memoire=24` lancé sur une Alice 32 de 8 Ko ; fin quand le
//! message attendu paraît à l'écran.
//!
//! Attendu : programme simulé (remplissage du fond, appels `GOSUB` avec
//! leurs `S`, `F`, `X`, `Y` évalués), écran calculé par le modèle de
//! l'EF9345 (`native::alice::Screen`) avec la table des caractères et les
//! frames encodées indépendamment du programme, codes calculés d'après la
//! règle du sous-programme.
//!
//! `ALICE_BASIC_CASE` = étiquette : un seul cas.

use crate::alice::{compare, rom_dir};
use crate::dragon::launch;
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::alice::{TXTTAB, tokenize};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::alice::{
    BLANK_CODE, COLUMNS, Charset, SCREEN_ROWS, Screen, encode_frame, plain_attribute,
};
use sprite_formats::native::dragon::read_cas;
use sprite_hardware::profiles::alice::{Sets, sets_of};
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange ;
/// `@CLOAD@` : nom de la cassette à charger (vide : programme tapé) ;
/// `@LEN@` : taille du programme ; `@END@` : ligne de la boucle finale
/// (0 : refus attendu) ; `@LIMIT@` : temps émulé maximal ; `@MSG@` :
/// message de refus attendu ; `@DATAMSG@` : message des `DATA`.
const RUN_LUA: &str = r#"-- sprite-verify : programme Alice tapé ou chargé, puis lancé.
D = D or { step = 0, i = 1, wait = 4.0, n = 0, m = 0, posted = false, writes = 0, gap = 1e9, last = nil }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local vram = manager.machine.devices[":ef9345"].spaces["videoram"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local CLOAD, LEN, END_LINE = "@CLOAD@", @LEN@, @END@
local MSG, DATA_MSG = "@MSG@", "@DATAMSG@"
local function w(a) return mem:read_u8(a) * 256 + mem:read_u8(a + 1) end
-- Accès aux registres de l'EF9345 pendant l'exécution : nombre, et écart
-- minimal entre le lancement d'une commande ($BF28) et l'accès suivant.
if not D.tap then
  D.tap = mem:install_write_tap(0xbf20, 0xbf2f, "eftap", function(offset, data, mask)
    -- Programme en cours seulement (CURLIN différent de $FFFF après RUN).
    if not D.run or w(0xE2) == 0xFFFF then return end
    local t = manager.machine.time:as_double()
    D.writes = D.writes + 1
    D.per = D.per or {}
    D.per[offset & 0xF] = (D.per[offset & 0xF] or 0) + 1
    if D.last and t - D.last < D.gap then D.gap = t - D.last end
    if (offset & 0xF) == 8 then D.last = t else D.last = nil end
  end)
end
-- Frappe ligne par ligne : chaque ligne est postée, puis on attend la fin
-- de la frappe et que VARTAB change (ligne rangée), ou 3 s (commande).
local function typer(text, t)
  if kb.is_posting then D.wait = t + 0.3; return false end
  if t < D.wait then return false end
  if D.posted then
    if w(0x95) == D.vt and t < D.wait + 3.0 then return false end
    D.posted = false; D.wait = t + 1.0; return false
  end
  if D.i > #text then return true end
  local e = text:find("\n", D.i, true) or (#text + 1)
  local line = text:sub(D.i, e - 1); D.i = e + 1
  D.vt = w(0x95); D.posted = (line:match("^%d") ~= nil)
  if line == "RUN" then
    -- Zone des codes remplie de $FF, début du comptage des accès.
    for a = 0x3100, 0x311F do mem:write_u8(a, 0xFF) end
    D.run = t
  end
  kb:post(line .. "\r"); D.wait = t + 0.3
  return false
end
-- Texte de la page (codes C du bloc 0, rangées 0 à 24, YOR = 8).
local function screen()
  local c = {}
  for row = 0, 24 do
    local y = (row == 0) and 0 or (7 + row)
    for x = 0, 39 do
      local b = vram:read_u8(x + 64 * y)
      if b >= 32 and b < 127 then c[#c + 1] = string.char(b) else c[#c + 1] = "." end
    end
    c[#c + 1] = "|"
  end
  return table.concat(c)
end
-- Texte de la fenêtre du BASIC (colonnes 4 à 35) mis bout à bout : un
-- message coupé en fin de ligne s'y retrouve entier.
local function flow()
  local c = {}
  for row = 1, 24 do
    for x = 4, 35 do
      local b = vram:read_u8(x + 64 * (7 + row))
      if b >= 32 and b < 127 then c[#c + 1] = string.char(b) else c[#c + 1] = "." end
    end
  end
  return table.concat(c)
end
local function dump(name, a, n)
  local f = assert(io.open(out .. "/" .. name, "wb"))
  for k = 0, n - 1 do f:write(string.char(mem:read_u8(a + k))) end
  f:close()
end
local function fin(why, t)
  dump("res.bin", 0x3100, 32)
  local f = assert(io.open(out .. "/texte.txt", "w")); f:write(screen()); f:close()
  f = assert(io.open(out .. "/flux.txt", "w")); f:write(flow()); f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), CURLIN=%d, VARTAB=%04X, ARYEND=%04X, FRETOP=%04X, MEMSIZ=%04X, S=%04X ; %d accès à l'EF9345, écart minimal après une commande %.0f µs ; ",
    why, t, D.run or 0, w(0xE2), w(0x95), w(0x99), w(0x9B), w(0xA1), cpu.state["S"].value, D.writes, D.gap * 1e6))
  local per = {}
  for r = 0, 15 do if D.per and D.per[r] then per[#per + 1] = string.format("R%d:%d", r, D.per[r]) end end
  f:write("par registre " .. table.concat(per, " ") .. "\n")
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
    if CLOAD ~= "" then
      kb:post('CLOAD"' .. CLOAD .. '"\r')
      for _, c in pairs(manager.machine.cassettes) do c:play() end
      D.step = 2
    else D.step = 3 end
  elseif D.step == 2 then
    if not kb.is_posting and w(0x95) - w(0x93) == LEN then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 3 then
    if typer(text1, t) then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 4 and t >= D.wait then
    local tx = w(0x93)
    dump("prog.bin", tx, w(0x95) - tx)
    local f = assert(io.open(out .. "/txttab.txt", "w")); f:write(string.format("%d\n", tx)); f:close()
    D.i = 1; D.step = 5; D.wait = t + 0.5
  elseif D.step == 5 then
    if typer(text2, t) then D.step = 6; D.wait = t + 0.6 end
  elseif D.step == 6 and t >= D.wait then
    D.step = 7
  elseif D.step == 7 then
    local cur = w(0xE2)
    if END_LINE > 0 and cur == END_LINE then D.n = D.n + 1
    elseif cur == 0xFFFF and t > D.run + 2.0 then D.m = D.m + 1
    else D.n = 0; D.m = 0 end
    if D.n >= 30 then D.step = 9; fin("boucle finale atteinte", t) end
    if D.m >= 30 and D.step == 7 then D.step = 9; fin("retour au mode direct", t) end
    if D.step == 7 and t > D.run + 2.0 and t >= (D.look or 0) then
      D.look = t + 1.0
      local txt = flow()
      if MSG ~= "" and txt:find(MSG, 1, true) then D.step = 9; fin("message affiché", t)
      elseif txt:find(" ERROR", 1, true) or txt:find(DATA_MSG, 1, true) then D.step = 9; fin("erreur affichée", t) end
    end
  end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 9000.0;

/// Adresse des codes `R` rangés par les lignes de test (`$3100`, RAM
/// laissée libre par le BASIC de l'Alice).
const RESULTS: u32 = 0x3100;

/// Message des `DATA` (export en français).
const DATA_MESSAGE: &str = "ERREUR DANS LES DATA";

/// Peinture d'une frame : code de couleur en `(x, y)`, `None` =
/// transparent.
pub(crate) type Paint = Box<dyn Fn(i32, i32) -> Option<u32>>;

/// Chargement du programme dans l'émulateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Texte `.bas` tapé au clavier.
    Typed,
    /// Cassette `.c10` chargée par `CLOAD`.
    Cload,
}

/// Machine émulée : pilote et taille de la RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Machine {
    /// `alice32`, 8 Ko.
    Alice32,
    /// `alice32 -ramsize 24K`.
    Alice32x24,
    /// `alice90`, 32 Ko.
    Alice90,
}

impl Machine {
    fn driver(self) -> &'static str {
        match self {
            Self::Alice32 | Self::Alice32x24 => "alice32",
            Self::Alice90 => "alice90",
        }
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Alice32x24 => &["-ramsize", "24K"],
            Self::Alice32 | Self::Alice90 => &[],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Alice32 => "alice32",
            Self::Alice32x24 => "alice32-24k",
            Self::Alice90 => "alice90",
        }
    }
}

/// Un cas : projet, options d'export, lignes de test (numérotées avant la
/// boucle finale ; `@` = ligne du sous-programme), exécutions, message de
/// refus attendu.
struct Case {
    tag: &'static str,
    title: String,
    project: Project,
    options: Vec<&'static str>,
    tests: Vec<String>,
    runs: Vec<(Machine, Load)>,
    refusal: Option<&'static str>,
}

/// Projet `alice` de plusieurs sprites (`specs` : taille et peinture de
/// chaque frame).
fn project(mode_id: &str, specs: &[(Size, Vec<Paint>)]) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = crate::alice::project(mode_id, first.0, |_, _| Some(0))?;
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

fn sets(p: &Project) -> Result<Sets, String> {
    sets_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode de l'Alice", p.mode))
}

/// Frames encodées (`.alf`) de chaque sprite, par sprite puis par frame.
type Frames = Vec<Vec<Vec<u8>>>;

/// Table des caractères et frames encodées de chaque sprite (encodeurs
/// `alice-chars`, indépendamment du programme exporté).
fn encoded(p: &Project) -> Result<(Vec<u8>, Frames), String> {
    let (_, mode) = find_mode("alice", &p.mode).ok_or("profil alice absent")?;
    let t = Transparency::Mask;
    let sprites = &p.sheets[0].sprites;
    let ccs: Vec<ColorContext> = sprites
        .iter()
        .map(|s| ColorContext::for_sprite(mode, p, s))
        .collect();
    let cs = Charset::build(
        sets(p)?,
        t,
        sprites
            .iter()
            .zip(&ccs)
            .flat_map(|(s, cc)| s.animations[0].frames.iter().map(move |f| (cc, f))),
    )
    .map_err(|e| e.to_string())?;
    let frames = sprites
        .iter()
        .zip(&ccs)
        .map(|(s, cc)| {
            s.animations[0]
                .frames
                .iter()
                .map(|f| encode_frame(&cs, cc, f, t))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((cs.table(), frames))
}

/// Lignes numérotées d'un texte BASIC (une ligne retapée remplace
/// l'ancienne).
pub(crate) fn parse_listing(text: &str, out: &mut BTreeMap<u32, String>) -> Result<(), String> {
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        let (n, rest) = l.split_once(' ').ok_or_else(|| format!("ligne « {l} »"))?;
        let n: u32 = n.parse().map_err(|_| format!("numéro « {n} »"))?;
        out.insert(n, rest.to_owned());
    }
    Ok(())
}

/// Numéro de la boucle finale `N GOTO N` (0 sans exemple).
pub(crate) fn end_line(listing: &BTreeMap<u32, String>) -> u32 {
    listing
        .iter()
        .find(|(n, l)| **l == format!("GOTO {n}"))
        .map_or(0, |(n, _)| *n)
}

/// Première ligne du sous-programme d'affichage.
fn draw_line(listing: &BTreeMap<u32, String>) -> Result<u32, String> {
    listing
        .iter()
        .find(|(_, l)| l.starts_with("R=3:IF S<0"))
        .map(|(n, _)| *n)
        .ok_or_else(|| "sous-programme d'affichage absent".into())
}

/// Lignes de test numérotées juste avant la boucle finale `end`, `@`
/// remplacé par la ligne du sous-programme `d`.
pub(crate) fn test_lines(tests: &[String], end: u32, d: u32) -> String {
    let first = end - tests.len() as u32;
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| format!("{} {}\n", first + i as u32, t.replace('@', &d.to_string())))
        .collect()
}

/// Valeur d'un nombre des lignes produites ou de test (signe, décimales,
/// exposant `E`).
pub(crate) fn number(s: &str) -> Result<f64, String> {
    s.trim().parse().map_err(|_| format!("nombre « {s} »"))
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
/// préparation supposées fausses : mémoire suffisante, somme juste).
fn simulate(listing: &BTreeMap<u32, String>, end: u32, d: u32) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    let mut vars = [0f64; 4];
    let gosub = format!("GOSUB {d}");
    for line in listing.range(..end).map(|(_, l)| l) {
        if line.starts_with("DIM Q(7)") {
            sim.background = true;
        }
        if line.starts_with("REM ") || !line.contains(&gosub) {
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

/// Écran attendu, codes rangés (adresse → code) et nombre d'accès du
/// programme aux registres de l'EF9345 (un par `POKE` de 48928 à 48936).
struct Expected {
    screen: Vec<u8>,
    results: BTreeMap<u32, u8>,
    writes: usize,
}

/// Accès aux registres pour dessiner la frame `bytes` : par rangée, R6 ;
/// par cellule opaque, R1, R2, R3, R7 et le lancement de `KRF`.
fn draw_writes(bytes: &[u8]) -> usize {
    let (w, h) = (usize::from(bytes[0]), usize::from(bytes[1]));
    let opaque = bytes[2..2 + 3 * w * h]
        .chunks_exact(3)
        .filter(|c| c[1] != 0)
        .count();
    h + 5 * opaque
}

/// Code attendu du sous-programme pour `S`, `F`, `X`, `Y` et effet sur
/// l'écran (règle du sous-programme : 3 si un argument est négatif ou non
/// entier, 2 si le sprite ou la frame n'existe pas, 1 si la frame déborde).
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
    let drawn = screen
        .draw(bytes, v[2] as u8, v[3] as u8)
        .map_err(|e| e.to_string())?;
    if !drawn {
        return Err("modèle et règle du sous-programme diffèrent".into());
    }
    Ok(0)
}

/// Calcule l'écran (codes de couleur) et les codes d'après la simulation.
fn expected(p: &Project, sim: &Simulated) -> Result<Expected, String> {
    let s = sets(p)?;
    let (table, frames) = encoded(p)?;
    let mut screen = Screen::new();
    screen.dor = s.dor;
    screen.load_chars(&table).map_err(|e| e.to_string())?;
    // DOR et ROR (4), puis R6 et 10 tranches de 3 accès par caractère,
    // puis le fond : R1, R2, et par rangée R6, R7 et 40 fois R3 et KRF.
    let glyphs = (table.len() - 2) / 12;
    let mut writes = 4 + 31 * glyphs + 2 + 25 * (2 + 2 * COLUMNS);
    if !sim.background {
        return Err("remplissage du fond absent".into());
    }
    let blank_b = s.b_bytes.first().copied().ok_or("aucun jeu")?;
    for row in 0..SCREEN_ROWS {
        let y = if row == 0 { 0 } else { 7 + row as u8 };
        for col in 0..COLUMNS {
            let a = plain_attribute(s.kind, ((col + row) % 8) as u8);
            screen.krf(y, col as u8, [BLANK_CODE, blank_b, a]);
        }
    }
    let mut results = BTreeMap::new();
    for &(v, target) in &sim.calls {
        let code = call(&mut screen, &frames, v)?;
        if code == 0 {
            writes += draw_writes(&frames[v[0] as usize][v[1] as usize]);
        }
        if let Some(t) = target {
            results.insert(t, code);
        }
    }
    Ok(Expected {
        screen: screen.render().map_err(|e| e.to_string())?,
        results,
        writes,
    })
}

/// Fichier exporté de suffixe `suffix`.
pub(crate) fn file<'a>(files: &'a [OutputFile], suffix: &str) -> Result<&'a OutputFile, String> {
    files
        .iter()
        .find(|f| f.name.ends_with(suffix))
        .ok_or_else(|| format!("fichier {suffix} absent"))
}

/// Exporte le cas dans `dir` ; retourne les fichiers.
fn export(dir: &Path, c: &Case) -> Result<Vec<OutputFile>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
    let files = run_export_with(&c.project, "alice-basic", &ExportScope::Project, &opts)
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
}

fn prepare(c: &Case, files: &[OutputFile]) -> Result<Prepared, String> {
    let text = String::from_utf8_lossy(&file(files, ".bas")?.bytes).into_owned();
    let cas = read_cas(&file(files, ".c10")?.bytes).map_err(|e| e.to_string())?;
    let tokens = tokenize(&text, TXTTAB).map_err(|e| e.to_string())?;
    if cas.file_type != 0 || cas.data != tokens || usize::from(cas.load) != tokens.len() {
        return Err(format!(
            "cassette : programme différent du texte tokenisé (type {}, {} octets, longueur annoncée {}, {} octets attendus)",
            cas.file_type,
            cas.data.len(),
            cas.load,
            tokens.len()
        ));
    }
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let end = end_line(&listing);
    if end == 0 {
        return Err("boucle finale absente".into());
    }
    let (tests, want) = if c.refusal.is_some() {
        (String::new(), None)
    } else {
        let d = draw_line(&listing)?;
        let tests = test_lines(&c.tests, end, d);
        parse_listing(&tests, &mut listing)?;
        let sim = simulate(&listing, end, d)?;
        (tests, Some(expected(&c.project, &sim)?))
    };
    Ok(Prepared {
        text,
        cas_name: cas.name,
        cas_len: cas.data.len(),
        end,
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
        "{}{}",
        machine.label(),
        if load == Load::Cload { "-cload" } else { "" }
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
        .replace("@LEN@", &pre.cas_len.to_string())
        .replace(
            "@END@",
            &if c.refusal.is_some() { 0 } else { pre.end }.to_string(),
        )
        .replace("@LIMIT@", &format!("{LIMIT:.1}"))
        .replace("@MSG@", c.refusal.unwrap_or(""))
        .replace("@DATAMSG@", DATA_MESSAGE)
        .replace(
            "@OUT@",
            &std::path::absolute(&io)
                .map_err(|e| e.to_string())?
                .display()
                .to_string(),
        );
    let cas = file_path(dir, ".c10")?;
    let start = std::time::Instant::now();
    let status = launch(
        &mame,
        roms,
        machine.driver(),
        &lua,
        Some(&cas),
        machine.args(),
    )?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut lines = Vec::new();
    // 1. Programme en mémoire = programme tokenisé par l'éditeur.
    let prog = read("prog.bin")?;
    let txttab: u16 = String::from_utf8_lossy(&read("txttab.txt")?)
        .trim()
        .parse()
        .map_err(|_| "TXTTAB illisible".to_string())?;
    let want_prog = tokenize(&pre.text, txttab).map_err(|e| e.to_string())?;
    let same_prog = prog == want_prog;
    let mut ok = same_prog && txttab == TXTTAB;
    lines.push(format!(
        "  {label} : programme {} ({} octets en ${txttab:04X}) {} au programme tokenisé par l'éditeur",
        if load == Load::Cload {
            format!("chargé par CLOAD\"{}\"", pre.cas_name)
        } else {
            format!("tapé ({} lignes)", pre.text.lines().count())
        },
        prog.len(),
        if same_prog { "identique" } else { "DIFFÉRENT" }
    ));
    let text = String::from_utf8_lossy(&read("texte.txt").unwrap_or_default()).into_owned();
    if let Some(msg) = c.refusal {
        let shown = String::from_utf8_lossy(&read("flux.txt").unwrap_or_default()).contains(msg);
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
        let rows: Vec<&str> = text
            .split('|')
            .map(|r| r.trim_matches('.').trim())
            .filter(|r| !r.is_empty())
            .collect();
        lines.push(format!("  {label} : écran : {}", rows.join(" | ")));
    }
    // 2. Codes du sous-programme.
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
            "  {label} : codes R (adresse:attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 3. Accès aux registres de l'EF9345 pendant l'exécution : ceux des
    // POKE du programme et aucun autre (la ROM n'y touche pas).
    let counted = fin
        .split(" accès à l'EF9345")
        .next()
        .and_then(|h| h.rsplit(' ').next())
        .and_then(|n| n.parse::<usize>().ok());
    ok &= counted == Some(want.writes);
    lines.push(format!(
        "  {label} : accès aux registres de l'EF9345 pendant l'exécution : {} mesurés, {} attendus (POKE du programme) : {}",
        counted.map_or("?".into(), |n| n.to_string()),
        want.writes,
        if counted == Some(want.writes) {
            "conformes"
        } else {
            "DIFFÉRENTS"
        }
    ));
    // 4. Écran entier.
    let (bad, first) = compare(
        &mame.join(format!("snap/{}/0000.png", machine.driver())),
        &want.screen,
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
pub(crate) fn file_path(dir: &Path, suffix: &str) -> Result<std::path::PathBuf, String> {
    std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with(suffix))
        .ok_or_else(|| format!("fichier {suffix} absent de {}", dir.display()))
}

/// Bichrome : cellules de deux couleurs (paire selon la cellule et la
/// graine), motif diagonal, une cellule sur cinq transparente.
pub(crate) fn bichrome(seed: i32) -> Paint {
    Box::new(move |x, y| {
        let (cx, cy) = (x / 8, y / 10);
        let n = cx + 3 * cy + seed;
        if n % 5 == 4 {
            return None;
        }
        let fg = (n as u32) % 8;
        let bg = (fg + 1 + (n as u32 / 8) % 7) % 8;
        Some(if (x + 2 * y + seed) % 3 == 0 || x % 8 == 7 {
            fg
        } else {
            bg
        })
    })
}

/// Quadrichrome : quatre couleurs par cellule, une cellule sur quatre
/// transparente.
pub(crate) fn quadrichrome(seed: i32) -> Paint {
    Box::new(move |x, y| {
        let (cx, cy) = (x / 4, y / 10);
        let n = (cx + 3 * cy + seed) as u32;
        if n % 4 == 3 {
            return None;
        }
        let set = [n % 8, (n + 1) % 8, (n + 3) % 8, (n + 6) % 8];
        Some(set[((x % 4) + (y % 10) + (x * y) % 3) as usize % 4])
    })
}

/// Plein écran bichrome : `n` cellules différentes (et le caractère vide).
pub(crate) fn full_bichrome(glyphs: u32) -> Paint {
    Box::new(move |x, y| {
        let n = (x / 8 + 40 * (y / 10)) as u32;
        let g = n % glyphs + 1;
        let k = (x % 8 + 8 * (y % 10)) as u32;
        let bg = n % 8;
        let fg = (bg + 1 + (n / 8) % 7) % 8;
        Some(if k < 9 && (g >> k) & 1 == 1 { fg } else { bg })
    })
}

/// Plein écran quadrichrome : 399 cellules différentes (et le caractère
/// vide).
pub(crate) fn full_quadrichrome(x: i32, y: i32) -> Option<u32> {
    let n = (x / 4 + 40 * (y / 10)) as u32;
    let g = n % 399 + 1;
    let mut set = [n % 8, (n + 1) % 8, (n + 3) % 8, (n + 6) % 8];
    set.sort_unstable();
    let k = (x % 4 + 4 * (y % 10)) as u32;
    let rank = match k {
        0..5 => (g >> (2 * k)) & 3,
        5..9 => k - 5,
        _ => 0,
    };
    Some(set[rank as usize])
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en `sw-bichrome` avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "alice",
        "sw-bichrome",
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
    let files = run_export_with(p, "alice-basic", &ExportScope::Project, &opts)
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

/// Projet bichrome `memoire=8` dont le programme laisse le moins de place
/// libre : sprite de `w`×`h` cellules de motifs qui se répètent toutes les
/// 40 cellules (`full_bichrome(40)`) ; pour chaque largeur, la plus grande
/// hauteur acceptée (recherche dichotomique), puis la largeur qui laisse le
/// moins de place ; retourne aussi cette place.
fn limit_project() -> Result<(Project, usize), String> {
    let make = |w: u32, h: u32| {
        project(
            "sw-bichrome",
            &[(Size::new(8 * w, 10 * h), vec![full_bichrome(40)])],
        )
    };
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

/// Lignes de test des codes (`@` = ligne du sous-programme) pour un sprite
/// 0 de `w`×`h` cellules et 2 frames, sprite 1 présent.
fn code_tests(w: u32, h: u32) -> Vec<String> {
    let r = 40 - w;
    let b = 24 - h;
    vec![
        "S=9:F=0:X=0:Y=0:GOSUB @:POKE 12544,R:S=0:F=9:GOSUB @:POKE 12545,R".into(),
        "S=0:F=1:X=-1:GOSUB @:POKE 12546,R:X=0.5:GOSUB @:POKE 12547,R:X=0:S=0.5:GOSUB @:POKE 12548,R".into(),
        format!("S=0:F=1:X={}:Y=0:GOSUB @:POKE 12549,R:X=0:Y={}:GOSUB @:POKE 12550,R", r + 1, b + 1),
        format!("S=0:F=1:X={r}:Y={b}:GOSUB @:POKE 12551,R:X=1E9:GOSUB @:POKE 12552,R"),
        "S=1:F=0:X=0:Y=0:GOSUB @:POKE 12553,R:F=1:GOSUB @:POKE 12554,R".into(),
    ]
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    use Load::{Cload, Typed};
    use Machine::{Alice32, Alice32x24, Alice90};
    let (limit, spare) = limit_project()?;
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en sw-bichrome (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            runs: vec![(Alice32, Typed)],
            refusal: None,
        },
        Case {
            tag: "bichrome",
            title: "sw-bichrome : 32×20 (2 frames) et 16×10, codes R (sprite et frame inexistants, arguments refusés, hors de l'écran, coin), memoire=8".into(),
            project: project(
                "sw-bichrome",
                &[
                    (Size::new(32, 20), vec![bichrome(0), bichrome(2)]),
                    (Size::new(16, 10), vec![bichrome(5)]),
                ],
            )?,
            options: vec![],
            tests: code_tests(4, 2),
            runs: vec![(Alice32, Typed), (Alice90, Cload)],
            refusal: None,
        },
        Case {
            tag: "quadrichrome",
            title: "sw-quadrichrome : 12×20 (2 frames) et 8×10, codes R, numérotation 100 de 5 en 5, memoire=8".into(),
            project: project(
                "sw-quadrichrome",
                &[
                    (Size::new(12, 20), vec![quadrichrome(0), quadrichrome(1)]),
                    (Size::new(8, 10), vec![quadrichrome(6)]),
                ],
            )?,
            options: vec!["ligne=100", "pas=5"],
            tests: code_tests(3, 2).into_iter().take(4).collect(),
            runs: vec![(Alice32, Cload), (Alice90, Typed)],
            refusal: None,
        },
        Case {
            tag: "memoire24",
            title: "sw-bichrome : 320×80 (2 frames, trop grand pour memoire=8), memoire=24 : Alice 32 avec extension de 16 Ko".into(),
            project: project(
                "sw-bichrome",
                &[(Size::new(320, 80), vec![bichrome(1), full_bichrome(60)])],
            )?,
            options: vec!["memoire=24"],
            tests: vec![],
            runs: vec![(Alice32x24, Cload)],
            refusal: None,
        },
        Case {
            tag: "refus-8k",
            title: "programme memoire=24 sur une Alice 32 de 8 Ko : refus par le contrôle de MEMSIZ".into(),
            project: project("sw-bichrome", &[(Size::new(16, 10), vec![bichrome(3)])])?,
            options: vec!["memoire=24"],
            tests: vec![],
            runs: vec![(Alice32, Typed), (Alice32, Cload)],
            refusal: Some("MEMOIRE INSUFFISANTE (24 KO REQUIS)"),
        },
        Case {
            tag: "bichrome-plein",
            title: "sw-bichrome : 320×240, 300 caractères (G'0, G'10, G'11 pleins), memoire=32".into(),
            project: project(
                "sw-bichrome",
                &[(Size::new(320, 240), vec![full_bichrome(299)])],
            )?,
            options: vec!["memoire=32"],
            tests: vec![],
            runs: vec![(Alice90, Cload)],
            refusal: None,
        },
        Case {
            tag: "quadrichrome-plein",
            title: "sw-quadrichrome : 160×240, 400 caractères (Q4 à Q7 pleins), memoire=32".into(),
            project: project(
                "sw-quadrichrome",
                &[(Size::new(160, 240), vec![Box::new(full_quadrichrome)])],
            )?,
            options: vec!["memoire=32"],
            tests: vec![],
            runs: vec![(Alice90, Cload)],
            refusal: None,
        },
        Case {
            tag: "limite",
            title: format!(
                "sw-bichrome, memoire=8 : programme au plus près de la limite ({spare} octet(s) libre(s) annoncé(s))"
            ),
            project: limit,
            options: vec![],
            tests: vec![],
            runs: vec![(Alice32, Cload)],
            refusal: None,
        },
    ])
}

/// Cible `alice-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("alice-basic")?;
    let only = std::env::var("ALICE_BASIC_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; programmes tapés au clavier (natkeyboard) ou chargés par CLOAD",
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
        name: "alice-basic",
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
            let files =
                run_export_with(&c.project, "alice-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            if let Some(w) = &pre.want {
                assert_eq!(w.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            }
            assert!(
                pre.tests.lines().all(|l| l.len() <= 127),
                "{} : ligne de test trop longue",
                c.tag
            );
        }
    }

    /// Le cas 24 Ko est refusé en 8 Ko ; le cas limite tient de justesse ;
    /// les cas pleins remplissent les jeux.
    #[test]
    fn memory_cases_are_where_they_should_be() {
        let cs = cases().unwrap();
        let k24 = cs.iter().find(|c| c.tag == "memoire24").unwrap();
        assert!(spare_of(&k24.project, &["memoire=8"]).is_err());
        let (_, spare) = limit_project().unwrap();
        assert!(spare < 200, "{spare}");
        for (tag, n) in [("bichrome-plein", 300), ("quadrichrome-plein", 400)] {
            let c = cs.iter().find(|c| c.tag == tag).unwrap();
            let (table, _) = encoded(&c.project).unwrap();
            assert_eq!((table.len() - 2) / 12, n, "{tag}");
            assert!(spare_of(&c.project, &["memoire=24"]).is_err(), "{tag}");
        }
    }

    #[test]
    fn simulation_of_calls() {
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 DIM Q(7):FOR K=0 TO 7:Q(K)=17*K:NEXT K\n20 S=0:F=1:X=5:Y=2:GOSUB 100\n38 S=9:GOSUB 100:POKE 12544,R:X=-1:GOSUB 100:POKE 12545,R\n40 GOTO 40\n100 R=3:IF S<0 OR F<0\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing), 40);
        assert_eq!(draw_line(&listing).unwrap(), 100);
        let sim = simulate(&listing, 40, 100).unwrap();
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
        assert_eq!(
            test_lines(&["A @".into(), "B".into()], 40, 100),
            "38 A 100\n39 B\n"
        );
    }
}
