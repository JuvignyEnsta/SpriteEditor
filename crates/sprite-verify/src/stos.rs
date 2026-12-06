//! Vérification de l'export `atari-stos` (ADR-067) avec les fichiers de
//! STOS de l'utilisateur, lus dans leurs archives sans jamais être copiés
//! dans le dépôt.
//!
//! Archives cherchées dans `STOS_DIR`, sinon `~/Emulations/Atari` :
//! `stoscompiler.zip` (« STOS and Compiler » : STOS Basic 2.6, chargeur
//! `BASIC208.TOS`, accessoires `.ACB`) et l'archive de la version française
//! de Mandarin (`…mandarin_software.zip`, quatre disquettes `.STX` : STOS
//! 2.5 sur la disquette « langage », jeux et accessoires). Elles sont lues
//! par `unzip -p` ; les disquettes `.STX` par [`crate::stx`] puis
//! [`sprite_formats::native::fat12::read_files`].
//!
//! ## Étape 1 (`stos-tokens`, sans émulateur)
//!
//! - Tables des mots-clés et `minitok` de `BASIC206.BIN` (STOS 2.6) et de
//!   `BASIC205.BIN` (STOS 2.5) comparées, octet par octet, à
//!   [`sprite_formats::basic::stos::tokens`] ;
//! - chaque ligne de chaque programme (`.BAS`, `.ACB`) des archives listée
//!   ([`list_line`]) puis retokenisée ([`tokenize_line`], avec les tables
//!   des extensions `.EX?` du même dossier) et comparée à l'originale
//!   (champs remplis à l'exécution remis à zéro, [`mask_runtime`]) ; les
//!   lignes qui contiennent un flottant sont comptées à part (non
//!   produites par l'export) ;
//! - chaque banque de sprites (banque 1 des programmes, fichiers `.MBK`)
//!   décodée ([`parse_sprite_bank`]) puis réencodée ([`sprite_bank_all`])
//!   et comparée jusqu'à la fin de ses données ;
//! - chaque fichier programme reconstruit ([`program_file`]) et comparé.
//!
//! ## Étape 2 (`stos`, Hatari)
//!
//! Pour chaque cas : export `atari-stos` d'un projet de test, ligne de
//! repères (`plot`) insérée avant la boucle de l'exemple, programme placé
//! sous le nom `AUTOEXEC.BAS` (STOS le lance au démarrage : routine
//! `cd11` de `BASIC.S`, `[stos-source]`) sur une disquette FAT12 de 720 Ko
//! **temporaire** avec STOS (`AUTO\STOS.PRG` = `BASIC208.TOS` ou
//! `BASIC205.PRG`, dossier `STOS`), Hatari piloté par `hconsole` (même
//! réglage que [`crate::atari`]), captures comparées pixel par pixel à
//! l'écran attendu. La disquette (qui contient les fichiers de STOS de
//! l'utilisateur) est effacée après chaque cas.
//!
//! Dix cas : ST et STE, basse et moyenne résolution, une animation, STOS
//! 2.5 (`st-stos25`), les deux sprites les plus grands admis par le tampon
//! de dessin (`st-tampon`, `ste-tampon`) et deux cas *tapés* dans
//! l'éditeur de STOS (`st-asc-mbk` : `load` du listing `.ASC` puis de la
//! banque `.MBK` ; `st-bas-b` : `load` du `.BAS`) avec la disquette `.ST`
//! exportée, telle quelle, dans le lecteur B ; la ligne de repères est
//! alors tapée avant `run` (virgule envoyée par son code de touche, 51 :
//! la table de `hconsole` de Hatari 2.4 la traduit mal).
//!
//! Variables de diagnostic : `STOS_CASES` (étiquettes séparées par des
//! virgules), `STOS_SIZE=LxH` (taille du sprite des cas choisis, au-delà
//! des limites de l'export : banque et programme construits directement),
//! `STOS_LISTING` (programme texte tokenisé à la place de l'export, banque
//! du cas), `STOS_WAIT` (secondes avant la première capture),
//! `STOS_SHOTS` (nombre de captures).

use crate::atari::{find_hconsole, find_ste_tos, find_tos, tos_version};
use crate::stx::stx_to_st;
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Project, Rgba8, Size, SpriteRef};
use sprite_formats::basic::stos::bank::{
    Resolution, SpriteImage, parse_mbk, parse_sprite_bank, sprite_bank, sprite_bank_all,
};
use sprite_formats::basic::stos::tokenize::{
    ExtKeyword, Extensions, ProgramBank, TokenizeError, extension_table, list_line, mask_runtime,
    parse_program, program_file, tokenize_line, tokenize_program,
};
use sprite_formats::basic::stos::tokens::{KEYWORDS, Keyword, MINI_KEYWORDS};
use sprite_formats::basic::stos::{Colours, Example, Object, Params, program};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::atari::encode_palette;
use sprite_formats::native::fat12::{Fat12File, build_720k, read_files};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::model::default_palette;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Archive « STOS and Compiler ».
const COMPILER_ZIP: &str = "stoscompiler.zip";
/// Dossier des fichiers dans [`COMPILER_ZIP`].
const COMPILER_ROOT: &str = "Stos and Compiler/";
/// Fin du nom de l'archive de Mandarin.
const MANDARIN_SUFFIX: &str = "mandarin_software.zip";

