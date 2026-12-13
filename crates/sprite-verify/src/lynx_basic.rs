//! Vérification Camputers Lynx 48K, 96K et 128K : programmes Lynx BASIC
//! de l'export `lynx-basic` (ADR-085), chargés par `LOAD` (ou **tapés au
//! clavier**) puis lancés par `RUN` dans **MAME** sans fenêtre ; écran
//! entier comparé pixel par pixel au modèle.
//!
//! ROM lues en place comme pour la cible `lynx` ([`crate::lynx`]).
//!
//! Déroulement (script Lua, MAME 0.264) : à 6 s de temps émulé, frappe
//! lente (`natkeyboard`, une touche toutes les 0,08 s, 1,2 s après chaque
//! retour) de `LOAD "NOM"` ou du texte `.bas` exporté ; attente que le
//! programme soit en mémoire (`$61FA` = début attendu, `$61FC` = adresse de
//! l'octet de fin `$80` attendue, stables), copie du programme en mémoire
//! (`prog.bin`, comparée octet pour octet au bloc `B` exporté) ; frappe des
//! lignes de test éventuelles puis de `RUN` ; le programme réserve la
//! mémoire, charge le bloc de code par `MLOAD` (suite de la cassette, le
//! bloc `B` passé quand le programme a été tapé), efface l'écran, appelle
//! `CALL`. Chaque retour de `CALL` écrit `HL` en `$61F4` : une sonde
//! d'écriture relève ces valeurs (0 dessiné, 1 hors de l'écran, 2 sprite ou
//! frame inexistant). Quand la ligne en cours (`$61F6`) est un `GOTO` vers
//! elle-même pendant 20 images (retour au BASIC après tous les `CALL`),
//! capture et sortie.
//!
//! Attendu : programme simulé (affectations `S`, `F`, `X`, `Y` et `GOSUB`
//! du texte, lignes de test comprises), écran rempli de la couleur du
//! papier puis frames appliquées par le modèle de la mémoire vidéo
//! (`native::lynx::Screen`, qui reproduit `lynx_draw` et a été vérifié par
//! la cible `lynx`) ; codes `HL` attendus.
//!
//! **48K réel** : MAME 0.264 donne au pilote `lynx48k` 64 Ko de RAM de
//! l'utilisateur (`HIMEM` 57 336) ; un vrai 48K n'en a que 16 (`HIMEM`
//! 40 952). Le test de la mémoire de la ROM (`$0DCB`) écrit le complément
//! de `$BFF8` et relit `$9FF8` : sur un 48K, `$BFF8` est un écho de `$9FF8`.
//! Une sonde de lecture rend, à cette seule lecture (PC `$0DD0`–`$0DD8`),
//! le complément de l'octet lu : la ROM conclut à 16 Ko et place la pile et
//! `HIMEM` en `$9FF8` (`PRINT HIMEM` : 40952, `MEM` : 13982), comme sur un
//! 48K. Le reste de la RAM émulée n'est plus utilisé par le BASIC.

