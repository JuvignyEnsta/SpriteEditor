//! Traduction des textes du catalogue des machines et des diagnostics.
//!
//! Aucun test n'appelle `sprite_i18n::set_lang` : la langue courante est
//! un état global partagé par les tests exécutés en parallèle. Les
//! traductions sont lues par `t_in` et dans les catalogues eux-mêmes.

use sprite_core::{Palette, Project, Size};
use sprite_hardware::model::{ColorModel, PhysicalPalette, SupportLevel};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{Severity, machines};
use sprite_i18n::{Lang, po, t_in};
use std::collections::{BTreeSet, HashMap};

const TARGETS: [Lang; 3] = [Lang::En, Lang::De, Lang::Es];

/// Textes identiques dans toutes les langues : sigles, adresses et noms
/// propres, sans mot français.
const SAME_EVERYWHERE: &[&str] = &["Layer 2", "VGA 12h", "Blitter", "$E7DC = $2A."];

/// Noms des 64 couleurs de l'EGA : motif binaire des registres de palette
/// (`rgbRGB 010100`), identique dans toutes les langues.
fn is_ega_code_name(text: &str) -> bool {
    text.strip_prefix("rgbRGB ")
        .is_some_and(|bits| bits.len() == 6 && bits.bytes().all(|b| b == b'0' || b == b'1'))
}

/// Entrées traduites (`msgstr` non vide) des catalogues d'une langue.
fn entries(lang: Lang) -> HashMap<String, String> {
    po::sources(lang.code())
        .iter()
        .flat_map(|text| po::parse(text))
        .filter(|(_, tr)| !tr.is_empty())
        .collect()
}

/// Textes français à traduire du catalogue des machines : noms de modes,
/// remarques (machines, modes, limites, modes prévus) et noms de couleurs
/// des palettes fixes.
fn catalog_texts() -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    for machine in machines() {
        out.insert(machine.notes);
        for mode in machine.modes {
            out.insert(mode.name);
            out.insert(mode.notes);
            if let Some(limits) = mode.limits {
                out.insert(limits.notes);
            }
            if let ColorModel::Indexed {
                physical: PhysicalPalette::Fixed(colors),
                ..
            } = mode.color
            {
                out.extend(colors.iter().map(|c| c.name));
            }
        }
        for planned in machine.planned {
            out.extend([planned.name, planned.inception_claim, planned.remark]);
        }
    }
    out.remove("");
    out
}

#[test]
fn every_catalog_text_is_translated() {
    let texts = catalog_texts();
    assert!(texts.len() > 300, "catalogue trop court : {}", texts.len());
    let tables = TARGETS.map(entries);
    for text in texts {
        for (lang, table) in TARGETS.iter().zip(&tables) {
            assert!(
                table.contains_key(text),
                "{} : pas de traduction pour « {text} »",
                lang.code()
            );
        }
        // Un texte français n'est rendu tel quel dans les trois langues que
        // s'il ne contient aucun mot français (sigle, nom propre, adresse).
        let unchanged = TARGETS.iter().all(|&l| t_in(l, text) == text);
        assert!(
            !unchanged || SAME_EVERYWHERE.contains(&text) || is_ega_code_name(text),
            "« {text} » est identique au français dans les trois langues"
        );
    }
}

#[test]
fn machine_names_keep_proper_nouns() {
    for lang in TARGETS {
        assert_eq!(t_in(lang, "ZX Spectrum"), "ZX Spectrum");
        assert_eq!(t_in(lang, "CPC 464"), "CPC 464");
    }
    assert_eq!(t_in(Lang::En, "PC moderne"), "Modern PC");
    assert_eq!(t_in(Lang::De, "PC moderne"), "Moderner PC");
    assert_eq!(t_in(Lang::Es, "PC moderne"), "PC moderno");
    assert_eq!(t_in(Lang::En, "TO7 (8 couleurs)"), "TO7 (8 colors)");
}

#[test]
fn glossary_of_support_levels() {
    let expected = [
        ("prévue", ["planned", "geplant", "prevista"]),
        ("spécifiée", ["specified", "spezifiziert", "especificada"]),
        (
            "édition fonctionnelle",
            [
                "editing supported",
                "Bearbeitung möglich",
                "edición funcional",
            ],
        ),
        (
            "export natif testé",
            [
                "native export tested",
                "nativer Export getestet",
                "exportación nativa probada",
            ],
        ),
    ];
    for (source, translations) in expected {
        for (lang, translation) in TARGETS.iter().zip(translations) {
            assert_eq!(t_in(*lang, source), translation);
        }
    }
}

/// Tant que la langue n'est pas fixée, les diagnostics et les libellés
/// sont produits en français (langue source).
#[test]
fn diagnostics_are_french_by_default() {
    assert_eq!(SupportLevel::Planned.label(), "prévue");
    assert_eq!(Severity::Warning.label(), "avertissement");
    let project = Project::new(
        "test",
        "machine-inconnue",
        "mode-inconnu",
        Palette::new("p", Vec::new()),
        Size::new(8, 8),
        0,
    )
    .unwrap();
    let report = validate_project(&project);
    let diagnostic = &report.diagnostics[0];
    assert_eq!(diagnostic.code, "project.unknown-mode");
    assert_eq!(
        diagnostic.message,
        "machine/mode inconnus : machine-inconnue/mode-inconnu"
    );
    assert_eq!(
        diagnostic.suggestion.as_deref(),
        Some("choisir un mode du catalogue (commande « profiles » de la CLI)")
    );
    assert_eq!(
        t_in(
            Lang::En,
            "choisir un mode du catalogue (commande « profiles » de la CLI)"
        ),
        "choose a mode from the catalog (CLI \"profiles\" command)"
    );
}
