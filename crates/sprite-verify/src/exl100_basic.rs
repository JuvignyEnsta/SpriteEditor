//! Vérification Exelvision EXL 100 : programmes ExelBASIC de l'export
//! `exl100-basic` (ADR-097) **tapés au clavier** sous la cartouche
//! ExelBASIC dans **MAME** 0.264 sans fenêtre (pilote `exl100`), puis
//! lancés par `RUN` ; ROM et cartouche de l'utilisateur lues en place (voir
//! [`crate::exl100::rom_dir`]).
//!
//! Déroulement (script Lua [`RUN_LUA`]) : à 4 s de temps émulé, chaque
//! ligne du `.bas` est frappée touche par touche sur la matrice du clavier
//! (`exelv.cpp` ; `SHIFT` frappé seul avant la touche pour les caractères
//! `( ) , = : " ; -`), puis Entrée ; le script attend que la longueur du programme
//! (`>0F02`, poids fort d'abord, en VRAM) change, c'est-à-dire que la ligne
//! soit rangée. Le programme tokenisé relu en VRAM (`>0F00`) est comparé
//! octet à octet à [`sprite_formats::basic::exl100::tokenize`]. Puis frappe
//! des lignes de test (appels du sous-programme suivis de `CALL
//! POKE(PRES,R)`), relecture du programme complet (comparé à
//! [`sprite_formats::basic::exl100::tokenize_typed`]) et `RUN`. Une
//! écoute des écritures du processeur à l'adresse `PRES` relève la suite
//! des codes (octet `PRES` du bloc déposé, code de `DRAW` pour chaque
//! affichage, puis `R` rangé par chaque ligne de test). Quand le dernier
//! octet du bloc est écrit, le bloc est relu et désassemblé par le débogueur de MAME
//! (`dasm`). Quand tous les codes attendus sont arrivés, 100 images
//! d'observation (aucune écriture de plus admise), puis relecture de la
//! VRAM et de la RAM, texte de la page du BASIC (`>77FE`, aucun `Err`
//! admis) et capture.
//!
//! Contrôles : programme en VRAM ; désassemblage de MAME identique au
//! listage du mini-assembleur ; codes ; page mixte relue en VRAM identique
//! octet à octet au modèle (rangées d'espaces, octets de fin et bits `C/G`,
//! bande calculée par `native::exl100::Screen`) ; VRAM hors de la page :
//! seules la zone des variables (après le programme) et la page de texte du
//! BASIC ont changé depuis la frappe, et rien n'a été écrit au-delà de la
//! fin des variables calculée par l'éditeur ; RAM `>C500` : `DRAW` et
//! `EXLDRW` intacts, tampon = dernière frame déposée ; capture de 336 × 252
//! comparée pixel par pixel au modèle (rangées de texte d'espaces = couleur
//! de marge, comme le rend `tms3556.cpp`, défaut de recopie des lignes de
//! MAME compris, voir [`crate::exl100`]).
//!
//! `EXL100_BASIC_CASE` = étiquette : un seul cas (`refus` : les refus de
//! l'export seulement, sans émulateur).

