//! `sprite-cli` — outils non interactifs réutilisant le noyau.
//!
//! Exemples :
//!
//! ```text
//! sprite-cli profiles
//! sprite-cli new --machine zx-spectrum --mode sw-attr8x8 --size 16x16 heros.rsprite
//! sprite-cli validate heros.rsprite
//! sprite-cli export heros.rsprite --format zx-linear --out build/
//! sprite-cli convert heros.rsprite --machine cpc --mode sw-mode0 heros-cpc.rsprite
//! sprite-cli import-png perso.png --machine c64 --mode hw-multicolor --cell 12x21 perso.rsprite
//! sprite-cli layers heros-c64.rsprite --sprite 0:0 --set hires1,mc heros-compose.rsprite
//! sprite-cli layers balle-msx.rsprite --sprite 0:0 --set plan1,plan2,plan3 balle-3plans.rsprite
//! sprite-cli layers heros-msx2.rsprite --sprite 0:0 --set or1=1,or2=2,or3=4,or4=8 heros-ou.rsprite
//! sprite-cli layers boss-next.rsprite --sprite 0:0 --set grid,omit-empty,auto-offsets boss-tuiles.rsprite
//! sprite-cli matrix --format markdown --output docs/hardware/support-matrix.md
//! sprite-cli --lang fr --help
//! ```
//!
//! Codes de sortie : 0 succès, 1 projet non conforme (validate), 2 erreur.
//!
//! # Langue
//!
//! Messages et aide sont en anglais, français, allemand ou espagnol
//! (ADR-052). La langue vient, par ordre de priorité, de l'option
//! `--lang <en|fr|de|es>` (acceptée partout sur la ligne), de la variable
//! d'environnement `SPRITE_EDITOR_LANG`, de la clé `language` du fichier de
//! configuration partagé avec l'application ([`sprite_i18n::config`]), et à
//! défaut de l'anglais. Une valeur inconnue de l'option ou de la variable
//! est une erreur (code 2) qui liste les codes admis.
//!
//! Les textes d'aide de clap sont construits à l'exécution : la langue est
//! donc fixée **avant** de construire la commande, par une pré-analyse des
//! arguments ([`lang_arg`]), afin que `--lang de --help` soit traduit.
//! Les messages d'erreur propres à clap (argument inconnu, valeur
//! manquante…) restent en anglais.

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use sprite_core::{LoopMode, PlayDirection, Project, Size, SpriteRef};
use sprite_formats::export::{
    ExportOptions, ExportScope, exporters_for, run_export_with, write_outputs,
};
use sprite_formats::import::{ImportOptions, PaletteStrategy, import_png};
use sprite_formats::{exporters, load_project, matrix, save_project};
use sprite_hardware::convert::{ConversionOptions, convert_project};
use sprite_hardware::model::{default_fill, default_palette};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{Severity, find_mode, machines};
use sprite_i18n::config::Config;
use sprite_i18n::{Lang, t, tr};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

/// Variable d'environnement de la langue (après `--lang`, avant la
/// configuration).
const LANG_ENV: &str = "SPRITE_EDITOR_LANG";

// Les textes d'aide sont des expressions `t(…)` évaluées par
// `Cli::command()`, donc dans la langue courante. Dans chaque sous-commande,
// les arguments positionnels précèdent les options : clap ordonne les
// rubriques personnalisées (voir `localize`) par première apparition.
#[derive(Parser)]
#[command(
    name = "sprite-cli",
    version,
    about = t("Éditeur de sprites rétro — outils en ligne de commande")
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    #[arg(
        long,
        global = true,
        value_name = "CODE",
        value_parser = parse_lang,
        help = t("Langue des messages et de l'aide : en, fr, de, es (sinon variable SPRITE_EDITOR_LANG, puis configuration, puis anglais)")
    )]
    lang: Option<Lang>,
}

