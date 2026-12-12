//! Vérification de l'export `hector-forth` (ADR-082) : programmes pour le
//! Forth Pampuk en ROM du Micronique Hector HRX, MX40c et MX80c, chargés
//! dans **MAME** sans fenêtre, écran comparé au modèle.
//!
//! ROM : `hec2hrp.zip` (ensemble fusionné de MAME), lues en place
//! (`-rompath`, voir `crate::hector::rom_dir`) ; rien n'est extrait ni
//! copié.
//!
//! Déroulement (script Lua, MAME 0.264) : touche « 1 » (menu « 1 FORTH »),
//! puis, à 5 s émulées, saisie au clavier (`natkeyboard`), une touche
//! n'étant envoyée que lorsque la ROM attend une touche (boucle
//! `$180F`–`$1818` pendant deux images). Le programme est chargé :
//!
//! - **par cassette** : fichier `.for` exporté (`-cass`), `1 LOAD` tapé ;
//!   la ROM coupe le moteur (bit 6 de `$1000`) après chaque écran et MAME
//!   arrête alors la cassette sans la relancer quand le bit revient à 1 :
//!   le script la relance (rôle du relais du moteur) ;
//! - **au clavier** : texte `.fth` tapé ligne par ligne (les majuscules
//!   envoyées par `natkeyboard` arrivent en minuscules : le Forth les
//!   accepte, `HX` aussi).
//!
//! Le test tape ensuite `HERE 20482 !` (fin du dictionnaire relue en
//! `$5002`), puis soit un mot `ESSAI` qui appelle `COULEURS FOND`, les
//! `AFFICHE`/`RESTAURE` du cas, pose le témoin 77 en `$5000` et boucle
//! (l'écho de la saisie s'écrit dans l'écran graphique : rien n'est tapé
//! après le dessin), soit `DEMO` (capture quand la mémoire vidéo de l'écran
//! ne change plus pendant 3 s). Comparaisons : mémoire vidéo entière
//! (228 lignes de 64 octets) et capture 244×228 au modèle
//! `sprite_formats::forth::hector::Model` ; dernières écritures de `$1000`
//! et `$1800` aux registres de la palette ; `HERE` après chargement à la
//! fin calculée par `dictionary_bytes` ; mots du programme présents dans le
//! dictionnaire relu en mémoire.
//!
//! Cas : (1) deux sprites (16×16 à deux frames, 13×9), palette par défaut,
//! quatre décalages, deux tampons, bords acceptés et sept appels refusés,
//! cassette, `hec2hrx`, `hec2mx40`, `hec2mx80` ; (2) demi-teinte, trois
//! frames, texte tapé sur `hec2hrx` et cassette sur `hec2mx40` ; (3)
//! `DEMO` (copies fixes et animation), `hec2hrx` et `hec2mx80` ; (4) plus
//! grand programme admis (données au-delà de `$C000`, fin à moins d'une
//! frame de 8×8 de la limite) ; (5) projet du manuel utilisateur.
//!
//! Mode sonde (mise au point) : variable `HECTOR_FORTH_PROBE` = texte à
//! taper (voir `probe_run`).

