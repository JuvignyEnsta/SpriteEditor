//! Vérification Mattel Aquarius (ADR-099) : cassettes `.caq` produites par
//! l'export `aquarius-asm`, chargées par `CLOAD` et lancées par `RUN` dans
//! **MAME** 0.264 sans fenêtre (pilotes `aquarius`, `aquariusp`,
//! `aquarius_ar`, `aquarius2`), capture comparée pixel par pixel à l'écran
//! attendu.
//!
//! **ROM** : jeux de MAME `aquarius.zip` (`aq_s2.u2`, CRC `5cfa5b42` ;
//! `aq.u2`, CRC `28d0fdbd` ; `aq2.u5`, CRC `e117f57c`), `aquarius_ar.zip`
//! (`xz-2120-1_v1.2.u5`) et `aquarius2.zip` (`aq2_1.rom` = S2, `aq2_2.rom`,
//! BASIC étendu de 4 Ko, CRC `c95117c6`), **lus en place** par `-rompath`
//! dans `AQUARIUS_ROMPATH` ou
//! `~/Emulations/Retrobios/retrobios/bios/Mattel/Aquarius`. Le
//! `aquarius2.zip` de ce répertoire est incomplet (S1 et S2) : le bon jeu,
//! `.variants/aquarius2.zip.e8ce522e` (ou `AQUARIUS2_ZIP`), est présenté à
//! MAME par un lien symbolique temporaire (voir `Aquarius2Link`). Aucune
//! copie ni extraction. Un jeu que `mame -verifyroms` refuse n'est pas
//! lancé : ses cas sont signalés « non exécutés ».
//!
//! **Configurations** : ROM S2 (défaut) ou S1 (`-bios s1`) ; RAM de base
//! (`-exp ""` : 4 Ko) ou cartouche de 4, 16 ou 32 Ko (`-exp ram4`,
//! `ram16`, `ram32`). Sans `-exp`, MAME branche un Mini Expander portant
//! 16 Ko : chaque cas fixe donc la carte.
//!
//! **Assemblage** : `exemple.asm` est assemblé par `sjasmplus
//! --raw=exemple.bin` ; le binaire doit être **identique** aux octets qui
//! suivent les lignes de lancement dans `exemple.caq` (relue par
//! `native::aquarius::read_caq`).
//!
//! **Déroulement** (script Lua) : `RETURN` à « Press RETURN key to start »,
//! relevé de `TXTTAB`, `VARTAB` et du haut de la mémoire, `CLOAD"SPRITE"`,
//! `RETURN` à « `Press <PLAY>` » et lecture de la cassette ; quand `VARTAB`
//! vaut `TXTTAB` + octets attendus, `RUN` ; dès que le Z80 atteint la
//! boucle finale, 10 images d'attente, mémoire relue de `TXTTAB` à la fin du
//! programme (comparée au programme, octet des refus compris), capture et
//! sortie. Cas `frappe` : les lignes de lancement sont **tapées** au clavier et
//! la mémoire relue doit être identique aux octets tokenisés par
//! l'éditeur.
//!
//! **Comparaison** : capture de 352×232 comparée **entièrement** (81 664
//! pixels, bordure comprise) à l'écran attendu, calculé de deux façons qui
//! doivent concorder : modèle de l'écran (`native::aquarius::Screen`,
//! glyphes semi-graphiques calculés) et peinture directe de l'image
//! éditée.
//!
//! Mode sonde (mise au point) : `AQUARIUS_PROBE` = script Lua lancé tel
//! quel, `AQUARIUS_DRIVER` (`aquarius` par défaut), `AQUARIUS_ARGS`
//! (arguments supplémentaires séparés par des espaces ; `-exp none` pour
//! aucune carte), `AQUARIUS_CASS` = cassette ; `AQUARIUS_CASE` = préfixe
//! des cas à exécuter.

use crate::{Outcome, work_dir};
use sprite_core::{Ink, Project, Size, SpriteRef, Transparency};
use sprite_formats::asm::aquarius::{
    EXAMPLE_CODE, Example, LOOP_OFFSET, REFUSED_OFFSET, example_binary, example_source,
    expected_refusals,
};
use sprite_formats::export::{
    AQUARIUS_TAPE_NAME, ExportOptions, ExportScope, alice_example_positions, run_export_with,
};
use sprite_formats::native::aquarius::{
    IMAGE_HEIGHT, IMAGE_WIDTH, Memory, Screen, caq, encode_frame, launcher, launcher_at,
    launcher_text, read_caq,
};
use sprite_formats::png_io::decode_png;
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::aquarius::{PALETTE, basic, color_byte};
use sprite_hardware::{ColorContext, find_mode};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Script Lua de pilotage (MAME 0.264). `@NAME@` : nom sur la cassette ;
/// `@LOADED@` : `VARTAB − TXTTAB` attendu après `CLOAD` ; `@LOOP@` :
/// position de la boucle finale depuis `TXTTAB` ; `@LEN@` : octets relus ;
/// `@DUMP@` : fichier de la mémoire relue ; `@TYPE@` : ligne à taper (cas
/// `frappe`, sinon vide).
const RUN_LUA: &str = r#"-- sprite-verify : cassette Aquarius.
S = S or { step = 0, f = 0 }
local cpu = manager.machine.devices[":maincpu"]
local mem = cpu.spaces["program"]
local function u16(a) return mem:read_u8(a) + 256 * mem:read_u8(a + 1) end
local function dump(from)
  local f = io.open("@DUMP@", "wb")
  for a = from, from + @LEN@ - 1 do f:write(string.char(mem:read_u8(a))) end
  f:close()
