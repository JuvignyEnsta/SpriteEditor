//! Vérification de l'export **`amiga-amos`** (programmes AMOS Basic) avec
//! le vrai AMOS The Creator V1.2 de l'utilisateur.
//!
//! Disquettes : variable `AMOS_DISKS` (répertoire), sinon
//! `~/Emulations/Amiga` ; fichiers `amos program disk.adf` (obligatoire),
//! `amos data disk.adf` et `amos extras disk.adf` (facultatifs). Elles
//! sont **lues seulement** ; aucune n'est copiée dans le dépôt.
//!
//! Étape 1, sans émulateur ([`check_tokens`]) :
//! - la table des mots-clés est relue dans l'exécutable `AMOS1.2` de la
//!   disquette programme (origine `$E4B4`) et comparée entrée par entrée
//!   à `sprite_formats::basic::amos::tokens::KEYWORDS` ;
//! - chaque programme `.AMOS` des disquettes est listé
//!   ([`list_source`]), retokenisé ([`tokenize_program`]) et comparé ligne
//!   par ligne à l'original, champs calculés par la phase de test d'AMOS
//!   mis à zéro ([`mask_test_fields`]) ; les lignes qui emploient une
//!   extension (`$004E`) sont comptées à part. Les listings sont écrits
//!   dans `target/verify/amos-tokens/` (comparables à ceux de `listamos`).
//!
//! Étape 2, dans AMOS sous FS-UAE ([`run`]) : pour chaque cas de [`CASES`]
//! (sprites de 3 et 15 couleurs, sprite de 126 lignes, image de 64 pixels sur
//! sprites consécutifs, animation de deux frames, bobs en 16 et 32
//! couleurs, haute résolution, Extra Half-Brite et HAM6), le projet de
//! test est exporté **avec son exemple** ; une ligne de repères (couleur
//! de fond `$124`, points `$963` en (0, 40) et (largeur − 1, 255)) est
//! insérée, tokenisée, avant la ligne `Do`. Le programme devient
//! `AUTOEXEC.AMOS` d'une **copie temporaire** de la disquette programme
//! (bloc d'amorçage et nom de volume conservés), écrite dans
//! `target/verify/amos/` et effacée après le cas ; FS-UAE (A500,
//! Kickstart 1.3, même lancement que la cible `amiga`, dans le Xephyr de
//! `sprite-verify`) démarre AMOS, qui charge et lance le programme. Les
//! captures sont comparées, pixel par pixel, à l'écran attendu de chaque
//! frame, calculé depuis le projet (et non depuis l'export).
//!
//! Variables de diagnostic : `AMOS_CASES` (étiquettes des cas à exécuter,
//! séparées par des virgules), `AMOS_WAIT` (attente maximale par cas, en
//! secondes, 150 par défaut), `AMOS_LISTING` (programme texte à tokeniser
//! et lancer à la place du programme exporté, avec la banque du cas).

use crate::amiga::{BACKGROUND, MARKER, find_fsuae, find_kickstart, rgb12};
use crate::capture::{capture_window, close_windows};
use crate::{Outcome, work_dir};
use sprite_core::{HwColor, Ink, Point, Project, Rgba8, Size, SpriteRef};
use sprite_formats::basic::amos::bank::{amos_file, parse_amos_file, parse_sprite_bank};
use sprite_formats::basic::amos::tokenize::{
    TK_EXTENSION, list_source, mask_test_fields, split_lines, tokenize_program,
};
use sprite_formats::basic::amos::tokens::KEYWORDS;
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

/// Répertoire des disquettes AMOS.
fn disks_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("AMOS_DISKS") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join("Emulations/Amiga"))
}

/// Lit une disquette AMOS (`program`, `data` ou `extras`).
fn read_disk(which: &str) -> Result<Vec<AdfEntry>, String> {
    let dir = disks_dir().ok_or("répertoire des disquettes AMOS inconnu (AMOS_DISKS)")?;
    let path = dir.join(format!("amos {which} disk.adf"));
    let image = std::fs::read(&path).map_err(|e| format!("{} : {e}", path.display()))?;
    read_ofs(&image).map_err(|e| format!("{} : {e}", path.display()))
}

/// Table des mots-clés relue dans un exécutable AMOS 1.x : (jeton, nom,
/// signature, variante), même règle que `tokens.rs`.
fn table_from_executable(
    exe: &[u8],
    origin: usize,
    start: usize,
) -> Vec<(u16, String, String, bool)> {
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
    out
}

