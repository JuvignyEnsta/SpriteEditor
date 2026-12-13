//! Vérification Enterprise : `ep-linear` + routine Z80 `ep_draw_masked`
//! dans **MAME** (cible `enterprise` : pilote `ep128`, ROM `ep128.zip` ;
//! cible `enterprise-ep64` : pilote `ep64`, ROM `ep64.zip`, ROM lues sur
//! place), modes PIXEL et LPIXEL 2, 4, 16 et 256 couleurs de Nick, et mode
//! ATTRIBUTE (`ep_draw_attr`, une entrée de LPT par ligne).
//!
//! Le programme d'exemple ([`ep_example_com`], application EXOS de type 5)
//! est assemblé par sjasmplus ; un script Lua (`-autoboot_script`), piloté
//! par le temps émulé, attend le démarrage d'EXOS (6 s), met le segment de
//! la page zéro d'EXOS en page 0 (port `&B0` : `&F8` sur l'Enterprise 128,
//! `&FC` sur l'Enterprise 64), y écrit le code de l'application en
//! `&0100` (en-tête de 16 octets retiré), le relit, place `DI ; JP &0100` en
//! `&0038` et met le PC du Z80 (`:u1`) à `&0100`. Deux secondes plus tard,
//! `video:snapshot()` et sortie. Aucune fenêtre n'est nécessaire
//! (`-video none`). La vue native fait 800×280 : avec les marges 11 et 51
//! de la LPT, l'image de 256 lignes occupe x = 64–703, y = 24–279 ; un pixel
//! couvre 1, 2, 4, 8 ou 16 colonnes selon le mode.
//!
//! MAME convertit les octets de couleur par un réseau de résistances
//! (`nick.cpp`, `initialize_palette`) : niveaux de rouge et de vert 0, 33,
//! 70, 102, 153, 185, 222, 255, de bleu 0, 69, 186, 255. Chaque pixel de la
//! capture est comparé **exactement** à la couleur MAME de l'octet attendu
//! (modèle de la RAM vidéo, palette de la LPT, FIXBIAS).

use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_formats::asm::{EpExample, ep_example_com};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::enterprise::{decode_frame, decode_frame_attr, lpt_palette};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::{default_palette, expand_level};
use sprite_hardware::profiles::enterprise::{EpModel, NickDisplay, code_of_nick, fixbias, layout};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Script Lua de pilotage (MAME 0.264).
const RUN_LUA: &str = r#"-- sprite-verify : application EXOS de type 5 injectée en &0100.
local f = assert(io.open(os.getenv("EP_BIN"), "rb")); local code = f:read("*a"); f:close()
code = code:sub(17)                                   -- en-tête EXOS de 16 octets
EP = EP or { B = tonumber(os.getenv("EP_BOOT") or "6"), step = 0 }
local cpu = manager.machine.devices[":u1"]
local mem = cpu.spaces["program"]
local io = cpu.spaces["io"]
sub = emu.add_machine_frame_notifier(function()
  local t = manager.machine.time:as_double()
  if EP.step == 0 and t >= EP.B then
    io:write_u8(0xB0, tonumber(os.getenv("EP_SEG")))  -- segment de la page zéro
    for i = 1, #code do mem:write_u8(0x0100 + i - 1, code:byte(i)) end
    for i = 1, #code do
      if mem:read_u8(0x0100 + i - 1) ~= code:byte(i) then
        print("ERREUR relecture"); manager.machine:exit(); return
      end
    end
    for i, b in ipairs({0xF3, 0xC3, 0x00, 0x01}) do mem:write_u8(0x0038 + i - 1, b) end
    cpu.state["PC"].value = 0x0100
    EP.step = 1
  elseif EP.step == 1 and t >= EP.B + 2 then
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end)
"#;

/// Positions de test (ligne, colonne d'octet ou de cellule) : le sprite
/// (au plus 8 octets de large) reste dans la ligne de 80 ou 40 octets.
fn positions(bytes_per_line: u32) -> [(u8, u8); 2] {
    if bytes_per_line == 80 {
        [(20, 6), (101, 37)]
    } else {
        [(20, 6), (101, 31)]
    }
}
/// Octet de fond.
const FILL: u8 = 0x5A;
/// Origine de l'image dans la capture native.
const ORIGIN: (u32, u32) = (64, 24);
/// FIXBIAS du mode 16 couleurs (bloc d'octets &48 à &4F).
pub(crate) const BIAS: u8 = 9;
/// Couleurs de test (octets Nick) des entrées 0 à 7 : noir, blanc, rouge,
/// vert, bleu, jaune, cyan, magenta.
pub(crate) const INKS: [u8; 8] = [0x00, 0xFF, 0x49, 0x92, 0x24, 0xDB, 0xB6, 0x6D];