use crate::lynx::{Driver, launch, project, rgb_of, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, Sprite, Transparency};
use sprite_formats::asm::LynxModel;
use sprite_formats::basic::lynx::Memory;
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::lynx::{LINES, Screen, encode_frame};
use sprite_formats::native::lynx_tap::{Block, read_blocks};
use sprite_formats::png_io::decode_png;
use sprite_hardware::{ColorContext, find_mode};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : programme Lynx BASIC.
D = D or { step = 0, i = 1, wait = 6.0, n = 0, stable = 0, hl = {} }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local kb = manager.machine.natkeyboard
local out = "@OUT@"
local function rd(name) local f = assert(io.open(out .. "/" .. name, "r")); local t = f:read("a"); f:close(); return t end
local text1, text2 = rd("saisie1.txt"), rd("saisie2.txt")
local START, FIN = @START@, @END@
local function w(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
if @REAL48@ then
  R48 = R48 or { n = 0 }
  tap48 = mem:install_read_tap(0x9FF8, 0x9FF8, "ram48", function(offset, data, mask)
    local pc = cpu.state["PC"].value
    if R48.n == 0 and pc >= 0x0DD0 and pc <= 0x0DD8 then
      R48.n = 1
      return (~data) & 0xFF
    end
    return data
  end)
end
taphl = mem:install_write_tap(0x61F4, 0x61F5, "hl", function(offset, data, mask)
  if offset == 0x61F4 then D.lo = data & 0xFF else table.insert(D.hl, { (D.lo or 0) + 256 * (data & 0xFF), cpu.state["PC"].value }) end
end)
local function typer(text, t)
  if t < D.wait or kb.is_posting then return false end
  if D.i > #text then return true end
  local c = text:sub(D.i, D.i); D.i = D.i + 1
  if c == "\n" then kb:post("\r"); D.wait = t + 1.2 else kb:post(c); D.wait = t + 0.08 end
  return false
end
local function goto_self(l)
  if mem:read_u8(l + 6) ~= 0x10 or mem:read_u8(l + 7) ~= 0x7D or mem:read_u8(l + 8) ~= 0x7E then return false end
  for k = 0, 4 do if mem:read_u8(l + k) ~= mem:read_u8(l + 9 + k) then return false end end
  return true
end
local function fin(why, t)
  local f = assert(io.open(out .. "/hl.txt", "w"))
  for _, v in ipairs(D.hl) do f:write(string.format("%d %d\n", v[1], v[2])) end
  f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s t=%.1f run=%.1f ligne=%04X SP=%04X HIMEM=%04X R48=%s\n", why, t, D.run or 0, w(0x61F6), cpu.state["SP"].value, w(0x61EE), tostring(R48 and R48.n)))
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
    if typer(text1, t) then D.step = 1 end
  elseif D.step == 1 then
    if w(0x61FA) == START and w(0x61FC) == FIN and mem:read_u8(FIN) == 0x80 then D.stable = D.stable + 1 else D.stable = 0 end
    if D.stable >= 50 then
      local f = assert(io.open(out .. "/prog.bin", "wb"))
      for a = START, FIN do f:write(string.char(mem:read_u8(a))) end
      f:close()
      D.step = 2; D.i = 1; D.wait = t + 0.5
    end
  elseif D.step == 2 then
    if typer(text2, t) then D.step = 3; D.run = t end
  elseif D.step == 3 then
    if goto_self(w(0x61F6)) then D.n = D.n + 1 else D.n = 0 end
    if D.n >= 20 then D.step = 9; fin("boucle", t) end
  end
end)
"#;

/// Machine lancée : pilote MAME et 48K réel (sonde du test de la RAM).
#[derive(Debug, Clone, Copy)]
struct Target {
    driver: Driver,
    real48: bool,
}

impl Target {
    fn label(self) -> String {
        if self.real48 {
            format!("{} (48K réel : 16 Ko de RAM)", self.driver.label())
        } else {
            self.driver.label()
        }
    }
}

/// Chargement du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// `LOAD "NOM"` depuis la cassette exportée.
    Tape,
    /// Texte `.bas` exporté tapé au clavier (la cassette ne sert qu'au
    /// `MLOAD`, qui passe le bloc `B`).
    Typed,
}

/// Un cas : projet, options d'export, lignes de test, chargement,
/// machines.
struct Case {
    tag: String,
    title: String,
    project: Project,
    options: Vec<(&'static str, String)>,
    /// Lignes de test (texte BASIC, ajoutées après le chargement).
    tests: Vec<String>,
    load: Load,
    targets: Vec<Target>,
}

/// Exécution simulée du texte BASIC : appels du sous-programme d'affichage
/// (`S`, `F`, `X`, `Y` au moment de chaque `GOSUB`).
fn simulate(listing: &BTreeMap<u32, String>) -> Result<Vec<(u32, u32, u32, u32)>, String> {
    let mut vars: BTreeMap<char, u32> = BTreeMap::new();
    let mut calls = Vec::new();
    let mut at = *listing.keys().next().ok_or("programme vide")?;
    for _ in 0..100_000 {
        let stmt = listing
            .get(&at)
            .ok_or_else(|| format!("ligne {at} absente"))?;
        let next = listing.range(at + 1..).next().map(|(n, _)| *n);
        if let Some(n) = stmt.strip_prefix("GOTO ") {
            let n: u32 = n.parse().map_err(|_| format!("GOTO {n}"))?;
            if n == at {
                return Ok(calls);
            }
            at = n;
            continue;
        }
        if stmt == "END" {
            return Ok(calls);
        }
        if stmt.starts_with("GOSUB ") {
            let v = |c| vars.get(&c).copied().unwrap_or(0);
            calls.push((v('S'), v('F'), v('X'), v('Y')));
        } else if let Some((var, val)) = stmt.split_once('=')
            && var.len() == 1
            && let Ok(n) = val.parse::<u32>()
        {
            vars.insert(var.chars().next().unwrap_or('?'), n);
        }
        at = next.ok_or("fin du programme sans END ni boucle")?;
    }
    Err("programme sans fin".into())
}

/// Texte BASIC → lignes numérotées (une ligne retapée remplace l'ancienne).
fn parse_listing(text: &str, listing: &mut BTreeMap<u32, String>) -> Result<(), String> {
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (n, rest) = line
            .split_once(' ')
            .ok_or_else(|| format!("ligne sans numéro : {line}"))?;
        let n: u32 = n.parse().map_err(|_| format!("numéro : {line}"))?;
        listing.insert(n, rest.to_owned());
    }
    Ok(())
}