use crate::dragon::launch;
use crate::exl100::{compare, compare_dasm, project, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{Project, Size};
use sprite_formats::basic::exl100::{
    Dialect, Params, SpriteFrames, background, program, tokenize, tokenize_typed,
};
use sprite_formats::export::{EXL100_BORDER, ExportOptions, ExportScope, run_export_with};
use sprite_formats::native::exl100::{Screen, encode_frame};
use sprite_hardware::profiles::exl100::{GROUPS, LINE_BYTES};
use sprite_hardware::{ColorContext, find_mode};
use std::path::Path;
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@OUT@` : répertoire d'échange
/// (`touches1.txt` : programme, `touches2.txt` : lignes de test et `RUN`,
/// une ligne BASIC par ligne de touches) ; `@PRES@` : adresse du code
/// rendu ; `@LAST@` : dernier octet du bloc ;
/// `@WRITES@` : nombre d'écritures attendues à `PRES` ; `@CODE@`,
/// `@INIT@`, `@PX@` : bornes du désassemblage ; `@LIMIT@` : temps émulé
/// maximal.
const RUN_LUA: &str = r##"-- sprite-verify : EXL 100, programme ExelBASIC tapé.
S = S or { step = 0, line = 1, k = 1, phase = 0, writes = {}, fond = false, dasm = false }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local vram = manager.machine.devices[":tms3556"].spaces["videoram"]
local out = "@OUT@"
local KEYS = {
  Z={0,0x01}, E={0,0x20}, SP={0,0x40}, ["_"]={0,0x80},
  X={1,0x04}, ["/"]={1,0x08}, R={1,0x20}, ["?"]={1,0x40},
  V={2,0x04}, ["+"]={2,0x08}, ["1"]={2,0x10}, ["6"]={2,0x20}, ["8"]={2,0x40}, ["0"]={2,0x80},
  A={3,0x01}, C={3,0x04}, ["."]={3,0x08}, ["2"]={3,0x10}, ["3"]={3,0x20}, ["9"]={3,0x40}, ["#"]={3,0x80},
  SHIFT={4,0x01}, O={4,0x02}, H={4,0x04}, ["<"]={4,0x08}, T={4,0x10}, M={4,0x20}, N={4,0x40}, G={4,0x80},
  S={5,0x01}, U={5,0x02}, K={5,0x04}, [">"]={5,0x08}, Y={5,0x10}, B={5,0x40}, D={5,0x80},
  W={6,0x01}, P={6,0x02}, J={6,0x04}, ["4"]={6,0x10}, ["7"]={6,0x20}, ["*"]={6,0x40}, F={6,0x80},
  Q={7,0x01}, I={7,0x02}, L={7,0x04}, ENTER={7,0x08}, ["5"]={7,0x10}, ["%"]={7,0x20},
}
local function lines(name)
  local t = {}
  for l in io.lines(out .. "/" .. name) do
    local ks = {}
    for w in l:gmatch("%S+") do ks[#ks + 1] = w end
    t[#t + 1] = ks
  end
  return t
end
local L1, L2 = lines("touches1.txt"), lines("touches2.txt")
local function field(k)
  local d = KEYS[k]
  return manager.machine.ioport.ports[":X" .. d[1]]:field(d[2])
end
local function plen() return (vram:read_u8(0x0F02) << 8) | vram:read_u8(0x0F03) end
-- Texte de la page du BASIC (>77FE : 25 rangées de 82 octets, caractère
-- dans l'octet impair).
local function flow()
  local c = {}
  for row = 0, 24 do
    for x = 0, 39 do
      local b = vram:read_u8(0x77FE + 82 * row + 2 * x + 1) & 0x7F
      c[#c + 1] = (b >= 32 and b < 127) and string.char(b) or "."
    end
  end
  return table.concat(c)
end
local function dump(name, space, a, n)
  local f = assert(io.open(out .. "/" .. name, "wb"))
  for k = 0, n - 1 do f:write(string.char(space:read_u8(a + k))) end
  f:close()
end
if not S.tap then
  S.tap = mem:install_write_tap(@PRES@, @PRES@, "pres", function(o, d, m)
    if S.run then S.writes[#S.writes + 1] = string.format("%02X", d) end
  end)
  S.tap2 = mem:install_write_tap(@LAST@, @LAST@, "fond", function(o, d, m)
    if S.run then S.fond = true end
  end)
end
-- Frappe : `ks` = touches d'une ligne (dernière : ENTER) ; vrai quand la
-- ligne est frappée et rangée (longueur du programme changée, ou 3 s).
local function typer(text, t)
  local ks = text[S.line]
  if S.phase == 0 then
    if S.k > #ks then S.phase = 3; S.len = S.len0; S.t = t; return false end
    if S.k == 1 then S.len0 = plen() end
    field(ks[S.k]):set_value(1); S.phase = 1; S.t = t
  elseif S.phase == 1 and t >= S.t + @HOLD@ then
    field(ks[S.k]):clear_value(); S.phase = 2; S.t = t
  elseif S.phase == 2 and t >= S.t + @GAP@ then
    S.phase = 0; S.k = S.k + 1
  elseif S.phase == 3 then
    if plen() ~= S.len0 or S.run then S.phase = 4; S.t = t
    elseif t >= S.t + 3 then
      S.timeouts = (S.timeouts or 0) + 1; S.phase = 4; S.t = t
    end
  elseif S.phase == 4 and t >= S.t + 0.3 then
    S.phase = 0; S.k = 1; S.line = S.line + 1
    return S.line > #text
  end
  return false
end
local function fin(why, t)
  dump("vram.bin", vram, 0, 0x8000)
  dump("ram.bin", mem, 0xC500, 0x300)
  local f = assert(io.open(out .. "/texte.txt", "w")); f:write(flow()); f:close()
  f = assert(io.open(out .. "/codes.txt", "w")); f:write(table.concat(S.writes, " ")); f:close()
  f = assert(io.open(out .. "/fin.txt", "w"))
  f:write(string.format("%s à t=%.0f s (RUN à %.0f s), %d ligne(s) sans réponse, PC=%04X, SP=%02X\n",
    why, t, S.run or 0, S.timeouts or 0, cpu.state["PC"].value, cpu.state["SP"].value))
  f:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
local function body()
  local t = manager.machine.time:as_double()
  if S.step == 9 then return end
  if t > @LIMIT@ then S.step = 9; fin("limite", t); return end
  -- Bloc entièrement déposé (dernier octet écrit) : relu et désassemblé
  -- avant que la première frame ne recouvre INIT.
  if S.fond and not S.dasm then
    S.dasm = true
    dump("bloc.bin", mem, 0xC500, @CODE@)
    manager.machine.debugger:command("dasm " .. out .. "/dasm1.txt,C500,@PX@")
    manager.machine.debugger:command("dasm " .. out .. "/dasm2.txt,@INIT@,@INITLEN@")
  end
  if S.step == 0 then
    if t >= 4 then S.step = 1 end
  elseif S.step == 1 then
    if typer(L1, t) then
      dump("prog1.bin", vram, 0x0F00, plen() + 4)
      dump("vram0.bin", vram, 0, 0x8000)
      S.step = 2; S.line = 1
    end
  elseif S.step == 2 then
    -- Dernière ligne de touches2 : RUN (rien n'est rangé).
    if S.line == #L2 and S.phase == 0 and S.k == 1 then
      dump("prog2.bin", vram, 0x0F00, plen() + 4)
      dump("vram1.bin", vram, 0, 0x8000)
      S.run = t
    end
    if typer(L2, t) then S.step = 3; S.n = 0 end
  elseif S.step == 3 then
    S.n = S.n + 1
    if S.n % 25 == 0 and flow():find("Err", 1, true) then S.step = 9; fin("message d'erreur", t); return end
    if #S.writes >= @WRITES@ then S.step = 4; S.n = 0 end
  elseif S.step == 4 then
    S.n = S.n + 1
    if S.n >= 100 then S.step = 9; fin("codes reçus, 100 images observées", t) end
  end
end
SUB = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"##;

/// Temps émulé maximal d'une exécution (s).
const LIMIT: f64 = 4000.0;

/// Durée d'appui d'une touche et pause après (s, temps émulé).
const HOLD: f64 = 0.1;
/// Voir [`HOLD`].
const GAP: f64 = 0.15;

/// Touches d'une ligne frappée (dernière : `ENTER`) : lettres, chiffres et
/// `_ / ? + . # % * < >` directs ; `SHIFT` frappé seul avant la touche
/// pour les caractères du haut des touches (relevés dans MAME 0.264).
///
/// # Erreurs
/// Caractère sans touche connue.
pub(crate) fn keys(line: &str) -> Result<Vec<&'static str>, String> {
    const DIRECT: &[&str] = &[
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
        "_", "/", "?", "+", ".", "#", "%", "*", "<", ">",
    ];
    const SHIFTED: &[(char, &str)] = &[
        ('=', "+"),
        (':', "/"),
        (',', "?"),
        ('(', "5"),
        (')', "#"),
        ('"', "3"),
        ('-', "_"),
        (';', "."),
        ('$', "6"),
        ('@', "%"),
    ];
    let mut out = Vec::new();
    for c in line.chars() {
        if c == ' ' {
            out.push("SP");
        } else if let Some(k) = DIRECT.iter().find(|k| k.starts_with(c) && k.len() == 1) {
            out.push(*k);
        } else if let Some((_, k)) = SHIFTED.iter().find(|(s, _)| *s == c) {
            out.extend(["SHIFT", *k]);
        } else {
            return Err(format!("caractère « {c} » sans touche connue : {line}"));
        }
    }
    out.push("ENTER");
    Ok(out)
}

