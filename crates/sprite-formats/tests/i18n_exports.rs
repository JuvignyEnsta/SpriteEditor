//! Exports dans les quatre langues de l'interface.
//!
//! La langue courante est un état global : ce fichier ne contient qu'**une
//! seule** fonction de test, qui la change (`set_lang`) en séquence. Pour
//! chaque mode éditable du catalogue et chaque exporteur compatible, un
//! petit projet est exporté en français puis en anglais, en allemand et en
//! espagnol, et l'on vérifie :
//!
//! - que les fichiers binaires sont identiques au français (la langue ne
//!   change que les textes) ;
//! - pour les programmes BASIC : mêmes numéros de ligne, ASCII seul (pas de
//!   `ä`, `ß`, `ñ`, `¿`, `é`…), casse imposée par la machine conservée
//!   (majuscules de l'Applesoft, minuscules du format petcat…), longueur de
//!   ligne sous la limite de la machine ;
//! - qu'aucun texte français ne subsiste dans les manifestes, les sources
//!   assembleur (commentaires), les programmes BASIC (REM, messages) et le
//!   code généré.
//!
//! Ce test est statique : les variantes traduites ne sont pas exécutées dans
//! un émulateur (seul `sprite-verify`, en français, le fait).

#![allow(clippy::unwrap_used)]

use sprite_core::Project;
use sprite_formats::export::{ExportScope, exporters_for, run_export};
use sprite_hardware::find_mode;
use sprite_hardware::model::{default_fill, default_palette};
use sprite_i18n::{Lang, set_lang};
use std::collections::HashMap;

/// Petit projet de deux frames, dans le mode par défaut.
fn project(machine: &str, mode: &str) -> Project {
    let (_, m) = find_mode(machine, mode).unwrap();
    let mut p = Project::new(
        "Demo",
        machine,
        mode,
        default_palette(m),
        m.default_size,
        default_fill(m),
    )
    .unwrap();
    p.sheets[0].sprites[0].name = "spr".into();
    p.sheets[0].sprites[0].animations[0].name = "anim".into();
    p.sheets[0].sprites[0].animations[0]
        .duplicate_frame(0)
        .unwrap();
    p
}

/// Projet d'un sprite composé de **plusieurs** couches (tranche 6 : forme
/// « composée » des programmes BASIC), pour les modes composés du C64, du
/// TMS9918A et du V9938 ; `None` pour les autres modes.
fn layered_project(machine: &str, mode: &str) -> Option<Project> {
    use sprite_core::{LayerKind, LayerStack, Point};
    let (_, m) = find_mode(machine, mode).unwrap();
    let rule = m.composition?;
    let (stack, pixels): (LayerStack, &[(i32, u32)]) = match rule {
        sprite_hardware::model::CompositionRule::C64MulticolorHires { .. } => (
            LayerStack::new([
                LayerKind::C64Hires { slot: 1 },
                LayerKind::C64Multicolor,
                LayerKind::C64Hires { slot: 2 },
            ]),
            &[(0, 4), (2, 1), (3, 1), (4, 5), (6, 2), (7, 2)],
        ),
        sprite_hardware::model::CompositionRule::PriorityOverlay { .. } => (
            LayerStack::new((1..=3).map(|slot| LayerKind::TmsPlane { slot })),
            &[(0, 1), (1, 2), (2, 3)],
        ),
        sprite_hardware::model::CompositionRule::V9938Planes { .. } => (
            sprite_hardware::compose::v9938_or_stack(),
            &[(0, 3), (1, 12), (2, 15)],
        ),
        sprite_hardware::model::CompositionRule::NextRelative { .. } => return None,
        // Méta-sprite (tranche 7) : grille complète, pixels dans deux tuiles.
        sprite_hardware::model::CompositionRule::Tiles { target } => (
            sprite_hardware::compose::tile_grid(rule, m.default_size),
            if target.tile_size().width == 16 {
                &[(0, 1), (17, 1), (31, 1)]
            } else {
                &[(0, 1), (70, 1), (127, 1)]
            },
        ),
    };
    let mut p = project(machine, mode);
    p.name = "Layers".into();
    let s = &mut p.sheets[0].sprites[0];
    s.layers = Some(stack);
    for f in &mut s.animations[0].frames {
        for &(x, v) in pixels {
            f.pixels.set(Point::new(x, 0), v);
        }
    }
    Some(p)
}

