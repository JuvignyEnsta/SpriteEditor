//! Vérification Philips VG 5000 : programmes BASIC de l'export
//! `vg5000-basic` (ADR-095), **tapés au clavier** ou chargés par `CLOAD`
//! depuis la cassette `.k7` exportée, dans **MAME** 0.264 sans fenêtre
//! (pilote `vg5k`, ROM 1.1 et 1.0, 16, 32 et 48 Ko), puis lancés par
//! `RUN` ; capture comparée pixel par pixel à l'écran attendu.
//!
//! ROM : celles de la cible `vg5000` (`vg5k.zip` lu en place par
//! `-rompath`, voir [`crate::vg5000::rom_dir`]).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : à 4 s de temps émulé, programme
//! **tapé** ligne par ligne (`natkeyboard` ; après chaque ligne, attente que
//! `VARTAB` (`$49D8`) change, c'est-à-dire que la ligne soit rangée, puis
//! 0,5 s) ou **chargé** par `CLOAD"NOM"` (lecture de la cassette lancée par
//! le script ; attente que `VARTAB − TXTTAB` atteigne la taille du
//! programme) ; mémoire de `TXTTAB` (`$488E`) à `VARTAB − 1` copiée et
//! comparée au programme tokenisé par l'éditeur ; frappe des lignes de test
//! (codes `R` rangés par `POKE B-40+k,R` dans l'espace des chaînes, que le
//! programme n'emploie pas : rempli de `$FF` avant `RUN`), puis de `RUN` ;
//! quand `CURLIN` (`$488C`) vaut la ligne de la boucle finale pendant 30
//! images, 100 images d'observation (au moins 10 recopies possibles de
//! l'écran par la ROM) : **aucune** écriture dans les ports de l'EF9345
//! (`$8F`, `$CF`) ni mise à 1 du bit 0 de `$47FB` n'est admise, et le
//! compteur d'interruptions de la ROM (`$4800`) doit avancer (interruptions
//! rétablies par le code machine) ; puis copie des codes, capture et
//! sortie. Arrêt anticipé si le BASIC revient au mode direct (`CURLIN` =
//! `$FFFF` pendant 30 images : message d'erreur) ; texte de l'écran relu
//! dans la copie de la ROM (`$4000 + 80 × rangée + 2 × colonne`). Cas de
//! refus : programme `memoire=48` lancé sur un VG 5000 de 16 Ko et de
//! 32 Ko ; fin quand le message attendu paraît.
//!
//! Attendu : programme simulé (fond de `POKE B+9,c:CALL B`, appels `GOSUB`
//! avec leurs `S`, `F`, `X`, `Y` évalués), écran calculé par le modèle de
//! l'EF9345 (`native::vg5000::screen`, marge cyan) avec la table des
//! caractères et les frames encodées indépendamment du programme, codes
//! calculés d'après la règle du sous-programme et des routines.
//!
//! `VG5000_BASIC_CASE` = étiquette : un seul cas.