/// Fichier de touches : une ligne de touches par ligne BASIC.
fn key_file(text: &str) -> Result<String, String> {
    let mut out = String::new();
    for l in text.lines().filter(|l| !l.is_empty()) {
        out.push_str(&keys(l)?.join(" "));
        out.push('\n');
    }
    Ok(out)
}

/// Appel de test : `S`, `F`, `X`, `Y` tels que frappés.
#[derive(Debug, Clone, Copy)]
struct Call(&'static str, &'static str, &'static str, &'static str);

/// Valeur d'une expression de test (`n`, `-n`, `a/b`).
fn value(e: &str) -> Result<f64, String> {
    let bad = || format!("expression de test « {e} »");
    if let Some((a, b)) = e.split_once('/') {
        return Ok(value(a)? / value(b)?);
    }
    e.parse::<f64>().map_err(|_| bad())
}

/// Un cas.
pub(crate) struct Case {
    pub(crate) tag: &'static str,
    pub(crate) title: String,
    pub(crate) project: Project,
    pub(crate) options: Vec<&'static str>,
    tests: Vec<Call>,
    /// Boucle finale remplacée par `END` (ligne retapée) : mesure de ce que
    /// la ROM fait de l'écran au retour au BASIC ; la capture n'est alors
    /// pas un critère, mais la page de texte du BASIC ne doit rien montrer
    /// après `RUN` (registres du BASIC rendus intacts).
    pub(crate) end_basic: bool,
}