end
local function body()
  local t = manager.machine.time:as_double()
  S.f = S.f + 1
  if S.step == 0 and t >= 2.0 then
    manager.machine.natkeyboard.in_use = true
    manager.machine.natkeyboard:post('\r')
    S.step = 1; S.t = t
  elseif S.step == 1 and t >= S.t + 2.0 then
    print(string.format("démarrage : TXTTAB = %04X, VARTAB = %04X, haut = %04X, 384B = %04X, SP = %04X",
      u16(0x384F), u16(0x38D6), u16(0x38AD), u16(0x384B), cpu.state["SP"].value))
    if string.len("@TYPE@") > 0 then
      manager.machine.natkeyboard:post('@TYPE@\r')
      S.step = 10; S.t = t
    else
      manager.machine.natkeyboard:post('CLOAD"@NAME@"\r')
      S.step = 2; S.t = t
    end
  elseif S.step == 2 and not manager.machine.natkeyboard.is_posting then
    S.step = 20; S.t = t
  elseif S.step == 20 and t >= S.t + 1.0 then
    manager.machine.natkeyboard:post('\r')
    for _, c in pairs(manager.machine.cassettes) do c:play() end
    S.step = 3; S.t = t
  elseif S.step == 3 and S.f % 10 == 0 and u16(0x38D6) == u16(0x384F) + @LOADED@ then
    S.step = 4; S.t = t
  elseif S.step == 4 and t >= S.t + 1.0 then
    print(string.format("chargé : t = %.1f s, TXTTAB = %04X, VARTAB = %04X", t, u16(0x384F), u16(0x38D6)))
    manager.machine.natkeyboard:post('RUN\r')
    S.step = 5; S.t = t
  elseif S.step == 5 and cpu.state["PC"].value == u16(0x384F) + @LOOP@ then
    S.step = 6; S.f0 = S.f
  elseif S.step == 6 and S.f >= S.f0 + 10 then
    print(string.format("fin : t = %.1f s, PC = %04X, boucle = %s", t, cpu.state["PC"].value,
      tostring(cpu.state["PC"].value == u16(0x384F) + @LOOP@)))
    dump(u16(0x384F))
    manager.machine.video:snapshot()
    manager.machine:exit()
  elseif S.step == 10 and not manager.machine.natkeyboard.is_posting then
    S.step = 11; S.t = t
  elseif S.step == 11 and t >= S.t + 1.0 then
    print(string.format("tapé : TXTTAB = %04X, VARTAB = %04X", u16(0x384F), u16(0x38D6)))
    dump(u16(0x384F))
    manager.machine.video:snapshot()
    manager.machine:exit()
  elseif t > 900 then
    print(string.format("délai dépassé à l'étape %d, PC = %04X, VARTAB = %04X", S.step,
      cpu.state["PC"].value, u16(0x38D6)))
    manager.machine.video:snapshot()
    manager.machine:exit()
  end
end
sub = emu.add_machine_frame_notifier(function()
  local ok, err = pcall(body)
  if not ok then print("ERREUR LUA : " .. tostring(err)); manager.machine:exit() end
end)
"#;

/// Répertoire des ROM (lues en place) : variable `AQUARIUS_ROMPATH`, sinon
/// `~/Emulations/Retrobios/retrobios/bios/Mattel/Aquarius` ; il doit
/// contenir `aquarius.zip`.
pub(crate) fn rom_dir() -> Result<PathBuf, String> {
    let dir = match std::env::var("AQUARIUS_ROMPATH") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(std::env::var("HOME").map_err(|e| e.to_string())?)
            .join("Emulations/Retrobios/retrobios/bios/Mattel/Aquarius"),
    };
    if !dir.join("aquarius.zip").exists() {
        return Err(format!(
            "aquarius.zip introuvable dans {} (variable AQUARIUS_ROMPATH)",
            dir.display()
        ));
    }
    Ok(dir)
}

/// Jeu `aquarius2` complet de l'utilisateur (`aq2.u5`, `aq2_1.rom` = S2,
/// `aq2_2.rom` de 4 Ko, CRC `c95117c6`) : variable `AQUARIUS2_ZIP`, sinon
/// `.variants/aquarius2.zip.e8ce522e` du répertoire des ROM (seul fichier
/// lu dans `.variants` ; le `aquarius2.zip` du répertoire contient S1 et S2
/// et MAME le refuse).
pub(crate) fn aquarius2_zip(roms: &Path) -> PathBuf {
    std::env::var("AQUARIUS2_ZIP").map_or_else(
        |_| roms.join(".variants/aquarius2.zip.e8ce522e"),
        PathBuf::from,
    )
}