/// Répertoire des archives : `STOS_DIR`, sinon `~/Emulations/Atari`.
fn stos_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("STOS_DIR") {
        return Some(PathBuf::from(p));
    }
    Some(Path::new(&std::env::var("HOME").ok()?).join("Emulations/Atari"))
}

/// Fichiers d'une archive : (nom, contenu), sans les PDF ni les dossiers.
fn zip_files(zip: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let list = Command::new("unzip")
        .arg("-Z1")
        .arg(zip)
        .output()
        .map_err(|e| format!("unzip : {e}"))?;
    if !list.status.success() {
        return Err(format!("{} : archive illisible", zip.display()));
    }
    let mut out = Vec::new();
    for name in String::from_utf8_lossy(&list.stdout).lines() {
        if name.ends_with('/') || name.to_ascii_lowercase().ends_with(".pdf") {
            continue;
        }
        // Noms mal encodés (archive de Mandarin) : extraction par motif.
        let pattern: String = name
            .chars()
            .map(|c| if c.is_ascii() { c } else { '*' })
            .collect();
        let data = Command::new("unzip")
            .args(["-p", "-C"])
            .arg(zip)
            .arg(&pattern)
            .output()
            .map_err(|e| format!("unzip : {e}"))?;
        if !data.status.success() || data.stdout.is_empty() {
            return Err(format!("{} : {name} illisible", zip.display()));
        }
        out.push((name.to_owned(), data.stdout));
    }
    Ok(out)
}

/// Archive de Mandarin dans `dir`.
fn mandarin_zip(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(MANDARIN_SUFFIX))
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Fichiers d'une disquette : (chemin `DOSSIER/NOM`, contenu).
type Files = Vec<(String, Vec<u8>)>;

/// Sources de STOS : fichiers de l'archive « STOS and Compiler » (noms
/// relatifs à son dossier) et disquettes de Mandarin (étiquette, fichiers).
struct Sources {
    compiler: Files,
    disks: Vec<(String, Files)>,
}

/// Lit les deux archives.
fn sources() -> Result<Sources, String> {
    let dir = stos_dir().ok_or("répertoire des archives de STOS introuvable (STOS_DIR)")?;
    let compiler = zip_files(&dir.join(COMPILER_ZIP))?
        .into_iter()
        .filter_map(|(n, d)| n.strip_prefix(COMPILER_ROOT).map(|n| (n.to_owned(), d)))
        .collect();
    let zip = mandarin_zip(&dir).ok_or("archive de STOS de Mandarin introuvable")?;
    let mut disks = Vec::new();
    for (name, data) in zip_files(&zip)? {
        if !name.to_ascii_lowercase().ends_with(".stx") {
            continue;
        }
        let label = name
            .rsplit('_')
            .next()
            .unwrap_or(&name)
            .trim_end_matches(".STX")
            .to_owned();
        let label = if name.contains("TOS1.62") {
            "TOS1.62_updater".to_owned()
        } else {
            label
        };
        let st = stx_to_st(&data).map_err(|e| format!("{name} : {e}"))?;
        let files = read_files(&st).map_err(|e| format!("{name} : {e}"))?;
        disks.push((label, files));
    }
    disks.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Sources { compiler, disks })
}

/// Fichier `name` (sans casse) d'une liste.
fn file<'a>(files: &'a Files, name: &str) -> Option<&'a [u8]> {
    files
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, d)| d.as_slice())
}

// ---------------------------------------------------------------------------
// Étape 1
// ---------------------------------------------------------------------------

/// Table telle qu'elle est rangée dans l'interpréteur : nom, octet(s) du
/// jeton ; octet nul final.
fn table_bytes(table: &[Keyword]) -> Vec<u8> {
    let mut out = Vec::new();
    for k in table {
        out.extend_from_slice(k.name.as_bytes());
        if k.code > 0xFF {
            out.extend(k.code.to_be_bytes());
        } else {
            out.push(k.code as u8);
        }
    }
    out.push(0);
    out
}

/// Position de la table `table` dans `bin`, ou `None`.
fn find_table(bin: &[u8], table: &[Keyword]) -> Option<usize> {
    let want = table_bytes(table);
    bin.windows(want.len()).position(|w| w == want.as_slice())
}

/// Extensions `.EXA` … `.EXZ` d'un dossier `STOS`.
fn extensions(files: &Files, folder: &str) -> Result<Extensions, String> {
    let mut tables: Vec<(u8, Vec<ExtKeyword>)> = Vec::new();
    for (name, data) in files {
        let upper = name.to_ascii_uppercase();
        let Some(rest) = upper.strip_prefix(folder) else {
            continue;
        };
        let Some((_, ext)) = rest.rsplit_once('.') else {
            continue;
        };
        if ext.len() == 3
            && ext.starts_with("EX")
            && let Some(c) = ext
                .as_bytes()
                .get(2)
                .copied()
                .filter(u8::is_ascii_uppercase)
        {
            let t = extension_table(data).map_err(|e| format!("{name} : {e}"))?;
            tables.push((c - b'A', t));
        }
    }
    tables.sort_by_key(|(n, _)| *n);
    Ok(Extensions { tables })
}