/// Sprite 16×16 : cadre blanc, bandes des 8 couleurs (décalées de `k`),
/// trous.
fn colours(k: i32) -> impl Fn(i32, i32) -> Option<u32> {
    move |x, y| {
        if x == 0 || y == 0 || x == 15 || y == 15 {
            Some(7)
        } else if (x + y + k) % 5 == 0 {
            None
        } else {
            Some(((x + 2 * y + k) % 8) as u32)
        }
    }
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti en `sw-graphic` de l'EXL 100 avec réparation (comme
/// `sprite-cli convert --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "exl100",
        "sw-graphic",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Projet du cas « bords » : un sprite 16×16 de 2 frames et un sprite
/// 13×9 (largeur impaire).
fn two_sprites_project() -> Result<Project, String> {
    let mut p = project(Size::new(16, 16), colours(0))?;
    let second = project(Size::new(16, 16), colours(3))?;
    let odd = project(Size::new(13, 9), |x, y| {
        if (x * y) % 4 == 3 {
            None
        } else {
            Some(((x + y) % 8) as u32)
        }
    })?;
    let frame = second.sheets[0].sprites[0].animations[0].frames[0].clone();
    p.sheets[0].sprites[0].animations[0].frames.push(frame);
    let mut s = odd.sheets[0].sprites[0].clone();
    s.name = "impair".into();
    p.sheets[0].sprites.push(s);
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet manuel non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

pub(crate) fn cases() -> Result<Vec<Case>, String> {
    Ok(vec![
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti en sw-graphic (réparé), options par défaut".into(),
            project: manual_project()?,
            options: vec![],
            tests: vec![],
            end_basic: false,
        },
        Case {
            tag: "bords",
            title: "2 sprites (16×16 en 2 frames, 13×9), exemple, codes aux bords".into(),
            project: two_sprites_project()?,
            options: vec!["reserve=400"],
            tests: vec![
                Call("0", "1", "0", "0"),
                Call("0", "1", "38", "BAS"),
                Call("1", "0", "39", "0"),
                Call("0", "0", "5", "BAS+1"),
                Call("9", "0", "1", "2"),
                Call("0", "2", "1", "2"),
                Call("-1", "0", "1", "2"),
                Call("0", "0", "1/2", "2"),
                Call("0", "0", "1", "256"),
            ],
            end_basic: false,
        },
        Case {
            tag: "limite",
            title: "8×128 (516 octets, tampon de 519), sans exemple, bas de la bande".into(),
            project: project(Size::new(8, 128), |x, y| {
                if (x + y) % 9 == 4 {
                    None
                } else {
                    Some(((x / 3 + y / 5 + 1) % 8) as u32)
                }
            })?,
            options: vec!["exemple=non", "reserve=0"],
            tests: vec![
                Call("0", "0", "0", "0"),
                Call("0", "0", "39", "BAS"),
                Call("0", "0", "40", "0"),
                Call("0", "0", "20", "BAS+1"),
            ],
            end_basic: false,
        },
        Case {
            tag: "noir",
            title: "16×24 presque entièrement noir opaque (frame faite de zéros) : CALL POKE coupés à 117 octets tokenisés (Err 27 au-delà)".into(),
            project: project(Size::new(16, 24), |x, y| {
                if (x + 2 * y) % 13 == 0 {
                    Some(((x + y) % 7 + 1) as u32)
                } else {
                    Some(0)
                }
            })?,
            options: vec![],
            tests: vec![Call("0", "0", "39", "0")],
            end_basic: false,
        },
        Case {
            tag: "retour",
            title: "13×9, exemple, boucle finale remplacée par END : retour au BASIC (mesure)"
                .into(),
            project: project(Size::new(13, 9), |x, y| Some(((x + y) % 7 + 1) as u32))?,
            options: vec![],
            tests: vec![],
            end_basic: true,
        },
    ])
}

/// Préparation d'un cas.
pub(crate) struct Prepared {
    /// Programme exporté.
    pub(crate) text: String,
    /// Lignes de test (sans `RUN`).
    pub(crate) tests: String,
    /// Programme régénéré (mêmes paramètres que l'exporteur).
    pub(crate) g: sprite_formats::basic::exl100::Generated,
    /// Frames encodées de chaque sprite.
    pub(crate) frames: Vec<Vec<Vec<u8>>>,
    /// Écritures attendues à `PRES`.
    pub(crate) writes: Vec<u8>,
    /// Code `R` attendu de chaque ligne de test.
    pub(crate) codes: Vec<u8>,
    /// Page attendue en VRAM.
    pub(crate) page: Vec<u8>,
    /// Écran attendu (250 lignes : rangées de texte comprises).
    pub(crate) screen: Screen,
    /// Dernière frame déposée dans le tampon.
    pub(crate) last_frame: Option<Vec<u8>>,
    /// Voir [`Case::end_basic`].
    pub(crate) end_basic: bool,
}

/// Frames encodées (indépendamment de l'exporteur).
fn encoded(p: &Project) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let (_, mode) = find_mode("exl100", "sw-graphic").ok_or("profil exl100 absent")?;
    p.sheets[0]
        .sprites
        .iter()
        .map(|s| {
            let cc = ColorContext::for_sprite(mode, p, s);
            s.animations[0]
                .frames
                .iter()
                .map(|f| encode_frame(&cc, f).map_err(|e| e.to_string()))
                .collect()
        })
        .collect()
}

/// Texte d'un `REM` d'après sa ligne (`"N REM texte"`).
fn rem(text: &str, k: usize) -> Result<String, String> {
    text.lines()
        .nth(k)
        .and_then(|l| l.split_once(" REM "))
        .map(|(_, t)| t.to_owned())
        .ok_or_else(|| format!("REM {k} absent"))
}

/// Affichage : sprite, frame, colonne de groupe, ligne de la bande.
type Shown = (usize, usize, u32, u32);

/// Résultat attendu d'un appel : code `R`, affichage, code rendu par
/// `DRAW` s'il est appelé.
fn outcome(frames: &[Vec<Vec<u8>>], lines: u32, v: [f64; 4]) -> (u8, Option<Shown>, Option<u8>) {
    if v.iter()
        .any(|&a| !(0.0..=255.0).contains(&a) || a.fract() != 0.0)
    {
        return (3, None, None);
    }
    let [s, f, x, y] = v.map(|a| a as u32);
    let Some(frame) = frames.get(s as usize).and_then(|fr| fr.get(f as usize)) else {
        return (2, None, None);
    };
    let (g, h) = (u32::from(frame[0]), u32::from(frame[1]));
    // DRAW : y + h > H ; EXLDRW : colonne + G > 40.
    if y + h > lines || x + g > GROUPS {
        return (1, None, Some(1));
    }
    (0, Some((s as usize, f as usize, x, y)), Some(0))
}