#[derive(Clone, Copy, ValueEnum)]
enum MatrixFormat {
    Markdown,
    Latex,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = t("Liste les machines et modes (statut de prise en charge)."))]
    Profiles {
        #[arg(long, help = t("Inclut les familles prévues non éditables."))]
        all: bool,
    },
    #[command(about = t("Liste les exporteurs (tous, ou ceux compatibles avec un projet)."))]
    Exporters {
        #[arg(help = t("Projet facultatif."))]
        project: Option<PathBuf>,
        #[arg(long, help = t("Affiche aussi les options de chaque exporteur."))]
        options: bool,
    },
    #[command(about = t("Crée un projet vide."))]
    New {
        #[arg(help = t("Fichier de sortie."))]
        output: PathBuf,
        #[arg(long, help = t("Identifiant de machine."))]
        machine: String,
        #[arg(long, help = t("Identifiant de mode."))]
        mode: String,
        #[arg(
            long,
            help = t("Taille du premier sprite (LxH), sinon taille par défaut du mode.")
        )]
        size: Option<String>,
        #[arg(long, default_value = t("Nouveau projet"), help = t("Nom du projet."))]
        name: String,
    },
    #[command(about = t("Affiche le contenu d'un projet."))]
    Info {
        #[arg(help = t("Projet."))]
        project: PathBuf,
    },
    #[command(about = t("Valide un projet contre sa machine cible."))]
    Validate {
        #[arg(help = t("Projet."))]
        project: PathBuf,
    },
    #[command(about = t("Exporte un projet."))]
    Export {
        #[arg(help = t("Projet."))]
        project: PathBuf,
        #[arg(long, help = t("Identifiant d'exporteur (voir « exporters »)."))]
        format: String,
        #[arg(long, help = t("Répertoire de sortie."))]
        out: PathBuf,
        #[arg(long, help = t("Sprite unique « planche:index » (à partir de 0)."))]
        sprite: Option<String>,
        #[arg(
            long = "opt",
            help = t("Option de l'exporteur « clé=valeur » (répétable ; voir « exporters --options »).")
        )]
        opt: Vec<String>,
    },
    #[command(about = t("Convertit un projet vers une autre machine/mode."))]
    Convert {
        #[arg(help = t("Projet source."))]
        project: PathBuf,
        #[arg(help = t("Projet de sortie."))]
        output: PathBuf,
        #[arg(long, help = t("Machine cible."))]
        machine: String,
        #[arg(long, help = t("Mode cible."))]
        mode: String,
        #[arg(long, help = t("Répare automatiquement les contraintes de bloc."))]
        repair: bool,
    },
    #[command(about = t("Crée un projet à partir d'un PNG."))]
    ImportPng {
        #[arg(help = t("Image PNG."))]
        png: PathBuf,
        #[arg(help = t("Projet de sortie."))]
        output: PathBuf,
        #[arg(long, help = t("Machine cible."))]
        machine: String,
        #[arg(long, help = t("Mode cible."))]
        mode: String,
        #[arg(long, help = t("Découpe en cellules LxH (une frame par cellule)."))]
        cell: Option<String>,
        #[arg(long, help = t("Reconstruit la palette depuis l'image (palettes libres)."))]
        rebuild_palette: bool,
    },
    #[command(about = t("Affiche ou modifie les couches d'un sprite composé (mode composé)."))]
    Layers {
        #[arg(help = t("Projet."))]
        project: PathBuf,
        #[arg(help = t("Projet de sortie (avec --set)."))]
        output: Option<PathBuf>,
        #[arg(long, help = t("Sprite « planche:index » (à partir de 0)."))]
        sprite: String,
        #[arg(
            long,
            help = t("Nouvelles couches, de l'avant vers l'arrière, séparées par des virgules : mc (multicolore) et hires1 à hires7 sur le C64, plan1 à plan32 sur le MSX1 et le TI-99/4A, sup1 à sup8 (superposition), or1=code à or4=code (OU, code fixe) ou or1 à or4 (OU, code par ligne) sur les MSX2, MSX2+ et turbo R ; sur le Spectrum Next, aC.L (ancre en colonne C, ligne L), uC.L (ancre d'un groupe unifié) et rC.L (tuile relative), suivis au besoin de /O (offset de palette), ou les mots grid (grille complète), grid-unified, omit-empty (omettre les tuiles vides) et auto-offsets (offsets déduits des pixels) ; pour les méta-sprites du CPC Plus et du RP6502, tC.L (tuile en colonne C, ligne L), ou grid et omit-empty ; pour les colonnes attachées de l'Amiga, tC.0 (colonne C), ou grid et omit-empty ; les pixels des couches retirées sont effacés (sauf sur le V9938 et dans les modes à tuiles, où la validation signale les pixels non représentables).")
        )]
        set: Option<String>,
    },
    #[command(about = t("Génère la matrice de support."))]
    Matrix {
        #[arg(long, value_enum, default_value = "markdown", help = t("Format."))]
        format: MatrixFormat,
        #[arg(long, help = t("Fichier de sortie (sinon sortie standard)."))]
        output: Option<PathBuf>,
    },
}

