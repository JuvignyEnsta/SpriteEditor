//! Exporteurs : registre, validation préalable et manifeste.
//!
//! Tout export passe par [`run_export`], qui :
//! 1. vérifie que l'exporteur prend en charge la machine/le mode ;
//! 2. valide le projet ; un exporteur **natif** refuse tout projet comportant
//!    une erreur de conformité ([`FormatError::NotCompliant`]) ;
//! 3. produit les fichiers et ajoute un **manifeste** texte décrivant la
//!    machine, le mode, l'encodage, les prérequis et le statut de
//!    vérification.
//!
//! Les exports sont déterministes (aucune date ni valeur aléatoire).

use crate::atlas::{self, AtlasOptions};
use crate::error::FormatError;
use crate::native::{ScopedFrame, c64, cpc, hex, msx1, pc, sanitize, scoped_frames, spectrum};
use crate::png_io::encode_png;
use sprite_core::{Project, SpriteRef, Transparency};
use sprite_hardware::catalog::find_mode;
use sprite_hardware::model::{ModeProfile, PhysicalPalette};
use sprite_hardware::validate::validate_project;
use sprite_hardware::{ColorContext, MachineProfile};
use std::fmt::Write as _;
use std::path::Path;

/// Statut de vérification d'un export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExportStatus {
    /// Échange générique (PNG…), pas un format natif.
    Generic,
    /// Implémenté mais non vérifié par des vecteurs de référence.
    Experimental,
    /// Vérifié par vecteurs de référence (et décodeur inverse quand
    /// l'encodage n'est pas une copie directe).
    TestedByVectors,
    /// Vérifié dans un émulateur identifié.
    EmulatorVerified,
    /// Vérifié sur matériel réel.
    HardwareVerified,
}

impl ExportStatus {
    /// Libellé français.
    pub fn label(self) -> &'static str {
        match self {
            ExportStatus::Generic => "générique",
            ExportStatus::Experimental => "expérimental",
            ExportStatus::TestedByVectors => "validé par tests (vecteurs)",
            ExportStatus::EmulatorVerified => "validé par émulateur",
            ExportStatus::HardwareVerified => "validé sur matériel",
        }
    }
}

/// Fichier produit par un export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputFile {
    /// Nom de fichier (sans répertoire).
    pub name: String,
    /// Contenu.
    pub bytes: Vec<u8>,
}

/// Portée d'un export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportScope {
    /// Tous les sprites du projet.
    Project,
    /// Un seul sprite.
    Sprite(SpriteRef),
}

impl ExportScope {
    fn sprites(&self, project: &Project) -> Vec<SpriteRef> {
        match self {
            ExportScope::Project => project.sprites().map(|(r, _)| r).collect(),
            ExportScope::Sprite(r) => vec![*r],
        }
    }

    fn base_name(&self, project: &Project) -> String {
        match self {
            ExportScope::Project => sanitize(&project.name),
            ExportScope::Sprite(r) => project
                .sprite(*r)
                .map_or_else(|_| "sprite".into(), |s| sanitize(&s.name)),
        }
    }
}

/// Contexte transmis aux exporteurs.
pub struct ExportContext<'a> {
    /// Projet validé.
    pub project: &'a Project,
    /// Machine.
    pub machine: &'static MachineProfile,
    /// Mode.
    pub mode: &'static ModeProfile,
    /// Sprites exportés.
    pub sprites: Vec<SpriteRef>,
    /// Nom de base des fichiers.
    pub base: String,
}

/// Contenu produit par un exporteur avant ajout du manifeste.
pub struct ExportOutput {
    /// Fichiers.
    pub files: Vec<OutputFile>,
    /// Lignes spécifiques du manifeste (disposition, registres…).
    pub manifest: Vec<String>,
}

/// Interface d'un exporteur.
pub trait Exporter: Sync {
    /// Identifiant stable (CLI).
    fn id(&self) -> &'static str;
    /// Nom français.
    fn name(&self) -> &'static str;
    /// Statut de vérification.
    fn status(&self) -> ExportStatus;
    /// Description du format (encodage, ordre des bits, prérequis).
    fn description(&self) -> &'static str;
    /// Vrai si le mode est pris en charge.
    fn supports(&self, machine: &str, mode: &str) -> bool;
    /// Vrai pour un export natif (refusé si le projet n'est pas conforme).
    fn is_native(&self) -> bool {
        self.status() != ExportStatus::Generic
    }
    /// Produit les fichiers.
    ///
    /// # Erreurs
    /// Données non encodables.
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError>;
}

