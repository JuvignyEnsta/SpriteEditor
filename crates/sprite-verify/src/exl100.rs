//! Vérification Exelvision EXL 100 (ADR-096) dans **MAME** 0.264 sans
//! fenêtre (pilote `exl100`, marqué « non fonctionnel » par MAME), ROM
//! (`exl100.zip`) et cartouche ExelBASIC (`EXELBAS.ROM`) de l'utilisateur
//! lues en place, rien n'est extrait ni copié.
//!
//! Déroulement de chaque cas : démarrage d'ExelBASIC ; à 4 s, le script Lua
//! écrit les octets de `exemple.bin` (export `exl100-asm` ou mêmes
//! générateurs à des positions choisies) en `>C500` de la RAM du TMS7020 —
//! **le chargement réel n'est pas émulé**, il viendra avec l'export
//! BASIC ; puis il frappe `CALL EXEC(50432)` touche par touche (matrice du
//! clavier de `exelv.cpp`, `natkeyboard` étant peu fiable sur ce pilote).
//! Quand le programme tourne dans sa boucle finale, le script relit la RAM
//! (code inchangé, table `RESULT`) et la page graphique en VRAM, fait
//! désassembler le code par le
//! débogueur de MAME (`-debug -debugger none`, commande `dasm`) et capture
//! l'écran.
//!
//! Contrôles : listage de MAME identique, instruction par instruction, à
//! [`sprite_formats::tms7000::Program::mame_listing`] (décodeur
//! indépendant de l'encodeur interne) ; RAM identique au binaire ; résultats
//! des appels (0 dessiné, 1 refusé) identiques à
//! [`sprite_formats::native::exl100::Screen::draw`] ; page graphique relue
//! (30 500 octets) identique octet à octet au modèle ; capture de 336 × 252
//! identique pixel à pixel au modèle (`Screen::image`, marges comprises).
//!
//! Mode sonde (mise au point) : `EXL100_PROBE` = script Lua lancé tel quel,
//! `EXL100_CART` = cartouche (défaut : `EXELBAS.ROM` du répertoire des ROM),
//! `EXL100_EXTRA` = arguments de MAME ajoutés.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::exl100::{Example, example_binary, example_program};
use sprite_formats::export::{EXL100_BORDER, ExportScope, exl100_example_positions, run_export};
use sprite_formats::native::exl100::{IMAGE_HEIGHT, IMAGE_WIDTH, ORG, PAGE, Screen, encode_frame};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::exl100::PAGE_BYTES;
use sprite_hardware::profiles::exl100::PALETTE;
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Points de chaque ligne recopiés une colonne à droite par MAME 0.264
/// (voir [`compare`]).
const MAME_SHIFTED: u32 = 168;

/// Touches frappées : `CALL EXEC(50432)` puis Entrée (`SHIFT` frappé seul
/// avant `5` donne `(`, avant `#` donne `)` sur le clavier de l'EXL 100
/// émulé).
const KEYS: &str = "C A L L SP E X E C SHIFT 5 5 0 4 3 2 SHIFT # ENTER";