use crate::alice::compare;
use crate::alice_basic::{
    Paint, bichrome, end_line, file, file_path, full_bichrome, full_quadrichrome, number,
    parse_listing, quadrichrome, test_lines,
};
use crate::dragon::launch;
use crate::vg5000::{Machine, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::basic::vg5000::{VARIABLE_SIZE, VARIABLES, tokenize};
use sprite_formats::export::{ExportOptions, ExportScope, OutputFile, run_export_with};
use sprite_formats::native::ef9345::{BLANK_CODE, COLUMNS, SCREEN_ROWS, plain_attribute};
use sprite_formats::native::vg5000::{
    Charset, K7_BASIC, Screen, TXTTAB, encode_frame, read_k7, screen as model_screen,
};
use sprite_hardware::ef9345::Sets;
use sprite_hardware::profiles::vg5000::sets_of;
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange ;
/// `@CLOAD@` : nom de la cassette à charger (vide : programme tapé) ;
/// `@LEN@` : taille du programme ; `@END@` : ligne de la boucle finale
/// (0 : refus attendu) ; `@RES@` : adresse des codes ; `@LIMIT@` : temps
/// émulé maximal ; `@MSG@` : message de refus attendu.
const RUN_LUA: &str = r#"-- sprite-verify : programme VG 5000 tapé ou chargé, puis lancé.
D = D or { step = 0, i = 1, wait = 4.0, n = 0, m = 0, posted = false, ef = 0, efloop = 0, flag = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local iosp = cpu.spaces["io"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "rb")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local CLOAD, LEN, END_LINE, RES = "@CLOAD@", @LEN@, @END@, @RES@
local MSG = "@MSG@"
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
-- Écritures dans les ports de l'EF9345 ($8F, $CF) et mises à 1 de la
-- demande de recopie de l'écran (bit 0 de $47FB), comptées pendant
-- l'observation de la boucle finale.
if not D.tap then
  D.tap = iosp:install_write_tap(0x00, 0xff, "eftap", function(offset, data, mask)
    local p = offset & 0xff
    if p == 0x8f or p == 0xcf then
      D.ef = D.ef + 1
      if D.inloop then D.efloop = D.efloop + 1 end
    end
  end)
  D.tap2 = mem:install_write_tap(0x47fb, 0x47fb, "flagtap", function(offset, data, mask)
    if D.inloop and (data & 1) == 1 then D.flag = D.flag + 1 end
  end)
end
-- Frappe ligne par ligne : chaque ligne est postée, puis on attend la fin
-- de la frappe et que VARTAB change (ligne rangée), ou 3 s (commande).
local function typer(text, t)
  if kb.is_posting then D.wait = t + 0.3; return false end
  if t < D.wait then return false end
  if D.posted then
    if w(0x49D8) == D.vt and t < D.wait + 3.0 then return false end
    D.posted = false; D.wait = t + 0.5; return false
  end
  if D.i > #text then return true end
  local e = text:find("\n", D.i, true) or (#text + 1)
  local line = text:sub(D.i, e - 1); D.i = e + 1
  D.vt = w(0x49D8); D.posted = (line:match("^%d") ~= nil)
  if line == "RUN" then
    -- Zone des codes remplie de $FF.
    for a = RES, RES + 31 do mem:write_u8(a, 0xFF) end
    D.run = t
  end
  kb:post(line .. "\r"); D.wait = t + 0.3
  return false
end
-- Texte de l'écran du BASIC (copie de la ROM en $4000 : 80 octets par
-- rangée, caractère puis attribut), rangées mises bout à bout : un message
-- coupé en fin de rangée s'y retrouve entier.
local function flow()
  local c = {}
  for row = 0, 24 do
    for x = 0, 39 do
      local b = mem:read_u8(0x4000 + 80 * row + 2 * x)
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
  dump("res.bin", RES, 32)
  local f = assert(io.open(out .. "/flux.txt", "w")); f:write(flow()); f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), CURLIN=%d, VARTAB=%04X, 49DA=%04X, 49DC=%04X, MEMSIZ=%04X, pile=%04X, SP=%04X ; boucle : %d écriture(s) dans l'EF9345, %d demande(s) de recopie, 47FB=%02X, %d interruption(s) en %d images\n",
    why, t, D.run or 0, w(0x488C), w(0x49D8), w(0x49DA), w(0x49DC), w(0x491F), w(0x4895), cpu.state["SP"].value,
    D.efloop, D.flag, mem:read_u8(0x47FB), D.irq or 0, D.frames or 0))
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
    if t < 4.0 then return end
    if CLOAD ~= "" then
      kb:post('CLOAD"' .. CLOAD .. '"\r')
      for _, c in pairs(manager.machine.cassettes) do c:play() end
      D.step = 2
    else D.step = 3 end
  elseif D.step == 2 then
    if not kb.is_posting and w(0x49D8) - w(0x488E) == LEN then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 3 then
    if typer(text1, t) then D.step = 4; D.wait = t + 1.0 end
  elseif D.step == 4 and t >= D.wait then
    local tx = w(0x488E)
    dump("prog.bin", tx, w(0x49D8) - tx)
    local f = assert(io.open(out .. "/txttab.txt", "w")); f:write(string.format("%d\n", tx)); f:close()
    D.i = 1; D.step = 5; D.wait = t + 0.5
  elseif D.step == 5 then
    if typer(text2, t) then D.step = 6; D.wait = t + 0.6 end
  elseif D.step == 6 and t >= D.wait then
    D.step = 7
  elseif D.step == 7 then
    local cur = w(0x488C)
    if END_LINE > 0 and cur == END_LINE then D.n = D.n + 1
    elseif cur == 0xFFFF and t > D.run + 2.0 then D.m = D.m + 1
    else D.n = 0; D.m = 0 end
    if D.n >= 30 then
      D.step = 8; D.inloop = true; D.f0 = 0; D.c = mem:read_u8(0x4800); D.irq = 0
    elseif D.m >= 30 then
      D.step = 9
      if MSG ~= "" and flow():find(MSG, 1, true) then fin("message affiché", t)
      else fin("retour au mode direct", t) end
    end
  elseif D.step == 8 then
    local c = mem:read_u8(0x4800)
    D.irq = D.irq + (c - D.c) % 256; D.c = c
    D.f0 = D.f0 + 1
    if w(0x488C) ~= END_LINE then D.step = 9; fin("boucle finale quittée", t)
    elseif D.f0 >= 100 then D.frames = D.f0; D.step = 9; fin("boucle finale atteinte", t) end
  end