/// Écran attendu (couleur 0–7 de chaque pixel) et codes `HL` des appels.
fn expected(
    p: &Project,
    paper: u8,
    calls: &[(u32, u32, u32, u32)],
) -> Result<(Vec<u8>, Vec<u32>), String> {
    let model = LynxModel::of_mode(&p.mode).ok_or("mode du Lynx inconnu")?;
    let (_, mode) = find_mode("lynx", &p.mode).ok_or("profil lynx absent")?;
    let mut frames: Vec<Vec<Vec<u8>>> = Vec::new();
    for sprite in &p.sheets[0].sprites {
        let cc = ColorContext::for_sprite(mode, p, sprite);
        frames.push(
            sprite
                .animations
                .iter()
                .flat_map(|a| a.frames.iter())
                .map(|f| encode_frame(&cc, f).map_err(|e| e.to_string()))
                .collect::<Result<_, _>>()?,
        );
    }
    let plane = |k: u8| if paper >> k & 1 == 1 { 0xFF } else { 0 };
    let mut screen = Screen::filled(model.bytes_per_line(), &[[plane(0), plane(1), plane(2)]]);
    let mut codes = Vec::new();
    for &(s, f, x, y) in calls {
        let Some(bytes) = frames.get(s as usize).and_then(|v| v.get(f as usize)) else {
            codes.push(2);
            continue;
        };
        let drawn = screen.draw(bytes, x, y).map_err(|e| e.to_string())?;
        codes.push(if drawn { 0 } else { 1 });
    }
    let width = model.width();
    let pixels = (0..LINES * width)
        .map(|i| screen.value(i % width, i / width))
        .collect();
    Ok((pixels, codes))
}

/// Compare la capture `img` (PNG) à l'écran attendu.
fn compare(cap: &Path, width: u32, want: &[u8]) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(cap).map_err(|e| format!("capture absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (width, LINES) {
        return Err(format!(
            "capture de {}×{} au lieu de {width}×{LINES}",
            img.size.width, img.size.height
        ));
    }
    let mut bad = 0;
    let mut first = None;
    for y in 0..LINES {
        for x in 0..width {
            let v = want[(y * width + x) as usize];
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(v) {
                bad += 1;
                first.get_or_insert(format!(
                    "({x}, {y}) : couleur {v} attendue, {got:?} capturé"
                ));
            }
        }
    }
    Ok((bad, first))
}