/// Langue d'un code de `--lang` ou de `SPRITE_EDITOR_LANG` (`fr`, `DE`,
/// `es_ES.UTF-8`… : voir [`Lang::from_code`]).
fn parse_lang(code: &str) -> Result<Lang, String> {
    Lang::from_code(code).ok_or_else(|| {
        let codes = Lang::ALL.map(Lang::code).join(", ");
        tr!("langue « {code} » inconnue ; codes admis : {codes}")
    })
}

/// Valeur brute de `--lang` (`--lang de` ou `--lang=de`) relevée avant
/// l'analyse par clap, à n'importe quelle position avant `--`.
fn lang_arg(args: &[OsString]) -> Option<String> {
    let mut it = args.iter().skip(1).map(|a| a.to_str());
    while let Some(arg) = it.next() {
        match arg {
            Some("--") => return None,
            Some("--lang") => return it.next().flatten().map(str::to_owned),
            Some(a) => {
                if let Some(v) = a.strip_prefix("--lang=") {
                    return Some(v.to_owned());
                }
            }
            None => {}
        }
    }
    None
}

/// Langue du programme : `--lang`, sinon `SPRITE_EDITOR_LANG`, sinon la
/// configuration (anglais par défaut). Fixe la langue de la configuration
/// avant d'examiner les deux autres sources, pour qu'une erreur sur l'une
/// d'elles soit déjà traduite.
///
/// # Erreurs
/// Code de langue inconnu dans l'option ou dans la variable.
fn startup_lang(args: &[OsString]) -> Result<Lang, String> {
    let configured = Config::load().language;
    sprite_i18n::set_lang(configured);
    if let Some(code) = lang_arg(args) {
        return parse_lang(&code).map_err(|e| tr!("option --lang : {e}"));
    }
    match std::env::var_os(LANG_ENV) {
        Some(v) if !v.is_empty() => {
            let code = v.to_string_lossy();
            parse_lang(&code).map_err(|e| tr!("variable {LANG_ENV} : {e}"))
        }
        _ => Ok(configured),
    }
}

/// Rubriques et ligne d'utilisation de l'aide dans la langue courante
/// (clap les écrit sinon en anglais), pour une commande et ses
/// sous-commandes.
fn localize(cmd: clap::Command) -> clap::Command {
    let usage = *cmd.get_styles().get_usage();
    let template = format!(
        "{{before-help}}{{about-with-newline}}\n{usage}{}:{usage:#} {{usage}}\n\n{{all-args}}{{after-help}}",
        t("Utilisation")
    );
    // Sous une rubrique personnalisée, clap trie les arguments par ordre
    // d'affichage puis par nom : on numérote les positionnels pour garder
    // leur ordre d'appel.
    let mut position = 0;
    cmd.help_template(template)
        .subcommand_help_heading(t("Commandes"))
        .mut_args(|a| {
            if a.is_positional() {
                position += 1;
                a.help_heading(t("Arguments")).display_order(position)
            } else {
                a.help_heading(t("Options"))
            }
        })
        .mut_subcommands(localize)
}

