//! Vérification des exports **`amiga-amos`** (AMOS The Creator V1.2,
//! ADR-064) et **`amiga-amospro`** (AMOS Professional 2.00, ADR-065) avec
//! les vraies disquettes de l'utilisateur, **lues seulement** ; aucune
//! n'est copiée dans le dépôt.
//!
//! Disquettes d'AMOS 1.2 : variable `AMOS_DISKS` (répertoire), sinon
//! `~/Emulations/Amiga` ; fichiers `amos program disk.adf` (obligatoire),
//! `amos data disk.adf` et `amos extras disk.adf` (facultatifs).
//! Disquettes d'AMOS Professional : variable `AMOSPRO_DISKS`, sinon
//! `~/Emulations/Amiga` ; toute image `.adf` du répertoire, ou `.adf`
//! contenue dans une archive `.zip` dont le nom contient « AMOS » (lue en
//! mémoire par `unzip -p`), dont le volume commence par `AMOSPro_` ;
//! `AMOSPro_System` est obligatoire, les autres (`AMOSPro_Tutorial`,
//! `AMOSPro_Examples`, `AMOSPro_Accessories`, `AMOSPro_Productivity1` et
//! `2`, `AMOSPro_Extras` du compilateur) facultatives.
//!
//! Étape 1, sans émulateur ([`check_tokens`]) :
//! - AMOS 1.2 : la table des mots-clés est relue dans l'exécutable
//!   `AMOS1.2` de la disquette programme (origine `$E4B4`) et comparée
//!   entrée par entrée à `sprite_formats::basic::amos::tokens::KEYWORDS` ;
//! - AMOS Professional : la table est relue dans `APSystem/AMOSPro.Lib`
//!   (origine calculée depuis l'en-tête du segment de code, `$C40`) ; les
//!   entrées d'AMOS 1.2 sont comparées à `KEYWORDS` (jeton, nom, variante ;
//!   les signatures qui diffèrent doivent garder la même forme), les
//!   suivantes à `PRO_KEYWORDS` ; les opérateurs, absents de la
//!   bibliothèque, sont relus dans `APSystem/AMOSPro_Editor` (table qui
//!   précède son marqueur de fin, jetons négatifs) ;
//! - chaque programme `.AMOS` des disquettes est listé
//!   ([`list_source`]), retokenisé ([`tokenize_program`], mots-clés de la
//!   version vérifiée) et comparé ligne par ligne à l'original, champs
//!   calculés par la phase de test d'AMOS mis à zéro
//!   ([`mask_test_fields`]) ; les lignes qui emploient une extension
//!   (`$004E`) sont comptées à part. Les listings sont écrits dans
//!   `target/verify/amos-tokens/` ou `target/verify/amospro-tokens/`.
//!
//! Étape 2, dans AMOS sous FS-UAE ([`run`]) : pour chaque cas de [`CASES`]
//! (sprites de 3 et 15 couleurs, sprite de 126 lignes, sprites de 127 et
//! 256 lignes et image de 64×256 avec `Set Sprite Buffer`, image de 64 pixels sur
//! sprites consécutifs, animation de deux frames, bobs en 16 et 32
//! couleurs, haute résolution, Extra Half-Brite et HAM6), le projet de
//! test est exporté **avec son exemple** ; une ligne de repères (couleur
//! de fond `$124`, points `$963` en (0, 40) et (largeur − 1, 255)) est
//! insérée, tokenisée, avant la ligne `Do`. Le programme devient
//! `AUTOEXEC.AMOS` d'une **copie temporaire** de la disquette programme
//! d'AMOS 1.2, ou `AutoExec.AMOS` d'une copie de la disquette
//! `AMOSPro_System` (fichier que la routine de démarrage d'AMOS
//! Professional charge et lance avant l'éditeur, dans le répertoire
//! courant : la racine de la disquette d'amorçage), bloc d'amorçage et nom
//! de volume conservés, écrite dans `target/verify/amos/` et effacée après
//! le cas ; FS-UAE (A500, Kickstart 1.3, 512 Kio de mémoire Chip et
//! 512 Kio de mémoire lente, même lancement que la cible `amiga`, dans le
//! Xephyr de `sprite-verify`) démarre AMOS, qui charge et lance le
//! programme. Les captures sont comparées, pixel par pixel, à l'écran
//! attendu de chaque frame, calculé depuis le projet (et non depuis
//! l'export).
//!
//! Variables de diagnostic : `AMOS_CASES` (étiquettes des cas à exécuter,
//! séparées par des virgules), `AMOS_WAIT` (attente maximale par cas, en
//! secondes, 150 par défaut), `AMOS_LISTING` (programme texte à tokeniser
//! et lancer à la place du programme exporté, avec la banque du cas),
//! `AMOS_HEIGHT` (hauteur du sprite du cas `haut126`, pour sonder la
//! limite du tampon des sprites ; au-delà de ce que l'export admet, la
//! banque est construite directement depuis le projet et le programme est
//! celui du sprite de 126 lignes), `AMOS_SSB` (valeur de
//! `Set Sprite Buffer` imposée, instruction ajoutée avant `Screen Open` si
//! l'export ne l'écrit pas).

use crate::amiga::{BACKGROUND, MARKER, find_fsuae, find_kickstart, rgb12};
use crate::capture::{capture_window, close_windows};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef};
use sprite_formats::basic::amos::Version;
use sprite_formats::basic::amos::bank::{
    SpriteImage, amos_file, parse_amos_file, parse_sprite_bank, sprite_bank,
};
use sprite_formats::basic::amos::tokenize::{
    TK_BIN, TK_DOUBLE, TK_EXTENSION, TK_FLOAT, TK_HEX, TK_INT, TK_LABEL_REF, TK_QUOTE_REM, TK_REM,
    TK_STRING, TK_STRING_QUOTE, extra_len, list_source, mask_test_fields, split_lines,
    tokenize_program,
};
use sprite_formats::basic::amos::tokens::{KEYWORDS, Keyword, PRO_KEYWORDS};
use sprite_formats::export::{ExportScope, run_export};
use sprite_formats::native::adf::{AdfEntry, build_ofs, read_ofs, volume_name};
use sprite_formats::png_io::decode_png;
use sprite_hardware::find_mode;
use sprite_hardware::ham::{HamMode, HamOp, code_of, rgba_of};
use sprite_hardware::model::default_palette;
use sprite_hardware::profiles::amiga::{half_brite, is_hires, planes};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Logiciel vérifié.
#[derive(Debug, Clone, Copy)]
struct Target {
    /// Version d'AMOS.
    version: Version,
    /// Exporteur vérifié.
    exporter: &'static str,
    /// Nom de la vérification (`sprite-verify <nom>`).
    name: &'static str,
    /// Nom de l'étape 1 seule.
    tokens_name: &'static str,
    /// Préfixe des fichiers de travail.
    prefix: &'static str,
    /// Nom donné au programme sur la disquette d'amorçage.
    autoexec: &'static str,
}