/// Lien symbolique temporaire `aquarius2.zip` → [`aquarius2_zip`] dans un
/// répertoire à part sous `target/verify/`, placé **avant** le répertoire des
/// ROM dans `-rompath` (MAME prend le premier `aquarius2.zip` trouvé ; le
/// parent `aquarius.zip` reste lu dans le répertoire d'origine). Rien n'est
/// copié ; le répertoire du lien est supprimé à la fin de l'exécution
/// (`Drop`).
pub(crate) struct Aquarius2Link {
    dir: PathBuf,
    pub(crate) rompath: PathBuf,
}

impl Aquarius2Link {
    /// Crée le lien sous `base` ; `None` si le fichier n'existe pas.
    pub(crate) fn create(base: &Path, roms: &Path) -> Result<Option<Self>, String> {
        let target = std::path::absolute(aquarius2_zip(roms)).map_err(|e| e.to_string())?;
        if !target.is_file() {
            return Ok(None);
        }
        let dir = base.join("roms-aquarius2");
        // Lien d'une exécution interrompue : à refaire (absence sans importance).
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let link = Self {
            rompath: PathBuf::from(format!("{};{}", dir.display(), roms.display())),
            dir,
        };
        std::os::unix::fs::symlink(&target, link.dir.join("aquarius2.zip"))
            .map_err(|e| e.to_string())?;
        Ok(Some(link))
    }
}