/// Script Lua de pilotage (MAME 0.264). `@BIN@` : binaire à écrire en
/// `>C500` ; `@LEN@` : sa taille ; `@LOOP@` : adresse de la boucle finale ;
/// `@DUMP@`, `@DASM@`, `@VRAM@` : fichiers de la RAM relue, du
/// désassemblage et de la page graphique relue (`@PAGELEN@` octets depuis
/// l'adresse VRAM `@PAGE@`) ;
/// `@KEYS@` : touches.
const RUN_LUA: &str = r##"-- sprite-verify : EXL 100, CALL EXEC.
S = S or { step = 0, i = 1, phase = 0, n = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local KEYS = {
  Z={0,0x01}, E={0,0x20}, [" "]={0,0x40},
  X={1,0x04}, R={1,0x20},
  V={2,0x04}, ["1"]={2,0x10}, ["6"]={2,0x20}, ["8"]={2,0x40}, ["0"]={2,0x80},
  A={3,0x01}, C={3,0x04}, ["2"]={3,0x10}, ["3"]={3,0x20}, ["9"]={3,0x40}, ["#"]={3,0x80},
  SHIFT={4,0x01}, O={4,0x02}, H={4,0x04}, T={4,0x10}, M={4,0x20}, N={4,0x40}, G={4,0x80},
  S={5,0x01}, U={5,0x02}, K={5,0x04}, Y={5,0x10}, B={5,0x40}, D={5,0x80},
  W={6,0x01}, P={6,0x02}, J={6,0x04}, ["4"]={6,0x10}, ["7"]={6,0x20}, F={6,0x80},
  Q={7,0x01}, I={7,0x02}, L={7,0x04}, ENTER={7,0x08}, ["5"]={7,0x10},
}
local SEQ = {}
for w in string.gmatch("@KEYS@", "%S+") do
  if w == "SP" then w = " " end
  SEQ[#SEQ + 1] = w
end
local function field(k)
  local d = KEYS[k]
  return manager.machine.ioport.ports[":X" .. d[1]]:field(d[2])
end
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if S.step == 0 and t >= 4 then
    local f = io.open("@BIN@", "rb")
    local data = f:read("a")
    f:close()
    for i = 1, #data do mem:write_u8(0xC500 + i - 1, string.byte(data, i)) end
    S.step = 1; S.t = t
  elseif S.step == 1 then
    if S.i > #SEQ then S.step = 2; S.t = t
    elseif S.phase == 0 then field(SEQ[S.i]):set_value(1); S.phase = 1; S.t = t
    elseif S.phase == 1 and t >= S.t + 0.15 then field(SEQ[S.i]):clear_value(); S.phase = 2; S.t = t
    elseif S.phase == 2 and t >= S.t + 0.25 then S.phase = 0; S.i = S.i + 1 end
  elseif S.step == 2 then
    local pc = cpu.state["PC"].value
    if pc == @LOOP@ then S.n = S.n + 1 else S.n = 0 end
    if S.n >= 10 or t > S.t + 120 then
      local f = io.open("@DUMP@", "wb")
      for a = 0xC500, 0xC500 + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
      f:close()
      local vram = manager.machine.devices[":tms3556"].spaces["videoram"]
      f = io.open("@VRAM@", "wb")
      for a = @PAGE@, @PAGE@ + @PAGELEN@ - 1 do f:write(string.char(vram:read_u8(a))) end
      f:close()
      manager.machine.debugger:command("dasm @DASM@,C500,@LEN@")
      print(string.format("fin : t = %.1f s, PC = %04X, boucle finale = %s", t, pc, tostring(S.n >= 10)))
      manager.machine.video:snapshot()
      manager.machine:exit()
    end
  end
end)
"##;

/// Répertoire des ROM (lues en place) : variable `EXL100_ROMPATH`, sinon
/// `~/Emulations/Exelvision` ; il doit contenir `exl100.zip` et
/// `EXELBAS.ROM`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("EXL100_ROMPATH") {
        Ok(d) => PathBuf::from(d),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Exelvision"),
    };
    for f in ["exl100.zip", "EXELBAS.ROM"] {
        if !dir.join(f).is_file() {
            return Err(format!(
                "ROM introuvables : {} doit contenir {f} (pilote MAME exl100, cartouche ExelBASIC)",
                dir.display()
            ));
        }
    }
    Ok(dir)
}

/// Projet EXL 100 d'un sprite `size`, pixels `paint(x, y)` (couleur 0 à 7,
/// `None` = transparent) ; erreur s'il n'est pas conforme.
pub(crate) fn project(
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("exl100", "sw-graphic").ok_or("profil exl100 absent")?;
    let mut p = Project::new(
        "EXL100",
        "exl100",
        "sw-graphic",
        default_palette(mode),
        size,
        0,
    )
    .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        let ink = paint(pt.x, pt.y).map_or(Ink::Erase, Ink::Color);
        f.paint(pt, ink, Transparency::Mask);
    }
    let report = sprite_hardware::validate::validate_project(&p);
    if report.has_errors() {
        return Err(format!(
            "projet de test non conforme : {:?}",
            report.diagnostics
        ));
    }
    Ok(p)
}