/// Tous les exporteurs disponibles.
pub fn exporters() -> &'static [&'static dyn Exporter] {
    &[
        &PngAtlas,
        &PcRaw,
        &SpectrumLinear,
        &SpectrumScr,
        &C64Raw,
        &CpcLinear,
        &Msx1Patterns,
    ]
}

/// Recherche un exporteur.
pub fn find_exporter(id: &str) -> Option<&'static dyn Exporter> {
    exporters().iter().copied().find(|e| e.id() == id)
}

/// Exporteurs compatibles avec un projet.
pub fn exporters_for(project: &Project) -> Vec<&'static dyn Exporter> {
    exporters()
        .iter()
        .copied()
        .filter(|e| e.supports(&project.machine, &project.mode))
        .collect()
}

/// Exécute un export complet (validation + fichiers + manifeste).
///
/// # Erreurs
/// Exporteur inconnu/incompatible, projet non conforme (export natif),
/// données non encodables.
pub fn run_export(
    project: &Project,
    exporter_id: &str,
    scope: &ExportScope,
) -> Result<Vec<OutputFile>, FormatError> {
    let exporter = find_exporter(exporter_id)
        .ok_or_else(|| FormatError::Unsupported(format!("exporteur « {exporter_id} » inconnu")))?;
    let (machine, mode) = find_mode(&project.machine, &project.mode).ok_or_else(|| {
        FormatError::Unsupported(format!("mode {}/{} inconnu", project.machine, project.mode))
    })?;
    if !exporter.supports(machine.id, mode.id) {
        return Err(FormatError::Unsupported(format!(
            "« {} » ne prend pas en charge {} / {}",
            exporter.name(),
            machine.name,
            mode.name
        )));
    }
    let report = validate_project(project);
    if exporter.is_native() && report.has_errors() {
        let first = report
            .diagnostics
            .iter()
            .find(|d| d.severity == sprite_hardware::Severity::Error)
            .map(|d| format!("{} ({})", d.message, d.location.describe(Some(project))))
            .unwrap_or_default();
        return Err(FormatError::NotCompliant {
            count: report.error_count(),
            first,
        });
    }
    let sprites = scope.sprites(project);
    for s in &sprites {
        project.sprite(*s)?;
    }
    let ctx = ExportContext {
        project,
        machine,
        mode,
        sprites,
        base: scope.base_name(project),
    };
    let out = exporter.export(&ctx)?;
    let mut files = out.files;
    let mut m = String::new();
    let _ = writeln!(
        m,
        "# Manifeste d'export — éditeur de sprites rétro {}",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(m, "projet      : {}", project.name);
    let _ = writeln!(m, "machine     : {} ({})", machine.name, machine.id);
    let _ = writeln!(m, "modèles     : {}", machine.models.join(", "));
    let _ = writeln!(m, "mode        : {} ({})", mode.name, mode.id);
    let _ = writeln!(m, "type        : sprite {}", mode.kind.label());
    let _ = writeln!(m, "exporteur   : {} ({})", exporter.name(), exporter.id());
    let _ = writeln!(m, "statut      : {}", exporter.status().label());
    if !exporter.is_native() && report.has_errors() {
        let _ = writeln!(
            m,
            "ATTENTION   : {} erreur(s) de conformité ; cet export générique ne garantit pas la compatibilité.",
            report.error_count()
        );
    }
    let _ = writeln!(m, "\n## Format\n{}", exporter.description());
    if !out.manifest.is_empty() {
        let _ = writeln!(m, "\n## Contenu");
        for line in &out.manifest {
            let _ = writeln!(m, "{line}");
        }
    }
    let _ = writeln!(
        m,
        "\n## Licence\nLes données exportées appartiennent à l'auteur du projet. Aucun code tiers n'est inclus."
    );
    files.push(OutputFile {
        name: format!("{}.manifest.txt", ctx.base),
        bytes: m.into_bytes(),
    });
    Ok(files)
}

/// Écrit les fichiers d'un export dans `dir` (créé au besoin).
///
/// # Erreurs
/// Erreur d'écriture.
pub fn write_outputs(dir: &Path, files: &[OutputFile]) -> Result<(), FormatError> {
    std::fs::create_dir_all(dir)?;
    for f in files {
        std::fs::write(dir.join(&f.name), &f.bytes)?;
    }
    Ok(())
}

fn palette_lines(ctx: &ExportContext<'_>, sref: SpriteRef) -> Vec<String> {
    let Ok(sprite) = ctx.project.sprite(sref) else {
        return Vec::new();
    };
    let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
    let phys: PhysicalPalette = ctx.mode.color.physical();
    cc.codes
        .iter()
        .enumerate()
        .map(|(i, c)| format!("    index {i:>3} → {}", phys.describe(*c)))
        .collect()
}

fn frame_index_lines(
    frames: &[ScopedFrame<'_>],
    bytes_per_frame: impl Fn(&ScopedFrame<'_>) -> usize,
) -> Vec<String> {
    let mut offset = 0;
    frames
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let n = bytes_per_frame(f);
            let line = format!(
                "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets",
                f.label()
            );
            offset += n;
            line
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Générique : atlas PNG + TXT + JSON
// ---------------------------------------------------------------------------

/// Atlas PNG + métadonnées.
pub struct PngAtlas;

impl Exporter for PngAtlas {
    fn id(&self) -> &'static str {
        "png-atlas"
    }
    fn name(&self) -> &'static str {
        "Planche PNG + métadonnées TXT/JSON"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::Generic
    }
    fn description(&self) -> &'static str {
        "PNG RGBA 8 bits (alpha 0 = transparent), une ligne par animation, frames de gauche à droite, \
         espacement 1 pixel, coordonnées en pixels logiques depuis le coin supérieur gauche. \
         Le TXT liste pour chaque frame sprite, animation, numéro, x_min, y_min, largeur, hauteur, \
         origine, FPS, boucle, sens, durée et événements ; le JSON reprend les mêmes données."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        find_mode(machine, mode).is_some_and(|(_, m)| m.support.is_editable())
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut sub = ctx.project.clone();
        // Restreint aux sprites de la portée en conservant l'ordre.
        for (si, sheet) in sub.sheets.iter_mut().enumerate() {
            let mut i = 0;
            sheet.sprites.retain(|_| {
                let keep = ctx.sprites.contains(&SpriteRef::new(si, i));
                i += 1;
                keep
            });
        }
        let l = atlas::layout(&sub, &AtlasOptions::default());
        let img = atlas::render_atlas(&sub, ctx.mode, &l)?;
        let png_name = format!("{}.png", ctx.base);
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: png_name.clone(),
                    bytes: encode_png(&img)?,
                },
                OutputFile {
                    name: format!("{}.txt", ctx.base),
                    bytes: atlas::to_txt(&sub, &l, &png_name).into_bytes(),
                },
                OutputFile {
                    name: format!("{}.json", ctx.base),
                    bytes: atlas::to_json(&sub, &l, &png_name)?.into_bytes(),
                },
            ],
            manifest: vec![format!(
                "{} frame(s), image {}×{}",
                l.entries.len(),
                l.size.0,
                l.size.1
            )],
        })
    }
}