impl Drop for Aquarius2Link {
    fn drop(&mut self) {
        // Un lien seulement (aucune ROM copiée) : un échec laisse un lien mort
        // sous target/, sans conséquence.
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Projet Aquarius d'un sprite `size` (palette du mode : index = code),
/// pixels `paint(x, y)` (`None` = transparent) ; erreur s'il n'est pas
/// conforme.
pub(crate) fn project(
    size: Size,
    paint: impl Fn(i32, i32) -> Option<u32>,
) -> Result<Project, String> {
    let (_, mode) = find_mode("aquarius", "sw-blocks").ok_or("profil aquarius absent")?;
    let mut p = Project::new(
        "Aquarius",
        "aquarius",
        "sw-blocks",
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

/// Bloc (0 à 5) d'un point d'une cellule : rangées de 3, 2 et 3 lignes.
pub(crate) fn block_of(x: i32, y: i32) -> usize {
    let row = match y % 8 {
        0..=2 => 0,
        3..=4 => 1,
        _ => 2,
    };
    row * 2 + usize::from(x % 8 >= 4)
}

/// 16×16 (2×2 cellules) : damier de blocs rouge/blanc, cellule unie bleue,
/// cellule transparente, motif en « L » vert sur noir.
pub(crate) fn case_small(x: i32, y: i32) -> Option<u32> {
    let k = block_of(x, y);
    match (x / 8, y / 8) {
        (0, 0) => Some(if k.is_multiple_of(3) { 7 } else { 1 }),
        (1, 0) => Some(4),
        (0, 1) => None,
        _ => Some(if k.is_multiple_of(2) || k >= 4 { 2 } else { 0 }),
    }
}

/// 64×64 (8×8 cellules) : les 64 motifs, cellule `k` = motif `k`, encre
/// `k mod 16`, papier `(k + 5) mod 16` (motif 0 : papier seul) ; les motifs
/// dont le bloc en haut à gauche est allumé s'encodent par le motif
/// complémentaire, couleurs échangées.
pub(crate) fn case_patterns(x: i32, y: i32) -> Option<u32> {
    let k = (y / 8 * 8 + x / 8) as u32;
    let lit = k & (1 << block_of(x, y)) != 0;
    Some(if lit { k % 16 } else { (k + 5) % 16 })
}

/// Grand sprite : cellules diagonales de 2 couleurs, une cellule sur 7
/// transparente.
pub(crate) fn case_large(x: i32, y: i32) -> Option<u32> {
    let (cx, cy) = (x / 8, y / 8);
    let n = (cx * 3 + cy * 5) as u32;
    if n.is_multiple_of(7) {
        return None;
    }
    let lit = (block_of(x, y) as u32 + n).is_multiple_of(3);
    Some(if lit { n % 16 } else { (n / 3 + 9) % 16 })
}

/// Positions des bords (frame de `w` × `h` cellules) : quatre coins, centre,
/// puis deux positions refusées (une colonne et une rangée de trop).
fn edge_positions(w: u8, h: u8) -> Vec<(u8, u8)> {
    let (r, b) = (40 - w, 24 - h);
    vec![
        (0, 0),
        (r, 0),
        (0, b),
        (r, b),
        (r / 2, b / 2),
        (r + 1, 3),
        (5, b + 1),
    ]
}

/// Écran attendu (codes de couleur, 352×232) pour `positions`, calculé deux
/// fois (modèle de l'écran et peinture directe) ; erreur si les deux
/// diffèrent.
fn expected(p: &Project, positions: &[(u8, u8)]) -> Result<Vec<u8>, String> {
    let data = encode(p)?;
    let mut screen = Screen::new();
    for n in 0..1000usize {
        let c = ((n % 40 + n / 40) % 16) as u8;
        screen.chars[n] = 0xA0;
        screen.colors[n] = color_byte(c, c);
    }
    let (w, h) = (IMAGE_WIDTH as usize, IMAGE_HEIGHT as usize);
    // Peinture directe : bordure = cellule 0 (couleur 0), fond, sprite.
    let mut direct = vec![0u8; w * h];
    for row in 0..25usize {
        for col in 0..40usize {
            let c = ((col + row) % 16) as u8;
            for line in 0..8 {
                let y = (row + 2) * 8 + line;
                direct[y * w + (col + 2) * 8..y * w + (col + 3) * 8].fill(c);
            }
        }
    }
    let frame = &p.sheets[0].sprites[0].animations[0].frames[0];
    let size = frame.size();
    for &(col, row) in positions {
        let drawn = screen.draw(&data, col, row).map_err(|e| e.to_string())?;
        let accepted =
            u32::from(col) + size.width / 8 <= 40 && u32::from(row) + size.height / 8 <= 24;
        if drawn != accepted {
            return Err(format!(
                "position ({col}, {row}) : modèle et règle de la routine diffèrent"
            ));
        }
        if !accepted {
            continue;
        }
        for pt in size.rect().points() {
            if frame.is_opaque(pt, Transparency::Mask) {
                let v = frame.pixels.get(pt).ok_or("pixel hors du sprite")? as u8;
                let y = 8 * (3 + usize::from(row)) + pt.y as usize;
                let x = 8 * (2 + usize::from(col)) + pt.x as usize;
                direct[y * w + x] = v;
            }
        }
    }
    let model = screen.render().map_err(|e| e.to_string())?;
    if let Some(i) = (0..model.len()).find(|&i| model[i] != direct[i]) {
        return Err(format!(
            "modèle et peinture directe diffèrent en ({}, {})",
            i % w,
            i / w
        ));
    }
    Ok(model)
}

/// Frame `.aqf` de la première frame de `p`.
fn encode(p: &Project) -> Result<Vec<u8>, String> {
    let (_, mode) = find_mode("aquarius", "sw-blocks").ok_or("profil aquarius absent")?;
    let sprite = &p.sheets[0].sprites[0];
    let cc = ColorContext::for_sprite(mode, p, sprite);
    encode_frame(&cc, &sprite.animations[0].frames[0], Transparency::Mask)
        .map_err(|e| e.to_string())
}

/// Compare la capture `png` à `screen` (codes de couleur) : nombre de
/// pixels différents et premier écart.
pub(crate) fn compare(png: &Path, screen: &[u8]) -> Result<(usize, Option<String>), String> {
    let img = decode_png(&std::fs::read(png).map_err(|e| format!("capture MAME absente ({e})"))?)
        .map_err(|e| e.to_string())?;
    if (img.size.width, img.size.height) != (IMAGE_WIDTH, IMAGE_HEIGHT) {
        return Err(format!(
            "capture MAME de {}×{} au lieu de {IMAGE_WIDTH}×{IMAGE_HEIGHT}",
            img.size.width, img.size.height
        ));
    }
    let rgb = |code: u8| {
        PALETTE
            .iter()
            .find(|c| c.code == u32::from(code))
            .map(|c| (c.rgb.r, c.rgb.g, c.rgb.b))
    };
    let mut mismatches = 0usize;
    let mut first = None;
    for y in 0..IMAGE_HEIGHT {
        for x in 0..IMAGE_WIDTH {
            let want = screen[(y * IMAGE_WIDTH + x) as usize];
            let got = img.get(x, y).map(|c| (c.r, c.g, c.b));
            if got.is_none() || got != rgb(want) {
                mismatches += 1;
                first.get_or_insert_with(|| {
                    format!("({x}, {y}) : code {want} attendu, RVB capturé {got:?}")
                });
            }
        }
    }
    Ok((mismatches, first))
}

/// Assemble `exemple.asm` de `dir` (`sjasmplus --raw=exemple.bin`) et
/// vérifie que le binaire est celui qui suit les lignes de lancement dans
/// `exemple.caq` ; retourne le programme chargé (ligne + binaire).
fn assemble(dir: &Path) -> Result<Vec<u8>, String> {
    let out = Command::new("sjasmplus")
        .args(["--nologo", "--raw=exemple.bin", "exemple.asm"])
        .current_dir(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sjasmplus : {}",
            String::from_utf8_lossy(&out.stdout)
        ));
    }
    let bin = std::fs::read(dir.join("exemple.bin")).map_err(|e| e.to_string())?;
    let tape = read_caq(&std::fs::read(dir.join("exemple.caq")).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let stub = launcher();
    let program = &tape.data[..tape.data.len() - 10];
    if tape.name != AQUARIUS_TAPE_NAME
        || program.get(..stub.len()) != Some(&stub[..])
        || program.get(stub.len()..) != Some(&bin[..])
    {
        return Err("exemple.caq ne contient pas les lignes de lancement suivie du binaire assemblé par sjasmplus".into());
    }
    if bin.get(..EXAMPLE_CODE.len()) != Some(EXAMPLE_CODE) {
        return Err("code de l'exemple différent de EXAMPLE_CODE".into());
    }
    Ok(program.to_vec())
}

/// Positions `(colonne, rangée)` de la frame dans l'exemple.
type Positions = Vec<(u8, u8)>;

/// Exporte `p` par `aquarius-asm` (option `memoire`) dans `dir` et
/// assemble ; retourne les positions de l'exemple et le programme.
fn build_export(dir: &Path, p: &Project, memory: Memory) -> Result<(Positions, Vec<u8>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let options = ExportOptions::parse([format!("memoire={}", memory.kib()).as_str()])
        .map_err(|e| e.to_string())?;
    let files = run_export_with(p, "aquarius-asm", &ExportScope::Project, &options)
        .map_err(|e| e.to_string())?;
    for f in &files {
        std::fs::write(dir.join(&f.name), &f.bytes).map_err(|e| e.to_string())?;
    }
    let program = assemble(dir)?;
    let s = p.sheets[0].sprites[0].size;
    Ok((alice_example_positions(s.width / 8, s.height / 8), program))
}

/// Programme d'exemple à des positions choisies (cas des bords) : mêmes
/// générateurs que l'export.
fn build_custom(
    dir: &Path,
    p: &Project,
    positions: &[(u8, u8)],
    pad_to: Option<usize>,
) -> Result<Vec<u8>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let data = encode(p)?;
    std::fs::write(dir.join("bords.aqf"), &data).map_err(|e| e.to_string())?;
    let e = Example {
        frame: "bords.aqf",
        positions,
    };
    let stub = launcher();
    let org = basic::TXTTAB_S2 + stub.len() as u16;
    let mut source = example_source(&e, org, AQUARIUS_TAPE_NAME);
    let mut program = stub;
    program.extend(example_binary(&e, &data));
    // Remplissage à $FF (jamais exécuté) pour atteindre une taille donnée.
    if let Some(total) = pad_to {
        let n = total
            .checked_sub(program.len())
            .ok_or("remplissage négatif")?;
        source.push_str(&format!("        ds {n},$FF              ; remplissage\n"));
        program.resize(total, 0xFF);
    }
    std::fs::write(dir.join("exemple.asm"), source).map_err(|e| e.to_string())?;
    let tape = caq(AQUARIUS_TAPE_NAME, &program).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("exemple.caq"), tape).map_err(|e| e.to_string())?;
    assemble(dir)
}

/// Machine émulée : pilote, ROM et RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Machine {
    /// `aquarius` (NTSC), ROM S2.
    S2(Memory),
    /// `aquarius`, ROM S1.
    S1(Memory),
    /// `aquariusp` (PAL), ROM S2.
    Pal(Memory),
    /// `aquarius_ar` (arabe), jeu de caractères « (G)raphics ».
    Arabic(Memory),
    /// `aquarius2` (Aquarius II).
    Two(Memory),
}

