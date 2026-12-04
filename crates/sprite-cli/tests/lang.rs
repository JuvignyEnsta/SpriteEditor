//! Langue de `sprite-cli` : aide clap traduite, priorité `--lang` >
//! `SPRITE_EDITOR_LANG` > configuration > anglais, codes invalides.
//!
//! Chaque test lance le binaire dans un processus séparé (la langue est un
//! état global du processus) avec un `XDG_CONFIG_HOME` (et `APPDATA`)
//! propre au test, sous le dossier temporaire de `target` : la vraie
//! configuration de l'utilisateur n'est jamais lue ni écrite.

// Fonctions d'aide des tests (hors `#[test]`) : un échec d'E/S doit faire
// échouer le test (CLAUDE.md §4).
#![allow(clippy::unwrap_used)]

use sprite_i18n::Lang;
use sprite_i18n::config::Config;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Dossier de configuration vide propre au test `name`, avec un
/// `config.toml` de langue `lang` si demandé.
fn config_home(name: &str, lang: Option<Lang>) -> PathBuf {
    let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sprite-cli-lang")
        .join(name);
    // Absence tolérée : premier lancement du test.
    let _ = std::fs::remove_dir_all(&home);
    for dir in [home.join("sprite-editor"), home.join("SpriteEditor")] {
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(language) = lang {
            std::fs::write(dir.join("config.toml"), Config { language }.to_text()).unwrap();
        }
    }
    home
}

/// Lance `sprite-cli args…` avec la configuration `home` et, si fournie,
/// la variable `SPRITE_EDITOR_LANG`.
fn run(home: &Path, env_lang: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sprite-cli"));
    cmd.args(args)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home)
        .env_remove("SPRITE_EDITOR_LANG");
    if let Some(v) = env_lang {
        cmd.env("SPRITE_EDITOR_LANG", v);
    }
    cmd.output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn help_is_translated() {
    let home = config_home("help", None);
    for (lang, about, heading, new) in [
        (
            "en",
            "Retro sprite editor — command-line tools",
            "Commands:",
            "Creates an empty project.",
        ),
        (
            "fr",
            "Éditeur de sprites rétro — outils en ligne de commande",
            "Commandes:",
            "Crée un projet vide.",
        ),
        (
            "de",
            "Retro-Sprite-Editor — Kommandozeilenwerkzeuge",
            "Befehle:",
            "Erstellt ein leeres Projekt.",
        ),
        (
            "es",
            "Editor de sprites retro — herramientas de línea de órdenes",
            "Órdenes:",
            "Crea un proyecto vacío.",
        ),
    ] {
        let o = run(&home, None, &["--lang", lang, "--help"]);
        assert!(o.status.success(), "{lang}");
        let text = stdout(&o);
        assert!(text.starts_with(about), "{lang} : {text}");
        assert!(text.contains(heading), "{lang} : {text}");
        assert!(text.contains(new), "{lang} : {text}");
    }
    // Aide d'une sous-commande, option placée après elle, forme `=`.
    let text = stdout(&run(&home, None, &["new", "--help", "--lang=de"]));
    assert!(text.contains("Aufruf: sprite-cli new"), "{text}");
    assert!(
        text.contains("Argumente:") && text.contains("Optionen:"),
        "{text}"
    );
    assert!(text.contains("Ausgabedatei."), "{text}");
    assert!(text.contains("Zeigt die Hilfe an."), "{text}");
    // Sous-commande `help` et ordre des arguments positionnels.
    let text = stdout(&run(&home, None, &["--lang", "es", "help", "convert"]));
    let (source, output) = (
        text.find("Proyecto de origen.").unwrap(),
        text.find("Proyecto de salida.").unwrap(),
    );
    assert!(source < output, "{text}");
}

#[test]
fn language_priority() {
    let none = config_home("priority-none", None);
    let de = config_home("priority-de", Some(Lang::De));
    let about = |o: Output| stdout(&o).lines().next().unwrap_or_default().to_owned();
    // Rien : anglais.
    assert_eq!(
        about(run(&none, None, &["--help"])),
        "Retro sprite editor — command-line tools"
    );
    // Configuration seule.
    assert_eq!(
        about(run(&de, None, &["--help"])),
        "Retro-Sprite-Editor — Kommandozeilenwerkzeuge"
    );
    // La variable l'emporte sur la configuration.
    assert_eq!(
        about(run(&de, Some("es"), &["--help"])),
        "Editor de sprites retro — herramientas de línea de órdenes"
    );
    // L'option l'emporte sur la variable, même invalide.
    assert_eq!(
        about(run(&de, Some("es"), &["--lang", "fr", "--help"])),
        "Éditeur de sprites rétro — outils en ligne de commande"
    );
    assert_eq!(
        about(run(&de, Some("pt"), &["--lang", "en", "--help"])),
        "Retro sprite editor — command-line tools"
    );
    // Variable vide : ignorée.
    assert_eq!(
        about(run(&de, Some(""), &["--help"])),
        "Retro-Sprite-Editor — Kommandozeilenwerkzeuge"
    );
    // Messages des commandes aussi.
    let o = run(
        &de,
        None,
        &["new", "--machine", "x", "--mode", "y", "p.rsprite"],
    );
    assert_eq!(o.status.code(), Some(2));
    assert!(
        stderr(&o).starts_with("Fehler: unbekannter Modus x/y"),
        "{}",
        stderr(&o)
    );
}

#[test]
fn invalid_language_codes() {
    let home = config_home("invalid", None);
    let o = run(&home, None, &["--lang", "xx", "profiles"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    assert_eq!(
        stderr(&o).trim_end(),
        "error: option --lang: unknown language \"xx\"; valid codes: en, fr, de, es"
    );
    let o = run(&home, Some("klingon"), &["profiles"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        stderr(&o).trim_end(),
        "error: variable SPRITE_EDITOR_LANG: unknown language \"klingon\"; valid codes: en, fr, de, es"
    );
    // Erreur dans la langue de la configuration.
    let fr = config_home("invalid-fr", Some(Lang::Fr));
    let o = run(&fr, None, &["--lang=xx", "profiles"]);
    assert!(
        stderr(&o).contains("langue « xx » inconnue ; codes admis : en, fr, de, es"),
        "{}",
        stderr(&o)
    );
    // Codes régionaux admis comme pour la configuration.
    let o = run(&home, Some("de_DE.UTF-8"), &["--help"]);
    assert!(stdout(&o).starts_with("Retro-Sprite-Editor"));
}