/// Couleur affichée par MAME pour un octet de couleur Nick.
pub(crate) fn mame_rgb(byte: u8) -> Rgba8 {
    const RG: [u8; 8] = [0, 33, 70, 102, 153, 185, 222, 255];
    const B: [u8; 4] = [0, 69, 186, 255];
    let bit = |k: u8| usize::from((byte >> k) & 1);
    Rgba8::rgb(
        RG[bit(0) * 4 + bit(3) * 2 + bit(6)],
        RG[bit(1) * 4 + bit(4) * 2 + bit(7)],
        B[bit(2) * 2 + bit(5)],
    )
}

/// Pilote MAME d'un modèle.
pub(crate) fn driver(model: EpModel) -> &'static str {
    match model {
        EpModel::Ep64 => "ep64",
        EpModel::Ep128 => "ep128",
    }
}

/// Chemin des ROM (`-rompath`, répertoires séparés par `;`) pour le pilote
/// d'un modèle : le cache `target/verify-cache/enterprise/roms/` (cartouche
/// IS-BASIC `ep64_cart/basic.zip`, et `ep128.zip` copié par les versions
/// précédentes), puis, si le cache n'a pas `<pilote>.zip`, le premier
/// répertoire qui le contient parmi `EP_ROMPATH`,
/// `~/Emulations/Retrobios/retrobios/bios/Enterprise/64-128`,
/// `~/.mame/roms`, `~/mame/roms`, `~/Téléchargements`, `~/Downloads` et
/// `/media/<utilisateur>/SHARE/bios/mame`. Les ROM sont lues **sur place**
/// par MAME, qui n'ouvre que les archives du pilote demandé : rien n'est
/// copié.
pub(crate) fn rom_path(cache: &Path, model: EpModel) -> Result<String, String> {
    let roms = std::path::absolute(cache.join("roms")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&roms).map_err(|e| e.to_string())?;
    let set = format!("{}.zip", driver(model));
    if roms.join(&set).exists() {
        return Ok(roms.display().to_string());
    }
    let home = PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?);
    let mut dirs: Vec<PathBuf> = std::env::var("EP_ROMPATH")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_default();
    dirs.extend([
        home.join("Emulations/Retrobios/retrobios/bios/Enterprise/64-128"),
        home.join(".mame/roms"),
        home.join("mame/roms"),
        home.join("Téléchargements"),
        home.join("Downloads"),
    ]);
    if let Some(user) = home.file_name() {
        dirs.push(Path::new("/media").join(user).join("SHARE/bios/mame"));
    }
    let dir = dirs
        .iter()
        .find(|d| d.join(&set).exists())
        .ok_or(format!("{set} introuvable (variable EP_ROMPATH)"))?;
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
    if dir.display().to_string().contains(';') {
        return Err(format!("chemin de ROM avec « ; » : {}", dir.display()));
    }
    Ok(format!("{};{}", roms.display(), dir.display()))
}

/// Cache des cibles Enterprise.
pub(crate) fn cache_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/verify-cache/enterprise")
}

/// Modes vérifiés.
const MODES: [&str; 9] = [
    "sw-pixel2",
    "sw-pixel4",
    "sw-pixel16",
    "sw-pixel256",
    "sw-lpixel2",
    "sw-lpixel4",
    "sw-lpixel16",
    "sw-lpixel256",
    "sw-attr",
];

/// Projet de test d'un mode (motif, pixels transparents ; en ATTRIBUTE,
/// deux couleurs par cellule et cellules entièrement transparentes).
pub(crate) fn test_project(mode_id: &str) -> Result<Project, String> {
    test_project_sized(mode_id, None)
}