/// Bilan des programmes et des banques relus.
#[derive(Default)]
struct Tally {
    programs: usize,
    lines: usize,
    same: usize,
    floats: usize,
    bad: Vec<String>,
    banks: usize,
    banks_same: usize,
    banks_bad: Vec<String>,
    files_same: usize,
    files_other: Vec<String>,
}

/// Décode et réencode une banque de sprites.
fn check_bank(t: &mut Tally, what: &str, b: &[u8]) {
    t.banks += 1;
    match parse_sprite_bank(b) {
        Ok(d) => {
            let re = sprite_bank_all(
                [&d.images[0], &d.images[1], &d.images[2]],
                &d.palette.unwrap_or([0; 16]),
            );
            if re.len() >= d.end && b.len() >= d.end && re[..d.end] == b[..d.end] {
                t.banks_same += 1;
            } else {
                t.banks_bad.push(what.to_owned());
            }
        }
        Err(e) => t.banks_bad.push(format!("{what} : {e}")),
    }
}

/// Relit un programme : lignes, banques, fichier.
fn check_program(t: &mut Tally, what: &str, d: &[u8], ext: &Extensions) {
    let prog = match parse_program(d) {
        Ok(p) => p,
        Err(e) => {
            t.bad.push(format!("{what} : {e}"));
            return;
        }
    };
    t.programs += 1;
    for l in &prog.lines {
        t.lines += 1;
        let num = u16::from_be_bytes([l[2], l[3]]);
        match list_line(l, ext) {
            Err(TokenizeError::Float) => t.floats += 1,
            Err(e) => t.bad.push(format!("{what}, ligne {num} : {}", e.message())),
            Ok(text) => match tokenize_line(&text, ext) {
                Ok(r) if r == mask_runtime(l) => t.same += 1,
                Err(TokenizeError::Float) => t.floats += 1,
                _ => t.bad.push(format!(
                    "{what}, ligne {num} : « {} » retokenisée autrement",
                    String::from_utf8_lossy(&text)
                )),
            },
        }
    }
    for b in &prog.banks {
        if b.number == 1 && b.bytes.starts_with(&0x1986_1987u32.to_be_bytes()) {
            check_bank(t, &format!("{what}, banque 1"), &b.bytes);
        }
    }
    if program_file(&prog.lines, &prog.banks) == d {
        t.files_same += 1;
    } else {
        t.files_other.push(what.to_owned());
    }
}