/// Nature d'un fichier produit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Programme BASIC (texte).
    Basic,
    /// Source assembleur.
    Asm,
    /// Autre texte (manifeste, métadonnées, code C/Rust/Python, palettes).
    Text,
    /// Conteneur qui embarque un programme BASIC tokenisé (diffère selon la
    /// langue par ses `REM`).
    Container,
    /// Données binaires : identiques dans toutes les langues.
    Binary,
}

fn kind(name: &str, basic_exporter: bool) -> Kind {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "bas" => Kind::Basic,
        _ if name.ends_with("_bas") => Kind::Basic,
        // Listing du programme AMOS tokenisé (`amiga-amos`).
        _ if name.ends_with("_amos.txt") => Kind::Basic,
        // Listing du programme STOS tokenisé (`atari-stos`).
        "ASC" if basic_exporter => Kind::Basic,
        // Listing Atari BASIC en fins de ligne LF (`atari-basic`) ; le
        // `.lst` (fins de ligne ATASCII) est son double pour ENTER.
        _ if name.ends_with("_lst.txt") => Kind::Basic,
        "lst" if basic_exporter => Kind::Container,
        "asm" | "s" => Kind::Asm,
        "txt" | "json" | "h" | "rs" | "py" | "cfg" => Kind::Text,
        "tap" | "prg" | "mgt" | "dsk" | "AMOS" | "adf" | "BAS" | "ST" | "cas" | "uef" | "c10"
        | "k7" | "caq"
            if basic_exporter =>
        {
            Kind::Container
        }
        _ => Kind::Binary,
    }
}

/// Longueur maximale d'une ligne BASIC selon l'exporteur : éditeur d'écran
/// du C64 et du Plus/4 (80), tampon de saisie de l'Oric (78), lignes générées du DAI, de
/// l'Enterprise et du Picocomputer (100), Atari BASIC (104, avant la cloche
/// de l'éditeur d'écran), Dragon BASIC (249 caractères gardés d'une ligne
/// tapée, mesuré), BBC BASIC de l'Electron (238, tampon de `OSWORD 0`,
/// mesuré), Micro Color BASIC de l'Alice (127, mesuré), BASIC du VG 5000
/// (129, mesuré), ExelBASIC de l'EXL 100 (80, mesuré), BASIC de l'Aquarius
/// (72, éditeur de la ROM), Applesoft (239
/// exclus), tampon de saisie de 255
/// caractères ailleurs.
fn line_limit(exporter: &str) -> usize {
    match exporter {
        "atari-basic" => return 104,
        "dragon-basic" => return 249,
        "electron-basic" => return 238,
        "alice-basic" => return 127,
        "vg5000-basic" => return 129,
        "aquarius-basic" => return 72,
        "exl100-basic" => return 80,
        _ => {}
    }
    match exporter.split('-').next().unwrap_or("") {
        "c64" | "plus4" => 80,
        "oric" => 78,
        "dai" | "ep" | "rp6502" => 100,
        "a2" => 238,
        _ => 255,
    }
}

/// Mots et lettres qui signalent un texte resté en français (comparaison
/// sans casse, mots entiers).
const FRENCH: &[&str] = &[
    "octet",
    "octets",
    "écran",
    "ecran",
    "ligne",
    "lignes",
    "pour",
    "avec",
    "puis",
    "sans",
    "une",
    "est",
    "les",
    "des",
    "du",
    "fond",
    "tampon",
    "couleur",
    "couleurs",
    "affiche",
    "donnée",
    "données",
    "donnees",
    "largeur",
    "hauteur",
    "adresse",
    "première",
    "premier",
    "exemple",
    "suivante",
    "registres",
    "détruit",
    "entrée",
    "à",
    "où",
];