/// Exporte, lance MAME sur chaque machine du cas et compare ; retourne
/// (succès, lignes du rapport).
fn run_case(dir: &Path, roms: &Path, case: &Case) -> Result<(bool, Vec<String>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let opts = ExportOptions(
        case.options
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    );
    let files = run_export_with(&case.project, "lynx-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let file = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext) && !f.name.ends_with(".manifest.txt"))
            .ok_or_else(|| format!("fichier {ext} absent"))
    };
    let bas = String::from_utf8_lossy(&file(".bas")?.bytes).into_owned();
    let tap = file(".tap")?;
    let blocks = read_blocks(&tap.bytes).map_err(|e| e.to_string())?;
    let (name, tokens, block_len) = match &blocks[..] {
        [Block::Basic(b), Block::Code(c)] => (b.name.clone(), b.program.clone(), c.data.len()),
        _ => return Err("cassette : bloc B puis bloc M attendus".into()),
    };
    let model = LynxModel::of_mode(&case.project.mode).ok_or("mode inconnu")?;
    let memory = Memory::from_option(
        model,
        case.options
            .iter()
            .find(|(k, _)| *k == "memoire")
            .map(|(_, v)| v.as_str()),
    )
    .map_err(|e| e.to_string())?;
    let start = memory.program_start();
    let end = usize::from(start) + tokens.len() - 1;
    let paper: u8 = case
        .options
        .iter()
        .find(|(k, _)| *k == "papier")
        .map_or(Ok(0), |(_, v)| v.parse())
        .map_err(|_| "option papier")?;
    let mut listing = BTreeMap::new();
    parse_listing(&bas, &mut listing)?;
    let tests: String = case.tests.iter().map(|l| format!("{l}\n")).collect();
    parse_listing(&tests, &mut listing)?;
    let calls = simulate(&listing)?;
    let (screen, codes) = expected(&case.project, paper, &calls)?;
    let mut lines = vec![format!(
        "  {} : {} lignes, {} octets en mémoire ({start}–{end}), bloc de code de {block_len} octets ; {} appel(s), HL attendus {codes:?}",
        tap.name,
        bas.lines().count(),
        tokens.len(),
        calls.len()
    )];
    let text1 = match case.load {
        Load::Tape => format!("LOAD \"{name}\"\n"),
        Load::Typed => bas.clone(),
    };
    let text2 = format!("{tests}RUN\n");
    let mut ok = true;
    for target in &case.targets {
        let run = dir.join(format!(
            "mame-{}{}",
            target.driver.name,
            if target.real48 { "-48reel" } else { "" }
        ));
        let _ = std::fs::remove_dir_all(&run); // capture précédente : à refaire
        std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
        let run = std::path::absolute(&run).map_err(|e| e.to_string())?;
        std::fs::write(run.join("saisie1.txt"), &text1).map_err(|e| e.to_string())?;
        std::fs::write(run.join("saisie2.txt"), &text2).map_err(|e| e.to_string())?;
        let lua = RUN_LUA
            .replace("@OUT@", &run.display().to_string())
            .replace("@START@", &start.to_string())
            .replace("@END@", &end.to_string())
            .replace("@REAL48@", if target.real48 { "true" } else { "false" })
            .replace("@LIMIT@", "1500");
        let clock = std::time::Instant::now();
        let status = launch(&run, roms, target.driver, &lua, Some(&dir.join(&tap.name)))?;
        let fin = std::fs::read_to_string(run.join("fin.txt"))
            .unwrap_or_else(|_| format!("fin absente ({status})"));
        let prog = std::fs::read(run.join("prog.bin")).unwrap_or_default();
        // Écritures de `$61F4` : valeur et PC ; seules celles du retour de
        // `CALL` (`LD ($61F4),HL` en `$2070`) comptent.
        let writes: Vec<(u32, u32)> = std::fs::read_to_string(run.join("hl.txt"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let (v, pc) = l.trim().split_once(' ')?;
                Some((v.parse().ok()?, pc.parse().ok()?))
            })
            .collect();
        let hl: Vec<u32> = writes
            .iter()
            .filter(|(_, pc)| (0x2070..=0x2074).contains(pc))
            .map(|(v, _)| *v)
            .collect();
        let others: Vec<String> = writes
            .iter()
            .filter(|(_, pc)| !(0x2070..=0x2074).contains(pc))
            .map(|(v, pc)| format!("{v} (PC {pc:04X})"))
            .collect();
        let cap = run.join(format!("snap/{}/0000.png", target.driver.name));
        let (bad, first) = compare(&cap, model.width(), &screen)?;
        let same_prog = prog == tokens;
        let good = bad == 0 && same_prog && hl == codes && fin.starts_with("boucle");
        ok &= good;
        lines.push(format!(
            "  MAME {} : programme en mémoire {} ; HL {hl:?}{} ; écran {}×{LINES} : {bad} pixel(s) différent(s) ; {} ({:.0} s) {}",
            target.label(),
            if same_prog {
                "identique au bloc B".to_owned()
            } else {
                format!("DIFFÉRENT ({} octets relus)", prog.len())
            },
            if others.is_empty() {
                String::new()
            } else {
                format!(" (autres écritures de $61F4 : {})", others.join(", "))
            },
            model.width(),
            fin.trim(),
            clock.elapsed().as_secs_f64(),
            if good { "OK" } else { "ÉCHEC" }
        ));
        if let Some(f) = first {
            lines.push(format!("  premier écart : {f}"));
        }
    }
    Ok((ok, lines))
}

