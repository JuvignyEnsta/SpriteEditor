//! Configuration de l'utilisateur, conservée d'un lancement à l'autre.
//!
//! Fichier texte `clé = "valeur"` : `$XDG_CONFIG_HOME/sprite-editor/
//! config.toml` (à défaut `~/.config/sprite-editor/config.toml`) sous
//! Linux, `%APPDATA%\SpriteEditor\config.toml` sous Windows. Une seule clé
//! pour l'instant : `language` (`en`, `fr`, `de`, `es`). Un fichier
//! absent, illisible ou une valeur inconnue donnent la valeur par défaut
//! (anglais) : la configuration ne doit jamais empêcher le démarrage.

use sprite_i18n::Lang;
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

impl Config {
    /// Emplacement du fichier de configuration, `None` si aucun dossier
    /// personnel n'est connu.
    pub fn path() -> Option<PathBuf> {
        let var = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        if cfg!(windows) {
            return var("APPDATA").map(|d| d.join("SpriteEditor").join("config.toml"));
        }
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|d| d.join("sprite-editor").join("config.toml"))
    }

    /// Lit un texte de configuration (lignes `clé = "valeur"`, `#` pour
    /// les commentaires ; clés inconnues ignorées).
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

    /// Texte du fichier de configuration.
    pub fn to_text(self) -> String {
        format!(
            "# Sprite editor configuration\n# language: en, fr, de, es\nlanguage = \"{}\"\n",
            self.language.code()
        )
    }

    /// Charge la configuration (valeurs par défaut si le fichier manque).
    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map_or_else(Self::default, |t| Self::parse(&t))
    }

    /// Enregistre la configuration.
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
}