end
SUB = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"#;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 6000.0;

/// Décalage des codes `R` sous le bloc (`POKE B-40+k,R`) : dans les 50
/// octets des chaînes, sous `MEMSIZ` = B − 1 et au-dessus de la pile.
const RESULTS_BELOW: u16 = 40;

/// Chargement du programme dans l'émulateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Texte `.bas` tapé au clavier.
    Typed,
    /// Cassette `.k7` chargée par `CLOAD`.
    Cload,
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

/// Projet `vg5000` de plusieurs sprites (`specs` : taille et peinture de
/// chaque frame).
fn project(mode_id: &str, specs: &[(Size, Vec<Paint>)]) -> Result<Project, String> {
    let first = specs.first().ok_or("aucun sprite")?;
    let mut p = crate::vg5000::project(mode_id, first.0, |_, _| Some(0))?;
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
    sets_of(&p.mode).ok_or_else(|| format!("mode {} : pas un mode du VG 5000", p.mode))
}

/// Frames encodées (`.vgf`) de chaque sprite, par sprite puis par frame.
type Frames = Vec<Vec<Vec<u8>>>;

/// Table des caractères et frames encodées de chaque sprite (encodeurs
/// `vg5000-chars`, indépendamment du programme exporté).
fn encoded(p: &Project) -> Result<(Vec<u8>, Frames), String> {
    let (_, mode) = find_mode("vg5000", &p.mode).ok_or("profil vg5000 absent")?;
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

/// Première ligne du sous-programme d'affichage.
fn draw_line(listing: &BTreeMap<u32, String>) -> Result<u32, String> {
    listing
        .iter()
        .find(|(_, l)| l.starts_with("R=3:IF S<0"))
        .map(|(n, _)| *n)
        .ok_or_else(|| "sous-programme d'affichage absent".into())
}

/// Appel simulé : `S`, `F`, `X`, `Y`, rang `k` du code rangé en `B-40+k`.
type Call = ([f64; 4], Option<u16>);

/// Effets attendus d'un programme : fond de `CALL B`, appels.
#[derive(Debug, Default, PartialEq)]
struct Simulated {
    background: Option<u8>,
    calls: Vec<Call>,
}

/// Exécution simulée jusqu'à la boucle finale (conditions `IF` de la
/// préparation supposées fausses : mémoire suffisante, somme juste).
fn simulate(listing: &BTreeMap<u32, String>, end: u32, d: u32) -> Result<Simulated, String> {
    let mut sim = Simulated::default();
    let mut vars = [0f64; 4];
    let gosub = format!("GOSUB {d}");
    let slot = format!("POKE B-{RESULTS_BELOW}+");
    for line in listing.range(..end).map(|(_, l)| l) {
        if let Some(c) = line
            .strip_prefix("POKE B+9,")
            .and_then(|r| r.strip_suffix(":CALL B"))
        {
            sim.background = Some(c.parse().map_err(|_| format!("fond « {c} »"))?);
            continue;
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
            } else if let Some(r) = st.strip_prefix(&slot).and_then(|r| r.strip_suffix(",R")) {
                let k = r.parse().map_err(|_| format!("rang « {r} »"))?;
                if let Some(c) = sim.calls.last_mut() {
                    c.1 = Some(k);
                }
            } else {
                return Err(format!("instruction « {st} » non simulée"));
            }
        }
    }
    Ok(sim)
}