pub(crate) fn frame_bytes(p: &Project) -> Result<Vec<u8>, String> {
    let (_, mode) = find_mode("exl100", "sw-graphic").ok_or("profil exl100 absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    encode_frame(&cc, &sprite.animations[0].frames[0]).map_err(|e| e.to_string())
}

/// Fond du programme d'exemple : groupe `g` de la ligne `y` de couleur
/// `(g + y / 8 + décalage) mod 8`.
fn background(e: &Example<'_>) -> Screen {
    let shift = u32::from(e.pattern);
    Screen::filled(e.border, move |g, y| ((g + y / 8 + shift) % 8) as u8)
}

/// Page attendue et résultats attendus des appels, calculés deux fois
/// (modèle de la mémoire de page et peinture directe) ; erreur si les deux
/// diffèrent.
pub(crate) fn expected(p: &Project, e: &Example<'_>) -> Result<(Screen, Vec<u8>), String> {
    let bytes = frame_bytes(p)?;
    let frame = &p.sheets[0].sprites[0].animations[0].frames[0];
    let size = frame.size();
    let mut screen = background(e);
    let mut direct = screen.clone();
    let mut results = Vec::new();
    for &(c, y) in e.positions {
        let (c, y) = (u32::from(c), u32::from(y));
        let drawn = screen.draw(&bytes, c, y).map_err(|e| e.to_string())?;
        let accepted = c + size.width.div_ceil(8) <= 40 && y + size.height <= 250;
        if drawn != accepted {
            return Err(format!("position ({c}, {y}) : modèle et règle diffèrent"));
        }
        results.push(u8::from(!accepted));
        if !accepted {
            continue;
        }
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                let v = frame.pixels.get(pt).ok_or("pixel hors du sprite")?;
                let (x, yy) = (8 * c + pt.x as u32, y + pt.y as u32);
                let at = (yy * 122 + 3 * (x / 8)) as usize;
                let bit = 7 - x % 8;
                for (k, plane) in [4u32, 2, 1].iter().enumerate() {
                    let b = &mut direct.page[at + k];
                    *b = (*b & !(1 << bit)) | (u8::from(v & plane != 0) << bit);
                }
            }
        }
    }
    if screen != direct {
        return Err("modèle et peinture directe diffèrent".into());
    }
    Ok((screen, results))
}

/// Compare la capture `png` à l'image attendue (codes). Retourne le nombre
/// de pixels différents et le premier écart.
///
/// MAME 0.264 altère chaque ligne : après l'avoir tracée,
/// `tms3556_device::draw_line` appelle `memmove(ln2, ln, TOTAL_WIDTH)` avec
/// `ln2 = &bmp.pix(line, 1)` — la colonne 1 de la **même** ligne, et non la
/// ligne suivante (« doublement » des lignes non entrelacées) — et une
/// longueur comptée en **octets** pour des points de 16 bits : seuls les
/// 168 premiers points (336 octets) sont recopiés une colonne à droite. Le
/// point `x` de la capture est donc le point `x − 1` de l'image du TMS3556
/// pour `1 ≤ x ≤ 168`, le point `x` ailleurs (le point 168 de l'image
/// disparaît). La comparaison applique exactement cette transformation et
/// rien d'autre.
pub(crate) fn compare(png: &Path, image: &[u8]) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (IMAGE_WIDTH, IMAGE_HEIGHT) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {IMAGE_WIDTH}×{IMAGE_HEIGHT}",
            img.size.width, img.size.height
        ));
    }
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..IMAGE_HEIGHT {
        for x in 0..IMAGE_WIDTH {
            let src = if (1..=MAME_SHIFTED).contains(&x) {
                x - 1
            } else {
                x
            };
            let want = image[(y * IMAGE_WIDTH + src) as usize];
            let rgb = PALETTE
                .iter()
                .find(|p| p.code == u32::from(want))
                .map(|p| (p.rgb.r, p.rgb.g, p.rgb.b));
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb {
                mismatches += 1;
                first.get_or_insert_with(|| {
                    format!("({x}, {y}) : code {want} attendu, RVB capturé {got:?}")
                });
            }
        }
    }
    Ok((mismatches, first))
}

