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
//! sprite-cli matrix --format markdown --output docs/hardware/support-matrix.md
//! ```
//!
//! Codes de sortie : 0 succès, 1 projet non conforme (validate), 2 erreur.

use clap::{Parser, Subcommand, ValueEnum};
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
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "sprite-cli",
    version,
    about = "Éditeur de sprites rétro — outils en ligne de commande"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum MatrixFormat {
    Markdown,
    Latex,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les machines et modes (statut de prise en charge).
    Profiles {
        /// Inclut les familles prévues non éditables.
        #[arg(long)]
        all: bool,
    },
    /// Liste les exporteurs (tous, ou ceux compatibles avec un projet).
    Exporters {
        /// Projet facultatif.
        project: Option<PathBuf>,
        /// Affiche aussi les options de chaque exporteur.
        #[arg(long)]
        options: bool,
    },
    /// Crée un projet vide.
    New {
        /// Identifiant de machine.
        #[arg(long)]
        machine: String,
        /// Identifiant de mode.
        #[arg(long)]
        mode: String,
        /// Taille du premier sprite (LxH), sinon taille par défaut du mode.
        #[arg(long)]
        size: Option<String>,
        /// Nom du projet.
        #[arg(long, default_value = "Nouveau projet")]
        name: String,
        /// Fichier de sortie.
        output: PathBuf,
    },
    /// Affiche le contenu d'un projet.
    Info {
        /// Projet.
        project: PathBuf,
    },
    /// Valide un projet contre sa machine cible.
    Validate {
        /// Projet.
        project: PathBuf,
    },
    /// Exporte un projet.
    Export {
        /// Projet.
        project: PathBuf,
        /// Identifiant d'exporteur (voir `exporters`).
        #[arg(long)]
        format: String,
        /// Répertoire de sortie.
        #[arg(long)]
        out: PathBuf,
        /// Sprite unique « planche:index » (à partir de 0).
        #[arg(long)]
        sprite: Option<String>,
        /// Option de l'exporteur « clé=valeur » (répétable ; voir
        /// `exporters --options`).
        #[arg(long = "opt")]
        opt: Vec<String>,
    },
    /// Convertit un projet vers une autre machine/mode.
    Convert {
        /// Projet source.
        project: PathBuf,
        /// Machine cible.
        #[arg(long)]
        machine: String,
        /// Mode cible.
        #[arg(long)]
        mode: String,
        /// Répare automatiquement les contraintes de bloc.
        #[arg(long)]
        repair: bool,
        /// Projet de sortie.
        output: PathBuf,
    },
    /// Crée un projet à partir d'un PNG.
    ImportPng {
        /// Image PNG.
        png: PathBuf,
        /// Machine cible.
        #[arg(long)]
        machine: String,
        /// Mode cible.
        #[arg(long)]
        mode: String,
        /// Découpe en cellules LxH (une frame par cellule).
        #[arg(long)]
        cell: Option<String>,
        /// Reconstruit la palette depuis l'image (palettes libres).
        #[arg(long)]
        rebuild_palette: bool,
        /// Projet de sortie.
        output: PathBuf,
    },
    /// Génère la matrice de support.
    Matrix {
        /// Format.
        #[arg(long, value_enum, default_value = "markdown")]
        format: MatrixFormat,
        /// Fichier de sortie (sinon sortie standard).
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

fn parse_size(s: &str) -> Result<Size, String> {
    let (w, h) = s
        .split_once(['x', 'X', '×'])
        .ok_or_else(|| format!("taille « {s} » : format attendu LxH"))?;
    let w: u32 = w
        .trim()
        .parse()
        .map_err(|_| format!("largeur invalide : {w}"))?;
    let h: u32 = h
        .trim()
        .parse()
        .map_err(|_| format!("hauteur invalide : {h}"))?;
    let size = Size::new(w, h);
    if !size.is_valid() {
        return Err(format!("taille {w}×{h} invalide"));
    }
    Ok(size)
}

fn parse_sprite(s: &str) -> Result<SpriteRef, String> {
    let (a, b) = s
        .split_once(':')
        .ok_or("sprite : format attendu planche:index")?;
    Ok(SpriteRef::new(
        a.parse().map_err(|_| "planche invalide")?,
        b.parse().map_err(|_| "index invalide")?,
    ))
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Command::Profiles { all } => {
            for m in machines() {
                if m.modes.is_empty() && !all {
                    continue;
                }
                println!("{} [{}] — {}", m.name, m.id, m.support().label());
                for mode in m.modes {
                    println!(
                        "    {:<16} {:<55} {}",
                        mode.id,
                        mode.name,
                        mode.support.label()
                    );
                }
                if all {
                    for p in m.planned {
                        println!("    (prévu)          {}", p.name);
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
                println!("{:<14} {:<60} {}", e.id(), e.name(), status.label());
                if options {
                    for o in e.options() {
                        println!(
                            "    --opt {}=…  {} (défaut : {})",
                            o.name, o.description, o.default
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
            let (_, m) = find_mode(&machine, &mode)
                .ok_or_else(|| format!("mode inconnu {machine}/{mode}"))?;
            if !m.support.is_editable() {
                return Err(format!(
                    "mode {} au statut « {} »",
                    m.name,
                    m.support.label()
                ));
            }
            let size = size
                .as_deref()
                .map(parse_size)
                .transpose()?
                .unwrap_or(m.default_size);
            if !m.size_rule.accepts(size) {
                return Err(format!(
                    "taille {}×{} non permise par le mode ({})",
                    size.width,
                    size.height,
                    m.size_rule.describe()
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
            println!("projet créé : {}", output.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Info { project } => {
            let p = load_project(&project).map_err(|e| e.to_string())?;
            println!("projet  : {}", p.name);
            println!("cible   : {}/{}", p.machine, p.mode);
            println!("palettes: {}", p.palettes.len());
            for (r, s) in p.sprites() {
                println!(
                    "  [{}:{}] {} {}×{} palette {} — {} animation(s), {} frame(s)",
                    r.sheet,
                    r.sprite,
                    s.name,
                    s.size.width,
                    s.size.height,
                    s.palette,
                    s.animations.len(),
                    s.frame_count()
                );
                for a in &s.animations {
                    println!(
                        "      « {} » : {} frame(s), {} fps, {}",
                        a.name,
                        a.len(),
                        a.fps,
                        match (a.loop_mode, a.direction) {
                            (LoopMode::Loop, PlayDirection::Forward) => "boucle",
                            (LoopMode::Loop, PlayDirection::Reverse) => "boucle, sens inverse",
                            (LoopMode::PingPong, _) => "ping-pong",
                            (LoopMode::Once, PlayDirection::Forward) => "une fois",
                            (LoopMode::Once, PlayDirection::Reverse) => "une fois, sens inverse",
                        }
                    );
                }
            }
            for (i, sc) in p.scenes.iter().enumerate() {
                println!(
                    "  scène {} « {} » {}×{} : {} placement(s)",
                    i + 1,
                    sc.name,
                    sc.size.width,
                    sc.size.height,
                    sc.placements.len()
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
            println!(
                "{} erreur(s), {} avertissement(s)",
                r.error_count(),
                r.count(Severity::Warning)
            );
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
                println!("{} ({} octets)", out.join(&f.name).display(), f.bytes.len());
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
                println!("perte : {l}");
            }
            for d in &c.report.diagnostics {
                println!("{d} {}", d.location.describe(Some(&c.project)));
            }
            save_project(&output, &c.project).map_err(|e| e.to_string())?;
            println!("projet converti : {}", output.display());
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
            let (_, m) = find_mode(&machine, &mode)
                .ok_or_else(|| format!("mode inconnu {machine}/{mode}"))?;
            let bytes = std::fs::read(&png).map_err(|e| e.to_string())?;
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
            let first = r.frames.first().ok_or("aucune frame importée")?;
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
                println!("note : {n}");
            }
            let report = validate_project(&p);
            println!(
                "{} erreur(s) de conformité après import",
                report.error_count()
            );
            save_project(&output, &p).map_err(|e| e.to_string())?;
            println!("projet créé : {}", output.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Matrix { format, output } => {
            let text = match format {
                MatrixFormat::Markdown => matrix::markdown(),
                MatrixFormat::Latex => matrix::latex(),
            };
            match output {
                Some(path) => std::fs::write(&path, text).map_err(|e| e.to_string())?,
                None => print!("{text}"),
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::from(2)
        }
    }
}