impl Machine {
    pub(crate) fn memory(self) -> Memory {
        match self {
            Self::S2(m) | Self::S1(m) | Self::Pal(m) | Self::Arabic(m) | Self::Two(m) => m,
        }
    }

    /// `TXTTAB` de la ROM de la machine (début du programme BASIC).
    pub(crate) fn txttab(self) -> u16 {
        match self {
            Self::S1(_) => basic::TXTTAB_S1,
            Self::Two(_) => basic::TXTTAB_II,
            Self::S2(_) | Self::Pal(_) | Self::Arabic(_) => basic::TXTTAB_S2,
        }
    }

    pub(crate) fn driver(self) -> &'static str {
        match self {
            Self::S2(_) | Self::S1(_) => "aquarius",
            Self::Pal(_) => "aquariusp",
            Self::Arabic(_) => "aquarius_ar",
            Self::Two(_) => "aquarius2",
        }
    }

    pub(crate) fn args(self) -> Vec<&'static str> {
        let mut out = match self {
            Self::S1(_) => vec!["-bios", "s1"],
            Self::S2(_) => vec!["-bios", "s2"],
            _ => Vec::new(),
        };
        out.extend(["-exp", self.memory().mame_slot()]);
        out
    }

    pub(crate) fn label(self) -> String {
        let rom = match self {
            Self::S2(_) => "aquarius, ROM S2",
            Self::S1(_) => "aquarius, ROM S1",
            Self::Pal(_) => "aquariusp (PAL), ROM S2",
            Self::Arabic(_) => "aquarius_ar, jeu (G)raphics",
            Self::Two(_) => "aquarius2 (Aquarius II)",
        };
        format!("{rom}, {} Ko", self.memory().kib())
    }
}