/// Compare le désassemblage de MAME (`dasm`) au listage attendu ; retourne
/// (instructions comparées, premier écart).
pub(crate) fn compare_dasm(dasm: &str, want: &[(u16, String)]) -> (usize, Option<String>) {
    // Ligne de MAME : « C500: 06        DINT » (adresse, octets, texte).
    let mut got = std::collections::HashMap::new();
    for line in dasm.lines() {
        let Some((addr, rest)) = line.split_once(": ") else {
            continue;
        };
        let Ok(addr) = u16::from_str_radix(addr.trim(), 16) else {
            continue;
        };
        // Les octets (4 au plus, « XX ») précèdent le texte ; MAME règle la
        // largeur de leur colonne sur la plus longue instruction de la
        // plage : ils sont donc reconnus un à un (aucun mnémonique du
        // TMS7000 n'est un nombre hexadécimal de deux chiffres).
        let mut words = rest.split_whitespace().peekable();
        for _ in 0..4 {
            if words
                .next_if(|w| w.len() == 2 && w.chars().all(|c| c.is_ascii_hexdigit()))
                .is_none()
            {
                break;
            }
        }
        let text = words.collect::<Vec<_>>().join(" ");
        got.insert(addr, text);
    }
    let mut n = 0;
    for (addr, text) in want {
        match got.get(addr) {
            Some(t) if t == text => n += 1,
            other => {
                return (
                    n,
                    Some(format!(
                        ">{addr:04X} : « {text} » attendu, MAME : {}",
                        other.map_or("rien".to_owned(), |t| format!("« {t} »"))
                    )),
                );
            }
        }
    }
    (n, None)
}