const CREATOR: Target = Target {
    version: Version::Creator,
    exporter: "amiga-amos",
    name: "amos",
    tokens_name: "amos-tokens",
    prefix: "amos",
    autoexec: "AUTOEXEC.AMOS",
};

const PROFESSIONAL: Target = Target {
    version: Version::Professional,
    exporter: "amiga-amospro",
    name: "amospro",
    tokens_name: "amospro-tokens",
    prefix: "amospro",
    autoexec: "AutoExec.AMOS",
};

/// Répertoire des disquettes (variable `var`, sinon `~/Emulations/Amiga`).
fn disks_dir(var: &str) -> Option<PathBuf> {
    if let Ok(p) = std::env::var(var) {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join("Emulations/Amiga"))
}

/// Disquette d'AMOS (image et nom court).
struct Disk {
    /// Nom court (`program`, `AMOSPro_System`…).
    label: String,
    /// Image ADF.
    image: Vec<u8>,
    /// Fichier d'origine (rapport).
    origin: String,
}

/// Disquettes d'AMOS 1.2 : la disquette programme d'abord (obligatoire).
fn creator_disks(details: &mut Vec<String>) -> Result<Vec<Disk>, String> {
    let dir =
        disks_dir("AMOS_DISKS").ok_or("répertoire des disquettes AMOS inconnu (AMOS_DISKS)")?;
    let mut out = Vec::new();
    for which in ["program", "data", "extras"] {
        let path = dir.join(format!("amos {which} disk.adf"));
        match std::fs::read(&path) {
            Ok(image) => out.push(Disk {
                label: which.into(),
                image,
                origin: path.display().to_string(),
            }),
            Err(e) if which == "program" => return Err(format!("{} : {e}", path.display())),
            Err(e) => details.push(format!(
                "disquette {which} ignorée : {} : {e}",
                path.display()
            )),
        }
    }
    Ok(out)
}

/// Taille d'une disquette double densité (880 Kio).
const ADF_SIZE: usize = 901_120;