/// Étape 1 : tables, programmes et banques.
fn check_tokens(src: &Sources) -> Result<(bool, Vec<String>), String> {
    let mut ok = true;
    let mut details = Vec::new();
    let mut interpreters = vec![(
        "STOS and Compiler, STOS/BASIC206.BIN".to_owned(),
        file(&src.compiler, "STOS/BASIC206.BIN").ok_or("BASIC206.BIN absent de l'archive")?,
    )];
    for (label, files) in &src.disks {
        for (name, data) in files {
            if name.to_ascii_uppercase().starts_with("STOS/BASIC")
                && name.to_ascii_uppercase().ends_with(".BIN")
            {
                interpreters.push((format!("disquette {label}, {name}"), data));
            }
        }
    }
    for (what, bin) in &interpreters {
        let main = find_table(bin, KEYWORDS);
        let mini = find_table(bin, MINI_KEYWORDS);
        ok &= main.is_some() && mini.is_some();
        details.push(format!(
            "{what} : table des {} mots-clés {} ; minitok ({} entrées) {}",
            KEYWORDS.len(),
            main.map_or("ABSENTE".into(), |p| format!("identique (octet ${p:X})")),
            MINI_KEYWORDS.len(),
            mini.map_or("ABSENTE".into(), |p| format!("identique (octet ${p:X})")),
        ));
    }
    // Programmes : archive « STOS and Compiler » (extensions de son dossier
    // STOS), puis chaque disquette (extensions de la disquette langage).
    let mut tally = Tally::default();
    let ext = extensions(&src.compiler, "STOS/")?;
    details.push(format!(
        "extensions de STOS and Compiler : {}",
        ext.tables
            .iter()
            .map(|(n, t)| format!(".EX{} ({} mots-clés)", char::from(b'A' + n), t.len()))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    for (name, data) in &src.compiler {
        if data.starts_with(b"Lionpoulos") {
            check_program(&mut tally, name, data, &ext);
        }
    }
    let langage = src
        .disks
        .iter()
        .find(|(l, _)| l == "langage")
        .map(|(_, f)| extensions(f, "STOS/"))
        .transpose()?
        .unwrap_or_default();
    for (label, files) in &src.disks {
        for (name, data) in files {
            let what = format!("{label}:{name}");
            if data.starts_with(b"Lionpoulos") {
                check_program(&mut tally, &what, data, &langage);
            } else if data.starts_with(b"Lionpoubnk")
                && let Ok((1, _, body)) = parse_mbk(data)
                && body.starts_with(&0x1986_1987u32.to_be_bytes())
            {
                check_bank(&mut tally, &what, body);
            }
        }
    }
    details.push(format!(
        "{} programmes, {} lignes : {} retokenisées à l'identique, {} avec un flottant (non produit par l'export), {} différente(s)",
        tally.programs,
        tally.lines,
        tally.same,
        tally.floats,
        tally.bad.len()
    ));
    details.extend(tally.bad.iter().take(10).map(|b| format!("  {b}")));
    details.push(format!(
        "{} banque(s) de sprites : {} réencodée(s) à l'identique{}",
        tally.banks,
        tally.banks_same,
        if tally.banks_bad.is_empty() {
            String::new()
        } else {
            format!(", différentes : {}", tally.banks_bad.join(", "))
        }
    ));
    details.push(format!(
        "fichiers programmes reconstruits à l'identique : {}/{}{}",
        tally.files_same,
        tally.programs,
        if tally.files_other.is_empty() {
            String::new()
        } else {
            format!(
                " (autres, octets sans objet après le source : {})",
                tally.files_other.join(", ")
            )
        }
    ));
    ok &=
        tally.bad.is_empty() && tally.banks_bad.is_empty() && tally.programs > 0 && tally.banks > 0;
    Ok((ok, details))
}

/// `sprite-verify stos-tokens`.
pub fn run_tokens() -> Result<Outcome, String> {
    let src = sources()?;
    let (ok, details) = check_tokens(&src)?;
    Ok(Outcome {
        name: "stos-tokens",
        ok,
        details,
    })
}

// ---------------------------------------------------------------------------
// Étape 2
// ---------------------------------------------------------------------------

/// Version de STOS lancée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Build {
    /// STOS Basic 2.6 (« STOS and Compiler ») : `BASIC208.TOS` charge
    /// `\STOS\BASIC206.BIN`.
    V26,
    /// STOS Basic 2.5 (Mandarin, disquette langage) : `BASIC205.PRG`.
    V25,
}

/// Lancement du programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Launch {
    /// Programme `.BAS` exporté (repères insérés) sous le nom
    /// `AUTOEXEC.BAS`.
    Autoexec,
    /// Disquette `.ST` exportée, telle quelle, dans le lecteur B ;
    /// commandes tapées au clavier dans l'éditeur de STOS (`hconsole`,
    /// clavier US de la TOS 1.02) : chargement des fichiers donnés
    /// (`load "B:\SPRITES.ASC"` : listing retokenisé par STOS ;
    /// `load "B:\SPRITES.MBK"` : banque 1 ; `load "B:\SPRITES.BAS"` :
    /// programme et banque), ligne de repères, `run`.
    Typed(&'static [&'static str]),
}

/// Cas exécuté dans STOS.
#[derive(Debug, Clone, Copy)]
struct Case {
    tag: &'static str,
    machine: &'static str,
    mode: &'static str,
    size: Size,
    frames: usize,
    build: Build,
    launch: Launch,
}

const CASES: [Case; 10] = [
    Case {
        tag: "st-basse",
        machine: "atari-st",
        mode: "sw-low",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "st-moyenne",
        machine: "atari-st",
        mode: "sw-med",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "st-anim",
        machine: "atari-st",
        mode: "sw-low",
        size: Size::new(32, 16),
        frames: 2,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "st-stos25",
        machine: "atari-st",
        mode: "sw-low",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V25,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "ste-basse",
        machine: "atari-ste",
        mode: "sw-low",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "ste-moyenne",
        machine: "atari-ste",
        mode: "sw-med",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    // Plus grandes zones admises par l'export (tampon de dessin de STOS :
    // 2 496 mots sur 2 500), abscisse non multiple de 16.
    Case {
        tag: "st-tampon",
        machine: "atari-st",
        mode: "sw-low",
        size: Size::new(48, 156),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "ste-tampon",
        machine: "atari-ste",
        mode: "sw-med",
        size: Size::new(112, 156),
        frames: 1,
        build: Build::V26,
        launch: Launch::Autoexec,
    },
    Case {
        tag: "st-asc-mbk",
        machine: "atari-st",
        mode: "sw-low",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Typed(&["SPRITES.ASC", "SPRITES.MBK"]),
    },
    Case {
        tag: "st-bas-b",
        machine: "atari-st",
        mode: "sw-med",
        size: Size::new(48, 21),
        frames: 1,
        build: Build::V26,
        launch: Launch::Typed(&["SPRITES.BAS"]),
    },
];

/// Largeur de l'écran d'un mode.
fn screen_width(mode: &str) -> u32 {
    if mode == "sw-med" { 640 } else { 320 }
}

/// Projet de test : couleurs distinctes (niveaux impairs sur STE, pour
/// éprouver le bit de poids faible), fond = index 0, repères = dernier
/// index ; pixels transparents en motif, frame 1 décalée.
fn test_project(case: &Case) -> Result<Project, String> {
    let (_, mode) = find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    let ste = case.machine == "atari-ste";
    for (i, e) in pal.entries.iter_mut().enumerate() {
        let i = i as u32;
        *e = if ste {
            HwColor(((((i * 7 + 1) % 16) | 1) << 8) | (((i * 3 + 5) % 16) << 4) | (15 - i))
        } else {
            HwColor(((i & 7) << 6) | (((i * 5 + 3) & 7) << 3) | ((i >> 3) * 7))
        };
    }
    let n = pal.entries.len() as u32;
    let mut p = Project::new("verif-stos", case.machine, case.mode, pal, case.size, 0)
        .map_err(|e| e.to_string())?;
    for _ in 1..case.frames {
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .map_err(|e| e.to_string())?;
    }
    p.sheets[0].sprites[0].animations[0].fps = 2.0;
    let t = mode.transparency;
    for k in 0..case.frames {
        let f = p
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(k))
            .map_err(|e| e.to_string())?;
        for pt in case.size.rect().points() {
            let (x, y) = (pt.x as u32, pt.y as u32);
            if (x * 2 + y + 3 * k as u32).is_multiple_of(5) {
                f.paint(pt, Ink::Erase, t);
            } else {
                // Index 1 … n−2 : ni le fond ni les repères.
                f.paint(
                    pt,
                    Ink::Color(1 + (x * 7 + y * 3 + 5 * k as u32) % (n - 2)),
                    t,
                );
            }
        }
    }
    Ok(p)
}