/// Projet de test d'un mode, de taille imposée (`None` : taille de la
/// vérification ordinaire, selon le mode).
pub(crate) fn test_project_sized(mode_id: &str, size: Option<Size>) -> Result<Project, String> {
    let (_, mode) = find_mode("enterprise", mode_id).ok_or("profil absent")?;
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let attr = l.display == NickDisplay::Attribute;
    let ppb = l.pixels_per_byte;
    let size = size.unwrap_or(if attr {
        Size::new(24, 16)
    } else if ppb == 8 {
        Size::new(32, 16)
    } else if ppb == 1 {
        Size::new(8, 16)
    } else {
        Size::new(16, 16)
    });
    let mut pal = default_palette(mode);
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let byte = if i < 8 {
            INKS[i]
        } else {
            BIAS << 3 | (i as u8 - 8)
        };
        *e = HwColor(code_of_nick(byte));
    }
    let pens = pal.entries.len().max(1) as u32;
    let mut p = Project::new("verif-enterprise", "enterprise", mode_id, pal, size, 0)
        .map_err(|e| e.to_string())?;
    let f = p
        .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    for pt in size.rect().points() {
        if attr {
            // Cellule (x / 8, y) : fond et avant-plan variés parmi les 16.
            let cell = (pt.x / 8 * 5 + pt.y * 3) as u32;
            let v = if (pt.x * 3 + pt.y) % 4 == 0 {
                (cell + 7) % 16
            } else {
                cell % 16
            };
            f.paint(pt, Ink::Color(v), Transparency::Mask);
            if (pt.x / 8 + pt.y) % 4 == 0 {
                f.paint(pt, Ink::Erase, Transparency::Mask);
            }
            continue;
        }
        let k = (pt.x + pt.y * 3) as u32;
        let v = if ppb == 1 {
            // Couleurs directes 3-3-2 exactes : octets Nick variés.
            let code = code_of_nick((k * 37 % 256) as u8);
            Rgba8::rgb(
                expand_level(code >> 5 & 7, 3),
                expand_level(code >> 2 & 7, 3),
                expand_level(code & 3, 2),
            )
            .to_u32()
        } else {
            k % pens
        };
        f.paint(pt, Ink::Color(v), Transparency::Mask);
        if (pt.x + pt.y) % 5 == 0 {
            f.paint(pt, Ink::Erase, Transparency::Mask);
        }
    }
    Ok(p)
}

/// Cas de vérification : mode, modèle visé par le programme d'exemple,
/// modèle émulé, taille et positions imposées (`None` : celles de la
/// vérification ordinaire).
#[derive(Clone, Copy)]
struct Case<'a> {
    mode_id: &'a str,
    program: EpModel,
    machine: EpModel,
    size: Option<Size>,
    positions: Option<[(u8, u8); 2]>,
}

impl<'a> Case<'a> {
    /// Cas ordinaire d'un mode.
    fn new(mode_id: &'a str, program: EpModel, machine: EpModel) -> Self {
        Case {
            mode_id,
            program,
            machine,
            size: None,
            positions: None,
        }
    }

    /// Préfixe des fichiers du cas.
    fn tag(&self) -> String {
        let m = |e: EpModel| match e {
            EpModel::Ep64 => "64",
            EpModel::Ep128 => "128",
        };
        let base = self.mode_id.trim_start_matches("sw-");
        let mut tag = if (self.program, self.machine) == (EpModel::Ep128, EpModel::Ep128) {
            base.to_string()
        } else {
            format!("{base}-p{}-m{}", m(self.program), m(self.machine))
        };
        if let Some(sz) = self.size {
            tag.push_str(&format!("-{}x{}", sz.width, sz.height));
        }
        tag
    }
}