// ---------------------------------------------------------------------------
// PC moderne
// ---------------------------------------------------------------------------

/// Données brutes PC.
pub struct PcRaw;

impl Exporter for PcRaw {
    fn id(&self) -> &'static str {
        "pc-raw"
    }
    fn name(&self) -> &'static str {
        "PC : pixels bruts (+ masque, palette JASC-PAL)"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Pixels ligne par ligne, frames concaténées. rgba32 : R,G,B,A ; rgb24 : R,G,B ; \
         rgb565 : mot 16 bits petit-boutiste RRRRRGGGGGGBBBBB ; indexed8 : 1 octet d'index. \
         Masque .mask : 1 octet/pixel (00 transparent, FF opaque). Palette .pal : JASC-PAL."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "pc-modern" && pc::PcLayout::from_profile(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let layout = pc::PcLayout::from_profile(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut px = Vec::new();
        let mut mask = Vec::new();
        for f in &frames {
            px.extend(pc::encode_pixels(layout, f.frame));
            mask.extend(pc::encode_mask(f.frame, ctx.mode.transparency));
        }
        let bpp = match layout {
            pc::PcLayout::Rgba32 => 4,
            pc::PcLayout::Rgb24 => 3,
            pc::PcLayout::Rgb565 => 2,
            pc::PcLayout::Indexed8 => 1,
        };
        let mut manifest = frame_index_lines(&frames, |f| f.frame.size().area() * bpp);
        let mut files = vec![OutputFile {
            name: format!("{}.{}", ctx.base, layout.extension()),
            bytes: px,
        }];
        if ctx.mode.transparency == Transparency::Mask {
            files.push(OutputFile {
                name: format!("{}.mask", ctx.base),
                bytes: mask,
            });
        }
        if layout == pc::PcLayout::Indexed8 {
            let entries = ctx
                .sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok())
                .and_then(|s| ctx.project.palettes.get(s.palette))
                .map(|p| p.entries.clone())
                .unwrap_or_default();
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: pc::jasc_pal(&entries).into_bytes(),
            });
            manifest.push("Palette : celle du premier sprite exporté.".into());
        }
        Ok(ExportOutput { files, manifest })
    }
}