/// Programme d'une sonde : lignes tokenisées, numéro de la ligne `for`,
/// banque de sprites.
type Probe = (Vec<Vec<u8>>, u16, Vec<u8>);

/// Programme (lignes tokenisées, numéro de la ligne `for`) et banque d'un
/// sprite de taille quelconque (sonde `STOS_SIZE`), sans les limites de
/// l'export.
fn probe_program(p: &Project, case: &Case) -> Result<Probe, String> {
    let (_, mode) = find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let ste = case.machine == "atari-ste";
    let (res, regs) = if case.mode == "sw-med" {
        (Resolution::Medium, 4)
    } else {
        (Resolution::Low, 16)
    };
    let sprite = &p.sheets[0].sprites[0];
    let cc = sprite_hardware::ColorContext::for_sprite(mode, p, sprite);
    let palette: Vec<u16> = encode_palette(&cc.codes, regs, ste)
        .chunks_exact(2)
        .map(|w| u16::from_be_bytes([w[0], w[1]]))
        .collect();
    let mut images = Vec::new();
    for k in 0..case.frames {
        let f = p
            .frame(SpriteRef::new(0, 0).anim(0).frame(k))
            .map_err(|e| e.to_string())?;
        let size = f.size();
        let w = size.width.div_ceil(16) * 16;
        let mut px = Vec::new();
        for y in 0..size.height as i32 {
            for x in 0..w as i32 {
                let pt = sprite_core::Point::new(x, y);
                px.push(
                    (x < size.width as i32 && f.is_opaque(pt, mode.transparency))
                        .then(|| f.pixels.get(pt).unwrap_or(0) as u8),
                );
            }
        }
        images.push(SpriteImage::new(w as u16, size.height as u16, px).map_err(|e| e.to_string())?);
    }
    let width = screen_width(case.mode) as i32;
    let g = program(&Params {
        title: "sonde",
        resolution: res,
        colours: if ste {
            Colours::Colour
        } else {
            Colours::Palette
        },
        palette: &palette,
        images: images.len(),
        objects: &[Object {
            name: "sonde".into(),
            first: 1,
            count: images.len(),
        }],
        example: Some(Example {
            x: (width - case.size.width as i32).max(0) / 2,
            y: (200 - case.size.height as i32).max(0) / 2,
            wait: 25,
        }),
    })
    .map_err(|e| e.to_string())?;
    let mut full = [0u16; 16];
    full[..palette.len()].copy_from_slice(&palette);
    Ok((
        g.lines,
        g.example_line.ok_or("pas d'exemple")?,
        sprite_bank(res, &images, &full),
    ))
}

/// Écran attendu (index, `width` × 200) pour la frame `k`.
fn expected_screen(p: &Project, case: &Case, k: usize, width: u32) -> Result<Vec<u32>, String> {
    let (_, mode) = find_mode(case.machine, case.mode).ok_or("profil absent")?;
    let marker = p.palettes[0].entries.len() as u32 - 1;
    let mut screen = vec![0u32; (width * 200) as usize];
    for (x, y) in marks(width) {
        screen[(y * width + x) as usize] = marker;
    }
    let (x0, y0) = (
        (width - case.size.width.min(width)) / 2,
        (200 - case.size.height.min(200)) / 2,
    );
    let f = p
        .frame(SpriteRef::new(0, 0).anim(0).frame(k))
        .map_err(|e| e.to_string())?;
    for pt in f.size().rect().points() {
        if f.is_opaque(pt, mode.transparency) {
            let (x, y) = (x0 + pt.x as u32, y0 + pt.y as u32);
            if x < width && y < 200 {
                screen[(y * width + x) as usize] = f.pixels.get(pt).unwrap_or(0);
            }
        }
    }
    Ok(screen)
}