/// Sprite 16×16 aux 8 couleurs avec trous ; variante `k` décalée.
fn holes(k: i32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| crate::lynx::case1((x + k) % 16, y)
}

/// Projet de plusieurs sprites (`sizes`, frames par sprite, peinture de la
/// frame `f` du sprite `s`).
fn multi(
    mode_id: &str,
    sprites: &[(Size, usize)],
    paint: impl Fn(usize, usize, i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (s0, _) = sprites.first().ok_or("aucun sprite")?;
    let mut p = project(mode_id, *s0, |_, _| None)?;
    p.sheets[0].sprites.clear();
    for (s, &(size, n)) in sprites.iter().enumerate() {
        let mut sp = Sprite::new(format!("s{s}"), size, 0).map_err(|e| e.to_string())?;
        sp.id = p.next_sprite_id();
        let blank = sp.animations[0].frames[0].clone();
        sp.animations[0].frames = vec![blank; n];
        for (f, fr) in sp.animations[0].frames.iter_mut().enumerate() {
            for pt in size.rect().points() {
                let ink = paint(s, f, pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
                fr.paint(pt, ink, Transparency::Mask);
            }
        }
        p.sheets[0].sprites.push(sp);
    }
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!("projet non conforme : {:?}", report.diagnostics));
    }
    Ok(p)
}

/// Projet du cas 1 : sprite 0 de 16×16 (3 frames), sprite 1 de 13×9 (2
/// frames), 8 couleurs et trous.
fn example_project(mode_id: &str) -> Result<Project, String> {
    multi(
        mode_id,
        &[(Size::new(16, 16), 3), (Size::new(13, 9), 2)],
        |s, f, x, y| match s {
            0 => holes(5 * f as i32)(x, y),
            _ => crate::lynx::case2((x + 3 * f as i32) % 13, y),
        },
    )
}

/// Projet du cas « fond » : sprite 0 opaque de 64×40 (bandes des 8
/// couleurs), sprite 1 de 16×16 à trous (2 frames).
fn background_project(mode_id: &str) -> Result<Project, String> {
    multi(
        mode_id,
        &[(Size::new(64, 40), 1), (Size::new(16, 16), 2)],
        |s, f, x, y| match s {
            0 => Some(((x / 3 + y / 5) % 8) as u32),
            _ => holes(7 * f as i32)(x, y),
        },
    )
}

/// Lignes de test du cas « fond » pour un écran de `width` pixels : fond
/// en (5, 20), frames à trous par-dessus aux décalages 1, 2, 4, 6, puis
/// deux positions refusées, un sprite et une frame inexistants.
fn background_tests(width: u32, end_line: u32, show: u32) -> Vec<String> {
    let calls: [(u32, u32, u32, u32); 9] = [
        (0, 0, 5, 20),
        (1, 0, 9, 22),
        (1, 1, 26, 30),
        (1, 0, 44, 40),
        (1, 1, 54, 25),
        (1, 0, width - 15, 100),
        (1, 1, 100, 237),
        (2, 0, 30, 100),
        (1, 2, 30, 100),
    ];
    let mut out = vec![format!("{end_line} GOTO 5000")];
    let mut n = 5000;
    for (s, f, x, y) in calls {
        for stmt in [
            format!("S={s}"),
            format!("F={f}"),
            format!("X={x}"),
            format!("Y={y}"),
            format!("GOSUB {show}"),
        ] {
            out.push(format!("{n} {stmt}"));
            n += 10;
        }
    }
    out.push(format!("{n} GOTO {n}"));
    out
}