/// Une exécution : lance le binaire `bin` de `dir` et compare ; retourne
/// (succès, lignes du rapport).
fn run_case(
    dir: &Path,
    roms: &Path,
    p: &Project,
    e: &Example<'_>,
    bin: &[u8],
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join("mame");
    // Exécution précédente éventuelle : à refaire.
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let abs = |f: &str| std::path::absolute(run.join(f)).map_err(|e| e.to_string());
    let (bin_path, dump, dasm) = (abs("exemple.bin")?, abs("memoire.bin")?, abs("dasm.txt")?);
    let vram = abs("page.bin")?;
    std::fs::write(&bin_path, bin).map_err(|e| e.to_string())?;
    let frame = frame_bytes(p)?;
    let program = example_program(e, &frame).map_err(|e| e.to_string())?;
    let stop = program
        .address_of("ARRET")
        .ok_or("étiquette ARRET absente")?;
    let result_at = program
        .address_of("RESULT")
        .ok_or("étiquette RESULT absente")?;
    let lua = RUN_LUA
        .replace("@BIN@", &bin_path.display().to_string())
        .replace("@LEN@", &bin.len().to_string())
        .replace("@LOOP@", &format!("0x{stop:04X}"))
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@DASM@", &dasm.display().to_string())
        .replace("@VRAM@", &vram.display().to_string())
        .replace("@PAGELEN@", &PAGE_BYTES.to_string())
        .replace("@PAGE@", &format!("0x{PAGE:04X}"))
        .replace("@KEYS@", KEYS);
    let cart = roms.join("EXELBAS.ROM").display().to_string();
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(
        &run,
        roms,
        "exl100",
        &lua,
        None,
        &["-cart", &cart, "-debug", "-debugger", "none"],
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let fin = text
        .lines()
        .find(|l| l.starts_with("fin"))
        .unwrap_or("fin : absente")
        .to_owned();
    let (screen, results) = expected(p, e)?;
    let image = screen.image();
    let page = std::fs::read(&vram).unwrap_or_default();
    let page_diff = if page.len() == screen.page.len() {
        page.iter()
            .zip(&screen.page)
            .filter(|(a, b)| a != b)
            .count()
    } else {
        usize::MAX
    };
    let memory = std::fs::read(&dump).unwrap_or_default();
    let r0 = usize::from(result_at - ORG);
    let got_results = memory.get(r0..r0 + results.len()).unwrap_or_default();
    let mut patched = bin.to_vec();
    patched[r0..r0 + results.len()].copy_from_slice(&results);
    let ram_ok = memory == patched;
    let listing = program.mame_listing().map_err(|e| e.to_string())?;
    let (checked, dasm_diff) = compare_dasm(
        &std::fs::read_to_string(&dasm).unwrap_or_default(),
        &listing,
    );
    let (mismatches, first) = compare(&run.join("snap/exl100/0000.png"), &image)
        .map_err(|e| format!("{e} ({status})"))?;
    let mut lines = vec![
        format!(
            "  désassemblage de MAME : {checked}/{} instructions identiques au listage de l'encodeur",
            listing.len()
        ),
        format!(
            "  résultats des appels : {got_results:?} (attendus {results:?}) ; RAM >C500 relue {}",
            if ram_ok {
                "identique au binaire (hors RESULT)"
            } else {
                "DIFFÉRENTE du binaire"
            }
        ),
        format!(
            "  page graphique relue en VRAM (>{PAGE:04X}, {PAGE_BYTES} octets) ↔ modèle : {}",
            if page_diff == usize::MAX {
                "ILLISIBLE".to_owned()
            } else {
                format!("{page_diff} octet(s) différent(s)")
            }
        ),
        format!(
            "  capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
            start.elapsed().as_secs_f64()
        ),
    ];
    if let Some(d) = &dasm_diff {
        lines.push(format!("  premier écart du désassemblage : {d}"));
    }
    if let Some(f) = first {
        lines.push(format!("  premier écart : {f}"));
    }
    let good = mismatches == 0
        && page_diff == 0
        && ram_ok
        && dasm_diff.is_none()
        && got_results == results.as_slice()
        && fin.contains("boucle finale = true");
    Ok((good, lines))
}

/// Sprite 16×16 : cadre blanc, bandes des 8 couleurs, trous.
fn case_colours(x: i32, y: i32) -> Option<u32> {
    if x == 0 || y == 0 || x == 15 || y == 15 {
        Some(7)
    } else if (x + y) % 5 == 0 {
        None
    } else {
        Some(((x + 2 * y) % 8) as u32)
    }
}

/// Sprite 13×9 (largeur impaire : 3 points inutilisés dans le 2ᵉ groupe).
fn case_odd(x: i32, y: i32) -> Option<u32> {
    if (x * y) % 4 == 3 {
        None
    } else {
        Some(((x + y) % 8) as u32)
    }
}

/// Une ligne de 320 points : les 8 couleurs par 40 points, un trou tous
/// les 7 points.
fn case_full_width(x: i32, _: i32) -> Option<u32> {
    if x % 7 == 6 {
        None
    } else {
        Some((x / 40) as u32 % 8)
    }
}

/// Sprite 48×16 (6 groupes, 388 octets) : damier de couleurs.
fn case_large(x: i32, y: i32) -> Option<u32> {
    if (x / 4 + y / 4) % 3 == 2 {
        None
    } else {
        Some(((x / 6 + y / 2) % 8) as u32)
    }
}

/// Un cas : étiquette, titre, projet, positions choisies (`None` : export),
/// marge et décalage du motif.
pub(crate) struct Case {
    pub(crate) tag: &'static str,
    pub(crate) title: String,
    pub(crate) project: Project,
    pub(crate) custom: Option<Vec<(u8, u8)>>,
    pub(crate) border: u8,
    pub(crate) pattern: u8,
}

pub(crate) fn cases() -> Result<Vec<Case>, String> {
    Ok(vec![
        Case {
            tag: "export-16x16",
            title: "16×16, 8 couleurs et trous, programme de l'export exl100-asm".into(),
            project: project(Size::new(16, 16), case_colours)?,
            custom: None,
            border: EXL100_BORDER,
            pattern: 0,
        },
        Case {
            tag: "bords-13x9",
            title: "13×9 aux bords : (0, 0), (38, 241) acceptés ; (39, 0), (0, 242) refusés ; marge magenta, motif décalé".into(),
            project: project(Size::new(13, 9), case_odd)?,
            custom: Some(vec![(0, 0), (38, 241), (39, 0), (0, 242)]),
            border: 5,
            pattern: 3,
        },
        Case {
            tag: "largeur-320",
            title: "320×1 (40 groupes) : lignes 0, 125 et 249 ; colonne 1 refusée ; marge verte".into(),
            project: project(Size::new(320, 1), case_full_width)?,
            custom: Some(vec![(0, 0), (0, 125), (0, 249), (1, 10)]),
            border: 2,
            pattern: 5,
        },
        Case {
            tag: "grand-48x16",
            title: "48×16 (388 octets, près de la limite de la RAM libre)".into(),
            project: project(Size::new(48, 16), case_large)?,
            custom: Some(vec![(17, 117)]),
            border: 4,
            pattern: 1,
        },
    ])
}

/// Programme de l'export `exl100-asm` (fichiers écrits dans `dir`).
pub(crate) fn build_export(dir: &Path, p: &Project) -> Result<Vec<u8>, String> {
    let files = run_export(p, "exl100-asm", &ExportScope::Project).map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    files
        .into_iter()
        .find(|f| f.name == "exemple.bin")
        .map(|f| f.bytes)
        .ok_or_else(|| "pas de programme d'exemple (frame trop grande)".into())
}

/// Mode sonde : script Lua `EXL100_PROBE` lancé tel quel.
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let cart = std::env::var("EXL100_CART")
        .map(PathBuf::from)
        .unwrap_or_else(|_| roms.join("EXELBAS.ROM"));
    let cart = cart.to_string_lossy().into_owned();
    let out = dir.join("sonde");
    let extra_env = std::env::var("EXL100_EXTRA").unwrap_or_default();
    let mut extra = vec!["-cart", cart.as_str()];
    extra.extend(extra_env.split_whitespace());
    let status = crate::dragon::launch(&out, roms, "exl100", &lua, None, &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    Ok(Outcome {
        name: "exl100",
        ok: true,
        details,
    })
}

/// Cible `exl100`.
pub fn run() -> Result<Outcome, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = work_dir("exl100")?;
    if let Ok(lua) = std::env::var("EXL100_PROBE") {
        return probe(&roms, &dir, &lua);
    }
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version} (pilote exl100 « non fonctionnel »), ROM et cartouche ExelBASIC lues en place dans {} ; binaire écrit en >C500 par le script, CALL EXEC(50432) frappé au clavier",
        roms.display()
    )];
    let mut ok = true;
    for case in cases()? {
        details.push(format!("— {} —", case.title));
        let d = dir.join(case.tag);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let s = case.project.sheets[0].sprites[0].size;
        let (positions, bin) = match case.custom {
            Some(pos) => {
                let e = Example {
                    border: case.border,
                    pattern: case.pattern,
                    positions: &pos,
                };
                let bin =
                    example_binary(&e, &frame_bytes(&case.project)?).map_err(|e| e.to_string())?;
                (pos, bin)
            }
            None => (
                exl100_example_positions(s.width, s.height),
                build_export(&d, &case.project)?,
            ),
        };
        let e = Example {
            border: case.border,
            pattern: case.pattern,
            positions: &positions,
        };
        if example_binary(&e, &frame_bytes(&case.project)?).map_err(|e| e.to_string())? != bin {
            return Err(format!(
                "{} : binaire différent de celui des générateurs",
                case.tag
            ));
        }
        details.push(format!(
            "  positions (colonne de groupe, ligne) {positions:?} ; {} octets écrits en >{ORG:04X}",
            bin.len()
        ));
        let (good, lines) = run_case(&d, &roms, &case.project, &e, &bin)?;
        ok &= good;
        details.extend(lines);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "exl100",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        for case in cases().unwrap() {
            let s = case.project.sheets[0].sprites[0].size;
            let pos = case
                .custom
                .clone()
                .unwrap_or_else(|| exl100_example_positions(s.width, s.height));
            let e = Example {
                border: case.border,
                pattern: case.pattern,
                positions: &pos,
            };
            let (screen, results) = expected(&case.project, &e).unwrap();
            assert_eq!(screen.image().len(), (IMAGE_WIDTH * IMAGE_HEIGHT) as usize);
            assert_eq!(results.len(), pos.len());
            assert!(
                example_binary(&e, &frame_bytes(&case.project).unwrap()).is_ok(),
                "{}",
                case.tag
            );
        }
    }

    #[test]
    fn edge_cases_refuse_the_last_ones() {
        let c = &cases().unwrap()[1];
        let pos = c.custom.clone().unwrap();
        let e = Example {
            border: c.border,
            pattern: c.pattern,
            positions: &pos,
        };
        assert_eq!(expected(&c.project, &e).unwrap().1, [0, 0, 1, 1]);
    }

    #[test]
    fn dasm_lines_are_parsed() {
        let want = vec![
            (0xC500, "DINT".to_owned()),
            (0xC501, "MOVP %>06,P45".to_owned()),
            (0xC504, "MOVD %>C668,R16".to_owned()),
        ];
        let text = "C500: 06          DINT\nC501: A2 06 2D    MOVP %>06,P45\nC504: 88 C6 68 10 MOVD %>C668,R16\n";
        assert_eq!(compare_dasm(text, &want), (3, None));
        // Colonne plus étroite (plage sans instruction de 4 octets).
        let text = "C500: 06       DINT\nC501: A2 06 2D MOVP %>06,P45\n";
        assert_eq!(compare_dasm(text, &want[..2]), (2, None));
        let (n, d) = compare_dasm("C500: 06          EINT\n", &want);
        assert_eq!(n, 0);
        assert!(d.is_some());
    }
}