/// Repères : (0, 40) et le coin inférieur droit.
fn marks(width: u32) -> [(u32, u32); 2] {
    [(0, 40), (width - 1, 199)]
}

/// Couleurs affichées par Hatari pour les codes logiques du projet (comme
/// [`crate::atari`]) : niveau STE v (4 bits par composante) → 17v, niveau
/// ST v (3 bits par composante, code de 9 bits) → 34v.
fn shown_colours(p: &Project, ste: bool) -> Vec<Rgba8> {
    p.palettes[0]
        .entries
        .iter()
        .map(|c| {
            let level = |s: u32| -> u8 {
                if ste {
                    ((c.0 >> s & 15) * 17) as u8
                } else {
                    ((c.0 >> s & 7) * 34) as u8
                }
            };
            let (rs, gs) = if ste { (8, 4) } else { (6, 3) };
            Rgba8::rgb(level(rs), level(gs), level(0))
        })
        .collect()
}

/// Écarts entre une capture et l'écran attendu : (nombre, premier).
fn compare(
    img: &sprite_render::Image,
    screen: &[u32],
    rgb: &[Rgba8],
    width: u32,
) -> (usize, String) {
    let (sx, sy) = (img.size.width / width, img.size.height / 200);
    if sx == 0 || sy == 0 {
        return (
            screen.len(),
            format!("capture de {}×{}", img.size.width, img.size.height),
        );
    }
    let close = |a: Rgba8, b: Rgba8| {
        a.r.abs_diff(b.r) <= 4 && a.g.abs_diff(b.g) <= 4 && a.b.abs_diff(b.b) <= 4
    };
    let (mut n, mut first) = (0, String::new());
    for y in 0..200 {
        for x in 0..width {
            let want = rgb[screen[(y * width + x) as usize] as usize];
            let got = img.get(x * sx + sx / 2, y * sy).unwrap_or(Rgba8::BLACK);
            if !close(want, got) {
                if n == 0 {
                    first = format!("({x}, {y}) attendu {want:?}, capturé {got:?}");
                }
                n += 1;
            }
        }
    }
    (n, first)
}

/// Fichiers de STOS posés sur la disquette temporaire.
fn stos_files(src: &Sources, build: Build) -> Result<Vec<Fat12File>, String> {
    let mut out = Vec::new();
    match build {
        Build::V26 => {
            out.push(Fat12File {
                path: "AUTO\\STOS.PRG".into(),
                bytes: file(&src.compiler, "BASIC208.TOS")
                    .ok_or("BASIC208.TOS absent de l'archive")?
                    .to_vec(),
            });
            for (name, data) in &src.compiler {
                if let Some(rest) = name.strip_prefix("STOS/") {
                    out.push(Fat12File {
                        path: format!("STOS\\{}", rest.to_ascii_uppercase()),
                        bytes: data.clone(),
                    });
                }
            }
        }
        Build::V25 => {
            let disk = &src
                .disks
                .iter()
                .find(|(l, _)| l == "langage")
                .ok_or("disquette langage absente")?
                .1;
            for (name, data) in disk {
                let upper = name.to_ascii_uppercase();
                if upper.starts_with("AUTO/") || upper.starts_with("STOS/") {
                    out.push(Fat12File {
                        path: upper.replace('/', "\\"),
                        bytes: data.clone(),
                    });
                }
            }
        }
    }
    Ok(out)
}

/// Commandes `hconsole` qui tapent `line` puis Retour (code 28). La virgule
/// passe par son code de touche (51, clavier US) : la table de `hconsole`
/// (Hatari 2.4) l'associe par erreur à la chaîne `",` et l'envoie sinon
/// telle quelle, sans effet.
fn type_line(line: &str) -> String {
    let mut out = String::new();
    for (i, part) in line.split(',').enumerate() {
        if i > 0 {
            out.push_str("keypress 51\n");
        }
        if !part.is_empty() {
            out.push_str(&format!("text {part}\n"));
        }
    }
    out.push_str("keypress 28\n");
    out
}

/// Contexte commun aux cas.
struct Env<'a> {
    src: &'a Sources,
    dir: PathBuf,
    hconsole: PathBuf,
    st_tos: PathBuf,
    ste_tos: Option<PathBuf>,
}

