//! Configuration de l'utilisateur, partagée par l'application et la ligne
//! de commande et conservée d'un lancement à l'autre.
//!
//! Fichier texte `clé = "valeur"` : `$XDG_CONFIG_HOME/sprite-editor/
//! config.toml` (à défaut `~/.config/sprite-editor/config.toml`) sous
//! Linux, `%APPDATA%\SpriteEditor\config.toml` sous Windows. Une seule clé
//! pour l'instant : `language` (`en`, `fr`, `de`, `es`). Un fichier
//! absent, illisible ou une valeur inconnue donnent la valeur par défaut
//! ([`Lang::DEFAULT`], anglais) : la configuration ne doit jamais empêcher
//! le démarrage.
//!
//! `sprite-app` lit ce fichier au lancement et l'écrit depuis le dialogue
//! Préférences ; `sprite-cli` le lit seulement, après son option `--lang`
//! et la variable d'environnement `SPRITE_EDITOR_LANG` (ADR-052).
//!
//! ```
//! use sprite_i18n::Lang;
//! use sprite_i18n::config::Config;
//! let c = Config::parse("# commentaire\nlanguage = \"de\"\n");
//! assert_eq!(c.language, Lang::De);
//! assert_eq!(Config::parse(&c.to_text()), c);
//! ```

use crate::Lang;
use std::ffi::OsString;
use std::path::PathBuf;

/// Réglages enregistrés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Langue de l'interface et des textes produits.
    pub language: Lang,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: Lang::DEFAULT,
        }
    }
}

/// Chemin du fichier selon le système (`windows`) et les variables
/// d'environnement fournies par `var` (une variable vide compte comme
/// absente).
fn path_from(windows: bool, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if windows {
        return var("APPDATA").map(|d| d.join("SpriteEditor").join("config.toml"));
    }
    var("XDG_CONFIG_HOME")
        .or_else(|| var("HOME").map(|h| h.join(".config")))
        .map(|d| d.join("sprite-editor").join("config.toml"))
}

impl Config {
    /// Emplacement du fichier de configuration, `None` si aucun dossier
    /// personnel n'est connu (ni `XDG_CONFIG_HOME` ni `HOME` sous Linux,
    /// pas d'`APPDATA` sous Windows).
    pub fn path() -> Option<PathBuf> {
        path_from(cfg!(windows), |k| std::env::var_os(k))
    }

    /// Lit un texte de configuration (lignes `clé = "valeur"`, `#` pour
    /// les commentaires ; clés et valeurs inconnues ignorées).
    pub fn parse(text: &str) -> Self {
        let mut config = Self::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if let Some((key, value)) = line.split_once('=')
                && key.trim() == "language"
                && let Some(lang) = Lang::from_code(value.trim().trim_matches('"'))
            {
                config.language = lang;
            }
        }
        config
    }

    /// Texte du fichier de configuration (relu à l'identique par
    /// [`Config::parse`]).
    pub fn to_text(self) -> String {
        format!(
            "# Sprite editor configuration\n# language: en, fr, de, es\nlanguage = \"{}\"\n",
            self.language.code()
        )
    }

    /// Charge la configuration (valeurs par défaut si le fichier manque ou
    /// ne se lit pas).
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map_or_else(Self::default, |t| Self::parse(&t))
    }

    /// Enregistre la configuration, en créant son dossier au besoin.
    ///
    /// # Erreurs
    /// Dossier personnel inconnu, dossier ou fichier non inscriptible.
    pub fn save(self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "no configuration directory")
        })?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        assert_eq!(Config::default().language, Lang::En);
        for lang in Lang::ALL {
            let c = Config { language: lang };
            assert_eq!(Config::parse(&c.to_text()), c);
        }
        assert_eq!(Config::parse("language = \"xx\"\n"), Config::default());
        assert_eq!(Config::parse("# rien\nautre = 3\n"), Config::default());
        assert_eq!(
            Config::parse("language=de # commentaire").language,
            Lang::De
        );
    }

    #[test]
    fn paths() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| OsString::from(v))
            }
        };
        assert_eq!(
            path_from(false, env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
            Some(PathBuf::from("/x/sprite-editor/config.toml"))
        );
        assert_eq!(
            path_from(false, env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")])),
            Some(PathBuf::from("/h/.config/sprite-editor/config.toml"))
        );
        assert_eq!(path_from(false, env(&[])), None);
        assert_eq!(
            path_from(true, env(&[("APPDATA", "C:/A"), ("HOME", "/h")])),
            Some(
                PathBuf::from("C:/A")
                    .join("SpriteEditor")
                    .join("config.toml")
            )
        );
    }
}