/// Exécute un cas ; rend le nombre de pixels différents et le rapport.
fn run_mode(dir: &Path, roms: &str, case: &Case<'_>) -> Result<(u32, Vec<String>), String> {
    let mode_id = case.mode_id;
    let (_, mode) = find_mode("enterprise", mode_id).ok_or("profil absent")?;
    let l = layout(mode_id).ok_or("mode inconnu")?;
    let (ppb, bpl) = (l.pixels_per_byte, l.bytes_per_line);
    let attr = l.display == NickDisplay::Attribute;
    let pos = case.positions.unwrap_or(positions(bpl));
    let project = test_project_sized(mode_id, case.size)?;
    let size = project.sheets[0].sprites[0].size;
    let files =
        run_export(&project, "ep-linear", &ExportScope::Project).map_err(|e| e.to_string())?;
    let data = &files
        .iter()
        .find(|f| f.name.ends_with(".eps"))
        .ok_or("pas de .eps")?
        .bytes;
    let pal_file = &files
        .iter()
        .find(|f| f.name.ends_with(".pal"))
        .ok_or("pas de .pal")?
        .bytes;
    let wb = size.width / ppb;
    let frame_len = (wb * size.height * if attr { 3 } else { 2 }) as usize;
    let frame_data = data.get(..frame_len).ok_or("données incomplètes")?;
    let tag = case.tag();
    let (data_name, pal_name) = (format!("{tag}.eps"), format!("{tag}.pal"));
    std::fs::write(dir.join(&data_name), frame_data).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(&pal_name), pal_file).map_err(|e| e.to_string())?;
    let ctx = ColorContext::for_sprite(mode, &project, &project.sheets[0].sprites[0]);
    let raw: Vec<u32> = ctx.codes.iter().map(|c| c.0).collect();
    let colour_mode = l.colour_mode;
    let bias = if colour_mode == 2 || attr {
        fixbias(&raw).ok_or("bloc FIXBIAS invalide")?
    } else {
        0
    };
    let com = format!("verif-{tag}.com");
    let asm = ep_example_com(&EpExample {
        data: &data_name,
        palette: &pal_name,
        com: &com,
        layout: l,
        fixbias: bias,
        fill: FILL,
        width_bytes: wb as u8,
        height: size.height as u8,
        positions: &pos,
        model: case.program,
    });
    let asm_name = format!("verif-{tag}.asm");
    std::fs::write(dir.join(&asm_name), asm).map_err(|e| e.to_string())?;
    let out = Command::new("sjasmplus")
        .args(["--nologo", &asm_name])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }

    // Modèle de la RAM vidéo après le programme (motifs, puis attributs en
    // &2800 pour ATTRIBUTE), puis octet de couleur attendu de chaque pixel.
    let plane = (bpl * 256) as usize;
    let mut mem = vec![FILL; 2 * plane];
    let per = if attr { 3 } else { 2 };
    for &(y0, xb0) in &pos {
        if xb0 as u32 + wb > bpl {
            return Err(format!(
                "{mode_id} : sprite hors de la ligne en colonne {xb0}"
            ));
        }
        let mut i = 0;
        for row in 0..size.height {
            for c in 0..wb {
                let cell = &frame_data[i..i + per];
                i += per;
                let a = ((y0 as u32 + row) * bpl + xb0 as u32 + c) as usize;
                let m = cell[0];
                if attr {
                    mem[a] = (mem[a] & m) | cell[2];
                    mem[a + plane] = (mem[a + plane] & m) | cell[1];
                } else {
                    mem[a] = (mem[a] & m) | cell[1];
                }
            }
        }
    }
    let palette = lpt_palette(&ctx.codes);
    let colour_at = |x: u32, y: u32| -> Result<u8, String> {
        let a = (y * bpl + x / ppb) as usize;
        let pen = if attr {
            let cell =
                decode_frame_attr(&[0, mem[a + plane], mem[a]], 8, 1).map_err(|e| e.to_string())?;
            cell[(x % 8) as usize].unwrap_or(0)
        } else {
            let pens = decode_frame(&[0, mem[a]], ppb, 1, ppb).map_err(|e| e.to_string())?;
            pens[(x % ppb) as usize].unwrap_or(0)
        };
        Ok(match (attr, colour_mode) {
            (false, 3) => pen as u8,
            _ if pen < 8 => palette[pen as usize],
            _ => bias << 3 | (pen as u8 & 7),
        })
    };

    // Exécution dans MAME (répertoires jetables, sans fenêtre).
    let run = dir.join(format!("mame-{tag}"));
    for sub in ["cfg", "nvram", "snap", "home"] {
        std::fs::create_dir_all(run.join(sub)).map_err(|e| e.to_string())?;
    }
    let lua = run.join("run.lua");
    std::fs::write(&lua, RUN_LUA).map_err(|e| e.to_string())?;
    let bin = std::path::absolute(dir.join(&com)).map_err(|e| e.to_string())?;
    let status = crate::headless(&mut Command::new("timeout"))
        .args([
            "-k",
            "5",
            "120",
            "mame",
            driver(case.machine),
            "-noreadconfig",
            "-rompath",
        ])
        .arg(roms)
        .arg("-cfg_directory")
        .arg(run.join("cfg"))
        .arg("-nvram_directory")
        .arg(run.join("nvram"))
        .arg("-snapshot_directory")
        .arg(run.join("snap"))
        .arg("-homepath")
        .arg(run.join("home"))
        .args([
            "-video",
            "none",
            "-sound",
            "none",
            "-skip_gameinfo",
            "-nothrottle",
            "-str",
            "60",
        ])
        .arg("-autoboot_script")
        .arg(&lua)
        .args(["-autoboot_delay", "0"])
        .env("EP_BIN", &bin)
        .env("EP_BOOT", "6")
        .env("EP_SEG", case.machine.page_zero_segment().to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    let cap = run.join(format!("snap/{}/0000.png", driver(case.machine)));
    let img = decode_png(
        &std::fs::read(&cap).map_err(|e| format!("capture MAME absente ({e}, {status})"))?,
    )
    .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (800, 280) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de 800×280",
            img.size.width, img.size.height
        ));
    }
    let screen_w = l.width();
    let pw = 640 / screen_w;
    let mut mismatches = 0;
    let mut first = None;
    for y in 0..256u32 {
        for x in 0..screen_w {
            let want = colour_at(x, y)?;
            let w = mame_rgb(want);
            let got = img.get(ORIGIN.0 + x * pw + pw / 2, ORIGIN.1 + y);
            if got.map(|c| (c.r, c.g, c.b)) != Some((w.r, w.g, w.b)) {
                mismatches += 1;
                first.get_or_insert((x, y, want, got.map(|c| (c.r, c.g, c.b))));
            }
        }
    }
    let mut details = vec![
        format!(
            "{mode_id}{} : sprite {}×{} masqué, positions (ligne, {}) {pos:?}{}",
            if (case.program, case.machine) == (EpModel::Ep128, EpModel::Ep128) {
                String::new()
            } else {
                format!(
                    " (programme {}, machine {}, page 0 = segment &{:02X})",
                    if case.program == EpModel::Ep64 {
                        "memoire=64"
                    } else {
                        "memoire=128"
                    },
                    case.machine.name(),
                    case.machine.page_zero_segment()
                )
            },
            size.width,
            size.height,
            if attr { "cellule" } else { "octet" },
            if colour_mode == 2 || attr {
                format!(", FIXBIAS {bias}")
            } else {
                String::new()
            }
        ),
        format!("  écran MAME ↔ attendu ({screen_w}×256) : {mismatches} pixel(s) différent(s)"),
    ];
    if let Some(f) = first {
        details.push(format!(
            "  premier écart (x, y, octet attendu, capturé) : {f:?}"
        ));
    }
    Ok((mismatches, details))
}