/// Lance `mame -verifyroms` pour `driver` : vrai si le jeu est bon.
pub(crate) fn romset_ok(roms: &Path, driver: &str) -> (bool, String) {
    let out = Command::new("mame")
        .arg("-rompath")
        .arg(roms)
        .args(["-verifyroms", driver])
        .output();
    match out {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).to_string()
                + &String::from_utf8_lossy(&o.stderr);
            (
                o.status.success() && text.contains("is good"),
                text.lines()
                    .filter(|l| !l.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join(" | "),
            )
        }
        Err(e) => (false, e.to_string()),
    }
}

/// Lance `exemple.caq` de `dir` sur `machine` et compare à `screen` ;
/// `refused` = octet des refus attendu. Retourne (succès, lignes du
/// rapport).
fn run_tape(
    dir: &Path,
    roms: &Path,
    machine: Machine,
    screen: &[u8],
    program: &[u8],
    refused: u8,
) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(
        format!("mame-{machine:?}")
            .to_lowercase()
            .replace(['(', ')'], "-"),
    );
    // Exécution précédente éventuelle : à refaire (absence sans importance).
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let stub = launcher().len();
    let lua = RUN_LUA
        .replace("@NAME@", AQUARIUS_TAPE_NAME)
        .replace("@LOADED@", &(program.len() + 10).to_string())
        .replace("@LOOP@", &(stub + usize::from(LOOP_OFFSET)).to_string())
        .replace("@LEN@", &program.len().to_string())
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@TYPE@", "");
    let start = std::time::Instant::now();
    let status = crate::dragon::launch(
        &run,
        roms,
        machine.driver(),
        &lua,
        Some(&dir.join("exemple.caq")),
        &machine.args(),
    )?;
    let text = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let line = |prefix: &str| {
        text.lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or("absent")
            .to_owned()
    };
    let (boot, loaded_line, fin) = (line("démarrage"), line("chargé"), line("fin"));
    // CLOAD refait les liens des lignes pour le TXTTAB de la ROM (S1 :
    // $38FA, Aquarius II : $3949) ; le reste est chargé tel quel.
    let mut want = program.to_vec();
    want[..stub].copy_from_slice(&launcher_at(machine.txttab()));
    if let Some(b) = want.get_mut(stub + REFUSED_OFFSET) {
        *b = refused;
    }
    let got = std::fs::read(&dump).unwrap_or_default();
    let memory_ok = got == want;
    let snap = run.join(format!("snap/{}/0000.png", machine.driver()));
    let (mismatches, first) = compare(&snap, screen).map_err(|e| format!("{e} ({status})"))?;
    let mut lines = vec![
        format!("  MAME {} : {boot} ; {loaded_line}", machine.label()),
        format!(
            "    mémoire relue {} (positions refusées : attendu {refused:#04x}, relu {}) ; capture ↔ modèle : {mismatches} pixel(s) différent(s) ({fin} ; {:.0} s)",
            if memory_ok {
                "identique au programme"
            } else {
                "DIFFÉRENTE du programme"
            },
            got.get(stub + REFUSED_OFFSET)
                .map_or("—".to_owned(), |b| format!("{b:#04x}")),
            start.elapsed().as_secs_f64()
        ),
    ];
    if let Some(f) = first {
        lines.push(format!("    premier écart : {f}"));
    }
    let ok = mismatches == 0 && memory_ok && fin.contains("boucle = true");
    Ok((ok, lines))
}

/// Cas `frappe` : les lignes de lancement tapées au clavier doivent donner
/// les octets de [`launcher_at`] (liens compris) pour le `TXTTAB` de la
/// ROM.
fn run_typed(dir: &Path, roms: &Path, machine: Machine) -> Result<(bool, Vec<String>), String> {
    let run = dir.join(
        format!("frappe-{machine:?}")
            .to_lowercase()
            .replace(['(', ')'], "-"),
    );
    // Exécution précédente éventuelle : à refaire (absence sans importance).
    let _ = std::fs::remove_dir_all(&run);
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let dump = std::path::absolute(run.join("memoire.bin")).map_err(|e| e.to_string())?;
    let stub = launcher();
    let lines = launcher_text(stub.len() as u16);
    let text = lines.join(" / ");
    let lua = RUN_LUA
        .replace("@NAME@", AQUARIUS_TAPE_NAME)
        .replace("@LOADED@", "0")
        .replace("@LOOP@", "0")
        .replace("@LEN@", &stub.len().to_string())
        .replace("@DUMP@", &dump.display().to_string())
        .replace("@TYPE@", &lines.join("\\r"));
    let status = crate::dragon::launch(&run, roms, machine.driver(), &lua, None, &machine.args())?;
    let out = std::fs::read_to_string(run.join("sortie.txt")).unwrap_or_default();
    let got = std::fs::read(&dump).unwrap_or_default();
    let typed = out
        .lines()
        .find(|l| l.starts_with("tapé"))
        .unwrap_or("absent")
        .to_owned();
    let want = launcher_at(machine.txttab());
    let same = got == want;
    Ok((
        same,
        vec![format!(
            "  MAME {} : « {text} » tapée ; {typed} ; mémoire {} aux {} octets de l'éditeur ({status})",
            machine.label(),
            if same { "identique" } else { "DIFFÉRENTE" },
            stub.len()
        )],
    ))
}

