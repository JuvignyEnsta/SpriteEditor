//! # sprite-i18n — traduction de l'éditeur
//!
//! Le **français est la langue source** : les textes du code sont en
//! français et servent de clés (`msgid`) aux catalogues `i18n/<langue>/
//! <domaine>.po` (anglais, allemand, espagnol), inclus dans le binaire.
//!
//! - [`tr!`] remplace `format!` pour un texte visible : les quatre
//!   variantes sont résolues **à la compilation** (les champs `{…}` d'une
//!   traduction doivent être ceux de l'original, sinon la compilation
//!   échoue) et la langue courante choisit à l'exécution ;
//! - [`t`] traduit un texte sans champ, connu seulement à l'exécution
//!   (libellé d'une table constante marqué par [`ts!`]) ;
//! - un texte sans traduction reste en français.
//!
//! La langue courante est globale ([`set_lang`], [`lang`]). Tant qu'elle
//! n'est pas fixée, elle vaut [`Lang::Fr`] : les bibliothèques et leurs
//! tests produisent les textes source. L'application et la ligne de
//! commande la fixent au démarrage ([`Lang::DEFAULT`] = anglais, ou la
//! configuration de l'utilisateur, lue et écrite par [`config`] avec les
//! mêmes chemins pour les deux programmes).
//!
//! ```
//! use sprite_i18n::{Lang, t_in, tr};
//! let n = 3;
//! assert_eq!(tr!("{n} sprites"), "3 sprites"); // langue non fixée : français
//! assert_eq!(t_in(Lang::Fr, "Fichier"), "Fichier");
//! ```

pub mod config;
pub mod po;

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

pub use sprite_i18n_macros::tr;

/// Langue de l'interface et des textes produits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Français (langue source du code).
    Fr,
    /// Anglais.
    En,
    /// Allemand.
    De,
    /// Espagnol.
    Es,
}

impl Lang {
    /// Langue par défaut de l'application et de la ligne de commande.
    pub const DEFAULT: Lang = Lang::En;
    /// Toutes les langues, dans l'ordre proposé à l'utilisateur.
    pub const ALL: [Lang; 4] = [Lang::En, Lang::Fr, Lang::De, Lang::Es];

    /// Code ISO 639-1 (`"en"`, `"fr"`, `"de"`, `"es"`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::De => "de",
            Lang::Es => "es",
        }
    }

    /// Nom de la langue dans cette langue (« English », « Français »…).
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::De => "Deutsch",
            Lang::Es => "Español",
        }
    }

    /// Langue d'un code (`"de"`, `"de_DE.UTF-8"`, `"DE"`…), `None` si
    /// inconnue.
    pub fn from_code(code: &str) -> Option<Lang> {
        let c = code.trim().to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| {
            c == l.code()
                || c.starts_with(&format!("{}_", l.code()))
                || c.starts_with(&format!("{}-", l.code()))
        })
    }
}

/// Langue courante : 0 = non fixée (français), sinon rang + 1 dans
/// [`Lang::ALL`].
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Fixe la langue courante de tout le processus.
pub fn set_lang(lang: Lang) {
    let rank = Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0);
    CURRENT.store(rank as u8 + 1, Ordering::Relaxed);
}

/// Langue courante ([`Lang::Fr`] tant que [`set_lang`] n'a pas été
/// appelée).
pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        0 => Lang::Fr,
        n => Lang::ALL[usize::from(n - 1) % Lang::ALL.len()],
    }
}

fn table(lang: Lang) -> Option<&'static HashMap<String, String>> {
    static TABLES: [OnceLock<HashMap<String, String>>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let i = po::TARGETS.iter().position(|&c| c == lang.code())?;
    Some(TABLES[i].get_or_init(|| {
        po::sources(lang.code())
            .iter()
            .flat_map(|text| po::parse(text))
            .filter(|(id, tr)| !id.is_empty() && !tr.is_empty())
            .collect()
    }))
}

/// Traduction de `text` (texte français) dans `lang` ; `text` lui-même en
/// français ou sans traduction.
pub fn t_in(lang: Lang, text: &str) -> &str {
    table(lang)
        .and_then(|t| t.get(text))
        .map_or(text, String::as_str)
}

/// Traduction de `text` (texte français) dans la langue courante.
pub fn t(text: &str) -> &str {
    t_in(lang(), text)
}

/// Marque un littéral français d'une table constante comme **à traduire**
/// (il sera traduit à l'affichage par [`t`]) : rend le littéral tel quel,
/// et le signale à l'outil d'extraction.
#[macro_export]
macro_rules! ts {
    ($s:literal) => {
        $s
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_names() {
        assert_eq!(Lang::from_code("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(Lang::from_code("ES"), Some(Lang::Es));
        assert_eq!(Lang::from_code("pt"), None);
        assert_eq!(Lang::DEFAULT.code(), "en");
        assert_eq!(Lang::De.native_name(), "Deutsch");
    }

    #[test]
    fn po_parsing_and_escapes() {
        let e = po::parse(
            "# c\nmsgid \"a \\\"b\\\"\"\n\"\\n suite\"\nmsgstr \"x\"\n\"y\"\n\nmsgid \"vide\"\nmsgstr \"\"\n",
        );
        assert_eq!(e[0], ("a \"b\"\n suite".to_owned(), "xy".to_owned()));
        assert_eq!(e[1], ("vide".to_owned(), String::new()));
        let s = "a \"b\"\n\\ c\t";
        assert_eq!(po::unescape(&po::escape(s)), s);
        assert_eq!(po::unescape("a \\\n    b"), "a b");
    }

    #[test]
    fn placeholders_and_literals() {
        assert_eq!(
            po::placeholders("{n} sur {x:02X} {{brut}} {}"),
            vec!["{n}", "{x:02X}", "{}"]
        );
        assert_eq!(
            po::rust_literal("\"a\\\"b\", reste"),
            Some(("a\"b".to_owned(), 6))
        );
        assert_eq!(
            po::rust_literal("r#\"a\"b\"# x"),
            Some(("a\"b".to_owned(), 8))
        );
        assert_eq!(po::rust_literal("x"), None);
    }

    #[test]
    fn untranslated_text_stays_french() {
        assert_eq!(
            t_in(Lang::En, "texte absent des catalogues"),
            "texte absent des catalogues"
        );
        assert_eq!(t_in(Lang::Fr, "Fichier"), "Fichier");
    }

    /// Chaque traduction a les mêmes champs de format que son original.
    #[test]
    fn catalog_placeholders_match() {
        for l in po::TARGETS {
            for text in po::sources(l) {
                for (id, tr) in po::parse(text) {
                    if !tr.is_empty() {
                        assert_eq!(po::placeholders(&id), po::placeholders(&tr), "{l} : {id}");
                    }
                }
            }
        }
    }
}