/// Exécute un cas.
fn run_case(env: &Env<'_>, case: &Case) -> Result<(bool, Vec<String>), String> {
    let ste = case.machine == "atari-ste";
    let tos = if ste {
        env.ste_tos
            .clone()
            .ok_or("TOS STE (1.06 à 2.xx) introuvable (variable ATARI_TOS_STE)")?
    } else {
        env.st_tos.clone()
    };
    let mut case = *case;
    let probe = std::env::var("STOS_SIZE").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some(Size::new(w.parse().ok()?, h.parse().ok()?))
    });
    if let Some(s) = probe {
        case.size = s;
    }
    let case = &case;
    let p = test_project(case)?;
    let width = screen_width(case.mode);
    let (mut lines, for_line, banks, text_lines, data_disk) = if probe.is_some() {
        let (lines, l, bank) = probe_program(&p, case)?;
        let n = lines.len();
        let banks = vec![ProgramBank {
            number: 1,
            flag: 0x81,
            bytes: bank,
        }];
        (lines, l, banks, n, None)
    } else {
        let files =
            run_export(&p, "atari-stos", &ExportScope::Project).map_err(|e| e.to_string())?;
        let get = |suffix: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(suffix))
                .map(|f| f.bytes.clone())
                .ok_or_else(|| format!("{suffix} absent de l'export"))
        };
        let prog = parse_program(&get(".BAS")?).map_err(|e| e.to_string())?;
        let asc = String::from_utf8(get(".ASC")?).map_err(|e| e.to_string())?;
        let l = asc
            .lines()
            .find_map(|l| {
                let (n, rest) = l.split_once(' ')?;
                rest.starts_with("for I=").then(|| n.parse::<u16>().ok())?
            })
            .ok_or("pas de boucle for dans l'exemple")?;
        let n = asc.lines().count();
        (prog.lines, l, prog.banks, n, Some(get(".ST")?))
    };
    // Repères avant la boucle de l'exemple.
    let marker = p.palettes[0].entries.len() - 1;
    let [(ax, ay), (bx, by)] = marks(width);
    let marker_line = format!(
        "{} plot {ax},{ay},{marker} : plot {bx},{by},{marker}",
        for_line - 5
    );
    let extra =
        tokenize_line(marker_line.as_bytes(), &Extensions::default()).map_err(|e| e.message())?;
    let at = lines
        .iter()
        .position(|l| u16::from_be_bytes([l[2], l[3]]) == for_line)
        .ok_or("ligne for introuvable")?;
    lines.insert(at, extra);
    if let Ok(path) = std::env::var("STOS_LISTING") {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path} : {e}"))?;
        lines = tokenize_program(&text).map_err(|e| e.to_string())?;
    }
    let tag = case.tag;
    let mut disk = stos_files(env.src, case.build)?;
    // Commandes tapées (cas `Typed`) : texte, puis Retour (code 28).
    let mut typed = String::new();
    let mut disk_b: Option<PathBuf> = None;
    match case.launch {
        Launch::Autoexec => {
            let autoexec = program_file(&lines, &banks);
            std::fs::write(env.dir.join(format!("autoexec-{tag}.bas")), &autoexec)
                .map_err(|e| e.to_string())?;
            disk.push(Fat12File {
                path: "AUTOEXEC.BAS".into(),
                bytes: autoexec,
            });
        }
        Launch::Typed(files) => {
            // Disquette de données exportée telle quelle, dans le lecteur B.
            let data = data_disk.ok_or("pas de disquette exportée (sonde)")?;
            let path = std::path::absolute(env.dir.join(format!("donnees-{tag}.st")))
                .map_err(|e| e.to_string())?;
            std::fs::write(&path, data).map_err(|e| e.to_string())?;
            disk_b = Some(path);
            for name in files {
                typed.push_str(&type_line(&format!("load \"B:\\{name}\"")));
                typed.push_str("sleep 10\n");
            }
            typed.push_str(&type_line(&marker_line));
            typed.push_str("sleep 2\n");
            typed.push_str(&type_line("run"));
        }
    }
    let floppy =
        std::path::absolute(env.dir.join(format!("{tag}.st"))).map_err(|e| e.to_string())?;
    std::fs::write(
        &floppy,
        build_720k(&disk, |_| {}).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let screens: Vec<Vec<u32>> = (0..case.frames)
        .map(|k| expected_screen(&p, case, k, width))
        .collect::<Result<_, _>>()?;
    let rgb = shown_colours(&p, ste);
    // Hatari.
    let home = env.dir.join(format!("home-{tag}"));
    let shots =
        std::path::absolute(env.dir.join(format!("captures-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&shots).map_err(|e| e.to_string())?;
    let wait: f64 = std::env::var("STOS_WAIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30.0);
    let count: usize = std::env::var("STOS_SHOTS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(if case.frames > 1 { 8 } else { 3 });
    let mut script = format!("sleep {wait}\n{typed}");
    if !typed.is_empty() {
        script.push_str(&format!("sleep {}\n", wait / 3.0));
    }
    for _ in 0..count {
        script.push_str("screenshot\nsleep 0.7\n");
    }
    script.push_str("kill\n");
    let script_path = env.dir.join(format!("hconsole-{tag}.txt"));
    std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
    let status = crate::capture::on_display("timeout")?
        .args([
            "-s",
            "KILL",
            &format!("{}", 2 * wait as u64 + 90),
            "python3",
            "-I",
        ])
        .arg(&env.hconsole)
        .arg(&script_path)
        .args(["--exit", "--", "--tos"])
        .arg(&tos)
        .args([
            "--machine",
            if ste { "ste" } else { "st" },
            "--monitor",
            "rgb",
            "--disk-a",
        ])
        .arg(&floppy)
        .args(
            disk_b
                .iter()
                .flat_map(|b| [std::ffi::OsStr::new("--disk-b"), b.as_os_str()]),
        )
        .args([
            "--fast-boot",
            "on",
            "--fastfdc",
            "on",
            "--sound",
            "off",
            "--screenshot-dir",
        ])
        .arg(&shots)
        .args([
            "--borders",
            "off",
            "--zoom",
            "1",
            "--statusbar",
            "off",
            "--drive-led",
            "off",
            "--crop",
            "on",
            "--confirm-quit",
            "off",
            "-w",
        ])
        .env("HOME", &home)
        .current_dir(&env.dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string());
    // Disquette (fichiers de STOS de l'utilisateur) et état de Hatari
    // effacés après chaque cas, quel que soit le résultat.
    std::fs::remove_file(&floppy).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&home);
    let status = status?;
    let mut seen = vec![0usize; case.frames];
    let mut best: Option<(usize, String)> = None;
    let mut taken = 0;
    for i in 1..=count {
        let Ok(bytes) = std::fs::read(shots.join(format!("grab{i:04}.png"))) else {
            continue;
        };
        let img = decode_png(&bytes).map_err(|e| e.to_string())?;
        taken += 1;
        for (k, s) in screens.iter().enumerate() {
            let r = compare(&img, s, &rgb, width);
            if r.0 == 0 {
                seen[k] += 1;
            } else if best.as_ref().is_none_or(|b| r.0 < b.0) {
                best = Some(r);
            }
        }
    }
    let ok = taken > 0 && seen.iter().all(|&n| n > 0);
    let mut details = vec![format!(
        "{tag} ({} {}, {:?}, sprite {}×{}, {} frame(s), TOS {:04X}) : programme de {} lignes",
        case.machine,
        case.mode,
        case.build,
        case.size.width,
        case.size.height,
        case.frames,
        tos_version(&tos).unwrap_or(0),
        text_lines
    )];
    if ok {
        details.push(format!(
            "  écran STOS ↔ attendu ({width}×200) : 0 pixel différent ; captures identiques par frame : {seen:?} sur {taken}"
        ));
    } else {
        details.push(format!(
            "  écran STOS jamais identique à l'attendu ({taken} capture(s), {status}) ; meilleure : {}",
            best.map_or("aucune".into(), |(n, d)| format!("{n} pixel(s) différent(s), premier {d}"))
        ));
    }
    Ok((ok, details))
}

/// `sprite-verify stos` : étapes 1 et 2.
pub fn run() -> Result<Outcome, String> {
    let src = sources()?;
    let (mut ok, mut details) = check_tokens(&src)?;
    if !crate::has("hatari") {
        return Err("outil manquant : hatari".into());
    }
    let env = Env {
        src: &src,
        dir: work_dir("stos")?,
        hconsole: find_hconsole().ok_or("hconsole (Hatari) introuvable")?,
        st_tos: find_tos().ok_or("image TOS introuvable (variable ATARI_TOS)")?,
        ste_tos: std::env::var("ATARI_TOS_STE")
            .ok()
            .map(PathBuf::from)
            .or_else(find_ste_tos),
    };
    details.push(format!(
        "TOS ST : {} ; TOS STE : {}",
        env.st_tos.display(),
        env.ste_tos
            .as_ref()
            .map_or("introuvable".into(), |p| p.display().to_string())
    ));
    let only = std::env::var("STOS_CASES").ok();
    for case in CASES.iter().filter(|c| {
        only.as_deref()
            .is_none_or(|o| o.split(',').any(|t| t == c.tag))
    }) {
        match run_case(&env, case) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{} : erreur : {e}", case.tag));
            }
        }
    }
    details.push(format!("captures : {}", env.dir.display()));
    Ok(Outcome {
        name: "stos",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les projets des cas sont conformes et s'exportent avec leur
    /// exemple ; les écrans attendus contiennent repères et sprite ; la
    /// frappe d'une ligne passe la virgule par son code de touche (sans
    /// émulateur ni fichiers de STOS).
    #[test]
    fn test_projects_and_typing() {
        for case in &CASES {
            let p = test_project(case).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} : {r:?}", case.tag);
            let files = run_export(&p, "atari-stos", &ExportScope::Project).unwrap();
            let bas = files.iter().find(|f| f.name.ends_with(".BAS")).unwrap();
            let prog = parse_program(&bas.bytes).unwrap();
            assert_eq!(prog.banks.len(), 1, "{}", case.tag);
            let width = screen_width(case.mode);
            let screen = expected_screen(&p, case, 0, width).unwrap();
            let marker = p.palettes[0].entries.len() as u32 - 1;
            assert_eq!(screen[(40 * width) as usize], marker, "{}", case.tag);
            assert!(
                screen.iter().any(|&v| v != 0 && v != marker),
                "{}",
                case.tag
            );
        }
        assert_eq!(
            type_line("plot 0,40,15"),
            "text plot 0\nkeypress 51\ntext 40\nkeypress 51\ntext 15\nkeypress 28\n"
        );
        // Table rangée comme dans l'interpréteur : jetons à deux octets.
        let t = table_bytes(MINI_KEYWORDS);
        assert_eq!(&t[..3], b"to\x80");
        assert!(t.ends_with(b"as\xA0\xD3\0"));
        assert_eq!(
            find_table(&[b"xx".as_slice(), &t].concat(), MINI_KEYWORDS),
            Some(2)
        );
    }
}