/// Identifiants français qui restent tels quels dans toutes les langues
/// (étiquettes, constantes, noms de procédures, marqueurs lus par
/// `sprite-verify`, noms de fichiers).
const IDENTIFIERS: &[&str] = &[
    "exemple.",
    "exemple_",
    "-o exemple ",
    "*load exemple ",
    // Nom de la cassette du Lynx (`lynx-asm`), tapé tel quel par
    // `sprite-verify lynx`.
    "mload \"exemple\"",
    // Commande du Dragon (`dragon-asm`), tapée telle quelle par
    // `sprite-verify dragon`.
    "cloadm\"exemple\"",
    // Commande de l'Electron (`electron-asm`), tapée telle quelle par
    // `sprite-verify electron`.
    "*run exemple",
    "rem afficher",
    "EFFACE",
    // Option `lignes=1|2` des exports `atari-pmg-asm`, écrite comme sur la
    // ligne de commande (`--opt lignes=2`).
    "lignes=",
];

/// Mots de la liste [`FRENCH`] qui existent aussi dans la langue cible
/// (article et nom allemands : « des », « Adresse »).
fn native_words(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::De => &["des", "adresse"],
        _ => &[],
    }
}

fn residual_french(lang: Lang, text: &str) -> Option<String> {
    let mut t = text.to_lowercase();
    for id in IDENTIFIERS {
        t = t.replace(&id.to_lowercase(), " ");
    }
    for c in ['è', 'ê', 'ç', 'œ', 'ù', 'â', 'î', 'ô', 'û'] {
        if t.contains(c) {
            return Some(c.to_string());
        }
    }
    // `_` fait partie du mot : les identifiants (`GS_ECRAN`, `ligne_vide`)
    // ne sont pas des mots français.
    let words: Vec<&str> = t
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '_'))
        .collect();
    FRENCH
        .iter()
        .filter(|w| !native_words(lang).contains(w))
        .find(|w| words.contains(w))
        .map(|w| (*w).to_owned())
}

/// Noms des mots du programme `hector-forth`, cités en majuscules dans son
/// manifeste : ce sont des identifiants du programme (identiques dans les
/// quatre langues, comme le programme lui-même), pas du texte à traduire.
const FORTH_WORDS: &[&str] = &["AFFICHE", "RESTAURE", "COULEURS", "FOND"];