// ---------------------------------------------------------------------------
// ZX Spectrum
// ---------------------------------------------------------------------------

/// Sprite linéaire Spectrum.
pub struct SpectrumLinear;

fn sprite_is_masked(ctx: &ExportContext<'_>, sref: SpriteRef) -> bool {
    ctx.project
        .sprite(sref)
        .map(|s| {
            s.animations
                .iter()
                .flat_map(|a| &a.frames)
                .any(|f| f.mask.is_some())
        })
        .unwrap_or(false)
}

impl Exporter for SpectrumLinear {
    fn id(&self) -> &'static str {
        "zx-linear"
    }
    fn name(&self) -> &'static str {
        "ZX Spectrum : sprite linéaire masque/graphique + attributs"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Par frame : lignes de haut en bas ; pour chaque colonne d'octets, [masque] puis graphique \
         (bit 7 = pixel gauche ; graphique 1 = encre ; masque 1 = transparent, affichage \
         écran = (écran AND masque) OR graphique). Puis un octet d'attribut FBPPPIII par bloc 8×8 \
         (FLASH = 0 ; papier = couleur la plus fréquente du bloc). Prérequis : sprite affiché à une \
         abscisse multiple de 8 pour que les attributs correspondent aux blocs ; routine d'affichage \
         non fournie."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "zx-spectrum" && mode == "sw-attr8x8"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let masked = sprite_is_masked(ctx, sref);
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(spectrum::encode_frame(&cc, f.frame, masked)?);
            }
            let name = format!("{}_{}.zxs", ctx.base, sanitize(&sprite.name));
            manifest.push(format!(
                "{name} : sprite « {} » {}×{}, {}, {} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                if masked {
                    "masqué (masque, graphique)"
                } else {
                    "sans masque"
                },
                spectrum::encoded_len(sprite.size, masked)
            ));
            manifest.extend(frame_index_lines(&frames, |_| {
                spectrum::encoded_len(sprite.size, masked)
            }));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(format!("  premiers octets : {}", hex(first)));
            }
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput { files, manifest })
    }
}

/// Écran `.SCR` Spectrum (une frame par fichier).
pub struct SpectrumScr;

impl Exporter for SpectrumScr {
    fn id(&self) -> &'static str {
        "zx-scr"
    }
    fn name(&self) -> &'static str {
        "ZX Spectrum : écran .SCR (6912 octets) par frame"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Image mémoire de l'écran à charger en 16384 (LOAD \"\" SCREEN$ ou chargement binaire) : \
         6144 octets de bitmap entrelacé puis 768 octets d'attributs. Frame placée en haut à gauche, \
         blocs non couverts : attribut 0x38, pixels transparents : papier."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "zx-spectrum" && mode == "sw-attr8x8"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        for f in scoped_frames(ctx.project, &ctx.sprites) {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            let name = format!(
                "{}_{}_{}_{}.scr",
                ctx.base,
                sanitize(&f.sprite.name),
                f.anim,
                f.frame_index
            );
            files.push(OutputFile {
                name,
                bytes: spectrum::encode_scr(&cc, f.frame)?,
            });
        }
        let manifest = files
            .iter()
            .map(|f| format!("{} : 6912 octets", f.name))
            .collect();
        Ok(ExportOutput { files, manifest })
    }
}

// ---------------------------------------------------------------------------
// Commodore 64
// ---------------------------------------------------------------------------

/// Blocs de sprites VIC-II.
pub struct C64Raw;