/// Commande clap complète, textes dans la langue courante : aide des
/// arguments (attributs `t(…)`), drapeaux `--help` et `--version`,
/// rubriques et sous-commande `help`.
fn command() -> clap::Command {
    let cmd = Cli::command()
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .global(true)
                .action(ArgAction::Help)
                .help(t("Affiche l'aide.")),
        )
        .arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .action(ArgAction::Version)
                .help(t("Affiche la version.")),
        );
    let mut cmd = localize(cmd);
    // La sous-commande `help` n'existe qu'une fois la commande construite :
    // on la traduit ensuite (clap ne reconstruit pas une commande construite).
    cmd.build();
    cmd.mut_subcommand("help", |h| {
        localize(h.about(t(
            "Affiche l'aide générale ou celle des sous-commandes indiquées.",
        )))
    })
}

fn parse_size(s: &str) -> Result<Size, String> {
    let (w, h) = s
        .split_once(['x', 'X', '×'])
        .ok_or_else(|| tr!("taille « {s} » : format attendu LxH (par exemple 16x16)"))?;
    let w: u32 = w
        .trim()
        .parse()
        .map_err(|_| tr!("largeur invalide : {w}"))?;
    let h: u32 = h
        .trim()
        .parse()
        .map_err(|_| tr!("hauteur invalide : {h}"))?;
    let size = Size::new(w, h);
    if !size.is_valid() {
        return Err(tr!("taille {w}×{h} invalide"));
    }
    Ok(size)
}

/// Affiche les sprites matériels d'une **grille × couches** (C64, ADR-073 ;
/// MSX1 et TI-99/4A, ADR-074 ; MSX2, MSX2+ et turbo R, ADR-075 ; image plus
/// grande qu'une tuile) : un par tuile
/// occupée, dans l'ordre des numéros, avec sa couche, sa tuile et son
/// décalage, puis, pour une règle limitée par ligne, les sprites de chaque
/// rangée de tuiles, et les erreurs de budget.
fn print_grid(
    rule: sprite_hardware::model::CompositionRule,
    stack: &sprite_core::LayerStack,
    sprite: &sprite_core::Sprite,
    tile: sprite_core::Size,
) {
    use sprite_hardware::compose::{grid_cells, grid_sprites, layer_label};
    let (cols, rows) = grid_cells(tile, sprite.size);
    let sprites = grid_sprites(rule, stack, sprite);
    let max = rule.total_sprites();
    println!(
        "{}",
        tr!(
            "grille de {cols}×{rows} tuiles de {}×{} : {} sprite(s) matériel(s) sur {max} (un par tuile occupée)",
            tile.width,
            tile.height,
            sprites.len()
        )
    );
    if matches!(
        rule,
        sprite_hardware::model::CompositionRule::V9938Planes { .. }
    ) {
        println!(
            "{}",
            t(
                "V9938 : numéros case par case (plan de base puis plans en OU de la case) ; chaque tuile a sa propre table de couleurs par ligne"
            )
        );
    }
    for (i, g) in sprites.iter().enumerate() {
        let label = stack
            .layers
            .get(g.rank)
            .map(|l| layer_label(l.kind, &l.name))
            .unwrap_or_default();
        println!(
            "  {}",
            tr!(
                "sprite n+{i} : couche {} « {label} », tuile ({}, {}) → X + {}, Y + {}",
                g.rank,
                g.col,
                g.row,
                u32::from(g.col) * tile.width,
                u32::from(g.row) * tile.height
            )
        );
    }
    if let Some(per_line) = rule.per_line() {
        let counts: Vec<String> =
            sprite_hardware::compose::grid_row_counts(rule, sprite.size, &sprites)
                .iter()
                .enumerate()
                .map(|(r, n)| tr!("rangée {r} : {n}"))
                .collect();
        println!(
            "{}",
            tr!(
                "sprites par ligne ({per_line} au plus) : {}",
                counts.join(", ")
            )
        );
    }
    for d in sprite_hardware::compose::grid_diagnostics(
        rule,
        stack,
        sprite,
        sprite_hardware::validate::Location::default(),
    ) {
        let e = d.message;
        println!("{}", tr!("erreur : {e}"));
    }
}