/// Disquettes d'AMOS Professional, triées par nom de volume,
/// `AMOSPro_System` d'abord (obligatoire).
fn pro_disks(details: &mut Vec<String>) -> Result<Vec<Disk>, String> {
    let dir = disks_dir("AMOSPRO_DISKS")
        .ok_or("répertoire des disquettes AMOS Professional inconnu (AMOSPRO_DISKS)")?;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| format!("{} : {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    let mut out: Vec<Disk> = Vec::new();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        let image = if lower.ends_with(".adf") {
            std::fs::read(&path).map_err(|e| format!("{} : {e}", path.display()))?
        } else if lower.ends_with(".zip") && name.contains("AMOS") && crate::has("unzip") {
            // Archive lue en mémoire (aucune copie de la disquette).
            let out = std::process::Command::new("unzip")
                .arg("-p")
                .arg(&path)
                .stderr(Stdio::null())
                .output()
                .map_err(|e| format!("unzip : {e}"))?;
            out.stdout
        } else {
            continue;
        };
        if image.len() != ADF_SIZE {
            continue;
        }
        let Ok(label) = volume_name(&image) else {
            continue;
        };
        if label.starts_with("AMOSPro_") && !out.iter().any(|d| d.label == label) {
            out.push(Disk {
                label,
                image,
                origin: path.display().to_string(),
            });
        }
    }
    out.sort_by_key(|d| (d.label != "AMOSPro_System", d.label.clone()));
    if out.first().is_none_or(|d| d.label != "AMOSPro_System") {
        return Err(format!(
            "disquette AMOSPro_System introuvable dans {} (image .adf, ou .zip dont le nom contient « AMOS » ; variable AMOSPRO_DISKS)",
            dir.display()
        ));
    }
    details.push(format!(
        "disquettes : {}",
        out.iter()
            .map(|d| d.label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok(out)
}

impl Target {
    /// Disquettes du logiciel, disquette d'amorçage d'abord.
    fn disks(&self, details: &mut Vec<String>) -> Result<Vec<Disk>, String> {
        match self.version {
            Version::Creator => creator_disks(details),
            Version::Professional => pro_disks(details),
        }
    }
}

/// Entrée de table relue : (jeton, nom, signature, variante).
type Entry = (u16, String, String, bool);

/// Table des mots-clés relue dans un exécutable ou une bibliothèque AMOS :
/// entrées depuis l'octet `start`, jetons comptés depuis `origin`, même
/// règle que `tokens.rs`. Retourne aussi l'octet du mot nul final.
fn table_from_executable(exe: &[u8], origin: usize, start: usize) -> (Vec<Entry>, usize) {
    let mut out = Vec::new();
    let mut i = start;
    let mut chain: Option<String> = None;
    while i + 4 < exe.len() && (exe[i] != 0 || exe[i + 1] != 0) {
        let code = (i.wrapping_sub(origin) & 0xFFFF) as u16;
        i += 4;
        let n = exe[i..]
            .iter()
            .position(|&b| b >= 0x80)
            .map_or(0, |p| p + 1);
        let name = &exe[i..i + n];
        let m = exe[i + n..]
            .iter()
            .position(|&b| b >= 0xFD)
            .map_or(0, |p| p + 1);
        let sig = &exe[i + n..i + n + m];
        i += n + m;
        i += i & 1;
        let term = sig.last().copied().unwrap_or(0xFF);
        let sig_text = String::from_utf8_lossy(&sig[..m.saturating_sub(1)]).into_owned();
        let (text, alternative) = if name == [0x80] {
            match &chain {
                Some(c) => (c.clone(), true),
                None => {
                    chain = None;
                    continue;
                }
            }
        } else {
            let mut t: Vec<u8> = name.to_vec();
            if let Some(l) = t.last_mut() {
                *l &= 0x7F;
            }
            let s = String::from_utf8_lossy(&t).into_owned();
            (s.strip_prefix('!').map_or(s.clone(), str::to_owned), false)
        };
        chain = matches!(term, 0xFE | 0xFD).then(|| text.clone());
        out.push((code, text, sig_text, alternative));
    }
    (out, i)
}

fn entries_of(table: &[Keyword]) -> Vec<Entry> {
    table
        .iter()
        .map(|k| {
            (
                k.code,
                k.name.to_owned(),
                k.signature.to_owned(),
                k.alternative,
            )
        })
        .collect()
}

/// Nombre d'entrées différentes de deux tables (même rang).
fn table_diff(a: &[Entry], b: &[Entry]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x != y).count() + a.len().abs_diff(b.len())
}

/// Forme d'une signature (types remplacés par `0`, genre omis), comme le
/// tokeniseur : deux signatures de même forme mènent à la même variante.
fn shape(sig: &str) -> String {
    let skip = if sig.starts_with('V') { 2 } else { 1 };
    sig.chars()
        .skip(skip)
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Table d'AMOS 1.2 relue dans l'exécutable `AMOS1.2`.
fn creator_table(boot: &[AdfEntry], details: &mut Vec<String>) -> Result<bool, String> {
    let exe = boot
        .iter()
        .find(|e| e.path == "AMOS1.2")
        .and_then(|e| e.data.as_ref())
        .ok_or("AMOS1.2 absent de la disquette programme")?;
    let (table, _) = table_from_executable(exe, 0xE4B4, 0xE3F2);
    let diff = table_diff(&table, &entries_of(KEYWORDS));
    details.push(format!(
        "table des mots-clés relue dans AMOS1.2 : {} entrées, {diff} différence(s) avec tokens.rs",
        table.len()
    ));
    Ok(diff == 0)
}

/// Jetons factices de `AMOSPro.Lib` (écartés comme dans amostools).
const PRO_DUMMIES: [u16; 2] = [0x2562, 0x293A];

/// Table d'AMOS Professional relue dans `AMOSPro.Lib` et
/// `AMOSPro_Editor` (opérateurs).
fn pro_table(boot: &[AdfEntry], details: &mut Vec<String>) -> Result<bool, String> {
    let file = |p: &str| {
        boot.iter()
            .find(|e| e.path.eq_ignore_ascii_case(p))
            .and_then(|e| e.data.as_ref())
            .ok_or(format!("{p} absent de la disquette AMOSPro_System"))
    };
    let lib = file("APSystem/AMOSPro.Lib")?;
    // Fichier à hunks (HUNK_HEADER, puis HUNK_CODE à l'octet 24) ; le code
    // commence à l'octet 32 par quatre mots longs (le premier : taille de
    // la routine d'initialisation) et un mot ; « AP20 » les suit en 2.00.
    if be32(lib, 0) != Some(0x3F3) || be32(lib, 24) != Some(0x3E9) {
        return Err("AMOSPro.Lib : en-tête de fichier exécutable inattendu".into());
    }
    let mut origin = be32(lib, 32).ok_or("AMOSPro.Lib tronqué")? + 32 + 18;
    let ap20 = lib.get(50..54) == Some(b"AP20");
    if ap20 {
        origin += 4;
    }
    let (table, _) = table_from_executable(lib, origin, origin);
    let table: Vec<Entry> = table
        .into_iter()
        .filter(|e| !e.1.trim().is_empty() && !PRO_DUMMIES.contains(&e.0))
        .collect();
    let first_pro = PRO_KEYWORDS.first().map_or(u16::MAX, |k| k.code);
    let (common, added): (Vec<Entry>, Vec<Entry>) =
        table.into_iter().partition(|e| e.0 < first_pro);
    let ours: Vec<Entry> = entries_of(KEYWORDS)
        .into_iter()
        .filter(|e| (e.0 as i16) >= 0)
        .collect();
    let without_sig = |v: &[Entry]| -> Vec<(u16, String, bool)> {
        v.iter().map(|e| (e.0, e.1.clone(), e.3)).collect()
    };
    let common_diff = without_sig(&common)
        .iter()
        .zip(&without_sig(&ours))
        .filter(|(a, b)| a != b)
        .count()
        + common.len().abs_diff(ours.len());
    let sig_changed: Vec<&Entry> = common
        .iter()
        .zip(&ours)
        .filter(|(a, b)| a.2 != b.2)
        .map(|(a, _)| a)
        .collect();
    let shape_changed = common
        .iter()
        .zip(&ours)
        .filter(|(a, b)| shape(&a.2) != shape(&b.2))
        .count();
    let added_diff = table_diff(&added, &entries_of(PRO_KEYWORDS));
    // Opérateurs : table de l'éditeur, terminée par un mot long nul ;
    // jetons = décalages négatifs depuis ce mot.
    let editor = file("APSystem/AMOSPro_Editor")?;
    let pattern = [b' ', b'x', b'o', b'r', b' ' | 0x80];
    let at = editor
        .windows(pattern.len())
        .position(|w| w == pattern)
        .and_then(|p| p.checked_sub(4))
        .ok_or("AMOSPro_Editor : table des opérateurs introuvable")?;
    let (ops, end) = table_from_executable(editor, at, at);
    let ops: Vec<Entry> = ops
        .into_iter()
        .map(|(c, n, s, a)| ((usize::from(c) + at).wrapping_sub(end) as u16, n, s, a))
        .collect();
    let our_ops: Vec<Entry> = entries_of(KEYWORDS)
        .into_iter()
        .filter(|e| (e.0 as i16) < 0)
        .collect();
    let ops_diff = table_diff(&ops, &our_ops);
    details.push(format!(
        "AMOSPro.Lib ({}) : {} entrées d'AMOS 1.2, {common_diff} différence(s) de jeton, de nom ou de variante avec KEYWORDS ; {} signature(s) différente(s) ({}), {shape_changed} de forme différente",
        if ap20 { "en-tête AP20" } else { "sans AP20" },
        common.len(),
        sig_changed.len(),
        sig_changed
            .iter()
            .map(|e| format!("{} {}", e.1.trim(), e.2))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    details.push(format!(
        "AMOSPro.Lib : {} mots-clés ajoutés par AMOS Professional (jetons ${:04X}–${:04X}, factices ${:04X} et ${:04X} écartés), {added_diff} différence(s) avec PRO_KEYWORDS",
        added.len(),
        added.first().map_or(0, |e| e.0),
        added.last().map_or(0, |e| e.0),
        PRO_DUMMIES[0],
        PRO_DUMMIES[1]
    ));
    details.push(format!(
        "AMOSPro_Editor : {} opérateurs (jetons ${:04X}–${:04X}), {ops_diff} différence(s) avec KEYWORDS",
        ops.len(),
        ops.first().map_or(0, |e| e.0),
        ops.last().map_or(0, |e| e.0)
    ));
    Ok(common_diff == 0 && shape_changed == 0 && added_diff == 0 && ops_diff == 0)
}

/// Étape 1 : table des mots-clés et aller-retour des programmes des
/// disquettes. Retourne (réussi, détails).
fn check_tokens(t: Target) -> Result<(bool, Vec<String>), String> {
    let mut details = Vec::new();
    let disks = t.disks(&mut details)?;
    let boot = read_ofs(&disks[0].image).map_err(|e| format!("{} : {e}", disks[0].origin))?;
    let table_ok = match t.version {
        Version::Creator => creator_table(&boot, &mut details)?,
        Version::Professional => pro_table(&boot, &mut details)?,
    };
    let dir = work_dir(t.tokens_name)?;
    let mut files = Vec::new();
    for disk in &disks {
        let entries = read_ofs(&disk.image).map_err(|e| format!("{} : {e}", disk.origin))?;
        files.extend(
            entries
                .into_iter()
                .filter(|e| e.path.to_ascii_lowercase().ends_with(".amos"))
                .filter_map(|e| Some((format!("{}/{}", disk.label, e.path), e.data?))),
        );
    }
    let (mut total, mut same, mut variant, mut ext, mut floats, mut typed13, mut failed_files) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut first_diffs = Vec::new();
    for (name, data) in &files {
        let mut reported = false;
        let f = match parse_amos_file(data) {
            Ok(f) => f,
            Err(e) => {
                failed_files += 1;
                first_diffs.push(format!("{name} : {e}"));
                continue;
            }
        };
        let listing = list_source(&f.source).map_err(|e| format!("{name} : {e}"))?;
        let out_name = name.replace(['/', ' ', '\''], "_");
        // Écriture facultative (comparaison avec listamos).
        let _ = std::fs::write(dir.join(format!("{out_name}.txt")), listing.as_bytes());
        let original = split_lines(&f.source).map_err(|e| format!("{name} : {e}"))?;
        // Table de la version vérifiée pour tous les programmes : AMOS
        // Professional garde l'en-tête « AMOS Basic » d'un programme 1.3
        // qu'il réenregistre, même complété de lignes vides et de ses
        // mots-clés (`Ntsc`, `Amos To Back`). Les lignes saisies dans
        // AMOS 1.3 gardent leurs jetons : un nom devenu mot-clé d'AMOS
        // Professional (`Err$`) y reste une variable ; une ligne différente
        // est donc aussi retokenisée seule avec la table d'AMOS 1.2.
        let again = match tokenize_program(&listing, t.version) {
            Ok(s) => s,
            Err(e) => {
                failed_files += 1;
                first_diffs.push(format!("{name} : {e}"));
                continue;
            }
        };
        let again = split_lines(&again).map_err(|e| format!("{name} : {e}"))?;
        let text_lines: Vec<&str> = listing.lines().collect();
        for (k, line) in original.iter().enumerate() {
            total += 1;
            let uses_ext = line
                .chunks(2)
                .skip(1)
                .any(|w| w.len() == 2 && u16::from_be_bytes([w[0], w[1]]) == TK_EXTENSION);
            // Indentation 0 (lignes de quelques programmes d'AMOS
            // Professional) et 1 s'affichent de la même façon : confondues.
            let masked = |l: &[u8], heads: bool| {
                mask_test_fields(l, heads).map(|mut m| {
                    m[1] = m[1].max(1);
                    m
                })
            };
            let a = masked(line, false).map_err(|e| format!("{name} : {e}"))?;
            let b = again
                .get(k)
                .map(|l| masked(l, false))
                .transpose()
                .map_err(|e| e.to_string())?;
            let heads_equal = || -> Result<bool, String> {
                let ha = masked(line, true).map_err(|e| e.to_string())?;
                let hb = again
                    .get(k)
                    .map(|l| masked(l, true))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                Ok(hb.as_ref() == Some(&ha))
            };
            if b.as_ref() == Some(&a) {
                same += 1;
            } else if heads_equal()? {
                variant += 1;
            } else if b.as_deref().is_some_and(|b| floats_close(&a, b)) {
                floats += 1;
            } else if t.version == Version::Professional
                && text_lines.get(k).is_some_and(|l| {
                    tokenize_program(l, Version::Creator)
                        .ok()
                        .and_then(|c| masked(&c, false).ok())
                        .is_some_and(|c| c == a)
                })
            {
                typed13 += 1;
            } else if uses_ext {
                ext += 1;
            } else if !reported && first_diffs.len() < 60 {
                reported = true;
                first_diffs.push(format!(
                    "{name} ligne {} : {:?}\n      original {}\n      retokenisé {}",
                    k + 1,
                    text_lines.get(k).unwrap_or(&""),
                    hex(&a),
                    b.as_deref().map_or("absente".into(), hex)
                ));
            }
        }
    }
    details.push(format!(
        "{} programme(s) .AMOS des disquettes : {total} lignes, {same} identiques après retokenisation \
         (champs de la phase de test mis à zéro), {variant} identiques à la variante près (l'original garde \
         l'entrée de tête d'un mot-clé que la phase de test n'a pas encore résolu, ou l'inverse), {floats} identiques \
         à un bit de mantisse près sur un flottant (conversion décimale d'AMOS), {typed13} identiques avec la \
         table d'AMOS 1.2 (lignes saisies dans AMOS 1.3), {ext} avec une extension (non retokenisées), {} autre(s) \
         écart(s), {failed_files} fichier(s) illisible(s)",
        files.len(),
        total - same - variant - floats - typed13 - ext
    ));
    details.extend(first_diffs);
    details.push(format!("listings : {}", dir.display()));
    Ok((
        table_ok && same + variant + floats + typed13 + ext == total && failed_files == 0,
        details,
    ))
}

/// Positions des valeurs des flottants simple précision d'une ligne
/// tokenisée.
fn float_payloads(line: &[u8]) -> Vec<usize> {
    let byte = |i: usize| usize::from(line.get(i).copied().unwrap_or(0));
    let mut out = Vec::new();
    let mut p = 2;
    while p + 1 < line.len() {
        let t = u16::from_be_bytes([line[p], line[p + 1]]);
        if t == 0 {
            break;
        }
        p += 2;
        p += match t {
            _ if t <= TK_LABEL_REF => 4 + byte(p + 2) + (byte(p + 2) & 1),
            TK_FLOAT => {
                out.push(p);
                4
            }
            TK_BIN | TK_HEX | TK_INT | TK_EXTENSION => 4,
            TK_DOUBLE => 8,
            TK_STRING | TK_STRING_QUOTE => {
                let n = byte(p) << 8 | byte(p + 1);
                2 + n + (n & 1)
            }
            TK_REM | TK_QUOTE_REM => 2 + byte(p + 1) + (byte(p + 1) & 1),
            _ => extra_len(t),
        };
    }
    out
}

/// Vrai si deux lignes ne diffèrent que par des flottants d'une unité du
/// dernier bit de mantisse (même exposant) : la conversion décimale
/// d'AMOS n'arrondit pas toujours au plus proche (`73.875` donne
/// `$93BFFF47`, valeur exacte `$93C00047`).
fn floats_close(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut b2 = b.to_vec();
    for p in float_payloads(a) {
        let (Some(x), Some(y)) = (a.get(p..p + 4), b.get(p..p + 4)) else {
            return false;
        };
        let (x, y) = (
            u32::from_be_bytes([x[0], x[1], x[2], x[3]]),
            u32::from_be_bytes([y[0], y[1], y[2], y[3]]),
        );
        if x & 0xFF != y & 0xFF || (x >> 8).abs_diff(y >> 8) > 1 {
            return false;
        }
        b2[p..p + 4].copy_from_slice(&a[p..p + 4]);
    }
    b2 == a
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

/// Étape 1 seule (`sprite-verify amos-tokens` ou `amospro-tokens`), sans
/// émulateur.
fn tokens_outcome(t: Target) -> Result<Outcome, String> {
    let (ok, details) = check_tokens(t)?;
    Ok(Outcome {
        name: t.tokens_name,
        ok,
        details,
    })
}

/// `sprite-verify amos-tokens`.
pub fn run_tokens() -> Result<Outcome, String> {
    tokens_outcome(CREATOR)
}

/// `sprite-verify amospro-tokens`.
pub fn run_pro_tokens() -> Result<Outcome, String> {
    tokens_outcome(PROFESSIONAL)
}

// ---------------------------------------------------------------------------
// Étape 2 : exécution dans AMOS The Creator V1.2 ou AMOS Professional
// 2.00 (FS-UAE)
// ---------------------------------------------------------------------------

/// Cas exécuté dans AMOS.
#[derive(Debug, Clone, Copy)]
struct Case {
    /// Étiquette des fichiers.
    tag: &'static str,
    /// Mode `amiga-ocs`.
    mode: &'static str,
    /// Taille du sprite.
    size: Size,
    /// Nombre de frames (2 : animation de l'exemple).
    frames: usize,
}

const CASES: [Case; 13] = [
    Case {
        tag: "sprite3",
        mode: "hw-sprite",
        size: Size::new(16, 20),
        frames: 1,
    },
    Case {
        tag: "attache15",
        mode: "hw-sprite-attached",
        size: Size::new(16, 24),
        frames: 1,
    },
    Case {
        tag: "haut126",
        mode: "hw-sprite-attached",
        size: Size::new(16, 126),
        frames: 1,
    },
    // Au-delà de 126 lignes : `Set Sprite Buffer` avant `Screen Open`
    // (ADR-066), à la plus petite valeur (129) et à la borne de l'export
    // (256 lignes, `Set Sprite Buffer 258`), aussi sur huit canaux.
    Case {
        tag: "haut127",
        mode: "hw-sprite",
        size: Size::new(16, 127),
        frames: 1,
    },
    Case {
        tag: "haut256",
        mode: "hw-sprite-attached",
        size: Size::new(16, 256),
        frames: 1,
    },
    Case {
        tag: "compose256",
        mode: "hw-composite",
        size: Size::new(64, 256),
        frames: 1,
    },
    Case {
        tag: "compose64",
        mode: "hw-composite",
        size: Size::new(64, 18),
        frames: 1,
    },
    Case {
        tag: "anim2",
        mode: "hw-sprite-attached",
        size: Size::new(16, 16),
        frames: 2,
    },
    Case {
        tag: "bob16",
        mode: "sw-lores16",
        size: Size::new(32, 20),
        frames: 1,
    },
    Case {
        tag: "bob32",
        mode: "sw-lores32",
        size: Size::new(48, 20),
        frames: 1,
    },
    Case {
        tag: "bobhires",
        mode: "sw-hires16",
        size: Size::new(48, 20),
        frames: 1,
    },
    Case {
        tag: "bobehb",
        mode: "sw-ehb",
        size: Size::new(48, 20),
        frames: 1,
    },
    Case {
        tag: "bobham",
        mode: "sw-ham6",
        size: Size::new(48, 20),
        frames: 1,
    },
];

/// Couleurs distinctes, différentes du fond et des repères (et, en EHB, de
/// leurs demi-teintes et de celles des autres).
fn distinct_colours(n: usize, ehb: bool) -> Vec<u32> {
    let reserved = [u32::from(BACKGROUND), u32::from(MARKER)];
    let mut out: Vec<u32> = Vec::new();
    let mut k = 0u32;
    while out.len() < n {
        let c = (k * 0x3A7 + 0x125) & 0xFFF;
        k += 1;
        let mut all: Vec<u32> = out.clone();
        all.extend(reserved);
        if ehb {
            all.extend(all.clone().iter().map(|&b| half_brite(b)));
            if c == half_brite(c) || all.contains(&half_brite(c)) {
                continue;
            }
        }
        if !all.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// Index du fond (0, effacé par `Cls 0`) et des repères pour un mode
/// logiciel : dernier registre de l'écran (31 en EHB, 15 en HAM6).
fn marker_index(mode: &str) -> Option<u32> {
    match mode {
        "sw-ham6" => Some(15),
        "sw-ehb" => Some(31),
        m => planes(m).map(|p| (1 << p) - 1),
    }
}

/// Projet de test d'un cas : pixels transparents en motif, index ou
/// couleurs qui excluent le fond et les repères ; frame 1 décalée.
fn test_project(case: &Case) -> Result<Project, String> {
    let (_, mode) = find_mode("amiga-ocs", case.mode).ok_or("profil absent")?;
    let mut pal = default_palette(mode);
    let hardware = case.mode.starts_with("hw-");
    let ham = mode.ham();
    let marker = marker_index(case.mode);
    let n = pal.entries.len();
    let codes: Vec<u32> = if hardware {
        let mut v = vec![0];
        v.extend(distinct_colours(n - 1, false));
        v
    } else if case.mode == "sw-ehb" {
        let mut base = vec![u32::from(BACKGROUND)];
        base.extend(distinct_colours(30, true));
        base.push(u32::from(MARKER));
        let halves: Vec<u32> = base.iter().map(|&c| half_brite(c)).collect();
        base.into_iter().chain(halves).collect()
    } else {
        let regs = ham.map_or(n, HamMode::base_entries);
        let mut v = vec![u32::from(BACKGROUND)];
        v.extend(distinct_colours(regs - 2, false));
        v.push(u32::from(MARKER));
        v
    };
    pal.entries = codes.iter().copied().map(HwColor).collect();
    let fill = sprite_hardware::model::default_fill(mode);
    let mut p = Project::new("verif-amos", "amiga-ocs", case.mode, pal, case.size, fill)
        .map_err(|e| e.to_string())?;
    for _ in 1..case.frames {
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .map_err(|e| e.to_string())?;
    }
    p.sheets[0].sprites[0].animations[0].fps = 2.0;
    let t = mode.transparency;
    // Valeurs peintes : 1 … n−1 (sprites), 1 … repère−1 (bobs ; en EHB,
    // aussi les demi-teintes 33 … 62).
    let values: Vec<u32> = if hardware {
        (1..n as u32).collect()
    } else if case.mode == "sw-ehb" {
        (1..31).chain(33..63).collect()
    } else {
        (1..marker.unwrap_or(1)).collect()
    };
    let (w, h) = (case.size.width as i32, case.size.height as i32);
    for k in 0..case.frames {
        let f = p
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(k))
            .map_err(|e| e.to_string())?;
        for y in 0..h {
            let mut prev: Option<u32> = None;
            for x in 0..w {
                let pt = Point::new(x, y);
                if (x * 2 + y + 3 * k as i32) % 5 == 0 {
                    f.paint(pt, Ink::Erase, t);
                    prev = None;
                    continue;
                }
                let i = (x * 7 + y * 3 + 5 * k as i32) as usize;
                let Some(hm) = ham else {
                    f.paint(pt, Ink::Color(values[i % values.len()]), t);
                    continue;
                };
                // HAM6 : registre de base 1…14 après un pixel transparent et
                // une fois sur quatre, sinon une composante modifiée ; jamais
                // la couleur du fond ni celle des repères.
                let base = codes[1 + i % 14];
                let code = match prev {
                    Some(c) if (x + y) % 4 != 0 => {
                        let v = ((x * 5 + y * 3) as u32 & 15) as u8;
                        let op = match (x + y) % 3 {
                            0 => HamOp::Red(v),
                            1 => HamOp::Green(v),
                            _ => HamOp::Blue(v),
                        };
                        let m = op.apply(hm, Some(c), &codes).unwrap_or(base);
                        if m == u32::from(MARKER) || m == u32::from(BACKGROUND) {
                            base
                        } else {
                            m
                        }
                    }
                    _ => base,
                };
                prev = Some(code);
                f.paint(pt, Ink::Color(rgba_of(hm, code).to_u32()), t);
            }
        }
    }
    Ok(p)
}

/// Écran attendu (couleurs 12 bits, `width` × 256) pour la frame `k` du
/// projet placée en (`x0`, `y0`).
fn expected_screen(
    p: &Project,
    k: usize,
    width: u32,
    x0: u32,
    y0: u32,
) -> Result<Vec<u16>, String> {
    let mode = p.mode.as_str();
    let (_, profile) = find_mode("amiga-ocs", mode).ok_or("profil absent")?;
    let codes: Vec<u32> = p.palettes[0].entries.iter().map(|c| c.0).collect();
    let frame = p
        .frame(SpriteRef::new(0, 0).anim(0).frame(k))
        .map_err(|e| e.to_string())?;
    let mut screen = vec![BACKGROUND; (width * 256) as usize];
    for (x, y) in marks(width) {
        screen[(y * width + x) as usize] = MARKER;
    }
    let size = frame.size();
    for pt in size.rect().points() {
        if !frame.is_opaque(pt, profile.transparency) {
            continue;
        }
        let v = frame.pixels.get(pt).unwrap_or(0);
        let colour = match profile.ham() {
            Some(h) => code_of(h, Rgba8::from_u32(v)),
            None if mode == "sw-ehb" && v >= 32 => half_brite(codes[v as usize - 32]),
            None => codes[v as usize],
        };
        let (x, y) = (x0 + pt.x as u32, y0 + pt.y as u32);
        if x < width && y < 256 {
            screen[(y * width + x) as usize] = colour as u16;
        }
    }
    Ok(screen)
}

/// Repères de l'écran : (0, 40) et le coin inférieur droit.
fn marks(width: u32) -> [(u32, u32); 2] {
    [(0, 40), (width - 1, 255)]
}

/// Compare une capture à l'écran attendu (`width` × 256) : origine et
/// échelle déduites des repères (comme [`crate::amiga::compare_screen`]),
/// chaque pixel lu au centre de son rectangle et ramené à la couleur
/// attendue la plus proche. Retourne (écarts, premier écart) ou `None` si
/// les repères sont absents.
fn compare(img: &sprite_render::Image, screen: &[u16], width: u32) -> Option<(usize, String)> {
    let marker = rgb12(MARKER);
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..img.size.height {
        for x in 0..img.size.width {
            if img.get(x, y).is_some_and(|c| c.distance2(marker) < 300) {
                minx = minx.min(x);
                miny = miny.min(y);
                maxx = maxx.max(x);
                maxy = maxy.max(y);
            }
        }
    }
    if minx == u32::MAX || maxx <= minx || maxy <= miny {
        return None;
    }
    let [m0, m1] = marks(width);
    let sx = f64::from(maxx + 1 - minx) / f64::from(m1.0 + 1 - m0.0);
    let sy = f64::from(maxy + 1 - miny) / f64::from(m1.1 + 1 - m0.1);
    let ox = f64::from(minx) - f64::from(m0.0) * sx;
    let oy = f64::from(miny) - f64::from(m0.1) * sy;
    let mut used: Vec<u16> = screen.to_vec();
    used.sort_unstable();
    used.dedup();
    let (mut mismatches, mut first) = (0, String::new());
    for y in 0..256u32 {
        for x in 0..width {
            let px = (ox + (f64::from(x) + 0.5) * sx) as u32;
            let py = (oy + (f64::from(y) + 0.5) * sy) as u32;
            let got = img
                .get(px, py)
                .and_then(|c| used.iter().copied().min_by_key(|&k| rgb12(k).distance2(c)));
            let w = screen[(y * width + x) as usize];
            if got != Some(w) {
                if mismatches == 0 {
                    first = format!(
                        "({x}, {y}) attendu {w:03X}, capturé {}",
                        got.map_or("-".into(), |g| format!("{g:03X}"))
                    );
                }
                mismatches += 1;
            }
        }
    }
    Some((
        mismatches,
        format!("échelle {sx:.3} × {sy:.3}, origine ({ox:.1}, {oy:.1}) ; {first}"),
    ))
}

/// Disquette amorçable : copie de la disquette d'amorçage d'AMOS (bloc
/// d'amorçage et nom de volume compris) sans les fichiers inutiles au
/// lancement (AMOS 1.2 : manuel et utilitaires `.AMOS` de la racine ;
/// AMOS Professional : programme et données d'installation, faute de
/// place), plus le programme sous le nom que le logiciel charge et lance
/// au démarrage (`AUTOEXEC.AMOS`, manuel d'AMOS 1.2 : « Save As » ;
/// `AutoExec.AMOS`, chaîne 5 de `s/AMOSPro_Interpreter_Config`, cherché
/// par la routine de démarrage d'AMOS Professional dans le répertoire
/// courant avant le chargement de l'éditeur).
fn boot_disk(t: Target, image: &[u8], autoexec: &[u8]) -> Result<Vec<u8>, String> {
    let entries = read_ofs(image).map_err(|e| e.to_string())?;
    let mut boot = [0u8; 1024];
    boot.copy_from_slice(image.get(..1024).ok_or("disquette d'amorçage tronquée")?);
    let label = volume_name(image).map_err(|e| e.to_string())?;
    let mut keep: Vec<AdfEntry> = entries
        .into_iter()
        .filter(|e| {
            let p = e.path.to_ascii_lowercase();
            let root_amos = !p.contains('/') && p.ends_with(".amos");
            match t.version {
                Version::Creator => !(p == "manual" || p.starts_with("manual/") || root_amos),
                Version::Professional => {
                    !(p.starts_with("install") || p.starts_with("install_data/") || root_amos)
                }
            }
        })
        .collect();
    keep.push(AdfEntry {
        path: t.autoexec.into(),
        data: Some(autoexec.to_vec()),
    });
    build_ofs(&label, Some(&boot), &keep).map_err(|e| e.to_string())
}

/// Insère `extra` (lignes AMOS sans variable) avant la ligne `before`
/// (0 = première) du code tokenisé `source`.
fn splice(source: &[u8], before: usize, extra: &str) -> Result<Vec<u8>, String> {
    let lines = split_lines(source).map_err(|e| e.to_string())?;
    let add = tokenize_program(extra, Version::Creator).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(source.len() + add.len());
    for (i, l) in lines.iter().enumerate() {
        if i == before {
            out.extend_from_slice(&add);
        }
        out.extend_from_slice(l);
    }
    Ok(out)
}

/// FS-UAE (A500, 512 Kio Chip + 512 Kio d'extension, Kickstart 1.3) dans
/// l'affichage isolé ; `base_dir` jetable sous `dir`.
fn start_fsuae(
    dir: &Path,
    tag: &str,
    fsuae: &str,
    kick: &Path,
    adf: &Path,
) -> Result<std::process::Child, String> {
    let base = std::path::absolute(dir.join(format!("fsuae-{tag}"))).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    close_windows("fs-uae");
    crate::capture::on_display(fsuae)?
        .arg(format!("--base_dir={}", base.display()))
        .arg("--amiga_model=A500")
        .arg(format!("--kickstart_file={}", kick.display()))
        .arg(format!("--floppy_drive_0={}", adf.display()))
        .args([
            "--floppy_drive_speed=0",
            "--floppy_drive_volume=0",
            "--fullscreen=0",
            "--initial_input_grab=0",
            "--automatic_input_grab=0",
            "--zoom=640x512+border",
            "--window_width=960",
            "--window_height=768",
            "--texture_filter=nearest",
            "--keep_aspect=1",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())
}

/// Sprite du cas `haut126` plus haut que l'export ne l'admet (sonde
/// `AMOS_HEIGHT` au-delà de 256 lignes) : banque construite directement
/// depuis le projet, avec la palette de la banque exportée pour le même
/// sprite réduit à 126 lignes.
fn probe_bank(p: &Project, exported: &[u8]) -> Result<Vec<u8>, String> {
    let (_, palette, _) = parse_sprite_bank(exported).map_err(|e| e.to_string())?;
    let (_, profile) = find_mode("amiga-ocs", p.mode.as_str()).ok_or("profil absent")?;
    let frame = p
        .frame(SpriteRef::new(0, 0).anim(0).frame(0))
        .map_err(|e| e.to_string())?;
    let size = frame.size();
    let values: Vec<u32> = size
        .rect()
        .points()
        .map(|pt| {
            if frame.is_opaque(pt, profile.transparency) {
                frame.pixels.get(pt).unwrap_or(0)
            } else {
                0
            }
        })
        .collect();
    let img = SpriteImage::from_indices(size.width, size.height, 4, &values)
        .map_err(|e| e.to_string())?;
    Ok(sprite_bank(&[img], &palette))
}

/// Exécute un cas : export (exemple compris), repères insérés avant la
/// boucle de l'exemple, disquette amorçable, captures jusqu'à ce que
/// l'écran corresponde (ou 150 s).
fn run_case(
    t: Target,
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    boot_image: &[u8],
    case: &Case,
) -> Result<(bool, Vec<String>), String> {
    // Sonde AMOS_HEIGHT : hauteur du sprite du cas haut126.
    let probe = std::env::var("AMOS_HEIGHT")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|_| case.tag == "haut126");
    let mut case = *case;
    let exported_height = case.size.height;
    if let Some(h) = probe {
        case.size = Size::new(case.size.width, h);
    }
    let case = &case;
    let p = test_project(case)?;
    // Sonde au-delà de ce que l'export admet : programme du sprite réduit à
    // la hauteur du cas, banque du sprite sondé.
    let (files, probed) = match run_export(&p, t.exporter, &ExportScope::Project) {
        Ok(files) => (files, false),
        Err(_) if case.size.height > exported_height => {
            let mut q = test_project(&Case {
                size: Size::new(case.size.width, exported_height),
                ..*case
            })?;
            q.name = p.name.clone();
            let files =
                run_export(&q, t.exporter, &ExportScope::Project).map_err(|e| e.to_string())?;
            (files, true)
        }
        Err(e) => return Err(e.to_string()),
    };
    let get = |suffix: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(suffix))
            .map(|f| f.bytes.clone())
            .ok_or_else(|| format!("{suffix} absent de l'export"))
    };
    let mut amos = parse_amos_file(&get(".AMOS")?).map_err(|e| e.to_string())?;
    if amos.version() != t.version {
        return Err(format!(
            "en-tête {:?} inattendu",
            String::from_utf8_lossy(&amos.header)
        ));
    }
    if probed {
        amos.banks = vec![probe_bank(&p, &amos.banks[0])?];
    }
    let mut listing = String::from_utf8(get("_amos.txt")?).map_err(|e| e.to_string())?;
    // Sonde AMOS_SSB : valeur de `Set Sprite Buffer` imposée (instruction
    // ajoutée avant `Screen Open` si l'export ne l'a pas écrite).
    if let Some(n) = std::env::var("AMOS_SSB")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
    {
        let mut out: Vec<String> = Vec::new();
        for l in listing.lines() {
            if l.starts_with("Set Sprite Buffer ") {
                continue;
            }
            if l.starts_with("Screen Open ") {
                out.push(format!("Set Sprite Buffer {n}"));
            }
            out.push(l.to_owned());
        }
        listing = out.join("\n") + "\n";
        amos.source = tokenize_program(&listing, t.version).map_err(|e| e.to_string())?;
    }
    // Décodage inverse de la banque : images = frames.
    let (images, _, _) = parse_sprite_bank(&amos.banks[0]).map_err(|e| e.to_string())?;
    let do_line = listing
        .lines()
        .position(|l| l == "Do")
        .ok_or("pas de boucle Do dans l'exemple")?;
    let hardware = case.mode.starts_with("hw-");
    let width = if is_hires(case.mode) { 640 } else { 320 };
    let marks_line = if hardware {
        "Colour 0,$124 : Colour 1,$963 : Plot 0,40,1 : Plot 319,255,1\n".to_owned()
    } else {
        let m = marker_index(case.mode).ok_or("mode logiciel attendu")?;
        format!("Plot 0,40,{m} : Plot {},255,{m}\n", width - 1)
    };
    let source = splice(&amos.source, do_line, &marks_line)?;
    let mut autoexec = amos_file(t.version, &source, &amos.banks, false);
    // Diagnostic : AMOS_LISTING = programme texte tokenisé (banque du cas).
    if let Ok(path) = std::env::var("AMOS_LISTING") {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path} : {e}"))?;
        let code = tokenize_program(&text, t.version).map_err(|e| e.to_string())?;
        autoexec = amos_file(t.version, &code, &amos.banks, false);
    }
    let tag = format!("{}-{}", t.prefix, case.tag);
    std::fs::write(dir.join(format!("autoexec-{tag}.AMOS")), &autoexec)
        .map_err(|e| e.to_string())?;
    let x0 = (width - case.size.width) / 2;
    // Position de l'exemple : celle du sprite exporté (sonde comprise).
    let shown = if probed {
        exported_height
    } else {
        case.size.height
    };
    let y0 = (256 - shown.min(case.size.height)) / 2;
    let screens: Vec<Vec<u16>> = (0..case.frames)
        .map(|k| expected_screen(&p, k, width, x0, y0))
        .collect::<Result<_, _>>()?;
    let adf = std::path::absolute(dir.join(format!("{tag}.adf"))).map_err(|e| e.to_string())?;
    std::fs::write(&adf, boot_disk(t, boot_image, &autoexec)?).map_err(|e| e.to_string())?;
    let mut child = start_fsuae(dir, &tag, fsuae, kick, &adf)?;
    let start = Instant::now();
    let mut seen = vec![0usize; case.frames];
    let (mut captures, mut best): (usize, Option<(usize, String)>) = (0, None);
    let mut matched_at = None;
    let cap = dir.join(format!("capture-{tag}.png"));
    let limit = std::env::var("AMOS_WAIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(150);
    while start.elapsed() < Duration::from_secs(limit) {
        sleep(Duration::from_millis(if matched_at.is_some() {
            300
        } else {
            2000
        }));
        if capture_window("fs-uae", &cap).is_err() {
            continue;
        }
        let Ok(img) = std::fs::read(&cap)
            .map_err(|e| e.to_string())
            .and_then(|b| decode_png(&b).map_err(|e| e.to_string()))
        else {
            continue;
        };
        let results: Vec<Option<(usize, String)>> =
            screens.iter().map(|s| compare(&img, s, width)).collect();
        if matched_at.is_some() {
            captures += 1;
        }
        let mut any = false;
        for (k, r) in results.iter().enumerate() {
            if let Some((0, _)) = r {
                seen[k] += 1;
                any = true;
                if matched_at.is_none() {
                    matched_at = Some(start.elapsed());
                    std::fs::copy(&cap, dir.join(format!("capture-{tag}-frame{k}.png")))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        if !any {
            for r in results.into_iter().flatten() {
                if best.as_ref().is_none_or(|b| r.0 < b.0) {
                    best = Some(r);
                }
            }
        }
        if matched_at.is_some() && (case.frames == 1 || captures >= 12) {
            break;
        }
    }
    close_windows("fs-uae");
    // Le lanceur snap se termine avec la fenêtre ; erreur ignorée s'il est
    // déjà terminé.
    let _ = child.kill();
    let _ = child.wait();
    // Copie de la disquette d'AMOS et état de FS-UAE effacés après chaque
    // cas (les disquettes appartiennent à l'utilisateur).
    std::fs::remove_file(&adf).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(dir.join(format!("fsuae-{tag}")));
    let ok = seen.iter().all(|&n| n > 0);
    let mut details = vec![format!(
        "{} ({}, {}×{}, {} frame(s)) : banque {} image(s), {} ligne(s) de programme",
        case.tag,
        case.mode,
        case.size.width,
        case.size.height,
        case.frames,
        images.len(),
        listing.lines().count()
    )];
    match matched_at {
        Some(t) => details.push(format!(
            "  écran AMOS ↔ attendu ({width}×256) : identique après {:.0} s ; captures par frame : {seen:?}",
            t.as_secs_f64()
        )),
        None => details.push(format!(
            "  écran AMOS jamais identique à l'attendu ; meilleure capture : {}",
            best.map_or("repères introuvables".into(), |(n, d)| format!("{n} pixel(s) différent(s), {d}"))
        )),
    }
    Ok((ok, details))
}

/// Étapes 1 ([`check_tokens`]) et 2 : exécution des cas dans AMOS sous
/// FS-UAE.
fn run_target(t: Target) -> Result<Outcome, String> {
    let (mut ok, mut details) = check_tokens(t)?;
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let kick = find_kickstart().ok_or("Kickstart 1.3 introuvable (variable AMIGA_KICKSTART)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let mut ignored = Vec::new();
    let disks = t.disks(&mut ignored)?;
    let boot = &disks[0];
    let work = work_dir("amos")?;
    details.push(format!(
        "émulateur : {fsuae} (A500, 512 Kio Chip + 512 Kio de mémoire lente, {}) ; disquette d'amorçage : {} ({})",
        kick.display(),
        boot.label,
        boot.origin
    ));
    let only = std::env::var("AMOS_CASES").ok();
    for case in CASES.iter().filter(|c| {
        only.as_deref()
            .is_none_or(|o| o.split(',').any(|t| t == c.tag))
    }) {
        match run_case(t, &work, &fsuae, &kick, &boot.image, case) {
            Ok((good, d)) => {
                ok &= good;
                details.extend(d);
            }
            Err(e) => {
                ok = false;
                details.push(format!("{} ({}) : erreur : {e}", case.tag, case.mode));
            }
        }
    }
    details.push(format!("captures : {}", work.display()));
    Ok(Outcome {
        name: t.name,
        ok,
        details,
    })
}

/// `sprite-verify amos` : AMOS The Creator V1.2.
pub fn run() -> Result<Outcome, String> {
    run_target(CREATOR)
}

/// `sprite-verify amospro` : AMOS Professional 2.00.
pub fn run_pro() -> Result<Outcome, String> {
    run_target(PROFESSIONAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les projets des cas sont conformes, s'exportent avec leur exemple,
    /// et la ligne de repères s'insère, tokenisée, juste avant `Do` (sans
    /// émulateur ni disquettes AMOS).
    #[test]
    fn test_projects_export_and_splice() {
        for (case, t) in CASES.iter().flat_map(|c| [(c, CREATOR), (c, PROFESSIONAL)]) {
            let p = test_project(case).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} : {r:?}", case.tag);
            let files = run_export(&p, t.exporter, &ExportScope::Project).unwrap();
            let amos = files.iter().find(|f| f.name.ends_with(".AMOS")).unwrap();
            let amos = parse_amos_file(&amos.bytes).unwrap();
            assert_eq!(amos.version(), t.version, "{}", case.tag);
            let text = list_source(&amos.source).unwrap();
            let before = text.lines().position(|l| l.trim_end() == "Do").unwrap();
            let spliced = splice(&amos.source, before, "Plot 0,40,1\n").unwrap();
            let again = list_source(&spliced).unwrap();
            let lines: Vec<&str> = again.lines().map(str::trim_end).collect();
            assert_eq!(lines[before], "Plot 0,40,1", "{}", case.tag);
            assert_eq!(lines[before + 1], "Do", "{}", case.tag);
        }
    }
}