impl Exporter for C64Raw {
    fn id(&self) -> &'static str {
        "c64-raw"
    }
    fn name(&self) -> &'static str {
        "C64 : blocs de sprites VIC-II (64 octets)"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Un bloc de 64 octets par frame (21 lignes × 3 octets + 1 octet 00), à placer à une adresse \
         multiple de 64 de la banque VIC ; pointeur de sprite = adresse/64. Haute résolution : 1 bit \
         par pixel (bit 7 = gauche). Multicolore : paires de bits (00 transparent, 01 $D025, \
         10 $D027+n, 11 $D026) et bit du sprite à 1 dans $D01C. Couleurs listées ci-dessous."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "c64" && (mode == "hw-hires" || mode == "hw-multicolor")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let multicolor = ctx.mode.id == "hw-multicolor";
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::with_capacity(frames.len() * c64::BLOCK_SIZE);
        for f in &frames {
            bytes.extend(c64::encode_sprite(f.frame, multicolor)?);
        }
        let mut manifest = frame_index_lines(&frames, |_| c64::BLOCK_SIZE);
        for &sref in &ctx.sprites {
            let s = ctx.project.sprite(sref)?;
            manifest.push(format!("couleurs du sprite « {} » :", s.name));
            manifest.extend(palette_lines(ctx, sref));
        }
        if multicolor {
            manifest.push("index 1 → $D025 et index 3 → $D026 sont partagés par tous les sprites multicolores.".into());
        }
        manifest
            .push("index 0 = transparent ; la couleur propre est à écrire dans $D027+n.".into());
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.spr", ctx.base),
                bytes,
            }],
            manifest,
        })
    }
}

// ---------------------------------------------------------------------------
// Amstrad CPC
// ---------------------------------------------------------------------------

/// Sprite linéaire CPC.
pub struct CpcLinear;

impl Exporter for CpcLinear {
    fn id(&self) -> &'static str {
        "cpc-linear"
    }
    fn name(&self) -> &'static str {
        "Amstrad CPC : octets écran linéaires (+ masque) et palette"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Par frame : lignes consécutives, octets codés comme la mémoire écran du mode (mode 0 : \
         pixel gauche b0→7 b1→3 b2→5 b3→1, pixel droit b0→6 b1→2 b2→4 b3→0 ; mode 1 : pixel k \
         b0→7−k b1→3−k ; mode 2 : bit 7 = gauche). Sprite masqué : chaque octet précédé de son masque \
         (1 = transparent, écran = (écran AND masque) OR données). La routine doit gérer le saut de \
         ligne écran (+&800). Palette : fichier BASIC (MODE, INK) et liste firmware/Gate Array."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "cpc" && cpc::CpcMode::from_profile(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode = cpc::CpcMode::from_profile(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let masked = sprite_is_masked(ctx, sref);
            let frames = scoped_frames(ctx.project, &[sref]);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(cpc::encode_frame(
                    mode,
                    f.frame,
                    masked,
                    ctx.mode.transparency,
                )?);
            }
            let per_frame = (sprite.size.width / mode.pixels_per_byte()) as usize
                * sprite.size.height as usize
                * if masked { 2 } else { 1 };
            let name = format!("{}_{}.cpcs", ctx.base, sanitize(&sprite.name));
            manifest.push(format!(
                "{name} : {}×{} pixels, {} octets/ligne, {}",
                sprite.size.width,
                sprite.size.height,
                sprite.size.width / mode.pixels_per_byte() * if masked { 2 } else { 1 },
                if masked {
                    "masqué (masque, données)"
                } else {
                    "sans masque"
                }
            ));
            manifest.extend(frame_index_lines(&frames, |_| per_frame));
            files.push(OutputFile { name, bytes });
        }
        // Palette du premier sprite.
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let mode_num = match mode {
                cpc::CpcMode::Mode0 => 0,
                cpc::CpcMode::Mode1 => 1,
                cpc::CpcMode::Mode2 => 2,
            };
            let mut bas = format!("10 MODE {mode_num}\r\n");
            let mut line = 20;
            let mut list = String::from("encre firmware gate-array\r\n");
            for (ink, code) in cc.codes.iter().enumerate() {
                bas.push_str(&format!("{line} INK {ink},{}\r\n", code.0));
                line += 10;
                let ga = sprite_hardware::profiles::cpc::GATE_ARRAY_CODES
                    .get(code.0 as usize)
                    .map_or_else(|| "?".into(), |g| format!("&{g:02X}"));
                list.push_str(&format!("{ink:>5} {:>8} {ga:>10}\r\n", code.0));
            }
            files.push(OutputFile {
                name: format!("{}_palette.bas", ctx.base),
                bytes: bas.into_bytes(),
            });
            files.push(OutputFile {
                name: format!("{}_palette.txt", ctx.base),
                bytes: list.into_bytes(),
            });
            manifest.push(
                "Palette (premier sprite) : _palette.bas (Locomotive BASIC) et _palette.txt."
                    .into(),
            );
        }
        Ok(ExportOutput { files, manifest })
    }
}