/// Écran attendu et codes rangés (rang → code).
struct Expected {
    screen: Vec<u8>,
    results: BTreeMap<u16, u8>,
}

/// Code attendu pour `S`, `F`, `X`, `Y` et effet sur l'écran (règle du
/// sous-programme : 3 si un argument est négatif, non entier ou au-delà de
/// 255 ; puis celle du code machine : 2 si le sprite ou la frame n'existe
/// pas, 1 si la frame déborde).
fn call(screen: &mut Screen, frames: &Frames, v: [f64; 4]) -> Result<u8, String> {
    if v.iter().any(|x| *x < 0.0 || *x > 255.0 || x.fract() != 0.0) {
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
        return Err("modèle et règle de la routine diffèrent".into());
    }
    Ok(0)
}

/// Calcule l'écran (codes de couleur) et les codes d'après la simulation.
fn expected(p: &Project, sim: &Simulated) -> Result<Expected, String> {
    let s = sets(p)?;
    let (table, frames) = encoded(p)?;
    let mut screen = model_screen(s);
    screen.load_chars(&table).map_err(|e| e.to_string())?;
    let bg = sim
        .background
        .ok_or("préparation de l'écran (CALL B) absente")?;
    let blank_b = s.b_bytes.first().copied().ok_or("aucun jeu")?;
    for row in 0..SCREEN_ROWS {
        let y = if row == 0 { 0 } else { 7 + row as u8 };
        for col in 0..COLUMNS {
            let c = if bg > 7 {
                (col + row) % 8
            } else {
                usize::from(bg)
            };
            screen.krf(
                y,
                col as u8,
                [BLANK_CODE, blank_b, plain_attribute(s.kind, c as u8)],
            );
        }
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
    let files = run_export_with(&c.project, "vg5000-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    Ok(files)
}

/// Préparation d'un cas : texte, cassette, bloc, boucle finale, lignes de
/// test, résultat attendu.
struct Prepared {
    text: String,
    k7_name: String,
    k7_len: usize,
    base: u16,
    end: u32,
    tests: String,
    want: Option<Expected>,
}

/// Adresse du bloc d'après la ligne `B=…:C=0` (valeur négative au-delà de
/// 32 767).
fn base_of(listing: &BTreeMap<u32, String>) -> Result<u16, String> {
    let v = listing
        .values()
        .find_map(|l| l.strip_prefix("B=")?.strip_suffix(":C=0"))
        .ok_or("ligne B= absente")?;
    let v: i32 = v.parse().map_err(|_| format!("B « {v} »"))?;
    Ok(v as u16)
}

fn prepare(c: &Case, files: &[OutputFile]) -> Result<Prepared, String> {
    let text = String::from_utf8_lossy(&file(files, ".bas")?.bytes).into_owned();
    let k7 = read_k7(&file(files, ".k7")?.bytes).map_err(|e| e.to_string())?;
    let tokens = tokenize(&text).map_err(|e| e.to_string())?;
    if k7.file_type != K7_BASIC || k7.data != tokens || k7.load != TXTTAB {
        return Err(format!(
            "cassette : programme différent du texte tokenisé (type {:02X}, {} octets en ${:04X}, {} octets attendus)",
            k7.file_type,
            k7.data.len(),
            k7.load,
            tokens.len()
        ));
    }
    let mut listing = BTreeMap::new();
    parse_listing(&text, &mut listing)?;
    let end = end_line(&listing);
    if end == 0 {
        return Err("boucle finale absente".into());
    }
    let base = base_of(&listing)?;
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
        k7_name: k7.name,
        k7_len: k7.data.len(),
        base,
        end,
        tests,
        want,
    })
}