/// Étape 1 : table des mots-clés et aller-retour des programmes des
/// disquettes. Retourne (réussi, détails).
pub fn check_tokens() -> Result<(bool, Vec<String>), String> {
    let program = read_disk("program")?;
    let exe = program
        .iter()
        .find(|e| e.path == "AMOS1.2")
        .and_then(|e| e.data.as_ref())
        .ok_or("AMOS1.2 absent de la disquette programme")?;
    let table = table_from_executable(exe, 0xE4B4, 0xE3F2);
    let ours: Vec<(u16, String, String, bool)> = KEYWORDS
        .iter()
        .map(|k| {
            (
                k.code,
                k.name.to_owned(),
                k.signature.to_owned(),
                k.alternative,
            )
        })
        .collect();
    let table_diff =
        table.iter().zip(&ours).filter(|(a, b)| a != b).count() + table.len().abs_diff(ours.len());
    let mut details = vec![format!(
        "table des mots-clés relue dans AMOS1.2 : {} entrées, {} différence(s) avec tokens.rs",
        table.len(),
        table_diff
    )];
    let dir = work_dir("amos-tokens")?;
    let mut files = Vec::new();
    for which in ["program", "data", "extras"] {
        match read_disk(which) {
            Ok(entries) => files.extend(
                entries
                    .into_iter()
                    .filter(|e| e.path.to_ascii_lowercase().ends_with(".amos"))
                    .filter_map(|e| Some((format!("{which}/{}", e.path), e.data?))),
            ),
            Err(e) if which != "program" => {
                details.push(format!("disquette {which} ignorée : {e}"))
            }
            Err(e) => return Err(e),
        }
    }
    let (mut total, mut same, mut variant, mut ext, mut failed_files) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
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
        let again = match tokenize_program(&listing) {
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
            let a = mask_test_fields(line, false).map_err(|e| format!("{name} : {e}"))?;
            let b = again
                .get(k)
                .map(|l| mask_test_fields(l, false))
                .transpose()
                .map_err(|e| e.to_string())?;
            let heads_equal = || -> Result<bool, String> {
                let ha = mask_test_fields(line, true).map_err(|e| e.to_string())?;
                let hb = again
                    .get(k)
                    .map(|l| mask_test_fields(l, true))
                    .transpose()
                    .map_err(|e| e.to_string())?;
                Ok(hb.as_ref() == Some(&ha))
            };
            if b.as_ref() == Some(&a) {
                same += 1;
            } else if heads_equal()? {
                variant += 1;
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
         l'entrée de tête d'un mot-clé que la phase de test n'a pas encore résolu, ou l'inverse), {ext} avec une \
         extension (non retokenisées), {} autre(s) écart(s), {failed_files} fichier(s) illisible(s)",
        files.len(),
        total - same - variant - ext
    ));
    details.extend(first_diffs);
    details.push(format!("listings : {}", dir.display()));
    Ok((
        table_diff == 0 && same + variant + ext == total && failed_files == 0,
        details,
    ))
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

/// Étape 1 seule (`sprite-verify amos-tokens`), sans émulateur.
pub fn run_tokens() -> Result<Outcome, String> {
    let (ok, details) = check_tokens()?;
    Ok(Outcome {
        name: "amos-tokens",
        ok,
        details,
    })
}

// ---------------------------------------------------------------------------
// Étape 2 : exécution dans AMOS The Creator V1.2 (FS-UAE)
// ---------------------------------------------------------------------------

/// Cas exécuté dans AMOS.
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