pub(crate) fn prepare(
    c: &Case,
    files: &[sprite_formats::export::OutputFile],
) -> Result<Prepared, String> {
    let text = files
        .iter()
        .find(|f| f.name.ends_with(".bas"))
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .ok_or("pas de .bas")?;
    let frames = encoded(&c.project)?;
    let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
    let example = opts.flag("exemple", true).map_err(|e| e.to_string())?;
    let reserve = opts
        .get("reserve")
        .map_or(Ok(256), str::parse)
        .map_err(|e| format!("{e}"))?;
    let sprites: Vec<SpriteFrames> = frames
        .iter()
        .map(|f| SpriteFrames {
            name: String::new(),
            frames: f.clone(),
        })
        .collect();
    let loop_help = rem(&text, 3)?;
    let loop_help = loop_help
        .rsplit_once(' ')
        .map(|(a, _)| a.to_owned())
        .ok_or("REM de la boucle")?;
    let (title, codes) = (rem(&text, 0)?, rem(&text, 2)?);
    let dialect = match opts.get("cartouche") {
        Some("basicplus") => Dialect::ExelBasicPlus,
        _ => Dialect::ExelBasic,
    };
    let g = program(&Params {
        dialect,
        sprites: &sprites,
        start: 10,
        step: 10,
        example,
        border: EXL100_BORDER,
        title: &title,
        codes_help: &codes,
        loop_help: &loop_help,
        reserve,
    })
    .map_err(|e| e.to_string())?;
    if g.text != text {
        return Err("programme exporté différent du programme régénéré".into());
    }
    let l = g.layout;
    let top = 10 * l.top_rows;
    let mut screen = Screen::filled(EXL100_BORDER, |gr, y| {
        if (top..top + l.lines).contains(&y) {
            background(g.fond, gr, y - top)
        } else {
            EXL100_BORDER
        }
    });
    // Première écriture : l'octet PRES du bloc (0) déposé par CALL POKE.
    let mut writes = vec![0];
    let mut test_codes = Vec::new();
    let mut last_frame = None;
    let draw = |sc: &mut Screen, at: Option<Shown>| -> Result<(), String> {
        if let Some((s, f, x, y)) = at
            && !sc
                .draw(&frames[s][f], x, top + y)
                .map_err(|e| e.to_string())?
        {
            return Err("modèle : affichage refusé".into());
        }
        Ok(())
    };
    for s in &g.shows {
        let v = [s.sprite, s.frame, s.col, s.line].map(f64::from);
        let (r, at, code) = outcome(&frames, l.lines, v);
        if r != 0 {
            return Err(format!("exemple {s:?} : code {r}"));
        }
        draw(&mut screen, at)?;
        writes.extend(code);
        last_frame = Some(frames[usize::from(s.sprite)][usize::from(s.frame)].clone());
    }
    let low = |e: &str| -> String {
        let h = |s: usize| l.lines - u32::from(frames[s][0][1]);
        e.replace("BAS+1", &(h(0) + 1).to_string())
            .replace("BAS", &h(0).to_string())
    };
    let first = g.end_line - 9;
    let mut tests = String::new();
    if c.tests.len() > 9 {
        return Err("plus de 9 lignes de test".into());
    }
    for (k, t) in c.tests.iter().enumerate() {
        let e = [low(t.0), low(t.1), low(t.2), low(t.3)];
        let v = [value(&e[0])?, value(&e[1])?, value(&e[2])?, value(&e[3])?];
        let (r, at, code) = outcome(&frames, l.lines, v);
        draw(&mut screen, at)?;
        writes.extend(code);
        writes.push(r);
        test_codes.push(r);
        if code.is_some() {
            let (s, f) = (v[0] as usize, v[1] as usize);
            last_frame = Some(frames[s][f].clone());
        }
        tests.push_str(&format!(
            "{} S={}:F={}:X={}:Y={}:GOSUB {}:CALL POKE({},R)\n",
            first + k as u32,
            e[0],
            e[1],
            e[2],
            e[3],
            g.draw_line,
            g.entries.result
        ));
    }
    if c.end_basic {
        tests.push_str(&format!("{} END\n", g.end_line));
    }
    // Page attendue : rangées et octets de fin du générateur, bande copiée
    // du modèle d'écran.
    let mut page = l.page_bytes(|gr, y| background(g.fond, gr, y));
    let band = (82 * l.top_rows) as usize;
    for y in 0..l.lines {
        let src = ((top + y) * LINE_BYTES) as usize;
        let dst = band + (y * LINE_BYTES) as usize;
        page[dst..dst + 120].copy_from_slice(&screen.page[src..src + 120]);
    }
    Ok(Prepared {
        text,
        tests,
        g,
        frames,
        writes,
        codes: test_codes,
        page,
        screen,
        last_frame,
        end_basic: c.end_basic,
    })
}

