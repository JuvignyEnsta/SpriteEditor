//! Outil de maintenance des catalogues : relève dans les sources les
//! littéraux de `tr!(…)`, `ts!(…)` et `t(…)`, et tient à jour
//! `i18n/<langue>/<domaine>.po`.
//!
//! - sans argument : ajoute aux catalogues les textes absents (`msgstr`
//!   vide, à traduire) ;
//! - `--domain <nom>` : ne traite que ce domaine (`app`, `core`,
//!   `hardware`, `formats`, `cli`), pour travailler à plusieurs sans
//!   toucher les catalogues des autres ;
//! - `--check` : n'écrit rien ; affiche par langue et par domaine les
//!   textes non traduits et les entrées qui ne servent plus, et sort avec
//!   le code 1 s'il manque une traduction.
//!
//! À lancer depuis la racine du dépôt :
//! `cargo run -p sprite-i18n --bin i18n-extract [-- --check]`.

use sprite_i18n::po;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Crates relevés et domaine de leurs textes.
const CRATES: [(&str, &str); 6] = [
    ("sprite-app", "app"),
    ("sprite-core", "core"),
    ("sprite-render", "core"),
    ("sprite-hardware", "hardware"),
    ("sprite-formats", "formats"),
    ("sprite-cli", "cli"),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Littéraux des appels `tr!(`, `ts!(` et `t(` d'une source, dans l'ordre.
fn literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for marker in ["tr!(", "ts!(", "t("] {
        let mut from = 0;
        while let Some(i) = src[from..].find(marker) {
            let at = from + i;
            from = at + marker.len();
            let before = src[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '!') {
                continue;
            }
            let rest = src[from..].trim_start();
            if let Some((value, _)) = po::rust_literal(rest)
                && value.chars().any(char::is_alphabetic)
            {
                out.push(value);
            }
        }
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let check = args.iter().any(|a| a == "--check");
    let only = args
        .iter()
        .position(|a| a == "--domain")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let root = Path::new("crates");
    if !root.is_dir() || !Path::new("i18n").is_dir() {
        eprintln!("à lancer depuis la racine du dépôt (dossiers crates/ et i18n/)");
        return ExitCode::from(2);
    }
    // Textes par domaine, dans l'ordre de rencontre, sans doublon (un
    // texte déjà pris par un domaine précédent n'est pas répété).
    let domains = ["app", "core", "hardware", "formats", "cli"];
    let mut seen = BTreeSet::new();
    let mut wanted: Vec<Vec<String>> = vec![Vec::new(); domains.len()];
    for (krate, domain) in CRATES {
        let mut files = Vec::new();
        rust_files(&root.join(krate).join("src"), &mut files);
        let slot = domains.iter().position(|d| *d == domain).unwrap_or(0);
        for f in files {
            let Ok(src) = std::fs::read_to_string(&f) else {
                continue;
            };
            for text in literals(&src) {
                if seen.insert(text.clone()) {
                    wanted[slot].push(text);
                }
            }
        }
    }
    let mut missing_total = 0;
    for lang in po::TARGETS {
        // Traductions existantes de la langue, tous domaines confondus.
        let mut known = std::collections::BTreeMap::new();
        for d in domains {
            let path = format!("i18n/{lang}/{d}.po");
            for (id, tr) in po::parse(&std::fs::read_to_string(&path).unwrap_or_default()) {
                known.entry(id).or_insert((tr, d));
            }
        }
        for (slot, d) in domains.iter().enumerate() {
            if only.as_deref().is_some_and(|o| o != *d) {
                continue;
            }
            let path = format!("i18n/{lang}/{d}.po");
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let entries = po::parse(&text);
            let untranslated: Vec<&String> = wanted[slot]
                .iter()
                .filter(|w| known.get(*w).is_none_or(|(tr, _)| tr.is_empty()))
                .collect();
            let obsolete = entries.iter().filter(|(id, _)| !seen.contains(id)).count();
            missing_total += untranslated.len();
            if check {
                println!(
                    "{lang}/{d} : {} texte(s), {} non traduit(s), {obsolete} entrée(s) inutilisée(s)",
                    wanted[slot].len(),
                    untranslated.len()
                );
                for u in untranslated.iter().take(5) {
                    println!("    à traduire : {}", po::escape(u));
                }
                continue;
            }
            let mut add = String::new();
            for w in &wanted[slot] {
                if !known.contains_key(w) {
                    add.push_str(&format!("\nmsgid \"{}\"\nmsgstr \"\"\n", po::escape(w)));
                }
            }
            if !add.is_empty()
                && let Err(e) = std::fs::write(&path, format!("{text}{add}"))
            {
                eprintln!("{path} : {e}");
                return ExitCode::from(2);
            }
        }
    }
    if check && missing_total > 0 {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