// ---------------------------------------------------------------------------
// MSX1
// ---------------------------------------------------------------------------

/// Motifs de sprites TMS9918.
pub struct Msx1Patterns;

impl Exporter for Msx1Patterns {
    fn id(&self) -> &'static str {
        "msx1-patterns"
    }
    fn name(&self) -> &'static str {
        "MSX1 : motifs de sprites TMS9918 (table des générateurs)"
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        "Motifs concaténés : 8 octets (8×8) ou 32 octets (16×16, blocs haut-gauche, bas-gauche, \
         haut-droit, bas-droit) ; bit 7 = pixel gauche, 1 = couleur du sprite. À copier en VRAM dans \
         la table des générateurs de sprites ; un motif 16×16 a un numéro multiple de 4. La couleur \
         (attribut, octet 3 de la table d'attributs) est listée ci-dessous. Limite : 4 sprites par ligne."
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "msx1" && mode == "hw-sprite"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::new();
        let mut manifest = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            let pat = msx1::encode_pattern(f.frame)?;
            let pattern_number = bytes.len() / 8;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            manifest.push(format!(
                "  motif #{i:<3} {:<32} numéro de motif {pattern_number:>3}, couleur {}",
                f.label(),
                cc.codes.get(1).map_or(0, |c| c.0)
            ));
            bytes.extend(pat);
        }
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.pat", ctx.base),
                bytes,
            }],
            manifest,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point};
    use sprite_hardware::model::default_palette;

    fn project(machine: &str, mode: &str) -> Project {
        let (_, m) = find_mode(machine, mode).unwrap();
        let fill = sprite_hardware::model::default_fill(m);
        let mut p = Project::new(
            "Démo",
            machine,
            mode,
            default_palette(m),
            m.default_size,
            fill,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        p
    }

    #[test]
    fn every_editable_mode_has_png_and_a_native_exporter() {
        for machine in sprite_hardware::machines() {
            for mode in machine.modes.iter().filter(|m| m.support.is_editable()) {
                let p = project(machine.id, mode.id);
                let ex = exporters_for(&p);
                assert!(ex.iter().any(|e| e.id() == "png-atlas"));
                if mode.support == sprite_hardware::SupportLevel::NativeExport {
                    assert!(
                        ex.iter().any(|e| e.is_native()),
                        "{}/{}",
                        machine.id,
                        mode.id
                    );
                }
                for e in ex {
                    let files =
                        run_export(&p, e.id(), &ExportScope::Project).unwrap_or_else(|err| {
                            panic!("{}/{} {} : {err}", machine.id, mode.id, e.id())
                        });
                    assert!(files.iter().any(|f| f.name.ends_with(".manifest.txt")));
                    // Déterminisme.
                    assert_eq!(
                        files,
                        run_export(&p, e.id(), &ExportScope::Project).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn native_export_refused_when_not_compliant() {
        let mut p = project("zx-spectrum", "sw-attr8x8");
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        let f = p.frame_mut(fr).unwrap();
        f.paint(Point::new(0, 0), Ink::Color(2), Transparency::Mask);
        f.paint(Point::new(1, 0), Ink::Color(4), Transparency::Mask);
        assert!(matches!(
            run_export(&p, "zx-linear", &ExportScope::Project),
            Err(FormatError::NotCompliant { count: 1, .. })
        ));
        // L'export générique reste possible mais signale le problème.
        let files = run_export(&p, "png-atlas", &ExportScope::Project).unwrap();
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        assert!(String::from_utf8_lossy(&manifest.bytes).contains("ATTENTION"));
    }

    #[test]
    fn incompatible_exporter_refused() {
        let p = project("c64", "hw-hires");
        assert!(matches!(
            run_export(&p, "zx-scr", &ExportScope::Project),
            Err(FormatError::Unsupported(_))
        ));
        assert!(run_export(&p, "nope", &ExportScope::Project).is_err());
    }

    #[test]
    fn c64_export_size() {
        let p = project("c64", "hw-multicolor");
        let files = run_export(&p, "c64-raw", &ExportScope::Sprite(SpriteRef::new(0, 0))).unwrap();
        let spr = files.iter().find(|f| f.name.ends_with(".spr")).unwrap();
        assert_eq!(spr.bytes.len(), 128);
        assert_eq!(spr.name, "sprite1.spr");
    }
}