/// Lance un cas ; retourne (succès, lignes du rapport).
fn run_case(dir: &Path, roms: &Path, pre: &Prepared) -> Result<(bool, Vec<String>), String> {
    let io = dir.join("io");
    let mame = dir.join("mame");
    // Répertoires d'une exécution précédente : à refaire. Absence tolérée.
    let _ = std::fs::remove_dir_all(&io);
    let _ = std::fs::remove_dir_all(&mame);
    std::fs::create_dir_all(&io).map_err(|e| e.to_string())?;
    std::fs::write(io.join("touches1.txt"), key_file(&pre.text)?).map_err(|e| e.to_string())?;
    std::fs::write(
        io.join("touches2.txt"),
        key_file(&format!("{}RUN\n", pre.tests))?,
    )
    .map_err(|e| e.to_string())?;
    let g = &pre.g;
    let e = g.entries;
    let lua = RUN_LUA
        .replace("@PRES@", &format!("0x{:04X}", e.result))
        .replace(
            "@LAST@",
            &format!("0x{:04X}", 0xC500 + g.code_bytes.len() - 1),
        )
        .replace("@WRITES@", &pre.writes.len().to_string())
        .replace("@CODE@", &g.code_bytes.len().to_string())
        .replace("@PX@", &format!("{:X}", e.px - 0xC500))
        .replace(
            "@INITLEN@",
            &format!("{:X}", 0xC500 + g.code_bytes.len() as u16 - e.init),
        )
        .replace("@INIT@", &format!("{:X}", e.init))
        .replace("@HOLD@", &format!("{HOLD:.2}"))
        .replace("@GAP@", &format!("{GAP:.2}"))
        .replace("@LIMIT@", &format!("{LIMIT:.1}"))
        .replace(
            "@OUT@",
            &std::path::absolute(&io)
                .map_err(|e| e.to_string())?
                .display()
                .to_string(),
        );
    let cart = roms.join("EXELBAS.ROM").display().to_string();
    let start = std::time::Instant::now();
    let status = launch(
        &mame,
        roms,
        "exl100",
        &lua,
        None,
        &["-cart", &cart, "-debug", "-debugger", "none"],
    )?;
    let read =
        |name: &str| std::fs::read(io.join(name)).map_err(|e| format!("{name} : {e} ({status})"));
    let fin = String::from_utf8_lossy(&read("fin.txt").unwrap_or_default())
        .trim()
        .to_owned();
    let mut lines = vec![format!(
        "  fin : {fin} ; {:.0} s",
        start.elapsed().as_secs_f64()
    )];
    let mut ok = fin.starts_with("codes reçus") && fin.contains(", 0 ligne(s) sans réponse");
    // 1. Programme tapé, puis programme et lignes de test.
    let (want1, names) = tokenize(Dialect::ExelBasic, &pre.text).map_err(|e| e.to_string())?;
    let (want2, _) = tokenize_typed(Dialect::ExelBasic, &format!("{}{}", pre.text, pre.tests))
        .map_err(|e| e.to_string())?;
    for (name, want, what) in [
        ("prog1.bin", &want1, "programme exporté"),
        ("prog2.bin", &want2, "programme et lignes de test"),
    ] {
        let got = read(name)?;
        let same = got == *want;
        ok &= same;
        lines.push(format!(
            "  {what} relu en VRAM (>0F00, {} octets) ↔ tokenisation de l'éditeur : {}",
            got.len(),
            if same {
                "identique".to_owned()
            } else {
                let at = got.iter().zip(want.iter()).position(|(a, b)| a != b);
                format!(
                    "DIFFÉRENT (attendu {} octets, premier écart {at:?})",
                    want.len()
                )
            }
        ));
    }
    // 2. Désassemblage du bloc déposé.
    // L'octet PF (fond) peut déjà avoir reçu sa valeur (ligne suivante) quand
    // le bloc est relu : 0 ou le fond attendu sont admis.
    let bloc = read("bloc.bin").unwrap_or_default();
    let mut want_bloc = g.code_bytes.clone();
    let fond_at = usize::from(e.fond - 0xC500);
    if bloc.get(fond_at) == Some(&g.fond) {
        want_bloc[fond_at] = g.fond;
    }
    let bloc_ok = bloc == want_bloc;
    let listing = g.code.mame_listing().map_err(|e| e.to_string())?;
    let dasm = format!(
        "{}\n{}",
        String::from_utf8_lossy(&read("dasm1.txt").unwrap_or_default()),
        String::from_utf8_lossy(&read("dasm2.txt").unwrap_or_default())
    );
    let (checked, dasm_diff) = compare_dasm(&dasm, &listing);
    ok &= bloc_ok && dasm_diff.is_none();
    lines.push(format!(
        "  bloc déposé par CALL POKE ({} octets) {} ; désassemblage de MAME : {checked}/{} instructions identiques au listage{}",
        g.code_bytes.len(),
        if bloc_ok { "identique" } else { "DIFFÉRENT" },
        listing.len(),
        dasm_diff.map(|d| format!(" ; premier écart : {d}")).unwrap_or_default()
    ));
    // 3. Codes.
    let codes = String::from_utf8_lossy(&read("codes.txt")?).into_owned();
    let got: Vec<u8> = codes
        .split_whitespace()
        .filter_map(|c| u8::from_str_radix(c, 16).ok())
        .collect();
    ok &= got == pre.writes;
    lines.push(format!(
        "  écritures à PRES (codes de DRAW, puis R des lignes de test) : {got:?} (attendues {:?})",
        pre.writes
    ));
    // 4. VRAM : page, zone des variables, reste.
    let vram = read("vram.bin")?;
    let vram1 = read("vram1.bin")?;
    let l = g.layout;
    let (p0, p1) = (
        usize::from(l.page),
        usize::from(l.page) + l.bytes() as usize,
    );
    let page_diff = vram.get(p0..p1).map_or(usize::MAX, |p| {
        p.iter().zip(&pre.page).filter(|(a, b)| a != b).count()
    });
    ok &= page_diff == 0;
    lines.push(format!(
        "  page mixte relue (>{:04X}, {} octets : {} + {} rangées, bande de {} lignes) ↔ modèle : {page_diff} octet(s) différent(s)",
        l.page,
        l.bytes(),
        l.top_rows,
        l.bottom_rows,
        l.lines
    ));
    // Changements depuis la frappe de RUN, hors page et page de texte : dans
    // la zone des variables uniquement.
    let prog_end = 0x0F00 + want2.len();
    let vars_end = prog_end + 12 * names.0.len() + 1;
    let mut outside = Vec::new();
    let mut highest = None;
    for a in 0..0x77FE {
        if (p0..p1).contains(&a) || vram[a] == vram1[a] {
            continue;
        }
        if (prog_end..vars_end).contains(&a) {
            highest = Some(a);
        } else {
            outside.push(a);
        }
    }
    ok &= outside.is_empty();
    lines.push(format!(
        "  VRAM hors page changée depuis RUN : variables jusqu'à {} (fin calculée >{:04X}), {} octet(s) ailleurs{}",
        highest.map_or("—".into(), |h| format!(">{h:04X}")),
        vars_end - 1,
        outside.len(),
        outside
            .first()
            .map(|a| format!(" (premier >{a:04X})"))
            .unwrap_or_default()
    ));
    // 5. RAM : DRAW et EXLDRW intacts, tampon = dernière frame.
    let ram = read("ram.bin")?;
    let px = usize::from(e.px - 0xC500);
    let mut ram_ok = ram.get(..px) == g.code_bytes.get(..px);
    if let Some(f) = &pre.last_frame {
        let b = usize::from(e.buffer - 0xC500);
        ram_ok &= ram.get(b..b + f.len()) == Some(f.as_slice());
    }
    ok &= ram_ok;
    lines.push(format!(
        "  RAM >C500 relue : DRAW et EXLDRW {}, tampon {}",
        if ram.get(..px) == g.code_bytes.get(..px) {
            "intacts"
        } else {
            "MODIFIÉS"
        },
        if ram_ok {
            "= dernière frame déposée"
        } else {
            "DIFFÉRENT"
        }
    ));
    // 6. Page de texte du BASIC : aucun message d'erreur.
    let texte = String::from_utf8_lossy(&read("texte.txt")?).into_owned();
    let err = texte.contains("Err");
    ok &= !err;
    if err {
        let at = texte.find("Err").unwrap_or(0);
        lines.push(format!(
            "  page de texte du BASIC : « {} »",
            texte
                .get(at.saturating_sub(80)..(at + 40).min(texte.len()))
                .unwrap_or("")
        ));
    }
    // 7. Capture.
    let (mismatches, first) = compare(&mame.join("snap/exl100/0000.png"), &pre.screen.image())
        .map_err(|e| format!("{e} ({status})"))?;
    if pre.end_basic {
        let texte = texte.trim_end_matches(['.', ' ']);
        // Après END, rien ne doit s'écrire après « RUN » dans la page de
        // texte : un registre du BASIC détruit par le code (R3:R4, mesuré)
        // y fait apparaître des caractères parasites.
        let after = texte.rsplit_once("RUN").map_or("?", |(_, a)| a);
        ok &= after.is_empty();
        lines.push(format!(
            "  mesure après END : capture ↔ page des sprites : {mismatches} pixel(s) différent(s) ; fin de la page de texte du BASIC : « {} »",
            &texte[texte.len().saturating_sub(120)..]
        ));
    } else {
        ok &= mismatches == 0;
        lines.push(format!(
            "  capture ↔ modèle : {mismatches} pixel(s) différent(s){}",
            first
                .map(|f| format!(" ; premier écart : {f}"))
                .unwrap_or_default()
        ));
    }
    Ok((ok, lines))
}