/// Projet « limite » : sprite 0 de 96×`h` (3 frames) et sprite 1 de
/// 8×`k`, avec `h` puis `k` les plus grands acceptés par l'export (peu
/// d'octets libres).
fn limit_project(mode_id: &str, memoire: &str) -> Result<(Project, usize), String> {
    let build = |h: u32, k: u32| {
        multi(
            mode_id,
            &[(Size::new(96, h), 3), (Size::new(8, k), 1)],
            |s, f, x, y| match s {
                0 => {
                    if (x + y + f as i32) % 9 == 0 {
                        None
                    } else {
                        Some(((x / 8 + y / 4 + f as i32) % 8) as u32)
                    }
                }
                _ => Some(((x + y) % 8) as u32),
            },
        )
    };
    let fits = |p: &Project| {
        let opts = ExportOptions(
            [("memoire".to_owned(), memoire.to_owned())]
                .into_iter()
                .collect(),
        );
        run_export_with(p, "lynx-basic", &ExportScope::Project, &opts).ok()
    };
    let mut h = 1;
    while h < 248 && build(h + 1, 1).ok().as_ref().and_then(fits).is_some() {
        h += 1;
    }
    let mut k = 1;
    while k < 252 && build(h, k + 1).ok().as_ref().and_then(fits).is_some() {
        k += 1;
    }
    let p = build(h, k)?;
    let files = fits(&p).ok_or("projet limite refusé")?;
    // Octets libres : lus dans le manifeste (« N octet(s) libre(s) »).
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".manifest.txt"))
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .unwrap_or_default();
    let spare = manifest
        .split(" octet(s) libre(s)")
        .next()
        .and_then(|s| s.rsplit(' ').next())
        .and_then(|s| s.parse().ok())
        .ok_or("octets libres absents du manifeste")?;
    // Un octet de plus ne passe plus.
    if build(h, k + 1).ok().as_ref().and_then(fits).is_some() && k < 252 {
        return Err("projet limite mal calculé".into());
    }
    Ok((p, spare))
}