/// Outils et version de MAME.
fn prerequisites() -> Result<String, String> {
    if !crate::has("mame") {
        return Err("outil manquant : mame".into());
    }
    if !crate::has("sjasmplus") {
        return Err("outil manquant : sjasmplus".into());
    }
    Ok(Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default())
}

/// Exécute la vérification Enterprise 128 (PIXEL et LPIXEL 2, 4, 16, 256
/// couleurs, ATTRIBUTE ; variable `EP_MODE` pour un seul mode).
pub fn run() -> Result<Outcome, String> {
    let version = prerequisites()?;
    let dir = work_dir("enterprise")?;
    let roms = rom_path(&cache_dir(), EpModel::Ep128)?;
    let mut ok = true;
    let mut details = vec![format!("émulateur : MAME {version}, pilote ep128")];
    let only = std::env::var("EP_MODE").ok();
    for mode_id in MODES
        .into_iter()
        .filter(|m| only.as_deref().is_none_or(|o| o == *m))
    {
        let (bad, d) = run_mode(
            &dir,
            &roms,
            &Case::new(mode_id, EpModel::Ep128, EpModel::Ep128),
        )?;
        ok &= bad == 0;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "enterprise",
        ok,
        details,
    })
}

/// Sprite de la vérification « limite » : 320×96 en PIXEL 4 couleurs, une
/// frame de 80 × 96 × 2 = 15 360 octets, la plus grande d'au plus
/// [`EP_COM_FRAME_MAX`] octets à cette largeur (97 lignes : 15 520).
///
/// [`EP_COM_FRAME_MAX`]: sprite_formats::asm::EP_COM_FRAME_MAX
const LIMIT_SIZE: Size = Size::new(320, 96);