/// Projet d'un sprite 8×127 (512 octets par frame) en `n` frames.
fn tall_frames(n: usize) -> Result<Project, String> {
    let mut p = project(Size::new(8, 127), |x, y| Some(((x + y) % 8) as u32))?;
    let f = p.sheets[0].sprites[0].animations[0].frames[0].clone();
    for _ in 1..n {
        p.sheets[0].sprites[0].animations[0].frames.push(f.clone());
    }
    Ok(p)
}

/// Refus attendus de l'export (sans émulateur).
fn refusals() -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (what, p) in [
        (
            "frame de 520 octets (8×129 : tampon de 519)",
            project(Size::new(8, 129), |_, _| Some(3))?,
        ),
        (
            "8×127 en 3 frames (bande de 110 lignes, trop basse)",
            tall_frames(3)?,
        ),
        (
            "8×127 en 8 frames (programme trop grand pour la VRAM)",
            tall_frames(8)?,
        ),
    ] {
        match run_export_with(
            &p,
            "exl100-basic",
            &ExportScope::Project,
            &ExportOptions::default(),
        ) {
            Ok(_) => return Err(format!("{what} : export accepté")),
            Err(e) => out.push(format!("  refus attendu, {what} : « {e} »")),
        }
    }
    Ok(out)
}