/// Valeur hexadécimale de `key=XXXX` dans `fin`.
fn field(fin: &str, key: &str) -> Option<u16> {
    let v = fin.split(&format!("{key}=")).nth(1)?;
    u16::from_str_radix(v.get(..4)?, 16).ok()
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
        "{:?}{}",
        machine,
        if load == Load::Cload { "-cload" } else { "" }
    )
    .to_lowercase();
    let io = dir.join(format!("io-{label}"));
    let mame = dir.join(format!("mame-{label}"));
    // Répertoires d'une exécution précédente : à refaire. Absence tolérée.
    let _ = std::fs::remove_dir_all(&io);
    let _ = std::fs::remove_dir_all(&mame);
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie1.txt"), &pre.text).map_err(|e| e.to_string())?;
    std::fs::write(io.join("saisie2.txt"), format!("{}RUN\n", pre.tests))
        .map_err(|e| e.to_string())?;
    let res = pre.base - RESULTS_BELOW;
    let lua = RUN_LUA
        .replace(
            "@CLOAD@",
            if load == Load::Cload {
                &pre.k7_name
            } else {
                ""
            },
        )
        .replace("@LEN@", &pre.k7_len.to_string())
        .replace(
            "@END@",
            &if c.refusal.is_some() { 0 } else { pre.end }.to_string(),
        )
        .replace("@RES@", &res.to_string())
        .replace("@LIMIT@", &format!("{LIMIT:.1}"))
        .replace("@MSG@", c.refusal.unwrap_or(""))
        .replace(
            "@OUT@",
            &std::path::absolute(&io)
                .map_err(|e| e.to_string())?
                .display()
                .to_string(),
        );
    let k7 = file_path(dir, ".k7")?;
    let start = std::time::Instant::now();
    let status = launch(&mame, roms, "vg5k", &lua, Some(&k7), machine.args())?;
    let read = |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e}"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut lines = Vec::new();
    // 1. Programme en mémoire = programme tokenisé par l'éditeur.
    let prog = read("prog.bin").map_err(|e| format!("{e} ({status})"))?;
    let txttab: u16 = String::from_utf8_lossy(&read("txttab.txt")?)
        .trim()
        .parse()
        .map_err(|_| "TXTTAB illisible".to_string())?;
    let want_prog = tokenize(&pre.text).map_err(|e| e.to_string())?;
    let same_prog = prog == want_prog;
    let mut ok = same_prog && txttab == TXTTAB;
    lines.push(format!(
        "  {} : programme {} ({} octets en ${txttab:04X}) {} au programme tokenisé par l'éditeur",
        machine.label(),
        if load == Load::Cload {
            format!("chargé par CLOAD\"{}\"", pre.k7_name)
        } else {
            format!("tapé ({} lignes)", pre.text.lines().count())
        },
        prog.len(),
        if same_prog { "identique" } else { "DIFFÉRENT" }
    ));
    let flow = String::from_utf8_lossy(&read("flux.txt").unwrap_or_default()).into_owned();
    if let Some(msg) = c.refusal {
        let shown = flow.contains(msg);
        ok &= shown && fin.starts_with("message");
        lines.push(format!(
            "  {} : {fin} ; message « {msg} » {} à l'écran ({:.0} s)",
            machine.label(),
            if shown { "affiché" } else { "ABSENT" },
            start.elapsed().as_secs_f64()
        ));
        return Ok((ok, lines));
    }
    let want = pre.want.as_ref().ok_or("attendu absent")?;
    if !fin.starts_with("boucle finale atteinte") {
        ok = false;
        let rows: Vec<String> = flow
            .as_bytes()
            .chunks(40)
            .map(|r| {
                String::from_utf8_lossy(r)
                    .trim_matches('.')
                    .trim()
                    .to_owned()
            })
            .filter(|r| !r.is_empty())
            .collect();
        lines.push(format!("  écran du BASIC : {}", rows.join(" | ")));
    }
    // 2. Codes du sous-programme.
    let res = read("res.bin").unwrap_or_default();
    if !want.results.is_empty() {
        let mut codes_ok = true;
        let got: Vec<String> = want
            .results
            .iter()
            .map(|(&k, &code)| {
                let g = res.get(usize::from(k)).copied();
                codes_ok &= g == Some(code);
                format!("{k}:{code}/{}", g.map_or("?".into(), |g| g.to_string()))
            })
            .collect();
        ok &= codes_ok;
        lines.push(format!(
            "  codes R (rang:attendu/obtenu) {} : {}",
            got.join(" "),
            if codes_ok { "conformes" } else { "DIFFÉRENTS" }
        ));
    }
    // 3. Boucle finale : ni écriture dans l'EF9345 ni demande de recopie,
    // interruptions en marche ; variables du BASIC à leur place.
    let quiet =
        fin.contains("boucle : 0 écriture(s) dans l'EF9345, 0 demande(s) de recopie, 47FB=00");
    let irq = fin
        .split("demande(s) de recopie, 47FB=00, ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let variables = match (field(&fin, "VARTAB"), field(&fin, "49DA")) {
        (Some(v), Some(a)) => usize::from(a.wrapping_sub(v)),
        _ => usize::MAX,
    };
    let memsiz = field(&fin, "MEMSIZ");
    ok &= quiet
        && irq >= 100
        && variables <= VARIABLE_SIZE * VARIABLES
        && memsiz == Some(pre.base - 1);
    lines.push(format!(
        "  boucle finale (100 images) : {} ; {irq} interruption(s) ; variables {variables} octets ($49DA − VARTAB, {} prévus) ; MEMSIZ = {} (B − 1 = {:04X})",
        if quiet {
            "aucune écriture dans l'EF9345 ni demande de recopie"
        } else {
            "ÉCRITURES OU RECOPIE"
        },
        VARIABLE_SIZE * VARIABLES,
        memsiz.map_or("?".into(), |m| format!("{m:04X}")),
        pre.base - 1
    ));
    // 4. Écran entier.
    let (bad, first) = compare(&mame.join("snap/vg5k/0000.png"), &want.screen)
        .map_err(|e| format!("{e} ({status}) ; {fin}"))?;
    ok &= bad == 0;
    lines.push(format!(
        "  {fin} ; capture ↔ modèle : {bad} pixel(s) différent(s) ({:.0} s)",
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    Ok((ok, lines))
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en `sw-bichrome` du VG 5000 avec réparation (comme
/// `sprite-cli convert --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "vg5000",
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
    let files = run_export_with(p, "vg5000-basic", &ExportScope::Project, &opts)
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

/// Projet bichrome `memoire=16` dont le programme laisse le moins de place
/// libre : sprite de `w`×`h` cellules de motifs qui se répètent toutes les
/// 40 cellules ; pour chaque largeur, la plus grande hauteur acceptée
/// (recherche dichotomique), puis la largeur qui laisse le moins de place ;
/// retourne aussi cette place.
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
/// 0 de `w`×`h` cellules et 2 frames, sprite 1 présent ; code `k` rangé en
/// `B-40+k`.
fn code_tests(w: u32, h: u32) -> Vec<String> {
    let r = 40 - w;
    let b = 24 - h;
    vec![
        "S=9:F=0:X=0:Y=0:GOSUB @:POKE B-40+0,R:S=0:F=9:GOSUB @:POKE B-40+1,R".into(),
        "S=0:F=1:X=-1:GOSUB @:POKE B-40+2,R:X=0.5:GOSUB @:POKE B-40+3,R:X=0:S=0.5:GOSUB @:POKE B-40+4,R".into(),
        format!("S=0:F=1:X={}:Y=0:GOSUB @:POKE B-40+5,R:X=0:Y={}:GOSUB @:POKE B-40+6,R", r + 1, b + 1),
        format!("S=0:F=1:X={r}:Y={b}:GOSUB @:POKE B-40+7,R:X=256:GOSUB @:POKE B-40+8,R"),
        "S=1:F=0:X=0:Y=0:GOSUB @:POKE B-40+9,R:F=1:GOSUB @:POKE B-40+10,R".into(),
        "S=0:F=0:X=255:Y=0:GOSUB @:POKE B-40+11,R:X=0:Y=255:GOSUB @:POKE B-40+12,R".into(),
    ]
}

/// Cas vérifiés.
fn cases() -> Result<Vec<Case>, String> {
    use Load::{Cload, Typed};
    use Machine::{V10, V10x48, V11, V11x32, V11x48};
    let (limit, spare) = limit_project()?;
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en sw-bichrome (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            runs: vec![(V11, Typed)],
            refusal: None,
        },
        Case {
            tag: "bichrome",
            title: "sw-bichrome : 32×20 (2 frames) et 16×10, codes R (sprite et frame inexistants, arguments refusés, hors de l'écran, coin), memoire=16".into(),
            project: project(
                "sw-bichrome",
                &[
                    (Size::new(32, 20), vec![bichrome(0), bichrome(2)]),
                    (Size::new(16, 10), vec![bichrome(5)]),
                ],
            )?,
            options: vec![],
            tests: code_tests(4, 2),
            runs: vec![(V11, Typed), (V10, Cload)],
            refusal: None,
        },
        Case {
            tag: "quadrichrome",
            title: "sw-quadrichrome : 12×20 (2 frames) et 8×10, codes R, numérotation 100 de 5 en 5, sans exemple (fond noir), memoire=16".into(),
            project: project(
                "sw-quadrichrome",
                &[
                    (Size::new(12, 20), vec![quadrichrome(0), quadrichrome(1)]),
                    (Size::new(8, 10), vec![quadrichrome(6)]),
                ],
            )?,
            options: vec!["ligne=100", "pas=5", "exemple=non"],
            tests: code_tests(3, 2).into_iter().take(4).collect(),
            runs: vec![(V10, Typed), (V11, Cload)],
            refusal: None,
        },
        Case {
            tag: "memoire32",
            title: "sw-bichrome : 320×80 (2 frames, trop grand pour memoire=16), memoire=32 : bloc au-delà de $8000 (adresses négatives)".into(),
            project: project(
                "sw-bichrome",
                &[(Size::new(320, 80), vec![bichrome(1), full_bichrome(60)])],
            )?,
            options: vec!["memoire=32"],
            tests: vec![],
            runs: vec![(V11x32, Cload)],
            refusal: None,
        },
        Case {
            tag: "refus-16k",
            title: "programme memoire=48 sur un VG 5000 de 16 Ko (ROM 1.1 et 1.0) et de 32 Ko : refus par le contrôle de MEMSIZ".into(),
            project: project("sw-bichrome", &[(Size::new(16, 10), vec![bichrome(3)])])?,
            options: vec!["memoire=48"],
            tests: vec![],
            runs: vec![(V11, Typed), (V10, Cload), (V11x32, Cload)],
            refusal: Some("MEMOIRE INSUFFISANTE (48 KO REQUIS)"),
        },
        Case {
            tag: "bichrome-plein",
            title: "sw-bichrome : 320×240, 300 caractères (G'0, G'10, G'11 pleins), memoire=48".into(),
            project: project(
                "sw-bichrome",
                &[(Size::new(320, 240), vec![full_bichrome(299)])],
            )?,
            options: vec!["memoire=48"],
            tests: vec![],
            runs: vec![(V11x48, Cload)],
            refusal: None,
        },
        Case {
            tag: "quadrichrome-plein",
            title: "sw-quadrichrome : 160×240, 400 caractères (Q4 à Q7 pleins), memoire=48".into(),
            project: project(
                "sw-quadrichrome",
                &[(Size::new(160, 240), vec![Box::new(full_quadrichrome)])],
            )?,
            options: vec!["memoire=48"],
            tests: vec![],
            runs: vec![(V10x48, Cload)],
            refusal: None,
        },
        Case {
            tag: "limite",
            title: format!(
                "sw-bichrome, memoire=16 : programme au plus près de la limite ({spare} octet(s) libre(s) annoncé(s))"
            ),
            project: limit,
            options: vec![],
            tests: vec![],
            runs: vec![(V11, Cload)],
            refusal: None,
        },
    ])
}

/// Cible `vg5000-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("vg5000-basic")?;
    let only = std::env::var("VG5000_BASIC_CASE").ok();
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
        name: "vg5000-basic",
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
                run_export_with(&c.project, "vg5000-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            if let Some(w) = &pre.want {
                assert_eq!(w.results.is_empty(), c.tests.is_empty(), "{}", c.tag);
            }
            assert!(
                pre.tests.lines().all(|l| l.len() <= 129),
                "{} : ligne de test trop longue",
                c.tag
            );
        }
    }

    /// Le cas 32 Ko est refusé en 16 Ko ; le cas limite tient de justesse ;
    /// les cas pleins remplissent les jeux.
    #[test]
    fn memory_cases_are_where_they_should_be() {
        let cs = cases().unwrap();
        let k32 = cs.iter().find(|c| c.tag == "memoire32").unwrap();
        assert!(spare_of(&k32.project, &[]).is_err());
        let (_, spare) = limit_project().unwrap();
        assert!(spare < 200, "{spare}");
        for (tag, n) in [("bichrome-plein", 300), ("quadrichrome-plein", 400)] {
            let c = cs.iter().find(|c| c.tag == tag).unwrap();
            let (table, _) = encoded(&c.project).unwrap();
            assert_eq!((table.len() - 2) / 12, n, "{tag}");
            assert!(spare_of(&c.project, &["memoire=32"]).is_err(), "{tag}");
        }
    }

    #[test]
    fn simulation_of_calls() {
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 POKE B+9,8:CALL B\n20 S=0:F=1:X=5:Y=2:GOSUB 100\n38 S=9:GOSUB 100:POKE B-40+0,R:X=-1:GOSUB 100:POKE B-40+1,R\n40 GOTO 40\n100 R=3:IF S<0 OR F<0\n",
            &mut listing,
        )
        .unwrap();
        assert_eq!(end_line(&listing), 40);
        assert_eq!(draw_line(&listing).unwrap(), 100);
        let sim = simulate(&listing, 40, 100).unwrap();
        assert_eq!(
            sim,
            Simulated {
                background: Some(8),
                calls: vec![
                    ([0.0, 1.0, 5.0, 2.0], None),
                    ([9.0, 1.0, 5.0, 2.0], Some(0)),
                    ([9.0, 1.0, -1.0, 2.0], Some(1)),
                ],
            }
        );
        let mut b = BTreeMap::new();
        parse_listing("60 B=-1234:C=0\n", &mut b).unwrap();
        assert_eq!(base_of(&b).unwrap(), 64302);
    }
}