const CASES: [Case; 10] = [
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

/// Disquette amorçable : copie de la disquette programme d'AMOS (bloc
/// d'amorçage et nom de volume compris), sans le manuel ni les utilitaires
/// `.AMOS` de la racine, plus `AUTOEXEC.AMOS` (chargé et lancé par AMOS au
/// démarrage, manuel : « Save As »).
fn boot_disk(program: &[u8], autoexec: &[u8]) -> Result<Vec<u8>, String> {
    let entries = read_ofs(program).map_err(|e| e.to_string())?;
    let mut boot = [0u8; 1024];
    boot.copy_from_slice(program.get(..1024).ok_or("disquette programme tronquée")?);
    let label = volume_name(program).map_err(|e| e.to_string())?;
    let mut keep: Vec<AdfEntry> = entries
        .into_iter()
        .filter(|e| {
            let p = e.path.to_ascii_lowercase();
            !(p == "manual"
                || p.starts_with("manual/")
                || (!p.contains('/') && p.ends_with(".amos")))
        })
        .collect();
    keep.push(AdfEntry {
        path: "AUTOEXEC.AMOS".into(),
        data: Some(autoexec.to_vec()),
    });
    build_ofs(&label, Some(&boot), &keep).map_err(|e| e.to_string())
}

/// Insère `extra` (lignes AMOS sans variable) avant la ligne `before`
/// (0 = première) du code tokenisé `source`.
fn splice(source: &[u8], before: usize, extra: &str) -> Result<Vec<u8>, String> {
    let lines = split_lines(source).map_err(|e| e.to_string())?;
    let add = tokenize_program(extra).map_err(|e| e.to_string())?;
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

/// Exécute un cas : export `amiga-amos` (exemple compris), repères insérés
/// avant la boucle de l'exemple, disquette amorçable, captures jusqu'à ce
/// que l'écran corresponde (ou 150 s).
fn run_case(
    dir: &Path,
    fsuae: &str,
    kick: &Path,
    program: &[u8],
    case: &Case,
) -> Result<(bool, Vec<String>), String> {
    let p = test_project(case)?;
    let files = run_export(&p, "amiga-amos", &ExportScope::Project).map_err(|e| e.to_string())?;
    let get = |suffix: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(suffix))
            .map(|f| f.bytes.clone())
            .ok_or_else(|| format!("{suffix} absent de l'export"))
    };
    let amos = parse_amos_file(&get(".AMOS")?).map_err(|e| e.to_string())?;
    let listing = String::from_utf8(get("_amos.txt")?).map_err(|e| e.to_string())?;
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
    let mut autoexec = amos_file(&source, &amos.banks, false);
    // Diagnostic : AMOS_LISTING = programme texte tokenisé (banque du cas).
    if let Ok(path) = std::env::var("AMOS_LISTING") {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path} : {e}"))?;
        let code = tokenize_program(&text).map_err(|e| e.to_string())?;
        autoexec = amos_file(&code, &amos.banks, false);
    }
    std::fs::write(dir.join(format!("autoexec-{}.AMOS", case.tag)), &autoexec)
        .map_err(|e| e.to_string())?;
    let x0 = (width - case.size.width) / 2;
    let y0 = (256 - case.size.height) / 2;
    let screens: Vec<Vec<u16>> = (0..case.frames)
        .map(|k| expected_screen(&p, k, width, x0, y0))
        .collect::<Result<_, _>>()?;
    let adf = std::path::absolute(dir.join(format!("amos-{}.adf", case.tag)))
        .map_err(|e| e.to_string())?;
    std::fs::write(&adf, boot_disk(program, &autoexec)?).map_err(|e| e.to_string())?;
    let mut child = start_fsuae(dir, case.tag, fsuae, kick, &adf)?;
    let start = Instant::now();
    let mut seen = vec![0usize; case.frames];
    let (mut captures, mut best): (usize, Option<(usize, String)>) = (0, None);
    let mut matched_at = None;
    let cap = dir.join(format!("capture-{}.png", case.tag));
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
                    std::fs::copy(&cap, dir.join(format!("capture-{}-frame{k}.png", case.tag)))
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
    let _ = std::fs::remove_dir_all(dir.join(format!("fsuae-{}", case.tag)));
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

/// `sprite-verify amos` : étape 1 ([`check_tokens`]) puis exécution des
/// cas dans AMOS The Creator V1.2 sous FS-UAE.
pub fn run() -> Result<Outcome, String> {
    let (mut ok, mut details) = check_tokens()?;
    let fsuae =
        find_fsuae().ok_or("FS-UAE introuvable (variable FSUAE, fs-uae ou fsuae.fs-uae)")?;
    let kick = find_kickstart().ok_or("Kickstart 1.3 introuvable (variable AMIGA_KICKSTART)")?;
    for tool in ["xkill", "xwininfo", "import"] {
        if !crate::has(tool) {
            return Err(format!("outil manquant : {tool}"));
        }
    }
    let dir = disks_dir().ok_or("répertoire des disquettes AMOS inconnu (AMOS_DISKS)")?;
    let path = dir.join("amos program disk.adf");
    let program = std::fs::read(&path).map_err(|e| format!("{} : {e}", path.display()))?;
    let work = work_dir("amos")?;
    details.push(format!(
        "émulateur : {fsuae} (A500, {}) ; AMOS : {}",
        kick.display(),
        path.display()
    ));
    let only = std::env::var("AMOS_CASES").ok();
    for case in CASES.iter().filter(|c| {
        only.as_deref()
            .is_none_or(|o| o.split(',').any(|t| t == c.tag))
    }) {
        match run_case(&work, &fsuae, &kick, &program, case) {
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
        name: "amos",
        ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les projets des cas sont conformes, s'exportent avec leur exemple,
    /// et la ligne de repères s'insère, tokenisée, juste avant `Do` (sans
    /// émulateur ni disquettes AMOS).
    #[test]
    fn test_projects_export_and_splice() {
        for case in &CASES {
            let p = test_project(case).unwrap();
            let r = sprite_hardware::validate::validate_project(&p);
            assert!(!r.has_errors(), "{} : {r:?}", case.tag);
            let files = run_export(&p, "amiga-amos", &ExportScope::Project).unwrap();
            let amos = files.iter().find(|f| f.name.ends_with(".AMOS")).unwrap();
            let amos = parse_amos_file(&amos.bytes).unwrap();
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