/// Cible `exl100-basic`.
///
/// # Erreurs
/// MAME absent, ROM absentes, export refusé, fichiers de résultat absents.
pub fn run_target() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("exl100-basic")?;
    let only = std::env::var("EXL100_BASIC_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version} (pilote exl100 « non fonctionnel »), ROM et cartouche ExelBASIC lues en place dans {} ; programmes tapés touche par touche ({HOLD} s d'appui, {GAP} s de pause), puis RUN",
        roms.display()
    )];
    let mut ok = true;
    let mut runs = 0;
    for c in cases()? {
        if only.as_deref().is_some_and(|o| o != c.tag) {
            continue;
        }
        details.push(format!("— {} —", c.title));
        let d = dir.join(c.tag);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let opts = ExportOptions::parse(c.options.iter().copied()).map_err(|e| e.to_string())?;
        let files = run_export_with(&c.project, "exl100-basic", &ExportScope::Project, &opts)
            .map_err(|e| e.to_string())?;
        for f in &files {
            std::fs::write(d.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
        }
        let pre = prepare(&c, &files)?;
        details.push(format!(
            "  {} lignes ({} caractères), {} octets tokenisés ; bande de {} lignes ; {} frame(s) ; tests :\n{}",
            pre.g.line_count,
            pre.text.len(),
            pre.g.program.len(),
            pre.g.layout.lines,
            pre.frames.iter().map(Vec::len).sum::<usize>(),
            pre.tests.trim_end()
        ));
        let (good, lines) = run_case(&d, &roms, &pre)?;
        ok &= good;
        runs += 1;
        details.extend(lines);
    }
    if only.as_deref().is_none_or(|o| o == "refus") {
        details.push("— refus de l'export —".into());
        details.extend(refusals()?);
    }
    details.push(format!(
        "{runs} exécution(s) ; fichiers : {}",
        dir.display()
    ));
    Ok(Outcome {
        name: "exl100-basic",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_a_line() {
        assert_eq!(
            keys("10 A=X(1),\"").unwrap(),
            [
                "1", "0", "SP", "A", "SHIFT", "+", "X", "SHIFT", "5", "1", "SHIFT", "#", "SHIFT",
                "?", "SHIFT", "3", "ENTER"
            ]
        );
        assert!(keys("10 A=[").is_err());
    }

    /// Chaque cas s'exporte, se prépare (programme régénéré identique,
    /// lignes de test dans la limite), et les refus sont bien des refus.
    #[test]
    fn cases_prepare_and_refusals_refuse() {
        for c in cases().unwrap() {
            let opts = ExportOptions::parse(c.options.iter().copied()).unwrap();
            let files =
                run_export_with(&c.project, "exl100-basic", &ExportScope::Project, &opts).unwrap();
            let pre = prepare(&c, &files).unwrap();
            assert!(pre.tests.lines().all(|l| l.len() <= 80), "{}", c.tag);
            assert!(key_file(&pre.text).is_ok());
            assert_eq!(pre.page.len() as u32, pre.g.layout.bytes());
            // Les lignes de test tiennent dans la place laissée.
            let (t, _) =
                tokenize_typed(Dialect::ExelBasic, &format!("{}{}", pre.text, pre.tests)).unwrap();
            assert!(
                0x0F00 + t.len() + 12 * 6 + 1 + 16 <= usize::from(pre.g.layout.page),
                "{}",
                c.tag
            );
        }
        let r = refusals().unwrap();
        assert!(r[0].contains("tampon"), "{}", r[0]);
        assert!(r[1].contains("bande graphique"), "{}", r[1]);
        assert!(r[2].contains("mémoire vidéo insuffisante"), "{}", r[2]);
        // Juste en dessous : accepté.
        let p = tall_frames(2).unwrap();
        assert!(
            run_export_with(
                &p,
                "exl100-basic",
                &ExportScope::Project,
                &ExportOptions::default()
            )
            .is_ok()
        );
    }

    #[test]
    fn outcomes_follow_the_subroutine() {
        let frames = vec![vec![vec![2, 16, 0, 16]]];
        assert_eq!(outcome(&frames, 100, [0.0, 0.0, 38.0, 84.0]).0, 0);
        assert_eq!(outcome(&frames, 100, [0.0, 0.0, 39.0, 84.0]).0, 1);
        assert_eq!(outcome(&frames, 100, [0.0, 0.0, 0.0, 85.0]).0, 1);
        assert_eq!(outcome(&frames, 100, [1.0, 0.0, 0.0, 0.0]).0, 2);
        assert_eq!(outcome(&frames, 100, [0.0, 0.0, 0.5, 0.0]).0, 3);
        assert_eq!(outcome(&frames, 100, [0.0, 0.0, 0.0, 256.0]).0, 3);
        assert_eq!(value("-1").unwrap(), -1.0);
        assert_eq!(value("1/2").unwrap(), 0.5);
    }
}