/// Retire de `line` les mots de [`FORTH_WORDS`] (en majuscules seulement :
/// « fond » en minuscules reste un mot français à signaler).
fn without_forth_words(exporter: &str, line: &str) -> String {
    if exporter != "hector-forth" {
        return line.to_owned();
    }
    line.split(' ')
        .map(|w| {
            let core = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if FORTH_WORDS.contains(&core) { "" } else { w }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parties « humaines » d'un fichier texte, où une traduction est attendue.
fn human_parts(kind: Kind, exporter: &str, text: &str) -> Vec<String> {
    match kind {
        Kind::Asm => {
            let delim = if exporter.starts_with("vga") {
                '#'
            } else {
                ';'
            };
            text.lines()
                .filter_map(|l| l.split_once(delim).map(|(_, c)| c.to_owned()))
                .collect()
        }
        Kind::Basic => text
            .lines()
            .filter_map(|l| {
                let up = l.to_uppercase();
                ["REM", "' ", "PRINT \""]
                    .iter()
                    .filter_map(|k| up.find(k))
                    .min()
                    .map(|i| l[i..].to_owned())
            })
            .collect(),
        // Les manifestes et le code généré : tout, sauf les données et
        // l'en-tête de colonnes du TXT de l'atlas (identifiants de format).
        _ => text
            .lines()
            .filter(|l| !l.trim_start().starts_with("0x"))
            .filter(|l| !l.starts_with("# sprite\tanimation\t"))
            .map(|l| without_forth_words(exporter, l))
            .collect(),
    }
}

/// Propriétés d'un programme BASIC en français, à conserver en traduction.
#[derive(Debug, Clone)]
struct BasicShape {
    numbers: Vec<String>,
    ascii: bool,
    no_lower: bool,
    no_upper: bool,
}

fn shape(text: &str) -> BasicShape {
    BasicShape {
        numbers: text
            .lines()
            .map(|l| l.split_whitespace().next().unwrap_or("").to_owned())
            .collect(),
        ascii: text.is_ascii(),
        no_lower: !text.chars().any(|c| c.is_lowercase()),
        no_upper: !text.chars().any(|c| c.is_uppercase()),
    }
}

#[test]
fn exports_in_every_language() {
    // Projets créés une fois (noms par défaut identiques dans toutes les
    // langues, donc mêmes noms de fichiers).
    let mut cases = Vec::new();
    for machine in sprite_hardware::machines() {
        for mode in machine.modes.iter().filter(|m| m.support.is_editable()) {
            cases.push((machine.id, mode.id, project(machine.id, mode.id)));
            if let Some(p) = layered_project(machine.id, mode.id) {
                cases.push((machine.id, mode.id, p));
            }
        }
    }
    let mut french: HashMap<(String, String), Vec<u8>> = HashMap::new();
    let mut shapes: HashMap<(String, String), BasicShape> = HashMap::new();
    let mut checked = 0;
    let mut failures: Vec<String> = Vec::new();
    for lang in [Lang::Fr, Lang::En, Lang::De, Lang::Es] {
        set_lang(lang);
        for (machine, mode, p) in &cases {
            for e in exporters_for(p) {
                let files = match run_export(p, e.id(), &ExportScope::Project) {
                    Ok(files) => files,
                    Err(err) => {
                        failures.push(format!("{lang:?} {machine}/{mode} {} : {err}", e.id()));
                        continue;
                    }
                };
                for f in files {
                    let key = (
                        format!("{machine}/{mode}/{}/{}", p.name, e.id()),
                        f.name.clone(),
                    );
                    let what = format!("{lang:?} {} {}", key.0, f.name);
                    let k = kind(&f.name, e.is_basic_program());
                    if lang == Lang::Fr {
                        if k == Kind::Basic {
                            shapes.insert(key.clone(), shape(&String::from_utf8_lossy(&f.bytes)));
                        }
                        french.insert(key, f.bytes);
                        continue;
                    }
                    let Some(fr) = french.get(&key) else {
                        failures.push(format!("{what} : fichier absent en français"));
                        continue;
                    };
                    checked += 1;
                    if k == Kind::Binary {
                        if *fr != f.bytes {
                            failures.push(format!("{what} : binaire différent du français"));
                        }
                        continue;
                    }
                    if k == Kind::Container {
                        continue;
                    }
                    let Ok(text) = String::from_utf8(f.bytes.clone()) else {
                        failures.push(format!("{what} : texte non UTF-8"));
                        continue;
                    };
                    if k == Kind::Basic {
                        let s = &shapes[&key];
                        let now = shape(&text);
                        // Aucune ligne au-delà de la limite de la machine, dans
                        // aucune langue (français compris).
                        let limit = line_limit(e.id());
                        let long = text.lines().find(|l| l.len() > limit);
                        for (bad, why) in [
                            (
                                s.numbers != now.numbers,
                                "numéros de ligne différents".to_owned(),
                            ),
                            (s.ascii && !now.ascii, "caractère non ASCII".to_owned()),
                            (s.no_lower && !now.no_lower, "minuscule".to_owned()),
                            (s.no_upper && !now.no_upper, "majuscule".to_owned()),
                            (
                                long.is_some(),
                                format!(
                                    "ligne de plus de {limit} caractères : {}",
                                    long.unwrap_or("")
                                ),
                            ),
                        ] {
                            if bad {
                                failures.push(format!("{what} : {why}"));
                            }
                        }
                        if s.ascii && !now.ascii {
                            let line = text.lines().find(|l| !l.is_ascii()).unwrap_or("");
                            failures.push(format!("{what} : {line}"));
                        }
                    }
                    for part in human_parts(k, e.id(), &text) {
                        if let Some(word) = residual_french(lang, &part) {
                            failures.push(format!("{what} : texte français (« {word} ») : {part}"));
                        }
                    }
                }
            }
        }
    }
    set_lang(Lang::Fr);
    assert!(checked > 1000, "trop peu de fichiers vérifiés : {checked}");
    failures.sort();
    failures.dedup();
    assert!(
        failures.is_empty(),
        "{} problème(s) :\n{}",
        failures.len(),
        failures
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