use crate::hector::{case1, case2, rom_dir};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Palette, Project, Size, Transparency};
use sprite_formats::export::{ExportOptions, ExportScope, run_export_with};
use sprite_formats::forth::hector::{
    DICT_START, Example, FIRST, MARGIN, Model, Params, SpriteData, example_plan, program,
};
use sprite_formats::native::hector::{BYTES_PER_LINE, LINES, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::hector::{PALETTE, VISIBLE_WIDTH, registers};
use sprite_hardware::{ColorContext, find_mode};
use std::collections::HashSet;
use std::path::Path;
use std::process::{Command, Stdio};

/// Script Lua (MAME 0.264) : menu « 1 FORTH », relevé du dictionnaire,
/// saisie du texte, attente, vidage de la mémoire et capture.
const RUN_LUA: &str = r#"-- sprite-verify : Forth de l'Hector.
local out = os.getenv("HF_OUT")
local f = assert(io.open(os.getenv("HF_TXT"), "rb")); local text = f:read("*a"); f:close()
local boot = tonumber(os.getenv("HF_BOOT") or "5")
local after = tonumber(os.getenv("HF_AFTER") or "5")
local limit = tonumber(os.getenv("HF_LIMIT") or "900")
local ckey = tonumber(os.getenv("HF_KEY") or "0.05")
local ccr = tonumber(os.getenv("HF_CR") or "0.1")
local mark = tonumber(os.getenv("HF_MARK") or "-1")
H = H or { step = 0, i = 1, wait = boot, pcs = {} }
local kb = manager.machine.natkeyboard
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local cass = manager.machine.cassettes[":cassette"]
local function now() return manager.machine.time:as_double() end
local function r16(a) return mem:read_u8(a) | (mem:read_u8(a + 1) << 8) end
local function dict()
  local o = assert(io.open(out .. "/dictionnaire.txt", "w"))
  local p = r16(r16(0xFF6E)); local n = 0
  while p ~= 0 and n < 800 do
    local len = mem:read_u8(p) & 0x1F; local s = ""
    for k = 1, len do s = s .. string.char(mem:read_u8(p + k) & 0x7F) end
    o:write(string.format("%04X %02X %s\n", p, mem:read_u8(p), s))
    p = r16(p + 1 + len); n = n + 1
  end
  o:close()
end
-- Banque de $C000-$FFFF : écrire en $0800 y place la mémoire vidéo, en
-- $0808 la RAM de programme ; la mémoire n'est relue qu'en RAM de programme.
H.video = false
btap = mem:install_write_tap(0x0800, 0x0808, "banque", function(offset, data, mask)
  H.video = (offset == 0x0800)
end)
-- Écritures des registres de couleur ($1000, $1800) : les 64 dernières.
H.regs = {}
ctap = mem:install_write_tap(0x1000, 0x1800, "couleurs", function(offset, data, mask)
  -- Bit 6 de $1000 : moteur du magnétophone. MAME arrête la cassette quand
  -- le bit passe à 0 mais ne la relance pas quand il revient à 1 : on la
  -- relance ici (rôle du relais du moteur sur la machine réelle).
  if offset == 0x1000 then H.motor = (data & 0x40) ~= 0 end
  if offset == 0x1000 or offset == 0x1800 then
    table.insert(H.regs, string.format("%.3f %04X %02X", now(), offset, data & 0xFF))
    if #H.regs > 64 then table.remove(H.regs, 1) end
  end
end)
local function dump()
  -- Au plus 500 images d'attente de la RAM de programme ; sinon, vidage
  -- tel quel (noté dans temps.txt).
  H.tries = (H.tries or 0) + 1
  if H.video and H.tries < 500 then return end
  dict()
  local o = assert(io.open(out .. "/ram.bin", "wb"))
  for a = 0, 0xFFFF do o:write(string.char(mem:read_u8(a))) end
  o:close()
  local share = manager.machine.memory.shares[":hector_videoram"]
  local v = assert(io.open(out .. "/video.bin", "wb"))
  for a = 0, 0x3FFF do v:write(string.char(share:read_u8(a))) end
  v:close()
  local rg = assert(io.open(out .. "/registres.txt", "w"))
  for _, l in ipairs(H.regs) do rg:write(l .. "\n") end
  rg:close()
  local pc = assert(io.open(out .. "/pc.txt", "w"))
  for k, c in pairs(H.pcs) do pc:write(string.format("%04X %d\n", k, c)) end
  pc:close()
  local t = assert(io.open(out .. "/temps.txt", "w"))
  t:write(string.format("%.2f %.2f %.2f %s %d\n", H.run or 0, H.seen or 0, now(), H.video and "video" or "programme", H.plays or 0))
  t:close()
  manager.machine.video:snapshot()
  manager.machine:exit()
end
sub = emu.add_machine_frame_notifier(function()
  local t = now()
  if t > limit then dump(); return end
  if H.motor and os.getenv("HF_MOTOR") == "1" and not cass.is_playing then
    cass:play(); H.plays = (H.plays or 0) + 1
  end
  if H.step == 0 then
    if t >= 2.0 then kb:post("1"); H.step = 1 end
    return
  end
  if H.step == 1 and t >= boot then H.step = 2; H.wait = t end
  -- Attente d'une frappe : la ROM boucle en $180F-$1818 (attente d'un
  -- top d'horloge, $FE8E) ; une touche n'est envoyée qu'après deux images
  -- de suite dans cette boucle (sinon le premier caractère d'une ligne peut
  -- se perdre pendant que le Forth traite la précédente).
  local pc = cpu.state["PC"].value
  if pc >= 0x180F and pc <= 0x1818 then H.idle = (H.idle or 0) + 1 else H.idle = 0 end
  if H.step == 2 and t >= H.wait and not kb.is_posting and H.i > #text then
    H.step = 3; H.wait = t + after; H.run = t; H.poll = t
  elseif H.step == 2 and t >= H.wait and not kb.is_posting and H.idle >= 2 then
    H.pcs[pc] = (H.pcs[pc] or 0) + 1
    do
      local c = text:sub(H.i, H.i); H.i = H.i + 1
      if c == "~" then H.wait = t + 1
      elseif c == "^" then cass:play(); H.wait = t + 0.1
      elseif c == "`" then manager.machine.video:snapshot(); H.wait = t + 0.1
      elseif c == "\n" then kb:post("\r"); H.wait = t + ccr
      else kb:post(c); H.wait = t + ckey
      end
    end
  elseif H.step == 3 and os.getenv("HF_STABLE") == "1" then
    -- Fin d'un programme qui ne rend pas la main (DEMO attend une touche) :
    -- mémoire vidéo de l'écran (228 lignes de 64 octets ; au-delà, $F900-
    -- $FFFF, la ROM garde ses variables, dont l'horloge) inchangée pendant
    -- 3 s émulées.
    if t >= H.poll then
      H.poll = t + 0.5
      local share = manager.machine.memory.shares[":hector_videoram"]
      local sum = 0
      for a = 0, 228 * 64 - 2, 2 do sum = (sum * 31 + share:read_u16(a)) % 4294967291 end
      if sum == H.sum then H.same = (H.same or 0) + 1 else H.same = 0 end
      H.sum = sum
      if H.same >= 6 then H.step = 4; H.seen = t; H.wait = t + 0.2 end
    end
  elseif H.step == 3 and mark >= 0 then
    if t >= H.poll then
      H.poll = t + 0.25
      if mem:read_u8(mark) == 77 then H.step = 4; H.seen = t; H.wait = t + 0.5 end
    end
  elseif H.step == 3 and t >= H.wait then dump()
  elseif H.step == 4 and t >= H.wait then dump()
  end
end)
"#;

/// Lance MAME (`driver`) : menu « 1 FORTH », texte `text` tapé, cassette
/// `cass` éventuelle ; sorties dans `out`.
fn launch(
    roms: &Path,
    out: &Path,
    driver: &str,
    text: &str,
    cass: Option<&Path>,
    env: &[(&str, String)],
) -> Result<(), String> {
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(out.join(sub)).map_err(|e| e.to_string())?;
    }
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    let lua = out.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let txt = out.join("saisie.txt");
    std::fs::write(&txt, text).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("timeout");
    crate::headless(&mut cmd)
        .args([
            "-k",
            "5",
            "1200",
            "mame",
            driver,
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(out.join("cfg"))
        .arg("-nvram_directory")
        .arg(out.join("nvram"))
        .arg("-snapshot_directory")
        .arg(out.join("snap"))
        .arg("-homepath")
        .arg(out.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
        ]);
    if let Some(c) = cass {
        cmd.arg("-cass")
            .arg(std::path::absolute(c).map_err(|e| e.to_string())?);
    }
    cmd.arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("HF_OUT", &out)
        .env("HF_TXT", &txt);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let log = std::fs::File::create(out.join("mame.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let status = cmd
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .status()
        .map_err(|e| e.to_string())?;
    if !out.join("ram.bin").exists() {
        return Err(format!("MAME n'a rien écrit ({status})"));
    }
    Ok(())
}

/// Adresse du témoin de fin (`$5000`, RAM libre sous la pile de données).
const MARK: u16 = 0x5000;

/// Adresse où le test range `HERE` après chargement (`$5002`).
const HERE_AT: u16 = 0x5002;

/// Opération du test, tapée après le chargement.
#[derive(Debug, Clone, Copy)]
enum Op {
    /// `x y s f t AFFICHE`.
    Draw(i32, i32, i32, i32, i32),
    /// `t RESTAURE`.
    Restore(i32),
}

impl Op {
    fn forth(self) -> String {
        match self {
            Op::Draw(x, y, s, f, t) => format!("{x} {y} {s} {f} {t} AFFICHE"),
            Op::Restore(t) => format!("{t} RESTAURE"),
        }
    }
}

/// Chargement du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// Cassette `.for`, `1 LOAD`.
    Tape,
    /// Texte `.fth` tapé au clavier.
    Typed,
}

/// Ce que fait le test une fois le programme chargé.
enum Run {
    /// `COULEURS FOND` puis les opérations, témoin en `$5000`.
    Ops(Vec<Op>),
    /// `DEMO`, capture quand l'écran ne change plus.
    Demo,
}

/// Un cas de vérification.
struct Case {
    tag: &'static str,
    title: String,
    project: Project,
    options: Vec<String>,
    load: Load,
    run: Run,
    drivers: &'static [&'static str],
}

/// Peint une frame (`None` = transparent).
fn paint(f: &mut sprite_core::Frame, size: Size, k: &dyn Fn(i32, i32) -> Option<u32>) {
    for pt in size.rect().points() {
        let ink = k(pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
        f.paint(pt, ink, Transparency::Mask);
    }
}

/// Projet Hector de plusieurs sprites : (nom, taille, frames).
type Pixels = Box<dyn Fn(i32, i32) -> Option<u32>>;
fn project(codes: &[u32], sprites: Vec<(&str, Size, Vec<Pixels>)>) -> Result<Project, String> {
    let (_, mode) = find_mode("hector", "sw-hr").ok_or("profil hector absent")?;
    let mut palette = default_palette(mode);
    if !codes.is_empty() {
        palette = Palette::new(
            palette.name.clone(),
            codes.iter().map(|&c| HwColor(c)).collect(),
        );
    }
    let first = sprites.first().ok_or("aucun sprite")?.1;
    let mut p =
        Project::new("Hector", "hector", "sw-hr", palette, first, 0).map_err(|e| e.to_string())?;
    p.sheets[0].sprites.clear();
    for (name, size, frames) in sprites {
        let mut s = sprite_core::Sprite::new(name, size, 0).map_err(|e| e.to_string())?;
        s.id = p.next_sprite_id();
        let blank = s.animations[0].frames[0].clone();
        s.animations[0].frames.clear();
        for k in &frames {
            let mut f = blank.clone();
            paint(&mut f, size, k.as_ref());
            s.animations[0].frames.push(f);
        }
        p.sheets[0].sprites.push(s);
    }
    p.check().map_err(|e| e.to_string())?;
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

/// Frames encodées (`hector-hr`) de tous les sprites, comme l'exporteur.
fn sprite_data(p: &Project) -> Result<Vec<SpriteData>, String> {
    let (_, mode) = find_mode("hector", "sw-hr").ok_or("profil hector absent")?;
    p.sheets[0]
        .sprites
        .iter()
        .map(|s| {
            let cc = ColorContext::for_sprite(mode, p, s);
            Ok(SpriteData {
                size: s.size,
                frames: s.animations[0]
                    .frames
                    .iter()
                    .map(|f| encode_frame(&cc, f).map_err(|e| e.to_string()))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

/// Mots du programme qui doivent exister dans le dictionnaire de la ROM
/// (ni nombres, ni noms définis, ni données `H,`, ni commentaires).
fn rom_words(text: &str) -> HashSet<String> {
    let mut defined = HashSet::new();
    let mut used = HashSet::new();
    let mut it = text.split_whitespace();
    while let Some(w) = it.next() {
        match w {
            "(" => {
                for c in it.by_ref() {
                    if c.ends_with(')') {
                        break;
                    }
                }
            }
            ":" | "CONSTANT" | "VARIABLE" => {
                used.insert(w.to_owned());
                if let Some(n) = it.next() {
                    defined.insert(n.to_owned());
                }
            }
            "H," => {
                it.next();
            }
            _ if w.parse::<i64>().is_ok() => {}
            _ => {
                used.insert(w.to_owned());
            }
        }
    }
    used.retain(|w| !defined.contains(w));
    used
}

/// Résultat d'une exécution.
struct Measured {
    ok: bool,
    lines: Vec<String>,
}

/// Exécute un cas sur `driver` et compare au modèle.
#[allow(clippy::too_many_arguments)]
fn run_case(
    roms: &Path,
    dir: &Path,
    case: &Case,
    driver: &str,
    text: &str,
    tape: &Path,
    expected: &Model<'_>,
    codes: &[HwColor],
    end: usize,
    used: &HashSet<String>,
) -> Result<Measured, String> {
    let out = dir.join(format!("mame-{driver}"));
    let mut input = String::new();
    if case.load == Load::Typed {
        input.push_str(text);
    } else {
        input.push_str("1 LOAD\n");
    }
    input.push_str(&format!("HERE {HERE_AT} !\n"));
    let mut env = vec![("HF_LIMIT", "3000".to_owned())];
    match &case.run {
        Run::Ops(ops) => {
            // Le Forth écrit l'écho de la saisie et « OUI » dans l'écran
            // graphique : les opérations sont compilées dans un mot, tapé
            // ensuite seul ; il pose le témoin puis boucle sans fin.
            input.push_str(": ESSAI COULEURS FOND\n");
            for op in ops {
                input.push_str(&op.forth());
                input.push('\n');
            }
            input.push_str(&format!("77 {MARK} C! BEGIN 0 UNTIL ;\nESSAI\n"));
            env.push(("HF_MARK", MARK.to_string()));
        }
        Run::Demo => {
            input.push_str("DEMO\n");
            env.push(("HF_STABLE", "1".into()));
        }
    }
    let cass = (case.load == Load::Tape).then_some(tape);
    if cass.is_some() {
        env.push(("HF_MOTOR", "1".into()));
    }
    let start = std::time::Instant::now();
    launch(roms, &out, driver, &input, cass, &env)?;
    let mut ok = true;
    let mut lines = Vec::new();
    let timing = std::fs::read_to_string(out.join("temps.txt")).unwrap_or_default();
    let t: Vec<&str> = timing.split_whitespace().collect();
    let done = t.get(1).copied().unwrap_or("?");
    if done == "0.00" {
        ok = false;
        lines.push("  fin du test jamais atteinte (témoin ou écran stable)".into());
    }
    // Mémoire vidéo : 228 lignes de 64 octets, comparées entièrement.
    let video = std::fs::read(out.join("video.bin")).map_err(|e| e.to_string())?;
    let n = (LINES * BYTES_PER_LINE) as usize;
    let vdiff = video
        .iter()
        .zip(&expected.screen.vram[..n])
        .take(n)
        .filter(|(a, b)| a != b)
        .count();
    ok &= vdiff == 0 && video.len() >= n;
    // Capture : 244×228 pixels, couleur du registre attendu.
    let cap = out.join(format!("snap/{driver}/0000.png"));
    let img = decode_png(&std::fs::read(&cap).map_err(|e| format!("capture absente : {e}"))?)
        .map_err(|e| e.to_string())?;
    let rgb_of = |v: u8| {
        let code = codes.get(usize::from(v)).copied().unwrap_or(HwColor(0));
        PALETTE
            .iter()
            .find(|p| p.code == code.0)
            .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b))
    };
    let mut pdiff = 0usize;
    let mut first = None;
    if (img.size.width, img.size.height) != (VISIBLE_WIDTH, LINES) {
        return Err(format!(
            "capture de {}×{} au lieu de {VISIBLE_WIDTH}×{LINES}",
            img.size.width, img.size.height
        ));
    }
    for y in 0..LINES {
        for x in 0..VISIBLE_WIDTH {
            let want = expected.screen.value(x, y);
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb_of(want) {
                pdiff += 1;
                first.get_or_insert((x, y, want, got));
            }
        }
    }
    ok &= pdiff == 0;
    // Registres de couleur : dernières écritures de $1000 et $1800 (bits
    // des couleurs ; bit 6 de $1000 = moteur, bit 7 = autre usage).
    let regs = std::fs::read_to_string(out.join("registres.txt")).unwrap_or_default();
    let last = |a: &str| {
        regs.lines()
            .filter(|l| l.split_whitespace().nth(1) == Some(a))
            .filter_map(|l| u8::from_str_radix(l.split_whitespace().nth(2)?, 16).ok())
            .next_back()
    };
    let (w1000, w1800) = registers(codes);
    let (g1000, g1800) = (last("1000"), last("1800"));
    let regs_ok = g1000.map(|v| v & 0x3F) == Some(w1000 & 0x3F)
        && g1800.map(|v| v & 0x7F) == Some(w1800 & 0x7F);
    ok &= regs_ok;
    // HERE après chargement = fin calculée.
    let ram = std::fs::read(out.join("ram.bin")).map_err(|e| e.to_string())?;
    let at = usize::from(HERE_AT);
    let here = usize::from(u16::from_le_bytes([ram[at], ram[at + 1]]));
    ok &= here == end;
    // Mots du programme présents dans le dictionnaire relevé.
    let dict = std::fs::read_to_string(out.join("dictionnaire.txt")).unwrap_or_default();
    let names: HashSet<&str> = dict
        .lines()
        .filter_map(|l| l.splitn(3, ' ').nth(2))
        .collect();
    let mut missing: Vec<&String> = used
        .iter()
        .filter(|w| !names.contains(w.as_str()))
        .collect();
    missing.sort();
    ok &= missing.is_empty();
    lines.push(format!(
        "  MAME {driver} : vidéo {vdiff} octet(s) différent(s) sur {n}, capture {pdiff} pixel(s) différent(s) ; $1000 = {}, $1800 = {} (attendu ${w1000:02X}/${w1800:02X}) ; HERE = ${here:04X} (calculé ${end:04X}) ; mots de la ROM absents : {} ; {} mots au dictionnaire ; fin à {done} s émulées ({:.0} s)",
        g1000.map_or("?".into(), |v| format!("${v:02X}")),
        g1800.map_or("?".into(), |v| format!("${v:02X}")),
        if missing.is_empty() { "aucun".into() } else { format!("{missing:?}") },
        names.len(),
        start.elapsed().as_secs_f64()
    ));
    if let Some(f) = first {
        lines.push(format!("  premier écart (x, y, registre, RGB) : {f:?}"));
    }
    Ok(Measured { ok, lines })
}

/// Sprites du plus grand programme admis : frames 64×60 puis 8×8 tant que
/// le programme tient (frames toutes différentes).
fn largest(codes: &[u32]) -> Result<Project, String> {
    let big = |k: i32| -> Pixels { Box::new(move |x, y| Some(((x / 4 + y / 3 + k) % 4) as u32)) };
    let small =
        |k: i32| -> Pixels { Box::new(move |x, y| (x != y).then_some(((x + y + k) % 4) as u32)) };
    let fits = |nb: usize, ns: usize| -> Result<bool, String> {
        let sprites = vec![
            (
                "grand",
                Size::new(64, 60),
                (0..nb as i32).map(big).collect(),
            ),
            (
                "petit",
                Size::new(8, 8),
                (0..ns as i32).map(small).collect(),
            ),
        ];
        let p = project(codes, sprites)?;
        let data = sprite_data(&p)?;
        let r = program(&Params {
            title: &p.name,
            sprites: &data,
            codes: [codes[0], codes[1], codes[2], codes[3]],
            slots: 1,
            example: Some(example_plan(64, 60, 1)),
        });
        Ok(r.is_ok())
    };
    let mut nb = 1;
    while fits(nb + 1, 1)? {
        nb += 1;
    }
    let mut ns = 1;
    while fits(nb, ns + 1)? {
        ns += 1;
    }
    project(
        codes,
        vec![
            (
                "grand",
                Size::new(64, 60),
                (0..nb as i32).map(big).collect(),
            ),
            (
                "petit",
                Size::new(8, 8),
                (0..ns as i32).map(small).collect(),
            ),
        ],
    )
}

/// Projet du manuel utilisateur : `examples/spectrum-perso.rsprite`
/// converti pour l'Hector avec réparation (comme `sprite-cli convert
/// --repair`).
fn manual_project() -> Result<Project, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/spectrum-perso.rsprite");
    let zx = sprite_formats::load_project(&path).map_err(|e| e.to_string())?;
    let c = sprite_hardware::convert::convert_project(
        &zx,
        "hector",
        "sw-hr",
        sprite_hardware::convert::ConversionOptions {
            repair_blocks: true,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(c.project)
}

/// Cible `hector-forth`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("hector-forth")?;
    if let Ok(probe) = std::env::var("HECTOR_FORTH_PROBE") {
        return probe_run(&roms, &dir, &probe);
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; menu « 1 FORTH » ; cassette .for relancée à chaque écran (moteur) ou texte .fth tapé",
        roms.display()
    )];
    let px = |f: fn(i32, i32) -> Option<u32>| -> Pixels { Box::new(f) };
    let all: &[&str] = &["hec2hrx", "hec2mx40", "hec2mx80"];
    let cases = vec![
        Case {
            tag: "cassette",
            title: "cas 1 : 16×16 (2 frames) et 13×9, palette par défaut, quatre décalages, tampons, bords et refus ; cassette".into(),
            project: project(
                &[],
                vec![
                    ("a", Size::new(16, 16), vec![px(case1), Box::new(|x, y| case1(15 - x, y))]),
                    ("b", Size::new(13, 9), vec![px(case2)]),
                ],
            )?,
            options: vec!["fonds=2".into()],
            load: Load::Tape,
            run: Run::Ops(vec![
                Op::Draw(4, 6, 0, 0, 255),
                Op::Draw(25, 6, 0, 0, 255),
                Op::Draw(46, 6, 0, 1, 255),
                Op::Draw(67, 6, 0, 1, 255),
                Op::Draw(30, 40, 0, 1, 0),
                Op::Draw(37, 45, 1, 0, 1),
                Op::Restore(1),
                Op::Draw(41, 47, 1, 0, 1),
                Op::Draw(100, 40, 0, 0, 0),
                Op::Restore(0),
                Op::Draw(240, 212, 0, 1, 255),
                Op::Draw(0, 219, 1, 0, 255),
                Op::Draw(241, 100, 0, 0, 255),
                Op::Draw(120, 213, 0, 0, 255),
                Op::Draw(-1, 100, 0, 0, 255),
                Op::Draw(100, -1, 0, 0, 255),
                Op::Draw(150, 100, 2, 0, 255),
                Op::Draw(150, 100, 1, 1, 255),
                Op::Draw(150, 100, 0, 2, 255),
            ]),
            drivers: all,
        },
        Case {
            tag: "demi-teinte",
            title: "cas 2 : 13×9 (3 frames), palette bleu, noir, magenta demi-teinte, cyan ; texte tapé (HRX) et cassette (MX40c)".into(),
            project: project(
                &[4, 0, 13, 6],
                vec![(
                    "b",
                    Size::new(13, 9),
                    vec![
                        px(case2),
                        Box::new(|x, y| case2(12 - x, y)),
                        Box::new(|x, y| case2(x, 8 - y)),
                    ],
                )],
            )?,
            options: vec!["fonds=1".into()],
            load: Load::Typed,
            run: Run::Ops(vec![
                Op::Draw(9, 9, 0, 0, 255),
                Op::Draw(30, 9, 0, 1, 255),
                Op::Draw(51, 9, 0, 2, 255),
                Op::Draw(73, 20, 0, 2, 0),
                Op::Restore(0),
                Op::Draw(74, 21, 0, 1, 0),
                Op::Draw(231, 219, 0, 0, 255),
                Op::Draw(243, 30, 0, 0, 255),
                Op::Draw(244, 30, 0, 0, 255),
            ]),
            drivers: &["hec2hrx"],
        },
        Case {
            tag: "demi-teinte-mx",
            title: "cas 2 bis : même programme, cassette".into(),
            project: project(
                &[4, 0, 13, 6],
                vec![(
                    "b",
                    Size::new(13, 9),
                    vec![
                        px(case2),
                        Box::new(|x, y| case2(12 - x, y)),
                        Box::new(|x, y| case2(x, 8 - y)),
                    ],
                )],
            )?,
            options: vec!["fonds=1".into()],
            load: Load::Tape,
            run: Run::Ops(vec![
                Op::Draw(9, 9, 0, 0, 255),
                Op::Draw(30, 9, 0, 1, 255),
                Op::Draw(51, 9, 0, 2, 255),
                Op::Draw(73, 20, 0, 2, 0),
                Op::Restore(0),
                Op::Draw(74, 21, 0, 1, 0),
                Op::Draw(231, 219, 0, 0, 255),
                Op::Draw(243, 30, 0, 0, 255),
                Op::Draw(244, 30, 0, 0, 255),
            ]),
            drivers: &["hec2mx40"],
        },
        Case {
            tag: "demo",
            title: "cas 3 : programme d'exemple DEMO (copies fixes et animation de 2 frames)".into(),
            project: project(
                &[],
                vec![(
                    "a",
                    Size::new(16, 16),
                    vec![px(case1), Box::new(|x, y| case1(15 - x, y))],
                )],
            )?,
            options: vec![],
            load: Load::Tape,
            run: Run::Demo,
            drivers: &["hec2hrx", "hec2mx80"],
        },
        Case {
            tag: "memoire",
            title: "cas 4 : plus grand programme admis (frames 64×60 et 8×8 jusqu'à la limite), données au-delà de $C000".into(),
            project: largest(&[0, 2, 11, 7])?,
            options: vec![],
            load: Load::Tape,
            run: Run::Ops(Vec::new()),
            drivers: &["hec2hrx"],
        },
        Case {
            tag: "manuel",
            title: "manuel utilisateur : examples/spectrum-perso.rsprite converti pour l'Hector (réparé), cassette exportée telle quelle, options par défaut, DEMO".into(),
            project: manual_project()?,
            options: vec![],
            load: Load::Tape,
            run: Run::Demo,
            drivers: &["hec2hrx"],
        },
    ];
    let mut ok = true;
    for mut case in cases {
        details.push(format!("— {} —", case.title));
        let d = dir.join(case.tag);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let mut options: Vec<&str> = case.options.iter().map(String::as_str).collect();
        options.push("exemple=oui");
        let opts = ExportOptions::parse(options).map_err(|e| e.to_string())?;
        let p = &case.project;
        let files = run_export_with(p, "hector-forth", &ExportScope::Project, &opts)
            .map_err(|e| e.to_string())?;
        for f in &files {
            std::fs::write(d.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
        }
        let named = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .map(|f| d.join(&f.name))
                .ok_or_else(|| format!("{} : fichier {ext} absent", case.tag))
        };
        let text = std::fs::read_to_string(named(".fth")?).map_err(|e| e.to_string())?;
        let tape = named(".for")?;
        let data = sprite_data(p)?;
        let slots = opts.number("fonds", 1, 0..=16).map_err(|e| e.to_string())? as u8;
        let codes = p.palettes[0].entries.clone();
        let code = |i: usize| codes.get(i).map_or(0, |c| c.0);
        let first = data[0].size;
        let ex: Example = example_plan(first.width, first.height, slots);
        let g = program(&Params {
            title: &p.name,
            sprites: &data,
            codes: [code(0), code(1), code(2), code(3)],
            slots,
            example: Some(ex.clone()),
        })
        .map_err(|e| e.to_string())?;
        if g.text != text {
            return Err(format!("{} : export et générateur diffèrent", case.tag));
        }
        // Cas 4 : dernière frame de chaque sprite (données en haut du
        // dictionnaire, au-delà de $C000).
        if case.tag == "memoire" {
            let nb = data[0].frames.len() as i32;
            let ns = data[1].frames.len() as i32;
            case.run = Run::Ops(vec![
                Op::Draw(3, 2, 0, nb - 1, 0),
                Op::Draw(70, 2, 0, 0, 255),
                Op::Draw(150, 70, 1, ns - 1, 255),
                Op::Draw(161, 70, 1, 0, 255),
                Op::Draw(140, 150, 0, nb - 2, 255),
                Op::Restore(0),
            ]);
            let head = text.split("\nH, ").next().unwrap_or_default();
            let fd = DICT_START
                + sprite_formats::forth::hector::dictionary_bytes(head)
                    .map_err(|e| e.to_string())?;
            details.push(format!(
                "  {nb} frame(s) 64×60 et {ns} frame(s) 8×8 : données de ${fd:04X} à ${:04X}, dictionnaire jusqu'à ${:04X}, {} octet(s) libres avant la fin admise ${:04X} (FIRST ${FIRST:04X} − {MARGIN})",
                fd + g.memory.data,
                g.memory.end,
                g.memory.limit - g.memory.end,
                g.memory.limit
            ));
        }
        let mut model = Model::new(&data, slots);
        match &case.run {
            Run::Ops(ops) => {
                for op in ops {
                    match *op {
                        Op::Draw(x, y, s, f, t) => {
                            model.affiche(x, y, s, f, t);
                        }
                        Op::Restore(t) => model.restaure(t),
                    }
                }
            }
            Run::Demo => model.demo(&ex, data[0].frames.len()),
        }
        if model.screen == Model::new(&data, slots).screen {
            return Err(format!("{} : écran attendu égal au fond", case.tag));
        }
        let (r1000, r1800) = registers(&codes);
        details.push(format!(
            "  {} écran(s) de cassette, {} ligne(s) de texte, dictionnaire de {} octets (données {}, tampons {}, mots {}) ; $1000 = ${r1000:02X}, $1800 = ${r1800:02X}",
            g.screens.len(),
            text.lines().count(),
            g.memory.end - DICT_START,
            g.memory.data,
            g.memory.buffers,
            g.memory.code
        ));
        let used = rom_words(&text);
        for driver in case.drivers {
            let m = run_case(
                &roms,
                &d,
                &case,
                driver,
                &text,
                &tape,
                &model,
                &codes,
                g.memory.end,
                &used,
            )?;
            ok &= m.ok;
            details.extend(m.lines);
        }
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "hector-forth",
        ok,
        details,
    })
}

/// Mode sonde (mise au point) : texte `HECTOR_FORTH_PROBE` tapé dans
/// `HECTOR_FORTH_DRIVER` (défaut `hec2hrx`), cassette `HECTOR_FORTH_CASS`.
fn probe_run(roms: &Path, dir: &Path, probe: &str) -> Result<Outcome, String> {
    let text = std::fs::read_to_string(probe).map_err(|e| e.to_string())?;
    let driver = std::env::var("HECTOR_FORTH_DRIVER").unwrap_or_else(|_| "hec2hrx".into());
    let cass = std::env::var("HECTOR_FORTH_CASS").ok();
    let out = dir.join("sonde");
    let mut env = Vec::new();
    for (var, key) in [
        ("HECTOR_FORTH_MARK", "HF_MARK"),
        ("HECTOR_FORTH_AFTER", "HF_AFTER"),
        ("HECTOR_FORTH_LIMIT", "HF_LIMIT"),
        ("HECTOR_FORTH_CR", "HF_CR"),
        ("HECTOR_FORTH_KEY", "HF_KEY"),
        ("HECTOR_FORTH_MOTOR", "HF_MOTOR"),
        ("HECTOR_FORTH_STABLE", "HF_STABLE"),
    ] {
        if let Ok(v) = std::env::var(var) {
            env.push((key, v));
        }
    }
    launch(
        roms,
        &out,
        &driver,
        &text,
        cass.as_deref().map(Path::new),
        &env,
    )?;
    Ok(Outcome {
        name: "hector-forth",
        ok: true,
        details: vec![format!("sonde : {}", out.display())],
    })
}