/// Pile demandée par `layers --set` : liste lue par
/// [`sprite_hardware::compose::parse_stack`], ou, pour les modes à tuiles
/// (sprites relatifs du Spectrum Next, méta-sprites du CPC Plus et du
/// RP6502, colonnes attachées de l'Amiga), le mot `grid` (grille complète des tuiles de l'image), suivi au
/// besoin de `omit-empty` (tuiles vides omises) ; `grid-unified` (groupe
/// unifié) et `auto-offsets` (offsets de palette déduits des pixels, 4 bits)
/// sont propres au Next. `omit-empty` et `auto-offsets` seuls s'appliquent à
/// la pile actuelle du sprite.
///
/// # Erreurs
/// Élément inconnu, mot réservé aux modes à tuiles (ou au Next) dans un
/// autre mode, `grid` mêlé à une liste de tuiles.
fn layers_spec(
    rule: sprite_hardware::model::CompositionRule,
    spec: &str,
    sprite: &sprite_core::Sprite,
) -> Result<sprite_core::LayerStack, String> {
    use sprite_hardware::compose::{
        next_deduce_offsets, next_grid, omit_empty_tiles, parse_stack, tile_grid,
    };
    use sprite_hardware::model::CompositionRule;
    const WORDS: [&str; 4] = ["grid", "grid-unified", "omit-empty", "auto-offsets"];
    let words: Vec<&str> = spec.split(',').map(str::trim).collect();
    let has = |w: &str| words.contains(&w);
    let rest: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !WORDS.contains(w))
        .collect();
    if words.iter().any(|w| WORDS.contains(w)) && !rule.is_tiled() {
        return Err(
            t("grid, grid-unified, omit-empty et auto-offsets sont réservés aux modes à tuiles (Spectrum Next, méta-sprites du CPC Plus et du RP6502, colonnes attachées de l'Amiga)").to_owned(),
        );
    }
    let next = matches!(rule, CompositionRule::NextRelative { .. });
    if !next && (has("grid-unified") || has("auto-offsets")) {
        return Err(t(
            "grid-unified et auto-offsets sont réservés aux sprites relatifs du Spectrum Next",
        )
        .to_owned());
    }
    let grid = has("grid") || has("grid-unified");
    let mut stack = match (grid, rest.is_empty()) {
        (true, true) if next => next_grid(sprite.size, has("grid-unified")),
        (true, true) => tile_grid(rule, sprite.size),
        (true, false) => {
            return Err(t("grid exclut une liste de tuiles : choisir l'un ou l'autre").to_owned());
        }
        // `omit-empty` ou `auto-offsets` seuls : appliqués à la pile actuelle.
        (false, true) => sprite_hardware::compose::effective_stack(rule, sprite).into_owned(),
        (false, false) => parse_stack(&rest.join(","))?,
    };
    if has("omit-empty") {
        stack = omit_empty_tiles(rule, &stack, sprite);
    }
    if has("auto-offsets") {
        stack = next_deduce_offsets(rule, &stack, sprite);
    }
    Ok(stack)
}

fn parse_sprite(s: &str) -> Result<SpriteRef, String> {
    let (a, b) = s
        .split_once(':')
        .ok_or_else(|| tr!("sprite « {s} » : format attendu planche:index (par exemple 0:1)"))?;
    Ok(SpriteRef::new(
        a.parse().map_err(|_| tr!("planche invalide : {a}"))?,
        b.parse().map_err(|_| tr!("index invalide : {b}"))?,
    ))
}