/// Vérification de l'Enterprise 64 (pilote `ep64`, EXOS 2.0) : les neuf
/// modes avec le programme `memoire=64` sur l'Enterprise 64 puis sur
/// l'Enterprise 128 ; une frame à la limite de la page 0 (acceptée) ; une
/// frame de 97 lignes, refusée par l'export (pas de programme d'exemple)
/// et par l'assembleur (`ASSERT`) ; contre-épreuve : le programme
/// `memoire=128` ne doit **pas** donner l'image attendue sur l'Enterprise
/// 64 (variable `EP_MODE` pour un seul mode des neuf).
pub fn run_ep64() -> Result<Outcome, String> {
    let version = prerequisites()?;
    let dir = work_dir("enterprise-ep64")?;
    let cache = cache_dir();
    let rom64 = rom_path(&cache, EpModel::Ep64)?;
    let rom128 = rom_path(&cache, EpModel::Ep128)?;
    let mut ok = true;
    let mut details = vec![format!(
        "émulateur : MAME {version}, pilotes ep64 (EXOS 2.0, segments &FC–&FF) et ep128 (EXOS 2.1)"
    )];
    let only = std::env::var("EP_MODE").ok();
    for machine in [EpModel::Ep64, EpModel::Ep128] {
        let roms = if machine == EpModel::Ep64 {
            &rom64
        } else {
            &rom128
        };
        for mode_id in MODES
            .into_iter()
            .filter(|m| only.as_deref().is_none_or(|o| o == *m))
        {
            let (bad, d) = run_mode(&dir, roms, &Case::new(mode_id, EpModel::Ep64, machine))?;
            ok &= bad == 0;
            details.extend(d);
        }
    }
    if only.is_none() {
        // Frame à la limite : acceptée par l'export et affichée.
        let mut limit = Case::new("sw-pixel4", EpModel::Ep64, EpModel::Ep64);
        limit.size = Some(LIMIT_SIZE);
        limit.positions = Some([(20, 0), (150, 0)]);
        let (bad, mut d) = run_mode(&dir, &rom64, &limit)?;
        d[0].insert_str(0, "limite acceptée : ");
        ok &= bad == 0;
        details.extend(d);
        let (good, d) = refused_case()?;
        ok &= good;
        details.extend(d);
        // Contre-épreuve : programme Enterprise 128 sur l'Enterprise 64.
        let (bad, mut d) = run_mode(
            &dir,
            &rom64,
            &Case::new("sw-pixel4", EpModel::Ep128, EpModel::Ep64),
        )?;
        d[0].insert_str(0, "contre-épreuve (échec attendu) : ");
        d.push(format!(
            "  {}",
            if bad > 0 {
                "échec constaté : le programme memoire=128 s'écrase sur l'Enterprise 64"
            } else {
                "ÉCART : le programme memoire=128 a fonctionné sur l'Enterprise 64"
            }
        ));
        ok &= bad > 0;
        details.extend(d);
    }
    details.push(format!("fichiers : {}", dir.display()));
    Ok(Outcome {
        name: "enterprise-ep64",
        ok,
        details,
    })
}

/// Frame d'une ligne de plus que la limite : l'export `ep-asm memoire=64`
/// ne doit pas produire de programme d'exemple et le dire.
fn refused_case() -> Result<(bool, Vec<String>), String> {
    use sprite_formats::export::{ExportOptions, run_export_with};
    let size = Size::new(LIMIT_SIZE.width, LIMIT_SIZE.height + 1);
    let project = test_project_sized("sw-pixel4", Some(size))?;
    let options = ExportOptions::parse(["memoire=64"]).map_err(|e| e.to_string())?;
    let files = run_export_with(&project, "ep-asm", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    let manifest = files
        .iter()
        .find(|f| f.name.ends_with(".txt"))
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .unwrap_or_default();
    let no_example = files.iter().all(|f| f.name != "exemple.asm");
    let said = manifest.contains("Pas de programme d'exemple");
    Ok((
        no_example && said,
        vec![format!(
            "limite refusée : sw-pixel4 {}×{} (frame de {} octets) : {}",
            size.width,
            size.height,
            size.width / 4 * size.height * 2,
            if no_example && said {
                "pas de programme d'exemple, refus expliqué dans le manifeste"
            } else {
                "ÉCART : programme d'exemple produit ou refus non expliqué"
            }
        )],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant() {
        for m in MODES {
            let p = test_project(m).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{m} : {r:?}");
        }
    }

    #[test]
    fn mame_colours() {
        assert_eq!(mame_rgb(0x49), Rgba8::rgb(255, 0, 0));
        assert_eq!(mame_rgb(0x92), Rgba8::rgb(0, 255, 0));
        assert_eq!(mame_rgb(0x24), Rgba8::rgb(0, 0, 255));
        assert_eq!(mame_rgb(0x01), Rgba8::rgb(153, 0, 0));
    }
}