/// Un cas : identifiant, titre, projet, positions imposées, mémoire de
/// l'export, machines.
type Case = (
    String,
    String,
    Project,
    Option<(Positions, Option<usize>)>,
    Memory,
    Vec<Machine>,
);

fn cases() -> Result<Vec<Case>, String> {
    use Machine::{Arabic, Pal, S1, S2, Two};
    use Memory::{K4, K8, K20, K36};
    let small = project(Size::new(16, 16), case_small)?;
    let limit = sprite_formats::native::aquarius::max_program(K4);
    // Sonde (mise au point) : octets ajoutés au-delà de la limite.
    let extra: usize = std::env::var("AQUARIUS_EXTRA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Ok(vec![
        (
            "petit".into(),
            "sw-blocks : 16×16, damier de blocs, cellule unie, transparente, motif en L".into(),
            small.clone(),
            None,
            K4,
            vec![S2(K4), S1(K4), Pal(K4), Arabic(K4), Two(K4)],
        ),
        (
            "motifs".into(),
            "sw-blocks : 64×64, les 64 motifs de blocs (32 codes canoniques), 16 encres et 16 papiers".into(),
            project(Size::new(64, 64), case_patterns)?,
            None,
            K4,
            vec![S2(K4), S1(K4), Two(K4)],
        ),
        (
            "bords".into(),
            "sw-blocks : 16×16 aux quatre coins, au centre, puis une colonne et une rangée de trop (refusées)".into(),
            small,
            Some((edge_positions(2, 2), None)),
            K4,
            vec![S2(K4), S1(K4), Two(K4)],
        ),
        (
            "memoire-4".into(),
            "sw-blocks : 320×120 (600 cellules), le plus grand exemple pleine largeur qui tient dans 4 Ko".into(),
            project(Size::new(320, 120), case_large)?,
            None,
            K4,
            vec![S2(K4), S1(K4), Two(K4)],
        ),
        (
            "limite".into(),
            format!(
                "sw-blocks : 16×16 et remplissage jusqu'à la taille maximale admise par l'éditeur pour 4 Ko ({limit} octets chargés, octets nuls finaux compris{})",
                if extra > 0 { format!(", plus {extra} octets de sonde") } else { String::new() }
            ),
            project(Size::new(16, 16), case_small)?,
            Some((vec![(1, 1)], Some(limit - 10 + extra))),
            K4,
            vec![S2(K4), S1(K4), Two(K4)],
        ),
        (
            "plein".into(),
            "sw-blocks : 320×192 (écran des sprites entier) ; cartouches de 4, 16 et 32 Ko".into(),
            project(Size::new(320, 192), case_large)?,
            None,
            K8,
            vec![S2(K8), S2(K20), S1(K36), Two(K20)],
        ),
    ])
}

/// Mode sonde : script Lua `AQUARIUS_PROBE` lancé tel quel.
fn probe(roms: &Path, dir: &Path, lua_path: &str) -> Result<Outcome, String> {
    let lua = std::fs::read_to_string(lua_path).map_err(|e| e.to_string())?;
    let driver = std::env::var("AQUARIUS_DRIVER").unwrap_or_else(|_| "aquarius".into());
    let args_text = std::env::var("AQUARIUS_ARGS").unwrap_or_default();
    let extra: Vec<&str> = args_text
        .split_whitespace()
        .map(|a| if a == "none" { "" } else { a })
        .collect();
    let cass = std::env::var("AQUARIUS_CASS").ok().map(PathBuf::from);
    let out = dir.join("sonde");
    let status = crate::dragon::launch(&out, roms, &driver, &lua, cass.as_deref(), &extra)?;
    let text = std::fs::read_to_string(out.join("sortie.txt")).unwrap_or_default();
    let err = std::fs::read_to_string(out.join("erreurs.txt")).unwrap_or_default();
    let mut details = vec![format!("sonde : {} ({status})", out.display())];
    details.extend(text.lines().map(str::to_owned));
    details.extend(err.lines().map(|l| format!("stderr : {l}")));
    Ok(Outcome {
        name: "aquarius",
        ok: true,
        details,
    })
}