/// Ligne `END` et ligne du sous-programme d'un export sans exemple.
fn end_and_show(p: &Project, options: &[(&'static str, String)]) -> Result<(u32, u32), String> {
    let opts = ExportOptions(
        options
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    );
    let files = run_export_with(p, "lynx-basic", &ExportScope::Project, &opts)
        .map_err(|e| e.to_string())?;
    let bas = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .ok_or("pas de .bas")?;
    let text = String::from_utf8_lossy(&bas.bytes);
    let mut end = None;
    let mut show = None;
    for l in text.lines() {
        let (n, rest) = l.split_once(' ').ok_or("ligne sans numéro")?;
        let n: u32 = n.parse().map_err(|_| "numéro")?;
        if rest == "END" {
            end = Some(n);
        }
        if show.is_none() && rest.starts_with("POKE ") && rest.ends_with(",S") {
            show = Some(n);
        }
    }
    Ok((
        end.ok_or("END absent")?,
        show.ok_or("sous-programme absent")?,
    ))
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti pour le Lynx 48K avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "lynx",
        "sw-48k",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Cas vérifiés.
fn cases() -> Result<(Vec<Case>, Vec<String>), String> {
    let t = |name, real48| Target {
        driver: Driver::new(name, None),
        real48,
    };
    let r48 = t("lynx48k", true);
    let m48 = t("lynx48k", false);
    let m96 = t("lynx96k", false);
    let m128 = t("lynx128k", false);
    let mut notes = Vec::new();
    let mut out = Vec::new();
    for (mode, targets, width) in [
        ("sw-48k", vec![r48, m48, m96], 256u32),
        ("sw-128k", vec![m128], 512),
    ] {
        out.push(Case {
            tag: format!("{mode}-exemple"),
            title: format!(
                "{mode}, cas 1 : exemple exporté (2 sprites, 5 frames, décalages 0, 3, 5, 7), papier 1, LOAD puis RUN"
            ),
            project: example_project(mode)?,
            options: vec![("papier", "1".into())],
            tests: Vec::new(),
            load: Load::Tape,
            targets: targets.clone(),
        });
        let bg = background_project(mode)?;
        let opts = vec![("papier", "2".into()), ("exemple", "non".into())];
        let (end, show) = end_and_show(&bg, &opts)?;
        out.push(Case {
            tag: format!("{mode}-fond"),
            title: format!(
                "{mode}, cas 2 : masque sur un fond aux 8 couleurs (décalages 1, 2, 4, 6), 2 positions refusées, sprite et frame inexistants"
            ),
            project: bg.clone(),
            options: opts,
            tests: background_tests(width, end, show),
            load: Load::Tape,
            targets: vec![targets[0]],
        });
        out.push(Case {
            tag: format!("{mode}-tape"),
            title: format!(
                "{mode}, cas 3 : programme du cas 1 tapé au clavier, MLOAD passe le bloc B"
            ),
            project: example_project(mode)?,
            options: vec![("papier", "1".into())],
            tests: Vec::new(),
            load: Load::Typed,
            targets: vec![targets[0]],
        });
    }
    out.push(Case {
        tag: "manuel".into(),
        title: "manuel utilisateur : examples/spectrum-perso.rsprite converti pour le Lynx (réparé), papier=1, cassette exportée telle quelle, LOAD puis RUN".into(),
        project: manual_project()?,
        options: vec![("papier", "1".into())],
        tests: Vec::new(),
        load: Load::Tape,
        targets: vec![r48, m96],
    });
    for (mode, memoire, target) in [
        ("sw-48k", "48", r48),
        ("sw-48k", "96", m96),
        ("sw-128k", "128", m128),
    ] {
        let (p, spare) = limit_project(mode, memoire)?;
        let s = &p.sheets[0].sprites;
        notes.push(format!(
            "projet limite {mode}, memoire={memoire} : 96×{} × 3 frames et 8×{}, {spare} octet(s) libre(s)",
            s[0].size.height, s[1].size.height
        ));
        out.push(Case {
            tag: format!("{mode}-limite-{memoire}"),
            title: format!(
                "{mode}, cas 4 : proche de la limite de mémoire (memoire={memoire}, {spare} octet(s) libre(s))"
            ),
            project: p,
            options: vec![("papier", "5".into()), ("memoire", memoire.into())],
            tests: Vec::new(),
            load: Load::Tape,
            targets: vec![target],
        });
    }
    Ok((out, notes))
}

/// Cible `lynx-basic`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("lynx-basic")?;
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; LOAD ou saisie, puis RUN",
        roms.display()
    )];
    let only = std::env::var("LYNX_BASIC_CASE").ok();
    let (all, notes) = cases()?;
    details.extend(notes);
    let mut ok = true;
    for case in all
        .iter()
        .filter(|c| only.as_deref().is_none_or(|o| c.tag.contains(o)))
    {
        details.push(format!("— {} —", case.title));
        let (good, lines) = run_case(&dir.join(&case.tag), &roms, case)?;
        ok &= good;
        details.extend(lines);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "lynx-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_simulation_and_expected_codes() {
        let p = background_project("sw-48k").unwrap();
        let opts = vec![("papier", "2".to_owned()), ("exemple", "non".to_owned())];
        let (end, show) = end_and_show(&p, &opts).unwrap();
        let mut listing = BTreeMap::new();
        parse_listing(
            "10 REM X\n20 CLS\n30 END\n40 POKE 1,S\n50 RETURN\n",
            &mut listing,
        )
        .unwrap();
        assert!(simulate(&listing).unwrap().is_empty());
        let tests = background_tests(256, end, show);
        let mut listing = BTreeMap::new();
        parse_listing(&format!("{end} END\n{show} POKE 1,S\n"), &mut listing).unwrap();
        parse_listing(&tests.join("\n"), &mut listing).unwrap();
        let calls = simulate(&listing).unwrap();
        assert_eq!(calls.len(), 9);
        let (screen, codes) = expected(&p, 2, &calls).unwrap();
        assert_eq!(codes, [0, 0, 0, 0, 0, 1, 1, 2, 2]);
        assert_eq!(screen.len(), (256 * LINES) as usize);
        // Le fond est dessiné en entier sous les frames à trous.
        assert_eq!(screen[(20 * 256 + 5) as usize], 0);
        assert!(screen.contains(&2));
    }

    #[test]
    fn example_project_exports_and_its_calls_follow_the_example() {
        for (mode, width) in [("sw-48k", 256), ("sw-128k", 512)] {
            let p = example_project(mode).unwrap();
            let opts = ExportOptions(
                [("papier".to_owned(), "1".to_owned())]
                    .into_iter()
                    .collect(),
            );
            let files = run_export_with(&p, "lynx-basic", &ExportScope::Project, &opts).unwrap();
            let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
            let mut listing = BTreeMap::new();
            parse_listing(&String::from_utf8_lossy(&bas.bytes), &mut listing).unwrap();
            let calls = simulate(&listing).unwrap();
            let places =
                sprite_formats::basic::lynx::example_placements(width, &[(16, 16, 3), (13, 9, 2)]);
            assert_eq!(calls.len(), places.len());
            assert_eq!(calls.len(), 5);
            for (c, pl) in calls.iter().zip(&places) {
                assert_eq!(
                    *c,
                    (
                        u32::from(pl.sprite),
                        u32::from(pl.frame),
                        u32::from(pl.x),
                        u32::from(pl.y)
                    )
                );
            }
            let (_, codes) = expected(&p, 1, &calls).unwrap();
            assert!(codes.iter().all(|&c| c == 0));
        }
    }
}
