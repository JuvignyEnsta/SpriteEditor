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
        "asm" | "s" => Kind::Asm,
        "txt" | "json" | "h" | "rs" | "py" | "cfg" => Kind::Text,
        "tap" | "prg" | "mgt" | "dsk" if basic_exporter => Kind::Container,
        _ => Kind::Binary,
    }
}

/// Longueur maximale d'une ligne BASIC selon l'exporteur : éditeur d'écran
/// du C64 (80), tampon de saisie de l'Oric (78), lignes générées du DAI, de
/// l'Enterprise et du Picocomputer (100), Applesoft (239 exclus), tampon de
/// saisie de 255 caractères ailleurs.
fn line_limit(exporter: &str) -> usize {
    match exporter.split('-').next().unwrap_or("") {
        "c64" => 80,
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
    "rem afficher",
    "EFFACE",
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
            .map(str::to_owned)
            .collect(),
    }
}

/// Propriétés d'un programme BASIC en français, à conserver en traduction.
#[derive(Debug, Clone)]
struct BasicShape {
    numbers: Vec<String>,
    lengths: Vec<usize>,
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
        lengths: text.lines().map(str::len).collect(),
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
                    let key = (format!("{machine}/{mode}/{}", e.id()), f.name.clone());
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
                        // Une ligne traduite plus longue que la limite, et plus
                        // longue qu'en français (une ligne de code identique
                        // dans toutes les langues n'est pas du ressort de la
                        // traduction).
                        let limit = line_limit(e.id());
                        let long = text
                            .lines()
                            .zip(&s.lengths)
                            .find(|(l, fr)| l.len() > limit && l.len() > **fr)
                            .map(|(l, _)| l);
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