/// Libellé du mode de lecture d'une animation.
fn playback_label(loop_mode: LoopMode, direction: PlayDirection) -> &'static str {
    match (loop_mode, direction) {
        (LoopMode::Loop, PlayDirection::Forward) => t("boucle"),
        (LoopMode::Loop, PlayDirection::Reverse) => t("boucle, sens inverse"),
        (LoopMode::PingPong, _) => t("ping-pong"),
        (LoopMode::Once, PlayDirection::Forward) => t("une fois"),
        (LoopMode::Once, PlayDirection::Reverse) => t("une fois, sens inverse"),
    }
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Command::Profiles { all } => {
            for m in machines() {
                if m.modes.is_empty() && !all {
                    continue;
                }
                println!("{} [{}] — {}", t(m.name), m.id, m.support().label());
                for mode in m.modes {
                    println!(
                        "    {:<16} {:<55} {}",
                        mode.id,
                        t(mode.name),
                        mode.support.label()
                    );
                }
                if all {
                    for p in m.planned {
                        println!("    {:<16} {}", t("(prévu)"), t(p.name));
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Exporters { project, options } => {
            let (list, target): (Vec<_>, Option<(String, String)>) = match project {
                Some(path) => {
                    let p = load_project(&path).map_err(|e| e.to_string())?;
                    (exporters_for(&p), Some((p.machine.clone(), p.mode.clone())))
                }
                None => (exporters().to_vec(), None),
            };
            for e in list {
                let status = match &target {
                    Some((machine, mode)) => e.status_for(machine, mode),
                    None => e.status(),
                };
                // Noms, statuts et options des exporteurs : textes français
                // de sprite-formats, traduits à l'affichage comme dans
                // l'application.
                println!("{:<14} {:<60} {}", e.id(), t(e.name()), t(status.label()));
                if options {
                    for o in e.options() {
                        let (name, description, default) = (o.name, t(o.description), t(o.default));
                        println!(
                            "    {}",
                            tr!("--opt {name}=…  {description} (défaut : {default})")
                        );
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::New {
            machine,
            mode,
            size,
            name,
            output,
        } => {
            let (_, m) = find_mode(&machine, &mode).ok_or_else(|| {
                tr!("mode inconnu {machine}/{mode} (voir « sprite-cli profiles »)")
            })?;
            if !m.support.is_editable() {
                return Err(tr!(
                    "mode {name} au statut « {status} » : création impossible",
                    name = t(m.name),
                    status = m.support.label()
                ));
            }
            let size = size
                .as_deref()
                .map(parse_size)
                .transpose()?
                .unwrap_or(m.default_size);
            if !m.size_rule.accepts(size) {
                return Err(tr!(
                    "taille {w}×{h} non permise par le mode ({rule})",
                    w = size.width,
                    h = size.height,
                    rule = m.size_rule.describe()
                ));
            }
            let p = Project::new(
                name,
                machine,
                mode,
                default_palette(m),
                size,
                default_fill(m),
            )
            .map_err(|e| e.to_string())?;
            save_project(&output, &p).map_err(|e| e.to_string())?;
            println!("{}", tr!("projet créé : {}", output.display()));
            Ok(ExitCode::SUCCESS)
        }
        Command::Info { project } => {
            let p = load_project(&project).map_err(|e| e.to_string())?;
            println!("{}", tr!("projet  : {}", p.name));
            println!("{}", tr!("cible   : {}/{}", p.machine, p.mode));
            println!("{}", tr!("palettes: {}", p.palettes.len()));
            for (r, s) in p.sprites() {
                println!(
                    "  {}",
                    tr!(
                        "[{sheet}:{index}] {name} {w}×{h} palette {palette} — {anims} animation(s), {frames} frame(s)",
                        sheet = r.sheet,
                        index = r.sprite,
                        name = s.name,
                        w = s.size.width,
                        h = s.size.height,
                        palette = s.palette,
                        anims = s.animations.len(),
                        frames = s.frame_count()
                    )
                );
                if let Some(stack) = &s.layers {
                    println!(
                        "      {}",
                        tr!(
                            "couches (de l'avant vers l'arrière) : {}",
                            sprite_hardware::compose::stack_spec(stack)
                        )
                    );
                }
                for a in &s.animations {
                    println!(
                        "      {}",
                        tr!(
                            "« {name} » : {frames} frame(s), {fps} fps, {playback}",
                            name = a.name,
                            frames = a.len(),
                            fps = a.fps,
                            playback = playback_label(a.loop_mode, a.direction)
                        )
                    );
                }
            }
            for (i, sc) in p.scenes.iter().enumerate() {
                println!(
                    "  {}",
                    tr!(
                        "scène {n} « {name} » {w}×{h} : {count} placement(s)",
                        n = i + 1,
                        name = sc.name,
                        w = sc.size.width,
                        h = sc.size.height,
                        count = sc.placements.len()
                    )
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate { project } => {
            let p = load_project(&project).map_err(|e| e.to_string())?;
            let r = validate_project(&p);
            for d in &r.diagnostics {
                println!("{} [{}] {}", d, d.code, d.location.describe(Some(&p)));
            }
            let (errors, warnings) = (r.error_count(), r.count(Severity::Warning));
            println!("{}", tr!("{errors} erreur(s), {warnings} avertissement(s)"));
            Ok(if r.has_errors() {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Export {
            project,
            format,
            out,
            sprite,
            opt,
        } => {
            let p = load_project(&project).map_err(|e| e.to_string())?;
            let scope = match sprite {
                Some(s) => ExportScope::Sprite(parse_sprite(&s)?),
                None => ExportScope::Project,
            };
            let options =
                ExportOptions::parse(opt.iter().map(String::as_str)).map_err(|e| e.to_string())?;
            let files =
                run_export_with(&p, &format, &scope, &options).map_err(|e| e.to_string())?;
            write_outputs(&out, &files).map_err(|e| e.to_string())?;
            for f in &files {
                let (path, bytes) = (out.join(&f.name), f.bytes.len());
                println!("{}", tr!("{} ({bytes} octets)", path.display()));
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Layers {
            project,
            output,
            sprite,
            set,
        } => {
            let mut p = load_project(&project).map_err(|e| e.to_string())?;
            let (_, mode) = find_mode(&p.machine, &p.mode)
                .ok_or_else(|| tr!("mode {}/{} inconnu", p.machine, p.mode))?;
            let rule = mode.composition.ok_or_else(|| {
                tr!(
                    "le mode {}/{} n'a pas de sprites composés (convertir vers c64/hw-composite, msx1/hw-composite, ti99/hw-composite, msx2/hw-composite, spectrum-next/hw-composite-4bit, cpc-plus/hw-composite-x2, rp6502/hw-composite-8bpp, amiga-ocs/hw-composite ou amiga-aga/hw-composite-16/32/64)",
                    p.machine,
                    p.mode
                )
            })?;
            let r = parse_sprite(&sprite)?;
            let target = p.sprite_mut(r).map_err(|e| e.to_string())?;
            if let Some(spec) = set {
                let stack = layers_spec(rule, &spec, target)?;
                stack.check().map_err(|e| e.to_string())?;
                let mut problems = sprite_hardware::compose::sprite_stack_diagnostics(
                    rule,
                    &stack,
                    target.size,
                    sprite_hardware::validate::Location::default(),
                );
                problems.extend(sprite_hardware::compose::tile_diagnostics(
                    rule,
                    &stack,
                    target.size,
                    sprite_hardware::validate::Location::default(),
                ));
                if let Some(d) = problems
                    .iter()
                    .find(|d| d.severity == sprite_hardware::validate::Severity::Error)
                {
                    return Err(d.message.clone());
                }
                // Avertissements (plans jamais affichés…) : signalés, sans
                // bloquer.
                for d in &problems {
                    eprintln!("{}", tr!("avertissement : {}", d.message));
                }
                let erased = sprite_hardware::compose::set_layers(rule, target, stack);
                // Grille × couches (ADR-073, ADR-074) : budgets dépassés
                // (total, et par ligne sur le TMS9918A) signalés, sans
                // bloquer (réparation assistée dans l'éditeur ou par
                // `convert --repair`).
                if let Some(stack) = &target.layers {
                    for d in sprite_hardware::compose::grid_diagnostics(
                        rule,
                        stack,
                        target,
                        sprite_hardware::validate::Location::default(),
                    ) {
                        eprintln!("{}", tr!("avertissement : {}", d.message));
                    }
                }
                let out =
                    output.ok_or_else(|| t("--set demande un projet de sortie").to_owned())?;
                save_project(&out, &p).map_err(|e| e.to_string())?;
                println!(
                    "{}",
                    tr!(
                        "{} : couches modifiées, {erased} pixel(s) effacé(s)",
                        out.display()
                    )
                );
                return Ok(ExitCode::SUCCESS);
            }
            let stack = sprite_hardware::compose::effective_stack(rule, target);
            println!(
                "{}",
                tr!(
                    "« {} » : {} couche(s) ({}), de l'avant vers l'arrière",
                    target.name,
                    stack.len(),
                    sprite_hardware::compose::stack_spec(&stack)
                )
            );
            if let Some(tile) = rule.grid_tile(target.size).filter(|&t| t != target.size) {
                print_grid(rule, &stack, target, tile);
                return Ok(ExitCode::SUCCESS);
            }
            for (i, l) in stack.layers.iter().enumerate() {
                let label = sprite_hardware::compose::layer_label(l.kind, &l.name);
                let line = if rule.sprites_per_layer() == 2 {
                    // Amiga : une colonne = la paire attachée n+i (sprites
                    // 2(n+i) et 2(n+i)+1).
                    tr!("paire n+{i} : {} (sprites pair et impair attachés)", label)
                } else {
                    tr!("sprite n+{i} : {}", label)
                };
                println!("  {line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Convert {
            project,
            machine,
            mode,
            repair,
            output,
        } => {
            let p = load_project(&project).map_err(|e| e.to_string())?;
            let c = convert_project(
                &p,
                &machine,
                &mode,
                ConversionOptions {
                    repair_blocks: repair,
                },
            )
            .map_err(|e| e.to_string())?;
            for l in &c.losses {
                println!("{}", tr!("perte : {l}"));
            }
            for d in &c.report.diagnostics {
                println!("{d} {}", d.location.describe(Some(&c.project)));
            }
            save_project(&output, &c.project).map_err(|e| e.to_string())?;
            println!("{}", tr!("projet converti : {}", output.display()));
            Ok(ExitCode::SUCCESS)
        }
        Command::ImportPng {
            png,
            machine,
            mode,
            cell,
            rebuild_palette,
            output,
        } => {
            let (_, m) = find_mode(&machine, &mode).ok_or_else(|| {
                tr!("mode inconnu {machine}/{mode} (voir « sprite-cli profiles »)")
            })?;
            let bytes =
                std::fs::read(&png).map_err(|e| tr!("lecture de {} : {e}", png.display()))?;
            let opts = ImportOptions {
                cell: cell.as_deref().map(parse_size).transpose()?,
                palette: if rebuild_palette {
                    PaletteStrategy::Rebuild
                } else {
                    PaletteStrategy::MapToCurrent
                },
                ..ImportOptions::default()
            };
            let r = import_png(&bytes, m, &default_palette(m), None, &opts)
                .map_err(|e| e.to_string())?;
            let first = r
                .frames
                .first()
                .ok_or_else(|| t("aucune frame importée").to_owned())?;
            let name = png
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("import")
                .to_owned();
            let mut p = Project::new(
                name.clone(),
                machine,
                mode,
                r.palette.clone(),
                first.size(),
                0,
            )
            .map_err(|e| e.to_string())?;
            let sprite = &mut p.sheets[0].sprites[0];
            sprite.name = name;
            sprite.animations[0].frames = r.frames;
            for n in &r.notes {
                println!("{}", tr!("note : {n}"));
            }
            let errors = validate_project(&p).error_count();
            println!("{}", tr!("{errors} erreur(s) de conformité après import"));
            save_project(&output, &p).map_err(|e| e.to_string())?;
            println!("{}", tr!("projet créé : {}", output.display()));
            Ok(ExitCode::SUCCESS)
        }
        Command::Matrix { format, output } => {
            let text = match format {
                MatrixFormat::Markdown => matrix::markdown(),
                MatrixFormat::Latex => matrix::latex(),
            };
            match output {
                Some(path) => std::fs::write(&path, text)
                    .map_err(|e| tr!("écriture de {} : {e}", path.display()))?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().collect();
    match startup_lang(&args) {
        Ok(lang) => sprite_i18n::set_lang(lang),
        Err(e) => {
            eprintln!("{}", tr!("erreur : {e}"));
            return ExitCode::from(2);
        }
    }
    let matches = command().get_matches_from(args);
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };
    // `--lang` a déjà été appliquée par la pré-analyse ; clap l'a validée à
    // nouveau avec le même analyseur.
    debug_assert!(cli.lang.is_none_or(|l| l == sprite_i18n::lang()));
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{}", tr!("erreur : {e}"));
            ExitCode::from(2)
        }
    }
}