/// Cible `aquarius`.
pub fn run() -> Result<Outcome, String> {
    for tool in ["mame", "sjasmplus"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let roms = std::path::absolute(rom_dir()?).map_err(|e| e.to_string())?;
    let dir = std::path::absolute(work_dir("aquarius")?).map_err(|e| e.to_string())?;
    let link = Aquarius2Link::create(&dir, &roms)?;
    let roms2 = link.as_ref().map_or(roms.clone(), |l| l.rompath.clone());
    let rompath = |driver: &str| {
        if driver == "aquarius2" {
            roms2.clone()
        } else {
            roms.clone()
        }
    };
    if let Ok(lua) = std::env::var("AQUARIUS_PROBE") {
        let driver = std::env::var("AQUARIUS_DRIVER").unwrap_or_else(|_| "aquarius".into());
        return probe(&rompath(&driver), &dir, &lua);
    }
    let only = std::env::var("AQUARIUS_CASE").ok();
    let version = Command::new("mame")
        .arg("-version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let mut details = vec![format!(
        "émulateur : MAME {version}, ROM lues en place dans {} ; CLOAD\"{AQUARIUS_TAPE_NAME}\" puis RUN, cassette .caq",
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
    let mut usable = std::collections::BTreeMap::new();
    for driver in ["aquarius", "aquariusp", "aquarius_ar", "aquarius2"] {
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
    if only.as_deref().is_none_or(|o| "frappe".starts_with(o)) {
        details.push(
            "— frappe : lignes de lancement tapées au clavier, octets tokenisés comparés —".into(),
        );
        for machine in [
            Machine::S2(Memory::K4),
            Machine::S1(Memory::K4),
            Machine::Two(Memory::K4),
        ] {
            if !usable.get(machine.driver()).copied().unwrap_or(false) {
                skipped += 1;
                details.push(format!(
                    "  {} : non exécuté (jeu de ROM refusé)",
                    machine.label()
                ));
                continue;
            }
            let (good, lines) =
                run_typed(&dir.join("frappe"), &rompath(machine.driver()), machine)?;
            ok &= good;
            runs += 1;
            details.extend(lines);
        }
    }
    for (tag, title, p, custom, memory, machines) in cases()? {
        if only.as_deref().is_some_and(|o| !tag.starts_with(o)) {
            continue;
        }
        details.push(format!("— {title} —"));
        let d = dir.join(&tag);
        let (positions, program) = match custom {
            Some((pos, pad)) => {
                let program = build_custom(&d, &p, &pos, pad)?;
                (pos, program)
            }
            None => build_export(&d, &p, memory)?,
        };
        let screen = expected(&p, &positions)?;
        let size = p.sheets[0].sprites[0].size;
        let refused = expected_refusals(&positions, size.width / 8, size.height / 8);
        details.push(format!(
            "  positions {positions:?} ; programme de {} octets (lignes de lancement : {} octets) ; refus attendus {refused:#04x}",
            program.len(),
            launcher().len()
        ));
        for machine in machines {
            if !usable.get(machine.driver()).copied().unwrap_or(false) {
                skipped += 1;
                details.push(format!(
                    "  {} : non exécuté (jeu de ROM refusé)",
                    machine.label()
                ));
                continue;
            }
            let (good, lines) = run_tape(
                &d,
                &rompath(machine.driver()),
                machine,
                &screen,
                &program,
                refused,
            )?;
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
        name: "aquarius",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_projects_are_compliant_and_models_agree() {
        for (tag, _, p, custom, memory, _) in cases().unwrap() {
            let size = p.sheets[0].sprites[0].size;
            let (pos, pad) = custom.unwrap_or_else(|| {
                (
                    alice_example_positions(size.width / 8, size.height / 8),
                    None,
                )
            });
            let screen = expected(&p, &pos).unwrap();
            assert_eq!(screen.len(), (IMAGE_WIDTH * IMAGE_HEIGHT) as usize, "{tag}");
            let data = encode(&p).unwrap();
            let e = Example {
                frame: "x",
                positions: &pos,
            };
            let len = pad.unwrap_or(launcher().len() + example_binary(&e, &data).len()) + 10;
            assert!(
                len <= sprite_formats::native::aquarius::max_program(memory),
                "{tag} : {len}"
            );
        }
        // Forme canonique (bloc en haut à gauche en papier) : les 64 motifs
        // donnent les 32 codes dont le bit 0 est nul.
        let p = project(Size::new(64, 64), case_patterns).unwrap();
        let data = encode(&p).unwrap();
        let mut codes: Vec<u8> = data[2..].chunks(2).map(|c| c[0]).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 32);
        assert!(codes.iter().all(|c| c & 1 == 0));
        // Le plus grand exemple de 4 Ko ne tiendrait pas avec une rangée de plus.
        let big = project(Size::new(320, 128), case_large).unwrap();
        let data = encode(&big).unwrap();
        let pos = alice_example_positions(40, 16);
        let e = Example {
            frame: "x",
            positions: &pos,
        };
        let len = launcher().len() + example_binary(&e, &data).len() + 10;
        assert!(len > sprite_formats::native::aquarius::max_program(Memory::K4));
    }
}
