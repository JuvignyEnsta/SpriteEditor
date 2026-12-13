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
//!
//! Statut « validé par émulateur » (outil `sprite-verify`, comparaison pixel
//! par pixel de l'écran émulé, 2026-11-22) : `zx-linear` et `zx-asm`
//! (Fuse 1.6.0), `c64-raw` (VICE 3.7.1), `cpc-linear` et `cpc-asm` (cpcec
//! 20241224, modes 0/1/2 du CPC et, au jalon 5, du CPC Plus avec les encres
//! de l'ASIC), `cpcplus-asic` et `cpcplus-cpr` (cpcec, ×1/×2/×4),
//! `dai-linear` et `dai-asm` (MAME 0.264, dai, modes graphiques 88/176/352
//! points en 4 et 16 couleurs, jalon 5), `ep-linear` et `ep-asm` (MAME 0.264,
//! ep128, mode PIXEL de Nick, jalon 5),
//! `msx2-bitmap` et `msx2-bitmap-asm` (openMSX 19.1, C-BIOS MSX2, SCREEN 5
//! à 8, jalon 5), `msx1-patterns` et `msx1-rom` (msxec 20241224, MSX de
//! 1983 ; le TI-99/4A,
//! même VDP, n'a pas été émulé ; le Coleco ADAM, oui : ci-dessous), `msx2-sprites` et `msx2-rom` (msxec, MSX2),
//! tous les exports MSX également dans openMSX 19.1 (C-BIOS), y compris la
//! combinaison OU (bit CC) ; `sam-linear` et `sam-asm` (SimCoupe 1.2.15,
//! comparaison octet par octet de l'écran MODE 4 et de la CLUT) ;
//! `amiga-sprite` (FS-UAE 3.0.3, A500 + Kickstart 1.3, sprites simples et
//! attachés ; colonnes attachées juxtaposées : cible `amiga-composite`) ; `atari-planar` et `atari-asm` (Hatari 2.4.1, ST et STE) ;
//! `next-sprites` et `next-nex` (CSpect 4.5.1, sprites simples et sprites
//! relatifs : cible `next-composite`) ; `thomson-linear` et
//! `thomson-asm` (dcmoto 2026.01.14 sous wine, MO5, TO7/70, TO8) ;
//! `amiga-aga-sprite` (FS-UAE 3.0.3, A1200 ; colonnes attachées
//! juxtaposées de 16, 32 ou 64 pixels : cible `aga-composite`) ; `oric-hires` et `oric-asm`
//! (Oricutron, Atmos) ; `vga-linear` et `vga-asm` (DOSBox 0.74-3) ;
//! `cga-linear` et `cga-asm` (DOSBox 0.74-3, `machine=cga`, 160×100 et
//! les six palettes du 320×200) ; `ega-planar` et `ega-asm` (DOSBox
//! 0.74-3, `machine=ega`, modes 0Dh et 10h) ;
//! `falcon-sprite` et `falcon-asm` (Hatari 2.4.1, Falcon) ;
//! `archimedes-sprite` et `archimedes-asm` (MAME 0.264, aa310) ;
//! `tms-graphic2`, `coleco-rom` et `msx1-patterns` pour le Coleco ADAM
//! (MAME 0.264, pilote `adam`, 2026-12-12, ADR-078) ; `lynx-planar` et `lynx-asm`
//! (MAME 0.264, pilotes `lynx48k`, `lynx96k` et `lynx128k`, 2026-12-13, ADR-084) ;
//! `atari-pmg`, `atari-pmg-asm` (joueurs simples), `atari-bitmap` et
//! `atari-bitmap-asm` (MAME 0.264, pilotes `a800xl` et `a600xl`, 2026-12-13,
//! ADR-086 ; la paire multicolore `hw-multicolor` n'est validée que par
//! tests, MAME n'émulant pas le OU des couleurs) ; `dragon-bitmap` et `dragon-asm`
//! (MAME 0.264, pilotes `dragon32` et `dragon64`, cassette chargée par
//! `CLOADM`, 2026-12-13, ADR-088). Relancer
//! `cargo run -p sprite-verify` après toute modification de ces encodeurs.

use crate::atlas::{self, AtlasOptions};
use crate::error::FormatError;
use crate::native::{
    ScopedFrame, amiga, amiga_planar, apple2, apple2gs, archimedes, atari, atari8, c64, cga, cpc,
    cpcplus, dai, dragon, ega, enterprise, hector, hex, lynx, msx1, msx2, msx2_bitmap, msx2plus,
    next, oric, pc, plus4, ql, rp6502, sam, sanitize, scoped_frames, spectrum, tandy, thomson,
    tms_graphic2, vga,
};
use crate::png_io::encode_png;
use sprite_core::{HwColor, Project, SpriteRef, Transparency};
use sprite_hardware::catalog::find_mode;
use sprite_hardware::model::{ModeProfile, PhysicalPalette};
use sprite_hardware::profiles::dragon::Graphics as DragonGraphics;
use sprite_hardware::validate::validate_project;
use sprite_hardware::{ColorContext, MachineProfile};
use sprite_i18n::{t, tr, ts};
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
    /// Libellé dans la langue courante (français source traduit par `t`).
    pub fn label(self) -> &'static str {
        match self {
            ExportStatus::Generic => t("générique"),
            ExportStatus::Experimental => t("expérimental"),
            ExportStatus::TestedByVectors => t("validé par tests (vecteurs)"),
            ExportStatus::EmulatorVerified => t("validé par émulateur"),
            ExportStatus::HardwareVerified => t("validé sur matériel"),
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
    /// Options d'export (`--opt clé=valeur`), déjà vérifiées contre
    /// [`Exporter::options`].
    pub options: &'a ExportOptions,
}

/// Option acceptée par un exporteur : nom, description française, valeur
/// par défaut (texte affiché).
///
/// Les tables d'options sont constantes : `description` et `default` sont
/// les textes **français** marqués par `ts!` ; [`ExportOption::label`] et
/// [`ExportOption::default_label`] les rendent dans la langue courante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOption {
    /// Nom (`clé` de `--opt clé=valeur`), identique dans toutes les langues.
    pub name: &'static str,
    /// Description et valeurs admises (français, à traduire par `t`).
    pub description: &'static str,
    /// Valeur par défaut, telle qu'affichée (français, à traduire par `t`).
    pub default: &'static str,
}

impl ExportOption {
    /// Description dans la langue courante.
    pub fn label(&self) -> &'static str {
        t(self.description)
    }

    /// Valeur par défaut affichée, dans la langue courante (les valeurs
    /// saisies, comme `oui`, `auto` ou un nombre, restent inchangées).
    pub fn default_label(&self) -> &'static str {
        t(self.default)
    }
}

/// Options d'export fournies par l'utilisateur (`clé=valeur`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportOptions(pub std::collections::BTreeMap<String, String>);

impl ExportOptions {
    /// Lit des options `clé=valeur`.
    ///
    /// # Erreurs
    /// Option sans `=` ou clé vide.
    pub fn parse<'s>(items: impl IntoIterator<Item = &'s str>) -> Result<Self, FormatError> {
        let mut map = std::collections::BTreeMap::new();
        for item in items {
            let (k, v) = item.split_once('=').ok_or_else(|| {
                FormatError::Unsupported(tr!("option « {item} » : forme attendue clé=valeur"))
            })?;
            if k.trim().is_empty() {
                return Err(FormatError::Unsupported(tr!("option « {item} » sans clé")));
            }
            map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
        Ok(Self(map))
    }

    /// Valeur texte d'une option.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    /// Valeur entière d'une option (décimal, `&`/`$`/`0x` hexadécimal),
    /// ou `default`.
    ///
    /// # Erreurs
    /// Valeur non numérique ou hors de `range`.
    pub fn number(
        &self,
        name: &str,
        default: u32,
        range: std::ops::RangeInclusive<u32>,
    ) -> Result<u32, FormatError> {
        let Some(text) = self.get(name) else {
            return Ok(default);
        };
        let t = text.trim();
        let parsed = if let Some(h) = t
            .strip_prefix('&')
            .or_else(|| t.strip_prefix('$'))
            .or_else(|| t.strip_prefix("0x"))
        {
            u32::from_str_radix(h, 16)
        } else {
            t.parse()
        };
        let v = parsed.map_err(|_| {
            FormatError::Unsupported(tr!("option {name} : « {text} » n'est pas un nombre"))
        })?;
        if !range.contains(&v) {
            return Err(FormatError::Unsupported(tr!(
                "option {name} : {v} hors de {}–{}",
                range.start(),
                range.end()
            )));
        }
        Ok(v)
    }

    /// Valeur oui/non d'une option, ou `default`. Les valeurs sont admises
    /// dans les quatre langues de l'interface (`oui`/`non`, `yes`/`no`,
    /// `ja`/`nein`, `sí`/`si`/`no`) et sous la forme `1`/`0`, `true`/`false`.
    ///
    /// # Erreurs
    /// Autre valeur.
    pub fn flag(&self, name: &str, default: bool) -> Result<bool, FormatError> {
        match self.get(name).map(str::to_lowercase).as_deref() {
            None => Ok(default),
            Some("oui" | "1" | "true" | "yes" | "ja" | "sí" | "si") => Ok(true),
            Some("non" | "0" | "false" | "no" | "nein") => Ok(false),
            Some(v) => Err(FormatError::Unsupported(tr!(
                "option {name} : « {v} » (oui ou non attendu)"
            ))),
        }
    }
}

/// Contenu produit par un exporteur avant ajout du manifeste.
#[derive(Debug, Clone, Default)]
pub struct ExportOutput {
    /// Fichiers.
    pub files: Vec<OutputFile>,
    /// Lignes spécifiques du manifeste (disposition, registres…).
    pub manifest: Vec<String>,
    /// Index des frames : pour un fichier, décalage de début de chaque frame
    /// (utilisé par les générateurs de code). Fichier absent = une frame.
    pub records: Vec<(String, Vec<usize>)>,
}

/// Décalages de début à partir d'une suite de tailles.
pub fn offsets(sizes: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut acc = 0;
    sizes
        .into_iter()
        .map(|n| {
            let start = acc;
            acc += n;
            start
        })
        .collect()
}

/// Interface d'un exporteur.
pub trait Exporter: Sync {
    /// Identifiant stable (CLI).
    fn id(&self) -> &'static str;
    /// Nom affiché, dans la langue courante (texte français traduit par
    /// `sprite_i18n::t`).
    fn name(&self) -> &'static str;
    /// Statut de vérification général (le meilleur niveau atteint).
    fn status(&self) -> ExportStatus;
    /// Statut de vérification pour une machine et un mode précis : un même
    /// format peut être vérifié en émulateur sur une machine et pas sur une
    /// autre (ex. `msx1-patterns` : MSX1 émulé, TI-99/4A non émulé).
    fn status_for(&self, _machine: &str, _mode: &str) -> ExportStatus {
        self.status()
    }
    /// Description du format (encodage, ordre des bits, prérequis), dans
    /// la langue courante.
    fn description(&self) -> &'static str;
    /// Vrai si le mode est pris en charge.
    fn supports(&self, machine: &str, mode: &str) -> bool;
    /// Vrai pour un export natif (refusé si le projet n'est pas conforme).
    fn is_native(&self) -> bool {
        self.status() != ExportStatus::Generic
    }
    /// Vrai pour un export de **programme BASIC** (ses fichiers ne sont pas
    /// des données brutes : [`crate::codegen::base_exporter`] l'écarte).
    fn is_basic_program(&self) -> bool {
        false
    }
    /// Options acceptées (`--opt clé=valeur`) ; aucune par défaut.
    fn options(&self) -> &'static [ExportOption] {
        &[]
    }
    /// Produit les fichiers.
    ///
    /// # Erreurs
    /// Données non encodables.
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError>;
}

/// Registre statique des exporteurs (ordre d'affichage).
static EXPORTERS: &[&dyn Exporter] = &[
    &PngAtlas,
    &PcRaw,
    &SpectrumLinear,
    &SpectrumScr,
    &SpectrumAsm,
    &ZxBasic,
    &ZxBoriel,
    &C64Raw,
    &C64BasicSprites,
    &C64Basic,
    &CpcLinear,
    &CpcAsm,
    &CpcBasic,
    &CpcBasicExt,
    &SamLinear,
    &SamAsm,
    &SamBasic,
    &SamBasicExt,
    &AtariPlanar,
    &AtariAsm,
    &FalconSprites,
    &FalconAsm,
    &ArcSprites,
    &ArcAsm,
    &Msx2PlusYjk,
    &Msx2PlusRom,
    &Msx2PlusYae,
    &Msx2PlusYaeAsm,
    &AmigaPlanar,
    &AmigaAsm,
    &NextSprites,
    &NextNex,
    &ThomsonLinear,
    &ThomsonAsm,
    &ThomsonBasic,
    &OricHires,
    &OricAsm,
    &OricBasic,
    &OricBasicExt,
    &Plus4Bitmap,
    &Plus4Asm,
    &Plus4Basic,
    &HectorHr,
    &HectorAsm,
    &HectorForth,
    &LynxPlanar,
    &LynxAsm,
    &DragonBitmap,
    &DragonAsm,
    &LynxBasic,
    &AtariPmg,
    &AtariPmgAsm,
    &AtariBitmap,
    &AtariBitmapAsm,
    &AtariBasic,
    &VgaLinear,
    &VgaAsm,
    &CgaLinear,
    &CgaAsm,
    &EgaPlanar,
    &EgaAsm,
    &GwBasic,
    &TandyLinear,
    &TandyAsm,
    &Msx1Patterns,
    &MSX1_ROM,
    &TmsGraphic2,
    &ColecoRom,
    &AdamSmartBasic,
    &Msx1G2Rom,
    &Msx2Sprites,
    &MSX2_ROM,
    &MsxBasicSprites,
    &Msx2Bitmap,
    &Msx2BitmapAsm,
    &MsxBasic,
    &EpLinear,
    &EpAsm,
    &EpBasic,
    &DaiLinear,
    &DaiAsm,
    &DaiBasic,
    &RpXram,
    &RpAsm,
    &RpBasic,
    &QlLinear,
    &QlAsm,
    &QlBasic,
    &QlBasicExt,
    &A2Hgr,
    &A2Lores,
    &A2Dhgr,
    &A2Asm,
    &A2Basic,
    &A2BasicExt,
    &GsShr,
    &GsAsm,
    &CpcPlusAsic,
    &CpcPlusCpr,
    &CpcPlusBasic,
    &AmigaSprites,
    &AmigaAgaSprites,
    &AMIGA_AMOS,
    &AMIGA_AMOS_PRO,
    &AtariStos,
    &crate::codegen::CODE_C,
    &crate::codegen::CODE_RUST,
    &crate::codegen::CODE_PYTHON,
];

/// Tous les exporteurs disponibles.
pub fn exporters() -> &'static [&'static dyn Exporter] {
    EXPORTERS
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
    run_export_with(project, exporter_id, scope, &ExportOptions::default())
}

/// Comme [`run_export`], avec des options d'export (`--opt clé=valeur`).
///
/// # Erreurs
/// Celles de [`run_export`] ; option inconnue de l'exporteur ou valeur
/// invalide.
pub fn run_export_with(
    project: &Project,
    exporter_id: &str,
    scope: &ExportScope,
    options: &ExportOptions,
) -> Result<Vec<OutputFile>, FormatError> {
    let exporter = find_exporter(exporter_id)
        .ok_or_else(|| FormatError::Unsupported(tr!("exporteur « {exporter_id} » inconnu")))?;
    let (machine, mode) = find_mode(&project.machine, &project.mode).ok_or_else(|| {
        FormatError::Unsupported(tr!("mode {}/{} inconnu", project.machine, project.mode))
    })?;
    if !exporter.supports(machine.id, mode.id) {
        return Err(FormatError::Unsupported(tr!(
            "« {} » ne prend pas en charge {} / {}",
            exporter.name(),
            t(machine.name),
            t(mode.name)
        )));
    }
    let report = validate_project(project);
    let data_errors: Vec<_> = report.data_errors().collect();
    if exporter.is_native() && !data_errors.is_empty() {
        let first = data_errors
            .first()
            .map(|d| format!("{} ({})", d.message, d.location.describe(Some(project))))
            .unwrap_or_default();
        return Err(FormatError::NotCompliant {
            count: data_errors.len(),
            first,
        });
    }
    if let Some(unknown) = options
        .0
        .keys()
        .find(|k| !exporter.options().iter().any(|o| o.name == k.as_str()))
    {
        let known: Vec<&str> = exporter.options().iter().map(|o| o.name).collect();
        return Err(FormatError::Unsupported(tr!(
            "option « {unknown} » inconnue de « {} » (options : {})",
            exporter.id(),
            if known.is_empty() {
                t("aucune").to_owned()
            } else {
                known.join(", ")
            }
        )));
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
        options,
    };
    let out = exporter.export(&ctx)?;
    let mut files = out.files;
    // Commentaires des sources assembleur dans la langue courante (vasm
    // `vasmx86_std` des PC VGA, CGA et EGA et du Tandy : `#`, sinon `;`).
    if sprite_i18n::lang() != sprite_i18n::Lang::Fr {
        let delim = if exporter.id().starts_with("vga")
            || exporter.id().starts_with("cga")
            || exporter.id().starts_with("ega")
            || exporter.id().starts_with("tandy")
        {
            '#'
        } else {
            ';'
        };
        for f in &mut files {
            if (f.name.ends_with(".asm") || f.name.ends_with(".s"))
                && let Ok(text) = std::str::from_utf8(&f.bytes)
            {
                f.bytes = crate::asm::localize_comments(text, delim).into_bytes();
            }
        }
    }
    let mut m = String::new();
    let version = env!("CARGO_PKG_VERSION");
    let mut line = |text: String| {
        m.push_str(&text);
        m.push('\n');
    };
    line(tr!(
        "# Manifeste d'export — éditeur de sprites rétro {version}"
    ));
    line(tr!("projet      : {}", project.name));
    line(tr!("machine     : {} ({})", t(machine.name), machine.id));
    let models: Vec<&str> = machine.models.iter().map(|m| t(m)).collect();
    line(tr!("modèles     : {}", models.join(", ")));
    line(tr!("mode        : {} ({})", t(mode.name), mode.id));
    line(tr!("type        : sprite {}", mode.kind.label()));
    line(tr!("exporteur   : {} ({})", exporter.name(), exporter.id()));
    line(tr!(
        "statut      : {}",
        exporter.status_for(machine.id, mode.id).label()
    ));
    if !exporter.is_native() && report.has_errors() {
        line(tr!(
            "ATTENTION   : {} erreur(s) de conformité ; cet export générique ne garantit pas la compatibilité.",
            report.error_count()
        ));
    }
    if !options.0.is_empty() {
        let list: Vec<String> = options.0.iter().map(|(k, v)| format!("{k}={v}")).collect();
        line(tr!("options     : {}", list.join(", ")));
    }
    line(format!("\n## {}\n{}", t("Format"), exporter.description()));
    if !out.manifest.is_empty() {
        line(format!("\n## {}", t("Contenu")));
        for l in &out.manifest {
            line(l.clone());
        }
    }
    line(format!(
        "\n## {}\n{}",
        t("Licence"),
        t(
            "Les données exportées appartiennent à l'auteur du projet. Aucun code tiers n'est inclus."
        )
    ));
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
            let line = tr!(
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
        t("Planche PNG + métadonnées TXT/JSON")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::Generic
    }
    fn description(&self) -> &'static str {
        t(
            "PNG RGBA 8 bits (alpha 0 = transparent), une ligne par animation, frames de gauche à droite, \
         espacement 1 pixel, coordonnées en pixels logiques depuis le coin supérieur gauche. \
         Le TXT liste pour chaque frame sprite, animation, numéro, x_min, y_min, largeur, hauteur, \
         origine, FPS, boucle, sens, durée et événements ; le JSON reprend les mêmes données.",
        )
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
            records: Vec::new(),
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
            manifest: vec![tr!(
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
        t("PC : pixels bruts (+ masque, palette JASC-PAL)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        t(
            "Pixels ligne par ligne, frames concaténées. rgba32 : R,G,B,A ; rgb24 : R,G,B ; \
         rgb565 : mot 16 bits petit-boutiste RRRRRGGGGGGBBBBB ; indexed8 : 1 octet d'index. \
         Masque .mask : 1 octet/pixel (00 transparent, FF opaque). Palette .pal : JASC-PAL.",
        )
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
        let areas: Vec<usize> = frames.iter().map(|f| f.frame.size().area()).collect();
        let mut records = vec![(
            format!("{}.{}", ctx.base, layout.extension()),
            offsets(areas.iter().map(|a| a * bpp)),
        )];
        if ctx.mode.transparency == Transparency::Mask {
            records.push((format!("{}.mask", ctx.base), offsets(areas.iter().copied())));
        }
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
            manifest.push(tr!("Palette : celle du premier sprite exporté."));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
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
        t("ZX Spectrum : sprite linéaire masque/graphique + attributs")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes de haut en bas ; pour chaque colonne d'octets, [masque] puis graphique \
         (bit 7 = pixel gauche ; graphique 1 = encre ; masque 1 = transparent, affichage \
         écran = (écran AND masque) OR graphique). Puis un octet d'attribut FBPPPIII par bloc 8×8 \
         (FLASH = 0 ; papier = couleur la plus fréquente du bloc). Prérequis : sprite affiché à une \
         abscisse multiple de 8 pour que les attributs correspondent aux blocs ; routine d'affichage \
         : voir l'export zx-asm.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "zx-spectrum" && mode == "sw-attr8x8"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut records = Vec::new();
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
            manifest.push(tr!(
                "{name} : sprite « {} » {}×{}, {}, {} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                if masked {
                    t("masqué (masque, graphique)")
                } else {
                    t("sans masque")
                },
                spectrum::encoded_len(sprite.size, masked)
            ));
            manifest.extend(frame_index_lines(&frames, |_| {
                spectrum::encoded_len(sprite.size, masked)
            }));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            let len = spectrum::encoded_len(sprite.size, masked);
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Écran `.SCR` Spectrum (une frame par fichier).
pub struct SpectrumScr;

impl Exporter for SpectrumScr {
    fn id(&self) -> &'static str {
        "zx-scr"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum : écran .SCR (6912 octets) par frame")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        t(
            "Image mémoire de l'écran à charger en 16384 (LOAD \"\" SCREEN$ ou chargement binaire) : \
         6144 octets de bitmap entrelacé puis 768 octets d'attributs. Frame placée en haut à gauche, \
         blocs non couverts : attribut 0x38, pixels transparents : papier.",
        )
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
            .map(|f| tr!("{} : 6912 octets", f.name))
            .collect();
        Ok(ExportOutput {
            files,
            manifest,
            ..Default::default()
        })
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
        t("C64 : blocs de sprites VIC-II (64 octets)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Un bloc de 64 octets par frame (21 lignes × 3 octets + 1 octet 00), à placer à une adresse \
         multiple de 64 de la banque VIC ; pointeur de sprite = adresse/64. Haute résolution : 1 bit \
         par pixel (bit 7 = gauche). Multicolore : paires de bits (00 transparent, 01 $D025, \
         10 $D027+n, 11 $D026) et bit du sprite à 1 dans $D01C. Couleurs listées ci-dessous.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "c64" && matches!(mode, "hw-hires" | "hw-multicolor" | "hw-composite")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if ctx.mode.composition.is_some() {
            return c64_composite_raw(ctx);
        }
        let multicolor = ctx.mode.id == "hw-multicolor";
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::with_capacity(frames.len() * c64::BLOCK_SIZE);
        for f in &frames {
            bytes.extend(c64::encode_sprite(f.frame, multicolor)?);
        }
        let mut manifest = frame_index_lines(&frames, |_| c64::BLOCK_SIZE);
        for &sref in &ctx.sprites {
            let s = ctx.project.sprite(sref)?;
            manifest.push(tr!("couleurs du sprite « {} » :", s.name));
            manifest.extend(palette_lines(ctx, sref));
        }
        if multicolor {
            manifest.push(tr!("index 1 → $D025 et index 3 → $D026 sont partagés par tous les sprites multicolores."));
        }
        manifest.push(tr!(
            "index 0 = transparent ; la couleur propre est à écrire dans $D027+n."
        ));
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.spr", ctx.base),
                bytes,
            }],
            manifest,
            records: vec![(
                format!("{}.spr", ctx.base),
                offsets(frames.iter().map(|_| c64::BLOCK_SIZE)),
            )],
        })
    }
}

/// `c64-raw` en mode composé (`c64/hw-composite`, ADR-055) : chaque frame
/// est décomposée par `sprite_hardware::compose::decompose` et chaque couche
/// est encodée par [`c64::encode_sprite`] dans son mode simple (haute
/// résolution ou multicolore), sans autre transformation. Disposition : pour
/// chaque frame (ordre planche → sprite → animation → frame), un bloc de 64
/// octets par couche, **de la couche de devant à celle de derrière** ; la
/// couche de rang `r` est destinée au sprite matériel `n + r` (`n` = premier
/// sprite utilisé), car le sprite de plus petit numéro est devant
/// (vic-ii.txt § 3.8.2).
///
/// Grille × couches (image plus grande que 24×21, ADR-073) : un bloc par
/// **tuile occupée**, dans l'ordre des numéros de sprites (couche de devant
/// d'abord, puis ses tuiles ligne par ligne) ; le `k`-ième bloc d'une frame
/// est le sprite `n + k`. L'attribution est la même pour toutes les frames du
/// sprite ; le manifeste donne le décalage `(24·col, 21·ligne)` de chaque
/// sprite. Une image de 24×21 donne exactement les blocs d'avant la grille.
fn c64_composite_raw(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use sprite_core::LayerKind;
    use sprite_hardware::compose::{decompose, effective_stack, layer_label};
    use sprite_hardware::validate::Location;
    let Some(rule) = ctx.mode.composition else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de sprites composés",
            ctx.mode.id
        )));
    };
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut bytes = Vec::new();
    let mut sizes = Vec::with_capacity(frames.len());
    for f in &frames {
        let loc = Location {
            sprite: Some(f.sprite_ref),
            anim: Some(f.anim),
            frame: Some(f.frame_index),
            ..Location::default()
        };
        let layers = decompose(ctx.mode, ctx.project, f.sprite, f.frame, loc).map_err(|d| {
            FormatError::NotCompliant {
                count: d.len(),
                first: d
                    .first()
                    .map(|x| format!("{} ({})", x.message, x.location.describe(Some(ctx.project))))
                    .unwrap_or_default(),
            }
        })?;
        for l in &layers {
            bytes.extend(c64::encode_sprite(
                &l.frame,
                l.kind == LayerKind::C64Multicolor,
            )?);
        }
        sizes.push(layers.len() * c64::BLOCK_SIZE);
    }
    // La description de l'exporteur (commune aux modes simples, inchangée)
    // est complétée ici pour le mode composé ; le texte d'avant la grille
    // est gardé tel quel quand aucun sprite n'est en grille (ADR-073).
    let mut any_grid = false;
    for &sref in &ctx.sprites {
        any_grid |= ctx.project.sprite(sref)?.size != c64_grid_tile();
    }
    let mut manifest = vec![if any_grid {
        tr!(
            "Mode composé : chaque frame donne un bloc de 64 octets par sprite matériel, c'est-à-dire par couche (sprite de 24×21) ou par tuile occupée d'une couche (grille × couches), de la couche de devant (plus petit numéro de sprite, prioritaire sur le VIC-II) à celle de derrière ; chaque bloc est encodé comme un sprite simple (haute résolution ou multicolore)."
        )
    } else {
        tr!(
            "Mode composé : chaque frame donne un bloc de 64 octets par couche, de la couche de devant (plus petit numéro de sprite, prioritaire sur le VIC-II) à celle de derrière ; chaque couche est encodée comme un sprite simple (haute résolution ou multicolore)."
        )
    }];
    let mut offset = 0;
    for (i, (f, n)) in frames.iter().zip(&sizes).enumerate() {
        manifest.push(tr!(
            "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets ({} bloc(s))",
            f.label(),
            n / c64::BLOCK_SIZE
        ));
        offset += n;
    }
    let phys = ctx.mode.color.physical();
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = effective_stack(rule, sprite);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let code = |i: u32| cc.codes.get(i as usize).copied().unwrap_or(HwColor(0));
        if sprite.size != c64_grid_tile() {
            manifest.extend(c64_grid_manifest(ctx, rule, sprite, &stack, &cc)?);
            continue;
        }
        manifest.push(tr!(
            "sprite « {} » : {} couche(s) = sprites matériels n à n+{} (n = premier sprite utilisé, 0 à {}) ; chaque frame = {} bloc(s) de 64 octets consécutifs, couche de devant d'abord.",
            sprite.name,
            stack.len(),
            stack.len() - 1,
            8 - stack.len(),
            stack.len()
        ));
        let mut d01c = 0u8;
        for (r, layer) in stack.layers.iter().enumerate() {
            let (kind, own) = match layer.kind {
                LayerKind::C64Multicolor => {
                    d01c |= 1 << r;
                    (t("multicolore, bit de $D01C à 1"), code(2))
                }
                LayerKind::C64Hires { slot } => (
                    t("haute résolution, bit de $D01C à 0"),
                    code(LayerKind::C64_HIRES_BASE + u32::from(slot)),
                ),
                // Exclu par la décomposition (`compose.stack`).
                LayerKind::TmsPlane { .. }
                | LayerKind::V9938Plane { .. }
                | LayerKind::NextAnchor { .. }
                | LayerKind::NextRelative { .. }
                | LayerKind::Tile { .. } => {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : couche étrangère au C64",
                        sprite.name
                    )));
                }
            };
            manifest.push(tr!(
                "  couche {r} → sprite n+{r} : {} ({kind}) ; $D027+n+{r} = {}",
                layer_label(layer.kind, &layer.name),
                phys.describe(own)
            ));
        }
        if stack
            .layers
            .iter()
            .any(|l| l.kind == LayerKind::C64Multicolor)
        {
            manifest.push(tr!(
                "  $D025 = {} et $D026 = {} (partagés par tous les sprites multicolores)",
                phys.describe(code(1)),
                phys.describe(code(3))
            ));
        }
        manifest.push(tr!(
            "  avec n = 0 : $D01C = %{d01c:08b} (${d01c:02X}) ; décalage de chaque couche (0, 0) : même X ($D000+2k, bit 8 dans $D010), même Y ($D001+2k), même agrandissement ($D017, $D01D) et même priorité sur le décor ($D01B) pour toutes les couches."
        ));
    }
    manifest.push(tr!(
        "Disposition des index du mode composé : 0 transparent ; 1, 2, 3 = couche multicolore ($D025, $D027+n, $D026) ; 3 + k = couche haute résolution k ($D027+n)."
    ));
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.spr", ctx.base),
            bytes,
        }],
        manifest,
        records: vec![(format!("{}.spr", ctx.base), offsets(sizes))],
    })
}

/// Tuile d'une grille × couches du C64 (24×21, ADR-073).
fn c64_grid_tile() -> sprite_core::Size {
    sprite_hardware::profiles::c64::GRID_TILE
}

/// Manifeste `c64-raw` d'un sprite composé en **grille × couches** (image
/// plus grande que 24×21, ADR-073) : un sprite matériel par tuile occupée,
/// dans l'ordre des numéros (`compose::grid_sprites`), avec son décalage, sa
/// couleur propre et le bit de `$D01C`.
///
/// # Erreurs
/// Couche étrangère au C64 (exclue par la décomposition).
fn c64_grid_manifest(
    ctx: &ExportContext<'_>,
    rule: sprite_hardware::model::CompositionRule,
    sprite: &sprite_core::Sprite,
    stack: &sprite_core::LayerStack,
    cc: &ColorContext,
) -> Result<Vec<String>, FormatError> {
    use sprite_core::LayerKind;
    use sprite_hardware::compose::{grid_cells, grid_sprites, layer_label};
    let phys = ctx.mode.color.physical();
    let code = |i: u32| cc.codes.get(i as usize).copied().unwrap_or(HwColor(0));
    let tile = c64_grid_tile();
    let (cols, rows) = grid_cells(tile, sprite.size);
    let sprites = grid_sprites(rule, stack, sprite);
    let k = sprites.len();
    let mut out = vec![tr!(
        "sprite « {} » : grille × couches de {cols}×{rows} tuiles de 24×21 ({}×{} pixels), {k} tuile(s) occupée(s) = sprites matériels n à n+{} (n = premier sprite utilisé, 0 à {}) ; chaque frame = {k} bloc(s) de 64 octets consécutifs, dans l'ordre des numéros : couche de devant d'abord, puis ses tuiles ligne par ligne.",
        sprite.name,
        sprite.size.width,
        sprite.size.height,
        k.saturating_sub(1),
        8usize.saturating_sub(k)
    )];
    let mut d01c = 0u16;
    for (i, g) in sprites.iter().enumerate() {
        let layer = &stack.layers[g.rank];
        let (kind, own) = match layer.kind {
            LayerKind::C64Multicolor => {
                d01c |= 1 << i.min(15);
                (t("multicolore, bit de $D01C à 1"), code(2))
            }
            LayerKind::C64Hires { slot } => (
                t("haute résolution, bit de $D01C à 0"),
                code(LayerKind::C64_HIRES_BASE + u32::from(slot)),
            ),
            LayerKind::TmsPlane { .. }
            | LayerKind::V9938Plane { .. }
            | LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : couche étrangère au C64",
                    sprite.name
                )));
            }
        };
        out.push(tr!(
            "  sprite n+{i} : couche {} « {} » ({kind}), tuile ({}, {}) → X + {}, Y + {} (doublés avec l'agrandissement) ; $D027+n+{i} = {}",
            g.rank,
            layer_label(layer.kind, &layer.name),
            g.col,
            g.row,
            u32::from(g.col) * tile.width,
            u32::from(g.row) * tile.height,
            phys.describe(own)
        ));
    }
    if stack
        .layers
        .iter()
        .any(|l| l.kind == LayerKind::C64Multicolor)
    {
        out.push(tr!(
            "  $D025 = {} et $D026 = {} (partagés par tous les sprites multicolores)",
            phys.describe(code(1)),
            phys.describe(code(3))
        ));
    }
    out.push(tr!(
        "  avec n = 0 : $D01C = %{:08b} (${:02X}) ; X de chaque sprite = X de l'objet + son décalage (9 bits, bit 8 dans $D010 pour chaque sprite), Y = Y de l'objet + son décalage (8 bits) ; même agrandissement ($D017, $D01D) et même priorité sur le décor ($D01B) pour toutes les tuiles ; toutes les tuiles d'une couche ont sa couleur propre.",
        d01c & 0xFF,
        d01c & 0xFF
    ));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Amstrad CPC
// ---------------------------------------------------------------------------

/// Vrai pour un mode écran au codage d'octets du CPC : modes 0, 1, 2 du CPC
/// et modes logiciels du CPC Plus (mêmes octets, encres de l'ASIC).
fn cpc_screen_mode(machine: &str, mode: &str) -> bool {
    let machine_ok = match machine {
        "cpc" => true,
        "cpc-plus" => sprite_hardware::profiles::cpcplus::is_software_mode(mode),
        _ => false,
    };
    machine_ok && cpc::CpcMode::from_profile(mode).is_some()
}

/// Premier sprite d'un export `cpc-asm`, affiché par le programme d'exemple.
struct CpcFirstSprite {
    /// Fichier `.cpcs` du sprite.
    data: String,
    /// Largeur en octets.
    width_bytes: u8,
    /// Hauteur en lignes.
    height: u8,
    /// Codes Gate Array des encres (CPC).
    gate_array_inks: Vec<u8>,
    /// Codes matériels des encres (CPC Plus : couleurs 12 bits).
    codes: Vec<HwColor>,
}

/// Sprite linéaire CPC.
pub struct CpcLinear;

impl Exporter for CpcLinear {
    fn id(&self) -> &'static str {
        "cpc-linear"
    }
    fn name(&self) -> &'static str {
        t("Amstrad CPC et CPC Plus : octets écran linéaires (+ masque) et palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes consécutives, octets codés comme la mémoire écran du mode (mode 0 : \
         pixel gauche b0→7 b1→3 b2→5 b3→1, pixel droit b0→6 b1→2 b2→4 b3→0 ; mode 1 : pixel k \
         b0→7−k b1→3−k ; mode 2 : bit 7 = gauche). Sprite masqué : chaque octet précédé de son masque \
         (1 = transparent, écran = (écran AND masque) OR données). La routine doit gérer le saut de \
         ligne écran (+&800). Palette du CPC : fichier BASIC (MODE, INK) et liste firmware/Gate Array. \
         Palette du CPC Plus : fichier .pal, 2 octets par encre (RRRRBBBB, 0000GGGG) à copier en &6400 \
         (ASIC déverrouillé, registres connectés par RMR2 = &B8), et liste texte.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        cpc_screen_mode(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode = cpc::CpcMode::from_profile(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let mut records = Vec::new();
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
            manifest.push(tr!(
                "{name} : {}×{} pixels, {} octets/ligne, {}",
                sprite.size.width,
                sprite.size.height,
                sprite.size.width / mode.pixels_per_byte() * if masked { 2 } else { 1 },
                if masked {
                    t("masqué (masque, données)")
                } else {
                    t("sans masque")
                }
            ));
            manifest.extend(frame_index_lines(&frames, |_| per_frame));
            records.push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
            files.push(OutputFile { name, bytes });
        }
        // Palette du premier sprite.
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            if ctx.machine.id == "cpc-plus" {
                let mut list = format!("{}\r\n", t("encre code-RGB octets(&6400+2n)"));
                for (ink, &code) in cc.codes.iter().enumerate() {
                    let [rb, g] = cpcplus::color_bytes(code);
                    list.push_str(&format!(
                        "{ink:>5}    &{:03X}   &{rb:02X} &{g:02X}\r\n",
                        code.0
                    ));
                }
                files.push(OutputFile {
                    name: format!("{}.pal", ctx.base),
                    bytes: cpcplus::encode_inks(&cc.codes),
                });
                files.push(OutputFile {
                    name: format!("{}_palette.txt", ctx.base),
                    bytes: list.into_bytes(),
                });
                manifest.push(tr!(
                    "Palette (premier sprite) : {}.pal, {} encre(s) de 2 octets (RRRRBBBB, 0000GGGG) à copier en &6400 (ASIC déverrouillé, RMR2 = &B8) ; liste dans _palette.txt.",
                    ctx.base,
                    cc.codes.len()
                ));
                return Ok(ExportOutput {
                    files,
                    manifest,
                    records,
                });
            }
            let mode_num = match mode {
                cpc::CpcMode::Mode0 => 0,
                cpc::CpcMode::Mode1 => 1,
                cpc::CpcMode::Mode2 => 2,
            };
            let mut bas = format!("10 MODE {mode_num}\r\n");
            let mut line = 20;
            let mut list = format!("{}\r\n", t("encre firmware gate-array"));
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
            manifest.push(tr!(
                "Palette (premier sprite) : _palette.bas (Locomotive BASIC) et _palette.txt."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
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
        t("TMS9918 (MSX1, TI-99/4A) : motifs de sprites (table des générateurs)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Motifs concaténés : 8 octets (8×8) ou 32 octets (16×16, blocs haut-gauche, bas-gauche, \
         haut-droit, bas-droit) ; bit 7 = pixel gauche, 1 = couleur du sprite. À copier en VRAM dans \
         la table des générateurs de sprites ; un motif 16×16 a un numéro multiple de 4. La couleur \
         (attribut, octet 3 de la table d'attributs) est listée ci-dessous. Limite : 4 sprites par ligne.",
        )
    }
    fn status_for(&self, machine: &str, _mode: &str) -> ExportStatus {
        // Même VDP ; MSX1 et Coleco ADAM exécutés en émulateur (msxec,
        // openMSX ; MAME : sprite-verify adam), pas le TI-99/4A.
        if machine == "ti99" {
            ExportStatus::TestedByVectors
        } else {
            self.status()
        }
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_tms_vdp_machine(machine) && matches!(mode, "hw-sprite" | "hw-composite")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if ctx.mode.composition.is_some() {
            return msx1_composite_patterns(ctx);
        }
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::new();
        let mut manifest = Vec::new();
        let mut sizes = Vec::new();
        for (i, f) in frames.iter().enumerate() {
            let pat = msx1::encode_pattern(f.frame)?;
            sizes.push(pat.len());
            let pattern_number = bytes.len() / 8;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            manifest.push(tr!(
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
            records: vec![(format!("{}.pat", ctx.base), offsets(sizes))],
        })
    }
}

/// Décompose une frame d'un mode composé (ou explique pourquoi c'est
/// impossible) : erreur [`FormatError::NotCompliant`] localisée.
fn decompose_scoped(
    ctx: &ExportContext<'_>,
    f: &ScopedFrame<'_>,
) -> Result<Vec<sprite_hardware::compose::LayerFrame>, FormatError> {
    let loc = sprite_hardware::validate::Location {
        sprite: Some(f.sprite_ref),
        anim: Some(f.anim),
        frame: Some(f.frame_index),
        ..Default::default()
    };
    sprite_hardware::compose::decompose(ctx.mode, ctx.project, f.sprite, f.frame, loc).map_err(
        |d| FormatError::NotCompliant {
            count: d.len(),
            first: d
                .first()
                .map(|x| format!("{} ({})", x.message, x.location.describe(Some(ctx.project))))
                .unwrap_or_default(),
        },
    )
}

/// `msx1-patterns` en mode composé (`msx1/hw-composite` et
/// `ti99/hw-composite`, ADR-056) : chaque frame est décomposée par
/// `sprite_hardware::compose::decompose` et chaque plan est encodé par
/// [`msx1::encode_pattern`] comme un sprite simple, sans autre
/// transformation (bit 7 = pixel de gauche, 1 = couleur du plan ; 16×16 :
/// blocs haut-gauche, bas-gauche, haut-droit, bas-droit). Disposition : pour
/// chaque frame (ordre planche → sprite → animation → frame), un motif par
/// plan, **du plan de devant à celui de derrière** ; la couche de rang `r` est
/// destinée au plan de sprite `n + r` (`n` = premier plan utilisé), car le
/// plan de plus petit numéro est devant (MSX2 Technical Handbook, ch. 4,
/// § 5.2.1). Le numéro de motif d'un plan est son décalage divisé par 8
/// (multiple de 4 en 16×16). Le manifeste donne, pour chaque sprite, les
/// numéros de plans, la couleur de chaque plan et le contenu de la table
/// d'attributs.
fn msx1_composite_patterns(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use sprite_hardware::compose::{effective_stack, layer_label};
    let Some(rule) = ctx.mode.composition else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de sprites composés",
            ctx.mode.id
        )));
    };
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut bytes = Vec::new();
    let mut sizes = Vec::with_capacity(frames.len());
    let mut numbers: Vec<Vec<usize>> = Vec::with_capacity(frames.len());
    for f in &frames {
        let layers = decompose_scoped(ctx, f)?;
        let start = bytes.len();
        let mut nums = Vec::with_capacity(layers.len());
        for l in &layers {
            nums.push(bytes.len() / 8);
            bytes.extend(msx1::encode_pattern(&l.frame)?);
        }
        numbers.push(nums);
        sizes.push(bytes.len() - start);
    }
    // Grille × couches (ADR-074) : le texte d'avant la grille est gardé tel
    // quel quand aucun sprite n'est plus grand qu'un sprite matériel.
    let mut any_grid = false;
    for &sref in &ctx.sprites {
        any_grid |= rule.is_multi_tile(ctx.project.sprite(sref)?.size);
    }
    let mut manifest = vec![if any_grid {
        tr!(
            "Mode composé : chaque frame donne un motif par sprite matériel, c'est-à-dire par plan (sprite de 8×8 ou 16×16) ou par tuile occupée d'un plan (grille × couches), du plan de devant (plus petit numéro de sprite, prioritaire sur le TMS9918A) à celui de derrière ; chaque motif est encodé comme un sprite simple (bit 1 = couleur du plan)."
        )
    } else {
        tr!(
            "Mode composé : chaque frame donne un motif par plan, du plan de devant (plus petit numéro de sprite, prioritaire sur le TMS9918A) à celui de derrière ; chaque plan est encodé comme un sprite simple (bit 1 = couleur du plan)."
        )
    }];
    let mut offset = 0;
    for (i, ((f, n), nums)) in frames.iter().zip(&sizes).zip(&numbers).enumerate() {
        let list = nums
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        manifest.push(if any_grid {
            tr!(
                "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets ; numéros de motif des sprites matériels (dans l'ordre des numéros) : {list}",
                f.label()
            )
        } else {
            tr!(
                "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets ; numéros de motif des plans (devant d'abord) : {list}",
                f.label()
            )
        });
        offset += n;
    }
    if bytes.len() > 2048 {
        manifest.push(tr!(
            "attention : {} octets de motifs, la table des générateurs de sprites n'en contient que 2048 (256 motifs 8×8 ou 64 motifs 16×16) : charger les frames par parties",
            bytes.len()
        ));
    }
    let phys = ctx.mode.color.physical();
    let per_line = rule.per_line().unwrap_or(usize::MAX);
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = effective_stack(rule, sprite);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        if rule.is_multi_tile(sprite.size) {
            manifest.extend(tms_grid_manifest(ctx, rule, sprite, &stack, &cc));
            continue;
        }
        let n = stack.len();
        manifest.push(tr!(
            "sprite « {} » : {n} plan(s) = plans de sprites n à n+{} (n = premier plan utilisé, 0 à {}) ; chaque frame = {n} motif(s) consécutif(s), plan de devant d'abord.",
            sprite.name,
            n.saturating_sub(1),
            32usize.saturating_sub(n)
        ));
        for (r, layer) in stack.layers.iter().enumerate() {
            let index = layer.kind.indices().first().copied().unwrap_or(0);
            let colour = cc.codes.get(index as usize).copied().unwrap_or(HwColor(0));
            manifest.push(tr!(
                "  couche {r} → plan n+{r} : {} ; couleur (octet 3 de l'attribut, bits 3–0) = {}",
                layer_label(layer.kind, &layer.name),
                phys.describe(colour)
            ));
        }
        manifest.push(tr!(
            "  table d'attributs (4 octets par plan, en &1B00 sur MSX1) : octet 0 = Y − 1, octet 1 = X, octet 2 = numéro de motif de la couche dans la frame, octet 3 = couleur (bit 7 EC) ; même Y, même X et même bit EC pour tous les plans de l'objet ; taille et agrandissement globaux (registre 1)."
        ));
        if n > per_line {
            manifest.push(tr!(
                "  attention : {n} plans sur chaque ligne de l'objet ; le VDP n'affiche que {per_line} sprites par ligne : seules les couches 0 à {} (plans n+0 à n+{}) sont affichées",
                per_line - 1,
                per_line - 1
            ));
        }
    }
    manifest.push(tr!(
        "Disposition des index du mode composé : 0 transparent ; k = plan k (couleur d'attribut propre). Limite : 4 sprites par ligne, plans des autres objets compris ; un Y de 208 (&D0) arrête la lecture de la table d'attributs."
    ));
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.pat", ctx.base),
            bytes,
        }],
        manifest,
        records: vec![(format!("{}.pat", ctx.base), offsets(sizes))],
    })
}

/// Manifeste `msx1-patterns` d'un sprite composé en **grille × couches**
/// (image plus grande qu'un sprite matériel, ADR-074) : un sprite matériel
/// par tuile occupée, dans l'ordre des numéros (`compose::grid_sprites`),
/// avec sa tuile, son décalage et sa couleur ; sprites par rangée (4 au plus
/// par ligne) ; écriture de la table d'attributs tuile par tuile, avec les
/// pièges de coordonnées du TMS9918A (Y − 1, Y = 208 qui termine la table,
/// X sur 8 bits, bit EC).
fn tms_grid_manifest(
    ctx: &ExportContext<'_>,
    rule: sprite_hardware::model::CompositionRule,
    sprite: &sprite_core::Sprite,
    stack: &sprite_core::LayerStack,
    cc: &ColorContext,
) -> Vec<String> {
    use sprite_hardware::compose::{grid_cells, grid_row_counts, grid_sprites, layer_label};
    let phys = ctx.mode.color.physical();
    let tile = rule.grid_tile(sprite.size).unwrap_or(sprite.size);
    let (cols, rows) = grid_cells(tile, sprite.size);
    let sprites = grid_sprites(rule, stack, sprite);
    let k = sprites.len();
    let mut out = vec![tr!(
        "sprite « {} » : grille × couches de {cols}×{rows} tuiles de {}×{} ({}×{} pixels), {k} tuile(s) occupée(s) = sprites matériels n à n+{} (n = premier plan utilisé, 0 à {}) ; chaque frame = {k} motif(s) consécutif(s), dans l'ordre des numéros : plan de devant d'abord, puis ses tuiles ligne par ligne.",
        sprite.name,
        tile.width,
        tile.height,
        sprite.size.width,
        sprite.size.height,
        k.saturating_sub(1),
        32usize.saturating_sub(k)
    )];
    for (i, g) in sprites.iter().enumerate() {
        let Some(layer) = stack.layers.get(g.rank) else {
            continue;
        };
        let index = layer.kind.indices().first().copied().unwrap_or(0);
        let colour = cc.codes.get(index as usize).copied().unwrap_or(HwColor(0));
        out.push(tr!(
            "  sprite n+{i} : couche {} « {} », tuile ({}, {}) → X + {}, Y + {} (doublés avec l'agrandissement) ; couleur (octet 3, bits 3–0) = {}",
            g.rank,
            layer_label(layer.kind, &layer.name),
            g.col,
            g.row,
            u32::from(g.col) * tile.width,
            u32::from(g.row) * tile.height,
            phys.describe(colour)
        ));
    }
    let counts: Vec<String> = grid_row_counts(rule, sprite.size, &sprites)
        .iter()
        .enumerate()
        .map(|(r, n)| tr!("rangée {r} : {n}"))
        .collect();
    out.push(tr!(
        "  sprites matériels par rangée de tuiles ({} au plus sur une ligne, sprites des autres objets compris) : {}",
        rule.per_line().unwrap_or(4),
        counts.join(", ")
    ));
    out.push(tr!(
        "  table d'attributs (4 octets par sprite, en &1B00 sur MSX1), pour le sprite n+i : octet 0 = (Y + décalage Y − 1) modulo 256, jamais 208 (&D0, qui arrête la lecture de la table : écrire 209, sprite caché, pour une tuile qui y tomberait) ; octet 1 = X + décalage X sur 8 bits (une tuile au-delà de 255 est à cacher par Y = 209 ; de −32 à −1 : écrire la valeur + 32 et mettre le bit EC, bit 7 de l'octet 3) ; octet 2 = numéro de motif du sprite dans la frame ; octet 3 = couleur ; taille ({}×{}) et agrandissement globaux (registre 1).",
        tile.width,
        tile.height
    ));
    out
}

/// Routine assembleur Z80 d'affichage masqué + données + exemple.
pub struct SpectrumAsm;

impl Exporter for SpectrumAsm {
    fn id(&self) -> &'static str {
        "zx-asm"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum : routine Z80 d'affichage masqué (sjasmplus) + données + exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "zx_draw.asm : routine zx_draw_masked (CPU Z80, syntaxe sjasmplus). Entrée : IX = données \
         zx-linear masquées d'une frame, B = hauteur, C = largeur en octets, D = ligne 0–191 (au pixel \
         près), E = colonne 0–31 (au caractère près). Effet : écran = (écran AND masque) OR graphique, \
         puis attributs (ligne D/8). Détruit AF, BC, DE, HL, IX ; le sprite doit tenir à l'écran. \
         Fichiers .zxs : données masquées par sprite (toutes les frames). exemple.asm : programme qui \
         affiche la première frame du premier sprite et produit exemple.sna (sjasmplus exemple.asm). \
         Vérifié dans Fuse 1.6.0 (sprite-verify).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "zx-spectrum" && mode == "sw-attr8x8"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = vec![OutputFile {
            name: "zx_draw.asm".into(),
            bytes: crate::asm::ZX_DRAW_MASKED.as_bytes().to_vec(),
        }];
        let mut manifest = vec![tr!("zx_draw.asm : routine zx_draw_masked et zx_scr_addr.")];
        let mut records = Vec::new();
        let mut example: Option<(String, u8, u8)> = None;
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            if sprite.size.height > 192 || sprite.size.width > 256 {
                return Err(FormatError::Unsupported(tr!(
                    "« {} » dépasse l'écran",
                    sprite.name
                )));
            }
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let mut bytes = Vec::new();
            for f in &frames {
                // Toujours au format masqué (masque nul si le sprite est opaque).
                bytes.extend(spectrum::encode_frame(&cc, f.frame, true)?);
            }
            let name = format!("{}_{}.zxs", ctx.base, sanitize(&sprite.name));
            let len = spectrum::encoded_len(sprite.size, true);
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {len} octets (B = {}, C = {})",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                sprite.size.height,
                sprite.size.width / 8
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            if example.is_none() {
                example = Some((
                    name.clone(),
                    (sprite.size.width / 8) as u8,
                    sprite.size.height as u8,
                ));
            }
            files.push(OutputFile { name, bytes });
        }
        if let Some((data, w, h)) = example {
            // L'exemple n'inclut que la première frame : la routine lit les
            // données à partir de l'étiquette « sprite ».
            let program = crate::asm::zx_example_program(&data, "exemple.sna", w, h, &[(64, 8)]);
            files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            manifest.push(tr!(
                "exemple.asm : affiche la première frame en ligne 64, colonne 8."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Routine Z80 CPC d'affichage masqué + données + programme d'exemple.
pub struct CpcAsm;

impl Exporter for CpcAsm {
    fn id(&self) -> &'static str {
        "cpc-asm"
    }
    fn name(&self) -> &'static str {
        t(
            "Amstrad CPC et CPC Plus : routine Z80 d'affichage masqué (sjasmplus) + données + exemple",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "cpc_draw.asm : routines cpc_draw_masked (IX = données cpc-linear masquées d'une frame, \
         B = hauteur, C = largeur en octets, HL = adresse écran ; écran = (écran AND masque) OR donnée, \
         ligne suivante +&800 / +&C050) et cpc_scr_addr (D = ligne 0–199, E = colonne d'octet 0–79 → HL). \
         cpc_draw_masked détruit AF, BC, DE, HL, IX ; cpc_scr_addr détruit AF, BC. Positionnement à l'octet près. Fichiers .cpcs : données masquées \
         (toutes les frames). CPC : exemple.asm fixe le mode et les encres, affiche la première frame \
         et produit l'instantané exemple.sna (sjasmplus). CPC Plus : fichier .pal (encres de l'ASIC, \
         2 octets RRRRBBBB, 0000GGGG par encre) et cartouche exemple.cpr (déverrouillage de l'ASIC, \
         encres en &6400, mode, affichage de la première frame). Vérifié dans cpcec, CPC et CPC Plus \
         (sprite-verify cpc, cpcplus).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        cpc_screen_mode(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode = cpc::CpcMode::from_profile(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let mut files = vec![OutputFile {
            name: "cpc_draw.asm".into(),
            bytes: crate::asm::CPC_DRAW_MASKED.as_bytes().to_vec(),
        }];
        let mut manifest = vec![tr!(
            "cpc_draw.asm : routines cpc_draw_masked et cpc_scr_addr."
        )];
        let mut records = Vec::new();
        let mut first: Option<CpcFirstSprite> = None;
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let wb = sprite.size.width / mode.pixels_per_byte();
            let len = (wb * sprite.size.height * 2) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(cpc::encode_frame(
                    mode,
                    f.frame,
                    true,
                    ctx.mode.transparency,
                )?);
            }
            let name = format!("{}_{}.cpcs", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} », {} frame(s) de {len} octets (B = {}, C = {wb})",
                sprite.name,
                frames.len(),
                sprite.size.height
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            if first.is_none() {
                let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
                let inks = cc
                    .codes
                    .iter()
                    .map(|c| {
                        sprite_hardware::profiles::cpc::GATE_ARRAY_CODES
                            .get(c.0 as usize)
                            .copied()
                            .unwrap_or(0x54)
                    })
                    .collect();
                first = Some(CpcFirstSprite {
                    data: name.clone(),
                    width_bytes: wb as u8,
                    height: sprite.size.height as u8,
                    gate_array_inks: inks,
                    codes: cc.codes,
                });
            }
            files.push(OutputFile { name, bytes });
        }
        if let Some(CpcFirstSprite {
            data,
            width_bytes: wb,
            height: h,
            gate_array_inks: inks,
            codes,
        }) = first
        {
            let mode_num = match mode {
                cpc::CpcMode::Mode0 => 0,
                cpc::CpcMode::Mode1 => 1,
                cpc::CpcMode::Mode2 => 2,
            };
            if ctx.machine.id == "cpc-plus" {
                let pal = format!("{}.pal", ctx.base);
                let ink_count = codes.len().min(16) as u8;
                files.push(OutputFile {
                    name: pal.clone(),
                    bytes: cpcplus::encode_inks(&codes),
                });
                let frame_len = 2 * wb as usize * h as usize;
                if frame_len > crate::asm::CPCPLUS_SW_CPR_FRAME_MAX {
                    manifest.push(tr!(
                        "{pal} : {ink_count} encre(s) de l'ASIC (premier sprite). Pas de cartouche d'exemple : la première frame ({frame_len} octets) ne tient pas, avec le programme, dans une banque de 16 Ko (au plus {} octets).",
                        crate::asm::CPCPLUS_SW_CPR_FRAME_MAX
                    ));
                    return Ok(ExportOutput {
                        files,
                        manifest,
                        records,
                    });
                }
                let program = crate::asm::cpcplus_sw_example_cpr(&crate::asm::CpcPlusSwExample {
                    data: &data,
                    palette: &pal,
                    inks: ink_count,
                    cpr: "exemple.cpr",
                    mode: mode_num,
                    fill: 0x00,
                    width_bytes: wb,
                    height: h,
                    positions: &[(40, 10)],
                });
                files.push(OutputFile {
                    name: "exemple.asm".into(),
                    bytes: program.into_bytes(),
                });
                manifest.push(tr!(
                    "{pal} : {ink_count} encre(s) de l'ASIC (premier sprite). exemple.asm → exemple.cpr : première frame en ligne 40, octet 10 ; fond à l'encre 0."
                ));
                return Ok(ExportOutput {
                    files,
                    manifest,
                    records,
                });
            }
            let program = crate::asm::cpc_example_program(&crate::asm::CpcExample {
                data: &data,
                sna: "exemple.sna",
                mode: mode_num,
                inks: &inks,
                fill: 0x00,
                width_bytes: wb,
                height: h,
                positions: &[(40, 10)],
            });
            files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            manifest.push(tr!(
                "exemple.asm : première frame en ligne 40, octet 10 ; fond à l'encre 0."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Cartouche CPC Plus d'exemple (sprite ASIC 0).
pub struct CpcPlusCpr;

impl Exporter for CpcPlusCpr {
    fn id(&self) -> &'static str {
        "cpcplus-cpr"
    }
    fn name(&self) -> &'static str {
        t("CPC Plus : cartouche d'exemple (.cpr, sjasmplus) affichant le sprite ASIC 0")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.asm (sjasmplus → exemple.cpr) : initialise le CRTC et le mode 1, déverrouille l'ASIC, \
         connecte ses registres (RMR2 = &B8), copie la première frame du premier sprite en &4000 et la \
         palette des sprites en &6422, puis fixe position (X = 200 pixels mode 2, Y = 80) et agrandissement \
         du mode. Fichiers .asp et .pal : données de l'export cpcplus-asic. Vérifié dans cpcec -m3.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "cpc-plus"
            && sprite_hardware::profiles::cpcplus::magnification_register(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mag = sprite_hardware::profiles::cpcplus::magnification_register(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        if sprite_hardware::profiles::cpcplus::is_composite_mode(ctx.mode.id) {
            return cpcplus_tiles_cpr(ctx, mag);
        }
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = cpcplus::encode_sprite(f.frame)?.to_vec();
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let pal = cpcplus::encode_palette(&cc.codes);
        let (dn, pn) = (format!("{}.asp", ctx.base), format!("{}.pal", ctx.base));
        let program = crate::asm::cpcplus_example_cpr(&dn, &pn, "exemple.cpr", 0x000, 200, 80, mag);
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: dn.clone(),
                    bytes: data,
                },
                OutputFile {
                    name: pn,
                    bytes: pal,
                },
                OutputFile {
                    name: "exemple.asm".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.asm : sprite « {} », frame {}, registre d'agrandissement &{mag:02X}.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Origine de l'objet dans la cartouche d'exemple des méta-sprites : (200,
/// 80) comme pour un sprite simple, ramenée vers la gauche ou le haut pour
/// que l'objet tienne dans l'écran (640 pixels du mode 2 × 200 lignes)
/// quand c'est possible, sinon (0, 0).
fn cpcplus_meta_origin(tiles: &[(u32, u32)], xm: u32) -> (u16, u16) {
    let w = tiles.iter().map(|t| t.0 + 16 * xm).max().unwrap_or(0);
    let h = tiles.iter().map(|t| t.1 + 16).max().unwrap_or(0);
    let x = 200u32.min(640u32.saturating_sub(w));
    let y = 80u32.min(200u32.saturating_sub(h));
    (x as u16, y as u16)
}

/// `cpcplus-cpr` en mode méta-sprite : la cartouche copie les tuiles de la
/// première frame du premier sprite (sprites 0 à k − 1) et place chacun à
/// l'origine de l'objet plus son décalage
/// ([`crate::asm::cpcplus_meta_example_cpr`]).
fn cpcplus_tiles_cpr(ctx: &ExportContext<'_>, mag: u8) -> Result<ExportOutput, FormatError> {
    let xm = sprite_hardware::profiles::cpcplus::x_magnification(ctx.mode.id).unwrap_or(1);
    let t = cpcplus_tiles(ctx)?;
    let f = scoped_frames(ctx.project, &ctx.sprites)
        .into_iter()
        .next()
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (x0, y0) = cpcplus_meta_origin(&t.first, xm);
    let positions: Vec<(u16, u16)> = t
        .first
        .iter()
        .map(|&(dx, dy)| (x0 + dx as u16, y0 + dy as u16))
        .collect();
    let (dn, pn) = (format!("{}.asp", ctx.base), format!("{}.pal", ctx.base));
    let program =
        crate::asm::cpcplus_meta_example_cpr(&dn, &pn, "exemple.cpr", 0x000, &positions, mag);
    let mut files = t.output.files;
    files.push(OutputFile {
        name: "exemple.asm".into(),
        bytes: program.into_bytes(),
    });
    Ok(ExportOutput {
        files,
        manifest: vec![tr!(
            "exemple.asm : sprite « {} », frame {} : {} tuile(s) = sprites 0 à {}, objet en ({x0}, {y0}) (X en pixels du mode 2, Y en lignes), registre d'agrandissement &{mag:02X}.",
            f.sprite.name,
            f.frame_index,
            positions.len(),
            positions.len().saturating_sub(1)
        )],
        records: Vec::new(),
    })
}

/// CPC Plus, Locomotive BASIC 1.1 : sprites de l'ASIC remplis par `POKE`
/// (ADR-062, [`crate::basic::cpcplus`]).
pub struct CpcPlusBasic;

impl Exporter for CpcPlusBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "cpcplus-basic"
    }
    fn name(&self) -> &'static str {
        t(
            "CPC Plus : programme Locomotive BASIC 1.1 (sprites de l'ASIC par POKE, sans code machine)",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC texte (.bas, CR LF) et disquette .dsk, à lancer depuis le BASIC 1.1 de la cartouche \
         système : MEMORY &3FFF (programme, variables et chaînes sous &4000), déverrouillage de l'ASIC (17 OUT \
         &BC00 lus en DATA), page des registres connectée par OUT &7F00,&B8 et retirée par OUT &7F00,&A0, \
         palette des sprites en &6422, motifs en &4000 + &100·n (un chiffre hexadécimal par pixel, somme de \
         contrôle par ligne). Toutes les frames de tous les sprites sont chargées dans les 16 sprites de l'ASIC \
         (une par tuile pour un méta-sprite) : s=sprite:f=frame:x=..:y=..:GOSUB affiche (positions &6000 + 8n, \
         agrandissement &6004 + 8n), GOSUB cache. Exemple : frames enchaînées et déplacement. Vérifié dans \
         cpcec -m3 avec la cartouche système (sprite-verify cpcplus-basic).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "cpc-plus"
            && sprite_hardware::profiles::cpcplus::magnification_register(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        CPCPLUS_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        cpcplus_basic_export(ctx)
    }
}

/// Options de l'export BASIC du CPC Plus (ni adresse ni tampons de fond :
/// pas de code machine, sprites matériels).
const CPCPLUS_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
];

/// Programme Locomotive BASIC des sprites de l'ASIC et disquette `.dsk`.
///
/// Chaque frame retenue de chaque sprite devient une tuile (mode simple) ou
/// ses tuiles 16×16 (méta-sprite, `decompose`), dans l'ordre des sprites de
/// l'ASIC ; les décalages des tuiles sont ceux de `cpcplus-asic` (X en
/// pixels du mode 2, Y en lignes). La palette est commune aux 16 sprites :
/// les sprites exportés doivent avoir les mêmes couleurs.
fn cpcplus_basic_export(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use crate::basic::cpcplus::{Example, Object, Params, Tile, program};
    let mag = sprite_hardware::profiles::cpcplus::magnification_register(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let xm = sprite_hardware::profiles::cpcplus::x_magnification(ctx.mode.id).unwrap_or(1);
    let composite = sprite_hardware::profiles::cpcplus::is_composite_mode(ctx.mode.id);
    let range = frame_range(ctx.options)?;
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let palette_codes = ColorContext::for_sprite(ctx.mode, ctx.project, first).codes;
    let mut objects = Vec::new();
    let mut manifest = Vec::new();
    let mut next = 0usize;
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        if codes
            .iter()
            .skip(1)
            .take(15)
            .ne(palette_codes.iter().skip(1).take(15))
        {
            return Err(FormatError::Unsupported(tr!(
                "sprites « {} » et « {} » : couleurs différentes ; les 16 sprites de l'ASIC partagent une seule palette",
                first.name,
                sprite.name
            )));
        }
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let mut object = Object { frames: Vec::new() };
        for f in &frames {
            let tiles = if composite {
                decompose_scoped(ctx, f)?
                    .iter()
                    .map(|l| {
                        Ok(Tile {
                            pixels: cpcplus::encode_sprite(&l.frame)?,
                            dx: (l.offset.x.max(0) as u32 * xm) as u16,
                            dy: l.offset.y.max(0) as u16,
                        })
                    })
                    .collect::<Result<Vec<_>, FormatError>>()?
            } else {
                vec![Tile {
                    pixels: cpcplus::encode_sprite(f.frame)?,
                    dx: 0,
                    dy: 0,
                }]
            };
            object.frames.push(tiles);
        }
        let used: usize = object.frames.iter().map(Vec::len).sum();
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{} pixels, {} frame(s), sprites {next} à {} de l'ASIC ({} par frame)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            object.frames.len(),
            next + used.saturating_sub(1),
            object
                .frames
                .iter()
                .map(|f| f.len().to_string())
                .collect::<Vec<_>>()
                .join("/")
        ));
        next += used;
        objects.push(object);
    }
    let example = if ctx.options.flag("exemple", true)? {
        let tiles = objects[0].frames.iter().flatten();
        let width = tiles
            .clone()
            .map(|t| u32::from(t.dx) + 16 * xm)
            .max()
            .unwrap_or(16 * xm);
        let height = tiles.map(|t| u32::from(t.dy) + 16).max().unwrap_or(16);
        Some(Example {
            width,
            height,
            fps: first.animations.first().map_or(8.0, |a| a.fps),
            x_mag: xm,
        })
    } else {
        None
    };
    let (start, step) = crate::basic::numbering(ctx.options, 65000)?;
    let title = format!(
        "{} - CPC Plus {}",
        crate::basic::ascii_text(&ctx.project.name),
        ctx.mode.id
    );
    let palette = cpcplus::encode_palette(&palette_codes);
    let g = program(&Params {
        objects: &objects,
        palette: &palette,
        magnification: mag,
        start,
        step,
        example,
        title: &title,
    })?;
    let ascii = crate::native::cpc_dsk::basic_ascii(&g.text);
    let dsk = crate::native::cpc_dsk::build(&[crate::native::cpc_dsk::DskFile {
        name: "SPRITES.BAS",
        bytes: &ascii,
    }])?;
    let bas_name = format!("{}.bas", ctx.base);
    manifest.insert(
        0,
        tr!(
            "{bas_name} : Locomotive BASIC 1.1 du CPC Plus (cartouche système), sans code machine ; {} sprite(s) de l'ASIC sur 16, registre d'agrandissement &{mag:02X} ; s=sprite:f=frame:x=..:y=..:GOSUB {} affiche (x en pixels du mode 2, y = ligne), s=..:GOSUB {} cache ; {} caractères (au plus {}).",
            g.sprites,
            g.show_line,
            g.hide_line,
            g.text.len(),
            crate::basic::cpcplus::MAX_PROGRAM_LEN
        ),
    );
    manifest.insert(
        1,
        tr!(
            "mémoire : MEMORY &3FFF garde programme, variables et chaînes sous &4000 ; OUT &7F00,&B8 (RMR2) connecte les registres de l'ASIC en &4000-&7FFF, OUT &7F00,&A0 les retire (les sous-programmes ne les connectent que le temps de leurs POKE)."
        ),
    );
    manifest.push(tr!(
        "{}.dsk : disquette au format DATA contenant SPRITES.BAS (ASCII) ; RUN\"SPRITES depuis le BASIC de la cartouche système (cpcec -m3 le lance seul).",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : MODE 1, fond noir, frames du premier sprite enchaînées, déplacement de gauche à droite et retour."
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: bas_name,
                bytes: ascii[..ascii.len() - 1].to_vec(),
            },
            OutputFile {
                name: format!("{}.dsk", ctx.base),
                bytes: dsk,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// DAI Personal Computer : modes graphiques du générateur graphique
// ---------------------------------------------------------------------------

/// Données d'un export DAI : fichiers `.dai`, registres (4 couleurs),
/// premier sprite (nom, largeur en champs, hauteur).
struct DaiData {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
    registers: [u8; 4],
}

fn dai_data(ctx: &ExportContext<'_>) -> Result<DaiData, FormatError> {
    let layout = sprite_hardware::profiles::dai::layout(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let mut out = ExportOutput::default();
    out.manifest.push(tr!(
        "Liste d'affichage : lignes de {} octets (octet de mode &{:02X}, contrôle de couleur, {} champs de 2 octets), lues à adresses décroissantes ; octet haut du champ i d'une ligne dont l'octet de mode est en L : L − 2 − 2i, octet bas : L − 3 − 2i.",
        layout.bytes_per_line(),
        layout.mode_byte(),
        layout.fields
    ));
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let fields = sprite.size.width / 8;
        let per_frame = (fields * sprite.size.height * 3) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(dai::encode_frame(
                f.frame,
                layout.sixteen,
                ctx.mode.transparency,
            )?);
        }
        let name = format!("{}_{}.dai", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} points, {fields} champ(s) par ligne, 3 octets par champ (masque, haut, bas), {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), fields, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    let mut registers = [0, 5, 10, 15];
    if !layout.sixteen
        && let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let regs = dai::encode_registers(&cc.codes);
        for (r, v) in registers.iter_mut().zip(&regs) {
            *r = *v;
        }
        let name = format!("{}.pal", ctx.base);
        out.manifest.push(tr!(
            "Registres de couleur (premier sprite) : {name}, numéros de couleur {:?} des registres 0 à 3 (octets de contrôle &C0 | n << 4 | couleur).",
            registers
        ));
        out.files.push(OutputFile {
            name,
            bytes: registers.to_vec(),
        });
    }
    Ok(DaiData {
        output: out,
        first,
        registers,
    })
}

// ---------------------------------------------------------------------------
// Picocomputer 6502 (RP6502) : sprites matériels des modes 4 et 5 du VGA
// ---------------------------------------------------------------------------

/// Disposition de la XRAM d'un export RP6502 : images (frames consécutives
/// de chaque sprite), palettes (mode 5, une par palette du projet
/// utilisée), puis le tableau des sprites, chacun à une adresse paire.
struct RpLayout {
    /// Images et palettes (le tableau n'y figure pas : le programme
    /// l'écrit).
    xram: Vec<u8>,
    setup: rp6502::RbSetup,
    sprites: Vec<rp6502::RbSprite>,
    /// Largeur (pixels) de l'objet — sprite simple ou méta-sprite entier —
    /// de chaque entrée du tableau.
    entry_widths: Vec<u32>,
    /// Méta-sprite : décalages des tuiles du **premier** objet par rapport à
    /// son coin supérieur gauche (entrées 0 à `group.len() − 1`) ; vide hors
    /// des modes de méta-sprites.
    group: Vec<(u16, u16)>,
    manifest: Vec<String>,
    records: Vec<(String, Vec<usize>)>,
}

/// Machines et modes du RP6502 : profondeur, mode personnalisé (les
/// méta-sprites, ADR-060, sont des tuiles du mode 5 personnalisé).
fn rp6502_mode(machine: &str, mode: &str) -> Option<(u32, bool)> {
    (machine == "rp6502")
        .then(|| sprite_hardware::profiles::rp6502::bits_per_pixel(mode))
        .flatten()
        .map(|bpp| {
            (
                bpp,
                mode.starts_with("hw-m5c-")
                    || sprite_hardware::profiles::rp6502::is_composite_mode(mode),
            )
        })
}

/// Une entrée du tableau des sprites RP6502 : sprite simple, ou tuile d'un
/// méta-sprite (`offset` = coin de la case de la tuile dans l'image).
struct RpEntry {
    pal: usize,
    w: u32,
    h: u32,
    base: usize,
    frame_size: usize,
    frames: usize,
    /// Rang de l'objet (sprite exporté) auquel appartient l'entrée.
    object: usize,
    offset: (u32, u32),
}

fn rp6502_layout(ctx: &ExportContext<'_>, xram_name: &str) -> Result<RpLayout, FormatError> {
    let (bpp, custom) = rp6502_mode(ctx.machine.id, ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let mode4 = bpp == 16;
    let bpp_code = bpp.trailing_zeros() as u8;
    let mut xram: Vec<u8> = Vec::new();
    let align = |x: &mut Vec<u8>| {
        if x.len() % 2 == 1 {
            x.push(0);
        }
    };
    let mut manifest = vec![tr!(
        "Mode {} du VGA{} : {}",
        if mode4 { 4 } else { 5 },
        if custom { t(" (personnalisé)") } else { "" },
        if mode4 {
            tr!(
                "un mot de 16 bits par pixel, petit-boutiste (rouge bits 0–4, alpha bit 5, vert 6–10, bleu 11–15), lignes de haut en bas"
            )
        } else {
            tr!(
                "{bpp} bit(s) par pixel, pixel de gauche dans les bits de poids fort, lignes alignées sur l'octet ; palette de {} mots de 16 bits par sprite, entrée 0 sans alpha (transparente)",
                1u32 << bpp
            )
        }
    )];
    let composite = sprite_hardware::profiles::rp6502::is_composite_mode(ctx.mode.id);
    if composite {
        manifest.push(tr!(
            "méta-sprites : chaque tuile (64×64 au plus, réduite au bord de l'image) est une entrée du tableau, placée à la position de l'objet + le coin de sa case ; une entrée suivante couvre les précédentes ; tuiles vides omises"
        ));
    }
    let mut infos: Vec<RpEntry> = Vec::new();
    let mut objects: Vec<(SpriteRef, u32, u32)> = Vec::new();
    let mut frame_starts = Vec::new();
    let mut first_size = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let (w, h) = (sprite.size.width, sprite.size.height);
        let frames = scoped_frames(ctx.project, &[sref]);
        if frames.is_empty() || frames.len() > 255 {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : {} frame(s), 1 à 255",
                sprite.name,
                frames.len()
            )));
        }
        // Mode 5 standard : taille commune au tableau (OPTIONS) ; le mode 4
        // porte log_size dans chaque entrée.
        if !custom && !mode4 {
            let first = *first_size.get_or_insert((w, h));
            if first != (w, h) {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » ({w}×{h}) : tous les sprites du mode ont la taille {}×{} (taille commune du tableau)",
                    sprite.name,
                    first.0,
                    first.1
                )));
            }
        }
        let object = objects.len();
        objects.push((sref, w, h));
        if composite {
            rp6502_tiles(
                ctx,
                &frames,
                bpp,
                object,
                &mut xram,
                &mut frame_starts,
                &mut infos,
                &mut manifest,
            )?;
            continue;
        }
        align(&mut xram);
        let base = xram.len();
        let mut frame_size = 0;
        for f in &frames {
            let bytes = if mode4 {
                rp6502::encode_direct(f.frame, ctx.mode.transparency)?
            } else {
                rp6502::encode_indexed(f.frame, bpp, ctx.mode.transparency)?
            };
            frame_size = bytes.len();
            frame_starts.push(xram.len());
            xram.extend(bytes);
        }
        manifest.push(tr!(
            "sprite « {} » : {w}×{h}, {} frame(s) de {frame_size} octets, image de la frame 0 en XRAM ${base:04X}",
            sprite.name,
            frames.len()
        ));
        manifest.extend(frame_index_lines(&frames, |_| frame_size));
        infos.push(RpEntry {
            pal: sprite.palette,
            w,
            h,
            base,
            frame_size,
            frames: frames.len(),
            object,
            offset: (0, 0),
        });
    }
    // Palettes (mode 5) : une par palette du projet utilisée.
    let mut palettes: Vec<(usize, usize)> = Vec::new();
    if !mode4 {
        for e in &infos {
            let pal = e.pal;
            if palettes.iter().any(|&(p, _)| p == pal) {
                continue;
            }
            let sref = objects[e.object].0;
            let sprite = ctx.project.sprite(sref)?;
            let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
            align(&mut xram);
            palettes.push((pal, xram.len()));
            manifest.push(tr!(
                "palette {pal} : {} mots en XRAM ${:04X}",
                1u32 << bpp,
                xram.len()
            ));
            xram.extend(rp6502::palette_words(&codes, bpp));
        }
    }
    align(&mut xram);
    let table = xram.len();
    let entry_size: u8 = if custom { 10 } else { 8 };
    let total = table + infos.len() * usize::from(entry_size);
    if total > 0x1_0000 || infos.len() > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s), {total} octets de XRAM (images, palettes et tableau) : la XRAM en a 65 536 (réduire frames, sprites ou taille)",
            infos.len()
        )));
    }
    let sizes: Vec<(u32, u32)> = objects.iter().map(|o| (o.1, o.2)).collect();
    let positions = rp6502::example_positions(&sizes, (320, 240));
    let mut sprites = Vec::new();
    for info in &infos {
        let &RpEntry {
            pal,
            w,
            h,
            base,
            frame_size,
            frames,
            object,
            offset,
        } = info;
        let (x0, y0) = positions[object];
        let (x, y) = (x0 + offset.0 as i16, y0 + offset.1 as i16);
        let palette_or_log = if mode4 {
            u16::from(w.trailing_zeros() as u8)
        } else {
            palettes
                .iter()
                .find(|&&(p, _)| p == pal)
                .map_or(0, |&(_, at)| at as u16)
        };
        sprites.push(rp6502::RbSprite {
            x,
            y,
            frame0: base as u16,
            palette_or_log,
            width_height: if custom {
                ((w / 4 - 1) | (h / 4 - 1) << 4) as u8
            } else {
                0
            },
            attributes: if custom { bpp_code } else { 0 },
            frame_size: frame_size as u16,
            frames: frames as u8,
        });
    }
    let (w0, _) = sizes[0];
    let options = if mode4 {
        0
    } else if custom {
        0x38
    } else {
        bpp_code | ((w0.trailing_zeros() - 3) as u8) << 3
    };
    let fps = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
        .and_then(|s| s.animations.first())
        .map_or(8.0, |a| a.fps);
    let delay = (60.0 / fps.max(0.25)).round().clamp(1.0, 255.0) as u8;
    let setup = rp6502::RbSetup {
        mode: if mode4 { 4 } else { 5 },
        options,
        entry_size,
        table: table as u16,
        delay,
    };
    manifest.push(tr!(
        "tableau des sprites (écrit par le programme) en XRAM ${table:04X} : {} entrée(s) de {entry_size} octets ; xreg 1, 0, $01, {}, ${options:02X}, ${table:04X}, {}, plan 0",
        infos.len(),
        setup.mode,
        infos.len()
    ));
    let entry_widths = infos.iter().map(|e| objects[e.object].1).collect();
    let group = if composite {
        infos
            .iter()
            .take_while(|e| e.object == 0)
            .map(|e| (e.offset.0 as u16, e.offset.1 as u16))
            .collect()
    } else {
        Vec::new()
    };
    Ok(RpLayout {
        xram,
        setup,
        sprites,
        entry_widths,
        group,
        manifest,
        records: vec![(xram_name.to_owned(), frame_starts)],
    })
}

/// Méta-sprite RP6502 (ADR-060) : décompose chaque frame en tuiles
/// (`sprite_hardware::compose::decompose`), puis range en XRAM, tuile par
/// tuile, les frames consécutives de chaque tuile (une entrée du tableau
/// par tuile, images à des adresses paires).
#[allow(clippy::too_many_arguments)] // état partagé de `rp6502_layout`
fn rp6502_tiles(
    ctx: &ExportContext<'_>,
    frames: &[ScopedFrame<'_>],
    bpp: u32,
    object: usize,
    xram: &mut Vec<u8>,
    frame_starts: &mut Vec<usize>,
    infos: &mut Vec<RpEntry>,
    manifest: &mut Vec<String>,
) -> Result<(), FormatError> {
    let Some(first) = frames.first() else {
        return Ok(());
    };
    let sprite = first.sprite;
    let decs: Vec<Vec<sprite_hardware::compose::LayerFrame>> = frames
        .iter()
        .map(|f| decompose_scoped(ctx, f))
        .collect::<Result<_, _>>()?;
    let tiles = decs[0].len();
    if decs.iter().any(|d| d.len() != tiles) {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : nombre de tuiles différent selon les frames",
            sprite.name
        )));
    }
    manifest.push(tr!(
        "sprite « {} » : {}×{}, {tiles} tuile(s) = {tiles} entrée(s) du tableau, {} frame(s)",
        sprite.name,
        sprite.size.width,
        sprite.size.height,
        frames.len()
    ));
    for r in 0..tiles {
        if xram.len() % 2 == 1 {
            xram.push(0);
        }
        let base = xram.len();
        let l0 = &decs[0][r];
        let (w, h) = (l0.frame.size().width, l0.frame.size().height);
        let mut frame_size = 0;
        for d in &decs {
            let bytes = rp6502::encode_indexed(&d[r].frame, bpp, ctx.mode.transparency)?;
            frame_size = bytes.len();
            frame_starts.push(xram.len());
            xram.extend(bytes);
        }
        let offset = (l0.offset.x.max(0) as u32, l0.offset.y.max(0) as u32);
        manifest.push(tr!(
            "  {} → entrée n+{r} : {w}×{h}, décalage ({}, {}), frame 0 en XRAM ${base:04X}, {frame_size} octets par frame",
            sprite_hardware::compose::layer_label(l0.kind, ""),
            offset.0,
            offset.1
        ));
        infos.push(RpEntry {
            pal: sprite.palette,
            w,
            h,
            base,
            frame_size,
            frames: frames.len(),
            object,
            offset,
        });
    }
    Ok(())
}

/// Données des sprites RP6502 en XRAM.
pub struct RpXram;

impl Exporter for RpXram {
    fn id(&self) -> &'static str {
        "rp6502-xram"
    }
    fn name(&self) -> &'static str {
        t("Picocomputer 6502 : images et palettes des sprites matériels en XRAM (modes 4 et 5)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Image XRAM (.xram, à charger en $10000) : frames consécutives de chaque sprite, chacune à une adresse paire, \
         puis les palettes du mode 5 ; carte des adresses dans le manifeste. Mode 5 : 1, 2, 4 ou 8 bits par \
         pixel, pixel de gauche dans les bits de poids fort, lignes alignées sur l'octet ; palette de 2^bpp mots \
         16 bits petit-boutistes (rouge bits 0–4, alpha bit 5, vert 6–10, bleu 11–15), entrée 0 sans alpha. \
         Mode 4 : un mot 16 bits par pixel, alpha = masque. Vérifié dans RP6502-EMU v0.44 (sprite-verify rp6502).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        rp6502_mode(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let name = format!("{}.xram", ctx.base);
        let l = rp6502_layout(ctx, &name)?;
        let mut manifest = vec![tr!(
            "{name} : {} octets à charger en XRAM $0000 (adresse ROM $10000 ; « rp6502.py create … -a 0x10000 {name} »)",
            l.xram.len()
        )];
        manifest.extend(l.manifest);
        Ok(ExportOutput {
            files: vec![OutputFile {
                name,
                bytes: l.xram,
            }],
            manifest,
            records: l.records,
        })
    }
}

/// Programme 65C02 d'exemple RP6502 (ca65) et ROM `.rp6502`.
pub struct RpAsm;

impl Exporter for RpAsm {
    fn id(&self) -> &'static str {
        "rp6502-asm"
    }
    fn name(&self) -> &'static str {
        t(
            "Picocomputer 6502 : programme 65C02 (ca65) des sprites matériels + ROM .rp6502 prête à lancer",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.s (ca65 --cpu 65C02, chargé en $0200) : canevas 320×240 (xreg 1, 0, $00), tableau des sprites \
         écrit en XRAM par le portail 0 (RW0, ADDR0, STEP0), xreg du mode 4 ou 5 (OPTIONS, tableau, nombre, plan \
         0), puis frame suivante de chaque sprite à chaque échéance de VSYNC ; paramètres en fin de source. \
         exemple.cfg (ld65), xram.bin (images et palettes pour $10000) et exemple.rp6502 (ROM écrite par \
         l'éditeur : code, XRAM préchargée, vecteur RESET), lancée par RP6502-EMU ou par le Picocomputer. \
         Vérifié dans RP6502-EMU v0.44 (sprite-verify rp6502).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        rp6502_mode(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let l = rp6502_layout(ctx, "xram.bin")?;
        let params = rp6502::example_params(&l.setup, &l.sprites)?;
        let mut source = rp6502::RB_SOURCE.to_owned();
        for chunk in params.chunks(16) {
            let bytes: Vec<String> = chunk.iter().map(|b| format!("${b:02X}")).collect();
            source.push_str(&format!("        .byte {}\n", bytes.join(",")));
        }
        let rom = rp6502::example_rom(&l.setup, &l.sprites, &l.xram)?;
        let mut manifest = vec![
            tr!(
                "exemple.rp6502 : ROM prête (programme en $0200, {} octets de XRAM préchargés, vecteur RESET) ; « rp6502-emu exemple.rp6502 », ou copie sur la clé USB du Picocomputer puis LOAD.",
                l.xram.len()
            ),
            tr!(
                "exemple.s, exemple.cfg : « ca65 --cpu 65C02 exemple.s && ld65 -C exemple.cfg -o exemple.bin exemple.o », puis « rp6502.py create -a 0x0200 -r 0x0200 -o exemple.rp6502 exemple.bin -a 0x10000 xram.bin » (outil du SDK officiel)."
            ),
            tr!(
                "animation : frame suivante toutes les {} images (60 Hz), positions de gauche à droite depuis (8, 8).",
                l.setup.delay
            ),
        ];
        manifest.extend(l.manifest);
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: source.into_bytes(),
                },
                OutputFile {
                    name: "exemple.cfg".into(),
                    bytes: rp6502::RB_CFG.as_bytes().to_vec(),
                },
                OutputFile {
                    name: "xram.bin".into(),
                    bytes: l.xram,
                },
                OutputFile {
                    name: "exemple.rp6502".into(),
                    bytes: rom,
                },
            ],
            manifest,
            records: l.records,
        })
    }
}

/// RP6502, Microsoft BASIC : sprites matériels pilotés par `POKE`.
pub struct RpBasic;

impl Exporter for RpBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "rp6502-basic"
    }
    fn name(&self) -> &'static str {
        t(
            "Picocomputer 6502 : programme Microsoft BASIC (sprites matériels par POKE, sans code machine)",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme Microsoft BASIC (picocomputer/msbasic) texte (.bas, majuscules) : chargeur des DATA (somme de \
         contrôle par ligne) qui remplit la XRAM par le portail 0 (POKE 65510/65511 adresse, 65509 pas, 65508 \
         octet) avec les images, les palettes et le tableau des sprites ; xreg du canevas 320×240 et du mode 4 ou \
         5 par POKE 65516 (XSTACK), POKE 65519,1 (OP) et WAIT 65522,128,128 (BUSY) ; sous-programmes position \
         (N, X, Y) et image (N, F). Exemple : frames animées, premier sprite déplacé au rythme de VSYNC (WAIT \
         65507). Chargement : LOAD ou RUN \"fichier\". Vérifié dans RP6502-EMU v0.44 avec basic.rp6502 v0.1 \
         (sprite-verify rp6502-basic).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        rp6502_mode(machine, mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        RP_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::rp6502::{Example, Params, program};
        if ctx.options.get("frames").is_some() {
            return Err(FormatError::Unsupported(tr!(
                "option frames : non prise en charge par rp6502-basic (toutes les frames sont exportées)"
            )));
        }
        let l = rp6502_layout(ctx, "xram")?;
        let (start, step) = crate::basic::numbering(ctx.options, crate::basic::rp6502::MAX_LINE)?;
        let title = format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            crate::basic::basic_ascii(t(ctx.machine.name))
        );
        let g = program(&Params {
            setup: l.setup,
            sprites: &l.sprites,
            widths: &l.entry_widths,
            group: &l.group,
            xram: &l.xram,
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            example: ctx.options.flag("exemple", true)?.then_some(Example {
                delay: l.setup.delay,
            }),
            title: &title,
        })?;
        let mut manifest = vec![
            tr!(
                "{}.bas : Microsoft BASIC du Picocomputer (basic.rp6502) ; {} octets chargés en XRAM (images, palettes, tableau) ; N=sprite:X=..:Y=..:GOSUB {} (position) ; N=sprite:F=frame:GOSUB {} (image) ; DATA en {} ({} caractères, {} en {}).",
                ctx.base,
                g.xram_len,
                g.pos_line,
                g.img_line,
                g.data.label(),
                g.text.len(),
                g.other_len,
                match g.data {
                    crate::basic::DataFormat::Hex => t("décimal"),
                    crate::basic::DataFormat::Decimal => t("hexadécimal"),
                }
            ),
            tr!(
                "chargement : copier le .bas sur la clé USB, lancer le BASIC (INSTALL ou LOAD de basic.rp6502), puis RUN \"fichier.bas\" (ou LOAD puis RUN) ; dans l'émulateur : rp6502-emu basic.rp6502 --install fichier.bas, puis RUN \":fichier.bas\"."
            ),
        ];
        if let Some(line) = g.example_line {
            manifest.push(if l.group.len() > 1 {
                tr!(
                    "exemple à partir de la ligne {line} : frames enchaînées toutes les {} images (VSYNC), premier méta-sprite déplacé horizontalement (ses {} tuiles, entrées 0 à {}, décalages U(), O() en DATA).",
                    l.setup.delay,
                    l.group.len(),
                    l.group.len() - 1
                )
            } else {
                tr!(
                    "exemple à partir de la ligne {line} : frames enchaînées toutes les {} images (VSYNC), premier sprite déplacé horizontalement.",
                    l.setup.delay
                )
            });
        }
        manifest.extend(l.manifest);
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: g.text.into_bytes(),
            }],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export BASIC du RP6502 (sans tampons de fond : sprites
/// matériels).
const RP_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus compacte)"),
    },
];

/// DAI, BASIC V1.1 : `CALLM` et paramètres par `POKE`.
pub struct DaiBasic;

impl Exporter for DaiBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "dai-basic"
    }
    fn name(&self) -> &'static str {
        t("DAI : programme BASIC V1.1 (routine en DATA, CALLM)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC V1.1 texte (.bas, majuscules, lignes d'au plus 100 caractères) à saisir : MODE 1 à 6 \
         (impair : 16 couleurs ; 88, 176 ou 352 points sur 65, 130 ou 256 lignes), COLORG en 4 couleurs, \
         contrôle de la mémoire, chargeur des DATA (somme de contrôle par ligne) qui copie la table, les \
         frames dai-linear et le préambule da (8080) avec les routines de dai-asm, juste sous la mémoire \
         d'écran du mode ; POKE B+6 sprite, B+7/B+8 x en points (fort, faible), B+9 y, B+10 frame, B+11 \
         tampon de fond (255 : aucun), puis CALLM B ; CALLM B+3 restaure le fond. Pas de mode 528 points \
         (aucun MODE graphique du BASIC). Vérifié dans MAME 0.264 (dai) : sprite-verify dai-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "dai"
            && sprite_hardware::profiles::dai::layout(mode)
                .and_then(|l| crate::basic::dai::Resolution::from_fields(l.fields))
                .is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        dai_basic_export(ctx)
    }
}

/// Programme BASIC V1.1 du DAI.
fn dai_basic_export(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use crate::basic::dai::{Example, Params, Resolution, SpriteData, program};
    let layout = sprite_hardware::profiles::dai::layout(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let res = Resolution::from_fields(layout.fields).ok_or_else(|| {
        FormatError::Unsupported(tr!(
            "{} : aucun MODE graphique du BASIC en {} points",
            ctx.mode.id,
            8 * layout.fields
        ))
    })?;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        if sprite.size.width / 8 > res.fields() || sprite.size.height > res.lines() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » ({}×{}) plus grand que l'image du BASIC en MODE {} ({}×{})",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                res.mode_number(layout.sixteen),
                8 * res.fields(),
                res.lines()
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| dai::encode_frame(f.frame, layout.sixteen, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {} champ(s) de 8 points, {} frame(s), {} octets par frame (masque, haut, bas)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            sprite.size.width / 8,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            fields: too_big(sprite.size.width / 8)?,
            height: too_big(sprite.size.height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let mut registers = [0, 5, 10, 15];
    if !layout.sixteen {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, first);
        for (r, v) in registers.iter_mut().zip(dai::encode_registers(&cc.codes)) {
            *r = v;
        }
    }
    let (start, step) = crate::basic::numbering(ctx.options, crate::basic::dai::MAX_LINE)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!(
        "{} - {}",
        crate::basic::ascii_text(&ctx.project.name),
        crate::basic::basic_ascii(t(ctx.machine.name))
    );
    let g = program(&Params {
        res,
        sixteen: layout.sixteen,
        registers,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    let mode = res.mode_number(layout.sixteen);
    manifest.insert(
        0,
        tr!(
            "{}.bas : BASIC V1.1, MODE {mode}{} ({} × {} points) ; bloc de {} octets de {} à {} (préambule B = {}, sous la mémoire d'écran) ; POKE B+6 sprite, B+7/B+8 x (fort, faible), B+9 y, B+10 frame, B+11 tampon (255 : aucun), puis CALLM B ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            if layout.sixteen {
                String::new()
            } else {
                tr!(" et COLORG {registers:?}")
            },
            8 * res.fields(),
            res.lines(),
            g.blob_len,
            g.slots_at.map_or(g.table_at, |(at, _)| at),
            res.block_end() - 1,
            g.base,
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en {at} ; POKE B+11,tampon avant CALLM B sauve le fond puis affiche, POKE B+11,tampon : CALLM B+3 le restaure."
        ));
    }
    manifest.push(
        tr!("chargement : taper le texte au clavier du DAI (BASIC V1.1 au démarrage), puis RUN ; la saisie perd les touches frappées pendant que le BASIC range une ligne (attendre après chaque retour chariot si le texte est collé)."),
    );
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées{}.",
            if g.slots_at.is_some() {
                t(" ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t(", image effacée par MODE")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.bas", ctx.base),
            bytes: g.text.into_bytes(),
        }],
        manifest,
        records: Vec::new(),
    })
}

/// Sprites logiciels DAI (modes graphiques 4 et 16 couleurs).
pub struct DaiLinear;

impl Exporter for DaiLinear {
    fn id(&self) -> &'static str {
        "dai-linear"
    }
    fn name(&self) -> &'static str {
        t("DAI : sprite logiciel masqué par champs de 8 points (générateur graphique)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes de haut en bas ; par champ de 8 points, 3 octets : masque (bit 7−k à 1 = point k \
         transparent), octet haut, octet bas ; écran : haut = (haut AND masque) OR donnée, bas de même. \
         4 couleurs : point k = bit 7−k, octet haut = bit 1 de l'index de registre, octet bas = bit 0. \
         16 couleurs : octet haut = motif (1 = avant-plan), octet bas = avant-plan (bits 7–4) et fond \
         (bits 3–0) ; avant-plan = couleur du premier point du champ ; champ entièrement opaque ou \
         transparent. Dans la liste d'affichage (adresses décroissantes), octet haut du champ i en \
         L − 2 − 2i, octet bas en L − 3 − 2i, L = adresse de l'octet de mode de la ligne. Fichier .pal \
         (4 couleurs) : numéros de couleur des registres 0 à 3. Vérifié dans MAME 0.264 (dai, sprite-verify dai).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "dai" && sprite_hardware::profiles::dai::layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(dai_data(ctx)?.output)
    }
}

/// Routine 8080 et programme d'exemple DAI.
pub struct DaiAsm;

impl Exporter for DaiAsm {
    fn id(&self) -> &'static str {
        "dai-asm"
    }
    fn name(&self) -> &'static str {
        t("DAI : routine 8080 d'affichage masqué (sjasmplus --i8080) + programme d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "dai_draw.asm (propre au mode : constantes DAI_OCTETS_LIGNE et DAI_HAUT) : routines \
         dai_draw_masked (DE = données dai-linear d'une frame, HL = octet haut du premier champ, B = hauteur, \
         C = largeur en champs ; détruit AF, BC, DE, HL) et dai_scr_addr (DE = ligne, C = champ → HL ; \
         détruit AF). CPU Intel 8080. Positionnement au champ près (8 points). exemple.asm → exemple.bin \
         (binaire brut chargé et lancé en &1000) : liste d'affichage depuis &BFFF (registres, image, \
         bourrage), première frame affichée ; ne rend pas la main au BASIC. Vérifié dans MAME 0.264 \
         (dai, sprite-verify dai).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "dai" && sprite_hardware::profiles::dai::layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let layout = sprite_hardware::profiles::dai::layout(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let data = dai_data(ctx)?;
        let mut out = data.output;
        let top = crate::asm::dai_image_top();
        out.files.insert(
            0,
            OutputFile {
                name: "dai_draw.asm".into(),
                bytes: crate::asm::dai_draw_routine(layout.bytes_per_line(), top).into_bytes(),
            },
        );
        out.manifest.push(tr!(
            "dai_draw.asm : routines dai_draw_masked et dai_scr_addr (DAI_OCTETS_LIGNE = {}, DAI_HAUT = &{top:04X}).",
            layout.bytes_per_line()
        ));
        if let Some((name, fields, h)) = data.first {
            let frame_len = (3 * fields * h) as usize;
            if h > 255 {
                out.manifest.push(tr!(
                    "Pas de programme d'exemple : la routine compte les lignes sur 8 bits (au plus 255) et le sprite en a {h}."
                ));
                return Ok(out);
            }
            if frame_len > crate::asm::DAI_BIN_FRAME_MAX {
                out.manifest.push(tr!(
                    "Pas de programme d'exemple : la première frame ({frame_len} octets) ne tient pas dans la banque A avec le programme (au plus {} octets).",
                    crate::asm::DAI_BIN_FRAME_MAX
                ));
                return Ok(out);
            }
            let program = crate::asm::dai_example_bin(&crate::asm::DaiExample {
                data: &name,
                bin: "exemple.bin",
                line_fields: layout.fields,
                lines: layout.lines,
                mode_byte: layout.mode_byte(),
                registers: data.registers,
                fill: (0x00, 0x00),
                fields: fields as u8,
                height: h as u8,
                positions: &[(layout.lines as u16 / 3, (layout.fields / 3) as u8)],
            });
            out.files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            out.manifest.push(tr!(
                "exemple.asm → exemple.bin (sjasmplus --i8080, code pour &1000) : première frame en ligne {}, champ {} ; fond au champ nul.",
                layout.lines / 3,
                layout.fields / 3
            ));
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Apple //e : haute résolution
// ---------------------------------------------------------------------------

/// Données d'un export haute résolution Apple //e : fichiers `.a2h`,
/// premier sprite (nom, largeur en octets, hauteur).
struct A2Data {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
}

fn a2_data(ctx: &ExportContext<'_>) -> Result<A2Data, FormatError> {
    if ctx.mode.id != "sw-hgr" {
        return Err(FormatError::Unsupported(ctx.mode.id.into()));
    }
    let mut out = ExportOutput::default();
    out.manifest.push(
        tr!("Écran : haute résolution page 1 ($2000–$3FFF), 40 octets par ligne, adresse de la ligne y = $2000 + (y mod 8) × $400 + ((y / 8) mod 8) × $80 + (y / 64) × 40 ; 7 points logiques = 2 octets ; colonne d'octet paire pour garder les couleurs."),
    );
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let wb = 2 * sprite.size.width / 7;
        let per_frame = (2 * wb * sprite.size.height) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(apple2::encode_frame(
                f.frame,
                &codes,
                ctx.mode.transparency,
            )?);
        }
        let name = format!("{}_{}.a2h", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} points logiques, {wb} octet(s) par ligne, par ligne {wb} masques puis {wb} données, {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), wb, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    Ok(A2Data { output: out, first })
}

/// Sprites logiciels de l'Apple //e (haute résolution).
pub struct A2Hgr;

impl Exporter for A2Hgr {
    fn id(&self) -> &'static str {
        "a2-hgr"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : sprite logiciel masqué en haute résolution (6 couleurs)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame et par ligne : les n octets de masque (bit à 1 = écran conservé) puis les n octets de données \
         (n = 2 × largeur / 7) ; écran = (écran AND masque) OR données. Point logique x = points de l'écran 2x \
         et 2x + 1 (bit d mod 7 de l'octet d / 7, bit 0 = gauche) : noir 00, blanc 11, violet/bleu = point pair, \
         vert/orange = point impair ; bit 7 = 1 pour bleu/orange, 0 pour violet/vert, conservé de l'écran si \
         l'octet ne porte que du noir ou du blanc. Page 1 en $2000, lignes entrelacées. Vérifié dans MAME 0.264 (apple2e, sprite-verify apple2).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "apple2e" && mode == "sw-hgr"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(a2_data(ctx)?.output)
    }
}

/// Routine 6502 et programme d'exemple de l'Apple //e.
pub struct A2Asm;

impl Exporter for A2Asm {
    fn id(&self) -> &'static str {
        "a2-asm"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : routine 6502 d'affichage masqué (vasm) + programme d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "a2_draw.s : routine a2_draw_masked ($F0/$F1 = données, $F2 = ligne, $F3 = colonne d'octet paire, $F4 = \
         largeur en octets, $F5 = hauteur ; détruit A, X, Y, $F0–$FB) et table des 192 adresses de ligne, \
         vasm6502_oldstyle. Positionnement à 2 octets près (7 points logiques). exemple.s : vasm6502_oldstyle \
         -Fbin -o exemple.bin exemple.s (binaire brut pour $6000, 6000G ou CALL 24576) : fond, haute résolution \
         page 1 plein écran (80STORE, 80 colonnes et double haute résolution coupés), première frame, boucle. \
         Basse résolution (LGR, DLGR) : a2_lores.s, routine a2_lores_draw ($F0/$F1 = données, $F2 = rangée de \
         texte, $F3 = colonne, $F4 = largeur en octets, $F5 = hauteur en rangées, $F6 = 0 LGR ou 1 DLGR ; plan \
         auxiliaire par 80STORE + PAGE2) et exemple.s du même principe. Double haute résolution : a2_dhgr.s, \
         routine a2_dhgr_draw ($F2 = ligne, $F3 = colonne paire, $F4 = largeur en colonnes, $F5 = hauteur ; plan \
         auxiliaire par 80STORE + HIRES + PAGE2) et exemple.s (80 colonnes, AN3 coupé). \
         Vérifié dans MAME 0.264 (apple2e).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        A2Hgr.supports(machine, mode)
            || A2Lores.supports(machine, mode)
            || A2Dhgr.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        match ctx.mode.id {
            "sw-dhgr" => return a2_dhgr_asm(ctx),
            "sw-lgr" | "sw-dlgr" => return a2_lores_asm(ctx),
            _ => {}
        }
        let data = a2_data(ctx)?;
        let mut out = data.output;
        out.files.insert(
            0,
            OutputFile {
                name: "a2_draw.s".into(),
                bytes: crate::asm::a2_draw_routine().into_bytes(),
            },
        );
        out.manifest.push(tr!(
            "a2_draw.s : routine a2_draw_masked et table des lignes."
        ));
        if let Some((name, wb, h)) = data.first {
            let frame_len = (2 * wb * h) as usize;
            if frame_len > crate::asm::A2_BIN_FRAME_MAX {
                out.manifest.push(tr!(
                    "Pas de programme d'exemple : la première frame ({frame_len} octets) dépasse {} octets.",
                    crate::asm::A2_BIN_FRAME_MAX
                ));
                return Ok(out);
            }
            // Ligne 80, colonne d'octet 10 (paire), ramenées dans l'écran.
            let (y, col) = (80.min(192 - h), 10.min((40 - wb) & !1));
            let example = crate::asm::A2Example {
                data: &name,
                fill: (0x00, 0x00),
                width_bytes: wb as u8,
                height: h as u8,
                positions: &[(y as u8, col as u8)],
            };
            out.files.push(OutputFile {
                name: "exemple.s".into(),
                bytes: crate::asm::a2_example(&example).into_bytes(),
            });
            out.manifest.push(tr!(
                "exemple.s → exemple.bin (binaire brut pour $6000) : première frame en ligne {y}, octet {col} ; fond noir."
            ));
        }
        Ok(out)
    }
}

/// Premier sprite d'un export : nom du fichier, largeur en octets,
/// hauteur (en lignes ou en rangées selon le format).
type FirstSprite = Option<(String, u32, u32)>;

/// Données d'un export basse résolution Apple //e : fichiers `.a2l`,
/// premier sprite (nom, largeur en octets, hauteur en rangées), double
/// basse résolution.
fn a2_lores_data(
    ctx: &ExportContext<'_>,
) -> Result<(ExportOutput, FirstSprite, bool), FormatError> {
    let double = match ctx.mode.id {
        "sw-lgr" => false,
        "sw-dlgr" => true,
        _ => return Err(FormatError::Unsupported(ctx.mode.id.into())),
    };
    let mut out = ExportOutput::default();
    out.manifest.push(tr!(
        "Écran : page texte 1 ($0400–$07FF), rangée r en $0400 + (r mod 8) × $80 + (r / 8) × 40 ; un octet = 2 blocs (quartet faible en haut){}.",
        if double {
            t(" ; DLGR : par colonne, octet de la mémoire auxiliaire (gauche, couleur tournée d'un bit vers la droite) puis principale")
        } else {
            ""
        }
    ));
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let wb = if double {
            sprite.size.width / 2
        } else {
            sprite.size.width
        };
        let rows = sprite.size.height.div_ceil(2);
        let per_frame = (2 * wb * rows * if double { 2 } else { 1 }) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(apple2::encode_lores(
                f.frame,
                double,
                ctx.mode.transparency,
            )?);
        }
        let name = format!("{}_{}.a2l", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} blocs, {wb} octet(s) par rangée, {rows} rangée(s) de texte, {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), wb, rows));
        }
        out.files.push(OutputFile { name, bytes });
    }
    Ok((out, first, double))
}

/// Export `a2-asm` des modes basse résolution : données, routine et
/// programme d'exemple.
fn a2_lores_asm(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    let (mut out, first, double) = a2_lores_data(ctx)?;
    out.files.insert(
        0,
        OutputFile {
            name: "a2_lores.s".into(),
            bytes: crate::asm::a2_lores_routine().into_bytes(),
        },
    );
    out.manifest.push(tr!(
        "a2_lores.s : routine a2_lores_draw et table des rangées de texte."
    ));
    if let Some((name, wb, rows)) = first {
        let example = crate::asm::A2LoresExample {
            data: &name,
            double,
            fill: (0x00, 0x00),
            width_bytes: wb as u8,
            rows: rows as u8,
            positions: &[(10.min(24 - rows) as u8, 10.min(40 - wb) as u8)],
        };
        let (r, c) = example.positions[0];
        out.files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: crate::asm::a2_lores_example(&example).into_bytes(),
        });
        out.manifest.push(tr!(
            "exemple.s → exemple.bin (binaire brut pour $6000) : première frame en rangée {r}, colonne {c} ; fond noir."
        ));
    }
    Ok(out)
}

/// Données d'un export double haute résolution Apple //e : fichiers
/// `.a2d`, premier sprite (nom, largeur en colonnes, hauteur).
fn a2_dhgr_data(ctx: &ExportContext<'_>) -> Result<(ExportOutput, FirstSprite), FormatError> {
    if ctx.mode.id != "sw-dhgr" {
        return Err(FormatError::Unsupported(ctx.mode.id.into()));
    }
    let mut out = ExportOutput::default();
    out.manifest.push(
        tr!("Écran : double haute résolution page 1 ($2000–$3FFF des mémoires auxiliaire et principale), lignes entrelacées comme en haute résolution ; par colonne, octet auxiliaire (points 0–6) puis principal (points 7–13) ; point logique = 4 points (motif = couleur tournée d'un bit vers la droite) ; 7 points logiques = 2 colonnes, colonne paire."),
    );
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let cols = 2 * sprite.size.width / 7;
        let per_frame = (4 * cols * sprite.size.height) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(apple2::encode_dhgr(f.frame, ctx.mode.transparency)?);
        }
        let name = format!("{}_{}.a2d", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} points logiques, {cols} colonne(s), par ligne {cols} masques et données auxiliaires puis principaux, {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), cols, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    Ok((out, first))
}

/// Export `a2-asm` de la double haute résolution : données, routine et
/// programme d'exemple.
fn a2_dhgr_asm(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    let (mut out, first) = a2_dhgr_data(ctx)?;
    out.files.insert(
        0,
        OutputFile {
            name: "a2_dhgr.s".into(),
            bytes: crate::asm::a2_dhgr_routine().into_bytes(),
        },
    );
    out.manifest
        .push(tr!("a2_dhgr.s : routine a2_dhgr_draw et table des lignes."));
    if let Some((name, cols, h)) = first {
        let frame_len = (4 * cols * h) as usize;
        if frame_len > crate::asm::A2_BIN_FRAME_MAX {
            out.manifest.push(tr!(
                "Pas de programme d'exemple : la première frame ({frame_len} octets) dépasse {} octets.",
                crate::asm::A2_BIN_FRAME_MAX
            ));
            return Ok(out);
        }
        let (y, col) = (80.min(192 - h), 10.min((40 - cols) & !1));
        let example = crate::asm::A2DhgrExample {
            data: &name,
            fill: (0x00, 0x00),
            columns: cols as u8,
            height: h as u8,
            positions: &[(y as u8, col as u8)],
        };
        out.files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: crate::asm::a2_dhgr_example(&example).into_bytes(),
        });
        out.manifest.push(tr!(
            "exemple.s → exemple.bin (binaire brut pour $6000) : première frame en ligne {y}, colonne {col} ; fond noir."
        ));
    }
    Ok(out)
}

/// Sprites logiciels de l'Apple //e en double haute résolution.
pub struct A2Dhgr;

impl Exporter for A2Dhgr {
    fn id(&self) -> &'static str {
        "a2-dhgr"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : sprite logiciel masqué en double haute résolution (16 couleurs)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame et par ligne : n masques (bit à 1 = écran conservé, bit 7 toujours conservé) et n données de \
         la mémoire auxiliaire, puis n masques et n données de la mémoire principale (n = 2 × largeur / 7 \
         colonnes). Point logique x = points de l'écran 4x à 4x + 3, bit k du motif (couleur tournée d'un bit \
         vers la droite) = point 4x + k ; point d dans la colonne d / 14, octet auxiliaire (points 0–6) puis \
         principal (7–13). Page 1 en $2000 des deux mémoires, lignes entrelacées.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "apple2e" && mode == "sw-dhgr"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(a2_dhgr_data(ctx)?.0)
    }
}

/// Sprites logiciels de l'Apple //e en basse et double basse résolution.
pub struct A2Lores;

impl Exporter for A2Lores {
    fn id(&self) -> &'static str {
        "a2-lores"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : sprite logiciel masqué en basse ou double basse résolution (16 couleurs)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame et par rangée de texte (2 lignes de blocs) : LGR, les n octets de masque (quartet $F = bloc \
         transparent) puis les n octets de données ; DLGR, n masques et n données de la mémoire auxiliaire (blocs \
         pairs, couleur tournée d'un bit vers la droite) puis n masques et n données de la mémoire principale. \
         Quartet faible = bloc du haut. Page texte 1 en $0400, rangées entrelacées. Vérifié dans MAME 0.264 (apple2e, sprite-verify apple2).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "apple2e" && matches!(mode, "sw-lgr" | "sw-dlgr")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(a2_lores_data(ctx)?.0)
    }
}

// ---------------------------------------------------------------------------
// Apple IIGS : super haute résolution 320×200
// ---------------------------------------------------------------------------

/// Données d'un export IIGS : fichiers `.gss` masqués, palette `.pal`,
/// premier sprite (nom, largeur en octets, hauteur).
struct GsData {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
    palette: String,
    /// Palette par ligne (`sw-shr320-scb`).
    scb: bool,
}

fn gs_data(ctx: &ExportContext<'_>) -> Result<GsData, FormatError> {
    sprite_hardware::profiles::apple2gs::pixels_per_byte(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    // Palette par ligne, remplissage ou mode 640 : un octet de SCB par ligne.
    let fill = ctx.mode.fill_mode();
    let ppb = sprite_hardware::profiles::apple2gs::pixels_per_byte(ctx.mode.id).unwrap_or(2);
    let shr640 = ppb == 4;
    let scb = ctx.mode.line_palette().is_some() || fill || shr640;
    let mut out = ExportOutput::default();
    out.manifest.push(if shr640 {
        tr!("Écran : super haute résolution en $E1:2000, 160 octets par ligne, mode 640 : 4 points par octet (bits 7–6 = gauche), adresse = $E1:2000 + 160 × y + x / 4 ; NEWVIDEO ($C029) = $C1 à écrire avant l'image ; SCB ($E1:9D00 + ligne) = $80 (mode 640, palette 0) sur les lignes du sprite ; point de la colonne x : entrée = sous-palette de x mod 4 (8, 12, 0, 4 selon la documentation d'Apple ; MAME 0.264 emploie 0, 4, 8, 12) + valeur 2 bits ; le SCB vaut pour toute la ligne : le décor de ces lignes passe aussi en mode 640.")
    } else if fill {
        tr!("Écran : super haute résolution en $E1:2000, 160 octets par ligne, adresse = $E1:2000 + 160 × y + x / 2 ; NEWVIDEO ($C029) = $C1 à écrire avant l'image ; mode remplissage : SCB ($E1:9D00 + ligne) = $20 (remplissage, palette 0) sur les lignes du sprite, un point d'index 0 affiche la couleur du point de gauche ; le SCB vaut pour toute la ligne : les points 0 du décor de ces lignes répètent aussi leur voisin.")
    } else if scb {
        tr!("Écran : super haute résolution en $E1:2000, 160 octets par ligne, adresse = $E1:2000 + 160 × y + x / 2 ; NEWVIDEO ($C029) = $C1 à écrire avant l'image ; une palette par ligne : SCB ($E1:9D00 + ligne) = numéro de palette (mode 320, sans remplissage), 16 palettes en $E1:9E00 ; le SCB vaut pour toute la ligne : le décor des lignes du sprite prend sa palette.")
    } else {
        tr!("Écran : super haute résolution en $E1:2000, 160 octets par ligne, adresse = $E1:2000 + 160 × y + x / 2 ; NEWVIDEO ($C029) = $C1 à écrire avant l'image ; SCB ($E1:9D00) à 0 (palette 0, mode 320).")
    });
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let wb = sprite.size.width / ppb;
        let per_frame = ((2 * wb + u32::from(scb)) * sprite.size.height) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(if shr640 {
                let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
                apple2gs::encode_frame_640(f.frame, ctx.mode.transparency, &codes)?
            } else if fill {
                apple2gs::encode_frame_fill(f.frame, ctx.mode.transparency)?
            } else if scb {
                apple2gs::encode_frame_scb(f.frame, ctx.mode.transparency)?
            } else {
                apple2gs::encode_frame(f.frame, ctx.mode.transparency)?
            });
        }
        let ext = if scb { "gsc" } else { "gss" };
        let name = format!("{}_{}.{ext}", ctx.base, sanitize(&sprite.name));
        out.manifest.push(if scb {
            tr!(
                "{name} : {}×{} points, {wb} octet(s) par ligne ; par ligne, octet de palette ($FF = ligne vide) puis (masque, données) par octet ; {per_frame} octets par frame",
                sprite.size.width, sprite.size.height
            )
        } else {
            tr!(
                "{name} : {}×{} points, {wb} octet(s) par ligne, (masque, données) par octet, {per_frame} octets par frame",
                sprite.size.width, sprite.size.height
            )
        });
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), wb, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    let codes = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
        .map(|sprite| ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes)
        .unwrap_or_default();
    let palette = format!("{}.pal", ctx.base);
    out.files.push(OutputFile {
        name: palette.clone(),
        bytes: if scb {
            apple2gs::encode_palettes(&codes)
        } else {
            apple2gs::encode_palette(&codes)
        },
    });
    out.manifest.push(if scb {
        tr!(
            "Palettes (premier sprite) : {palette}, 16 palettes de 16 mots $0RGB petit-boutistes (512 octets) à copier en $E1:9E00."
        )
    } else {
        tr!(
            "Palette (premier sprite) : {palette}, 16 mots $0RGB petit-boutistes à copier en $E1:9E00 (palette 0)."
        )
    });
    Ok(GsData {
        output: out,
        first,
        palette,
        scb,
    })
}

/// Sprites logiciels de l'Apple IIGS (super haute résolution 320×200).
pub struct GsShr;

impl Exporter for GsShr {
    fn id(&self) -> &'static str {
        "gs-shr"
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        // Mode 640 : MAME exécute le programme et les octets concordent,
        // mais il attribue les sous-palettes autrement que la documentation
        // d'Apple suivie par l'éditeur (voir [iigs-640]) : l'attribution des
        // couleurs n'est pas validée par un émulateur.
        if mode == "sw-shr640" {
            ExportStatus::TestedByVectors
        } else {
            self.status()
        }
    }
    fn name(&self) -> &'static str {
        t(
            "Apple IIGS : sprite logiciel masqué en super haute résolution (320 ou 640 × 200), palette",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes consécutives ; pour chaque octet un masque puis les données ; écran = (écran AND \
         masque) OR données. Mode 320 : 2 points par octet, quartet fort = point de gauche, masque $F par point \
         transparent. \
         Écran en $E1:2000, 160 octets par ligne. Fichier .pal : 16 mots $0RGB petit-boutistes (octet bas \
         G<<4|B, octet haut R) pour la palette 0 ($E1:9E00). Palette par ligne (sw-shr320-scb) : fichier .gsc, \
         chaque ligne commence par son numéro de palette (SCB, $FF = ligne vide), données = index & 15 ; .pal = \
         16 palettes (512 octets). Remplissage (sw-shr320-fill) : même format, octet de ligne $20, index 0 = point de \
         gauche. Mode 640 (sw-shr640) : même format, octet de ligne $80, 4 points par octet (masque %11 par point \
         transparent), valeur 2 bits = position de la couleur dans la sous-palette de la colonne (8, 12, 0, 4 selon \
         la documentation d'Apple ; MAME emploie 0, 4, 8, 12 : statut « validé par tests » pour ce mode). Vérifié dans \
         MAME 0.264 (apple2gs ROM 03 et apple2gsr1 ROM 01, sprite-verify apple2gs) ; en mode 640, octets et positions \
         seulement (palette standard).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "apple2gs"
            && sprite_hardware::profiles::apple2gs::pixels_per_byte(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(gs_data(ctx)?.output)
    }
}

/// Routine 65816 et programme d'exemple de l'Apple IIGS.
pub struct GsAsm;

impl Exporter for GsAsm {
    fn id(&self) -> &'static str {
        "gs-asm"
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        // Mode 640 : MAME exécute le programme et les octets concordent,
        // mais il attribue les sous-palettes autrement que la documentation
        // d'Apple suivie par l'éditeur (voir [iigs-640]) : l'attribution des
        // couleurs n'est pas validée par un émulateur.
        if mode == "sw-shr640" {
            ExportStatus::TestedByVectors
        } else {
            self.status()
        }
    }
    fn name(&self) -> &'static str {
        t("Apple IIGS : routine 65816 d'affichage masqué (ca65) + programme d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "gs_draw.s : routines gs_draw_masked (mode natif, X = adresse des données dans la banque de données, \
         GS_ECRAN = adresse longue de l'octet en haut à gauche, GS_LARGEUR, GS_HAUTEUR en page directe $F0–$F8 ; \
         détruit A, X, Y) et gs_scr_addr (A = ligne, Y = colonne d'octet → GS_ECRAN), syntaxe ca65 (cc65). \
         Positionnement à l'octet près (2 points en mode 320, 4 en mode 640). exemple.s + exemple.cfg : ca65 exemple.s && ld65 -C \
         exemple.cfg -o exemple.bin exemple.o (binaire brut pour $00:2000) ; mode natif, NEWVIDEO = $C1 \
         avant l'image, fond, SCB à 0, palette 0, première frame, boucle sans fin. Palette par ligne \
         (sw-shr320-scb), remplissage (sw-shr320-fill, octet de ligne $20) et mode 640 (sw-shr640, octet de ligne \
         $80) : en plus gs_draw_scb (GS_SCB = SCB de la première ligne, voir gs_scb_addr ; écrit le \
         SCB de chaque ligne non vide) et les 16 palettes copiées. Vérifié dans MAME 0.264 (apple2gs, apple2gsr1) ; en \
         mode 640, octets et positions seulement (MAME attribue les sous-palettes autrement qu'Apple).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        GsShr.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let data = gs_data(ctx)?;
        let mut out = data.output;
        let routines = if data.scb {
            format!(
                "{}\n{}",
                crate::asm::GS_DRAW_MASKED,
                crate::asm::GS_DRAW_SCB
            )
        } else {
            crate::asm::GS_DRAW_MASKED.to_owned()
        };
        out.files.insert(
            0,
            OutputFile {
                name: "gs_draw.s".into(),
                bytes: routines.into_bytes(),
            },
        );
        out.manifest.push(if data.scb {
            tr!("gs_draw.s : routines gs_draw_masked, gs_scr_addr, gs_draw_scb et gs_scb_addr.")
        } else {
            tr!("gs_draw.s : routines gs_draw_masked et gs_scr_addr.")
        });
        if let Some((name, wb, h)) = data.first {
            let frame_len = ((2 * wb + u32::from(data.scb)) * h) as usize;
            if frame_len > crate::asm::GS_BIN_FRAME_MAX {
                out.manifest.push(tr!(
                    "Pas de programme d'exemple : la première frame ({frame_len} octets) dépasse {} octets.",
                    crate::asm::GS_BIN_FRAME_MAX
                ));
                return Ok(out);
            }
            let (y, col) = (90.min(200 - h), 60.min(160 - wb));
            let example = crate::asm::GsExample {
                data: &name,
                palette: &data.palette,
                fill: 0x0000,
                width_bytes: wb as u16,
                height: h as u16,
                positions: &[(y as u16, col as u16)],
                scb: data.scb,
            };
            out.files.push(OutputFile {
                name: "exemple.s".into(),
                bytes: crate::asm::gs_example(&example).into_bytes(),
            });
            out.files.push(OutputFile {
                name: "exemple.cfg".into(),
                bytes: crate::asm::GS_LD65_CFG.as_bytes().to_vec(),
            });
            out.manifest.push(tr!(
                "exemple.s + exemple.cfg → exemple.bin (binaire brut pour $00:2000) : première frame en ligne {y}, octet {col} ; fond couleur 0."
            ));
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Sinclair QL : MODE 4 et MODE 8
// ---------------------------------------------------------------------------

/// Données d'un export QL : fichiers `.qls` masqués, premier sprite (nom,
/// largeur en mots, hauteur).
struct QlData {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
    mode8: bool,
}

fn ql_data(ctx: &ExportContext<'_>) -> Result<QlData, FormatError> {
    let per = sprite_hardware::profiles::ql::pixels_per_word(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let mode8 = per == 4;
    let mut out = ExportOutput::default();
    out.manifest.push(tr!(
        "Écran : 32 Ko en $20000, 128 octets par ligne ; adresse du mot = $20000 + 128 × y + 2 × (x / {per}) ; MC_STAT ($18063) = ${:02X} ({}).",
        if mode8 { 8 } else { 0 },
        if mode8 { "MODE 8" } else { "MODE 4" }
    ));
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let words = sprite.size.width / per;
        let per_frame = (words * sprite.size.height * 4) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(ql::encode_frame(
                f.frame,
                mode8,
                &codes,
                ctx.mode.transparency,
            )?);
        }
        let name = format!("{}_{}.qls", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} points, {words} mot(s) par ligne, (masque, données) par mot, {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), words, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    Ok(QlData {
        output: out,
        first,
        mode8,
    })
}

/// Sprites logiciels du Sinclair QL (MODE 4 et MODE 8).
pub struct QlLinear;

impl Exporter for QlLinear {
    fn id(&self) -> &'static str {
        "ql-linear"
    }
    fn name(&self) -> &'static str {
        t("Sinclair QL : sprite logiciel masqué en MODE 4 ou MODE 8")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes consécutives ; pour chaque mot de 16 bits de l'écran (8 points en MODE 4, 4 en \
         MODE 8), un mot de masque (bits à 1 = écran conservé) puis un mot de données, octet pair d'abord ; \
         écran = (écran AND masque) OR données. MODE 4 : point i = bit 7 − i, octet pair = vert, impair = \
         rouge. MODE 8 : point k = paire de bits (7 − 2k, 6 − 2k), octet pair = (vert, clignotement à 0), \
         impair = (rouge, bleu), couleur = G×4 + R×2 + B. Écran de 32 Ko en $20000, 128 octets par ligne. Vérifié dans sQLux (ROM Minerva 1.98, sprite-verify ql).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "sinclair-ql" && sprite_hardware::profiles::ql::pixels_per_word(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(ql_data(ctx)?.output)
    }
}

/// Routine 68008 et programme d'exemple du Sinclair QL.
pub struct QlAsm;

impl Exporter for QlAsm {
    fn id(&self) -> &'static str {
        "ql-asm"
    }
    fn name(&self) -> &'static str {
        t("Sinclair QL : routine 68008 d'affichage masqué (vasm) + programme d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "ql_draw.s : routines ql_draw_masked (A0 = données ql-linear d'une frame, A1 = adresse du mot en haut \
         à gauche, D2.W = largeur en mots, D3.W = hauteur ; registres préservés) et ql_scr_addr (D0.W = ligne, \
         D1.W = colonne de mot → A1 = $20000 + 128 D0 + 2 D1), syntaxe Motorola, vasmm68k_mot -m68008. \
         Positionnement au mot près. exemple.s : vasmm68k_mot -m68008 -Fbin -o exemple_bin exemple.s (code \
         relogeable), chargé depuis le BASIC par a=RESPR(n) : LBYTES mdv1_exemple_bin,a : CALL a ; passe en \
         superviseur (TRAP #0), masque les interruptions, écrit MC_STAT, remplit l'écran, affiche la première \
         frame et boucle. Vérifié dans sQLux (ROM Minerva 1.98, sprite-verify ql).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        QlLinear.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let data = ql_data(ctx)?;
        let mut out = data.output;
        out.files.insert(
            0,
            OutputFile {
                name: "ql_draw.s".into(),
                bytes: crate::asm::QL_DRAW_MASKED.as_bytes().to_vec(),
            },
        );
        out.manifest
            .push(tr!("ql_draw.s : routines ql_draw_masked et ql_scr_addr."));
        if let Some((name, words, h)) = data.first {
            // Ligne 100, mot 20, ramenés dans l'écran pour un grand sprite
            // (au-delà de $27FFF se trouvent les variables système de QDOS).
            let (y, col) = (100.min(256 - h), 20.min(64 - words));
            let example = crate::asm::QlExample {
                data: &name,
                mc_stat: if data.mode8 { 0x08 } else { 0x00 },
                fill: 0x0000,
                words: words as u16,
                height: h as u16,
                positions: &[(y as u16, col as u16)],
            };
            out.files.push(OutputFile {
                name: "exemple.s".into(),
                bytes: crate::asm::ql_example(&example).into_bytes(),
            });
            out.manifest.push(tr!(
                "exemple.s → exemple_bin (code relogeable) : première frame en ligne {y}, mot {col} ; fond noir ; depuis le BASIC : {} : a=RESPR({}) : LBYTES mdv1_exemple_bin,a : CALL a.",
                if data.mode8 { "MODE 8" } else { "MODE 4" },
                1024 + example.frame_len()
            ));
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Enterprise 64/128 : mode PIXEL de Nick
// ---------------------------------------------------------------------------

/// Données d'un export Enterprise : fichiers `.eps` masqués, palette `.pal`
/// (COL0–COL7), FIXBIAS, premier sprite (nom, largeur en octets ou en
/// cellules, hauteur).
struct EpData {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
    palette: String,
    fixbias: u8,
    layout: sprite_hardware::profiles::enterprise::NickLayout,
}

fn ep_data(ctx: &ExportContext<'_>) -> Result<EpData, FormatError> {
    use sprite_hardware::profiles::enterprise::NickDisplay;
    let layout = sprite_hardware::profiles::enterprise::layout(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let (ppb, bpl) = (layout.pixels_per_byte, layout.bytes_per_line);
    let attr = layout.display == NickDisplay::Attribute;
    let colour_mode = layout.colour_mode;
    let codes = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
        .map(|sprite| ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes)
        .unwrap_or_default();
    let mut out = ExportOutput::default();
    out.manifest.push(if attr {
        tr!(
            "RAM vidéo (adresses Nick) : motifs en &0000 (256 lignes de 40 octets, adresse = y × 40 + x / 8), attributs en &2800 dans le même ordre ; mode ATTRIBUTE, octet de mode &{:02X}, une entrée de LPT par ligne (LD1 = &2800 + 40 y, LD2 = 40 y).",
            layout.mode_byte()
        )
    } else {
        tr!(
            "RAM vidéo (adresses Nick) : image de 256 lignes de {bpl} octets en &0000 ; adresse = y × {bpl} + x / {ppb} ; mode {}, octet de mode &{:02X}.",
            if layout.display == NickDisplay::LPixel { "LPIXEL" } else { "PIXEL" },
            layout.mode_byte()
        )
    });
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let sprite_codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let wb = sprite.size.width / ppb;
        let per_frame = (wb * sprite.size.height * if attr { 3 } else { 2 }) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(if attr {
                enterprise::encode_frame_attr(f.frame, &sprite_codes, ctx.mode.transparency)?
            } else {
                enterprise::encode_frame(f.frame, ppb, ctx.mode.transparency)?
            });
        }
        let name = format!("{}_{}.eps", ctx.base, sanitize(&sprite.name));
        out.manifest.push(if attr {
            tr!(
                "{name} : {}×{} points, {wb} cellule(s) de 8 points par ligne, (masque, attribut, motif) par cellule, {per_frame} octets par frame",
                sprite.size.width, sprite.size.height
            )
        } else {
            tr!(
                "{name} : {}×{} pixels, {wb} octet(s) par ligne, masqué (masque, donnée), {per_frame} octets par frame",
                sprite.size.width, sprite.size.height
            )
        });
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), wb, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    let raw: Vec<u32> = codes.iter().map(|c| c.0).collect();
    let fixbias = if colour_mode == 2 || attr {
        sprite_hardware::profiles::enterprise::fixbias(&raw).unwrap_or(0)
    } else {
        0
    };
    let palette = format!("{}.pal", ctx.base);
    out.files.push(OutputFile {
        name: palette.clone(),
        bytes: enterprise::lpt_palette(&codes).to_vec(),
    });
    out.manifest.push(if colour_mode == 3 {
        tr!("{palette} : 8 octets à 0 (en 256 couleurs, la LPT n'a pas de palette).")
    } else {
        tr!(
            "Palette (premier sprite) : {palette}, 8 octets de couleur Nick COL0–COL7 de l'entrée de LPT{}.",
            if colour_mode == 2 || attr {
                tr!(" ; FIXBIAS (port &80) = {fixbias} pour les couleurs 8 à 15")
            } else {
                String::new()
            }
        )
    });
    Ok(EpData {
        output: out,
        first,
        palette,
        fixbias,
        layout,
    })
}

/// Enterprise, IS-BASIC : `USR` et paramètres par `POKE`.
pub struct EpBasic;

/// Mode graphique de l'IS-BASIC d'un mode PIXEL ou LPIXEL du profil.
fn ep_basic_mode(machine: &str, mode: &str) -> Option<crate::basic::enterprise::GraphicsMode> {
    use sprite_hardware::profiles::enterprise::NickDisplay;
    if machine != "enterprise" {
        return None;
    }
    let l = sprite_hardware::profiles::enterprise::layout(mode)?;
    let hires = match l.display {
        NickDisplay::Pixel => true,
        NickDisplay::LPixel => false,
        NickDisplay::Attribute => return None,
    };
    Some(crate::basic::enterprise::GraphicsMode {
        hires,
        pixels_per_byte: l.pixels_per_byte,
    })
}

impl Exporter for EpBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "ep-basic"
    }
    fn name(&self) -> &'static str {
        t("Enterprise : programme IS-BASIC (routine en DATA, USR)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme IS-BASIC texte (.bas, majuscules, lignes 1 à 9999) à saisir : ALLOCATE et CODE \
         B=HEX$(\"00\") pour la zone du code, chargeur des DATA (somme de contrôle par ligne) qui copie le \
         préambule eb (Z80) avec la routine de ep-asm, la table et les frames ep-linear, puis reloge les \
         adresses ; GRAPHICS HIRES (PIXEL) ou LORES (LPIXEL) 2, 4, 16 ou 256, SET PALETTE, SET BIAS en \
         16 couleurs ; Z=USR(B+6,101) relève la page (EXOS @@SIZE, @@ADDR) ; POKE B+9 sprite, B+10/B+11 \
         x en pixels (faible, fort), B+12 y, B+13 frame, B+14 tampon de fond (255 : aucun), puis \
         Z=USR(B,0) ; Z=USR(B+3,0) restaure le fond. Mode ATTRIBUTE non proposé. Enterprise 64 : texte et \
         bloc limités par la mémoire (manifeste ; refus avec memoire=64). Vérifié dans MAME 0.264 (ep128 et \
         ep64, cartouche IS-BASIC 2.1) : sprite-verify ep-basic et ep-basic-ep64.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        ep_basic_mode(machine, mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        EP_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        ep_basic_export(ctx)
    }
}

/// Options de `ep-basic` : celles de l'Applesoft et `memoire`.
const EP_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
    ExportOption {
        name: "memoire",
        description: ts!(
            "modèle visé : 128 (Enterprise 128 ; le manifeste dit si le programme tient aussi sur un Enterprise 64) ou 64 (refus si le programme ne tient pas dans les 64 Ko de l'Enterprise 64)"
        ),
        default: "128",
    },
];

/// Programme IS-BASIC de l'Enterprise.
fn ep_basic_export(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use crate::basic::enterprise::{Example, PAGE_LINES, Params, SpriteData, program};
    let mode = ep_basic_mode(ctx.machine.id, ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let model = ep_model_option(ctx.options)?;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| enterprise::encode_frame(f.frame, mode.pixels_per_byte, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        let wb = sprite.size.width / mode.pixels_per_byte;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {wb} octet(s) par ligne, {} frame(s), {} octets par frame (masque, donnée)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            width_bytes: too_big(wb)?,
            height: too_big(sprite.size.height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let codes = ColorContext::for_sprite(ctx.mode, ctx.project, first).codes;
    let palette = enterprise::lpt_palette(&codes);
    let fixbias = (mode.colours() == 16).then(|| {
        let raw: Vec<u32> = codes.iter().map(|c| c.0).collect();
        sprite_hardware::profiles::enterprise::fixbias(&raw).unwrap_or(0)
    });
    let (start, step) = crate::basic::numbering(ctx.options, crate::basic::enterprise::MAX_LINE)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!(
        "{} - {}",
        crate::basic::ascii_text(&ctx.project.name),
        crate::basic::basic_ascii(t(ctx.machine.name))
    );
    let g = program(&Params {
        mode,
        palette,
        fixbias,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    // Enterprise 64 : la page graphique demande un segment libre entier
    // (mesures de sprite-verify ep-basic-ep64, ADR-083).
    let ep64_free = crate::basic::enterprise::ep64_estimate(g.text.len(), g.blob_len);
    let ep64_min = crate::basic::enterprise::EP64_GRAPHICS_MIN as i64;
    if model == sprite_hardware::profiles::enterprise::EpModel::Ep64 && ep64_free < ep64_min {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères avec un bloc de {} octets : sur un Enterprise 64, il resterait environ {ep64_free} octets libres avant GRAPHICS, qui en demande {ep64_min} (réduire le texte et le bloc d'au moins {} octets : frames, sprites, tampons de fond, exemple ; ou viser l'Enterprise 128 avec --opt memoire=128)",
            g.text.len(),
            g.blob_len,
            ep64_min - ep64_free
        )));
    }
    manifest.insert(
        0,
        tr!(
            "{}.bas : IS-BASIC, {} ({} × {PAGE_LINES} pixels){}{} ; bloc de {} octets (ALLOCATE {}, {} mots relogés par le programme) ; Z=USR(B+6,101) relève la page, puis POKE B+9 sprite, B+10/B+11 x (faible, fort), B+12 y, B+13 frame, B+14 tampon (255 : aucun) et Z=USR(B,0) ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            mode.statement(),
            mode.width(),
            if mode.colours() < 256 {
                tr!(", SET PALETTE {palette:?}")
            } else {
                String::new()
            },
            fixbias.map_or(String::new(), |b| format!(", SET BIAS {} (FIXBIAS {b})", 8 * u32::from(b))),
            g.blob_len,
            g.blob_len,
            g.relocations,
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en B+{at} ; POKE B+14,tampon avant Z=USR(B,0) sauve le fond puis affiche, POKE B+14,tampon : Z=USR(B+3,0) le restaure."
        ));
    }
    manifest.push(if ep64_free >= ep64_min {
        tr!(
            "mémoire : tient sur l'Enterprise 64 et l'Enterprise 128 (Enterprise 64 : environ {ep64_free} octets libres avant GRAPHICS, au moins {ep64_min} demandés)."
        )
    } else {
        tr!(
            "mémoire : Enterprise 128 seulement (sur un Enterprise 64, environ {ep64_free} octets libres avant GRAPHICS, qui en demande {ep64_min} : « Insufficient memory »)."
        )
    });
    manifest.push(
        tr!("chargement : Enterprise 64 ou 128 avec la cartouche IS-BASIC 2.1 (vérifié sur les deux modèles dans MAME) ; taper le texte (attendre après chaque retour chariot si le texte est collé), puis RUN."),
    );
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées{}.",
            if g.slots_at.is_some() {
                t(" ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t(", page rouverte par GRAPHICS")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.bas", ctx.base),
            bytes: g.text.into_bytes(),
        }],
        manifest,
        records: Vec::new(),
    })
}

/// Sprites logiciels Enterprise (mode PIXEL de Nick).
pub struct EpLinear;

impl Exporter for EpLinear {
    fn id(&self) -> &'static str {
        "ep-linear"
    }
    fn name(&self) -> &'static str {
        t(
            "Enterprise : sprite logiciel masqué en modes PIXEL, LPIXEL et ATTRIBUTE (Nick), palette de LPT",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes consécutives ; pour chaque octet codé comme la RAM vidéo du mode, un masque \
         (1 = pixel transparent) puis la donnée ; écran = (écran AND masque) OR donnée. 2 couleurs : bit 7 = \
         pixel de gauche ; 4 couleurs : pixel i = bit(3−i)×2 + bit(7−i) ; 16 couleurs : pixel 0 = \
         b7 + 2·b3 + 4·b5 + 8·b1, pixel 1 = b6 + 2·b2 + 4·b4 + 8·b0 ; 256 couleurs : octet de couleur Nick \
         (G0 R0 B0 G1 R1 B1 G2 R2, indice 2 = poids fort). Image de 256 lignes de 80 octets (PIXEL) ou 40 \
         (LPIXEL, mêmes octets, pixels doublés) ; adresse Nick = y × octets par ligne + x / pixels par octet. \
         ATTRIBUTE : par cellule de 8 points × 1 ligne, masque (&00 opaque, &FF transparente), attribut (fond \
         << 4 | avant-plan, couleurs 0–15 ; fond = couleur du premier point) et motif (bit 7 = gauche, 1 = \
         avant-plan) ; motifs en &0000 et attributs en &2800 (40 octets par ligne). Fichier .pal : 8 octets \
         COL0–COL7 pour l'entrée de LPT ; en 16 couleurs et en ATTRIBUTE, FIXBIAS (port &80) indiqué dans le \
         manifeste. Vérifié dans MAME 0.264 (ep128, sprite-verify enterprise).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "enterprise" && sprite_hardware::profiles::enterprise::layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(ep_data(ctx)?.output)
    }
}

/// Option `memoire` des exports Enterprise : `128` (défaut) ou `64`.
const EP_ASM_OPTIONS: &[ExportOption] = &[ExportOption {
    name: "memoire",
    description: ts!(
        "modèle visé par le programme d'exemple : 128 (Enterprise 128 seulement, image en &0000) ou 64 (Enterprise 64 et 128, image en &4000, hors de la page 0)"
    ),
    default: "128",
}];

/// Modèle d'Enterprise demandé par l'option `memoire` (`64` ou `128`).
///
/// # Erreurs
/// Valeur autre que 64 ou 128.
fn ep_model_option(
    options: &ExportOptions,
) -> Result<sprite_hardware::profiles::enterprise::EpModel, FormatError> {
    use sprite_hardware::profiles::enterprise::EpModel;
    match options.get("memoire").map(str::trim) {
        None | Some("128") => Ok(EpModel::Ep128),
        Some("64") => Ok(EpModel::Ep64),
        Some(v) => Err(FormatError::Unsupported(tr!(
            "option memoire : « {v} » (64 ou 128 attendu)"
        ))),
    }
}

/// Routine Z80 et programme d'exemple Enterprise.
pub struct EpAsm;

impl Exporter for EpAsm {
    fn id(&self) -> &'static str {
        "ep-asm"
    }
    fn name(&self) -> &'static str {
        t(
            "Enterprise : routines Z80 d'affichage masqué (sjasmplus) + programme d'exemple EXOS (type 5)",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "ep_draw.asm : routines ep_draw_masked (IX = données ep-linear d'une frame, B = hauteur, C = largeur en \
         octets, HL = adresse Z80, DE = 80 ; écran = (écran AND masque) OR donnée ; détruit AF, BC, HL, IX) et \
         ep_scr_addr (D = ligne, E = colonne d'octet → HL = &4000 + 80 D + E, segments de l'image en pages \
         1 et 2 ; détruit AF), ep_scr_addr40 (lignes de 40 octets : LPIXEL, DE = 40) et, en ATTRIBUTE, \
         ep_draw_attr (IX = données, B = hauteur, C = largeur en cellules, HL = adresse du motif ; attribut à \
         HL + &2800 ; détruit AF, BC, DE, HL, IX). Positionnement à l'octet près (à la cellule de 8 points en \
         ATTRIBUTE). Fichiers .eps et .pal : ceux d'ep-linear. exemple.asm → exemple.com (application EXOS de \
         type 5, lancée en &0100) : interruptions coupées, LPT (une entrée de 256 lignes, ou 256 entrées \
         d'une ligne en ATTRIBUTE), FIXBIAS, fond, première frame affichée ; ne rend pas la main à EXOS. \
         memoire=128 (défaut) : image en &0000, LPT en &5000, Enterprise 128 seulement ; memoire=64 : image \
         en &4000, LPT en &9000 (segments &FD, &FE), hors de la page 0 qui est le segment vidéo &FC sur \
         l'Enterprise 64, pour les deux modèles. Vérifié dans MAME 0.264 (ep128 et ep64, sprite-verify \
         enterprise et enterprise-ep64).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "enterprise" && sprite_hardware::profiles::enterprise::layout(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        EP_ASM_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use sprite_hardware::profiles::enterprise::EpModel;
        let model = ep_model_option(ctx.options)?;
        let data = ep_data(ctx)?;
        let attr =
            data.layout.display == sprite_hardware::profiles::enterprise::NickDisplay::Attribute;
        let mut out = data.output;
        out.files.insert(
            0,
            OutputFile {
                name: "ep_draw.asm".into(),
                bytes: if attr {
                    format!(
                        "{}\n{}",
                        crate::asm::EP_DRAW_MASKED,
                        crate::asm::EP_DRAW_ATTR
                    )
                    .into_bytes()
                } else {
                    crate::asm::EP_DRAW_MASKED.as_bytes().to_vec()
                },
            },
        );
        out.manifest.push(if attr {
            tr!("ep_draw.asm : routines ep_draw_attr, ep_scr_addr40 (et ep_draw_masked, ep_scr_addr).")
        } else {
            tr!("ep_draw.asm : routines ep_draw_masked, ep_scr_addr et ep_scr_addr40.")
        });
        if let Some((name, wb, h)) = data.first {
            let frame_len = ((if attr { 3 } else { 2 }) * wb * h) as usize;
            let max = crate::asm::ep_com_frame_max(data.layout.display);
            if frame_len > max || wb > 255 || h > 255 {
                out.manifest.push(tr!(
                    "Pas de programme d'exemple : la première frame ({frame_len} octets) ne tient pas dans la page 0 avec le programme (au plus {max} octets, 255 lignes)."
                ));
                return Ok(out);
            }
            let program = crate::asm::ep_example_com(&crate::asm::EpExample {
                data: &name,
                palette: &data.palette,
                com: "exemple.com",
                layout: data.layout,
                fixbias: data.fixbias,
                fill: 0x00,
                width_bytes: wb as u8,
                height: h as u8,
                positions: &[(100, 20)],
                model,
            });
            out.files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            out.manifest.push(
                tr!(
                    "exemple.asm → exemple.com (EXOS type 5) : première frame en ligne 100, {} 20 ; fond à l'octet 0.",
                    if attr { t("cellule") } else { t("octet") }
                ),
            );
            out.manifest.push(match model {
                EpModel::Ep128 => tr!(
                    "exemple.com : Enterprise 128 seulement (image en &0000, LPT en &5000) ; sur un Enterprise 64, EXOS le charge dans le segment vidéo &FC, que l'image écraserait : exporter avec --opt memoire=64."
                ),
                EpModel::Ep64 => tr!(
                    "exemple.com : Enterprise 64 et 128 (image en &4000, LPT en &9000, segments &FD et &FE en pages 1 et 2 ; page 0 = segment &FC sur l'Enterprise 64, &F8 sur l'Enterprise 128)."
                ),
            });
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// MSX2 : modes bitmap SCREEN 5 à 8
// ---------------------------------------------------------------------------

/// Données d'un export bitmap MSX2 : fichiers `.m2b` masqués (toutes les
/// frames), palette `.pal` (sauf SCREEN 8), manifeste, index des frames et
/// premier sprite (nom, largeur en octets, hauteur).
struct Msx2BitmapData {
    output: ExportOutput,
    first: Option<(String, u32, u32)>,
    palette: Option<(String, u8)>,
}

fn msx2_bitmap_data(ctx: &ExportContext<'_>) -> Result<Msx2BitmapData, FormatError> {
    let (ppb, bpl, r0) = sprite_hardware::profiles::msx2::bitmap_layout(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let mut out = ExportOutput::default();
    out.manifest.push(tr!(
        "VRAM page 0 : {bpl} octets par ligne, {ppb} pixel(s) par octet ; adresse = y × {bpl} + x / {ppb} ; R#0 = &{r0:02X}."
    ));
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let wb = sprite.size.width / ppb;
        let per_frame = (wb * sprite.size.height * 2) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(msx2_bitmap::encode_frame(
                f.frame,
                ppb,
                ctx.mode.transparency,
            )?);
        }
        let name = format!("{}_{}.m2b", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} pixels, {wb} octet(s) par ligne, masqué (masque, donnée), {per_frame} octets par frame",
            sprite.size.width, sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), wb, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    let mut palette = None;
    if ctx.mode.color.is_indexed()
        && let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let name = format!("{}.pal", ctx.base);
        let n = cc.codes.len().min(16) as u8;
        out.files.push(OutputFile {
            name: name.clone(),
            bytes: msx2_bitmap::encode_palette(&cc.codes),
        });
        out.manifest.push(tr!(
            "Palette (premier sprite) : {name}, {n} entrée(s) de 2 octets (0RRR0BBB, 00000GGG) pour le port &9A après R#16 = 0."
        ));
        palette = Some((name, n));
    }
    Ok(Msx2BitmapData {
        output: out,
        first,
        palette,
    })
}

/// Données d'un export SCREEN 10/11 : sortie, premier sprite (nom,
/// largeur en octets, hauteur) et palette (nom, entrées).
type YaeData = (ExportOutput, FirstSprite, Option<(String, u8)>);

/// Données SCREEN 10/11 (`.yae` par sprite, `.pal` du premier sprite).
fn msx2plus_yae_data(ctx: &ExportContext<'_>) -> Result<YaeData, FormatError> {
    if ctx.mode.id != "sw-yae" {
        return Err(FormatError::Unsupported(ctx.mode.id.into()));
    }
    let mut out = ExportOutput::default();
    out.manifest.push(
        tr!("VRAM page 0 : 256 octets par ligne, un octet par pixel ; adresse = 256 × y + x ; R#0 = &0E (Graphic 7), R#25 = &18 (YJK + YAE). Octet : A = bit 3 ; A = 1 → palette, index = bits 7–4 ; A = 0 → YJK, Y = bits 7–4 (pair) ; bits 2–0 : chrominance du groupe (K bas, K haut, J bas, J haut). Position x multiple de 4."),
    );
    let mut first = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let palette = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).direct_palette();
        let frames = scoped_frames(ctx.project, &[sref]);
        let per_frame = (sprite.size.width * sprite.size.height * 2) as usize;
        let mut bytes = Vec::with_capacity(per_frame * frames.len());
        for f in &frames {
            bytes.extend(msx2plus::encode_frame_yae(
                f.frame,
                ctx.mode.transparency,
                &palette,
            )?);
        }
        let name = format!("{}_{}.yae", ctx.base, sanitize(&sprite.name));
        out.manifest.push(tr!(
            "{name} : {}×{} pixels, masqué (masque, octet VRAM), {per_frame} octets par frame",
            sprite.size.width,
            sprite.size.height
        ));
        out.manifest
            .extend(frame_index_lines(&frames, |_| per_frame));
        out.records
            .push((name.clone(), offsets(frames.iter().map(|_| per_frame))));
        if first.is_none() {
            first = Some((name.clone(), sprite.size.width, sprite.size.height));
        }
        out.files.push(OutputFile { name, bytes });
    }
    let mut palette = None;
    if let Some(sprite) = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let codes: Vec<HwColor> = cc.base.iter().take(16).copied().collect();
        let name = format!("{}.pal", ctx.base);
        let n = codes.len() as u8;
        out.files.push(OutputFile {
            name: name.clone(),
            bytes: msx2_bitmap::encode_palette(&codes),
        });
        out.manifest.push(tr!(
            "Palette (premier sprite) : {name}, {n} entrée(s) de 2 octets (0RRR0BBB, 00000GGG) pour le port &9A après R#16 = 0."
        ));
        palette = Some((name, n));
    }
    Ok((out, first, palette))
}

/// Sprites logiciels MSX2+ / turbo R en SCREEN 10/11 (YJK + palette).
pub struct Msx2PlusYae;

impl Exporter for Msx2PlusYae {
    fn id(&self) -> &'static str {
        "msx2plus-yae"
    }
    fn name(&self) -> &'static str {
        t("MSX2+ / turbo R SCREEN 10/11 : sprite YJK + palette masqué et palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, ligne par ligne, pour chaque pixel : masque puis octet VRAM (format de msx2-bitmap en \
         SCREEN 8 ; VRAM = (VRAM AND masque) OR octet). Groupe de 4 pixels transparent : $FF/$00 ; groupe \
         contenant une couleur YJK : masque $00, octets complets (A = bit 3 = 0 : Y pair en bits 7–4 ; \
         pixels de palette : index en bits 7–4, A = 1 ; bits 2–0 : chrominance K bas, K haut, J bas, J haut) ; \
         groupe de pixels de palette : masque $07 (chrominance de l'écran conservée), octet index << 4 | $08. \
         Adresse VRAM = 256 × y + x, x multiple de 4 ; R#0 = $0E, R#25 = $18. Palette : 2 octets par entrée \
         (0RRR0BBB, 00000GGG) pour le port &9A après R#16 = 0.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        (machine == "msx2plus" || machine == TURBO_R) && mode == "sw-yae"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(msx2plus_yae_data(ctx)?.0)
    }
}

/// Routine Z80 et cartouche d'exemple de SCREEN 10/11.
pub struct Msx2PlusYaeAsm;

impl Exporter for Msx2PlusYaeAsm {
    fn id(&self) -> &'static str {
        "msx2plus-yae-asm"
    }
    fn name(&self) -> &'static str {
        t("MSX2+ / turbo R SCREEN 10/11 : routine Z80 masquée (sjasmplus) + cartouche d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "msx2_bmp.asm : routine msx2_bmp_draw de msx2-bitmap-asm (IX = données msx2plus-yae d'une frame, \
         B = hauteur, C = largeur en pixels, HL = 256 × ligne + colonne (multiple de 4), DE = 256 ; lecture \
         de la ligne, (VRAM AND masque) OR octet, écriture ; détruit AF, BC, HL, IX) et msx2_vram_addr. \
         exemple.asm → exemple.rom (cartouche de 16 Ko en &4000, sjasmplus) : R#0 = $0E, R#25 = $18 \
         (YJK + YAE), palette, fond, première frame affichée ; lancée en Z80 sur turbo R.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        Msx2PlusYae.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (mut out, first, palette) = msx2plus_yae_data(ctx)?;
        out.files.insert(
            0,
            OutputFile {
                name: "msx2_bmp.asm".into(),
                bytes: crate::asm::MSX2_BMP_DRAW.as_bytes().to_vec(),
            },
        );
        out.manifest.push(tr!(
            "msx2_bmp.asm : routines msx2_bmp_draw et msx2_vram_addr."
        ));
        if let Some((name, w, h)) = first {
            let frame_len = (2 * w * h) as usize;
            if frame_len > crate::asm::MSX2_BMP_ROM_FRAME_MAX || w > 255 || h > 255 {
                out.manifest.push(tr!(
                    "Pas de cartouche d'exemple : la première frame ({frame_len} octets, {w} × {h} pixels) ne tient pas dans une ROM de 16 Ko (au plus {} octets, 255 × 255 pixels).",
                    crate::asm::MSX2_BMP_ROM_FRAME_MAX
                ));
                return Ok(out);
            }
            let program = crate::asm::msx2_bmp_example_rom(&crate::asm::Msx2BmpExample {
                data: &name,
                palette: palette.as_ref().map(|(n, c)| (n.as_str(), *c)),
                rom: "exemple.rom",
                r0: 0x0E,
                bytes_per_line: 256,
                // Fond : pixel de palette 0 (A = 1), chrominance nulle.
                fill: 0x08,
                width_bytes: w as u8,
                height: h as u8,
                positions: &[(40, 16)],
                r25: Some(0x18),
            });
            out.files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            out.manifest.push(
                tr!("exemple.asm → exemple.rom : première frame en ligne 40, colonne 16 ; fond = entrée 0 de la palette."),
            );
        }
        Ok(out)
    }
}

/// Sprites logiciels MSX2 en mode bitmap (SCREEN 5 à 8).
pub struct Msx2Bitmap;

impl Exporter for Msx2Bitmap {
    fn id(&self) -> &'static str {
        "msx2-bitmap"
    }
    fn name(&self) -> &'static str {
        t("MSX2 : sprite logiciel masqué en mode bitmap (SCREEN 5 à 8) et palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes consécutives ; pour chaque octet codé comme la VRAM du mode, un masque \
         (1 = pixel transparent) puis la donnée ; VRAM = (VRAM AND masque) OR donnée. SCREEN 5 et 7 : \
         2 pixels par octet, quartet fort = gauche ; SCREEN 6 : 4 pixels, bits 7–6 = gauche ; \
         SCREEN 8 : 1 octet GGGRRRBB par pixel. Adresse VRAM (page 0) = y × octets par ligne + \
         x / pixels par octet (128 octets par ligne en SCREEN 5 et 6, 256 en 7 et 8). Palette \
         (SCREEN 5 à 7) : 2 octets par entrée (0RRR0BBB, 00000GGG) pour le port &9A après R#16 = 0. \
         MSX2, MSX2+ et turbo R (YJK coupé). Vérifié dans openMSX 19.1 : C-BIOS MSX2 (sprite-verify msx2-sw), \
         C-BIOS MSX2+ et Panasonic FS-A1GT (sprite-verify msx2plus, turbor).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_msx2_family(machine) && sprite_hardware::profiles::msx2::bitmap_layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        Ok(msx2_bitmap_data(ctx)?.output)
    }
}

/// Routine Z80 et cartouche d'exemple des modes bitmap du MSX2.
pub struct Msx2BitmapAsm;

impl Exporter for Msx2BitmapAsm {
    fn id(&self) -> &'static str {
        "msx2-bitmap-asm"
    }
    fn name(&self) -> &'static str {
        t("MSX2 : routine Z80 d'affichage masqué en mode bitmap (sjasmplus) + cartouche d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "msx2_bmp.asm : routines msx2_bmp_draw (IX = données msx2-bitmap d'une frame, B = hauteur, \
         C = largeur en octets, HL = adresse VRAM du coin supérieur gauche, DE = octets par ligne ; \
         chaque ligne est lue dans le tampon msx2_bmp_buffer puis réécrite (VRAM AND masque) OR donnée ; \
         détruit AF, BC, HL, IX) et msx2_vram_addr (HL = adresse, A = &00 lecture / &40 écriture ; \
         détruit AF). Interruptions masquées. Positionnement à l'octet près. Fichiers .m2b et .pal : \
         ceux de msx2-bitmap. exemple.asm → exemple.rom (cartouche de 16 Ko en &4000, sjasmplus) : \
         mode, palette, fond, première frame affichée (R#25 non écrit : YJK coupé au démarrage). Vérifié \
         dans openMSX 19.1 sur C-BIOS MSX2, C-BIOS MSX2+ et Panasonic FS-A1GT.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_msx2_family(machine) && sprite_hardware::profiles::msx2::bitmap_layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (_, bpl, r0) = sprite_hardware::profiles::msx2::bitmap_layout(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let data = msx2_bitmap_data(ctx)?;
        let mut out = data.output;
        out.files.insert(
            0,
            OutputFile {
                name: "msx2_bmp.asm".into(),
                bytes: crate::asm::MSX2_BMP_DRAW.as_bytes().to_vec(),
            },
        );
        out.manifest.push(tr!(
            "msx2_bmp.asm : routines msx2_bmp_draw et msx2_vram_addr."
        ));
        if let Some((name, wb, h)) = data.first {
            let frame_len = (2 * wb * h) as usize;
            if frame_len > crate::asm::MSX2_BMP_ROM_FRAME_MAX || wb > 255 || h > 255 {
                out.manifest.push(tr!(
                    "Pas de cartouche d'exemple : la première frame ({frame_len} octets, {wb} octets × {h} lignes) ne tient pas dans une ROM de 16 Ko (au plus {} octets, 255 octets × 255 lignes).",
                    crate::asm::MSX2_BMP_ROM_FRAME_MAX
                ));
                return Ok(out);
            }
            let program = crate::asm::msx2_bmp_example_rom(&crate::asm::Msx2BmpExample {
                data: &name,
                palette: data.palette.as_ref().map(|(n, c)| (n.as_str(), *c)),
                rom: "exemple.rom",
                r0,
                bytes_per_line: bpl as u16,
                fill: 0x00,
                width_bytes: wb as u8,
                height: h as u8,
                positions: &[(40, 8)],
                r25: None,
            });
            out.files.push(OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            });
            out.manifest.push(
                tr!("exemple.asm → exemple.rom : première frame en ligne 40, octet 8 ; fond à l'octet 0."),
            );
        }
        Ok(out)
    }
}

/// Cartouche MSX d'exemple (MSX1 ou MSX2) affichant toutes les frames.
pub struct MsxRom(pub bool);

impl Exporter for MsxRom {
    fn id(&self) -> &'static str {
        if self.0 { "msx2-rom" } else { "msx1-rom" }
    }
    fn name(&self) -> &'static str {
        if self.0 {
            t("MSX2 : cartouche d'exemple (.rom, sjasmplus) affichant les sprites en mode 2")
        } else {
            t("MSX1 : cartouche d'exemple (.rom, sjasmplus) affichant les sprites")
        }
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.asm (sjasmplus → exemple.rom, cartouche 16 Ko en &4000, en-tête « AB ») : programme le VDP \
         directement (MSX1 : Graphic 1 ; MSX2 : Graphic 4 / SCREEN 5, palette V9938), copie motifs, \
         couleurs (MSX2) et attributs, et affiche chaque frame (4 par ligne en MSX1, 8 en MSX2, 32 au plus). \
         Données identiques aux exports msx1-patterns / msx2-sprites. Cartouche MSX2 aussi valable sur MSX2+ et \
         turbo R (lancée en Z80). Vérifié dans msxec (MSX, MSX2) et openMSX 19.1 (C-BIOS, Panasonic FS-A1GT).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        if self.0 {
            is_msx2_family(machine) && matches!(mode, "hw-sprite-m2" | "hw-composite")
        } else {
            machine == "msx1" && matches!(mode, "hw-sprite" | "hw-composite")
        }
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if !self.0 {
            let s = tms_rom_sprites(ctx)?;
            let pn = format!("{}.pat", ctx.base);
            let program = crate::asm::msx1_example_rom(&pn, "exemple.rom", s.size16, 1, &s.placed);
            return Ok(ExportOutput {
                files: vec![
                    OutputFile {
                        name: pn,
                        bytes: s.patterns,
                    },
                    OutputFile {
                        name: "exemple.asm".into(),
                        bytes: program.into_bytes(),
                    },
                ],
                manifest: vec![s.manifest],
                records: Vec::new(),
            });
        }
        if ctx.mode.composition.is_some() {
            return msx2_composite_rom(ctx);
        }
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let per_line = 8;
        let mut pat = Vec::new();
        let mut col = Vec::new();
        let mut placed2 = Vec::new();
        for (i, f) in frames.iter().take(32).enumerate() {
            let size = f.frame.size().width as u8;
            let x = 8 + (i % per_line) as u8 * (size + 8);
            let y = 8 + (i / per_line) as u8 * (size + 8);
            let patn = (pat.len() / 8) as u8;
            pat.extend(msx2::encode_pattern(f.frame)?);
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            col.extend(msx2::encode_colors(f.frame, &cc.codes)?);
            placed2.push((x, y, patn));
        }
        let size16 = frames.first().is_some_and(|f| f.frame.size().width == 16);
        let pn = format!("{}.pat", ctx.base);
        let mut files = vec![OutputFile {
            name: pn.clone(),
            bytes: pat,
        }];
        let program = {
            let cn = format!("{}.col", ctx.base);
            let paln = format!("{}.pal", ctx.base);
            let cc = frames
                .first()
                .map(|f| ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite))
                .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
            files.push(OutputFile {
                name: cn.clone(),
                bytes: col,
            });
            files.push(OutputFile {
                name: paln.clone(),
                bytes: msx2::encode_palette(&cc.codes),
            });
            // Taille des sprites globale au VDP (R1, bit SI) : celle du projet
            // (taille uniforme), 8×8 comprise.
            crate::asm::msx2_example_rom_sized(&pn, &cn, &paln, "exemple.rom", 1, size16, &placed2)
        };
        files.push(OutputFile {
            name: "exemple.asm".into(),
            bytes: program.into_bytes(),
        });
        let shown = frames.len().min(32);
        Ok(ExportOutput {
            files,
            manifest: vec![tr!(
                "exemple.asm : {shown} frame(s) affichée(s) ({per_line} par ligne)."
            )],
            records: Vec::new(),
        })
    }
}

/// Disposition des objets de la cartouche d'exemple composée : rangées de
/// `per_line` plans au plus (limite du VDP sur une ligne), objets côte à côte
/// séparés de 8 pixels ; `planes[i]` = nombre de plans de l'objet `i`.
/// Retourne la position (x, y) de chaque objet affiché, en s'arrêtant au
/// 32ᵉ plan ou au bas de l'écran (192 lignes).
pub fn composite_rom_layout(planes: &[usize], size: u32, per_line: usize) -> Vec<(u8, u8)> {
    let step = size + 8;
    let (mut row, mut col, mut used, mut total) = (0u32, 0u32, 0usize, 0usize);
    let mut out = Vec::new();
    for &n in planes {
        if total + n > 32 {
            break;
        }
        if used > 0 && used + n > per_line {
            row += 1;
            col = 0;
            used = 0;
        }
        let (x, y) = (8 + col * step, 8 + row * step);
        if y + size > 192 || x + size > 256 {
            break;
        }
        out.push((x as u8, y as u8));
        col += 1;
        used += n;
        total += n;
    }
    out
}

/// Sprites matériels d'une cartouche d'exemple TMS9918A/9928A (`msx1-rom`,
/// `coleco-rom`) : mêmes motifs (`msx1-patterns`) et mêmes positions sur les
/// deux machines ; seuls le programme et les ports du VDP diffèrent.
struct TmsRomSprites {
    /// Motifs concaténés (table des générateurs de sprites).
    patterns: Vec<u8>,
    /// Sprites placés : (x, y, numéro de motif, couleur).
    placed: Vec<crate::asm::MsxSprite>,
    /// Sprites de 16×16 (bit SI du registre 1).
    size16: bool,
    /// Ligne du manifeste décrivant ce qui est affiché.
    manifest: String,
}

/// Sprites simples (4 par ligne, 32 au plus) ou composés (voir
/// [`msx1_composite_rom`]) d'une cartouche d'exemple TMS9918A.
fn tms_rom_sprites(ctx: &ExportContext<'_>) -> Result<TmsRomSprites, FormatError> {
    if ctx.mode.composition.is_some() {
        return msx1_composite_rom(ctx);
    }
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let per_line = 4;
    let mut patterns = Vec::new();
    let mut placed = Vec::new();
    for (i, f) in frames.iter().take(32).enumerate() {
        let size = f.frame.size().width as u8;
        let x = 8 + (i % per_line) as u8 * (size + 8);
        let y = 8 + (i / per_line) as u8 * (size + 8);
        let patn = (patterns.len() / 8) as u8;
        patterns.extend(msx1::encode_pattern(f.frame)?);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        placed.push((x, y, patn, cc.codes.get(1).map_or(15, |c| c.0) as u8));
    }
    let size16 = frames.first().is_some_and(|f| f.frame.size().width == 16);
    let shown = frames.len().min(32);
    Ok(TmsRomSprites {
        patterns,
        placed,
        size16,
        manifest: tr!("exemple.asm : {shown} frame(s) affichée(s) ({per_line} par ligne)."),
    })
}

/// `msx1-rom` en mode composé : les plans de chaque frame sont placés à la
/// même position, plan de devant d'abord (numéros consécutifs), en rangées
/// d'au plus 4 plans ([`composite_rom_layout`]) pour respecter la limite de
/// 4 sprites par ligne. Données identiques à `msx1-patterns`.
fn msx1_composite_rom(ctx: &ExportContext<'_>) -> Result<TmsRomSprites, FormatError> {
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut decomposed = Vec::with_capacity(frames.len());
    for f in &frames {
        decomposed.push(decompose_scoped(ctx, f)?);
    }
    // Grille × couches (ADR-074) : disposition par profil de lignes.
    if let Some(rule) = ctx.mode.composition
        && frames.iter().any(|f| rule.is_multi_tile(f.sprite.size))
    {
        return msx1_grid_rom(ctx, &frames, &decomposed);
    }
    let size = frames.first().map_or(16, |f| f.frame.size().width);
    let planes: Vec<usize> = decomposed.iter().map(Vec::len).collect();
    let layout = composite_rom_layout(&planes, size, 4);
    let mut pat = Vec::new();
    let mut placed = Vec::new();
    for (layers, &(x, y)) in decomposed.iter().zip(&layout) {
        for l in layers {
            let patn = (pat.len() / 8) as u8;
            pat.extend(msx1::encode_pattern(&l.frame)?);
            let colour = l.palette.entries.get(1).map_or(15, |c| c.0) as u8;
            placed.push((x, y, patn, colour));
        }
    }
    let shown = layout.len();
    let manifest = tr!(
        "exemple.asm : {shown} objet(s) composé(s) affiché(s), {} plan(s) ; plans d'un objet à la même position (plan de devant d'abord), au plus 4 plans par rangée (4 sprites par ligne).",
        placed.len()
    );
    Ok(TmsRomSprites {
        patterns: pat,
        placed,
        size16: size == 16,
        manifest,
    })
}

/// Disposition des objets d'une cartouche d'exemple en **grille × couches**
/// (ADR-074) : `objects[i]` = (largeur de l'objet en pixels, sprites
/// matériels sur chacune de ses lignes, nombre de sprites). Les objets sont
/// rangés de gauche à droite sur des étagères séparées de 8 pixels ; un objet
/// passe à l'étagère suivante s'il dépasserait le bord droit (256) ou
/// `per_line` sprites sur une de ses lignes (sprites des objets de la même
/// étagère compris). Arrêt au bas de l'écran (192 lignes) ou au 32ᵉ sprite.
/// Chaque position est au plus (255, 191) moins la taille de l'objet : aucune
/// tuile n'a donc un octet Y de 208.
///
/// ```
/// use sprite_formats::export::grid_rom_layout;
/// // Deux objets de 32×32 à 2 sprites par ligne : côte à côte (4 par ligne).
/// let row = vec![2; 32];
/// let objects = [(32, row.clone(), 4), (32, row.clone(), 4), (32, row, 4)];
/// assert_eq!(grid_rom_layout(&objects, 4), vec![(8, 8), (48, 8), (8, 48)]);
/// ```
pub fn grid_rom_layout(objects: &[(u32, Vec<usize>, usize)], per_line: usize) -> Vec<(u8, u8)> {
    let mut lines = vec![0usize; 192];
    let (mut x, mut y, mut shelf) = (8u32, 8u32, 0u32);
    let mut total = 0usize;
    let mut out = Vec::new();
    for (w, rows, k) in objects {
        let h = rows.len() as u32;
        if total + k > 32 {
            break;
        }
        let fits = |x: u32, y: u32, lines: &[usize]| {
            x + w <= 256
                && y + h <= 192
                && rows
                    .iter()
                    .enumerate()
                    .all(|(l, n)| lines[y as usize + l] + n <= per_line)
        };
        if !fits(x, y, &lines) {
            (x, y, shelf) = (8, y + shelf + 8, 0);
            if !fits(x, y, &lines) {
                break;
            }
        }
        for (l, n) in rows.iter().enumerate() {
            lines[y as usize + l] += n;
        }
        out.push((x as u8, y as u8));
        x += w + 8;
        shelf = shelf.max(h);
        total += k;
    }
    out
}

/// `msx1-rom` en **grille × couches** (ADR-074) : les sprites matériels de
/// chaque frame (tuiles occupées, dans l'ordre des numéros, données de
/// `msx1-patterns`) sont placés à la position de l'objet plus leur décalage,
/// les objets étant disposés par [`grid_rom_layout`] (4 sprites par ligne au
/// plus, 32 en tout). Taille des sprites (registre 1) : celle des tuiles.
fn msx1_grid_rom(
    ctx: &ExportContext<'_>,
    frames: &[ScopedFrame<'_>],
    decomposed: &[Vec<sprite_hardware::compose::LayerFrame>],
) -> Result<TmsRomSprites, FormatError> {
    let tile = frames.first().map_or(sprite_core::Size::new(16, 16), |f| {
        sprite_hardware::validate::hardware_sprite_size(ctx.mode, f.sprite.size)
    });
    let objects: Vec<(u32, Vec<usize>, usize)> = frames
        .iter()
        .zip(decomposed)
        .map(|(f, layers)| {
            let size = f.sprite.size;
            let mut rows = vec![0usize; size.height as usize];
            for l in layers {
                let y0 = l.offset.y.max(0) as usize;
                for n in rows.iter_mut().skip(y0).take(tile.height as usize) {
                    *n += 1;
                }
            }
            (size.width, rows, layers.len())
        })
        .collect();
    let layout = grid_rom_layout(&objects, 4);
    let mut pat = Vec::new();
    let mut placed = Vec::new();
    for (layers, &(x, y)) in decomposed.iter().zip(&layout) {
        for l in layers {
            let patn = (pat.len() / 8) as u8;
            pat.extend(msx1::encode_pattern(&l.frame)?);
            let colour = l.palette.entries.get(1).map_or(15, |c| c.0) as u8;
            placed.push((
                x.saturating_add(l.offset.x.clamp(0, 255) as u8),
                y.saturating_add(l.offset.y.clamp(0, 255) as u8),
                patn,
                colour,
            ));
        }
    }
    let shown = layout.len();
    let manifest = tr!(
        "exemple.asm : {shown} objet(s) composé(s) affiché(s) en grille × couches, {} sprite(s) matériel(s) (tuiles de {}×{}) ; chaque tuile à la position de l'objet + son décalage, au plus 4 sprites par ligne et 32 en tout.",
        placed.len(),
        tile.width,
        tile.height
    );
    Ok(TmsRomSprites {
        patterns: pat,
        placed,
        size16: tile.width == 16,
        manifest,
    })
}

// ---------------------------------------------------------------------------
// TMS9918A/9928A : Graphic II logiciel et cartouche Coleco ADAM/ColecoVision
// ---------------------------------------------------------------------------

/// Machines dotées du VDP TMS9918A/9928A/9929A (même mémoire vidéo).
fn is_tms_vdp_machine(machine: &str) -> bool {
    matches!(machine, "msx1" | "ti99" | "coleco-adam")
}

/// Statut de `tms-graphic2` et de `coleco-rom` : vecteurs de référence,
/// décodage par le modèle d'écran, assemblage par sjasmplus et
/// `sprite-verify adam` (MAME 0.264, pilote `adam`, ROM de l'utilisateur).
const COLECO_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Motifs du fond du programme d'exemple Graphic II (lignes paires,
/// impaires).
pub const TMS_G2_BACKGROUND: [u8; 2] = [0xAA, 0x55];

/// Octet de couleur du fond du programme d'exemple Graphic II : bits à 1 en
/// bleu foncé (code 4), bits à 0 en gris (code 14).
pub const TMS_G2_BACKGROUND_COLOUR: u8 = 0x4E;

/// Positions (colonne de segments, ligne) d'une frame de `columns` segments
/// sur `height` lignes dans le programme d'exemple Graphic II : (2, 16),
/// puis une seconde copie décalée de `columns + 2` colonnes et de 5 lignes
/// (ligne non multiple de 8 : segments à cheval sur deux cellules) si elle
/// tient à l'écran (32 colonnes, 192 lignes).
///
/// ```
/// use sprite_formats::export::tms_g2_example_positions;
/// assert_eq!(tms_g2_example_positions(2, 16), vec![(2, 16), (6, 21)]);
/// assert_eq!(tms_g2_example_positions(32, 192), vec![(0, 0)]);
/// ```
pub fn tms_g2_example_positions(columns: u32, height: u32) -> Vec<(u8, u8)> {
    let first = if columns + 2 <= 32 && height + 16 <= 192 {
        (2, 16)
    } else {
        (0, 0)
    };
    let mut out = vec![first];
    let second = (first.0 + columns + 2, first.1 + 5);
    if second.0 + columns <= 32 && second.1 + height <= 192 {
        out.push(second);
    }
    out.into_iter().map(|(c, l)| (c as u8, l as u8)).collect()
}

/// TMS9918A/9928A Graphic II : sprite logiciel masqué (`tms-graphic2`).
pub struct TmsGraphic2;

impl Exporter for TmsGraphic2 {
    fn id(&self) -> &'static str {
        "tms-graphic2"
    }
    fn name(&self) -> &'static str {
        t(
            "TMS9928A (Coleco ADAM) : sprite Graphic II masqué, motifs et couleurs par segment de 8×1",
        )
    }
    fn status(&self) -> ExportStatus {
        COLECO_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, pour chaque ligne du sprite (de haut en bas) et chaque segment de 8×1 pixels (de \
         gauche à droite), 4 octets : masque (bit à 1 = pixel transparent), données (bit 7 = pixel de \
         gauche, 0 sous un pixel transparent), couleur AND, couleur OR. Affichage : motif = (motif AND \
         masque) OR données dans la table des motifs, couleur = (couleur AND couleur_and) OR couleur_or \
         dans la table des couleurs, à l'offset 256 × (ligne / 8) + 8 × colonne + (ligne mod 8) quand la \
         table des noms contient 0 à 255 dans chaque tiers. Octet de couleur : quartet haut = bits à 1, \
         quartet bas = bits à 0 ; 2 couleurs : la plus fréquente sur les bits à 0 ; une seule : quartet \
         haut seulement ; segment transparent : $FF, $00, $FF, $00. Codes 1 à 15 (jamais 0, transparent). \
         4 octets par segment. Position : colonne au segment près (8 pixels), ligne au pixel près. Routine \
         d'affichage et cartouche d'exemple : voir coleco-rom.",
        )
    }
    fn status_for(&self, machine: &str, _mode: &str) -> ExportStatus {
        // Même VDP ; ADAM, ColecoVision (MAME) et MSX1 (msxec, openMSX)
        // exécutés en émulateur, pas le TI-99/4A (ni ROM ni programme
        // d'exemple pour lui ; ADR-079).
        if machine == "ti99" {
            ExportStatus::TestedByVectors
        } else {
            self.status()
        }
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_tms_vdp_machine(machine) && mode == "sw-graphic2"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut records = Vec::new();
        // Le nom et la description de l'exporteur datent de l'ADAM : ils
        // restent inchangés (manifestes de l'ADAM identiques) ; la machine
        // et son programme d'exemple sont précisés ici pour les autres.
        let mut manifest = tms_graphic2_machine_lines(ctx.machine.id);
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = tms_graphic2::encoded_len(sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(tms_graphic2::encode_frame(&cc, f.frame)?);
            }
            let name = format!("{}_{}.g2s", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} segment(s) par ligne, {} frame(s) de {len} octets",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                sprite.size.width / 8,
                frames.len()
            ));
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Lignes de manifeste de `tms-graphic2` propres à la machine : rien pour
/// le Coleco ADAM (manifeste d'origine, ADR-078) ; accès au VDP et
/// programme d'exemple pour le MSX1 et le TI-99/4A (ADR-079).
fn tms_graphic2_machine_lines(machine: &str) -> Vec<String> {
    match machine {
        "msx1" => vec![tr!(
            "Machine : MSX1 (SCREEN 2 ; TMS9918A, 9928A ou 9929A) ; VDP sur les ports $98 (données) et $99 (contrôle) ; SCREEN 2 du MSX-BASIC remplit la table des noms de 0 à 255 par tiers (motifs en &H0000, couleurs en &H2000) ; routine et cartouche d'exemple : msx1-g2-rom."
        )],
        "ti99" => vec![tr!(
            "Machine : TI-99/4A (« bitmap mode » ; TMS9918A, TMS9929A sur les versions PAL ; absent du TMS9918 du TI-99/4) ; VDP en mémoire : >8C00 écriture des données, >8C02 adresse et registres, >8800 lecture des données, >8802 état ; aucun programme d'exemple : données seules, non exécutées en émulateur (validé par tests)."
        )],
        _ => Vec::new(),
    }
}

/// Plus grande frame `tms-graphic2` (octets) que la cartouche MSX1
/// d'exemple accepte : la cartouche de 16 Ko en `&4000` contient aussi le
/// programme (moins de 1 Ko) ; l'assembleur le revérifie (`ASSERT`).
pub const MSX1_G2_MAX_DATA: usize = 15 * 1024;

/// MSX1 : cartouche d'exemple en Graphic II (SCREEN 2) affichant un sprite
/// logiciel masqué (`msx1-g2-rom`, ADR-079).
pub struct Msx1G2Rom;

impl Exporter for Msx1G2Rom {
    fn id(&self) -> &'static str {
        "msx1-g2-rom"
    }
    fn name(&self) -> &'static str {
        t(
            "MSX1 : cartouche d'exemple Graphic II (.rom, sjasmplus) affichant un sprite logiciel masqué",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.asm (sjasmplus → exemple.rom, cartouche de 16 Ko en &4000, en-tête « AB ») : programme le VDP \
         TMS9918A en Graphic II (SCREEN 2 ; ports &98 données, &99 contrôle ; noms &1800 remplis de 0 à 255 \
         par tiers, couleurs &2000, motifs &0000, table des sprites terminée par &D0), écran éteint pendant \
         les écritures, interruptions masquées, puis fond rayé et première frame tms-graphic2 affichée deux \
         fois par la routine tms_g2_draw (fournie aussi seule dans tms_g2_draw.asm, la même que celle de \
         coleco-rom : Z80, ports et tables en constantes). Frame de 15 Ko au plus (cartouche de 16 Ko) ; \
         au-delà, l'export est refusé : exporter les données tms-graphic2 seules. Vérifié dans msxec et \
         openMSX (C-BIOS MSX1) : sprite-verify msx1.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "msx1" && mode == "sw-graphic2"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = tms_graphic2::encode_frame(&cc, f.frame)?;
        if data.len() > MSX1_G2_MAX_DATA {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} », frame {} : {} octets de données Graphic II, la cartouche MSX1 d'exemple de 16 Ko en accepte {} au plus ; réduisez le sprite ou exportez les données seules (tms-graphic2)",
                f.sprite.name,
                f.frame_index,
                data.len(),
                MSX1_G2_MAX_DATA
            )));
        }
        let size = f.frame.size();
        let (columns, height) = (size.width / 8, size.height);
        let positions = tms_g2_example_positions(columns, height);
        let dn = format!("{}_exemple.g2s", ctx.base);
        let program = crate::asm::msx1_g2_example_rom(&crate::asm::Msx1G2Example {
            rom: "exemple.rom",
            backdrop: 1,
            data: &dn,
            background: TMS_G2_BACKGROUND,
            colour: TMS_G2_BACKGROUND_COLOUR,
            columns: columns as u8,
            height: height as u8,
            positions: &positions,
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(c, l)| tr!("colonne {c}, ligne {l}"))
            .collect();
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "tms_g2_draw.asm".into(),
                    bytes: crate::asm::TMS_G2_DRAW.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: "exemple.asm".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![
                tr!("tms_g2_draw.asm : routine tms_g2_draw."),
                tr!(
                    "exemple.asm : « {} », frame {}, {columns} segment(s) × {height} ligne(s), en {} ; fond : motifs ${:02X}/${:02X}, couleur ${:02X}, registre 7 = $01.",
                    f.sprite.name,
                    f.frame_index,
                    places.join(" ; "),
                    TMS_G2_BACKGROUND[0],
                    TMS_G2_BACKGROUND[1],
                    TMS_G2_BACKGROUND_COLOUR
                ),
            ],
            records: Vec::new(),
        })
    }
}

/// Cartouche d'exemple ColecoVision / Coleco ADAM (sjasmplus) : sprites
/// matériels ou Graphic II.
pub struct ColecoRom;

impl Exporter for ColecoRom {
    fn id(&self) -> &'static str {
        "coleco-rom"
    }
    fn name(&self) -> &'static str {
        t(
            "Coleco ADAM / ColecoVision : cartouche d'exemple (.rom, sjasmplus) affichant les sprites",
        )
    }
    fn status(&self) -> ExportStatus {
        COLECO_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.asm (sjasmplus → exemple.rom, cartouche de 8 à 32 Ko en $8000, en-tête $55 $AA : OS7 la \
         lance sans écran titre, sur l'ADAM comme sur le ColecoVision) : programme le VDP TMS9928A en \
         Graphic II (ports $BE données, $BF contrôle ; noms $1800, couleurs $2000, motifs $0000, attributs \
         des sprites $1B00, motifs des sprites $3800), écran éteint pendant les écritures, puis : sprites \
         matériels (motifs msx1-patterns, 4 par ligne, 32 au plus ; plans et tuiles des sprites composés \
         comme msx1-rom) ou, en Graphic II, fond rayé et première frame tms-graphic2 affichée deux fois \
         par la routine tms_g2_draw (fournie aussi seule dans tms_g2_draw.asm : Z80, ports et tables en \
         constantes, donc réutilisable sur MSX). Interruption du VDP coupée. Vérifié dans MAME (pilote \
         adam) : sprite-verify adam.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "coleco-adam" && matches!(mode, "hw-sprite" | "hw-composite" | "sw-graphic2")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if ctx.mode.kind == sprite_hardware::model::SpriteKind::Hardware {
            let s = tms_rom_sprites(ctx)?;
            let pn = format!("{}.pat", ctx.base);
            let program = crate::asm::coleco_example_rom(&crate::asm::ColecoExample {
                rom: "exemple.rom",
                backdrop: 1,
                content: crate::asm::ColecoContent::Sprites {
                    patterns: &pn,
                    size16: s.size16,
                    sprites: &s.placed,
                },
            });
            return Ok(ExportOutput {
                files: vec![
                    OutputFile {
                        name: pn,
                        bytes: s.patterns,
                    },
                    OutputFile {
                        name: "exemple.asm".into(),
                        bytes: program.into_bytes(),
                    },
                ],
                manifest: vec![s.manifest],
                records: Vec::new(),
            });
        }
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = tms_graphic2::encode_frame(&cc, f.frame)?;
        let size = f.frame.size();
        let (columns, height) = (size.width / 8, size.height);
        let mut files = vec![OutputFile {
            name: "tms_g2_draw.asm".into(),
            bytes: crate::asm::TMS_G2_DRAW.as_bytes().to_vec(),
        }];
        let mut manifest = vec![tr!("tms_g2_draw.asm : routine tms_g2_draw.")];
        // Une frame de l'écran entier (256×192) fait 24 576 octets : elle
        // tient toujours dans la cartouche de 32 Ko avec le programme
        // (l'assembleur le vérifie : ASSERT de fin de cartouche).
        let positions = tms_g2_example_positions(columns, height);
        let dn = format!("{}_exemple.g2s", ctx.base);
        let program = crate::asm::coleco_example_rom(&crate::asm::ColecoExample {
            rom: "exemple.rom",
            backdrop: 1,
            content: crate::asm::ColecoContent::Graphic2 {
                data: &dn,
                background: TMS_G2_BACKGROUND,
                colour: TMS_G2_BACKGROUND_COLOUR,
                columns: columns as u8,
                height: height as u8,
                positions: &positions,
            },
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(c, l)| tr!("colonne {c}, ligne {l}"))
            .collect();
        manifest.push(tr!(
            "exemple.asm : « {} », frame {}, {columns} segment(s) × {height} ligne(s), en {} ; fond : motifs ${:02X}/${:02X}, couleur ${:02X}, registre 7 = $01.",
            f.sprite.name,
            f.frame_index,
            places.join(" ; "),
            TMS_G2_BACKGROUND[0],
            TMS_G2_BACKGROUND[1],
            TMS_G2_BACKGROUND_COLOUR
        ));
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.asm".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export SmartBASIC du Coleco ADAM.
const ADAM_SMARTBASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "Graphic II : tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
    ExportOption {
        name: "agrandi",
        description: ts!("sprites matériels agrandis ×2 (oui/non)"),
        default: ts!("non"),
    },
];

/// Statut de `adam-smartbasic` : vecteur de référence, routine comparée à
/// sjasmplus, disquette EOS relue, et `sprite-verify adam-smartbasic`
/// (MAME 0.264, SmartBASIC v1.0 de l'utilisateur, programmes chargés depuis
/// la disquette exportée, écran entier identique au modèle, le 12/12/2026).
const ADAM_SMARTBASIC_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Coleco ADAM : programme SmartBASIC v1.0 (routine Z80 qui appelle EOS,
/// ADR-080).
pub struct AdamSmartBasic;

impl Exporter for AdamSmartBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "adam-smartbasic"
    }
    fn name(&self) -> &'static str {
        t(
            "Coleco ADAM : programme SmartBASIC v1.0 (sprites matériels ou Graphic II, routine EOS en DATA)",
        )
    }
    fn status(&self) -> ExportStatus {
        ADAM_SMARTBASIC_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Programme SmartBASIC v1.0 en texte (.bas) et disquette EOS de 160 Ko (.dsk : programme de type A, \
         LOAD NOM,D6 puis RUN, SmartBASIC dans le lecteur 1). SmartBASIC n'a aucune instruction pour le VDP : le \
         programme vérifie la version (PEEK de la bannière), réserve la zone 27712– par LOMEM:, y poke depuis \
         des DATA à somme de contrôle une routine Z80 de 339 octets (adam_sb.asm) qui appelle WRITE_VRAM, \
         READ_VRAM et WRITE_REGISTER d'EOS (CALL), puis passe en HGR2 (Graphic II : couleurs $0000, motifs \
         $2000). Sprites matériels : motifs msx1-patterns en $3800, R1 = $C2 (16×16), 32 attributs cachés en \
         $1F80 ; H=premier sprite:S=sprite:F=frame:X:Y:GOSUB place chaque sprite matériel de l'objet (plans, \
         grille × couches ; Y ≥ 192 cache). Graphic II : frames tms-graphic2 dans une table en RAM, \
         S:F:C=colonne 0–31:L=ligne 0–191:T=tampon:GOSUB affiche masqué (motif et couleur AND/OR par \
         segment), T:GOSUB restaure le fond ; appel hors de l'écran ignoré. Vérifié dans MAME (pilote adam, \
         SmartBASIC v1.0) : sprite-verify adam-smartbasic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "coleco-adam" && matches!(mode, "hw-sprite" | "hw-composite" | "sw-graphic2")
    }
    fn options(&self) -> &'static [ExportOption] {
        ADAM_SMARTBASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::adam::{Content, Example, G2Sprite, Params, program};
        let first = ctx
            .sprites
            .first()
            .map(|r| ctx.project.sprite(*r))
            .transpose()?
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let (start, step) = crate::basic::numbering(ctx.options, crate::basic::adam::MAX_LINE)?;
        let title = format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            crate::basic::basic_ascii(t(ctx.machine.name))
        );
        let example = ctx.options.flag("exemple", true)?.then(|| Example {
            fps: first.animations.first().map_or(8.0, |a| a.fps),
        });
        let hardware = ctx.mode.kind == sprite_hardware::model::SpriteKind::Hardware;
        let mut manifest = Vec::new();
        let hw_sprites;
        let g2_sprites;
        let content = if hardware {
            hw_sprites = msx_basic_sprite_data(ctx, crate::basic::msx::SpriteMode::Mode1)?;
            let side = sprite_hardware::validate::hardware_sprite_size(ctx.mode, first.size).width;
            if side != 8 && side != 16 {
                return Err(FormatError::Unsupported(tr!(
                    "sprites de {side}×{side} (8×8 ou 16×16 attendus)"
                )));
            }
            Content::Hardware {
                size16: side == 16,
                magnified: ctx.options.flag("agrandi", false)?,
                sprites: &hw_sprites,
            }
        } else {
            let range = frame_range(ctx.options)?;
            let mut list = Vec::new();
            for &sref in &ctx.sprites {
                let sprite = ctx.project.sprite(sref)?;
                let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
                let frames = basic_frames(ctx, sref, sprite, range)?;
                let encoded = frames
                    .iter()
                    .map(|f| tms_graphic2::encode_frame(&cc, f.frame))
                    .collect::<Result<Vec<_>, _>>()?;
                list.push(G2Sprite {
                    name: crate::basic::ascii_text(&sprite.name),
                    columns: (sprite.size.width / 8).min(255) as u8,
                    height: sprite.size.height.min(255) as u8,
                    frames: encoded,
                });
            }
            g2_sprites = list;
            Content::Graphic2 {
                sprites: &g2_sprites,
                slots: crate::basic::slots(ctx.options)?,
            }
        };
        let g = program(&Params {
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            content,
            example,
            title: &title,
        })?;
        let file = crate::native::adam_dsk::file_name(&ctx.base);
        let dsk = crate::native::adam_dsk::build(
            &file,
            &[crate::native::adam_dsk::EosFile {
                name: file.clone(),
                kind: b'A',
                bytes: g.file(),
            }],
        )?;
        let m = g.memory;
        manifest.push(tr!(
            "{}.bas : SmartBASIC v1.0, {} ; DATA en {} ; mémoire estimée : programme {} octets, zone réservée {} (routine en 27712, LOMEM: {}), variables {}, marge {} : {} sur {}.",
            ctx.base,
            match content {
                Content::Hardware { .. } => t("HGR2 et sprites matériels du TMS9928A"),
                Content::Graphic2 { .. } => t("HGR2 (Graphic II), sprites logiciels masqués"),
            },
            g.data.label(),
            m.program,
            m.reserved,
            g.lomem,
            m.variables,
            m.margin,
            m.total(),
            m.limit
        ));
        match content {
            Content::Hardware {
                sprites, size16, ..
            } => {
                for (n, s) in sprites.iter().enumerate() {
                    let colours: Vec<String> = (0..s.plane_count())
                        .map(|r| {
                            let c = s.planes.get(r).copied().unwrap_or(s.color);
                            let (dx, dy) = s.offsets.get(r).copied().unwrap_or((0, 0));
                            tr!("couleur {c} en (+{dx}, +{dy})")
                        })
                        .collect();
                    manifest.push(tr!(
                        "sprite {n} : « {} », {} frame(s), {} sprite(s) matériel(s) par frame, motifs {} à {} ({}×{}) : {}",
                        s.name,
                        s.frame_count(),
                        s.plane_count(),
                        g.firsts[n],
                        g.firsts[n] + s.patterns.len() as u32 - 1,
                        if size16 { 16 } else { 8 },
                        if size16 { 16 } else { 8 },
                        colours.join(", ")
                    ));
                }
                manifest.push(tr!(
                    "afficher : H=premier sprite matériel (0–31):S=sprite:F=frame:X=0–255:Y=0–191:GOSUB {} ; le sprite matériel H+r reçoit Y−1 (255 pour la ligne 0), X, motif, couleur ; une tuile au-delà de la ligne 191 ou de la colonne 255 est cachée (Y = 209) ; Y ≥ 192 cache l'objet ; 4 sprites par ligne au plus.",
                    g.show_line
                ));
            }
            Content::Graphic2 { sprites, slots } => {
                for (n, s) in sprites.iter().enumerate() {
                    manifest.push(tr!(
                        "sprite {n} : « {} », {} segment(s) × {} ligne(s), {} frame(s) de {} octets en {}.",
                        s.name,
                        s.columns,
                        s.height,
                        s.frames.len(),
                        s.frames.first().map_or(0, Vec::len),
                        g.firsts[n]
                    ));
                }
                manifest.push(tr!(
                    "afficher : S=sprite:F=frame:C=colonne 0–31:L=ligne 0–191{}:GOSUB {} ; motif = (motif AND masque) OR données, couleur = (couleur AND couleur_and) OR couleur_or ; sprite entier à l'écran, sinon rien n'est dessiné.",
                    if slots > 0 { t(":T=tampon") } else { "" },
                    g.show_line
                ));
                if let (Some(l), Some((at, size))) = (g.restore_line, g.slots) {
                    manifest.push(tr!(
                        "fonds : {slots} tampon(s) de {size} octets en {at} ; T=tampon:GOSUB {l} restaure ce qu'un affichage avec ce tampon a recouvert (une seconde fois : rien ; T hors de 0–{} : aucune sauvegarde).",
                        slots - 1
                    ));
                }
            }
        }
        if let Some(l) = g.example_line {
            manifest.push(tr!(
                "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées (délai par boucle FOR), puis une touche rend le mode texte."
            ));
        }
        manifest.push(tr!(
            "{}.dsk : disquette EOS de 160 Ko (volume et fichier {file}, type A) ; SmartBASIC dans le lecteur 1 (D5), cette disquette dans le lecteur 2 : LOAD {file},D6 puis RUN. Sans second lecteur : la saisir au clavier (ou la coller dans l'émulateur).",
            ctx.base
        ));
        manifest.push(tr!(
            "adam_sb.asm : source de la routine (sjasmplus), pour information : le programme la charge lui-même."
        ));
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.dsk", ctx.base),
                    bytes: dsk,
                },
                OutputFile {
                    name: "adam_sb.asm".into(),
                    bytes: crate::basic::adam::ROUTINE_SOURCE.as_bytes().to_vec(),
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Cartouche MSX1.
pub static MSX1_ROM: MsxRom = MsxRom(false);
/// Cartouche MSX2.
pub static MSX2_ROM: MsxRom = MsxRom(true);

/// Amiga AGA : structures de sprites larges et palette 24 bits.
pub struct AmigaAgaSprites;

impl Exporter for AmigaAgaSprites {
    fn id(&self) -> &'static str {
        "amiga-aga-sprite"
    }
    fn name(&self) -> &'static str {
        t("Amiga AGA : structures de sprites 16/32/64 pixels et palette 24 bits")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Une structure par frame (paire pair puis impair en mode attaché), à placer en mémoire Chip alignée \
         sur l'unité de lecture u = largeur/8 octets (2, 4 ou 8) : ligne de contrôle de 2 unités (SPRxPOS au \
         début de la 1re, SPRxCTL au début de la 2e, autres mots à 0 ; HSTART sur 11 bits en unités de \
         35 ns, VSTART/VSTOP sur 10 bits : bits SV9/EV9/SH1/SH0 de SPRxCTL), puis par ligne une unité \
         SPRxDATA et une unité SPRxDATB, enfin deux unités nulles. FMODE bits 3–2 : 00 (16), 01 (32), \
         11 (64). Fichier .pal : pour chaque entrée, mot des bits forts (BPLCON3.LOCT = 0) puis mot des \
         bits faibles (LOCT = 1). Registres : ESPRM/OSPRM × 16 + paire × 4 + index (17–19 avec BPLCON4 = \
         $0011) ; attaché : OSPRM × 16 + index. Vérifié dans FS-UAE 3.0.3 (A1200 : 16, 32, 64 pixels, attaché \
         64, BPLCON4 $0011/$0022/$0033, couleurs 24 bits).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        use sprite_hardware::profiles::amiga::aga;
        machine == "amiga-aga"
            && (aga::layout(mode).is_some() || aga::composite_width(mode).is_some())
    }
    fn options(&self) -> &'static [ExportOption] {
        AGA_SPRITE_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if sprite_hardware::profiles::amiga::aga::composite_width(ctx.mode.id).is_some() {
            return amiga_columns(ctx);
        }
        let (width, attached) = sprite_hardware::profiles::amiga::aga::layout(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode AGA inconnu")))?;
        let osprm = aga_osprm(ctx, attached)?;
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::new();
        let mut sizes = Vec::new();
        for f in &frames {
            let (h35, v) = (amiga::AGA_DEFAULT_HSTART35, amiga::DEFAULT_VSTART);
            if attached {
                let (even, odd) = amiga::encode_attached_aga(f.frame, width, h35, v)?;
                sizes.push(even.len() + odd.len());
                bytes.extend(even);
                bytes.extend(odd);
            } else {
                let b = amiga::encode_sprite_aga(f.frame, width, h35, v)?;
                sizes.push(b.len());
                bytes.extend(b);
            }
        }
        let fmode = sprite_hardware::profiles::amiga::aga::fmode_sprite_bits(width);
        let mut manifest = vec![tr!(
            "Largeur {width} pixels : FMODE bits 3–2 = ${fmode:04X} ; unité de lecture {} octets (alignement requis) ; position par défaut HSTART35 = ${:03X}, VSTART = ${:02X}.",
            width / 8,
            amiga::AGA_DEFAULT_HSTART35,
            amiga::DEFAULT_VSTART
        )];
        if attached {
            manifest.push(tr!("Sprites attachés : structure du sprite pair (bits 0–1) suivie de celle du sprite impair (bits 2–3, ATTACH)."));
        }
        let mut offset = 0;
        for (i, (f, n)) in frames.iter().zip(&sizes).enumerate() {
            manifest.push(tr!(
                "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets",
                f.label()
            ));
            offset += n;
        }
        let name = format!("{}.spr", ctx.base);
        let mut files = vec![OutputFile {
            name: name.clone(),
            bytes,
        }];
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let codes: Vec<u32> = cc.codes.iter().map(|c| c.0).collect();
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: amiga::encode_palette_aga(&codes),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, {} entrées × 2 mots (forts, faibles) ; entrée i → registre {} + i avec BPLCON4 = ${:04X}.",
                codes.len(),
                16 * osprm,
                aga_bplcon4(osprm)
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records: vec![(name, offsets(sizes))],
        })
    }
}

/// Options de `amiga-aga-sprite` : banque OSPRM des paires attachées.
const AGA_SPRITE_OPTIONS: &[ExportOption] = &[ExportOption {
    name: "osprm",
    description: ts!(
        "banque de couleurs des paires attachées (OSPRM, bits 3–0 de BPLCON4) : 0 à 15, registres OSPRM × 16 + 1…15 ; modes attachés et colonnes seulement"
    ),
    default: ts!("1 (registres 17–31, BPLCON4 = $0011)"),
}];

/// Banque OSPRM demandée (option `osprm`, 1 par défaut) : bits 3–0 de
/// `BPLCON4`, banque de 16 registres de **toutes** les paires attachées
/// (spécification AA ; vérifié dans FS-UAE, cibles `aga` et
/// `aga-composite`). Refusée pour les sprites simples, dont les sprites pairs
/// lisent en plus la banque ESPRM.
///
/// # Erreurs
/// Valeur hors de 0–15, ou option donnée pour un mode de sprites simples.
fn aga_osprm(ctx: &ExportContext<'_>, attached: bool) -> Result<u32, FormatError> {
    if !attached && ctx.options.get("osprm").is_some() {
        return Err(FormatError::Unsupported(tr!(
            "option osprm : réservée aux sprites attachés et aux colonnes attachées (les sprites simples lisent aussi la banque ESPRM)"
        )));
    }
    ctx.options.number("osprm", 1, 0..=15)
}

/// Valeur de `BPLCON4` écrite dans le manifeste : `BPLAM = 0`, ESPRM = 1
/// (valeur par défaut, sans effet sur les paires attachées), OSPRM.
fn aga_bplcon4(osprm: u32) -> u16 {
    0x0010 | (osprm & 15) as u16
}

/// Oric : sprite HIRES masqué.
pub struct OricHires;

impl Exporter for OricHires {
    fn id(&self) -> &'static str {
        "oric-hires"
    }
    fn name(&self) -> &'static str {
        t("Oric-1/Atmos : sprite HIRES masqué (cellules de 6 pixels)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, ligne par ligne : les w octets de masque puis les w octets de données (w = largeur / 6). \
         Donnée : $40 (bit 6 à 1, jamais un attribut) + pixels, bit 5 = pixel de gauche, 1 = encre, \
         0 = papier ; masque : bit 7 et bits des pixels transparents à 1. Affichage : écran = (écran AND \
         masque) OR donnée, sur des cellules de données (pas sur un attribut série). Les couleurs sont celles \
         des attributs de la ligne à cet endroit (encre 7 et papier 0 par défaut). Vérifié dans Oricutron (Atmos).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "oric" && mode == "sw-hires"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let cells = sprite.size.width / 6;
            let len = (cells * 2 * sprite.size.height) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(oric::encode_frame(f.frame, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.ohr", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {cells} cellule(s) par ligne, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Oric : routine 6502 + cassette d'exemple.
pub struct OricAsm;

impl Exporter for OricAsm {
    fn id(&self) -> &'static str {
        "oric-asm"
    }
    fn name(&self) -> &'static str {
        t("Oric-1/Atmos : routine 6502 d'affichage masqué (vasm) + cassette .tap d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "oric_draw.s : routine oric_draw_masked (6502, vasm6502_oldstyle) : page zéro $F0/$F1 = données \
         oric-hires d'une frame, $F2/$F3 = adresse écran ($A000 + 40 × ligne + cellule), $F4 = largeur en \
         cellules, $F5 = hauteur ; détruit A, Y, $F0–$F9. exemple.s : vasm6502_oldstyle -Fbin -o \
         exemple.tap exemple.s produit une cassette complète (code en $0500, démarrage automatique) qui \
         passe en HIRES ($1E en $BFDF), place un attribut d'encre en début de ligne et affiche la première \
         frame. Vérifié dans Oricutron (Atmos, ROM 1.1b).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        OricHires.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = oric::encode_frame(f.frame, ctx.mode.transparency)?;
        let dn = format!("{}.ohr", ctx.base);
        let size = f.frame.size();
        let program = crate::asm::oric_example_tap(&crate::asm::OricExample {
            data: &dn,
            cells: (size.width / 6) as u8,
            height: size.height.min(200) as u8,
            fill: 0x40,
            line_attrs: &[(3, 0)],
            positions: &[(60, 10)],
            name: "SPRITES",
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "oric_draw.s".into(),
                    bytes: crate::asm::ORIC_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, ligne 60, cellule 10 ; encre jaune (attribut 3 en cellule 0), papier noir.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

// ---------------------------------------------------------------------------
// Commodore Plus/4, C16 et C116 (TED)
// ---------------------------------------------------------------------------

/// Statut des exports Plus/4 (le même pour les deux modes) : vecteurs de
/// référence, programme assemblé, et `sprite-verify plus4` (VICE 3.7.1
/// `xplus4`, noyau PAL 318004-03, modèles Plus/4 et C16, haute résolution et
/// multicolore : écran entier identique au modèle, le 12/12/2026).
const PLUS4_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Mode bitmap du TED d'un contexte d'export.
fn plus4_mode(ctx: &ExportContext<'_>) -> Result<plus4::Plus4Mode, FormatError> {
    plus4::Plus4Mode::from_mode_id(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(tr!("mode {} inconnu", ctx.mode.id)))
}

/// Sprite bitmap masqué du TED (Plus/4, C16, C116).
pub struct Plus4Bitmap;

impl Exporter for Plus4Bitmap {
    fn id(&self) -> &'static str {
        "plus4-bitmap"
    }
    fn name(&self) -> &'static str {
        t("Plus/4 et C16 : sprite bitmap masqué + attributs de cellule (TED)")
    }
    fn status(&self) -> ExportStatus {
        PLUS4_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, cellules de 8×8 pixels (haute résolution) ou de 4×8 pixels doubles (multicolore), \
         ligne de cellules par ligne de cellules : pour chaque cellule, 8 octets de masque puis 8 octets de \
         données (bit 7 = pixel de gauche ; masque 1 = pixel transparent ; écran = (écran AND masque) OR \
         données, dans l'ordre du bitmap du TED : 8 octets consécutifs par cellule) ; puis 4 octets par \
         cellule : luminance AND, luminance OR, couleur AND, couleur OR (matrice de luminance en base $FF14, \
         matrice de couleur en base + $400). Haute résolution : bit 1 = quartet haut de la couleur et \
         luminance bits 2–0, bit 0 = quartet bas et bits 6–4 (2 couleurs : la plus fréquente sur les bits \
         à 0). Multicolore : 00 = $FF15, 01 = quartet haut / bits 2–0, 10 = quartet bas / bits 6–4, 11 = \
         $FF16 ; les couleurs des entrées 0 et 1 de la palette sont codées 00 et 11. Une cellule sans pixel \
         opaque garde ses attributs ; une couleur seule ne remplace que les quartets « bit à 1 ». 20 octets \
         par cellule. Position : à la cellule près. Routine d'affichage : voir plus4-asm.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "plus4" && plus4::Plus4Mode::from_mode_id(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode = plus4_mode(ctx)?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = plus4::encoded_len(mode, sprite.size);
            let (cw, ch) = plus4::cells(mode, sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(plus4::encode_frame(mode, &cc, f.frame)?);
            }
            let name = format!("{}_{}.p4s", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {cw}×{ch} cellules, {} frame(s) de {len} octets (bitmap {} octets, puis attributs {} octets)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                16 * cw * ch,
                4 * cw * ch
            ));
            if mode == plus4::Plus4Mode::Multicolor {
                let (ff15, ff16) = plus4::shared_registers(&cc.codes);
                manifest.push(tr!(
                    "  registres communs : $FF15 = ${ff15:02X} (paire 00), $FF16 = ${ff16:02X} (paire 11)"
                ));
            }
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Routine 6502 d'affichage masqué Plus/4 + programme `.prg` d'exemple.
pub struct Plus4Asm;

impl Exporter for Plus4Asm {
    fn id(&self) -> &'static str {
        "plus4-asm"
    }
    fn name(&self) -> &'static str {
        t("Plus/4 et C16 : routine 6502 d'affichage masqué (vasm) + programme .prg d'exemple")
    }
    fn status(&self) -> ExportStatus {
        PLUS4_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "plus4_draw.s : routine plus4_draw_masked (6502, vasm6502_oldstyle) : page zéro $D0/$D1 = données \
         plus4-bitmap d'une frame, $D2/$D3 = adresse bitmap de la cellule en haut à gauche (base + 320 × \
         ligne + 8 × colonne), $D4/$D5 = adresse de luminance de cette cellule (base + 40 × ligne + \
         colonne ; couleur = + $400), $D6 = largeur et $D7 = hauteur en cellules ; détruit A, X, Y, \
         $D0–$DD. exemple.s : vasm6502_oldstyle -Fbin -o exemple.prg exemple.s produit un .prg chargé en \
         $1001 (ligne BASIC 10 SYS4109, LOAD puis RUN) qui masque les interruptions, remplit le bitmap \
         ($2000) et les matrices ($0800 luminance, $0C00 couleur), passe en mode bitmap ($FF06 bit 5, \
         $FF07 bit 4 en multicolore, $FF12 : bitmap en $2000 lu en RAM, $FF14 = $08) et affiche la \
         première frame ; le programme et ses données tiennent sous $2000, donc dans les 16 Ko d'un C16.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        Plus4Bitmap.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode = plus4_mode(ctx)?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = plus4::encode_frame(mode, &cc, f.frame)?;
        let (cw, ch) = plus4::cells(mode, f.frame.size());
        let mut files = vec![OutputFile {
            name: "plus4_draw.s".into(),
            bytes: crate::asm::PLUS4_DRAW_MASKED.as_bytes().to_vec(),
        }];
        let mut manifest = vec![tr!("plus4_draw.s : routine plus4_draw_masked.")];
        if data.len() > crate::asm::PLUS4_PRG_FRAME_MAX {
            manifest.push(tr!(
                "Pas de programme d'exemple : la première frame ({} octets) ne tient pas sous le bitmap ($2000) avec le programme (au plus {} octets, pour rester chargeable sur un C16).",
                data.len(),
                crate::asm::PLUS4_PRG_FRAME_MAX
            ));
            return Ok(ExportOutput {
                files,
                manifest,
                records: Vec::new(),
            });
        }
        let positions = plus4_example_positions(cw, ch);
        let multicolor = mode == plus4::Plus4Mode::Multicolor;
        let (ff15, ff16) = if multicolor {
            plus4::shared_registers(&cc.codes)
        } else {
            (0, 0)
        };
        let dn = format!("{}_exemple.p4s", ctx.base);
        let program = crate::asm::plus4_example_prg(&crate::asm::Plus4Example {
            data: &dn,
            multicolor,
            ff15,
            ff16,
            border: 0x00,
            pattern: PLUS4_PATTERN[usize::from(multicolor)],
            lum: PLUS4_BACKGROUND.0,
            col: PLUS4_BACKGROUND.1,
            cells: (cw as u8, ch as u8),
            positions: &positions,
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(c, r)| tr!("cellule ({c}, {r})"))
            .collect();
        manifest.push(tr!(
            "exemple.s : « {} », frame {}, {cw}×{ch} cellules, en {} ; fond : motif ${:02X}/${:02X}, luminance ${:02X}, couleur ${:02X}, bordure $00{}.",
            f.sprite.name,
            f.frame_index,
            places.join(", "),
            PLUS4_PATTERN[usize::from(multicolor)][0],
            PLUS4_PATTERN[usize::from(multicolor)][1],
            PLUS4_BACKGROUND.0,
            PLUS4_BACKGROUND.1,
            if multicolor {
                tr!(", $FF15 = ${ff15:02X}, $FF16 = ${ff16:02X}")
            } else {
                String::new()
            }
        ));
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export BASIC 3.5 (Plus/4, C16, C116).
const PLUS4_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
    ExportOption {
        name: "memoire",
        description: ts!(
            "machine visée : 16 (C16, C116 et Plus/4 ; 2 047 octets de BASIC après GRAPHIC), 64 (Plus/4 seulement) ou auto (16 si le programme y tient)"
        ),
        default: "auto",
    },
];

/// Statut de `plus4-basic` : vecteur de référence du programme, tokenisation
/// comparée à petcat, et `sprite-verify plus4-basic` (VICE 3.7.1 `xplus4`,
/// modèles Plus/4 et C16, haute résolution et multicolore : écran entier
/// identique au modèle, le 12/12/2026).
const PLUS4_BASIC_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Programme BASIC 3.5 (Plus/4, C16, C116) : table en RAM et `POKE`
/// masqués, sans code machine (ADR-077).
pub struct Plus4Basic;

impl Exporter for Plus4Basic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "plus4-basic"
    }
    fn name(&self) -> &'static str {
        t("Plus/4 et C16 : programme BASIC 3.5 sans code machine (GRAPHIC, POKE masqués)")
    }
    fn status(&self) -> ExportStatus {
        PLUS4_BASIC_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC 3.5 (.bas au format petcat, en minuscules) et .prg tokenisé (chargé en $1001, \
         LOAD puis RUN). GRAPHIC 1 (haute résolution) ou GRAPHIC 3 (multicolore ; COLOR 0 = $FF15, COLOR 3 \
         = $FF16) ; les cellules plus4-bitmap (20 octets : masque, données, luminance AND/OR, couleur \
         AND/OR) sont décodées de DATA à somme de contrôle (g = $00, h = $FF, sinon deux chiffres \
         hexadécimaux) dans une table en $0800 (écran texte, non affiché ; memoire=16, C16 et Plus/4) ou \
         sous $FD00 (memoire=64, Plus/4). Sous-programme d'affichage : s = sprite, f = frame, c = colonne \
         0–39, r = ligne 0–24 de cellule, t = tampon de fond, puis GOSUB ; écran = (écran AND masque) OR \
         données, attributs compris ; appel hors de l'écran ignoré. Restaurer : t, puis GOSUB. Vérifié \
         dans VICE (xplus4, Plus/4 et C16) : sprite-verify plus4-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        Plus4Bitmap.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        PLUS4_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::plus4::{Example, Memory, Params, SpriteData, program_auto};
        let mode = plus4_mode(ctx)?;
        let range = frame_range(ctx.options)?;
        let memory = Memory::from_option(ctx.options.get("memoire"))?;
        let mut sprites = Vec::new();
        let mut manifest = Vec::new();
        let mut shared: Option<(u8, u8)> = None;
        for (n, &sref) in ctx.sprites.iter().enumerate() {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            if mode == plus4::Plus4Mode::Multicolor {
                let regs = plus4::shared_registers(&cc.codes);
                match shared {
                    Some(first) if first != regs => {
                        return Err(FormatError::Unsupported(tr!(
                            "sprite « {} » : couleurs communes $FF15 = ${:02X}, $FF16 = ${:02X}, différentes de celles du premier sprite (${:02X}, ${:02X}) ; un écran multicolore n'en a qu'une paire",
                            sprite.name,
                            regs.0,
                            regs.1,
                            first.0,
                            first.1
                        )));
                    }
                    _ => shared = Some(regs),
                }
            }
            let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
                .into_iter()
                .enumerate()
                .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
                .map(|(_, f)| f)
                .collect();
            if frames.is_empty() {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : aucune frame dans l'intervalle demandé",
                    sprite.name
                )));
            }
            let encoded = frames
                .iter()
                .map(|f| plus4::encode_frame(mode, &cc, f.frame))
                .collect::<Result<Vec<_>, _>>()?;
            let cells = plus4::cells(mode, sprite.size);
            manifest.push(tr!(
                "sprite {n} : « {} », {}×{}, {}×{} cellules, {} frame(s) de {} octets dans la table",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                cells.0,
                cells.1,
                encoded.len(),
                plus4::CELL_BYTES * (cells.0 * cells.1) as usize
            ));
            sprites.push(SpriteData {
                cells,
                frames: encoded,
            });
        }
        let first = ctx
            .sprites
            .first()
            .map(|r| ctx.project.sprite(*r))
            .transpose()?
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let (start, step) =
            crate::basic::numbering(ctx.options, crate::native::plus4_prg::MAX_LINE)?;
        let title = format!(
            "{} - commodore plus/4",
            crate::basic::ascii_text(&ctx.project.name)
        );
        let slots = crate::basic::slots(ctx.options)?;
        let g = program_auto(
            &Params {
                mode,
                shared: shared.unwrap_or((0, 0)),
                sprites: &sprites,
                slots,
                memory: Memory::C16,
                start,
                step,
                example: ctx.options.flag("exemple", true)?.then(|| Example {
                    fps: first.animations.first().map_or(8.0, |a| a.fps),
                }),
                title: &title,
            },
            memory,
        )?;
        let m = g.memory;
        manifest.insert(
            0,
            tr!(
                "{}.bas, {}.prg : BASIC 3.5, {} ; {} ; programme {} octets, variables et tableaux {}, marge {} : {} octets sur {} ; table de {} octets en ${:04X}.",
                ctx.base,
                ctx.base,
                match mode {
                    plus4::Plus4Mode::Hires => t("GRAPHIC 1 (haute résolution)"),
                    plus4::Plus4Mode::Multicolor => t("GRAPHIC 3 (multicolore)"),
                },
                match g.target {
                    Memory::C16 => t("C16, C116 et Plus/4 (table dans l'écran texte)"),
                    Memory::Plus4 => t("Plus/4 seulement (64 Ko, fin du BASIC abaissée)"),
                },
                m.program,
                m.variables + m.arrays,
                m.margin,
                m.total(),
                m.limit,
                m.table,
                g.table
            ),
        );
        if let Some((ff15, ff16)) = shared {
            manifest.push(tr!(
                "couleurs communes : COLOR 0 → $FF15 = ${ff15:02X} (paire 00), COLOR 3 → $FF16 = ${ff16:02X} (paire 11)"
            ));
        }
        manifest.push(tr!(
            "afficher : s=sprite:f=frame:c=colonne:r=ligne{}:GOSUB {} (cellule de {}×8 pixels ; sprite entier à l'écran, sinon rien n'est dessiné).",
            if slots > 0 { t(":t=tampon") } else { "" },
            g.show_line,
            mode.cell_width()
        ));
        if let Some(l) = g.restore_line {
            manifest.push(tr!(
                "fonds : {slots} tampon(s) de {} octets en ${:04X} ; t=tampon:GOSUB {l} restaure ce qu'un affichage avec ce tampon a recouvert (t hors de 0–{} : aucune sauvegarde).",
                g.slot_bytes,
                g.slots_address,
                slots - 1
            ));
        }
        if let Some(l) = g.example_line {
            manifest.push(tr!(
                "exemple à partir de la ligne {l} : premier sprite au centre sur une bande pleine, frames enchaînées{} ; une touche rend le mode texte.",
                if slots > 0 {
                    t(", déplacé d'une cellule par frame, le tampon 0 restaurant le fond")
                } else {
                    ""
                }
            ));
        }
        manifest.push(tr!(
            "chargement : LOAD \"{}\",8 (ou le .prg dans l'émulateur), puis RUN ; le .bas se convertit par petcat -w3 -o {}.prg -- {}.bas.",
            ctx.base,
            ctx.base,
            ctx.base
        ));
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.prg", ctx.base),
                    bytes: g.prg,
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Motif du fond du programme d'exemple Plus/4 (octets des lignes paires et
/// impaires) : damier en haute résolution ; en multicolore, les quatre
/// paires `00 01 10 11` puis `11 10 01 00`.
pub const PLUS4_PATTERN: [[u8; 2]; 2] = [[0xAA, 0x55], [0x1B, 0xE4]];

/// Octets de luminance et de couleur du fond du programme d'exemple :
/// « bit à 1 » = blanc luminance 5 (`$51`), « bit à 0 » = bleu luminance 2
/// (`$26`).
pub const PLUS4_BACKGROUND: (u8, u8) = (0x25, 0x16);

/// Positions (colonne, ligne) en cellules de la frame dans le programme
/// d'exemple Plus/4 : (2, 2), puis une seconde copie décalée si elle tient
/// à l'écran (40 × 25 cellules).
pub fn plus4_example_positions(cw: u32, ch: u32) -> Vec<(u8, u8)> {
    let (sw, sh) = plus4::SCREEN_CELLS;
    let first = if cw + 2 <= sw && ch + 2 <= sh {
        (2, 2)
    } else {
        (0, 0)
    };
    let mut out = vec![first];
    let second = (first.0 + cw + 2, first.1 + 2);
    if second.0 + cw <= sw && second.1 + ch <= sh {
        out.push(second);
    }
    out.into_iter().map(|(c, r)| (c as u8, r as u8)).collect()
}

// ---------------------------------------------------------------------------
// Micronique Hector HRX, MX40c, MX80c (écran haute résolution)
// ---------------------------------------------------------------------------

/// Statut des exports Hector : vecteur de référence, modèle de l'écran,
/// programme assemblé, et `sprite-verify hector` (MAME 0.264, pilotes
/// `hec2hrx`, `hec2mx40`, `hec2mx80` et `hec2mdhrx` : écran entier identique
/// au modèle).
const HECTOR_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Sprite logiciel masqué de l'Hector, quatre décalages précalculés.
pub struct HectorHr;

impl Exporter for HectorHr {
    fn id(&self) -> &'static str {
        "hector-hr"
    }
    fn name(&self) -> &'static str {
        t("Hector HRX et MX : sprite masqué au pixel près (4 décalages précalculés)")
    }
    fn status(&self) -> ExportStatus {
        HECTOR_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : en-tête de 13 octets (hauteur h, puis pour chaque décalage s = 0 à 3 : largeur en \
         octets L = (w + s + 3) / 4 et position du bloc, 2 octets poids faible d'abord), puis les quatre \
         blocs : ligne par ligne, L paires (masque, données). 4 pixels de 2 bits par octet, pixel de gauche \
         dans les bits 1–0 (comme la mémoire vidéo en $C000, 64 octets par ligne) ; pixel p du sprite dans \
         l'octet (p + s) / 4 ; masque 11 = pixel transparent (écran conservé), 00 = pixel du sprite ; \
         données = numéro du registre de couleur (index de palette 0–3). Écran = (écran AND masque) OR \
         données. Les registres $1000 et $1800 (communs à l'écran) sont donnés dans le manifeste. Position \
         au pixel près ; routine d'affichage : voir hector-asm.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "hector" && mode == "sw-hr"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = hector::encoded_len(sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(hector::encode_frame(&cc, f.frame)?);
            }
            let (r1000, r1800) = sprite_hardware::profiles::hector::registers(&cc.codes);
            let name = format!("{}_{}.hhr", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {len} octets (4 décalages : {} octets par ligne)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                (0..4)
                    .map(|s| hector::block_width(sprite.size.width, s).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            manifest.push(tr!(
                "  registres de couleur : $1000 = ${r1000:02X}, $1800 = ${r1800:02X} (écrire $1000 d'abord)"
            ));
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Routine Z80 d'affichage masqué Hector + programme d'exemple (cassette
/// `.k7` produite par sjasmplus).
pub struct HectorAsm;

impl Exporter for HectorAsm {
    fn id(&self) -> &'static str {
        "hector-asm"
    }
    fn name(&self) -> &'static str {
        t("Hector HRX et MX : routine Z80 d'affichage masqué (sjasmplus) + cassette .k7 d'exemple")
    }
    fn status(&self) -> ExportStatus {
        HECTOR_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "hector_draw.asm : routine hector_draw (Z80A, sjasmplus) : HL = frame hector-hr, B = colonne x en \
         pixels (0–255), C = ligne y (0–227) ; Cy = 1 et rien d'écrit si x + w > 256 ou y + h > 228 ; détruit \
         AF, AF', BC, DE, HL ; mémoire vidéo visible en $C000 (HRX, MX : écrire en $0800), pile hors de \
         $C000–$FFFF. exemple.asm : sjasmplus exemple.asm produit exemple.k7 (programme en $6000, bloc \
         d'exécution $FD) ; menu de la ROM « 2 CASSETTE » sur le HRX, le MX40c et le MX80c, puis lecture de \
         la cassette : le programme écrit les registres de couleur, remplit l'écran d'un motif à 4 couleurs \
         et affiche la première frame à quatre positions (les quatre décalages). La ROM du 2HR+ charge le \
         fichier sans le lancer.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        HectorHr.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = hector::encode_frame(&cc, f.frame)?;
        let mut files = vec![OutputFile {
            name: "hector_draw.asm".into(),
            bytes: crate::asm::HECTOR_DRAW.as_bytes().to_vec(),
        }];
        let mut manifest = vec![tr!("hector_draw.asm : routine hector_draw.")];
        if data.len() > crate::asm::HECTOR_K7_FRAME_MAX {
            manifest.push(tr!(
                "Pas de programme d'exemple : la première frame ({} octets) ne tient pas entre $6000 et la pile en $C000 avec le programme (au plus {} octets).",
                data.len(),
                crate::asm::HECTOR_K7_FRAME_MAX
            ));
            return Ok(ExportOutput {
                files,
                manifest,
                records: Vec::new(),
            });
        }
        let size = f.frame.size();
        let positions = hector_example_positions(size.width, size.height);
        let registers = sprite_hardware::profiles::hector::registers(&cc.codes);
        let dn = format!("{}_exemple.hhr", ctx.base);
        let program = crate::asm::hector_example_k7(&crate::asm::HectorExample {
            k7: "exemple.k7",
            data: &dn,
            registers,
            pattern: HECTOR_PATTERN,
            positions: &positions,
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(x, y)| format!("({x}, {y})"))
            .collect();
        manifest.push(tr!(
            "exemple.asm : « {} », frame {}, aux positions {} ; fond : motif ${:02X}/${:02X} ; $1000 = ${:02X}, $1800 = ${:02X}. sjasmplus exemple.asm produit exemple.k7.",
            f.sprite.name,
            f.frame_index,
            places.join(", "),
            HECTOR_PATTERN[0],
            HECTOR_PATTERN[1],
            registers.0,
            registers.1
        ));
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.asm".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

const HECTOR_FORTH_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// Statut de `hector-forth` : programme, cassette et calcul du dictionnaire
/// testés, et `sprite-verify hector-forth` (MAME 0.264, Forth Pampuk en ROM
/// du HRX, du MX40c et du MX80c : cassette `.for` chargée par `1 LOAD` ou
/// texte tapé, écran entier identique au modèle).
const HECTOR_FORTH_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Programme pour le Forth en ROM de l'Hector HRX et MX, sans code machine
/// (ADR-082).
pub struct HectorForth;

impl Exporter for HectorForth {
    fn is_basic_program(&self) -> bool {
        // Programme (texte et cassette), pas des données brutes.
        true
    }
    fn id(&self) -> &'static str {
        "hector-forth"
    }
    fn name(&self) -> &'static str {
        t(
            "Hector HRX et MX : programme Forth (Forth Pampuk en ROM) sans code machine, cassette d'écrans .for",
        )
    }
    fn status(&self) -> ExportStatus {
        HECTOR_FORTH_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Programme pour le Forth Pampuk de la ROM (fig-FORTH) du HRX, du MX40c et du MX80c : .fth \
         (texte à taper, majuscules, lignes de 37 caractères au plus) et .for (cassette d'écrans de 822 \
         octets : nom de 24 caractères, 21 lignes de 38 ; chaque écran sauf le dernier finit par -->). \
         Menu « 1 FORTH », puis 1 LOAD et lecture de la cassette. Les frames hector-hr (4 décalages \
         précalculés) sont compilées par H, (chaîne hexadécimale) dans le dictionnaire ($6000–$DDBC). \
         X Y S F T AFFICHE : frame F du sprite S au pixel (X, Y) ; écran = (écran AND masque) OR \
         données, octet par octet par VC@ et VC! (accès de la ROM à la mémoire vidéo) ; tampon T (0 à \
         NB − 1) : fond sauvé ; rien n'est dessiné hors de l'écran (X + W > 256, Y + H > 228) ou pour \
         un sprite ou une frame inexistant. T RESTAURE remet le fond. COULEURS : COLOR et BRIGHT (0 \
         BRIGHT = demi-teinte de la couleur 2). Vérifié dans MAME (hec2hrx, hec2mx40, hec2mx80) : \
         sprite-verify hector-forth.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        HectorHr.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        HECTOR_FORTH_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::forth::hector::{Params, SpriteData, example_plan, program};
        let range = frame_range(ctx.options)?;
        let slots = crate::basic::slots(ctx.options)?;
        let mut sprites = Vec::new();
        let mut manifest = Vec::new();
        let mut shared: Option<((u8, u8), [u32; 4])> = None;
        for (n, &sref) in ctx.sprites.iter().enumerate() {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let regs = sprite_hardware::profiles::hector::registers(&cc.codes);
            match shared {
                Some((first, _)) if first != regs => {
                    return Err(FormatError::Unsupported(tr!(
                        "sprite « {} » : registres $1000 = ${:02X}, $1800 = ${:02X}, différents de ceux du premier sprite (${:02X}, ${:02X}) ; l'écran de l'Hector n'a qu'un jeu de quatre registres",
                        sprite.name,
                        regs.0,
                        regs.1,
                        first.0,
                        first.1
                    )));
                }
                Some(_) => {}
                None => {
                    let code = |i: usize| cc.codes.get(i).map_or(0, |c| c.0);
                    shared = Some((regs, [code(0), code(1), code(2), code(3)]));
                }
            }
            let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
                .into_iter()
                .enumerate()
                .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
                .map(|(_, f)| f)
                .collect();
            if frames.is_empty() {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : aucune frame dans l'intervalle demandé",
                    sprite.name
                )));
            }
            let encoded = frames
                .iter()
                .map(|f| hector::encode_frame(&cc, f.frame))
                .collect::<Result<Vec<_>, _>>()?;
            manifest.push(tr!(
                "sprite {n} : « {} », {}×{}, {} frame(s) de {} octets",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                encoded.len(),
                hector::encoded_len(sprite.size)
            ));
            sprites.push(SpriteData {
                size: sprite.size,
                frames: encoded,
            });
        }
        let ((r1000, r1800), codes) =
            shared.ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let first = &sprites[0];
        let example = ctx
            .options
            .flag("exemple", true)?
            .then(|| example_plan(first.size.width, first.size.height, slots));
        let g = program(&Params {
            title: &ctx.project.name,
            sprites: &sprites,
            codes,
            slots,
            example: example.clone(),
        })?;
        let m = g.memory;
        manifest.insert(
            0,
            tr!(
                "{}.fth (texte à taper), {}.for (cassette, {} écran(s) de 822 octets) : Forth Pampuk du HRX, du MX40c et du MX80c, sans code machine ; dictionnaire de $6000 à ${:04X} ({} octets : données {}, tampons {}, mots {}) sur {} disponibles (fin admise ${:04X}).",
                ctx.base,
                ctx.base,
                g.screens.len(),
                m.end,
                m.end - crate::forth::hector::DICT_START,
                m.data,
                m.buffers,
                m.code,
                m.limit - crate::forth::hector::DICT_START,
                m.limit
            ),
        );
        manifest.push(tr!(
            "couleurs : COULEURS écrit $1000 = ${r1000:02X} et $1800 = ${r1800:02X} (COLOR {} {} {} {}, {} BRIGHT).",
            codes[0] & 7,
            codes[1] & 7,
            codes[2] & 7,
            codes[3] & 7,
            if codes[2] & 8 != 0 { 0 } else { 1 }
        ));
        manifest.push(tr!(
            "afficher : X Y S F T AFFICHE (pixel X 0–255, ligne Y 0–227, sprite S, frame F à partir de 0, tampon T ; T = 255 : aucune sauvegarde) ; rien n'est dessiné si X + W > 256, Y + H > 228 ou si le sprite ou la frame n'existe pas."
        ));
        if slots > 0 {
            manifest.push(tr!(
                "fonds : {slots} tampon(s) de {} octets ; T RESTAURE remet ce que le dernier AFFICHE avec ce tampon a recouvert (à restaurer dans l'ordre inverse des affichages).",
                g.buffer_bytes
            ));
        }
        if let Some(ex) = &example {
            let places: Vec<String> = ex
                .statics
                .iter()
                .map(|(x, y)| format!("({x}, {y})"))
                .collect();
            manifest.push(tr!(
                "exemple : DEMO remplit l'écran (FOND), affiche la frame 0 du sprite 0 en {}{} ; une touche rend la main.",
                places.join(", "),
                match ex.animation.filter(|_| slots > 0) {
                    Some(a) => tr!(
                        ", puis anime ses frames de x = {} à {} sur la ligne {} (tampon 0)",
                        a.xs,
                        a.xe - 1,
                        a.y
                    ),
                    None => String::new(),
                }
            ));
        }
        manifest.push(tr!(
            "chargement : menu « 1 FORTH », 1 LOAD, puis lecture de la cassette {}.for ; MAME arrête la cassette après chaque écran (moteur coupé par la ROM) : la relancer à chaque écran (menu des cassettes). Ou taper {}.fth ligne par ligne, en majuscules ou en minuscules. Le Forth écrit l'écho de la saisie et « OUI » dans l'écran graphique : appeler AFFICHE depuis un mot (comme DEMO) plutôt qu'au clavier. FAST accélère l'affichage d'environ 3 fois sur le HRX (le MX démarre en FAST).",
            ctx.base,
            ctx.base
        ));
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.fth", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.for", ctx.base),
                    bytes: g.tape,
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Motif du fond du programme d'exemple Hector (octets des lignes paires et
/// impaires) : les quatre registres `0 1 2 3` puis `3 2 1 0` (pixel de
/// gauche dans les bits 1–0).
pub const HECTOR_PATTERN: [u8; 2] = [0xE4, 0x1B];

/// Positions (x, y) en pixels de la frame dans le programme d'exemple
/// Hector : jusqu'à quatre copies, la copie `k` en colonne `x ≡ k (mod 4)`
/// pour montrer les quatre décalages, de gauche à droite à partir de
/// (4, 6), en passant à la rangée suivante quand la copie dépasse les 244
/// colonnes affichées ; au moins (0, 0).
pub fn hector_example_positions(w: u32, h: u32) -> Vec<(u8, u8)> {
    let (sw, sh) = (
        sprite_hardware::profiles::hector::VISIBLE_WIDTH,
        hector::LINES,
    );
    let mut out = Vec::new();
    let (mut cx, mut y) = (4u32, 6u32);
    for k in 0..4u32 {
        let mut x = cx.next_multiple_of(4) + k;
        if x + w > sw {
            y += h + 4;
            x = 4 + k;
        }
        if y + h > sh || x + w > sw {
            break;
        }
        out.push((x as u8, y as u8));
        cx = x + w + 4;
    }
    if out.is_empty() {
        out.push((0, 0));
    }
    out
}

// ---------------------------------------------------------------------------
// Atari 600XL et 800XL (ANTIC + GTIA)
// ---------------------------------------------------------------------------

/// Statut des exports Atari 8 bits : vecteurs de référence, modèle de
/// l'écran, programmes assemblés et `sprite-verify atari8` (MAME 0.264,
/// pilotes `a800xl` et `a600xl` : écran entier identique au modèle). La
/// paire multicolore n'est que **validée par tests** : MAME n'émule pas le
/// OU des couleurs des joueurs superposés (`atari8_status`).
const ATARI8_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Statut d'un export Atari 8 bits pour `mode` : la couleur de la zone
/// commune d'une paire multicolore n'est pas émulée par MAME.
fn atari8_status(mode: &str) -> ExportStatus {
    if mode == "hw-multicolor" {
        ExportStatus::TestedByVectors
    } else {
        ATARI8_STATUS
    }
}

/// Place réservée au code du programme d'exemple Atari (liste d'affichage,
/// routine, appels) : la frame doit tenir dans le reste de la zone du
/// programme ([`crate::asm::atari_example_max`]).
pub const ATARI_EXAMPLE_CODE: usize = 1_200;

/// Motif du fond des programmes d'exemple Atari (octets pairs et impairs
/// de l'écran) : pixels 0, 1, 2, 3 puis 3, 2, 1, 0 en 4 couleurs.
pub const ATARI_PATTERN4: [u8; 2] = [0x1B, 0xE4];

/// Motif du fond de l'exemple en ANTIC F (1 bit par pixel).
pub const ATARI_PATTERN2: [u8; 2] = [0x5A, 0xC3];

/// Couleurs de l'écran de fond de l'exemple des joueurs (`COLBK`, `COLPF0`
/// à `COLPF2` : couleurs de l'OS à la mise sous tension) ; `COLPF3` est
/// celle du cinquième joueur.
pub const ATARI_PLAYFIELD: [u8; 4] = [0x00, 0x28, 0xCA, 0x94];

/// Options des exemples Atari.
const ATARI_MEMORY_OPTION: ExportOption = ExportOption {
    name: "memoire",
    description: ts!(
        "mémoire du programme d'exemple : 64 (800XL ou 600XL étendu, programme en $2000 au-dessus d'un DOS) ou 16 (600XL de base, programme en $0800, sans DOS)"
    ),
    default: "64",
};

const ATARI_PM_OPTIONS: &[ExportOption] = &[
    ATARI_MEMORY_OPTION,
    ExportOption {
        name: "lignes",
        description: ts!(
            "résolution verticale des joueurs : 1 (un octet par ligne de balayage, 2 Ko) ou 2 (un octet pour deux lignes, 1 Ko)"
        ),
        default: "1",
    },
];

const ATARI_BITMAP_OPTIONS: &[ExportOption] = &[ATARI_MEMORY_OPTION];

/// Organisation mémoire choisie par l'option `memoire`.
fn atari_memory(ctx: &ExportContext<'_>) -> Result<atari8::Memory, FormatError> {
    match ctx.options.get("memoire").map(str::trim) {
        None => Ok(atari8::Memory::K64),
        Some(v) => atari8::Memory::parse(v).ok_or_else(|| {
            FormatError::Unsupported(tr!("option memoire : « {v} » (16 ou 64 attendu)"))
        }),
    }
}

/// Résolution double ligne choisie par l'option `lignes`.
fn atari_double_line(ctx: &ExportContext<'_>) -> Result<bool, FormatError> {
    match ctx.options.get("lignes").map(str::trim) {
        None | Some("1") => Ok(false),
        Some("2") => Ok(true),
        Some(v) => Err(FormatError::Unsupported(tr!(
            "option lignes : « {v} » (1 ou 2 attendu)"
        ))),
    }
}

/// Frame `atari-player` d'un mode de joueurs (joueur, ou paire).
fn atari_player_frame(
    cc: &ColorContext,
    frame: &sprite_core::Frame,
) -> Result<Vec<u8>, FormatError> {
    if cc.mode.id == "hw-multicolor" {
        atari8::encode_pair(cc, frame)
    } else {
        atari8::encode_player(cc, frame)
    }
}

/// Joueurs de l'Atari 600XL et 800XL : octets de chaque ligne.
pub struct AtariPmg;

impl Exporter for AtariPmg {
    fn id(&self) -> &'static str {
        "atari-pmg"
    }
    fn name(&self) -> &'static str {
        t("Atari 600XL et 800XL : joueurs (Player/Missile Graphics), un octet par ligne")
    }
    fn status(&self) -> ExportStatus {
        ATARI8_STATUS
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        atari8_status(mode)
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : hauteur h (1 octet, 1 à 240) puis h octets, un par ligne, bit 7 = pixel de gauche, \
         1 = couleur du joueur (index 1), 0 = transparent ; octets à copier dans la zone du joueur (PMBASE × 256 \
         + $400 + $100 × n en simple ligne, + $200 + $80 × n en double ligne ; missiles en + $300 ou + $180 \
         pour le cinquième joueur, même disposition). Paire multicolore : deux frames à la suite, joueur pair \
         (index 1 et 3) puis joueur impair (index 2 et 3), superposées avec le bit 5 de PRIOR (zone commune = \
         OU des deux couleurs, non émulé par MAME : validé par tests). Couleurs : COLPM0 à COLPM3 (ombres 704 \
         à 707).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "atari-xl" && sprite_hardware::profiles::atari8::is_player_mode(mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let mut bytes = Vec::new();
            let mut sizes = Vec::new();
            for f in &frames {
                let b = atari_player_frame(&cc, f.frame)?;
                sizes.push(b.len());
                bytes.extend(b);
            }
            let name = format!("{}_{}.apm", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {} octets",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                sizes.first().copied().unwrap_or(0)
            ));
            let code = |i: usize| cc.codes.get(i).map_or(0, |c| c.0);
            if ctx.mode.id == "hw-multicolor" {
                manifest.push(tr!(
                    "  couleurs : joueur pair ${:02X} (index 1), joueur impair ${:02X} (index 2), zone commune ${:02X} (OU, index 3) ; PRIOR bit 5 ($20)",
                    code(1),
                    code(2),
                    code(3)
                ));
            } else {
                manifest.push(tr!(
                    "  couleur du joueur (COLPMn, ombre 704 + n) : ${:02X} (index 1)",
                    code(1)
                ));
            }
            let len = sizes.first().copied().unwrap_or(0);
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(sizes.iter().copied())));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Objets du programme d'exemple des joueurs pour une frame de `h` lignes
/// (`frame_len` octets) : joueurs 0 à 3 aux largeurs ×1, ×2, ×4, ×1 et
/// cinquième joueur (`hw-player`), ou deux paires ×1 et ×2
/// (`hw-multicolor`) ; couleurs `codes` (index 1, ou 1 et 2) ; lignes
/// décalées de 12 en 12 (simple ligne) ou de 6 en 6 (double ligne) à partir
/// de la ligne 40, sans dépasser la ligne 247.
///
/// # Erreurs
/// En double ligne, frame de plus de 120 lignes.
pub fn atari_pm_placements(
    multicolor: bool,
    double_line: bool,
    h: u32,
    frame_len: usize,
    codes: &[u8],
) -> Result<Vec<crate::asm::AtariPmPlacement>, FormatError> {
    use crate::asm::AtariPmPlacement;
    use atari8::PmObject;
    if double_line && h > 120 {
        return Err(FormatError::Unsupported(tr!(
            "hauteur {h} : en double ligne, un joueur affiche au plus 120 octets (240 lignes de balayage)"
        )));
    }
    let y = |i: u32| -> u8 {
        let (first, step, last) = if double_line {
            (20, 6, 124)
        } else {
            (40, 12, 248)
        };
        (first + step * i)
            .min(last - h)
            .max(if double_line { 4 } else { 8 }) as u8
    };
    let c = |i: usize| codes.get(i).copied().unwrap_or(0);
    let mut out = Vec::new();
    if multicolor {
        let half = (frame_len / 2) as u16;
        for (pair, hpos, size) in [(0u8, 64u8, 0u8), (2, 112, 1)] {
            for k in 0..2u8 {
                out.push(AtariPmPlacement {
                    object: PmObject::Player(pair + k),
                    data_offset: half * u16::from(k),
                    hpos,
                    y: y(u32::from(pair)),
                    size,
                    colour: c(1 + usize::from(k)),
                });
            }
        }
    } else {
        for (n, hpos, size) in [(0u8, 56u8, 0u8), (1, 80, 1), (2, 112, 3), (3, 152, 0)] {
            out.push(AtariPmPlacement {
                object: PmObject::Player(n),
                data_offset: 0,
                hpos,
                y: y(u32::from(n)),
                size,
                colour: c(1),
            });
        }
        out.push(AtariPmPlacement {
            object: PmObject::Fifth,
            data_offset: 0,
            hpos: 176,
            y: y(4),
            size: 0,
            colour: c(1),
        });
    }
    Ok(out)
}

/// Routine 6502 de copie des joueurs + programme d'exemple `.xex`.
pub struct AtariPmgAsm;

impl Exporter for AtariPmgAsm {
    fn id(&self) -> &'static str {
        "atari-pmg-asm"
    }
    fn name(&self) -> &'static str {
        t("Atari 600XL et 800XL : routine 6502 des joueurs (vasm) + programme d'exemple .xex")
    }
    fn status(&self) -> ExportStatus {
        ATARI8_STATUS
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        atari8_status(mode)
    }
    fn description(&self) -> &'static str {
        t(
            "atari_pm.s : routine atari_pm_put (6502, vasm6502_oldstyle) : page zéro $CB/$CC = frame atari-player, \
         $CD/$CE = zone du joueur, $CF = premier octet ; C = 1 et rien d'écrit si la frame dépasse la zone (256 \
         octets en simple ligne, 128 en double) ; détruit A, Y, $CB–$CE. exemple.s : vasm6502_oldstyle -Fbin -o \
         exemple.xex exemple.s produit un binaire .xex de l'Atari DOS 2 (option memoire : 64 = programme en \
         $2000, 16 = en $0800 pour le 600XL de base, sans DOS) : écran ANTIC E au motif de fond, joueurs 0 à 3 \
         (×1, ×2, ×4, ×1) et cinquième joueur (missiles, couleur COLPF3), ou deux paires multicolores (×1, ×2) ; \
         lignes=1 ou lignes=2.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        AtariPmg.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        ATARI_PM_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let memory = atari_memory(ctx)?;
        let double_line = atari_double_line(ctx)?;
        let multicolor = ctx.mode.id == "hw-multicolor";
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = atari_player_frame(&cc, f.frame)?;
        let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
        let h = f.frame.size().height;
        let objects = atari_pm_placements(multicolor, double_line, h, data.len(), &codes)?;
        let dn = format!("{}_exemple.apm", ctx.base);
        let program = crate::asm::atari_example_xex(&crate::asm::AtariExample {
            memory,
            bitmap: atari8::Bitmap::of_mode("sw-gr15")
                .ok_or_else(|| FormatError::Unsupported(tr!("mode sw-gr15 absent")))?,
            data: &dn,
            colours: [
                ATARI_PLAYFIELD[0],
                ATARI_PLAYFIELD[1],
                ATARI_PLAYFIELD[2],
                ATARI_PLAYFIELD[3],
                codes.get(1).copied().unwrap_or(0),
            ],
            pattern: ATARI_PATTERN4,
            content: crate::asm::AtariContent::Players {
                double_line,
                multicolor,
                objects: &objects,
            },
        });
        let places: Vec<String> = objects
            .iter()
            .map(|o| {
                // Notation neutre (P0 à P3, M = missiles) : aucun mot à traduire.
                let name = match o.object {
                    atari8::PmObject::Player(n) => format!("P{n}"),
                    atari8::PmObject::Fifth => "M".to_owned(),
                };
                format!("{name} (HPOS {}, y {})", o.hpos, o.y)
            })
            .collect();
        let manifest = vec![
            tr!(
                "atari_pm.s : routine atari_pm_put ({}).",
                if double_line {
                    t("double ligne, zones de 128 octets")
                } else {
                    t("simple ligne, zones de 256 octets")
                }
            ),
            tr!(
                "exemple.s : « {} », frame {}, mémoire {} Ko (programme en ${:04X}, joueurs en ${:04X}) ; objets : {}. vasm6502_oldstyle -Fbin -o exemple.xex exemple.s",
                f.sprite.name,
                f.frame_index,
                if memory == atari8::Memory::K16 {
                    16
                } else {
                    64
                },
                memory.code(),
                memory.pm_base(),
                places.join(", ")
            ),
        ];
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "atari_pm.s".into(),
                    bytes: crate::asm::atari_pm_routine(double_line).into_bytes(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Sprite logiciel masqué sur un écran bitmap d'ANTIC, décalages
/// précalculés.
pub struct AtariBitmap;

impl Exporter for AtariBitmap {
    fn id(&self) -> &'static str {
        "atari-bitmap"
    }
    fn name(&self) -> &'static str {
        t(
            "Atari 600XL et 800XL : sprite logiciel masqué (GRAPHICS 7, 15, 8), décalages précalculés",
        )
    }
    fn status(&self) -> ExportStatus {
        ATARI8_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : en-tête de 1 + 3P octets (P = pixels par octet : 4 en GRAPHICS 7 et 15, 8 en GRAPHICS 8) : \
         hauteur h, puis pour chaque décalage s = 0 à P − 1 la largeur L_s = (w + s + P − 1) / P en octets et \
         le décalage du bloc (2 octets, poids faible d'abord) ; puis P blocs : pour chaque ligne, L_s octets de \
         masque puis L_s octets de données. Pixel de gauche dans les bits de poids fort (comme l'écran, 40 \
         octets par ligne) ; masque 1 = écran conservé, 0 = pixel du sprite ; données = index du pixel (0 = \
         COLBK, 1 = COLPF0, 2 = COLPF1, 3 = COLPF2 ; en GRAPHICS 8, 0 = fond, 1 = luminance de COLPF1). \
         Affichage : écran = (écran AND masque) OR données.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "atari-xl" && atari8::Bitmap::of_mode(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let bitmap = atari8::Bitmap::of_mode(ctx.mode.id).ok_or_else(|| {
            FormatError::Unsupported(tr!("mode {} : pas un écran bitmap de l'Atari", ctx.mode.id))
        })?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = bitmap.encoded_len(sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(atari8::encode_bitmap(&cc, f.frame, bitmap)?);
            }
            let name = format!("{}_{}.a8b", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {len} octets ({} décalages)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                bitmap.ppb
            ));
            let regs: Vec<String> = cc.codes.iter().map(|c| format!("${:02X}", c.0)).collect();
            manifest.push(tr!(
                "  registres de couleur (index 0, 1…) : {}",
                regs.join(", ")
            ));
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Positions (x, y) en pixels de la frame dans le programme d'exemple
/// Atari (écran `bitmap`) : jusqu'à quatre copies aux décalages `x mod P`
/// = 0, 1, 2, 3 (4 pixels par octet) ou 0, 3, 5, 7 (8 pixels par octet), de
/// gauche à droite à partir de (8, 6), en passant à la rangée suivante
/// quand la copie dépasse la ligne ; au moins (0, 0).
pub fn atari_example_positions(bitmap: atari8::Bitmap, w: u32, h: u32) -> Vec<(u16, u8)> {
    let shifts: &[u32] = if bitmap.ppb == 4 {
        &[0, 1, 2, 3]
    } else {
        &[0, 3, 5, 7]
    };
    let (top, gap) = if bitmap.lines == 96 { (3, 2) } else { (6, 4) };
    let mut out = Vec::new();
    let (mut cx, mut y) = (8u32, top);
    for &s in shifts {
        let mut x = cx.next_multiple_of(bitmap.ppb) + s;
        if x + w > bitmap.width {
            y += h + gap;
            x = 8 + s;
        }
        if y + h > bitmap.lines || x + w > bitmap.width {
            break;
        }
        out.push((x as u16, y as u8));
        cx = x + w + 4;
    }
    if out.is_empty() {
        out.push((0, 0));
    }
    out
}

/// Registres `COLBK`, `COLPF0` à `COLPF3` de l'exemple d'un écran bitmap
/// pour la palette `codes` : 4 couleurs dans l'ordre des index ; en
/// GRAPHICS 8, `COLPF2` = `COLBK` = index 0 et `COLPF1` = index 1 (seule
/// sa luminance compte).
pub fn atari_bitmap_colours(bitmap: atari8::Bitmap, codes: &[u8]) -> [u8; 5] {
    let c = |i: usize| codes.get(i).copied().unwrap_or(0);
    if bitmap.ppb == 8 {
        [c(0), 0, c(1), c(0), 0]
    } else {
        [c(0), c(1), c(2), c(3), 0]
    }
}

/// Routine 6502 d'affichage masqué + programme d'exemple `.xex`.
pub struct AtariBitmapAsm;

impl Exporter for AtariBitmapAsm {
    fn id(&self) -> &'static str {
        "atari-bitmap-asm"
    }
    fn name(&self) -> &'static str {
        t(
            "Atari 600XL et 800XL : routine 6502 d'affichage masqué (vasm) + programme d'exemple .xex",
        )
    }
    fn status(&self) -> ExportStatus {
        ATARI8_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "atari_draw.s : routine atari_draw (6502, vasm6502_oldstyle) du mode : page zéro $CB/$CC = frame \
         atari-bitmap, $CD/$CE = colonne x en pixels, $CF = ligne y ; écran à l'adresse de SAVMSC ($58/$59), \
         40 octets par ligne ; C = 1 et rien d'écrit si x + w dépasse la largeur ou y + h la hauteur ; détruit \
         A, X, Y, $CB–$D1. exemple.s : vasm6502_oldstyle -Fbin -o exemple.xex exemple.s produit un binaire .xex \
         de l'Atari DOS 2 (option memoire : 64 = programme en $2000, 16 = en $0800 pour le 600XL de base, sans \
         DOS) : liste d'affichage du mode, écran au motif de fond, couleurs de la palette, frame dessinée à \
         quatre positions (décalages différents).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        AtariBitmap.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        ATARI_BITMAP_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let bitmap = atari8::Bitmap::of_mode(ctx.mode.id).ok_or_else(|| {
            FormatError::Unsupported(tr!("mode {} : pas un écran bitmap de l'Atari", ctx.mode.id))
        })?;
        let memory = atari_memory(ctx)?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = atari8::encode_bitmap(&cc, f.frame, bitmap)?;
        let mut files = vec![OutputFile {
            name: "atari_draw.s".into(),
            bytes: crate::asm::atari_draw_routine(bitmap).into_bytes(),
        }];
        let mut manifest = vec![tr!(
            "atari_draw.s : routine atari_draw (ANTIC {:X}, {}×{}, {} pixels par octet).",
            bitmap.antic,
            bitmap.width,
            bitmap.lines,
            bitmap.ppb
        )];
        let room = crate::asm::atari_example_max(memory).saturating_sub(ATARI_EXAMPLE_CODE);
        if data.len() > room {
            manifest.push(tr!(
                "Pas de programme d'exemple : la première frame ({} octets) ne tient pas dans la mémoire du programme avec son code (au plus {room} octets ; essayer memoire=64).",
                data.len()
            ));
            return Ok(ExportOutput {
                files,
                manifest,
                records: Vec::new(),
            });
        }
        let size = f.frame.size();
        let positions = atari_example_positions(bitmap, size.width, size.height);
        let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
        let dn = format!("{}_exemple.a8b", ctx.base);
        let program = crate::asm::atari_example_xex(&crate::asm::AtariExample {
            memory,
            bitmap,
            data: &dn,
            colours: atari_bitmap_colours(bitmap, &codes),
            pattern: if bitmap.ppb == 8 {
                ATARI_PATTERN2
            } else {
                ATARI_PATTERN4
            },
            content: crate::asm::AtariContent::Bitmap {
                positions: &positions,
            },
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(x, y)| format!("({x}, {y})"))
            .collect();
        manifest.push(tr!(
            "exemple.s : « {} », frame {}, aux positions {} ; mémoire {} Ko (programme en ${:04X}, écran en ${:04X}). vasm6502_oldstyle -Fbin -o exemple.xex exemple.s",
            f.sprite.name,
            f.frame_index,
            places.join(", "),
            if memory == atari8::Memory::K16 { 16 } else { 64 },
            memory.code(),
            memory.screen()
        ));
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export Atari BASIC.
const ATARI_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "memoire",
        description: ts!(
            "mémoire visée : 64 (800XL ou 600XL étendu, RAMSIZ 160) ou 16 (600XL de base, RAMSIZ 64 ; le programme marche aussi sur le 800XL)"
        ),
        default: "64",
    },
    ExportOption {
        name: "lignes",
        description: ts!(
            "résolution verticale des joueurs : 1 (un octet par ligne de balayage, 2 Ko) ou 2 (un octet pour deux lignes, 1 Ko)"
        ),
        default: "1",
    },
];

/// Statut de `atari-basic` : programme relu dans la mémoire de l'émulateur
/// après la frappe du listing (octet pour octet), binaire comparé à vasm,
/// format de `SAVE` capturé, et `sprite-verify atari-basic` (MAME 0.264,
/// `a800xl` et `a600xl`, BASIC révision B : écran comparé au modèle). Paire
/// multicolore : **validée par tests** (OU non émulé par MAME).
const ATARI_BASIC_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Texte d'un `REM` ou d'un message Atari BASIC : ASCII, majuscules, sans
/// les caractères que l'éditeur d'écran interprète à la frappe.
fn atari_basic_text(s: &str, max: usize) -> String {
    crate::basic::basic_ascii(s)
        .to_uppercase()
        .chars()
        .map(|c| match c {
            '"' => '\'',
            '`' | '\\' | '{' | '|' | '}' | '~' => '?',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '?',
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

/// Atari 600XL et 800XL : programme Atari BASIC qui abaisse `RAMTOP`, lit le
/// code machine et les frames depuis des `DATA` et affiche par `USR`
/// (ADR-087).
pub struct AtariBasic;

impl Exporter for AtariBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "atari-basic"
    }
    fn name(&self) -> &'static str {
        t("Atari 600XL et 800XL : programme Atari BASIC (code machine en DATA sous RAMTOP, USR)")
    }
    fn status(&self) -> ExportStatus {
        ATARI_BASIC_STATUS
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        if mode == "hw-multicolor" {
            ExportStatus::TestedByVectors
        } else {
            ATARI_BASIC_STATUS
        }
    }
    fn description(&self) -> &'static str {
        t(
            "Programme Atari BASIC en texte (.lst, fins de ligne ATASCII $9B, lu par ENTER ; _lst.txt, même \
         texte en fins de ligne LF) et tokenisé (.BAS, format de SAVE, lu par LOAD). Le programme vérifie la \
         mémoire (PEEK(740)), abaisse RAMTOP d'un multiple de 4 Ko (POKE 106), ouvre l'écran (GRAPHICS 7, 15 \
         ou 8 + 16 ; GRAPHICS 7 sous les joueurs), lit le bloc de code machine depuis des DATA (READ, POKE, \
         somme de contrôle), règle les couleurs (POKE 708 à 712) puis affiche par USR. Sprites logiciels : \
         R=USR(B,S,F,X,Y) (routine atari_draw de atari-bitmap-asm). Joueurs : R=USR(B) efface la mémoire \
         des joueurs ; R=USR(B,S,F,N,X,Y) efface la zone de l'objet N (0 à 3 = joueur, 4 = missiles ; paire \
         multicolore : 0 ou 2), y copie la frame à l'octet Y (routine atari_pm_put) et écrit la position \
         horizontale X ; couleurs (POKE 704+N, 711) et largeurs (POKE 53256+N) par le programme. R = 0 \
         affiché, 1 hors de l'écran ou de la zone (rien d'écrit), 2 sprite ou frame inexistant, 3 \
         arguments refusés. Refus si le programme ne tient pas sous l'écran. Vérifié dans MAME : \
         sprite-verify atari-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        AtariPmg.supports(machine, mode) || AtariBitmap.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        ATARI_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::atari8::{
            Kind, MAX_LINE, MAX_TEXT_LINE, Params, SpriteFrames, bitmap_placements,
            graphics_number, pm_placements, program,
        };
        let memory = atari_memory(ctx)?;
        let double_line = atari_double_line(ctx)?;
        let kind = match atari8::Bitmap::of_mode(ctx.mode.id) {
            Some(b) => Kind::Bitmap(b),
            None => Kind::Players {
                double_line,
                multicolor: ctx.mode.id == "hw-multicolor",
            },
        };
        let (start, step) = crate::basic::numbering(ctx.options, MAX_LINE)?;
        let range = frame_range(ctx.options)?;
        let mut sprites = Vec::new();
        let mut sizes = Vec::new();
        let mut pm_frames = Vec::new();
        let mut colours = ATARI_PLAYFIELD;
        for (n, &sref) in ctx.sprites.iter().enumerate() {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let codes: Vec<u8> = cc.codes.iter().map(|c| c.0 as u8).collect();
            let frames = basic_frames(ctx, sref, sprite, range)?;
            let mut encoded = Vec::new();
            for (k, f) in frames.iter().enumerate() {
                let bytes = match kind {
                    Kind::Bitmap(b) => atari8::encode_bitmap(&cc, f.frame, b)?,
                    Kind::Players { .. } => {
                        if double_line && f.frame.size().height > 120 {
                            return Err(FormatError::Unsupported(tr!(
                                "sprite « {} » : hauteur {} ; en double ligne, un joueur affiche au plus 120 octets (240 lignes de balayage)",
                                sprite.name,
                                f.frame.size().height
                            )));
                        }
                        atari_player_frame(&cc, f.frame)?
                    }
                };
                pm_frames.push((
                    n as u8,
                    k as u8,
                    f.frame.size().height,
                    [
                        codes.get(1).copied().unwrap_or(0),
                        codes.get(2).copied().unwrap_or(0),
                    ],
                ));
                encoded.push(bytes);
            }
            if let (0, Kind::Bitmap(b)) = (n, kind) {
                let c = atari_bitmap_colours(b, &codes);
                colours = [c[0], c[1], c[2], c[3]];
            }
            sizes.push((sprite.size.width, sprite.size.height, encoded.len()));
            sprites.push(SpriteFrames {
                name: crate::basic::ascii_text(&sprite.name),
                frames: encoded,
            });
        }
        let shows = match kind {
            Kind::Bitmap(b) => bitmap_placements(b, &sizes),
            Kind::Players {
                double_line,
                multicolor,
            } => pm_placements(multicolor, double_line, &pm_frames),
        };
        let example = ctx.options.flag("exemple", true)?.then_some(&shows[..]);
        let rem = |s: String| atari_basic_text(&s, MAX_TEXT_LINE - 12);
        let title = rem(format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            t(ctx.machine.name)
        ));
        let screen = kind.screen();
        let help = match kind {
            Kind::Bitmap(b) => vec![
                rem(format!(
                    "R=USR(B,S,F,X,Y) X=0-{} Y=0-{}",
                    b.width - 1,
                    b.lines - 1
                )),
                rem(tr!("R : 0 AFFICHE, 1 HORS ECRAN, 2 INCONNU, 3 ARGUMENTS")),
            ],
            Kind::Players { multicolor, .. } => vec![
                rem(if multicolor {
                    tr!("R=USR(B,S,F,N,X,Y) N=0 OU 2 (PAIRE)")
                } else {
                    tr!("R=USR(B,S,F,N,X,Y) N=0-3 JOUEUR, 4 MISSILES")
                }),
                rem(tr!("R=USR(B) EFFACE LES JOUEURS")),
                rem(tr!("R : 0 AFFICHE, 1 HORS ZONE, 2 INCONNU, 3 ARGUMENTS")),
            ],
        };
        let k = if memory == atari8::Memory::K16 {
            16
        } else {
            64
        };
        let memory_message = atari_basic_text(&tr!("{k} KO DE MEMOIRE REQUIS"), 60);
        let data_message = atari_basic_text(&tr!("ERREUR DANS LES DATA"), 60);
        let g = program(&Params {
            kind,
            memory,
            sprites: &sprites,
            start,
            step,
            colours,
            example,
            title: &title,
            help: &help,
            memory_message: &memory_message,
            data_message: &data_message,
        })?;
        let up = ctx.base.to_uppercase();
        let top = crate::basic::atari8::ram_top(memory);
        let mut manifest = vec![
            tr!(
                "{}.lst : programme Atari BASIC ({} lignes, fins de ligne ATASCII $9B), lu par ENTER \"D:{up}.LST\" ; {}_lst.txt : même texte (fins de ligne LF), à lire ou à taper ; {}.BAS : programme tokenisé (format de SAVE, {} octets en mémoire), lu par LOAD \"D:{up}.BAS\" puis RUN.",
                ctx.base,
                g.lines.len(),
                ctx.base,
                ctx.base,
                g.tokenized.memory().len()
            ),
            tr!(
                "Mémoire : RAMSIZ ≥ {top} exigé (IF PEEK(740)<{top}) ; POKE 106,{} abaisse RAMTOP de {} Ko ; GRAPHICS {}+16 (liste d'affichage en {}) ; bloc de {} octets en {} (B) lu depuis les DATA à partir de la ligne {} (somme {}) ; programme de {} à {} sans DOS ; {} octet(s) libre(s) avant l'écran (un DOS en prend davantage).",
                g.ram_top,
                (usize::from(top) - usize::from(g.ram_top)) / 4,
                graphics_number(screen),
                g.display_list,
                g.block.len(),
                g.base,
                g.data_line,
                g.checksum,
                crate::basic::atari8::VNTP,
                usize::from(crate::basic::atari8::VNTP) + g.tokenized.memory().len() - 1,
                g.spare
            ),
        ];
        manifest.push(match kind {
            Kind::Bitmap(b) => tr!(
                "afficher : R=USR(B,S,F,X,Y), S = sprite, F = frame, X = 0–{}, Y = 0–{} ; R = 0 affiché, 1 hors de l'écran (rien d'écrit), 2 sprite ou frame inexistant, 3 arguments refusés ; écran : (écran AND masque) OR données (atari_draw, SAVMSC).",
                b.width - 1,
                b.lines - 1
            ),
            Kind::Players {
                double_line,
                multicolor,
            } => tr!(
                "afficher : R=USR(B,S,F,N,X,Y), N = {} ; zone de l'objet effacée puis frame copiée à l'octet Y ({}), HPOS = X ; R=USR(B) efface la mémoire des joueurs ; couleurs POKE 704+N (cinquième joueur : POKE 711), largeurs POKE 53256+N ; PMBASE = {} (POKE 54279), GPRIOR = {} (POKE 623), SDMCTL = {} (POKE 559), GRACTL = 3 (POKE 53277).",
                if multicolor {
                    t("0 ou 2 (paire N, N + 1)")
                } else {
                    t("0 à 3 (joueur) ou 4 (missiles, cinquième joueur)")
                },
                if double_line {
                    t("double ligne, zones de 128 octets")
                } else {
                    t("simple ligne, zones de 256 octets")
                },
                g.ram_top,
                if multicolor { 33 } else { 17 },
                if double_line { 46 } else { 62 }
            ),
        });
        for (n, s) in sprites.iter().enumerate() {
            manifest.push(tr!(
                "sprite {n} : « {} », {} frame(s) de {} octets.",
                s.name,
                s.frames.len(),
                s.frames.first().map_or(0, Vec::len)
            ));
        }
        if example.is_some() {
            let total: usize = sizes.iter().map(|s| s.2).sum();
            let rows = g
                .stripes
                .map(|(a, b)| format!("{a}–{b}"))
                .unwrap_or_else(|| "-".into());
            manifest.push(tr!(
                "exemple : {} affichage(s) sur {total} frame(s) ; fond : bandes de couleurs (COLOR, PLOT, DRAWTO) sur les lignes {rows} de l'écran ; boucle finale {} (POKE 77,0 : pas d'économiseur d'écran).",
                shows.len(),
                g.end_line
            ));
        }
        manifest.push(tr!(
            "atari_bas.s : source vasm6502_oldstyle du préambule et de la routine (org {}), pour référence.",
            g.base
        ));
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.lst", ctx.base),
                    bytes: g.lst,
                },
                OutputFile {
                    name: format!("{}_lst.txt", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.BAS", ctx.base),
                    bytes: g.bas,
                },
                OutputFile {
                    name: "atari_bas.s".into(),
                    bytes: crate::basic::atari8::block_source(kind, g.base).into_bytes(),
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

// ---------------------------------------------------------------------------
// Camputers Lynx 48K, 96K et 128K (trois plans de bits)
// ---------------------------------------------------------------------------

/// Statut des exports Lynx : vecteur de référence, décodeur inverse, modèle
/// de l'écran, programme assemblé, et `sprite-verify lynx` (MAME 0.264,
/// pilotes `lynx48k` avec ses deux jeux de ROM, `lynx96k` et `lynx128k` :
/// écran entier identique au modèle).
const LYNX_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Sprite logiciel masqué du Lynx : masque et trois plans par ligne.
pub struct LynxPlanar;

impl Exporter for LynxPlanar {
    fn id(&self) -> &'static str {
        "lynx-planar"
    }
    fn name(&self) -> &'static str {
        t("Camputers Lynx : sprite masqué en trois plans (bleu, rouge, vert)")
    }
    fn status(&self) -> ExportStatus {
        LYNX_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : en-tête de 4 octets (W = largeur en octets (w + 7) / 8, hauteur h, largeur w en \
         pixels sur 2 octets, poids faible d'abord), puis pour chaque ligne W octets de masque, W du plan \
         bleu, W du rouge, W du vert. Pixel p de la ligne dans l'octet p / 8, bit 7 − p mod 8 (pixel de \
         gauche dans le bit 7, comme la mémoire vidéo) ; masque 1 = pixel transparent (écran conservé), \
         0 = pixel du sprite ; plans : bits de la couleur (bleu = bit 0, rouge = bit 1, vert = bit 2 du \
         numéro de couleur du BASIC). Données non décalées : la routine de lynx-asm décale chaque ligne \
         de x mod 8 bits. Même format sur le 48K, le 96K et le 128K.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "lynx" && crate::asm::LynxModel::of_mode(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = lynx::encoded_len(sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(lynx::encode_frame(&cc, f.frame)?);
            }
            let name = format!("{}_{}.lyp", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {len} octets ({} octets par ligne et par plan)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                lynx::row_bytes(sprite.size.width)
            ));
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Routine Z80 d'affichage masqué Lynx + programme d'exemple (cassette
/// `.tap` produite par sjasmplus).
pub struct LynxAsm;

impl Exporter for LynxAsm {
    fn id(&self) -> &'static str {
        "lynx-asm"
    }
    fn name(&self) -> &'static str {
        t("Camputers Lynx : routine Z80 d'affichage masqué (sjasmplus) + cassette .tap d'exemple")
    }
    fn status(&self) -> ExportStatus {
        LYNX_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "lynx_draw.asm : routine lynx_draw (Z80A, sjasmplus) du modèle du mode (48K et 96K, ou 128K) : \
         HL = frame lynx-planar, DE = colonne x en pixels, C = ligne y (0–251) ; Cy = 1 et rien d'écrit si \
         x + w dépasse la ligne (256 ou 512 pixels) ou y + h > 252 ; détruit AF, AF', BC, DE, HL. Chaque \
         ligne est décalée de x mod 8 bits, puis chaque octet de chaque plan est écrit par la routine de la \
         ROM qu'utilise l'affichage des caractères ($08B6 sur le 48K et le 96K, $0AF2 et $0AF7 sur le \
         128K), seule à pouvoir lire la mémoire vidéo : ROM d'origine requise. exemple.asm : sjasmplus \
         exemple.asm produit exemple.tap (programme en $7000) ; MLOAD \"EXEMPLE\" puis lecture de la \
         cassette : le programme remplit l'écran d'un motif aux 8 couleurs et affiche la première frame à \
         quatre positions (décalages 0, 3, 5 et 7).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        LynxPlanar.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let model = crate::asm::LynxModel::of_mode(ctx.mode.id).ok_or_else(|| {
            FormatError::Unsupported(tr!("mode {} : pas un mode du Lynx", ctx.mode.id))
        })?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = lynx::encode_frame(&cc, f.frame)?;
        let mut files = vec![OutputFile {
            name: "lynx_draw.asm".into(),
            bytes: crate::asm::lynx_draw_routine(model).into_bytes(),
        }];
        let mut manifest = vec![tr!(
            "lynx_draw.asm : routine lynx_draw ({}) ; appelle la ROM d'origine ({}).",
            match model {
                crate::asm::LynxModel::Lynx48 => t("Lynx 48K et 96K"),
                crate::asm::LynxModel::Lynx128 => t("Lynx 128K"),
            },
            match model {
                crate::asm::LynxModel::Lynx48 => "$08B6",
                crate::asm::LynxModel::Lynx128 => "$0AF2, $0AF7",
            }
        )];
        if data.len() > model.example_frame_max() {
            manifest.push(tr!(
                "Pas de programme d'exemple : la première frame ({} octets) ne tient pas entre $7000 et la pile du BASIC avec le programme (au plus {} octets).",
                data.len(),
                model.example_frame_max()
            ));
            return Ok(ExportOutput {
                files,
                manifest,
                records: Vec::new(),
            });
        }
        let size = f.frame.size();
        let positions = lynx_example_positions(model.width(), size.width, size.height);
        let dn = format!("{}_exemple.lyp", ctx.base);
        let program = crate::asm::lynx_example_tap(&crate::asm::LynxExample {
            model,
            tap: "exemple.tap",
            name: LYNX_TAPE_NAME,
            data: &dn,
            pattern: LYNX_PATTERN,
            positions: &positions,
        });
        let places: Vec<String> = positions
            .iter()
            .map(|(x, y)| format!("({x}, {y})"))
            .collect();
        manifest.push(tr!(
            "exemple.asm : « {} », frame {}, aux positions {} ; fond : 8 couleurs (motif des plans bleu, rouge, vert). sjasmplus exemple.asm produit exemple.tap ; chargement : MLOAD \"{LYNX_TAPE_NAME}\" puis lecture de la cassette.",
            f.sprite.name,
            f.frame_index,
            places.join(", ")
        ));
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.asm".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export Lynx BASIC.
const LYNX_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "papier",
        description: ts!("couleur du papier (PAPER, 0 à 7) : fond effacé par CLS"),
        default: "0",
    },
    ExportOption {
        name: "encre",
        description: ts!("couleur de l'encre (INK, 0 à 7) : texte"),
        default: "7",
    },
    ExportOption {
        name: "nom",
        description: ts!(
            "nom du programme sur la cassette (1 à 9 lettres majuscules ou chiffres) ; le bloc de code porte ce nom suivi de M"
        ),
        default: "SPRITES",
    },
    ExportOption {
        name: "memoire",
        description: ts!(
            "mémoire visée : 48 (Lynx 48K et 96K, HIMEM 40952), 96 (Lynx 96K seulement, HIMEM 57336) ; 128 pour l'écran du 128K"
        ),
        default: ts!("48 (256 pixels) ou 128 (512 pixels)"),
    },
];

/// Statut de `lynx-basic` : vecteurs de référence (programme relu dans la
/// mémoire de l'émulateur), binaire comparé à sjasmplus, cassette relue,
/// et `sprite-verify lynx-basic` (MAME 0.264, `LOAD` puis `RUN` sur le 48K,
/// le 96K et le 128K, écran entier identique au modèle).
const LYNX_BASIC_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Camputers Lynx : programme Lynx BASIC qui réserve la mémoire, charge le
/// code machine par `MLOAD` et l'appelle par `CALL` (ADR-085).
pub struct LynxBasic;

impl Exporter for LynxBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "lynx-basic"
    }
    fn name(&self) -> &'static str {
        t("Camputers Lynx : programme Lynx BASIC (RESERVE, MLOAD du code machine, CALL)")
    }
    fn status(&self) -> ExportStatus {
        LYNX_BASIC_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Programme Lynx BASIC en texte (.bas, une instruction par ligne) et cassette .tap : bloc B du \
         programme (LOAD \"SPRITES\" puis RUN), puis bloc M du code machine. Le programme réserve le haut \
         de la mémoire (RESERVE base), charge le bloc par MLOAD \"SPRITESM\" (suite de la cassette), règle \
         PAPER et INK, efface l'écran (CLS), puis affiche par un sous-programme : S=sprite, F=frame, X=0–255 \
         (511 sur le 128K), Y=0–251, GOSUB : POKE base+3,S, POKE base+4,F, DPOKE base+5,X, POKE base+7,Y, \
         CALL base. Le bloc contient un préambule, la routine lynx_draw de lynx-asm (masque et trois plans, \
         au pixel près, par les routines de la ROM d'origine), la table des sprites et les frames \
         lynx-planar ; au retour, HL vaut 0 (dessiné), 1 (hors de l'écran, rien d'écrit) ou 2 (sprite ou \
         frame inexistant). Refus si le programme, 513 octets de pile et le bloc ne tiennent pas sous HIMEM \
         (40952 sur le 48K, 57336 sur le 96K et le 128K). Vérifié dans MAME : sprite-verify lynx-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        LynxPlanar.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        LYNX_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::lynx::{Memory, Params, SpriteFrames, example_placements, program};
        let model = crate::asm::LynxModel::of_mode(ctx.mode.id).ok_or_else(|| {
            FormatError::Unsupported(tr!("mode {} : pas un mode du Lynx", ctx.mode.id))
        })?;
        let memory = Memory::from_option(model, ctx.options.get("memoire"))?;
        let (start, step) = crate::basic::numbering(ctx.options, crate::basic::lynx::MAX_LINE)?;
        let paper = ctx.options.number("papier", 0, 0..=7)? as u8;
        let ink = ctx.options.number("encre", 7, 0..=7)? as u8;
        let name = ctx.options.get("nom").unwrap_or("SPRITES").to_owned();
        crate::basic::lynx::check_name(&name)?;
        let range = frame_range(ctx.options)?;
        let mut sprites = Vec::new();
        let mut sizes = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = basic_frames(ctx, sref, sprite, range)?
                .iter()
                .map(|f| lynx::encode_frame(&cc, f.frame))
                .collect::<Result<Vec<_>, _>>()?;
            sizes.push((sprite.size.width, sprite.size.height, frames.len()));
            sprites.push(SpriteFrames {
                name: crate::basic::ascii_text(&sprite.name),
                frames,
            });
        }
        let places = example_placements(model.width(), &sizes);
        let example = ctx.options.flag("exemple", true)?.then_some(&places[..]);
        let rem = |s: String| -> String {
            crate::basic::basic_ascii(&s)
                .to_uppercase()
                .trim_start()
                .chars()
                .take(crate::basic::lynx::MAX_TEXT_LINE - 12)
                .collect()
        };
        let title = rem(format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            t(ctx.machine.name)
        ));
        let help = |show: u32| {
            vec![
                rem(tr!(
                    "S=SPRITE F=FRAME X=0-{} Y=0-251 : GOSUB {show}",
                    model.width() - 1
                )),
                rem(tr!("HL : 0 DESSINE, 1 HORS ECRAN, 2 INCONNU")),
            ]
        };
        let mut params = Params {
            memory,
            sprites: &sprites,
            start,
            step,
            paper,
            ink,
            example,
            title: &title,
            help: &help(0),
            name: &name,
        };
        // Numérotation indépendante du texte des REM : deux passes.
        let first = program(&params)?;
        let help_text = help(first.show_line);
        params.help = &help_text;
        let g = program(&params)?;
        let start_addr = usize::from(memory.program_start());
        let mut manifest = vec![
            tr!(
                "{}.bas : programme Lynx BASIC ({}), {} lignes, {} octets en mémoire ; {}.tap : bloc B « {name} » (programme) puis bloc M « {} » ({} octets chargés en {}, exécution 0 : retour au BASIC).",
                ctx.base,
                memory.label(),
                g.lines.len(),
                g.tokens.len(),
                ctx.base,
                g.code_name,
                g.block.len(),
                g.base
            ),
            tr!(
                "Chargement : LOAD \"{name}\" puis RUN ; RESERVE {} fixe HIMEM, MLOAD \"{}\" lit le bloc suivant de la cassette, PAPER {paper}, INK {ink}, CLS. Saisie au clavier : taper le .bas (une instruction par ligne), rembobiner la cassette puis RUN (MLOAD passe le bloc B).",
                g.base,
                g.code_name
            ),
            tr!(
                "Mémoire : programme de {start_addr} à {} ; pile : 513 octets au moins (exigés par RESERVE) ; bloc de code de {} à {} (HIMEM d'origine {}) ; {} octet(s) libre(s).",
                start_addr + g.tokens.len() - 1,
                g.base,
                usize::from(memory.top()) - 1,
                memory.top(),
                g.spare
            ),
            tr!(
                "afficher (une instruction par ligne, le BASIC du Lynx n'a pas de séparateur « : ») : S=sprite, F=frame, X=0–{}, Y=0–251, GOSUB {} ; le sous-programme fait POKE {},S, POKE {},F, DPOKE {},X, POKE {},Y, CALL {} ; HL = 0 dessiné, 1 hors de l'écran (rien d'écrit), 2 sprite ou frame inexistant ; DE, IX, IY préservés.",
                model.width() - 1,
                g.show_line,
                g.base + crate::basic::lynx::PARAM_SPRITE,
                g.base + crate::basic::lynx::PARAM_FRAME,
                g.base + crate::basic::lynx::PARAM_X,
                g.base + crate::basic::lynx::PARAM_Y,
                g.base
            ),
        ];
        for (n, s) in sprites.iter().enumerate() {
            manifest.push(tr!(
                "sprite {n} : « {} », {} frame(s) de {} octets (lynx-planar).",
                s.name,
                s.frames.len(),
                s.frames.first().map_or(0, Vec::len)
            ));
        }
        if example.is_some() {
            let total: usize = sizes.iter().map(|s| s.2).sum();
            manifest.push(tr!(
                "exemple : {} copie(s) sur {total} frame(s), de gauche à droite à partir de (8, 6), décalages 0, 3, 5, 7 dans l'octet ; boucle finale {} GOTO {}.",
                places.len(),
                g.end_line,
                g.end_line
            ));
        }
        manifest.push(tr!(
            "lynx_bas.asm : source sjasmplus du préambule et de la routine (ORG {}), pour référence.",
            g.base
        ));
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.tap", ctx.base),
                    bytes: g.tape,
                },
                OutputFile {
                    name: "lynx_bas.asm".into(),
                    bytes: crate::basic::lynx::block_source(memory, g.base).into_bytes(),
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Nom de la cassette du programme d'exemple Lynx (`MLOAD "EXEMPLE"`).
pub const LYNX_TAPE_NAME: &str = "EXEMPLE";

/// Motif du fond du programme d'exemple Lynx : octets (bleu, rouge, vert)
/// des lignes paires et impaires. Chaque groupe de 8 pixels montre les 8
/// couleurs (0 à 7 sur les lignes paires, 7 à 0 sur les impaires).
pub const LYNX_PATTERN: [[u8; 3]; 2] = [[0x55, 0x33, 0x0F], [0xAA, 0xCC, 0xF0]];

/// Positions (x, y) en pixels de la frame dans le programme d'exemple Lynx
/// (écran de `screen_w` pixels) : jusqu'à quatre copies, la copie `k` en
/// colonne `x ≡ [0, 3, 5, 7][k] (mod 8)` pour montrer les décalages, de
/// gauche à droite à partir de (8, 6), en passant à la rangée suivante
/// quand la copie dépasse la ligne ; au moins (0, 0).
pub fn lynx_example_positions(screen_w: u32, w: u32, h: u32) -> Vec<(u16, u8)> {
    const SHIFTS: [u32; 4] = [0, 3, 5, 7];
    let mut out = Vec::new();
    let (mut cx, mut y) = (8u32, 6u32);
    for s in SHIFTS {
        let mut x = cx.next_multiple_of(8) + s;
        if x + w > screen_w {
            y += h + 4;
            x = 8 + s;
        }
        if y + h > lynx::LINES || x + w > screen_w {
            break;
        }
        out.push((x as u16, y as u8));
        cx = x + w + 4;
    }
    if out.is_empty() {
        out.push((0, 0));
    }
    out
}

// ---------------------------------------------------------------------------
// Dragon 32 et Dragon 64 (VDG MC6847, SAM MC6883)
// ---------------------------------------------------------------------------

/// Statut des exports Dragon : vecteurs de référence, décodeur inverse,
/// modèle de l'écran, programme assemblé par vasm identique à la cassette,
/// et `sprite-verify dragon` (MAME 0.264, pilotes `dragon32` et `dragon64`,
/// `CLOADM` de la cassette : écran entier identique au modèle).
const DRAGON_STATUS: ExportStatus = ExportStatus::EmulatorVerified;

/// Option `memoire` des exports Dragon.
const DRAGON_OPTIONS: &[ExportOption] = &[ExportOption {
    name: "memoire",
    description: ts!(
        "mémoire visée : 32 (Dragon 32, ou Dragon 64 en mode 32K) ou 64 (Dragon 64 en mode 64K, après EXEC 48000)"
    ),
    default: "32",
}];

/// Organisation mémoire choisie par l'option `memoire`.
fn dragon_memory(ctx: &ExportContext<'_>) -> Result<dragon::Memory, FormatError> {
    match ctx.options.get("memoire").map(str::trim) {
        None => Ok(dragon::Memory::K32),
        Some(v) => dragon::Memory::parse(v).ok_or_else(|| {
            FormatError::Unsupported(tr!("option memoire : « {v} » (32 ou 64 attendu)"))
        }),
    }
}

/// Géométrie du mode de l'export.
fn dragon_graphics(ctx: &ExportContext<'_>) -> Result<DragonGraphics, FormatError> {
    sprite_hardware::profiles::dragon::graphics_of(ctx.mode.id).ok_or_else(|| {
        FormatError::Unsupported(tr!(
            "mode {} : pas un écran graphique du Dragon",
            ctx.mode.id
        ))
    })
}

/// Sprite logiciel masqué du Dragon, décalages précalculés.
pub struct DragonBitmap;

impl Exporter for DragonBitmap {
    fn id(&self) -> &'static str {
        "dragon-bitmap"
    }
    fn name(&self) -> &'static str {
        t("Dragon 32 et 64 : sprite masqué à décalages précalculés (PMODE 0 à 4)")
    }
    fn status(&self) -> ExportStatus {
        DRAGON_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : en-tête de 2 + 3P octets (hauteur h, P = pixels par octet, 4 ou 8, puis pour chaque \
         décalage s de 0 à P − 1 : largeur L du bloc en octets et position du bloc sur 2 octets, poids fort \
         d'abord), puis P blocs : pour chaque ligne, L octets de masque (1 = écran conservé) et L octets de \
         données. Pixel de gauche dans les bits de poids fort (2 bits par pixel en 4 couleurs, 1 bit en \
         2 couleurs), comme la mémoire de l'écran : affichage écran = (écran AND masque) OR données avec le \
         bloc s = x mod P. Aucune couleur écrite : jeu imposé par le bit CSS du mode.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "dragon" && sprite_hardware::profiles::dragon::graphics_of(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let g = dragon_graphics(ctx)?;
        let mut files = Vec::new();
        let mut manifest = vec![tr!(
            "PMODE {}, CSS {} : écran {}×{}, {} octets par ligne, {} pixels par octet.",
            g.pmode,
            g.css,
            g.width,
            g.lines,
            g.bytes_per_line(),
            g.ppb
        )];
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = dragon::encoded_len(g, sprite.size);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(dragon::encode_frame(&cc, f.frame, g)?);
            }
            let name = format!("{}_{}.dgb", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} frame(s) de {len} octets ({} décalages)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                frames.len(),
                g.ppb
            ));
            manifest.extend(frame_index_lines(&frames, |_| len));
            if let Some(first) = bytes.get(..bytes.len().min(16)) {
                manifest.push(tr!("  premiers octets : {}", hex(first)));
            }
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Routine 6809 d'affichage masqué + programme d'exemple (source vasm et
/// cassette `.cas`).
pub struct DragonAsm;

impl Exporter for DragonAsm {
    fn id(&self) -> &'static str {
        "dragon-asm"
    }
    fn name(&self) -> &'static str {
        t("Dragon 32 et 64 : routine 6809 d'affichage masqué (vasm) + cassette .cas d'exemple")
    }
    fn status(&self) -> ExportStatus {
        DRAGON_STATUS
    }
    fn description(&self) -> &'static str {
        t(
            "dragon_draw.s : routine dragon_draw (6809E, vasm6809_oldstyle, code relogeable, la même pour \
         tous les modes) : X = frame dragon-bitmap, A = colonne x en pixels, B = ligne y, U = descripteur \
         de l'écran (adresse sur 2 octets, octets par ligne, lignes) ; C = 1 et rien d'écrit si x / P + L \
         dépasse la ligne ou y + h l'écran ; détruit X et CC. exemple.s : vasm6809_oldstyle -Fbin -o \
         exemple.bin exemple.s produit le binaire brut chargé en $2600 ; exemple.cas contient les mêmes \
         octets pour CLOADM puis EXEC : le programme règle le SAM (écran en $0C00) et le PIA (PMODE et CSS \
         du mode), remplit l'écran d'un motif et affiche la première frame à quatre positions au plus \
         (décalages différents), interruptions masquées. Option memoire : 32 (fin avant $7B00) ou 64 \
         (Dragon 64 en mode 64K, fin avant $BB00).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        DragonBitmap.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        DRAGON_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let g = dragon_graphics(ctx)?;
        let memory = dragon_memory(ctx)?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = dragon::encode_frame(&cc, f.frame, g)?;
        let mut files = vec![OutputFile {
            name: "dragon_draw.s".into(),
            bytes: crate::asm::DRAGON_DRAW.to_owned().into_bytes(),
        }];
        let mut manifest = vec![tr!(
            "dragon_draw.s : routine dragon_draw (relogeable ; descripteur de l'écran du PMODE {} : {} octets par ligne, {} lignes).",
            g.pmode,
            g.bytes_per_line(),
            g.lines
        )];
        let size = f.frame.size();
        let positions = dragon_example_positions(g, size.width, size.height);
        let dn = format!("{}_exemple.dgb", ctx.base);
        let example = crate::asm::DragonExample {
            memory,
            graphics: g,
            data: &dn,
            pattern: dragon_pattern(g),
            positions: &positions,
        };
        let binary = crate::asm::dragon_example_binary(&example, &data);
        let room = usize::from(memory.end() - dragon::Memory::ORG);
        if binary.len() > room {
            manifest.push(tr!(
                "Pas de programme d'exemple : avec son code, la première frame occupe {} octets, plus que les {room} disponibles de ${:04X} à ${:04X} (memoire={}{}).",
                binary.len(),
                dragon::Memory::ORG,
                memory.end() - 1,
                memory.kib(),
                if memory == dragon::Memory::K32 {
                    t(" ; essayer memoire=64 sur un Dragon 64")
                } else {
                    ""
                }
            ));
            return Ok(ExportOutput {
                files,
                manifest,
                records: Vec::new(),
            });
        }
        let source = crate::asm::dragon_example_source(&example);
        let exec = dragon::Memory::ORG + crate::asm::DRAGON_EXAMPLE_START;
        let cas = dragon::cas_file(DRAGON_TAPE_NAME, dragon::Memory::ORG, exec, &binary)?;
        let places: Vec<String> = positions
            .iter()
            .map(|(x, y)| format!("({x}, {y})"))
            .collect();
        manifest.push(tr!(
            "exemple.s : « {} », frame {}, aux positions {} ; mémoire {} Ko : {} octets chargés de ${:04X} à ${:04X}, entrée en ${exec:04X}, écran en ${:04X}. vasm6809_oldstyle -Fbin -o exemple.bin exemple.s",
            f.sprite.name,
            f.frame_index,
            places.join(", "),
            memory.kib(),
            binary.len(),
            dragon::Memory::ORG,
            usize::from(dragon::Memory::ORG) + binary.len() - 1,
            dragon::SCREEN
        ));
        manifest.push(if memory == dragon::Memory::K64 {
            tr!(
                "exemple.cas : sur un Dragon 64, EXEC 48000 (mode 64K), puis CLOADM\"{DRAGON_TAPE_NAME}\" et EXEC."
            )
        } else {
            tr!("exemple.cas : CLOADM\"{DRAGON_TAPE_NAME}\" puis EXEC.")
        });
        files.push(OutputFile {
            name: dn,
            bytes: data,
        });
        files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: source.into_bytes(),
        });
        files.push(OutputFile {
            name: "exemple.cas".into(),
            bytes: cas,
        });
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Nom du fichier de la cassette d'exemple Dragon (`CLOADM"EXEMPLE"`).
pub const DRAGON_TAPE_NAME: &str = "EXEMPLE";

/// Motif du fond de l'exemple Dragon en 4 couleurs : pixels 0, 1, 2, 3 puis
/// 3, 2, 1, 0.
pub const DRAGON_PATTERN4: [u8; 2] = [0x1B, 0xE4];

/// Motif du fond de l'exemple Dragon en 2 couleurs.
pub const DRAGON_PATTERN2: [u8; 2] = [0x5A, 0xC3];

/// Motif du fond de l'exemple pour l'écran `g`.
pub fn dragon_pattern(g: DragonGraphics) -> [u8; 2] {
    if g.ppb == 4 {
        DRAGON_PATTERN4
    } else {
        DRAGON_PATTERN2
    }
}

/// Positions (x, y) en pixels de la frame dans le programme d'exemple
/// Dragon (écran `g`) : jusqu'à quatre copies aux décalages `x mod P` = 0,
/// 1, 2, 3 (4 couleurs) ou 0, 3, 5, 7 (2 couleurs), de gauche à droite à
/// partir de (8, 6) (ou (8, 3) sur 96 lignes), en passant à la rangée
/// suivante quand la copie dépasse la ligne ; au moins (0, 0).
pub fn dragon_example_positions(g: DragonGraphics, w: u32, h: u32) -> Vec<(u8, u8)> {
    let shifts: &[u32] = if g.ppb == 4 {
        &[0, 1, 2, 3]
    } else {
        &[0, 3, 5, 7]
    };
    let (top, gap) = if g.lines == 96 { (3, 2) } else { (6, 4) };
    let mut out = Vec::new();
    let (mut cx, mut y) = (8u32, top);
    for &s in shifts {
        let mut x = cx.next_multiple_of(g.ppb) + s;
        if x + w > g.width {
            y += h + gap;
            x = 8 + s;
        }
        if y + h > g.lines || x + w > g.width {
            break;
        }
        out.push((x as u8, y as u8));
        cx = x + w + 4;
    }
    if out.is_empty() {
        out.push((0, 0));
    }
    out
}

/// Vrai pour le 160×100 de la CGA (sinon 320×200).
fn cga_text_mode(mode: &ModeProfile) -> bool {
    mode.id == "sw-160x100"
}

/// Octets d'une frame `cga-linear` (160×100 ou 320×200 selon le mode).
fn cga_frame(
    ctx: &ExportContext<'_>,
    frame: &sprite_core::Frame,
    sprite: &sprite_core::Sprite,
) -> Result<Vec<u8>, FormatError> {
    if cga_text_mode(ctx.mode) {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        cga::encode_text_frame(frame, ctx.mode.transparency, &cc.codes)
    } else {
        cga::encode_mode4_frame(frame, ctx.mode.transparency)
    }
}

/// PC CGA : sprite masqué brut (160×100 ou 320×200) et réglage de palette.
pub struct CgaLinear;

impl Exporter for CgaLinear {
    fn id(&self) -> &'static str {
        "cga-linear"
    }
    fn name(&self) -> &'static str {
        t("PC CGA : sprite masqué (masque + donnée par octet d'écran), réglage de palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "160×100 (.cgt) : par frame, rangées de haut en bas, pour chaque cellule de 2 pixels un octet de masque \
         puis un octet d'attribut (pixel gauche = quartet haut = couleur de fond, pixel droit = quartet bas = \
         encre, codes RGBI ; quartet de masque F = transparent) ; attribut de la cellule c de la rangée y en \
         B800:160y+2c+1, caractère DEh en B800:160y+2c. 320×200 (.cgs) : par frame, lignes de haut en bas, pour \
         chaque octet d'écran (4 pixels de 2 bits, pixel de gauche dans les bits 7-6) un octet de masque (11 = \
         transparent) puis un octet de donnée ; ligne y en B800:2000h×(y AND 1)+80×(y>>1). Affichage : écran = \
         (écran AND masque) OR donnée. Fichier .pal (320×200) : mode BIOS (4 ou 5) puis valeur du registre 3D9h \
         (fond, intensité, palette). Vérifié dans DOSBox 0.74-3 (machine=cga).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "pc-cga" && (mode == "sw-160x100" || mode == "sw-320x200")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let text = cga_text_mode(ctx.mode);
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let per_row = if text {
                sprite.size.width.div_ceil(2)
            } else {
                sprite.size.width.div_ceil(4)
            };
            let len = (per_row * sprite.size.height * 2) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(cga_frame(ctx, f.frame, f.sprite)?);
            }
            let ext = if text { "cgt" } else { "cgs" };
            let name = format!("{}_{}.{ext}", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {per_row} {} par ligne, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                if text {
                    t("cellules")
                } else {
                    t("octets d'écran")
                }
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if !text
            && let Some(sprite) = ctx
                .sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let pal = cga::encode_mode4_palette(&cc.codes)?;
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: pal.to_vec(),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal = mode BIOS {} puis 3D9h = {:02X}h.",
                pal[0],
                pal[1]
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// PC CGA : routine x86 + programme `.COM` d'exemple.
pub struct CgaAsm;

impl Exporter for CgaAsm {
    fn id(&self) -> &'static str {
        "cga-asm"
    }
    fn name(&self) -> &'static str {
        t("PC CGA : routine x86 d'affichage masqué (vasm, AT&T) + exemple .COM")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "cga_draw.s (8086 mode réel, vasm vasmx86_std, syntaxe AT&T). 320×200 : cga_draw_masked, DS:SI = données \
         cga-linear d'une frame, ES:DI = B800h:(2000h×(y AND 1)+80×(y>>1)+x/4), CX = largeur en octets, DX = \
         hauteur ; détruit AX, CX, DX, SI, DI, BP ; positionnement à l'octet (4 pixels). 160×100 : \
         cga_text_draw_masked, ES:DI = B800h:(160y+2×(x/2)+1), CX = largeur en cellules, DX = hauteur ; détruit \
         AX, BX, CX, DX, SI, DI, BP ; positionnement à la cellule (2 pixels) ; chaque accès attend le début d'un \
         retour de balayage (bit 0 de 3DAh, interruptions masquées pendant l'accès) contre la neige de la carte \
         IBM. exemple.s : vasmx86_std -Fbin -o exemple.com exemple.s (DOS) : mode, palette ou 6845, fond, première \
         frame, attente d'une touche, retour au mode texte. Vérifié dans DOSBox 0.74-3 (machine=cga, sans \
         émulation de la neige).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        CgaLinear.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let text = cga_text_mode(ctx.mode);
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = cga_frame(ctx, f.frame, f.sprite)?;
        let size = f.frame.size();
        let dn = format!("{}.{}", ctx.base, if text { "cgt" } else { "cgs" });
        let pn = format!("{}.pal", ctx.base);
        let (x, y) = if text { (64, 40) } else { (128, 80) };
        let program = crate::asm::cga_example_com(&crate::asm::CgaExample {
            text,
            data: &dn,
            palette: &pn,
            width: size.width as u16,
            height: size.height as u16,
            fill: 0,
            positions: &[(x, y)],
            wait_key: true,
        });
        let routine = if text {
            crate::asm::CGA_TEXT_DRAW_MASKED
        } else {
            crate::asm::CGA_DRAW_MASKED
        };
        let mut files = vec![
            OutputFile {
                name: "cga_draw.s".into(),
                bytes: routine.as_bytes().to_vec(),
            },
            OutputFile {
                name: dn,
                bytes: data,
            },
        ];
        if !text {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            files.push(OutputFile {
                name: pn,
                bytes: cga::encode_mode4_palette(&cc.codes)?.to_vec(),
            });
        }
        files.push(OutputFile {
            name: "exemple.s".into(),
            bytes: program.into_bytes(),
        });
        Ok(ExportOutput {
            files,
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, en ({x}, {y}) sur fond de valeur 0 (noir en 160×100) ; une touche rend la main.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Vrai pour le mode 10h de l'EGA (sinon 0Dh).
fn ega_mode10h(mode: &ModeProfile) -> bool {
    mode.id == "sw-mode10h"
}

/// Taille maximale des données du programme d'exemple `.COM` de l'EGA
/// (routine, programme et frame tiennent dans le segment de 64 Ko).
const EGA_EXAMPLE_MAX: usize = 60_000;

/// PC EGA : sprite masqué en quatre plans (modes 0Dh et 10h), palette du 10h.
pub struct EgaPlanar;

impl Exporter for EgaPlanar {
    fn id(&self) -> &'static str {
        "ega-planar"
    }
    fn name(&self) -> &'static str {
        t(
            "PC EGA : sprite masqué en quatre plans (masque + plans 0 à 3 par octet d'écran), palette du mode 10h",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Modes 0Dh (320×200) et 10h (640×350). .egs : par frame, lignes de haut en bas, pour chaque octet \
         d'écran (8 pixels, pixel de gauche dans le bit 7) cinq octets : masque (bit à 1 = transparent) puis les \
         octets des plans 0, 1, 2 et 3 (valeur du pixel = plan 3 plan 2 plan 1 plan 0) ; octet de la ligne y en \
         A000:L×y+x/8 dans chaque plan (L = 40 en 0Dh, 80 en 10h). Affichage, plan par plan (Map Mask 3C4h \
         index 2, Read Map Select 3CEh index 4) : plan = (plan AND masque) OR donnée. Fichier .pal (10h \
         seulement) : les seize registres de palette (rgbRGB, 0 à 63) pour INT 10h AX=1002h ; le 0Dh garde la \
         palette du BIOS (index = code RGBI). Vérifié dans DOSBox 0.74-3 (machine=ega).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "pc-ega" && (mode == "sw-mode0dh" || mode == "sw-mode10h")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = ega::frame_len(sprite.size.width, sprite.size.height);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(ega::encode_frame(f.frame, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.egs", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} octets d'écran par ligne, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                sprite.size.width.div_ceil(8)
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if ega_mode10h(ctx.mode)
            && let Some(sprite) = ctx
                .sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let pal = ega::encode_palette(&cc.codes)?;
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: pal.to_vec(),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal = registres 0 à 15 : {}.",
                pal.iter()
                    .map(|v| format!("{v:02X}h"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// PC EGA : routine x86 + programme `.COM` d'exemple.
pub struct EgaAsm;

impl Exporter for EgaAsm {
    fn id(&self) -> &'static str {
        "ega-asm"
    }
    fn name(&self) -> &'static str {
        t("PC EGA : routine x86 d'affichage masqué en quatre plans (vasm, AT&T) + exemple .COM")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "ega_draw.s (8086 mode réel, vasm vasmx86_std, syntaxe AT&T) : ega_draw_masked, DS:SI = données \
         ega-planar d'une frame, ES:DI = A000h:(L×y+x/8), CX = largeur en octets, DX = hauteur, BP = L (40 en \
         0Dh, 80 en 10h) ; détruit AX, BX, CX, DX, SI, DI ; pour chaque plan p : Map Mask (3C4h, index 2) = \
         1 << p et Read Map Select (3CEh, index 4) = p, puis plan = (plan AND masque) OR donnée ; mode \
         d'écriture 0 et Bit Mask = FFh supposés (état du BIOS) ; Map Mask = 0Fh et Read Map Select = 0 en \
         sortie ; positionnement à l'octet (8 pixels). exemple.s : vasmx86_std -Fbin -o exemple.com exemple.s \
         (DOS) : mode 0Dh ou 10h, palette (10h, INT 10h AX=1002h), fond, première frame, attente d'une touche, \
         retour au mode texte ; omis si la frame dépasse 60 000 octets. Le mode 10h exige 128 Ko de mémoire \
         vidéo. Vérifié dans DOSBox 0.74-3 (machine=ega).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        EgaPlanar.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mode10h = ega_mode10h(ctx.mode);
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = ega::encode_frame(f.frame, ctx.mode.transparency)?;
        let size = f.frame.size();
        let dn = format!("{}.egs", ctx.base);
        let pn = format!("{}.pal", ctx.base);
        let (x, y) = if mode10h { (256, 140) } else { (128, 80) };
        let big = data.len() > EGA_EXAMPLE_MAX;
        let program = (!big).then(|| {
            crate::asm::ega_example_com(&crate::asm::EgaExample {
                mode10h,
                data: &dn,
                palette: mode10h.then_some(pn.as_str()),
                width: size.width as u16,
                height: size.height as u16,
                fill: [0; 4],
                positions: &[(x, y)],
                wait_key: true,
            })
        });
        let mut files = vec![
            OutputFile {
                name: "ega_draw.s".into(),
                bytes: crate::asm::EGA_DRAW_MASKED.as_bytes().to_vec(),
            },
            OutputFile {
                name: dn,
                bytes: data,
            },
        ];
        if mode10h {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            files.push(OutputFile {
                name: pn,
                bytes: ega::encode_palette(&cc.codes)?.to_vec(),
            });
        }
        let manifest = match program {
            Some(program) => {
                files.push(OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                });
                tr!(
                    "exemple.s : « {} », frame {}, en ({x}, {y}) sur fond de valeur 0 ; une touche rend la main.",
                    f.sprite.name,
                    f.frame_index
                )
            }
            None => tr!(
                "exemple.s omis : la frame « {} » ({}×{}) dépasse 60 000 octets et ne tient pas dans un programme .COM.",
                f.sprite.name,
                size.width,
                size.height
            ),
        };
        Ok(ExportOutput {
            files,
            manifest: vec![manifest],
            records: Vec::new(),
        })
    }
}

/// Taille maximale des données du programme d'exemple `.COM` du Tandy
/// (routine, programme, frame et pile tiennent dans le segment de 64 Ko).
const TANDY_EXAMPLE_MAX: usize = 60_000;

/// Statut des exporteurs Tandy selon le mode : 160×200 et 320×200 exécutés
/// dans DOSBox (`machine=tandy`, cible `tandy`), 640×200 seulement contrôlé
/// dans DOSBox-X, qui n'émule pas un SL/TL/RL (ADR-071, ADR-072).
fn tandy_status(mode: &str) -> ExportStatus {
    match mode {
        "sw-160x200" | "sw-320x200" => ExportStatus::EmulatorVerified,
        _ => ExportStatus::TestedByVectors,
    }
}

/// Tandy 1000 : sprite masqué des modes en 16 couleurs (160×200, 320×200
/// et Video II 640×200 ; quatre bits par pixel), palette.
pub struct TandyLinear;

impl Exporter for TandyLinear {
    fn id(&self) -> &'static str {
        "tandy-linear"
    }
    fn name(&self) -> &'static str {
        t(
            "Tandy 1000 : sprite masqué en 16 couleurs (160×200, 320×200, 640×200 ; masque, donnée par octet), palette",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        tandy_status(mode)
    }
    fn description(&self) -> &'static str {
        t(
            "Modes en 16 couleurs du Tandy 1000 : 160×200 (08h) et 320×200 (09h) de toute la famille, Video II \
         640×200 des SL/TL/RL. .tdy : par frame, lignes de haut en bas, pour chaque octet d'écran (2 pixels, pixel \
         de gauche dans le quartet haut) deux octets : masque (quartet Fh = transparent) puis donnée (valeur = \
         registre de palette 10h + valeur). Octet du pixel (x, y) : 160×200 en B800:2000h×(y mod 2)+80×(y div \
         2)+x/2 ; 320×200 en B800:2000h×(y mod 4)+160×(y div 4)+x/2 ; 640×200 en A000:320×y+x/2 (mémoire \
         linéaire, registre 5 du Video Array à 1). Affichage : écran = (écran AND masque) OR donnée. Fichier .pal : \
         seize codes RGBI (0 à 15) des registres de palette 10h à 1Fh (index en 3DAh, valeur en 3DEh). 160×200 et \
         320×200 vérifiés dans DOSBox (machine tandy) ; 640×200, mode non documenté par Tandy : disposition \
         relevée dans 86Box (SL/2), contrôlée dans DOSBox-X, pas sur matériel.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "tandy-1000" && tandy::layout(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = tandy::frame_len(sprite.size.width, sprite.size.height);
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(tandy::encode_frame(f.frame, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.tdy", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} octets d'écran par ligne, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                sprite.size.width.div_ceil(2)
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let pal = tandy::encode_palette(&cc.codes)?;
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: pal.to_vec(),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal = registres 10h à 1Fh : {}.",
                pal.iter()
                    .map(|v| format!("{v:X}h"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Tandy 1000 : routine x86 + programme `.COM` d'exemple (modes BIOS 08h et
/// 09h, ou Video II 640×200 mis en route sans pilote résident).
pub struct TandyAsm;

impl Exporter for TandyAsm {
    fn id(&self) -> &'static str {
        "tandy-asm"
    }
    fn name(&self) -> &'static str {
        t("Tandy 1000 : routine x86 d'affichage masqué en 16 couleurs (vasm, AT&T) + exemple .COM")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        tandy_status(mode)
    }
    fn description(&self) -> &'static str {
        t(
            "tandy_draw.s (8086 mode réel, vasm vasmx86_std, syntaxe AT&T) : tandy_draw_masked, DS:SI = données \
         tandy-linear d'une frame, ES:DI = octet d'écran (160×200 et 320×200 : B800h:2000h×(y mod 2 ou 4)+80 ou \
         160×(y div 2 ou 4)+x/2, la routine passant d'une banque à l'autre ; 640×200 : A000h:320×y+x/2), CX = \
         largeur en octets, DX = hauteur ; détruit AX, CX, DX, SI, DI, BP ; positionnement à l'octet (2 pixels). \
         exemple.s : vasmx86_std -Fbin -o exemple.com exemple.s (DOS) : contrôle la signature Tandy. 160×200 et \
         320×200 : mode BIOS 08h ou 09h (en 09h, contrôle que les 16 Ko sous le sommet annoncé par le BIOS \
         appartiennent au programme), palette 10h à 1Fh, fond, première frame, attente d'une touche et mode texte \
         ; vérifiés dans DOSBox (machine tandy). 640×200 (sans TANDY11) : contrôle le BIOS à 624 Ko et la place du \
         programme (la page Video II en 90000h recouvre 48 Ko de mémoire DOS), puis mode BIOS 0Ah, palette, \
         registre 3 = 14h, 6845 à une ligne par rangée (R4 = FFh, R5 = 6, R6 = C8h, R7 = E0h, R9 = 0), registre 5 \
         = 1, fond, première frame, touche, registre 5 = 0 et mode texte ; séquence relevée dans 86Box (SL/2), \
         contrôlée dans DOSBox-X, pas sur matériel. exemple.s est omis si la frame dépasse 60 000 octets.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        TandyLinear.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = tandy::encode_frame(f.frame, ctx.mode.transparency)?;
        let size = f.frame.size();
        let dn = format!("{}.tdy", ctx.base);
        let pn = format!("{}.pal", ctx.base);
        let layout = tandy::layout(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode Tandy inconnu : {}", ctx.mode.id)))?;
        // Exemple vers le tiers gauche de l'écran, x pair.
        let (x, y) = ((layout.width * 2 / 5) as u16, 80);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let palette = tandy::encode_palette(&cc.codes)?;
        let big = data.len() > TANDY_EXAMPLE_MAX;
        let program = (!big).then(|| {
            crate::asm::tandy_example_com(&crate::asm::TandyExample {
                layout,
                data: &dn,
                palette: &pn,
                width: size.width as u16,
                height: size.height as u16,
                fill: 0,
                positions: &[(x, y)],
                wait_key: true,
            })
        });
        let mut files = vec![
            OutputFile {
                name: "tandy_draw.s".into(),
                bytes: crate::asm::tandy_routine(layout).into_bytes(),
            },
            OutputFile {
                name: dn,
                bytes: data,
            },
            OutputFile {
                name: pn,
                bytes: palette.to_vec(),
            },
        ];
        let manifest = match program {
            Some(program) => {
                files.push(OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                });
                tr!(
                    "exemple.s : « {} », frame {}, en ({x}, {y}) sur fond de valeur 0 ; une touche rend la main.",
                    f.sprite.name,
                    f.frame_index
                )
            }
            None => tr!(
                "exemple.s omis : la frame « {} » ({}×{}) dépasse 60 000 octets et ne tient pas dans un programme .COM.",
                f.sprite.name,
                size.width,
                size.height
            ),
        };
        Ok(ExportOutput {
            files,
            manifest: vec![manifest],
            records: Vec::new(),
        })
    }
}

/// PC CGA et EGA : programme GW-BASIC 3.23 (`GET`/`PUT` ou `POKE`, sans
/// code machine).
pub struct GwBasic;

impl Exporter for GwBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "pc-gwbasic"
    }
    fn name(&self) -> &'static str {
        t("PC CGA et EGA : programme GW-BASIC 3.23 (PUT masqué ou POKE, sans code machine)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme GW-BASIC 3.23 en texte ASCII (.bas, CR LF, lignes de 255 caractères au plus) : chargeur des \
         DATA (somme de contrôle par ligne), écran, sous-programmes afficher (S, F, X, Y ; T = tampon de fond) \
         et restaurer (T). 320×200 (SCREEN 1,0 ou SCREEN 1,1 pour le mode 5, COLOR fond,palette, OUT &H3D9 pour \
         l'intensité), 0Dh (SCREEN 7) et 10h (SCREEN 9, PALETTE des 16 registres) : chaque frame est rangée en \
         deux tableaux au format de GET (masque, donnée), affichés par PUT (X,Y),M,AND puis PUT (X,Y),D,OR, au \
         pixel ; fond sauvé par GET, restauré par PUT …,PSET. 160×100 : 6845 reprogrammé par OUT (registres de \
         cga-asm), cellules DEh, attributs lus, masqués et réécrits par PEEK/POKE dans DEF SEG=&HB800, à la \
         cellule (2 pixels). Exemple : frames enchaînées, déplacement, une touche pour finir. Lancement : \
         GWBASIC fichier.bas. Vérifié dans DOSBox 0.74-3 (machine=cga et ega) avec GW-BASIC 3.23 (sprite-verify \
         gwbasic).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        CgaLinear.supports(machine, mode) || EgaPlanar.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        GW_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::gwbasic::{Example, Params, Screen, SpriteData, program};
        let first = ctx
            .sprites
            .first()
            .map(|r| ctx.project.sprite(*r))
            .transpose()?
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, first);
        let ega = ctx.machine.id == "pc-ega";
        let screen = match (ega, ctx.mode.id) {
            (false, "sw-160x100") => Screen::Text160,
            (false, _) => {
                let pal = cga::encode_mode4_palette(&cc.codes)?;
                Screen::Cga320 {
                    mode5: pal[0] == 5,
                    color_select: pal[1],
                }
            }
            (true, "sw-mode10h") => Screen::Ega10h {
                palette: ega::encode_palette(&cc.codes)?,
            },
            (true, _) => Screen::Ega0Dh,
        };
        let range = frame_range(ctx.options)?;
        let mut sprites = Vec::new();
        let mut manifest = Vec::new();
        // Le programme règle l'écran d'après le premier sprite : en 320×200
        // (fond et jeu) et en 10h (registres), un sprite d'une autre palette
        // serait affiché avec de fausses couleurs.
        let shared_palette = matches!(screen, Screen::Cga320 { .. } | Screen::Ega10h { .. });
        for (n, &sref) in ctx.sprites.iter().enumerate() {
            let sprite = ctx.project.sprite(sref)?;
            if shared_palette
                && ColorContext::for_sprite(ctx.mode, ctx.project, sprite)
                    .codes
                    .iter()
                    .ne(cc.codes.iter())
            {
                return Err(FormatError::Unsupported(tr!(
                    "sprites « {} » et « {} » : couleurs différentes ; le programme GW-BASIC règle une seule palette pour tous les sprites",
                    first.name,
                    sprite.name
                )));
            }
            let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
                .into_iter()
                .enumerate()
                .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
                .map(|(_, f)| f)
                .collect();
            if frames.is_empty() {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : aucune frame dans l'intervalle demandé",
                    sprite.name
                )));
            }
            let encoded = frames
                .iter()
                .map(|f| {
                    if ega {
                        ega::encode_frame(f.frame, ctx.mode.transparency)
                    } else {
                        cga_frame(ctx, f.frame, f.sprite)
                    }
                })
                .collect::<Result<Vec<_>, _>>()?;
            manifest.push(tr!(
                "sprite {n} : « {} », {}×{} pixels, {} frame(s)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                encoded.len()
            ));
            sprites.push(SpriteData {
                width: sprite.size.width,
                height: sprite.size.height,
                frames: encoded,
            });
        }
        let (start, step) = crate::basic::numbering(ctx.options, crate::basic::gwbasic::MAX_LINE)?;
        let slots = crate::basic::slots(ctx.options)?;
        let title = format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            crate::basic::basic_ascii(t(ctx.machine.name))
        );
        let g = program(&Params {
            screen,
            sprites: &sprites,
            slots,
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            example: ctx.options.flag("exemple", true)?.then(|| Example {
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            }),
            title: &title,
        })?;
        let bas = format!("{}.bas", ctx.base);
        manifest.insert(
            0,
            tr!(
                "{bas} : GW-BASIC 3.23, texte ASCII (CR LF) ; S=sprite:F=frame:X=..:Y=..:GOSUB {} ; {} octets de tableaux ; DATA en {} ({} caractères, {} en {}).",
                g.show_line,
                g.array_bytes,
                g.data.label(),
                g.text.len(),
                g.other_len,
                match g.data {
                    crate::basic::DataFormat::Hex => t("décimal"),
                    crate::basic::DataFormat::Decimal => t("hexadécimal"),
                }
            ),
        );
        manifest.insert(
            1,
            match screen {
                Screen::Text160 => tr!(
                    "écran : 160×100 (texte 80×25, 6845 reprogrammé par OUT &H3D4/&H3D5, cellules DEh, clignotement coupé) ; X à la cellule (2 pixels) ; PRINT, CLS, LOCATE, INPUT, KEY ON et l'invite Ok écrivent dans les 25 premières lignes ; WIDTH 40:WIDTH 80 rend le mode texte."
                ),
                Screen::Cga320 {
                    mode5,
                    color_select,
                } => tr!(
                    "écran : SCREEN 1,{} (mode BIOS {}), COLOR {},{}{} ; X au pixel.",
                    u8::from(mode5),
                    if mode5 { 5 } else { 4 },
                    color_select & 15,
                    (color_select >> 5) & 1,
                    if color_select & 0x10 != 0 {
                        tr!(", OUT &H3D9,{color_select} (intensité)")
                    } else {
                        String::new()
                    }
                ),
                Screen::Ega0Dh => tr!(
                    "écran : SCREEN 7 (mode 0Dh), palette du BIOS (PALETTE sans argument) ; X au pixel."
                ),
                Screen::Ega10h { palette } => tr!(
                    "écran : SCREEN 9 (mode 10h, 128 Ko de mémoire EGA), PALETTE des registres 0 à 15 : {} ; X au pixel.",
                    palette
                        .iter()
                        .map(u8::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            },
        );
        manifest.push(tr!(
            "lancement : GWBASIC {bas} (nom DOS de 8 caractères au plus), ou LOAD \"{bas}\" puis RUN."
        ));
        if let Some(line) = g.restore_line {
            manifest.push(tr!(
                "fonds : {slots} tampon(s) de {} octets ; T=tampon avant GOSUB {} sauve le fond puis affiche, T=tampon:GOSUB {line} le restaure ; T=255 affiche sans sauver.",
                g.slot_bytes,
                g.show_line
            ));
        }
        if let Some(line) = g.example_line {
            manifest.push(tr!(
                "exemple à partir de la ligne {line} : frames du premier sprite enchaînées, déplacement horizontal ; {} ; une touche rend le mode texte.",
                if g.restore_line.is_some() {
                    t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
                } else {
                    t("un rectangle de couleur 0 efface la frame précédente")
                }
            ));
        }
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: bas,
                bytes: g.text.into_bytes(),
            }],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export GW-BASIC.
const GW_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus compacte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// PC VGA mode 13h : sprite masqué et palette DAC.
pub struct VgaLinear;

impl Exporter for VgaLinear {
    fn id(&self) -> &'static str {
        "vga-linear"
    }
    fn name(&self) -> &'static str {
        t("PC VGA mode 13h : sprite masqué (masque + couleur par pixel), palette DAC")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, lignes de haut en bas : pour chaque pixel, masque ($FF transparent, $00 opaque) puis \
         couleur ; affichage : écran = (écran AND masque) OR couleur, écran linéaire en A000:0000 (320 octets \
         par ligne). Fichier .pal : 768 octets (R, V, B sur 6 bits) à envoyer sur le port 3C9h après 0 sur \
         3C8h. Vérifié dans DOSBox 0.74-3 (svga_s3).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "pc-vga" && mode == "sw-mode13h"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = (sprite.size.width * sprite.size.height * 2) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(vga::encode_frame(f.frame, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.vgs", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: vga::encode_palette(&cc.codes),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, 768 octets (DAC 6 bits)."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// PC VGA : routine x86 + programme `.COM` d'exemple.
pub struct VgaAsm;

impl Exporter for VgaAsm {
    fn id(&self) -> &'static str {
        "vga-asm"
    }
    fn name(&self) -> &'static str {
        t("PC VGA : routine x86 d'affichage masqué (vasm, AT&T) + exemple .COM")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "vga_draw.s : routine vga_draw_masked (8086 mode réel, vasm vasmx86_std, syntaxe AT&T) : DS:SI = \
         données vga-linear d'une frame, ES:DI = A000h:(320 × y + x), CX = largeur, DX = hauteur ; détruit \
         AX, CX, DX, SI, DI, BP. exemple.s : vasmx86_std -Fbin -o exemple.com exemple.s (DOS) : mode 13h, \
         palette, fond, première frame, attente d'une touche, retour au mode texte. Vérifié dans DOSBox 0.74-3.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        VgaLinear.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = vga::encode_frame(f.frame, ctx.mode.transparency)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let (dn, pn) = (format!("{}.vgs", ctx.base), format!("{}.pal", ctx.base));
        let size = f.frame.size();
        let program = crate::asm::vga_example_com(&crate::asm::VgaExample {
            data: &dn,
            palette: &pn,
            width: size.width as u16,
            height: size.height as u16,
            fill: 0,
            positions: &[(100, 60)],
            wait_key: true,
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "vga_draw.s".into(),
                    bytes: crate::asm::VGA_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: pn,
                    bytes: vga::encode_palette(&cc.codes),
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, en (100, 60) sur fond de couleur 0 ; une touche rend la main.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Format, cible et réglages TO8 d'un mode Thomson.
fn thomson_setup(
    machine: &str,
    mode: &str,
) -> Option<(thomson::Format, crate::asm::ThomsonTarget, Option<u8>)> {
    use crate::asm::ThomsonTarget::{Mo5, To};
    use thomson::{AttrLayout, Format};
    Some(match (machine, mode) {
        ("thomson-mo5", "sw-attr8x1") => (Format::Attr(AttrLayout::Mo5), Mo5, None),
        ("thomson-to7", "sw-attr8x1-to770") => (Format::Attr(AttrLayout::To770), To, None),
        ("thomson-to7", "sw-attr8x1-to7") => (Format::Attr(AttrLayout::To7), To, None),
        ("thomson-to8" | "thomson-to9", "sw-attr8x1") => {
            (Format::Attr(AttrLayout::To770), To, Some(0x00))
        }
        ("thomson-to8", "sw-bitmap4") => (Format::Bitmap4, To, Some(0x21)),
        ("thomson-to8", "sw-bitmap16") => (Format::Bitmap16, To, Some(0x7B)),
        _ => return None,
    })
}

/// Palette EF9369 (TO8) : deux octets par entrée.
fn ef9369_palette(codes: &[HwColor]) -> Vec<u8> {
    codes
        .iter()
        .flat_map(|c| sprite_hardware::profiles::thomson::ef9369_bytes(c.0))
        .collect()
}

/// Thomson : sprite masqué (banques forme et couleur) et palette TO8.
pub struct ThomsonLinear;

impl Exporter for ThomsonLinear {
    fn id(&self) -> &'static str {
        "thomson-linear"
    }
    fn name(&self) -> &'static str {
        t("Thomson MO5/TO7/TO8/TO9 : sprite masqué (forme + couleur), palette TO8")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        // TO7 d'origine (8 couleurs) non exécuté dans dcmoto : la cartouche
        // n'y démarre qu'après une touche du menu.
        if mode == "sw-attr8x1-to7" {
            ExportStatus::TestedByVectors
        } else {
            ExportStatus::EmulatorVerified
        }
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, ligne par ligne. Attributs 8×1 : par octet d'écran, masque (1 = transparent), forme, \
         couleur, conserver ; banque forme : écran = (écran AND masque) OR forme ; banque couleur, si \
         masque ≠ $FF : écran = (écran AND conserver) OR couleur (octet couleur MO5 : forme << 4 | fond ; \
         TO7/70 et TO8 : /P fond, /P forme, BVR forme, BVR fond). Bitmap 4 (TO8 $21) : masque, forme, \
         couleur. Bitmap 16 (TO8 $7B) : par groupe de 4 pixels, masque forme, forme, masque couleur, \
         couleur. Fichier .pal (TO8) : 2 octets par registre ((V << 4) | R, puis B) à écrire dans $E7DA \
         après $E7DB = 0. Bit 7 = pixel de gauche ; 40 octets par ligne. Vérifié dans dcmoto 2026.01.14 \
         (MO5, TO7/70, TO8 en attributs, bitmap 4 et bitmap 16) ; TO7 8 couleurs par vecteurs.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        thomson_setup(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (format, _, to8) = thomson_setup(ctx.machine.id, ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode Thomson inconnu")))?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let units = sprite.size.width / format.pixels_per_unit();
            let len = units as usize * sprite.size.height as usize * format.stride();
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(thomson::encode_frame(
                    f.frame,
                    format,
                    ctx.mode.transparency,
                )?);
            }
            let name = format!("{}_{}.thm", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {units} unité(s) de {} pixels par ligne, {} octets par unité, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                format.pixels_per_unit(),
                format.stride()
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let (Some(mode_reg), Some(sprite)) = (
            to8,
            ctx.sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok()),
        ) {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: ef9369_palette(&cc.codes),
            });
            manifest.push(tr!(
                "Palette TO8 (premier sprite) : .pal, {} registres ; mode vidéo $E7DC = ${mode_reg:02X}.",
                cc.codes.len()
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Thomson : routine 6809 + programme d'exemple en cartouche.
pub struct ThomsonAsm;

impl Exporter for ThomsonAsm {
    fn id(&self) -> &'static str {
        "thomson-asm"
    }
    fn name(&self) -> &'static str {
        t("Thomson MO5/TO7/TO8/TO9 : routine 6809 d'affichage masqué (vasm) + cartouche d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        // TO7 d'origine (8 couleurs) non exécuté dans dcmoto : la cartouche
        // n'y démarre qu'après une touche du menu.
        if mode == "sw-attr8x1-to7" {
            ExportStatus::TestedByVectors
        } else {
            ExportStatus::EmulatorVerified
        }
    }
    fn description(&self) -> &'static str {
        t(
            "th_draw.s : routine 6809 (vasm6809_oldstyle) en deux passes, banque forme puis banque couleur : \
         X = données thomson-linear d'une frame, Y = adresse écran (base + 40 × ligne + colonne ; base \
         $0000 sur MO5, $4000 sur TO), A = largeur en unités (octets, ou groupes de 4 pixels en bitmap \
         16), B = hauteur ; registres préservés. exemple.s (vasm6809_oldstyle -Fbin -o exemple.rom \
         exemple.s) : cartouche MEMO5 (MO5, $B000) ou MEMO7 (TO, $0000, démarrage automatique $A5A5, \
         octet de contrôle calculé), palette et mode TO8, fond, affichage de la première frame. Vérifié \
         dans dcmoto 2026.01.14 (sauf TO7 8 couleurs).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        thomson_setup(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (format, target, to8) = thomson_setup(ctx.machine.id, ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode Thomson inconnu")))?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = thomson::encode_frame(f.frame, format, ctx.mode.transparency)?;
        let (dn, pn) = (format!("{}.thm", ctx.base), format!("{}.pal", ctx.base));
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let palette = ef9369_palette(&cc.codes);
        let size = f.frame.size();
        let program = crate::asm::thomson_example_rom(&crate::asm::ThomsonExample {
            target,
            format,
            data: &dn,
            units: (size.width / format.pixels_per_unit()) as u8,
            height: size.height.min(255) as u8,
            to8: to8.map(|m| (m, pn.as_str(), palette.len())),
            fill: (0x00, 0x00),
            positions: &[(40, 4)],
            rom: "exemple.rom",
        });
        let mut files = vec![
            OutputFile {
                name: "th_draw.s".into(),
                bytes: crate::asm::thomson_draw_routine(target, format).into_bytes(),
            },
            OutputFile {
                name: dn,
                bytes: data,
            },
            OutputFile {
                name: "exemple.s".into(),
                bytes: program.into_bytes(),
            },
        ];
        if to8.is_some() {
            files.push(OutputFile {
                name: pn,
                bytes: palette,
            });
        }
        Ok(ExportOutput {
            files,
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, ligne 40, colonne 4 (unités), sur fond de couleur 0.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Mode RISC OS, profondeur et octets par ligne d'un mode Archimedes.
fn arc_mode(mode: &str) -> Option<(u8, bool, u32)> {
    match mode {
        "sw-mode9" => Some((9, false, 160)),
        "sw-mode12" => Some((12, false, 320)),
        "sw-mode13" => Some((13, true, 320)),
        _ => None,
    }
}

/// Archimedes : sprite masqué et palette VDU 19.
pub struct ArcSprites;

impl Exporter for ArcSprites {
    fn id(&self) -> &'static str {
        "archimedes-sprite"
    }
    fn name(&self) -> &'static str {
        t("Acorn Archimedes : sprite masqué (modes 9, 12, 13) et palette VDU 19")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, lignes de haut en bas : pour chaque octet d'écran, masque puis donnée ; modes 9 et 12 : \
         2 pixels par octet, quartet faible = pixel de gauche, quartet de masque F = transparent ; mode 13 : \
         un octet par pixel (masque $FF ou $00). Affichage : écran = (écran AND masque) OR donnée à \
         ScreenStart + y × LineLength + octet (OS_ReadVduVariables 148 et 6). Fichier .pal (modes 16 \
         couleurs) : 16 × R, V, B (8 bits) pour VDU 19,l,16,r,g,b. Vérifié dans MAME 0.264 (aa310, RISC OS 3.10).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "archimedes" && arc_mode(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (n, eight, _) =
            arc_mode(ctx.mode.id).ok_or_else(|| FormatError::Unsupported(tr!("mode inconnu")))?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = (sprite.size.width * sprite.size.height * if eight { 2 } else { 1 }) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(archimedes::encode_frame(
                    f.frame,
                    eight,
                    ctx.mode.transparency,
                )?);
            }
            let name = format!("{}_{}.arc", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, mode {n}, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if !eight
            && let Some(sprite) = ctx
                .sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: archimedes::encode_palette(&cc.codes),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, 16 × R, V, B pour VDU 19."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Archimedes : routine ARM2 + programme d'exemple.
pub struct ArcAsm;

impl Exporter for ArcAsm {
    fn id(&self) -> &'static str {
        "archimedes-asm"
    }
    fn name(&self) -> &'static str {
        t("Acorn Archimedes : routine ARM2 d'affichage masqué (vasm) + programme d'exemple")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "arc_draw.s : routine arc_draw_masked (ARM2, vasm vasmarm_std -m2) : r0 = données, r1 = adresse \
         écran, r2 = largeur en octets, r3 = hauteur, r4 = LineLength ; registres préservés. exemple.s : \
         vasmarm_std -m2 -Fbin -o exemple exemple.s ; binaire pour &8000 (type Absolute &FF8, ou *Load \
         exemple 8000 puis *Go 8000) : VDU 22, palette VDU 19, OS_ReadVduVariables, fond, première frame. \
         Vérifié dans MAME 0.264 (aa310, RISC OS 3.10).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        ArcSprites.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (n, eight, line) =
            arc_mode(ctx.mode.id).ok_or_else(|| FormatError::Unsupported(tr!("mode inconnu")))?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = archimedes::encode_frame(f.frame, eight, ctx.mode.transparency)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let pal = archimedes::encode_palette(&cc.codes);
        let dn = format!("{}.arc", ctx.base);
        let size = f.frame.size();
        let program = crate::asm::arc_example(&crate::asm::ArcExample {
            mode: n,
            data: &dn,
            palette: (!eight).then_some(pal.as_slice()),
            width_bytes: if eight {
                size.width as u16
            } else {
                (size.width / 2) as u16
            },
            height: size.height as u16,
            line_length: line,
            fill: 0,
            positions: &[(40, 16)],
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "arc_draw.s".into(),
                    bytes: crate::asm::ARC_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.s : mode {n}, « {} », frame {}, ligne 40, octet 16.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Identifiant du MSX turbo R, qui partage les formats du MSX2+ (V9958).
const TURBO_R: &str = "msx-turbo-r";

/// Machines dont le VDP (V9938 ou V9958) a les sprites matériels en mode 2
/// du MSX2 : MSX2, MSX2+ et MSX turbo R.
fn is_msx2_family(machine: &str) -> bool {
    matches!(machine, "msx2" | "msx2plus" | TURBO_R)
}

/// MSX2+ et MSX turbo R SCREEN 12 : sprite YJK masqué par groupes.
pub struct Msx2PlusYjk;

impl Exporter for Msx2PlusYjk {
    fn id(&self) -> &'static str {
        "msx2plus-yjk"
    }
    fn name(&self) -> &'static str {
        t("MSX2+ / turbo R SCREEN 12 : sprite YJK (groupes de 4 pixels) masqué")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame, ligne par ligne, groupe de 4 pixels par groupe : pour chaque pixel, masque ($FF pour un \
         groupe transparent, $00 sinon) puis octet VRAM (Y en bits 7–3 ; bits 2–0 : K bas, K haut, J bas, \
         J haut). VRAM SCREEN 12 : 256 octets par ligne, adresse 256 × ligne + x ; R#25 = $08 (YJK).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        (machine == "msx2plus" || machine == TURBO_R) && mode == "sw-yjk"
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = (sprite.size.width * sprite.size.height * 2) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(msx2plus::encode_frame(f.frame, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.yjk", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} groupe(s) par ligne, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                sprite.size.width / 4
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// MSX2+ et MSX turbo R : routine Z80 + cartouche d'exemple.
pub struct Msx2PlusRom;

impl Exporter for Msx2PlusRom {
    fn id(&self) -> &'static str {
        "msx2plus-rom"
    }
    fn name(&self) -> &'static str {
        t("MSX2+ / turbo R : routine Z80 YJK (sjasmplus) + cartouche d'exemple SCREEN 12")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "yjk_draw.asm : routine yjk_draw (IX = données msx2plus-yjk d'une frame, B = hauteur, C = largeur en \
         groupes, D = ligne, E = colonne de groupe ; détruit AF, BC, DE, IX ; interruptions masquées). \
         exemple.asm : sjasmplus exemple.asm → exemple.rom (16 Ko en &4000) : SCREEN 12 par les registres \
         du VDP, fond, première frame.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        Msx2PlusYjk.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let data = msx2plus::encode_frame(f.frame, ctx.mode.transparency)?;
        let dn = format!("{}.yjk", ctx.base);
        let size = f.frame.size();
        let program = crate::asm::yjk_example_rom(&crate::asm::YjkExample {
            data: &dn,
            rom: "exemple.rom",
            groups: (size.width / 4) as u8,
            height: size.height.min(212) as u8,
            fill: [0, 0, 0, 0],
            calibration: false,
            r800: true,
            positions: &[(60, 16)],
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "yjk_draw.asm".into(),
                    bytes: crate::asm::YJK_DRAW.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: "exemple.asm".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.asm : « {} », frame {}, ligne 60, groupe 16.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Atari Falcon : 256 couleurs (8 bitplans) ou couleur vraie.
pub struct FalconSprites;

impl Exporter for FalconSprites {
    fn id(&self) -> &'static str {
        "falcon-sprite"
    }
    fn name(&self) -> &'static str {
        t("Atari Falcon : sprite masqué 256 couleurs (8 bitplans) ou couleur vraie (RGB 565)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "256 couleurs (sw-256) : comme atari-planar avec 8 bitplans (par groupe de 16 pixels : masque puis 8 \
         mots de plans), 320 octets par ligne ; fichier .pal : 256 longs $00RRGGBB pour XBIOS VsetRGB \
         (composantes 6 bits dans les bits 7–2). Couleur vraie (sw-tc) : par pixel, mot de masque ($FFFF \
         transparent) puis mot RGB 565 gros-boutiste ; 640 octets par ligne. Mode VsetScreen : $113 (256 \
         couleurs) ou $114 (couleur vraie), 320×240 VGA. Vérifié dans Hatari 2.4.1 (Falcon, TOS 4.04).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "atari-falcon" && matches!(mode, "sw-256" | "sw-tc")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let tc = ctx.mode.id == "sw-tc";
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = if tc {
                (sprite.size.width * sprite.size.height * 4) as usize
            } else {
                (sprite.size.width / 16 * sprite.size.height * 9 * 2) as usize
            };
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(if tc {
                    atari::encode_frame_tc(f.frame, ctx.mode.transparency)?
                } else {
                    atari::encode_frame(f.frame, 8, ctx.mode.transparency)?
                });
            }
            let name = format!(
                "{}_{}.{}",
                ctx.base,
                sanitize(&sprite.name),
                if tc { "ftc" } else { "fp8" }
            );
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if !tc
            && let Some(sprite) = ctx
                .sprites
                .first()
                .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: atari::encode_palette_falcon(&cc.codes),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, 256 longs pour VsetRGB."
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Atari Falcon : routine 68000 + programme d'exemple.
pub struct FalconAsm;

impl Exporter for FalconAsm {
    fn id(&self) -> &'static str {
        "falcon-asm"
    }
    fn name(&self) -> &'static str {
        t("Atari Falcon : routine 68000 d'affichage masqué (vasm) + exemple .prg")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "falcon_draw.s : falcon_draw_masked (256 couleurs : a0 = données, a1 = écran, d0 = x au pixel près, d1 = y, \
         d2 = largeur en groupes de 16, d3 = hauteur, d4 = 8) ou falcon_tc_draw (couleur vraie : d2 = largeur en \
         pixels) ; registres préservés. exemple.s : vasmm68k_mot -Ftos -o exemple.prg exemple.s : VsetMode, \
         VsetScreen 320×240, VsetRGB, fond, première frame, touche, restauration du mode. Vérifié dans \
         Hatari 2.4.1 (Falcon, TOS 4.04).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        FalconSprites.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let tc = ctx.mode.id == "sw-tc";
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let size = f.frame.size();
        let data = if tc {
            atari::encode_frame_tc(f.frame, ctx.mode.transparency)?
        } else {
            atari::encode_frame(f.frame, 8, ctx.mode.transparency)?
        };
        let dn = format!("{}.{}", ctx.base, if tc { "ftc" } else { "fp8" });
        let pn = format!("{}.pal", ctx.base);
        let program = crate::asm::falcon_example_prg(&crate::asm::FalconExample {
            data: &dn,
            palette: (!tc).then_some(pn.as_str()),
            true_colour: tc,
            width: if tc {
                size.width as u16
            } else {
                (size.width / 16) as u16
            },
            height: size.height as u16,
            fill: 0,
            positions: &[(37, 20)],
            wait_key: true,
        });
        let routine = if tc {
            crate::asm::FALCON_TC_DRAW.to_owned()
        } else {
            crate::asm::falcon_planar_routine()
        };
        let mut files = vec![
            OutputFile {
                name: "falcon_draw.s".into(),
                bytes: routine.into_bytes(),
            },
            OutputFile {
                name: dn,
                bytes: data,
            },
            OutputFile {
                name: "exemple.s".into(),
                bytes: program.into_bytes(),
            },
        ];
        if !tc {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            files.push(OutputFile {
                name: pn,
                bytes: atari::encode_palette_falcon(&cc.codes),
            });
        }
        Ok(ExportOutput {
            files,
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, en (37, 20).",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Spectrum Next : motifs de sprites et palette.
pub struct NextSprites;

impl Exporter for NextSprites {
    fn id(&self) -> &'static str {
        "next-sprites"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum Next : motifs de sprites (8 ou 4 bits) et palette 9 bits")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Fichier .spr : motifs concaténés, une frame par motif ; 8 bits : 256 octets (un index par pixel, \
         $E3 transparent) ; 4 bits : 128 octets (quartet fort = pixel de gauche, 3 transparent). À envoyer \
         sur le port $5B après avoir écrit le numéro du premier motif sur le port $303B. Fichier .nxp : deux \
         octets par entrée (RRRGGGBB puis 0000000B) à écrire dans NextReg $44 après $43 = %00100000 et \
         $40 = première entrée (offset × 16 pour un sprite 4 bits). Vérifié dans CSpect 4.5.1 (8 et 4 bits, \
         offset de palette, X8, priorité). Sprites relatifs (hw-composite-8bit, hw-composite-4bit) : un \
         motif par tuile (ancre d'abord), et un fichier .att de 5 octets par tuile : ancre (X, Y de sa tuile, \
         offset de palette, bit T du groupe) puis relatifs (décalages signés, attr3 bit 6 = 1, attr4 = 01 N6 \
         …, PR = PO = 0). Vérifié dans CSpect 4.5.1 (offsets par tuile, groupe unifié avec miroir et \
         agrandissement de l'ancre, tuile omise).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "spectrum-next"
            && matches!(
                mode,
                "hw-sprite-8bit" | "hw-sprite-4bit" | "hw-composite-8bit" | "hw-composite-4bit"
            )
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if ctx.mode.composition.is_some() {
            return next_composite_sprites(ctx).map(|c| c.output);
        }
        let four = ctx.mode.id == "hw-sprite-4bit";
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let (len, capacity) = if four { (128, 128) } else { (256, 64) };
        if frames.len() > capacity {
            return Err(FormatError::Unsupported(tr!(
                "{} frames : la mémoire de motifs contient {capacity} motifs {} bits",
                frames.len(),
                if four { 4 } else { 8 }
            )));
        }
        let mut bytes = Vec::new();
        for f in &frames {
            bytes.extend(next::encode_pattern(f.frame, four)?);
        }
        let mut manifest = frame_index_lines(&frames, |_| len);
        for (i, f) in frames.iter().enumerate() {
            manifest.push(tr!("  motif {i:>3} ← {}", f.label()));
        }
        let name = format!("{}.spr", ctx.base);
        let mut files = vec![OutputFile {
            name: name.clone(),
            bytes,
        }];
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.nxp", ctx.base),
                bytes: next::encode_palette(&cc.codes),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .nxp, {} entrées × 2 octets{}.",
                cc.codes.len(),
                if four {
                    t(", à placer à l'entrée offset × 16")
                } else {
                    ""
                }
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records: vec![(name, offsets(frames.iter().map(|_| len)))],
        })
    }
}

/// Spectrum Next : programme d'exemple `.nex`.
pub struct NextNex;

impl Exporter for NextNex {
    fn id(&self) -> &'static str {
        "next-nex"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum Next : programme d'exemple .nex (sjasmplus) affichant les sprites")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "exemple.asm (sjasmplus --zxnext exemple.asm → exemple.nex, programme en $8000) : bordure et écran \
         ULA noirs, palette des sprites (NextReg $43/$40/$44), transparence $4B = $E3, motifs (ports $303B, \
         $5B), attributs à 5 octets (port $57 : X, Y, offset de palette + X8, visible + motif, 4 bits/N6/Y8), \
         NextReg $15 = 1 ; affiche jusqu'à 12 frames côte à côte (le sprite de numéro le plus élevé est devant). \
         Sprites relatifs : chaque frame est un groupe ancre + relatifs, placé de gauche à droite (51 sprites \
         au plus). Données de l'export next-sprites. Vérifié dans CSpect 4.5.1.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        NextSprites.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if ctx.mode.composition.is_some() {
            return next_composite_nex(ctx);
        }
        let four = ctx.mode.id == "hw-sprite-4bit";
        let base = NextSprites.export(ctx)?;
        let mut files = base.files;
        let (pn, pal_entries) = files
            .iter()
            .find(|f| f.name.ends_with(".nxp"))
            .map(|f| (f.name.clone(), f.bytes.len() / 2))
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let (sn, sbytes) = files
            .iter()
            .find(|f| f.name.ends_with(".spr"))
            .map(|f| (f.name.clone(), f.bytes.len()))
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun motif")))?;
        let count = sbytes / if four { 128 } else { 256 };
        let sprites: Vec<crate::asm::NextSprite> = (0..count.min(12))
            .map(|i| crate::asm::NextSprite {
                x: 40 + (i as u16 % 6) * 40,
                y: 48 + (i as u16 / 6) * 40,
                pattern: i as u8,
            })
            .collect();
        let program = crate::asm::next_example_nex(&crate::asm::NextExample {
            patterns: &sn,
            pattern_bytes: sbytes,
            palette: &pn,
            palette_entries: pal_entries,
            four_bit: four,
            palette_offset: 0,
            nex: "exemple.nex",
            sprites: &sprites,
            border: 0,
        });
        files.push(OutputFile {
            name: "exemple.asm".into(),
            bytes: program.into_bytes(),
        });
        let mut manifest = base.manifest;
        manifest.push(tr!(
            "exemple.asm : {} sprite(s) affiché(s), palette à l'entrée 0.",
            sprites.len()
        ));
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Tuile d'une frame exportée d'un sprite relatif du Spectrum Next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NextTileExport {
    /// Numéro de motif (0–63 en 8 bits, 0–127 en 4 bits).
    pub pattern: u8,
    /// Position de la tuile dans l'image composée (16·col, 16·ligne).
    pub at: sprite_core::Point,
    /// Offset de palette (0 en 8 bits).
    pub palette_offset: u8,
}

/// Frame exportée d'un sprite relatif du Spectrum Next : ses tuiles (ancre
/// d'abord) et ses attributs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextGroupExport {
    /// Libellé de la frame (planche, sprite, animation, frame).
    pub label: String,
    /// Taille de l'image composée.
    pub size: sprite_core::Size,
    /// Type du groupe (bit T de l'ancre).
    pub unified: bool,
    /// Tuiles, ancre d'abord.
    pub tiles: Vec<NextTileExport>,
}

impl NextGroupExport {
    /// Attributs à 5 octets du groupe pour un coin supérieur gauche de
    /// l'image en `(x, y)` (surface 320×256) : ancre en `(x, y) + position de
    /// sa tuile`, relatifs décalés de la différence des positions (décalages
    /// signés de 8 bits, vérifiés par la validation : −112 à 112).
    pub fn attributes(&self, x: u16, y: u16, four_bit: bool) -> Vec<[u8; 5]> {
        let Some(anchor) = self.tiles.first() else {
            return Vec::new();
        };
        let mut out = vec![next::anchor_attributes(
            x.wrapping_add(anchor.at.x as u16),
            y.wrapping_add(anchor.at.y as u16),
            anchor.pattern,
            four_bit,
            anchor.palette_offset,
            self.unified,
        )];
        for t in &self.tiles[1..] {
            out.push(next::relative_attributes(
                (t.at.x - anchor.at.x) as i8,
                (t.at.y - anchor.at.y) as i8,
                t.pattern,
                four_bit,
                t.palette_offset,
            ));
        }
        out
    }
}

/// Résultat de `next-sprites` en mode composé, avec les groupes (repris par
/// `next-nex` et par `sprite-verify`).
pub struct NextCompositeExport {
    /// Fichiers et manifeste.
    pub output: ExportOutput,
    /// Un groupe par frame exportée, dans l'ordre des frames.
    pub groups: Vec<NextGroupExport>,
    /// Motifs 4 bits.
    pub four_bit: bool,
}

/// `next-sprites` en mode composé (sprites relatifs, ADR-058) : chaque frame
/// est décomposée par `sprite_hardware::compose::decompose`, chaque tuile
/// encodée par [`next::encode_pattern`] (motif 8 ou 4 bits) dans l'ordre de
/// la pile (ancre d'abord). Fichiers : `.spr` (motifs consécutifs à partir
/// du motif 0), `.att` (pour chaque frame, 5 octets par tuile : ancre en
/// (0, 0) + position de sa tuile, relatifs décalés, voir
/// [`NextGroupExport::attributes`]) et `.nxp` (palette entière : 256 entrées,
/// les 16 tranches en 4 bits).
///
/// # Erreurs
/// Frame non représentable, mémoire de motifs dépassée (64 motifs 8 bits,
/// 128 motifs 4 bits), groupe de plus de 128 tuiles.
pub fn next_composite_sprites(ctx: &ExportContext<'_>) -> Result<NextCompositeExport, FormatError> {
    use sprite_hardware::compose::{effective_stack, layer_label, next_unified};
    let Some(rule) = ctx.mode.composition else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de sprites composés",
            ctx.mode.id
        )));
    };
    let four = matches!(
        rule,
        sprite_hardware::model::CompositionRule::NextRelative { four_bit: true, .. }
    );
    let (len, capacity) = if four { (128, 128) } else { (256, 64) };
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut patterns = Vec::new();
    let mut attrs = Vec::new();
    let mut groups = Vec::with_capacity(frames.len());
    let mut sizes = Vec::with_capacity(frames.len());
    for f in &frames {
        let layers = decompose_scoped(ctx, f)?;
        let stack = effective_stack(rule, f.sprite);
        let mut tiles = Vec::with_capacity(layers.len());
        for l in &layers {
            let number = patterns.len() / len;
            if number >= capacity {
                return Err(FormatError::Unsupported(tr!(
                    "plus de {capacity} motifs {} bits : la mémoire de motifs (16 Ko) est pleine ({})",
                    if four { 4 } else { 8 },
                    f.label()
                )));
            }
            patterns.extend(next::encode_pattern(&l.frame, four)?);
            tiles.push(NextTileExport {
                pattern: number as u8,
                at: l.offset,
                palette_offset: l.kind.next_tile().map_or(0, |(_, _, o)| o),
            });
        }
        let group = NextGroupExport {
            label: f.label(),
            size: f.sprite.size,
            unified: next_unified(&stack),
            tiles,
        };
        let bytes: Vec<u8> = group.attributes(0, 0, four).concat();
        sizes.push(bytes.len());
        attrs.extend(bytes);
        groups.push(group);
    }
    let mut manifest = vec![tr!(
        "Sprites relatifs ({} bits) : chaque frame est découpée en tuiles 16×16 ; une tuile = un motif de {len} octets et un sprite matériel. Fichier .att : pour chaque frame, 5 octets par tuile, l'ancre d'abord (X, Y = position de sa tuile dans l'image : ajouter la position du coin supérieur gauche, bits X8/Y8 compris), puis les relatifs (X, Y = décalages signés par rapport à l'ancre). À écrire sur le port $57 à partir du numéro de sprite choisi (port $303B) : les relatifs doivent suivre leur ancre.",
        if four { 4 } else { 8 }
    )];
    let mut offset = 0;
    for (i, (g, n)) in groups.iter().zip(&sizes).enumerate() {
        let first = g.tiles.first().map_or(0, |t| t.pattern);
        manifest.push(tr!(
            "  frame #{i:<3} {:<32} motifs {first} à {}, attributs : décalage {offset:>5} (0x{offset:04X}) dans .att, {n} octets ({} tuile(s))",
            g.label,
            usize::from(first) + g.tiles.len().saturating_sub(1),
            g.tiles.len()
        ));
        offset += n;
    }
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = effective_stack(rule, sprite);
        manifest.push(tr!(
            "sprite « {} » ({}×{}) : {} tuile(s) = {} sprite(s) matériel(s) consécutifs ; groupe {} (bit T = {}).",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            stack.len(),
            stack.len(),
            if next_unified(&stack) {
                t("unifié : rotation, miroirs et agrandissement de l'ancre appliqués à tout le groupe")
            } else {
                t("composite : chaque tuile garde ses propres rotation, miroirs et agrandissement")
            },
            u8::from(next_unified(&stack))
        ));
        let tiles = sprite_hardware::compose::next_tiles(&stack);
        let anchor = tiles.first().copied().unwrap_or((0, 0, 0));
        for (r, (layer, &(c, row, o))) in stack.layers.iter().zip(&tiles).enumerate() {
            let dx = (i32::from(c) - i32::from(anchor.0)) * 16;
            let dy = (i32::from(row) - i32::from(anchor.1)) * 16;
            manifest.push(if four {
                tr!(
                    "  tuile {r} → sprite n+{r} : {} ; pixels ({}, {}) ; décalage ({dx}, {dy}) ; offset de palette {o} (entrées {} à {})",
                    layer_label(layer.kind, &layer.name),
                    u32::from(c) * 16,
                    u32::from(row) * 16,
                    u32::from(o) * 16,
                    u32::from(o) * 16 + 15
                )
            } else {
                tr!(
                    "  tuile {r} → sprite n+{r} : {} ; pixels ({}, {}) ; décalage ({dx}, {dy})",
                    layer_label(layer.kind, &layer.name),
                    u32::from(c) * 16,
                    u32::from(row) * 16
                )
            });
        }
    }
    let spr = format!("{}.spr", ctx.base);
    let att = format!("{}.att", ctx.base);
    let mut files = vec![
        OutputFile {
            name: spr.clone(),
            bytes: patterns,
        },
        OutputFile {
            name: att.clone(),
            bytes: attrs,
        },
    ];
    if let Some(sprite) = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        files.push(OutputFile {
            name: format!("{}.nxp", ctx.base),
            bytes: next::encode_palette(&cc.codes),
        });
        manifest.push(tr!(
            "Palette (premier sprite) : .nxp, {} entrées × 2 octets, à écrire à partir de l'entrée 0{}.",
            cc.codes.len(),
            if four {
                t(" (16 tranches de 16 : la tuile d'offset k emploie les entrées 16·k à 16·k + 15)")
            } else {
                ""
            }
        ));
    }
    let pattern_sizes: Vec<usize> = groups.iter().map(|g| g.tiles.len() * len).collect();
    Ok(NextCompositeExport {
        output: ExportOutput {
            files,
            manifest,
            records: vec![(spr, offsets(pattern_sizes)), (att, offsets(sizes))],
        },
        groups,
        four_bit: four,
    })
}

/// Coins supérieurs gauches (surface 320×256) des groupes affichés par
/// l'exemple `next-nex` : de gauche à droite à partir de (40, 40), 8 pixels
/// entre deux images, retour à la ligne au bord droit de l'écran ULA ; au
/// plus 51 sprites (255 octets d'attributs) et dans l'écran ULA (y + h ≤
/// 224). Retourne le nombre de groupes placés et leurs positions.
pub fn next_example_layout(groups: &[NextGroupExport]) -> Vec<(u16, u16)> {
    let (mut x, mut y, mut row_h, mut sprites) = (40u32, 40u32, 0u32, 0usize);
    let mut out = Vec::new();
    for g in groups {
        let (w, h) = (g.size.width, g.size.height);
        if x + w > 288 && x > 40 {
            x = 40;
            y += row_h + 8;
            row_h = 0;
        }
        if y + h > 224 || x + w > 288 || sprites + g.tiles.len() > 51 {
            break;
        }
        out.push((x as u16, y as u16));
        sprites += g.tiles.len();
        row_h = row_h.max(h);
        x += w + 8;
    }
    out
}

/// `next-nex` en mode composé : le programme d'exemple affiche les frames
/// (groupes ancre + relatifs) côte à côte ([`next_example_layout`]).
fn next_composite_nex(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    let c = next_composite_sprites(ctx)?;
    let mut files = c.output.files;
    let file = |ext: &str| {
        files
            .iter()
            .find(|f| f.name.ends_with(ext))
            .map(|f| (f.name.clone(), f.bytes.len()))
    };
    let (pn, pal_bytes) =
        file(".nxp").ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (sn, sbytes) = file(".spr").ok_or_else(|| FormatError::Unsupported(tr!("aucun motif")))?;
    let layout = next_example_layout(&c.groups);
    let mut attributes = Vec::new();
    for (g, &(x, y)) in c.groups.iter().zip(&layout) {
        for (i, a) in g.attributes(x, y, c.four_bit).into_iter().enumerate() {
            let what = if i == 0 {
                tr!("ancre de {} en ({x}, {y})", g.label)
            } else {
                tr!("relatif {i}")
            };
            attributes.push((a, what));
        }
    }
    if attributes.is_empty() {
        return Err(FormatError::Unsupported(tr!(
            "aucune frame ne tient dans l'écran de l'exemple (51 sprites au plus)"
        )));
    }
    let program = crate::asm::next_example_nex_attrs(
        &crate::asm::NextExample {
            patterns: &sn,
            pattern_bytes: sbytes,
            palette: &pn,
            palette_entries: pal_bytes / 2,
            four_bit: c.four_bit,
            palette_offset: 0,
            nex: "exemple.nex",
            sprites: &[],
            border: 0,
        },
        &attributes,
    );
    files.push(OutputFile {
        name: "exemple.asm".into(),
        bytes: program.into_bytes(),
    });
    let mut manifest = c.output.manifest;
    manifest.push(tr!(
        "exemple.asm : {} frame(s) affichée(s) ({} sprite(s) : ancres et relatifs), palette à l'entrée 0.",
        layout.len(),
        attributes.len()
    ));
    Ok(ExportOutput {
        files,
        manifest,
        records: Vec::new(),
    })
}

/// Nombre de bitplans d'un mode Atari ST/STE.
fn atari_planes(mode: &sprite_hardware::model::ModeProfile) -> u32 {
    if mode.id == "sw-med" { 2 } else { 4 }
}

/// Atari ST/STE : bitplans entrelacés + masque, palette.
pub struct AtariPlanar;

impl Exporter for AtariPlanar {
    fn id(&self) -> &'static str {
        "atari-planar"
    }
    fn name(&self) -> &'static str {
        t("Atari ST/STE : bitplans entrelacés + masque, palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Par frame : lignes de haut en bas ; pour chaque groupe de 16 pixels, un mot de masque (bit à 1 = \
         opaque) puis un mot par bitplan (4 en basse résolution, 2 en moyenne ; plan 0 = bit de poids \
         faible), mots de 16 bits gros-boutistes, bit 15 = pixel de gauche (disposition de l'écran du \
         ST). Fichier .pal : 16 mots à écrire en $FF8240 (ou à passer à XBIOS Setpalette) ; ST : \
         0000 0RRR 0GGG 0BBB ; STE : quartets avec le bit de poids faible en tête. Vérifié dans Hatari 2.4.1 \
         (ST avec TOS 1.02, basse et moyenne résolution ; STE avec TOS 2.06, palette 4096 couleurs).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        matches!(machine, "atari-st" | "atari-ste") && matches!(mode, "sw-low" | "sw-med")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let planes = atari_planes(ctx.mode);
        let ste = ctx.machine.id == "atari-ste";
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = (sprite.size.width / 16 * sprite.size.height * (1 + planes) * 2) as usize;
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(atari::encode_frame(f.frame, planes, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.stp", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {planes} plans + masque, {len} octets par frame ({} groupe(s) de 16 pixels par ligne)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                sprite.size.width / 16
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: atari::encode_palette(&cc.codes, 16, ste),
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, 16 mots au format {}.",
                if ste {
                    t("STE (4096 couleurs)")
                } else {
                    t("ST (512 couleurs)")
                }
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Bitplans et palette d'un mode logiciel Amiga.
struct AmigaSw {
    planes: u32,
    hires: bool,
    aga: bool,
    /// Bits `CAMG` et taille de `CMAP` (EHB, HAM6, HAM8…).
    view: amiga_planar::ViewMode,
    /// Registres `COLORxx` chargés sur OCS/ECS (32 en EHB, 16 en HAM6) ;
    /// en AGA, le fichier `.pal` contient toujours les 256 registres.
    registers: usize,
}

fn amiga_sw(machine: &str, mode: &str) -> Option<AmigaSw> {
    use amiga_planar::ViewMode;
    use sprite_hardware::ham::HamMode;
    use sprite_hardware::profiles::amiga::{is_hires, palette_registers, planes};
    let aga = machine == "amiga-aga";
    if !(aga || machine == "amiga-ocs") {
        return None;
    }
    let planes = planes(mode)?;
    let hires = is_hires(mode);
    let view = match mode {
        "sw-ehb" => ViewMode::ExtraHalfBrite,
        "sw-ham6" => ViewMode::Ham(HamMode::Ham6),
        "sw-ham8" => ViewMode::Ham(HamMode::Ham8),
        _ if hires => ViewMode::Hires,
        _ => ViewMode::Lores,
    };
    (aga == (planes == 8)).then_some(AmigaSw {
        planes,
        hires,
        aga,
        view,
        registers: palette_registers(mode)?,
    })
}

/// Codes des registres d'un sprite : palette logique (modes indexés) ou
/// registres de base (HAM, couleur directe).
fn amiga_codes(ctx: &ExportContext<'_>, cc: &ColorContext) -> Vec<HwColor> {
    if ctx.mode.ham().is_some() {
        cc.base.clone()
    } else {
        cc.codes.clone()
    }
}

/// Palette d'un mode logiciel Amiga : fichier `.pal` et couleurs `$RRGGBB`.
fn amiga_palette(ctx: &ExportContext<'_>, sw: &AmigaSw, codes: &[HwColor]) -> (Vec<u8>, Vec<u32>) {
    let raw: Vec<u32> = codes.iter().map(|c| c.0).collect();
    let physical = ctx.mode.color.physical();
    let rgb = codes
        .iter()
        .map(|c| {
            physical.to_rgba(*c).map_or(0, |v| {
                u32::from(v.r) << 16 | u32::from(v.g) << 8 | u32::from(v.b)
            })
        })
        .collect();
    let pal = if sw.aga {
        amiga_planar::encode_palette_aga_split(&raw)
    } else {
        amiga_planar::encode_palette_ocs(&raw, sw.registers)
    };
    (pal, rgb)
}

/// Données `amiga-planar` d'une frame (index, ou opérations HAM6/HAM8).
fn amiga_frame_bytes(
    ctx: &ExportContext<'_>,
    sw: &AmigaSw,
    cc: &ColorContext,
    frame: &sprite_core::Frame,
) -> Result<Vec<u8>, FormatError> {
    if let amiga_planar::ViewMode::Ham(ham) = sw.view {
        let base = sprite_hardware::ham::base_codes(ham, &cc.base);
        amiga_planar::encode_frame_ham(ham, frame, &base, ctx.mode.transparency)
    } else {
        amiga_planar::encode_frame(frame, sw.planes, ctx.mode.transparency)
    }
}

/// Amiga, modes logiciels : bitplans + masque (ordre ILBM), IFF, palette.
pub struct AmigaPlanar;

impl Exporter for AmigaPlanar {
    fn id(&self) -> &'static str {
        "amiga-planar"
    }
    fn name(&self) -> &'static str {
        t("Amiga : bitplans + masque (ordre ILBM), images IFF ILBM, palette")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Fichier .bob : par frame, ligne par ligne, une rangée par bitplan (plan 0 = bit de poids faible) \
         puis une rangée de masque (bit à 1 = opaque) ; mots de 16 bits gros-boutistes, bit 15 = pixel de \
         gauche (ordre du BODY ILBM avec masque) ; en HAM, la valeur d'un pixel est son opération \
         Hold-And-Modify : HAM6 cc nnnn, HAM8 nnnnnn cc (cc : 00 registre, 01 bleu, 10 rouge, 11 vert ; \
         en HAM8, nnnnnn remplace les 6 bits forts de la composante). Fichiers .iff : une image IFF ILBM \
         par frame (BMHD mskHasMask, sans compression, CMAP, CAMG ; EHB : CAMG $0080, CMAP de 64 entrées \
         demi-teintes comprises ; HAM6/HAM8 : CAMG $0800, CMAP des 16/64 registres de base). Fichier \
         .pal : OCS/ECS, mots COLORxx ($0RGB), 2^plans registres, 32 en EHB (les demi-teintes n'ont pas \
         de registre), 16 en HAM6 ; AGA, 256 mots des quartets forts (BPLCON3.LOCT = 0) puis 256 des \
         quartets faibles (LOCT = 1), registres 0–63 = registres de base en HAM8. Vérifié dans FS-UAE \
         3.0.3 (OCS 320×256 en 32/16 couleurs, EHB et HAM6, 640×256 en 16 couleurs, AGA 256 couleurs et \
         HAM8) ; .iff relu par ilbmtoppm (Netpbm), sauf en HAM8 : ilbmtoppm y lit le contrôle dans les \
         bits forts, contrairement au matériel.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        amiga_sw(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let sw = amiga_sw(ctx.machine.id, ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode logiciel Amiga attendu")))?;
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let (_, rgb) = amiga_palette(ctx, &sw, &amiga_codes(ctx, &cc));
            let frames = scoped_frames(ctx.project, &[sref]);
            let len = amiga_planar::frame_len(sprite.size.width, sprite.size.height, sw.planes);
            let mut bytes = Vec::new();
            let stem = format!("{}_{}", ctx.base, sanitize(&sprite.name));
            for (k, f) in frames.iter().enumerate() {
                let body = amiga_frame_bytes(ctx, &sw, &cc, f.frame)?;
                files.push(OutputFile {
                    name: format!("{stem}_{k}.iff"),
                    bytes: amiga_planar::ilbm(f.frame.size(), sw.planes, &body, &rgb, sw.view),
                });
                bytes.extend(body);
            }
            let name = format!("{stem}.bob");
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {} plans + masque, {len} octets par frame ; {stem}_N.iff : frame N en IFF ILBM",
                sprite.name, sprite.size.width, sprite.size.height, sw.planes
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: amiga_palette(ctx, &sw, &amiga_codes(ctx, &cc)).0,
            });
            manifest.push(tr!(
                "Palette (premier sprite) : .pal, {}.",
                if sw.aga {
                    tr!(
                        "512 mots (quartets forts puis faibles, 8 banques de 32 registres){}",
                        if matches!(sw.view, amiga_planar::ViewMode::Ham(_)) {
                            t(" ; registres 0–63 = registres de base HAM8")
                        } else {
                            ""
                        }
                    )
                } else {
                    tr!(
                        "{} mots COLOR00… ($0RGB){}",
                        sw.registers,
                        match sw.view {
                            amiga_planar::ViewMode::ExtraHalfBrite =>
                                t(" ; index 32–63 = demi-teintes calculées par Denise"),
                            amiga_planar::ViewMode::Ham(_) => t(" ; registres de base HAM6"),
                            _ => "",
                        }
                    )
                }
            ));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Amiga : routine 68000 + programme d'exemple (exécutable AmigaDOS).
pub struct AmigaAsm;

impl Exporter for AmigaAsm {
    fn id(&self) -> &'static str {
        "amiga-asm"
    }
    fn name(&self) -> &'static str {
        t(
            "Amiga : routines d'affichage masqué au blitter et au 68000 (vasm) + exécutable d'exemple",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "amiga_blit.s : routine amiga_blit_masked (blitter, « cookie-cut » D = AB + ¬AC, un blit par \
         plan) ; amiga_draw.s : routine amiga_draw_masked (68000 seul) ; même interface (syntaxe \
         Motorola, vasm vasmm68k_mot) : a0 = données amiga-planar d'une frame (en mémoire Chip pour le \
         blitter), a1 = plan 0 de l'écran, d0 = x au pixel près, d1 = y, d2 = largeur en mots, d3 = \
         hauteur, d4 = plans, d5 = octets par ligne d'un plan, d6.l = distance entre plans ; registres \
         préservés. Le blitter doit être réservé à l'appelant, DMA BLTEN actif. exemple.s : \
         vasmm68k_mot -Fhunkexe -nosym -o exemple exemple.s (exécutable AmigaDOS, code relogeable) : \
         écran PAL 256 lignes en mémoire Chip (EHB : 6 plans ; HAM6 et HAM8 : BPLCON0 HOMOD, $6A00 et \
         $0A10), liste Copper et palette (32 registres en EHB, 16 en HAM6, 256 sur AGA), copie des \
         données en mémoire Chip, première frame \
         dessinée au blitter, attente du bouton gauche de la souris puis retour au système. Vérifié \
         dans FS-UAE 3.0.3 (A500 + Kickstart 1.3 ; A1200 + Kickstart 3.1, 40.063, pour l'AGA), avec \
         les deux routines.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        AmigaPlanar.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let sw = amiga_sw(ctx.machine.id, ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode logiciel Amiga attendu")))?;
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let data = amiga_frame_bytes(ctx, &sw, &cc, f.frame)?;
        let (pal, _) = amiga_palette(ctx, &sw, &amiga_codes(ctx, &cc));
        let (dn, pn) = (format!("{}.bob", ctx.base), format!("{}.pal", ctx.base));
        let size = f.frame.size();
        let program = crate::asm::amiga_example(&crate::asm::AmigaExample {
            data: &dn,
            palette: &pn,
            planes: sw.planes as u8,
            registers: sw.registers as u16,
            ham: matches!(sw.view, amiga_planar::ViewMode::Ham(_)),
            blitter: true,
            words: (size.width / 16) as u16,
            height: size.height as u16,
            hires: sw.hires,
            aga: sw.aga,
            fill: 0,
            marks: &[],
            mark_index: 0,
            positions: &[(37, 20)],
            wait_mouse: true,
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "amiga_blit.s".into(),
                    bytes: crate::asm::AMIGA_BLIT_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: "amiga_draw.s".into(),
                    bytes: crate::asm::AMIGA_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: pn,
                    bytes: pal,
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, dessinée au blitter en (37, 20) sur fond de couleur 0 ; bouton gauche de la souris pour quitter.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Routine 68000 Atari ST + données + programme d'exemple `.prg`.
pub struct AtariAsm;

impl Exporter for AtariAsm {
    fn id(&self) -> &'static str {
        "atari-asm"
    }
    fn name(&self) -> &'static str {
        t("Atari ST/STE : routine 68000 d'affichage masqué (vasm) + exemple .prg")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "st_draw.s : routine st_draw_masked (68000, syntaxe Motorola, vasm vasmm68k_mot) : a0 = données \
         atari-planar d'une frame, a1 = base de l'écran, d0 = x au pixel près, d1 = y, d2 = largeur en \
         groupes de 16, d3 = hauteur, d4 = nombre de plans ; registres préservés ; décalage de x mod 16 \
         à l'exécution. exemple.s : programme GEMDOS (vasmm68k_mot -Ftos -o exemple.prg exemple.s) qui \
         règle la résolution et la palette par XBIOS, affiche la première frame, attend une touche et \
         restaure l'état initial. Vérifié dans Hatari 2.4.1 (ST avec TOS 1.02, STE avec TOS 2.06, disquette AUTO).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        AtariPlanar.supports(machine, mode)
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let planes = atari_planes(ctx.mode);
        let ste = ctx.machine.id == "atari-ste";
        let data = atari::encode_frame(f.frame, planes, ctx.mode.transparency)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let (dn, pn) = (format!("{}.stp", ctx.base), format!("{}.pal", ctx.base));
        let size = f.frame.size();
        let program = crate::asm::st_example_prg(&crate::asm::StExample {
            data: &dn,
            palette: &pn,
            prg: "exemple.prg",
            rez: if planes == 2 { 1 } else { 0 },
            planes: planes as u8,
            groups: (size.width / 16) as u16,
            height: size.height as u16,
            fill: [0, 0],
            positions: &[(37, 20)],
            wait_key: true,
        });
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "st_draw.s".into(),
                    bytes: crate::asm::ST_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: pn,
                    bytes: atari::encode_palette(&cc.codes, 16, ste),
                },
                OutputFile {
                    name: "exemple.s".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.s : « {} », frame {}, en (37, 20) sur fond de couleur 0 ; une touche rend la main.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

/// Options de l'export BASIC du Spectrum.
const ZX_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "adresse",
        description: ts!("adresse de chargement du bloc (décimal ou &hex)"),
        default: ts!("la plus haute sous les UDG (65 368)"),
    },
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne (9999 au plus)"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus compacte une fois tokenisée)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// Sprites encodés, lignes du manifeste et exemple éventuel d'un export
/// BASIC du Spectrum.
type ZxBasicInput = (
    Vec<crate::basic::zx::SpriteData>,
    Vec<String>,
    Option<crate::basic::zx::Example>,
);

/// Sprites encodés (frames `zx-linear` masquées, option `frames`),
/// lignes du manifeste et exemple (option `exemple`) des exports BASIC du
/// Spectrum.
fn zx_basic_sprites(ctx: &ExportContext<'_>) -> Result<ZxBasicInput, FormatError> {
    use crate::basic::zx::{Example, SpriteData};
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| spectrum::encode_frame(&cc, f.frame, true))
            .collect::<Result<Vec<_>, _>>()?;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{} points, {} frame(s), {} octets par frame (masque, graphique, attributs)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            width_bytes: (sprite.size.width / 8) as u8,
            height: sprite.size.height as u8,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let example = if ctx.options.flag("exemple", true)? {
        Some(Example {
            width_bytes: first.size.width / 8,
            height: first.size.height,
            frames: sprites[0].frames.len() as u32,
            fps: first.animations.first().map_or(8.0, |a| a.fps),
        })
    } else {
        None
    };
    Ok((sprites, manifest, example))
}

/// ZX Spectrum, BASIC famille A : routine en DATA, `RANDOMIZE USR`.
pub struct ZxBasic;

impl Exporter for ZxBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "zx-basic"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum : programme Sinclair BASIC (routine en DATA, RANDOMIZE USR)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme Sinclair BASIC texte (.bas) et cassette .tap (programme tokenisé, lancé à la première \
         ligne) : CLEAR, chargeur des DATA (somme de contrôle par ligne, hexadécimal ou décimal selon la \
         taille tokenisée), puis POKE base+6..base+10 (sprite, x en points, y = ligne 0–191, frame, \
         tampon de fond, 255 : sans sauvegarde) et RANDOMIZE USR base ; RANDOMIZE USR base+3 restaure le \
         fond du tampon base+10. Binaire Z80 relogé : préambule, zx_draw_masked, zx_scr_addr, table des \
         sprites, frames zx-linear masquées (attributs compris), tampons de fond. Un sprite qui sortirait \
         de l'écran n'est pas dessiné. Exemple : premier sprite au centre, animé en restaurant le fond \
         (PRINT AT d'espaces avec fonds=0). Vérifié dans \
         ZXSEC avec la ROM 48K de Sinclair (sprite-verify zx-basic).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "zx-spectrum" && mode == "sw-attr8x8"
    }
    fn options(&self) -> &'static [ExportOption] {
        ZX_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::zx::{Params, program};
        let (sprites, mut manifest, example) = zx_basic_sprites(ctx)?;
        let (start, step) = crate::basic::numbering(ctx.options, 9999)?;
        let base = match ctx.options.get("adresse") {
            Some(_) => Some(ctx.options.number("adresse", 0, 24000..=65000)? as u16),
            None => None,
        };
        let title = format!(
            "{} - ZX Spectrum",
            crate::basic::ascii_text(&ctx.project.name)
        );
        let g = program(&Params {
            base,
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            example,
            slots: crate::basic::slots(ctx.options)?,
            sprites: &sprites,
            title: &title,
        })?;
        let par = u32::from(g.base) + u32::from(crate::basic::zx::ZXB_PARAMS);
        manifest.insert(
            0,
            tr!(
                "{}.bas : Sinclair BASIC (48K et 128K en mode 48), POKE {par},sprite: POKE {},x: POKE {},y: POKE {},frame: RANDOMIZE USR {} ; bloc de {} octets en {}–{} (CLEAR {}) ; DATA en {} ({} octets tokenisés, {} en {}).",
                ctx.base,
                par + 1,
                par + 2,
                par + 3,
                g.base,
                g.blob_len,
                g.base,
                g.base as usize + g.blob_len - 1,
                g.base - 1,
                g.data.label(),
                g.tokens.len(),
                g.other_len,
                match g.data {
                    crate::basic::DataFormat::Hex => t("décimal"),
                    crate::basic::DataFormat::Decimal => t("hexadécimal"),
                }
            ),
        );
        manifest.push(tr!(
            "{}.tap : cassette (en-tête « SPRITES », programme lancé à la ligne {}) ; LOAD \"\" le charge et l'exécute.",
            ctx.base, g.first_line
        ));
        if let Some((at, size)) = g.slots_at {
            manifest.push(tr!(
                "fonds : {} tampon(s) de {size} octets en {at} ; POKE {},tampon puis RANDOMIZE USR {} sauve le fond et affiche, RANDOMIZE USR {} le restaure (POKE {},255 : sans sauvegarde).",
                crate::basic::slots(ctx.options)?,
                par + 4,
                g.base,
                u32::from(g.base) + 3,
                par + 4
            ));
        }
        if let Some(l) = g.example_line {
            manifest.push(tr!(
                "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées (PAUSE), {}.",
                if g.slots_at.is_some() {
                    t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
                } else {
                    t("effacées par PRINT AT d'espaces")
                }
            ));
        }
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.clone().into_bytes(),
                },
                OutputFile {
                    name: format!("{}.tap", ctx.base),
                    bytes: crate::native::zx_tap::program_tap("SPRITES", &g.tokens, g.first_line),
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export Boriel ZX Basic.
const ZX_BORIEL_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// ZX Spectrum, BASIC famille C : source Boriel ZX Basic.
pub struct ZxBoriel;

impl Exporter for ZxBoriel {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "zx-boriel"
    }
    fn name(&self) -> &'static str {
        t("ZX Spectrum : source Boriel ZX Basic (SUB SpriteShow, routine en ASM intégré)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Source .bas pour le compilateur Boriel ZX Basic (zxbc -f tap -B -a -o prog.tap prog.bas, testé avec \
         la version 1.18.7) : SUB SpriteShow(sprite, x en points, y = ligne 0–191, frame), \
         SpriteShowSave(tampon, sprite, x, y, frame) qui sauve le fond puis affiche, SpriteRestore(tampon) ; \
         elles écrivent les paramètres en tête du bloc ASM (@zxbblob) et l'appellent par RANDOMIZE USR ; le bloc contient le \
         préambule, zx_draw_masked et zx_scr_addr convertis à la syntaxe de zxbasm, la table des sprites et \
         les frames zx-linear masquées (attributs compris). Un sprite qui sortirait de l'écran n'est pas \
         dessiné. Exemple : premier sprite au centre, animé en restaurant le fond (PRINT AT d'espaces avec \
         fonds=0). Vérifié dans ZXSEC \
         avec la ROM 48K de Sinclair (sprite-verify zx-boriel).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        ZxBasic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        ZX_BORIEL_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let (sprites, mut manifest, example) = zx_basic_sprites(ctx)?;
        let title = format!(
            "{} - ZX Spectrum",
            crate::basic::ascii_text(&ctx.project.name)
        );
        let slots = crate::basic::slots(ctx.options)?;
        let text = crate::basic::zx_boriel::program(&sprites, example.as_ref(), slots, &title)?;
        manifest.insert(
            0,
            tr!(
                "{}.bas : Boriel ZX Basic ; compiler avec zxbc -f tap -B -a -o {}.tap {}.bas, puis LOAD \"\" ; SpriteShow(sprite, x, y, frame).",
                ctx.base, ctx.base, ctx.base
            ),
        );
        if slots > 0 {
            manifest.push(tr!(
                "fonds : {slots} tampon(s) de {} octets (zxb_fonds) ; SpriteShowSave(tampon, sprite, x, y, frame) sauve le fond puis affiche, SpriteRestore(tampon) le restaure.",
                crate::basic::zx::slot_size(&sprites)
            ));
        }
        if example.is_some() {
            manifest.push(tr!(
                "exemple : premier sprite au centre, frames enchaînées (PAUSE), {}.",
                if slots > 0 {
                    t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
                } else {
                    t("effacées par PRINT AT d'espaces")
                }
            ));
        }
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: text.into_bytes(),
            }],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export BASIC des modes bitmap du MSX.
const MSX_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// MSX2 et suivants, BASIC famille A : modes bitmap, routine en `DATA`,
/// `DEFUSR` et `USR`.
pub struct MsxBasic;

impl Exporter for MsxBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "msx-basic"
    }
    fn name(&self) -> &'static str {
        t("MSX2 et suivants : programme MSX-BASIC des modes bitmap (routine en DATA, DEFUSR/USR)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme MSX-BASIC ASCII (.bas) et disquette 720 Ko (.dsk : SPRITES.BAS et AUTOEXEC.BAS). SCREEN 5 \
         à 8 (MSX2), 10 et 12 (MSX2+, turbo R) ; palette par COLOR= quand le mode en a une. Le programme \
         abaisse HIMEM (CLEAR), charge depuis des DATA à somme de contrôle un bloc Z80 (préambule, \
         msx2_bmp_draw, table des sprites, frames masquées au format de msx2-bitmap, msx2plus-yae ou \
         msx2plus-yjk) et le reloge lui-même ; DEFUSR=B, puis POKE B+6 (sprite), B+7/B+8 (x en pixels), \
         B+9 (y), B+10 (frame), B+11 (tampon de fond, 255 : aucun) et U=USR(0) ; DEFUSR1=B+3 : \
         U=USR1(0) restaure le fond sauvé (option fonds). x arrondi à l'octet (au groupe de 4 pixels en SCREEN 10 et 12) ; \
         un sprite qui sortirait de l'écran n'est pas dessiné. Exemple : premier sprite au centre, effacé \
         par la restauration du fond (LINE …,BF sans tampon). Vérifié dans msxec (ROM MSX BASIC 1985 et 1988, Disk BASIC 1.0) et openMSX \
         (turbo R) : sprite-verify msx-basic-bitmap.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_msx2_family(machine) && crate::basic::msx_bmp::BmpMode::from_mode(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        MSX_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::msx_bmp::{BmpMode, Example, Params, SpriteData, program};
        let mode = BmpMode::from_mode(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
        let range = frame_range(ctx.options)?;
        let mut sprites = Vec::new();
        let mut manifest = Vec::new();
        for (n, &sref) in ctx.sprites.iter().enumerate() {
            let sprite = ctx.project.sprite(sref)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
                .into_iter()
                .enumerate()
                .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
                .map(|(_, f)| f)
                .collect();
            if frames.is_empty() {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : aucune frame dans l'intervalle demandé",
                    sprite.name
                )));
            }
            let palette = cc.direct_palette();
            let encoded = frames
                .iter()
                .map(|f| match ctx.mode.id {
                    "sw-yae" => {
                        msx2plus::encode_frame_yae(f.frame, ctx.mode.transparency, &palette)
                    }
                    "sw-yjk" => msx2plus::encode_frame(f.frame, ctx.mode.transparency),
                    _ => msx2_bitmap::encode_frame(
                        f.frame,
                        mode.pixels_per_byte,
                        ctx.mode.transparency,
                    ),
                })
                .collect::<Result<Vec<_>, _>>()?;
            let width_bytes = sprite.size.width / mode.pixels_per_byte;
            manifest.push(tr!(
                "sprite {n} : « {} », {}×{} pixels, {width_bytes} octet(s) par ligne, {} frame(s), {} octets par frame (masque, octet VRAM)",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                encoded.len(),
                encoded[0].len()
            ));
            sprites.push(SpriteData {
                frames: encoded,
                width_bytes: u8::try_from(width_bytes).map_err(|_| {
                    FormatError::Unsupported(tr!(
                        "sprite « {} » : {width_bytes} octets de large (255 au plus)",
                        sprite.name
                    ))
                })?,
                height: u8::try_from(sprite.size.height).map_err(|_| {
                    FormatError::Unsupported(tr!("sprite « {} » : plus de 212 lignes", sprite.name))
                })?,
            });
        }
        let first = ctx
            .sprites
            .first()
            .map(|r| ctx.project.sprite(*r))
            .transpose()?
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, first);
        let codes: Vec<HwColor> = if ctx.mode.id == "sw-yae" {
            cc.base.iter().take(16).copied().collect()
        } else {
            cc.codes.iter().take(16).copied().collect()
        };
        let palette = if mode.palette {
            codes
                .iter()
                .map(|c| {
                    (
                        ((c.0 >> 6) & 7) as u8,
                        ((c.0 >> 3) & 7) as u8,
                        (c.0 & 7) as u8,
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let (start, step) = crate::basic::numbering(ctx.options, 65529)?;
        let title = format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            crate::basic::basic_ascii(t(ctx.machine.name))
        );
        let g = program(&Params {
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            mode,
            palette,
            slots: crate::basic::slots(ctx.options)?,
            example: if ctx.options.flag("exemple", true)? {
                Some(Example {
                    width: first.size.width,
                    height: first.size.height,
                    frames: sprites[0].frames.len() as u32,
                    fps: first.animations.first().map_or(8.0, |a| a.fps),
                })
            } else {
                None
            },
            sprites: &sprites,
            title: &title,
        })?;
        let dsk = crate::native::msx_dsk::build(&[
            crate::native::msx_dsk::DskFile {
                name: "AUTOEXEC.BAS".into(),
                bytes: crate::native::msx_dsk::basic_ascii("10 RUN\"SPRITES.BAS\""),
            },
            crate::native::msx_dsk::DskFile {
                name: "SPRITES.BAS".into(),
                bytes: crate::native::msx_dsk::basic_ascii(&g.text),
            },
        ])?;
        manifest.insert(
            0,
            tr!(
                "{}.bas : MSX-BASIC, SCREEN {} ; bloc de {} octets ({} mots relogés au chargement) placé sous HIMEM, tampon de 256 octets dessous ; DEFUSR=B puis POKE B+6,sprite:POKE B+7,x MOD 256:POKE B+8,x\\256:POKE B+9,y:POKE B+10,frame:U=USR(0) ; DATA en {} ({} caractères, {} en {}).",
                ctx.base,
                mode.screen,
                g.blob_len,
                g.relocations,
                g.data.label(),
                g.text.len(),
                g.other_len,
                match g.data {
                    crate::basic::DataFormat::Hex => t("décimal"),
                    crate::basic::DataFormat::Decimal => t("hexadécimal"),
                }
            ),
        );
        manifest.push(tr!(
            "{}.dsk : disquette 720 Ko, SPRITES.BAS et AUTOEXEC.BAS (RUN\"SPRITES.BAS\") lancé au démarrage du Disk BASIC.",
            ctx.base
        ));
        let slots = crate::basic::slots(ctx.options)?;
        if slots > 0 {
            manifest.push(tr!(
                "fonds : {slots} tampon(s) de {} octets en fin de bloc ; POKE B+11,tampon avant U=USR(0) sauve le fond puis affiche (255 : sans sauvegarde), POKE B+11,tampon : U=USR1(0) le restaure.",
                crate::basic::msx_bmp::slot_size(&sprites)
            ));
        }
        if let Some(l) = g.example_line {
            manifest.push(tr!(
                "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées (TIME), {}.",
                if slots > 0 {
                    t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
                } else {
                    t("effacées par LINE …,0,BF")
                }
            ));
        }
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.dsk", ctx.base),
                    bytes: dsk,
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Options de l'export BASIC à sprites matériels du MSX.
const MSX_BASIC_SPRITES_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "screen",
        description: ts!("mode d'écran : 1, 2 ou 3 (MSX1) ; 4, 5 ou 7 (MSX2 et suivants)"),
        default: ts!("2 (MSX1), 5 (MSX2 et suivants)"),
    },
    ExportOption {
        name: "agrandi",
        description: ts!("sprites agrandis ×2 (oui/non)"),
        default: ts!("non"),
    },
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
];

/// MSX, BASIC famille D : `SPRITE$`, `PUT SPRITE` (et `COLOR SPRITE$` en
/// mode 2).
pub struct MsxBasicSprites;

impl Exporter for MsxBasicSprites {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "msx-basic-sprites"
    }
    fn name(&self) -> &'static str {
        t("MSX : programme MSX-BASIC à sprites matériels (SPRITE$, PUT SPRITE)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme MSX-BASIC ASCII (.bas) et disquette 720 Ko (.dsk : SPRITES.BAS et AUTOEXEC.BAS qui le \
         lance au démarrage du Disk BASIC). SCREEN m,taille ; chaque frame est chargée depuis des DATA à \
         somme de contrôle (hexadécimal ou décimal, le plus court) dans SPRITE$(motif), les frames de \
         chaque sprite ayant des numéros de motif consécutifs (listés en tête du programme). MSX1 : \
         PUT SPRITE plan,(x,y),couleur,motif. MSX2 et suivants (sprites mode 2) : palette par COLOR=(i,r,g,b), \
         16 octets de couleur par frame dans C$(motif), COLOR SPRITE$(plan)=C$(motif) puis \
         PUT SPRITE plan,(x,y),,motif. Exemple : premier sprite animé au centre. Vérifié dans msxec \
         (ROM MSX BASIC 1983, 1985 et 1988 avec Disk BASIC 1.0) et openMSX (turbo R) : sprite-verify msx-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        (machine == "msx1" && matches!(mode, "hw-sprite" | "hw-composite"))
            || (is_msx2_family(machine) && matches!(mode, "hw-sprite-m2" | "hw-composite"))
    }
    fn options(&self) -> &'static [ExportOption] {
        MSX_BASIC_SPRITES_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        use crate::basic::msx::{Example, Params, SpriteMode, program};
        let mode = if ctx.machine.id == "msx1" {
            SpriteMode::Mode1
        } else {
            SpriteMode::Mode2
        };
        // Mode composé : un sprite d'au moins deux plans donne un programme
        // « composé » (tranche 6) ; sinon la forme des modes simples est
        // gardée, octet pour octet.
        let composite = msx_needs_composite_program(ctx)?;
        let sprites = msx_basic_sprite_data(ctx, mode)?;
        let first = ctx
            .sprites
            .first()
            .map(|r| ctx.project.sprite(*r))
            .transpose()?
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let palette: Vec<(u8, u8, u8)> = ColorContext::for_sprite(ctx.mode, ctx.project, first)
            .codes
            .iter()
            .map(|c| {
                (
                    ((c.0 >> 6) & 7) as u8,
                    ((c.0 >> 3) & 7) as u8,
                    (c.0 & 7) as u8,
                )
            })
            .collect();
        let default_screen = match mode {
            SpriteMode::Mode1 => 2,
            SpriteMode::Mode2 => 5,
        };
        let (start, step) = crate::basic::numbering(ctx.options, 65529)?;
        let title = format!(
            "{} - {}",
            crate::basic::ascii_text(&ctx.project.name),
            crate::basic::basic_ascii(t(ctx.machine.name))
        );
        let g = program(&Params {
            start,
            step,
            data: crate::basic::data_choice(ctx.options)?,
            mode,
            screen: ctx.options.number("screen", default_screen, 1..=12)? as u8,
            size: sprite_hardware::validate::hardware_sprite_size(ctx.mode, first.size).width,
            magnified: ctx.options.flag("agrandi", false)?,
            palette,
            example: if ctx.options.flag("exemple", true)? {
                Some(Example {
                    fps: first.animations.first().map_or(8.0, |a| a.fps),
                })
            } else {
                None
            },
            sprites: &sprites,
            title: &title,
        })?;
        let ascii = crate::native::msx_dsk::basic_ascii(&g.text);
        let dsk = crate::native::msx_dsk::build(&[
            crate::native::msx_dsk::DskFile {
                name: "AUTOEXEC.BAS".into(),
                bytes: crate::native::msx_dsk::basic_ascii("10 RUN\"SPRITES.BAS\""),
            },
            crate::native::msx_dsk::DskFile {
                name: "SPRITES.BAS".into(),
                bytes: ascii,
            },
        ])?;
        let mut manifest = vec![tr!(
            "{}.bas : MSX-BASIC ({}) ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            match mode {
                SpriteMode::Mode1 => t("MSX1 et suivants, PUT SPRITE plan,(x,y),couleur,motif"),
                SpriteMode::Mode2 => t(
                    "MSX2 et suivants, COLOR SPRITE$(plan)=C$(motif):PUT SPRITE plan,(x,y),,motif"
                ),
            },
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        )];
        let grid = sprites
            .iter()
            .any(|s| s.offsets.iter().any(|&o| o != (0, 0)));
        for (n, s) in sprites.iter().enumerate() {
            if grid {
                // Mode 2 : couleurs par ligne dans C$() (ADR-075) ; mode 1 :
                // couleur d'attribut de chaque sprite.
                let tiles: Vec<String> = s
                    .offsets
                    .iter()
                    .zip(&s.planes)
                    .map(|(&(dx, dy), c)| match mode {
                        SpriteMode::Mode1 => tr!("(+{dx}, +{dy}) couleur {c}"),
                        SpriteMode::Mode2 => format!("(+{dx}, +{dy})"),
                    })
                    .collect();
                let (first, last) = (
                    g.first_patterns[n],
                    g.first_patterns[n] + s.patterns.len() as u32 - 1,
                );
                manifest.push(match mode {
                    SpriteMode::Mode1 => tr!(
                        "sprite {n} : « {} », grille × couches, {} sprite(s) matériel(s), motifs {} à {} : sprite r de la frame f = {} + {}·f + r ; décalages et couleurs : {}",
                        s.name,
                        s.planes.len(),
                        first,
                        last,
                        first,
                        s.planes.len(),
                        tiles.join(", ")
                    ),
                    SpriteMode::Mode2 => tr!(
                        "sprite {n} : « {} », grille × couches, {} sprite(s) matériel(s), motifs {} à {} : sprite r de la frame f = {} + {}·f + r ; décalages : {} (couleurs ligne par ligne dans C$(motif))",
                        s.name,
                        s.planes.len(),
                        first,
                        last,
                        first,
                        s.planes.len(),
                        tiles.join(", ")
                    ),
                });
                continue;
            }
            if composite {
                manifest.push(tr!(
                    "sprite {n} : « {} », {} plan(s), motifs {} à {} : plan r de la frame f = {} + {}·f + r{}",
                    s.name,
                    s.planes.len(),
                    g.first_patterns[n],
                    g.first_patterns[n] + s.patterns.len() as u32 - 1,
                    g.first_patterns[n],
                    s.planes.len(),
                    match mode {
                        SpriteMode::Mode1 => tr!(
                            ", couleurs des plans {}",
                            s.planes
                                .iter()
                                .map(u8::to_string)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        SpriteMode::Mode2 => String::new(),
                    }
                ));
                continue;
            }
            manifest.push(tr!(
                "sprite {n} : « {} », motifs {} à {}{}",
                s.name,
                g.first_patterns[n],
                g.first_patterns[n] + s.patterns.len() as u32 - 1,
                match mode {
                    SpriteMode::Mode1 => tr!(", couleur {}", s.color),
                    SpriteMode::Mode2 => String::new(),
                }
            ));
        }
        if let Some(l) = g.compose_line.filter(|_| grid && mode == SpriteMode::Mode2) {
            manifest.push(tr!(
                "sprites composés en grille × couches (sprite mode 2) : H=premier sprite, S=sprite, F=frame, X, Y puis GOSUB {l} ; pour chaque sprite matériel H+r, COLOR SPRITE$(H+r)=C$(motif) écrit sa table de 16 octets de couleur (bit 6 CC posé sur les tuiles en OU, qui suivent la tuile du plan de base de leur case), puis il est placé en X + DX, (Y + DY) AND 255 (décalages doublés par l'option agrandi) ; un octet Y de 216 (&D8), qui arrêterait la table d'attributs en sprite mode 2, devient 217 (sprite caché, sous les 212 lignes) ; un X au-delà de 255 cache le sprite ; 8 sprites par ligne au plus, plans à CC = 1 et sprites des autres objets compris."
            ));
        } else if let Some(l) = g.compose_line.filter(|_| grid) {
            manifest.push(tr!(
                "sprites composés en grille × couches : H=premier sprite, S=sprite, F=frame, X, Y puis GOSUB {l} ; le sprite H+r est placé en X + DX, (Y + DY) AND 255 (décalages doublés par l'option agrandi) ; un octet Y de 208 (&D0), qui arrêterait la table d'attributs, devient 209 (sprite caché, sous l'écran) ; un X au-delà de 255 cache le sprite ; 4 sprites par ligne au plus, sprites des autres objets compris."
            ));
        } else if let Some(l) = g.compose_line {
            manifest.push(match mode {
                SpriteMode::Mode1 => tr!(
                    "sprites composés : H=premier plan, S=sprite, F=frame, X, Y puis GOSUB {l} ; les plans H à H+N−1 reçoivent la même position (plan de devant d'abord) ; 4 sprites par ligne au plus, plans des autres objets compris."
                ),
                SpriteMode::Mode2 => tr!(
                    "sprites composés : H=premier plan, S=sprite, F=frame, X, Y puis GOSUB {l} ; pour chaque plan, COLOR SPRITE$(H+r)=C$(motif) écrit les 16 octets de couleur, bit 6 (CC) posé sur les plans combinés par OU, qui suivent leur plan de base (CC = 0) ; 8 sprites par ligne au plus, plans à CC = 1 compris."
                ),
            });
        }
        manifest.push(tr!(
            "{}.dsk : disquette 720 Ko, SPRITES.BAS et AUTOEXEC.BAS (RUN\"SPRITES.BAS\") lancé au démarrage du Disk BASIC.",
            ctx.base
        ));
        if mode == SpriteMode::Mode2 {
            manifest.push(tr!(
                "palette : celle du premier sprite (COLOR=), partagée avec l'écran."
            ));
        }
        if let Some(l) = g.example_line {
            manifest.push(if composite {
                tr!(
                    "exemple à partir de la ligne {l} : premier sprite au centre (plans 0 à N−1), frames enchaînées (TIME)."
                )
            } else {
                tr!(
                    "exemple à partir de la ligne {l} : premier sprite au centre (plan 0), frames enchaînées (TIME)."
                )
            });
        }
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: format!("{}.bas", ctx.base),
                    bytes: g.text.into_bytes(),
                },
                OutputFile {
                    name: format!("{}.dsk", ctx.base),
                    bytes: dsk,
                },
            ],
            manifest,
            records: Vec::new(),
        })
    }
}

/// Sprites d'un programme BASIC à sprites matériels du TMS9918A ou du V9938
/// (`msx-basic-sprites`, et `adam-smartbasic` en mode 1) : motifs (et
/// couleurs en mode 2) de chaque frame ; forme composée (plans, décalages
/// de grille) dès qu'un sprite a plusieurs plans ou une tuile décalée.
///
/// # Erreurs
/// Sprites de tailles différentes, frame non représentable, plans
/// différents d'une frame à l'autre, aucune frame dans l'intervalle.
fn msx_basic_sprite_data(
    ctx: &ExportContext<'_>,
    mode: crate::basic::msx::SpriteMode,
) -> Result<Vec<crate::basic::msx::SpriteData>, FormatError> {
    use crate::basic::msx::{SpriteData, SpriteMode};
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut size = None;
    let composite = msx_needs_composite_program(ctx)?;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        // Taille des sprites matériels : celle des tuiles d'une grille ×
        // couches (ADR-074), sinon celle de l'image.
        let hw = sprite_hardware::validate::hardware_sprite_size(ctx.mode, sprite.size);
        if *size.get_or_insert(hw) != hw {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : tous les sprites doivent avoir la même taille (registre global du VDP)",
                sprite.name
            )));
        }
        if composite {
            sprites.push(msx_composite_sprite(ctx, sref, sprite, mode, range)?);
            continue;
        }
        // Mode composé : sprites d'un seul plan seulement (index du plan).
        let single = composite_single_layer(ctx, sprite)?;
        let colour_index = single.map_or(1, |(_, own)| own as usize);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let mut data = SpriteData {
            name: crate::basic::ascii_text(&sprite.name),
            patterns: Vec::new(),
            colors: Vec::new(),
            color: cc.codes.get(colour_index).map_or(15, |c| c.0 as u8),
            planes: Vec::new(),
            offsets: Vec::new(),
        };
        for f in &frames {
            match mode {
                SpriteMode::Mode1 if single.is_some() => data.patterns.push(msx1::encode_pattern(
                    &composite_single_frame(ctx, f)?.frame,
                )?),
                SpriteMode::Mode1 => data.patterns.push(msx1::encode_pattern(f.frame)?),
                SpriteMode::Mode2 if single.is_some() => {
                    let layer = composite_single_frame(ctx, f)?;
                    data.patterns.push(msx2::encode_pattern(&layer.frame)?);
                    data.colors.push(v9938_colour_table(&layer));
                }
                SpriteMode::Mode2 => {
                    data.patterns.push(msx2::encode_pattern(f.frame)?);
                    data.colors.push(msx2::encode_colors(f.frame, &cc.codes)?);
                }
            }
        }
        sprites.push(data);
    }
    Ok(sprites)
}

/// Vrai si l'export `msx-basic-sprites` du mode composé demande la forme
/// « composée » du programme : un sprite d'au moins deux plans.
///
/// # Erreurs
/// Sprite introuvable.
fn msx_needs_composite_program(ctx: &ExportContext<'_>) -> Result<bool, FormatError> {
    let Some(rule) = ctx.mode.composition else {
        return Ok(false);
    };
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = sprite_hardware::compose::effective_stack(rule, sprite);
        // Grille × couches (ADR-074, ADR-075) : un sprite d'une seule tuile
        // en (0, 0) garde la forme simple ; plusieurs tuiles, ou une tuile
        // décalée, demandent la forme composée (décalages par sprite
        // matériel).
        if rule.grid_tile(sprite.size).is_some() {
            let tiles = sprite_hardware::compose::grid_sprites(rule, &stack, sprite);
            if !matches!(tiles.as_slice(), [g] if (g.col, g.row) == (0, 0)) {
                return Ok(true);
            }
        } else if stack.len() > 1 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Sprite d'un programme MSX-BASIC à sprites composés : chaque frame est
/// décomposée par `sprite_hardware::compose::decompose` ; chaque plan donne
/// un motif (et, en mode 2, ses 16 octets de couleur, bit CC compris, comme
/// `msx2-sprites`), frame après frame, plan de devant d'abord. Mode 1 : la
/// couleur de chaque plan est celle de sa palette de couche (couleur
/// d'attribut du plan TMS9918A).
///
/// # Erreurs
/// Frame non représentable, plans différents d'une frame à l'autre, aucune
/// frame dans l'intervalle.
fn msx_composite_sprite(
    ctx: &ExportContext<'_>,
    sref: SpriteRef,
    sprite: &sprite_core::Sprite,
    mode: crate::basic::msx::SpriteMode,
    range: Option<(usize, usize)>,
) -> Result<crate::basic::msx::SpriteData, FormatError> {
    use crate::basic::msx::{SpriteData, SpriteMode};
    let frames = basic_frames(ctx, sref, sprite, range)?;
    let mut data = SpriteData {
        name: crate::basic::ascii_text(&sprite.name),
        patterns: Vec::new(),
        colors: Vec::new(),
        color: 0,
        planes: Vec::new(),
        offsets: Vec::new(),
    };
    for (i, f) in frames.iter().enumerate() {
        let layers = decompose_scoped(ctx, f)?;
        let planes: Vec<u8> = layers
            .iter()
            .map(|l| match mode {
                SpriteMode::Mode1 => l.palette.entries.get(1).map_or(15, |c| c.0 as u8),
                SpriteMode::Mode2 => 0,
            })
            .collect();
        // Grille × couches (ADR-074) : décalage de chaque sprite matériel.
        let offsets: Vec<(u16, u16)> = layers
            .iter()
            .map(|l| {
                (
                    l.offset.x.clamp(0, i32::from(u16::MAX)) as u16,
                    l.offset.y.clamp(0, i32::from(u16::MAX)) as u16,
                )
            })
            .collect();
        if i == 0 {
            data.planes = planes;
            data.offsets = offsets;
        } else if planes != data.planes || offsets != data.offsets {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : plans différents d'une frame à l'autre",
                sprite.name
            )));
        }
        for l in &layers {
            match mode {
                SpriteMode::Mode1 => data.patterns.push(msx1::encode_pattern(&l.frame)?),
                SpriteMode::Mode2 => {
                    data.patterns.push(msx2::encode_pattern(&l.frame)?);
                    data.colors.push(v9938_colour_table(l));
                }
            }
        }
    }
    data.color = data.planes.first().copied().unwrap_or(15);
    Ok(data)
}

/// Options des exports BASIC du C64.
const C64_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "agrandi",
        description: ts!("sprites agrandis ×2 en largeur et en hauteur (oui/non)"),
        default: ts!("non"),
    },
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus compacte une fois tokenisée)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
];

/// Export BASIC V2 du C64 pour une famille.
fn c64_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::c64::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::c64::{Example, Family, Params, SpriteData, program};
    // Mode composé : un sprite d'au moins deux couches, ou des sprites d'une
    // couche de types différents, donnent un programme « composé » (réglages
    // par sprite matériel, tranche 6) ; sinon le programme garde la forme des
    // modes simples, multicolore ou haute résolution selon la couche unique
    // (réglage commun du générateur), octet pour octet.
    if c64_needs_composite_program(ctx)? {
        return c64_composite_basic_export(ctx, family);
    }
    let mut multicolor = ctx.mode.id == "hw-multicolor";
    let mut program_kind: Option<bool> = None;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut shared: Option<(u8, u8)> = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let code = |i: usize| cc.codes.get(i).map_or(0, |c| c.0 as u8);
        // Couche unique d'un sprite du mode composé : (multicolore, index
        // de la couleur propre).
        let single = composite_single_layer(ctx, sprite)?;
        if let Some((mc, _)) = single {
            if *program_kind.get_or_insert(mc) != mc {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : les sprites exportés mélangent multicolore et haute résolution ; l'export BASIC règle ce choix pour tout le programme",
                    sprite.name
                )));
            }
            multicolor = mc;
        }
        if multicolor {
            let pair = (code(1), code(3));
            if *shared.get_or_insert(pair) != pair {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : couleurs partagées $D025/$D026 différentes de celles du premier sprite (registres communs à tous les sprites)",
                    sprite.name
                )));
            }
        }
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let blocks = match single {
            // Sprite simple du mode composé : sa couche unique, décomposée.
            Some(_) => frames
                .iter()
                .map(|f| composite_layer_block(ctx, f))
                .collect::<Result<_, _>>()?,
            None => frames
                .iter()
                .map(|f| c64::encode_sprite(f.frame, multicolor))
                .collect::<Result<_, _>>()?,
        };
        sprites.push(SpriteData {
            name: crate::basic::c64::c64_text(&sprite.name, 30),
            frames: blocks,
            color: code(match single {
                Some((_, own)) => own as usize,
                None if multicolor => 2,
                None => 1,
            }),
            layers: Vec::new(),
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (start, step) = crate::basic::numbering(ctx.options, 63999)?;
    let title = format!(
        "{} - commodore 64",
        crate::basic::c64::c64_text(&ctx.project.name, 24)
    );
    let g = program(&Params {
        family,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        multicolor,
        shared: shared.unwrap_or((0, 0)),
        expand: ctx.options.flag("agrandi", false)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
    })?;
    let mut manifest = vec![tr!(
        "{}.bas : BASIC V2 (texte petcat, minuscules) ; {} ; blocs en ${:04X}–$3FFF (fin du BASIC abaissée par POKE 52/56) ; DATA en {} ({} octets tokenisés, {} en {}).",
        ctx.base,
        match family {
            Family::Vic => tr!(
                "h=sprite matériel, b=bloc, c=couleur, x, y puis GOSUB {}",
                g.show_line.unwrap_or(0)
            ),
            Family::Sys => tr!(
                "routine en $C000 : POKE 49155 sprite matériel, 49156 sprite, 49157/49158 x, 49159 y, 49160 frame, puis SYS 49152"
            ),
        },
        g.blocks,
        g.data.label(),
        g.prg.len() - 2,
        g.other_len - 2,
        match g.data {
            crate::basic::DataFormat::Hex => t("décimal"),
            crate::basic::DataFormat::Decimal => t("hexadécimal"),
        }
    )];
    for (n, s) in sprites.iter().enumerate() {
        manifest.push(tr!(
            "sprite {n} : « {} », blocs (pointeurs VIC) {} à {}, couleur propre {}",
            s.name,
            g.first_blocks[n],
            u32::from(g.first_blocks[n]) + s.frames.len() as u32 - 1,
            s.color
        ));
    }
    if multicolor {
        let (a, b) = shared.unwrap_or((0, 0));
        manifest.push(tr!("couleurs partagées : $D025 = {a}, $D026 = {b}."));
    }
    manifest.push(tr!(
        "{}.prg : programme tokenisé (chargé en $0801) ; LOAD\"*\",8 puis RUN, ou x64sc -autostart.",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite (sprite matériel 0) au centre, frames enchaînées (TI)."
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: g.text.into_bytes(),
            },
            OutputFile {
                name: format!("{}.prg", ctx.base),
                bytes: g.prg,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

/// Vrai si l'export BASIC C64 du mode composé demande la forme « composée »
/// du programme : un sprite d'au moins deux couches, ou des sprites d'une
/// couche dont les types (multicolore, haute résolution) diffèrent.
///
/// # Erreurs
/// Sprite introuvable.
fn c64_needs_composite_program(ctx: &ExportContext<'_>) -> Result<bool, FormatError> {
    use sprite_core::LayerKind;
    let Some(rule) = ctx.mode.composition else {
        return Ok(false);
    };
    let mut kind: Option<bool> = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = sprite_hardware::compose::effective_stack(rule, sprite);
        // Grille × couches (ADR-073) : un sprite d'une seule tuile en (0, 0)
        // garde la forme simple ; plusieurs tuiles, ou une tuile décalée,
        // demandent la forme composée (décalages par sprite matériel).
        let tiles = sprite_hardware::compose::grid_sprites(rule, &stack, sprite);
        match tiles.as_slice() {
            [g] if (g.col, g.row) == (0, 0) => {
                let mc = g.kind == LayerKind::C64Multicolor;
                if *kind.get_or_insert(mc) != mc {
                    return Ok(true);
                }
            }
            _ => return Ok(true),
        }
    }
    Ok(false)
}

/// Frames d'un sprite retenues par l'option `frames`.
///
/// # Erreurs
/// Aucune frame dans l'intervalle.
fn basic_frames<'a>(
    ctx: &'a ExportContext<'_>,
    sref: SpriteRef,
    sprite: &sprite_core::Sprite,
    range: Option<(usize, usize)>,
) -> Result<Vec<ScopedFrame<'a>>, FormatError> {
    let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
        .into_iter()
        .enumerate()
        .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
        .map(|(_, f)| f)
        .collect();
    if frames.is_empty() {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : aucune frame dans l'intervalle demandé",
            sprite.name
        )));
    }
    Ok(frames)
}

/// Export BASIC V2 du C64 d'un projet `c64/hw-composite` à sprites composés
/// (tranche 6 de la proposition de composition) : chaque frame est
/// décomposée par `sprite_hardware::compose::decompose` ; chaque couche
/// donne un bloc de 64 octets (frame après frame, couche de devant d'abord,
/// comme `c64-raw`), sa couleur propre (`$D027+n`) et son type (bit de
/// `$D01C`). Les couleurs partagées `$D025`/`$D026` doivent être les mêmes
/// pour toutes les couches multicolores du programme (registres communs).
fn c64_composite_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::c64::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::c64::{Example, Family, Layer, Params, SpriteData, program};
    use sprite_core::LayerKind;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut shared: Option<(u8, u8)> = None;
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = basic_frames(ctx, sref, sprite, range)?;
        let mut layers: Vec<Layer> = Vec::new();
        let mut blocks = Vec::new();
        for f in &frames {
            let decomposed = decompose_scoped(ctx, f)?;
            let these: Vec<Layer> = decomposed
                .iter()
                .map(|l| {
                    let mc = l.kind == LayerKind::C64Multicolor;
                    let entry = |i: usize| l.palette.entries.get(i).map_or(0, |c| c.0 as u8);
                    Layer {
                        multicolor: mc,
                        color: entry(if mc { 2 } else { 1 }),
                        cell: l.cell.unwrap_or((0, 0)),
                    }
                })
                .collect();
            if layers.is_empty() {
                layers = these;
                for l in &decomposed {
                    if l.kind == LayerKind::C64Multicolor {
                        let entry = |i: usize| l.palette.entries.get(i).map_or(0, |c| c.0 as u8);
                        let pair = (entry(1), entry(3));
                        if *shared.get_or_insert(pair) != pair {
                            return Err(FormatError::Unsupported(tr!(
                                "sprite « {} » : couleurs partagées $D025/$D026 différentes de celles des sprites précédents (registres communs à tous les sprites)",
                                sprite.name
                            )));
                        }
                    }
                }
            } else if these != layers {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : couches différentes d'une frame à l'autre",
                    sprite.name
                )));
            }
            for l in &decomposed {
                blocks.push(c64::encode_sprite(
                    &l.frame,
                    l.kind == LayerKind::C64Multicolor,
                )?);
            }
        }
        sprites.push(SpriteData {
            name: crate::basic::c64::c64_text(&sprite.name, 30),
            frames: blocks,
            color: layers.first().map_or(0, |l| l.color),
            layers,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (start, step) = crate::basic::numbering(ctx.options, 63999)?;
    let title = format!(
        "{} - commodore 64",
        crate::basic::c64::c64_text(&ctx.project.name, 24)
    );
    let g = program(&Params {
        family,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        multicolor: false,
        shared: shared.unwrap_or((0, 0)),
        expand: ctx.options.flag("agrandi", false)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
    })?;
    let mut manifest = vec![tr!(
        "{}.bas : BASIC V2 (texte petcat, minuscules), sprites composés ; {} ; blocs en ${:04X}–$3FFF (fin du BASIC abaissée par POKE 52/56) ; DATA en {} ({} octets tokenisés, {} en {}).",
        ctx.base,
        match family {
            Family::Vic => tr!(
                "h=premier sprite matériel, s=sprite, f=frame, x, y puis GOSUB {} (couches sur les sprites matériels h à h+N−1) ; une couche seule : h, b=bloc, c=couleur, u=multicolore, x, y puis GOSUB {}",
                g.compose_line.unwrap_or(0),
                g.show_line.unwrap_or(0)
            ),
            Family::Sys => tr!(
                "routine c64c en $C000 : POKE 49155 premier sprite matériel, 49156 sprite, 49157/49158 x, 49159 y, 49160 frame, puis SYS 49152 (couches sur les sprites matériels h à h+N−1)"
            ),
        },
        g.blocks,
        g.data.label(),
        g.prg.len() - 2,
        g.other_len - 2,
        match g.data {
            crate::basic::DataFormat::Hex => t("décimal"),
            crate::basic::DataFormat::Decimal => t("hexadécimal"),
        }
    )];
    for (n, s) in sprites.iter().enumerate() {
        let colours: Vec<String> = s
            .layers
            .iter()
            .enumerate()
            .map(|(r, l)| {
                tr!(
                    "h+{r} : {} {}",
                    if l.multicolor {
                        t("multicolore")
                    } else {
                        t("haute résolution")
                    },
                    l.color
                )
            })
            .collect();
        manifest.push(tr!(
            "sprite {n} : « {} », {} couche(s) ({}), blocs (pointeurs VIC) {} à {} : couche r de la frame f = {} + {}·f + r",
            s.name,
            s.layers.len(),
            colours.join(", "),
            g.first_blocks[n],
            u32::from(g.first_blocks[n]) + s.frames.len() as u32 - 1,
            g.first_blocks[n],
            s.layers.len()
        ));
    }
    if let Some((a, b)) = shared {
        manifest.push(tr!("couleurs partagées : $D025 = {a}, $D026 = {b}."));
    }
    manifest.push(tr!(
        "registres communs : $D01B = 0 (sprites devant le décor) et même agrandissement ($D017, $D01D) pour toutes les couches ; $D01C réglé couche par couche ; le sprite matériel de plus petit numéro est devant."
    ));
    manifest.push(tr!(
        "{}.prg : programme tokenisé (chargé en $0801) ; LOAD\"*\",8 puis RUN, ou x64sc -autostart.",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite (sprites matériels 0 à N−1) au centre, frames enchaînées (TI)."
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: g.text.into_bytes(),
            },
            OutputFile {
                name: format!("{}.prg", ctx.base),
                bytes: g.prg,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

/// Sprite du mode composé exporté en BASIC sous la forme des modes simples :
/// `Some((multicolore, index de la couleur propre))` pour un sprite d'**une**
/// couche (plan TMS9918A : `(false, rang du plan)` ; plan V9938 : `(false,
/// 1)`, sans objet en mode 2), `None` hors du mode composé.
///
/// # Erreurs
/// Sprite de plusieurs couches (erreur interne : ces sprites passent par la
/// forme « composée » du programme, tranche 6) ; tuile du Spectrum Next
/// (aucun export BASIC).
fn composite_single_layer(
    ctx: &ExportContext<'_>,
    sprite: &sprite_core::Sprite,
) -> Result<Option<(bool, u32)>, FormatError> {
    use sprite_core::LayerKind;
    let Some(rule) = ctx.mode.composition else {
        return Ok(None);
    };
    let stack = sprite_hardware::compose::effective_stack(rule, sprite);
    // Grille × couches (C64, ADR-073 ; TMS9918A, ADR-074) : la couche de
    // l'unique tuile occupée.
    let kinds: Vec<LayerKind> = if rule.grid_tile(sprite.size).is_some() {
        sprite_hardware::compose::grid_sprites(rule, &stack, sprite)
            .iter()
            .map(|g| g.kind)
            .collect()
    } else {
        stack.layers.iter().map(|l| l.kind).collect()
    };
    match kinds.as_slice() {
        [kind] => Ok(Some(match *kind {
            LayerKind::C64Multicolor => (true, 2),
            LayerKind::C64Hires { slot } => (false, LayerKind::C64_HIRES_BASE + u32::from(slot)),
            LayerKind::TmsPlane { slot } => (false, u32::from(slot)),
            LayerKind::V9938Plane { .. } => (false, 1),
            // Aucun export BASIC du Spectrum Next ni du CPC Plus, et
            // `rp6502-basic` traite ses tuiles lui-même : sans objet.
            LayerKind::NextAnchor { .. }
            | LayerKind::NextRelative { .. }
            | LayerKind::Tile { .. } => {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : tuile du Spectrum Next dans un export BASIC",
                    sprite.name
                )));
            }
        })),
        // Les exporteurs BASIC prennent la forme « composée » du programme dès
        // qu'un sprite a plusieurs couches (`c64_needs_composite_program`,
        // `msx_needs_composite_program`) : ce cas ne se présente pas.
        layers => Err(FormatError::Unsupported(tr!(
            "sprite « {} » : sprite composé de {} couches dans un programme BASIC de sprites simples (erreur interne)",
            sprite.name,
            layers.len()
        ))),
    }
}

/// Couche unique (décomposée) d'une frame du mode composé, prête pour
/// l'encodeur du mode simple de la couche.
///
/// # Erreurs
/// Frame non représentable (diagnostics de décomposition).
fn composite_single_frame(
    ctx: &ExportContext<'_>,
    f: &ScopedFrame<'_>,
) -> Result<sprite_hardware::compose::LayerFrame, FormatError> {
    let loc = sprite_hardware::validate::Location {
        sprite: Some(f.sprite_ref),
        anim: Some(f.anim),
        frame: Some(f.frame_index),
        ..Default::default()
    };
    let layers = sprite_hardware::compose::decompose(ctx.mode, ctx.project, f.sprite, f.frame, loc)
        .map_err(|d| FormatError::NotCompliant {
            count: d.len(),
            first: d.first().map(|x| x.message.clone()).unwrap_or_default(),
        })?;
    layers
        .into_iter()
        .next()
        .ok_or_else(|| FormatError::Unsupported(tr!("frame sans couche")))
}

/// Bloc de 64 octets de la couche unique d'une frame du mode composé.
///
/// # Erreurs
/// Frame non représentable (diagnostics de décomposition).
fn composite_layer_block(
    ctx: &ExportContext<'_>,
    f: &ScopedFrame<'_>,
) -> Result<[u8; c64::BLOCK_SIZE], FormatError> {
    let layer = composite_single_frame(ctx, f)?;
    c64::encode_sprite(
        &layer.frame,
        layer.kind == sprite_core::LayerKind::C64Multicolor,
    )
}

/// C64, BASIC famille D : registres du VIC-II pilotés en BASIC V2.
pub struct C64BasicSprites;

impl Exporter for C64BasicSprites {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "c64-basic-sprites"
    }
    fn name(&self) -> &'static str {
        t("Commodore 64 : programme BASIC V2 pilotant les sprites du VIC-II (POKE, GOSUB)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC V2 (.bas au format petcat, en minuscules) et .prg tokenisé. Les frames (blocs de \
         64 octets de c64-raw) sont chargées depuis des DATA à somme de contrôle dans le haut de $2000–$3FFF \
         (banque VIC 0), sous la fin du BASIC abaissée par POKE 52/56 ; registres communs (multicolore \
         $D01C, couleurs partagées $D025/$D026, agrandissement $D017/$D01D) ; sous-programme d'affichage : \
         h = sprite matériel 0–7, b = bloc, c = couleur, x = 0–511 (bit 8 dans $D010), y, puis GOSUB. \
         Exemple : premier sprite au centre, frames enchaînées. Vérifié dans VICE (x64sc) : sprite-verify c64-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "c64" && matches!(mode, "hw-hires" | "hw-multicolor" | "hw-composite")
    }
    fn options(&self) -> &'static [ExportOption] {
        C64_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        c64_basic_export(ctx, crate::basic::c64::Family::Vic)
    }
}

/// C64, BASIC famille A : routine 6502 en `$C000`, `SYS 49152`.
pub struct C64Basic;

impl Exporter for C64Basic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "c64-basic"
    }
    fn name(&self) -> &'static str {
        t("Commodore 64 : programme BASIC V2 avec routine en DATA (SYS 49152)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme c64-basic-sprites (.bas petcat, .prg, blocs dans $2000–$3FFF), plus la routine 6502 c64b \
         (vasm6502_oldstyle) chargée en $C000 avec la table des sprites (premier bloc, frames, couleur) : \
         POKE 49155 sprite matériel, 49156 sprite du projet, 49157/49158 x, 49159 y, 49160 frame, puis \
         SYS 49152 (pointeur, couleur, X avec son bit 8, Y, activation ; paramètre hors limites ignoré). \
         Vérifié dans VICE (x64sc) : sprite-verify c64-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        C64BasicSprites.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        C64_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        c64_basic_export(ctx, crate::basic::c64::Family::Sys)
    }
}

/// Options des exports SuperBASIC du QL.
const QL_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne (32 767 au plus)"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// Export SuperBASIC du QL pour une famille.
fn ql_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::ql::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::ql::{Example, Family, Params, SpriteData, program};
    let mode8 = ctx.mode.id == "sw-mode8";
    let per = if mode8 { 4 } else { 8 };
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| ql::encode_frame(f.frame, mode8, &codes, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        let words = sprite.size.width / per;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{} points, {words} mot(s) par ligne, {} frame(s), {} octets par frame (masque, données)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            words: words as u16,
            height: sprite.size.height as u16,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (start, step) = crate::basic::numbering(ctx.options, 32767)?;
    let title = format!(
        "{} - Sinclair QL",
        crate::basic::ascii_text(&ctx.project.name)
    );
    let g = program(&Params {
        family,
        mode8,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        slots: crate::basic::slots(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
    })?;
    manifest.insert(
        0,
        tr!(
            "{}_bas : SuperBASIC (QL, MODE {}) ; bloc de {} octets (code 68008 indépendant de la position) en a=RESPR({}) ; {} ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            if mode8 { 8 } else { 4 },
            g.blob_len,
            g.blob_len,
            match family {
                Family::Call => t("CALL a+4,sprite,x,y,frame"),
                Family::Procedure => t("CALL a installe la procédure ; SPRITE sprite,x,y,frame"),
            },
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    manifest.push(
        tr!("chargement : copier le fichier sur un microdrive ou une disquette (nom QDOS en _bas), puis LRUN mdv1_<nom>_bas ; RESPR réserve la mémoire jusqu'à la réinitialisation (RUN une seule fois par session)."),
    );
    let slots = crate::basic::slots(ctx.options)?;
    if slots > 0 {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {} octets en fin de zone RESPR ; {}.",
            crate::basic::ql::slot_size(&sprites),
            match family {
                Family::Call => t("CALL a+8,tampon,sprite,x,y,frame sauve le fond puis affiche, CALL a+12,tampon le restaure"),
                Family::Procedure => t("SPRITE tampon,sprite,x,y,frame sauve le fond puis affiche, EFFACE tampon le restaure"),
            }
        ));
    }
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées (PAUSE), {}.",
            if slots > 0 {
                t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t("effacées par BLOCK")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}_bas", ctx.base),
            bytes: g.text.into_bytes(),
        }],
        manifest,
        records: Vec::new(),
    })
}

/// Sinclair QL, SuperBASIC famille A : `CALL a+4,sprite,x,y,frame`.
pub struct QlBasic;

impl Exporter for QlBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "ql-basic"
    }
    fn name(&self) -> &'static str {
        t("Sinclair QL : programme SuperBASIC (routine en DATA, CALL)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme SuperBASIC (fichier texte <nom>_bas, fins de ligne LF) : MODE 4 ou 8, a=RESPR(n), \
         chargeur des DATA (somme de contrôle par ligne, hexadécimal ou décimal), bloc 68008 indépendant \
         de la position (préambule qlb, ql_draw_masked, table des sprites, frames ql-linear masquées) ; \
         CALL a+4,sprite,x,y,frame (D1–D4), x en points du mode arrondi au mot, y = ligne ; un sprite qui \
         sortirait de l'écran n'est pas dessiné. CALL a+8,tampon,… sauve le fond, CALL a+12,tampon le restaure. \
         Exemple : premier sprite au centre, animé par restauration du fond. \
         Vérifié dans sQLux (ROM Minerva 1.98) : sprite-verify ql-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "sinclair-ql" && matches!(mode, "sw-mode4" | "sw-mode8")
    }
    fn options(&self) -> &'static [ExportOption] {
        QL_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        ql_basic_export(ctx, crate::basic::ql::Family::Call)
    }
}

/// Sinclair QL, SuperBASIC famille B : procédure résidente `SPRITE`.
pub struct QlBasicExt;

impl Exporter for QlBasicExt {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "ql-basic-ext"
    }
    fn name(&self) -> &'static str {
        t("Sinclair QL : programme SuperBASIC avec la procédure résidente SPRITE")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme ql-basic, puis CALL a relie au SuperBASIC la procédure SPRITE (vecteur BP.INIT, $110) ; \
         SPRITE sprite,x,y,frame (4 entiers) ou SPRITE tampon,sprite,x,y,frame (5 : sauve le fond puis \
         affiche) lit ses paramètres par CA.GTINT ($112) et refuse un autre nombre (« bad parameter ») ; \
         la procédure EFFACE tampon, reliée par le même BP.INIT, restaure le fond. Vérifié dans sQLux (ROM Minerva 1.98) : sprite-verify ql-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        QlBasic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        QL_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        ql_basic_export(ctx, crate::basic::ql::Family::Procedure)
    }
}

/// Options des exports Applesoft de l'Apple //e.
const A2_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus courte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// Export Applesoft de l'Apple //e pour une famille.
fn a2_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::apple2::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::apple2::{A2Mode, Example, Family, Params, SpriteData, program};
    let mode = A2Mode::from_mode(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let (width, height) = match mode {
            A2Mode::Hgr => (2 * sprite.size.width / 7, sprite.size.height),
            A2Mode::Lgr => (sprite.size.width, sprite.size.height.div_ceil(2)),
            A2Mode::Dlgr => (sprite.size.width / 2, sprite.size.height.div_ceil(2)),
        };
        let encoded = frames
            .iter()
            .map(|f| match mode {
                A2Mode::Hgr => apple2::encode_frame(f.frame, &codes, ctx.mode.transparency),
                A2Mode::Lgr | A2Mode::Dlgr => {
                    apple2::encode_lores(f.frame, mode == A2Mode::Dlgr, ctx.mode.transparency)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {width} colonne(s), {height} {}, {} frame(s), {} octets par frame",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            if mode == A2Mode::Hgr {
                t("ligne(s)")
            } else {
                t("rangée(s) de texte")
            },
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            width: too_big(width)?,
            height: too_big(height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (start, step) = crate::basic::numbering(ctx.options, 63999)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!(
        "{} - Apple //e",
        crate::basic::ascii_text(&ctx.project.name)
    );
    let g = program(&Params {
        family,
        mode,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    if slots > 0 {
        let size = crate::basic::apple2::slot_size(mode, &sprites);
        let at = usize::from(crate::basic::apple2::BASE) + g.blob_len - usize::from(slots) * size;
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en ${at:04X} ; {}.",
            match family {
                Family::Call => t("POKE 24587,tampon avant CALL 24576 sauve le fond puis affiche (255 : sans sauvegarde), POKE 24587,tampon : CALL 24579 le restaure"),
                Family::Ampersand => t("& sprite,x,y,frame,tampon sauve le fond puis affiche, & tampon le restaure"),
            }
        ));
    }
    manifest.insert(
        0,
        tr!(
            "{}.bas : Applesoft (Apple //e) ; bloc de {} octets en $6000 (HIMEM: 24576) ; {} ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            g.blob_len,
            match family {
                Family::Call => t("POKE 24582 sprite, 24583/24584 x, 24585 y, 24586 frame, 24587 tampon (255 : aucun), puis CALL 24576"),
                Family::Ampersand => t("vecteur & ($3F5 → $600C) ; & sprite,x,y,frame"),
            },
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    manifest.push(
        tr!("chargement : saisir le texte ou le coller dans un émulateur (MAME : clavier naturel ; AppleWin : coller), puis RUN."),
    );
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre{}.",
            match (slots > 0, mode) {
                (true, _) => {
                    t(", frames enchaînées ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
                }
                (false, A2Mode::Dlgr) => {
                    t(" (frames côte à côte, sans animation : pas de primitive de tracé en double basse résolution)")
                }
                (false, A2Mode::Hgr) => t(", frames enchaînées, effacées par HCOLOR=0 et HPLOT"),
                (false, A2Mode::Lgr) => t(", frames enchaînées, effacées par COLOR=0 et HLIN"),
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.bas", ctx.base),
            bytes: g.text.into_bytes(),
        }],
        manifest,
        records: Vec::new(),
    })
}

/// Apple //e, Applesoft famille A : `CALL 24576`.
pub struct A2Basic;

impl Exporter for A2Basic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "a2-basic"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : programme Applesoft (routine en DATA, CALL 24576)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme Applesoft texte (.bas, majuscules) : HIMEM: 24576, mise en place de l'écran (HGR, GR ou \
         double basse résolution), chargeur des DATA (somme de contrôle par ligne) qui copie en $6000 le \
         préambule a2b, la routine du mode (a2_draw_masked ou a2_lores_draw), la table des sprites et les \
         frames masquées ; POKE 24582 sprite, 24583/24584 x, 24585 y, 24586 frame, 24587 tampon de fond \
         (255 : aucun), puis CALL 24576 ; CALL 24579 restaure le fond du tampon 24587. Haute résolution : x en points logiques (par 7), y en lignes ; basse et double basse résolution : \
         x et y en blocs (y par 2). Double haute résolution non proposée. Vérifié dans MAME (apple2e, saisie \
         par le clavier naturel) : sprite-verify a2-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "apple2e" && crate::basic::apple2::A2Mode::from_mode(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        a2_basic_export(ctx, crate::basic::apple2::Family::Call)
    }
}

/// Apple //e, Applesoft famille B : vecteur `&`.
pub struct A2BasicExt;

impl Exporter for A2BasicExt {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "a2-basic-ext"
    }
    fn name(&self) -> &'static str {
        t("Apple //e : programme Applesoft avec l'extension & (& sprite,x,y,frame)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme a2-basic, puis POKE 1013,76 : POKE 1014,12 : POKE 1015,96 dirige le vecteur & ($3F5) vers \
         $600C ; & sprite,x,y,frame affiche, & sprite,x,y,frame,tampon sauve le fond puis affiche, & tampon \
         le restaure ; la routine lit ses paramètres par les routines de l'Applesoft (GETBYT, CHKCOM, \
         FRMNUM, GETADR, COMBYTE). Vérifié dans MAME (apple2e, saisie par le clavier naturel) : \
         sprite-verify a2-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        A2Basic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        a2_basic_export(ctx, crate::basic::apple2::Family::Ampersand)
    }
}

/// Export BASIC de l'Oric Atmos pour une famille.
fn oric_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::oric::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::oric::{Example, Family, Params, SpriteData, program};
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| oric::encode_frame(f.frame, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        let cells = sprite.size.width / 6;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {cells} cellule(s), {} frame(s), {} octets par frame",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            cells: too_big(cells)?,
            height: too_big(sprite.size.height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (start, step) = crate::basic::numbering(ctx.options, crate::native::oric_tap::MAX_LINE)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!("{} - Oric", crate::basic::ascii_text(&ctx.project.name));
    let g = program(&Params {
        family,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    manifest.insert(
        0,
        tr!(
            "{}.bas et {}.tap : BASIC de l'Oric ; bloc de {} octets en {} (#{:04X}, sous HIMEM, avant $9800) ; {} ; DATA en {} ({} octets tokenisés, {} en {}).",
            ctx.base,
            ctx.base,
            g.blob_len,
            g.base,
            g.base,
            match family {
                Family::Call => t("POKE B+6 sprite, B+7 x, B+8 y, B+9 frame, B+10 tampon (255 : aucun), puis CALL B"),
                Family::Bang => t("DOKE 757,B+11 (vecteur !) ; ! sprite,x,y,frame (Atmos, BASIC 1.1)"),
            },
            g.data.label(),
            g.program_len,
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en {at} ; {}.",
            match family {
                Family::Call => t("POKE B+10,tampon avant CALL B sauve le fond puis affiche, POKE B+10,tampon : CALL B+3 le restaure"),
                Family::Bang => t("! sprite,x,y,frame,tampon sauve le fond puis affiche, ! tampon le restaure"),
            }
        ));
    }
    manifest.push(tr!(
        "chargement : CLOAD \"\" de {}.tap (lancement automatique) ; le .bas se saisit tel quel (lignes de 78 caractères au plus).",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées{}.",
            if g.slots_at.is_some() {
                t(" ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t(", effacées par CURSET et FILL (octets $40, papier)")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: g.text.into_bytes(),
            },
            OutputFile {
                name: format!("{}.tap", ctx.base),
                bytes: g.tap,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

/// Oric, BASIC famille A : `CALL B`.
pub struct OricBasic;

impl Exporter for OricBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "oric-basic"
    }
    fn name(&self) -> &'static str {
        t(
            "Oric Atmos (Oric-1 non vérifié) : programme BASIC (routine en DATA, CALL) + cassette .tap",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC texte (.bas, majuscules, lignes de 78 caractères au plus) et cassette .tap \
         tokenisée à lancement automatique : HIMEM sous le bloc (aligné sur une page, juste sous $9800), \
         HIRES, chargeur des DATA (somme de contrôle par ligne) qui copie le préambule ob relogé, la \
         routine oric_draw_masked, la table et les frames oric-hires ; POKE B+6 sprite, B+7 x (0-239, \
         par 6), B+8 y, B+9 frame, B+10 tampon de fond (255 : aucun), puis CALL B ; CALL B+3 restaure \
         le fond. Vérifié dans Oricutron (Atmos, ROM 1.1b) : sprite-verify oric-basic ; Oric-1 \
         (ROM 1.0) non vérifié.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "oric" && mode == "sw-hires"
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        oric_basic_export(ctx, crate::basic::oric::Family::Call)
    }
}

/// Oric Atmos, BASIC famille B : instruction `!`.
pub struct OricBasicExt;

impl Exporter for OricBasicExt {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "oric-basic-ext"
    }
    fn name(&self) -> &'static str {
        t("Oric Atmos : programme BASIC avec l'instruction ! (! sprite,x,y,frame) + cassette .tap")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme oric-basic, puis DOKE 757,B+11 dirige le vecteur de l'instruction ! ($02F5) vers le \
         préambule ; ! sprite,x,y,frame affiche, ! sprite,x,y,frame,tampon sauve le fond puis affiche, \
         ! tampon le restaure ; paramètres lus par les sous-programmes de la ROM BASIC 1.1 ($D8C8, \
         $D065) : Atmos seulement. Vérifié dans Oricutron : sprite-verify oric-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        OricBasic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        oric_basic_export(ctx, crate::basic::oric::Family::Bang)
    }
}

/// Export SAM BASIC pour une famille.
fn sam_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::sam::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::sam::{Example, Family, Params, SpriteData, program};
    let mode =
        sam_mode_number(ctx.mode.id).ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| {
                if mode == 4 {
                    sam::encode_frame(f.frame, true, ctx.mode.transparency)
                        .map(|b| (b, f.frame.size().width / 2))
                } else {
                    sam_encode_mode(f.frame, mode, ctx.mode.transparency)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        let width_bytes = encoded[0].1;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {width_bytes} octet(s) d'écran par ligne, {} frame(s), {} octets par frame",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].0.len()
        ));
        sprites.push(SpriteData {
            frames: encoded.into_iter().map(|(b, _)| b).collect(),
            width_bytes: too_big(width_bytes)?,
            height: too_big(sprite.size.height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let codes = ColorContext::for_sprite(ctx.mode, ctx.project, first).codes;
    let entries = if mode == 3 { 4 } else { 16 };
    let palette: Vec<u8> = codes
        .iter()
        .take(entries)
        .map(|c| (c.0 & 0x7F) as u8)
        .collect();
    let (start, step) = crate::basic::numbering(ctx.options, crate::native::sam_basic::MAX_LINE)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!(
        "{} - SAM Coupe",
        crate::basic::ascii_text(&ctx.project.name)
    );
    let g = program(&Params {
        family,
        mode,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        palette: &palette,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    manifest.insert(
        0,
        tr!(
            "{}.bas et {}.mgt : SAM BASIC, MODE {mode} ; bloc de {} octets en {} (CLEAR {}) ; {} ; DATA en {} ({} octets tokenisés, {} en {}).",
            ctx.base,
            ctx.base,
            g.blob_len,
            g.base,
            g.base - 1,
            match family {
                Family::Call => t("CALL b,sprite,x,y,frame"),
                Family::Procedure => t("procédure sprite n,x,y,f (DEF PROC)"),
            },
            g.data.label(),
            g.program_len,
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en {at} ; {}.",
            match family {
                Family::Call => t("CALL b,sprite,x,y,frame,tampon sauve le fond puis affiche, CALL b,tampon le restaure"),
                Family::Procedure => t("spritef tampon,sprite,x,y,frame sauve le fond puis affiche, efface tampon le restaure"),
            }
        ));
    }
    manifest.push(tr!(
        "chargement : disquette {}.mgt dans le lecteur 1, puis BOOT : SAMDOS charge et lance le fichier « auto » ; sans DOS sur la disquette, SimCoupe fournit le sien.",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées (PAUSE){}.",
            if g.slots_at.is_some() {
                t(" ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t(", écran effacé par CLS")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: format!("{}.bas", ctx.base),
                bytes: g.text.into_bytes(),
            },
            OutputFile {
                name: format!("{}.mgt", ctx.base),
                bytes: g.mgt,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

/// SAM Coupé, SAM BASIC famille A : `CALL b,…`.
pub struct SamBasic;

impl Exporter for SamBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "sam-basic"
    }
    fn name(&self) -> &'static str {
        t(
            "SAM Coupé : programme SAM BASIC (routine en DATA, CALL avec paramètres) + disquette .mgt",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme SAM BASIC texte (.bas) et disquette .mgt (fichier « auto » tokenisé, lancé par SAMDOS) : \
         CLEAR sous le bloc (adresse linéaire 65536, ou 49152 au-delà de 16 Kio), MODE, PALETTE, chargeur \
         des DATA (somme de contrôle par ligne) qui copie le préambule sb, les routines de sam-asm, la \
         table et les frames sam-linear ; CALL b,sprite,x,y,frame affiche, CALL b,sprite,x,y,frame,tampon \
         sauve le fond puis affiche, CALL b,tampon le restaure. MODE 1 à 4 ; x en points (par octet \
         d'écran), y en lignes. Vérifié dans SimCoupe (ROM 3.0, SAMDOS intégré) : sprite-verify sam-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "sam-coupe" && sam_mode_number(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        sam_basic_export(ctx, crate::basic::sam::Family::Call)
    }
}

/// SAM Coupé, SAM BASIC famille B : procédures.
pub struct SamBasicExt;

impl Exporter for SamBasicExt {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "sam-basic-ext"
    }
    fn name(&self) -> &'static str {
        t(
            "SAM Coupé : programme SAM BASIC avec les procédures sprite, spritef et efface + disquette .mgt",
        )
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme sam-basic, avec trois procédures (DEF PROC) qui appellent le bloc : sprite n,x,y,f \
         affiche, spritef t,n,x,y,f sauve le fond puis affiche, efface t le restaure. Les appels de \
         l'exemple portent le pointeur caché sur leur DEF PROC, calculé pour un programme chargé en \
         &5CD5 (ROM 3.0). Vérifié dans SimCoupe : sprite-verify sam-basic.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        SamBasic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        sam_basic_export(ctx, crate::basic::sam::Family::Procedure)
    }
}

/// Export BASIC 1.0 Thomson.
fn thomson_basic_export(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use crate::basic::thomson::{Example, Params, SpriteData, Variant, program};
    let (format, target, to8) = thomson_basic_setup(ctx.machine.id, ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let variant = Variant::of(format, target);
    let top: u16 = if ctx.machine.id == "thomson-mo5" {
        0x9FFF
    } else {
        0xDFFF
    };
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| thomson::encode_frame(f.frame, format, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        let units = sprite.size.width / format.pixels_per_unit();
        let too_big = |v: u32| {
            u8::try_from(v)
                .map_err(|_| FormatError::Unsupported(tr!("sprite « {} » trop grand", sprite.name)))
        };
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{}, {units} unité(s) de {} points, {} frame(s), {} octets par frame",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            format.pixels_per_unit(),
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            units: too_big(units)?,
            height: too_big(sprite.size.height)?,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let palette =
        to8.map(|_| ef9369_palette(&ColorContext::for_sprite(ctx.mode, ctx.project, first).codes));
    let (start, step) = crate::basic::numbering(ctx.options, 63_999)?;
    let slots = crate::basic::slots(ctx.options)?;
    let title = format!(
        "{} - {}",
        crate::basic::ascii_text(&ctx.project.name),
        crate::basic::basic_ascii(t(ctx.machine.name))
    );
    let g = program(&Params {
        variant,
        top,
        to8: to8.zip(palette.as_deref()),
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example: if ctx.options.flag("exemple", true)? {
            Some(Example {
                width: first.size.width,
                height: first.size.height,
                frames: sprites[0].frames.len() as u32,
                fps: first.animations.first().map_or(8.0, |a| a.fps),
            })
        } else {
            None
        },
        sprites: &sprites,
        title: &title,
        slots,
    })?;
    manifest.insert(
        0,
        tr!(
            "{}.bas : BASIC 1.0 ; bloc de {} octets (indépendant de la position) en {} (CLEAR 300,{}) ; POKE B+4 sprite, B+5/B+6 x (fort, faible), B+7 y, B+8 frame, B+9 tampon (255 : aucun), puis EXEC B{} ; DATA en {} ({} caractères, {} en {}).",
            ctx.base,
            g.blob_len,
            g.base,
            g.base - 1,
            match to8 {
                Some(mode) => tr!(" ; palette ($E7DB, $E7DA) et mode ($E7DC = {mode}) écrits par le programme"),
                None => String::new(),
            },
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {slots} tampon(s) de {size} octets en {at} ; POKE B+9,tampon avant EXEC B sauve le fond puis affiche, POKE B+9,tampon : EXEC B+2 le restaure."
        ));
    }
    manifest.push(tr!(
        "chargement : {} ; taper le texte, ou le faire taper par dcmoto (Fichier, Simuler le clavier), puis RUN.",
        match ctx.machine.id {
            "thomson-mo5" => t("MO5, BASIC 1.0 au démarrage"),
            "thomson-to8" => t("TO8, BASIC 1.0 (touche 2 du menu)"),
            "thomson-to9" => t("TO9, BASIC 1.0 (touche 4 du menu)"),
            _ => "TO7/70, cartouche BASIC 1.0",
        }
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées{}.",
            if g.slots_at.is_some() {
                t(" ; le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t(", écran effacé par CLS")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![OutputFile {
            name: format!("{}.bas", ctx.base),
            bytes: g.text.into_bytes(),
        }],
        manifest,
        records: Vec::new(),
    })
}

/// Machines et modes du BASIC 1.0 Thomson : comme `thomson-linear`, sans le
/// TO7 d'origine (8 couleurs, mémoire différente, non vérifiable).
fn thomson_basic_setup(
    machine: &str,
    mode: &str,
) -> Option<(thomson::Format, crate::asm::ThomsonTarget, Option<u8>)> {
    (mode != "sw-attr8x1-to7")
        .then(|| thomson_setup(machine, mode))
        .flatten()
}

/// Thomson, BASIC 1.0 : `EXEC` et paramètres par `POKE`.
pub struct ThomsonBasic;

impl Exporter for ThomsonBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "thomson-basic"
    }
    fn name(&self) -> &'static str {
        t("Thomson MO5/TO7/70/TO8/TO9 : programme BASIC 1.0 (routine en DATA, EXEC)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn status_for(&self, machine: &str, _mode: &str) -> ExportStatus {
        // TO7/70 : BASIC sur cartouche, absente de dcmoto ; même programme
        // que le TO8 en BASIC 1.0, vérifié sur TO8.
        if machine == "thomson-to7" {
            ExportStatus::Experimental
        } else {
            ExportStatus::EmulatorVerified
        }
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC 1.0 texte (.bas, majuscules) à saisir ou à faire taper par dcmoto : CLEAR sous le \
         bloc (juste sous &H9FFF sur MO5, &HDFFF sur TO8 et TO9, supposé aussi sur TO7/70), CLS, TO8/TO9 : palette et mode \
         vidéo, chargeur des DATA (somme de contrôle par ligne) qui copie le préambule ts (6809, \
         indépendant de la position), la routine de thomson-asm, la table et les frames thomson-linear ; \
         POKE B+4 sprite, B+5/B+6 x en points, B+7 y, B+8 frame, B+9 tampon de fond (255 : aucun), puis \
         EXEC B ; EXEC B+2 restaure le fond. Vérifié dans dcmoto 2026.01.14 (MO5, TO8 en attributs, \
         bitmap 4 et bitmap 16, TO9) : sprite-verify thomson-basic ; TO7/70 non vérifié (cartouche BASIC).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        thomson_basic_setup(machine, mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        A2_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        thomson_basic_export(ctx)
    }
}

/// Options des exports BASIC du CPC.
const CPC_BASIC_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "adresse",
        description: ts!("adresse de chargement du bloc (décimal ou &hex)"),
        default: ts!("la plus haute sous HIMEM (&A67B)"),
    },
    ExportOption {
        name: "ligne",
        description: ts!("premier numéro de ligne"),
        default: "10",
    },
    ExportOption {
        name: "pas",
        description: ts!("pas de numérotation"),
        default: "10",
    },
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "data",
        description: ts!("forme des DATA : auto, hex ou decimal"),
        default: ts!("auto (la plus compacte)"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
    ExportOption {
        name: "fonds",
        description: ts!(
            "tampons de fond (0 à 16) : sauvegarde de ce que recouvre un affichage, pour l'effacer"
        ),
        default: "1",
    },
];

/// Intervalle de frames de l'option `frames` (« a-b » ou « n »).
fn frame_range(options: &ExportOptions) -> Result<Option<(usize, usize)>, FormatError> {
    let Some(text) = options.get("frames") else {
        return Ok(None);
    };
    let bad = || FormatError::Unsupported(tr!("option frames : « {text} » (forme a-b attendue)"));
    let (a, b) = text.split_once('-').unwrap_or((text, text));
    let a: usize = a.trim().parse().map_err(|_| bad())?;
    let b: usize = b.trim().parse().map_err(|_| bad())?;
    if a > b {
        return Err(bad());
    }
    Ok(Some((a, b)))
}

/// Programme Locomotive BASIC (familles A et B) et disque `.dsk`.
fn cpc_basic_export(
    ctx: &ExportContext<'_>,
    family: crate::basic::cpc::Family,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::cpc::{Example, Params, SpriteData, program};
    let mode = cpc::CpcMode::from_profile(ctx.mode.id)
        .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?;
    let (mode_num, shift) = match mode {
        cpc::CpcMode::Mode0 => (0u8, 1u8),
        cpc::CpcMode::Mode1 => (1, 2),
        cpc::CpcMode::Mode2 => (2, 3),
    };
    let range = frame_range(ctx.options)?;
    let mut sprites = Vec::new();
    let mut manifest = Vec::new();
    for (n, &sref) in ctx.sprites.iter().enumerate() {
        let sprite = ctx.project.sprite(sref)?;
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let wb = sprite.size.width / mode.pixels_per_byte();
        if wb > 80 || sprite.size.height > 200 {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » plus grand que l'écran",
                sprite.name
            )));
        }
        let encoded = frames
            .iter()
            .map(|f| cpc::encode_frame(mode, f.frame, true, ctx.mode.transparency))
            .collect::<Result<Vec<_>, _>>()?;
        manifest.push(tr!(
            "sprite {n} : « {} », {}×{} points, {} frame(s), {} octets par frame (masque, donnée)",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            encoded.len(),
            encoded[0].len()
        ));
        sprites.push(SpriteData {
            frames: encoded,
            width_bytes: wb as u8,
            height: sprite.size.height as u8,
            shift,
        });
    }
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let example = if ctx.options.flag("exemple", true)? {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, first);
        Some(Example {
            mode: mode_num,
            inks: cc.codes.iter().map(|c| c.0).collect(),
            width: first.size.width,
            height: first.size.height,
            frames: sprites[0].frames.len() as u32,
            fps: first.animations.first().map_or(8.0, |a| a.fps),
        })
    } else {
        None
    };
    let (start, step) = crate::basic::numbering(ctx.options, 65000)?;
    let base = match ctx.options.get("adresse") {
        Some(_) => Some(ctx.options.number("adresse", 0, 0x0400..=0xFF00)? as u16),
        None => None,
    };
    let title = format!(
        "{} - CPC mode {mode_num}",
        crate::basic::ascii_text(&ctx.project.name)
    );
    let g = program(&Params {
        family,
        base,
        start,
        step,
        data: crate::basic::data_choice(ctx.options)?,
        example,
        slots: crate::basic::slots(ctx.options)?,
        sprites: &sprites,
        title: &title,
    })?;
    let ascii = crate::native::cpc_dsk::basic_ascii(&g.text);
    let dsk = crate::native::cpc_dsk::build(&[crate::native::cpc_dsk::DskFile {
        name: "SPRITES.BAS",
        bytes: &ascii,
    }])?;
    let bas_name = format!("{}.bas", ctx.base);
    manifest.insert(
        0,
        tr!(
            "{bas_name} : Locomotive BASIC (CPC 464/664/6128), {} ; bloc de {} octets en &{:04X}–&{:04X} (MEMORY &{:04X}) ; DATA en {} ({} caractères, {} en {}).",
            match family {
                crate::basic::cpc::Family::Call =>
                    tr!("CALL &{:04X},sprite,x,y,frame", g.base.wrapping_add(3)),
                crate::basic::cpc::Family::Rsx =>
                    tr!("CALL &{:04X} installe |SPRITE ; |SPRITE,sprite,x,y,frame", g.base),
            },
            g.blob_len,
            g.base,
            g.base as usize + g.blob_len - 1,
            g.base.wrapping_sub(1),
            g.data.label(),
            g.text.len(),
            g.other_len,
            match g.data {
                crate::basic::DataFormat::Hex => t("décimal"),
                crate::basic::DataFormat::Decimal => t("hexadécimal"),
            }
        ),
    );
    manifest.push(tr!(
        "{}.dsk : disquette au format DATA contenant SPRITES.BAS (ASCII) ; RUN\"SPRITES lance le programme (cpcec le lance seul).",
        ctx.base
    ));
    if let Some((at, size)) = g.slots_at {
        manifest.push(tr!(
            "fonds : {} tampon(s) de {size} octets en &{at:04X} ; {}.",
            crate::basic::slots(ctx.options)?,
            match family {
                crate::basic::cpc::Family::Call => tr!(
                    "CALL &{:04X},fond,sprite,x,y,frame sauve le fond puis affiche, CALL &{:04X},fond le restaure",
                    g.base.wrapping_add(3),
                    g.base.wrapping_add(6)
                ),
                crate::basic::cpc::Family::Rsx => {
                    tr!("|SPRITE,fond,sprite,x,y,frame sauve le fond puis affiche, |EFFACE,fond le restaure")
                }
            }
        ));
    }
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} : premier sprite au centre, frames enchaînées ; {}.",
            if g.slots_at.is_some() {
                t("le tampon de fond 0 restaure ce que la frame précédente recouvrait")
            } else {
                t("la fenêtre #1 (CLS #1) efface la frame précédente")
            }
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: bas_name,
                bytes: ascii[..ascii.len() - 1].to_vec(),
            },
            OutputFile {
                name: format!("{}.dsk", ctx.base),
                bytes: dsk,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

/// Amstrad CPC, BASIC famille A : routine en DATA, `CALL`.
pub struct CpcBasic;

impl Exporter for CpcBasic {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "cpc-basic"
    }
    fn name(&self) -> &'static str {
        t("Amstrad CPC : programme Locomotive BASIC (routine en DATA, CALL)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme BASIC texte (.bas, CR LF) et disquette .dsk : chargeur des DATA (somme de contrôle par \
         ligne, hexadécimal ou décimal selon l'empreinte), MEMORY, puis CALL base+3,sprite,x,y,frame (x en \
         points du mode, y = ligne 0–199 depuis le haut) ; CALL base+3,tampon,sprite,x,y,frame sauve le \
         fond puis affiche, CALL base+6,tampon le restaure. Binaire Z80 relogé : préambule, cpc_draw_masked, \
         cpc_scr_addr, table des sprites et frames cpc-linear masquées. Un sprite qui sortirait de \
         l'écran n'est pas dessiné. Exemple : mode, encres, animation du premier sprite au centre. \
         Vérifié dans cpcec (sprite-verify cpc-basic, modes 0 à 2).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "cpc" && cpc::CpcMode::from_profile(mode).is_some()
    }
    fn options(&self) -> &'static [ExportOption] {
        CPC_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        cpc_basic_export(ctx, crate::basic::cpc::Family::Call)
    }
}

/// Amstrad CPC, BASIC famille B : RSX `|SPRITE`.
pub struct CpcBasicExt;

impl Exporter for CpcBasicExt {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "cpc-basic-ext"
    }
    fn name(&self) -> &'static str {
        t("Amstrad CPC : programme Locomotive BASIC avec l'extension |SPRITE (RSX)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Comme cpc-basic, mais CALL base installe la commande RSX |SPRITE (KL LOG EXT, &BCD1) : \
         |SPRITE,sprite,x,y,frame affiche la frame, |SPRITE,tampon,sprite,x,y,frame sauve le fond puis \
         affiche, |EFFACE,tampon le restaure (même binaire, même convention de paramètres).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        CpcBasic.supports(machine, mode)
    }
    fn options(&self) -> &'static [ExportOption] {
        CPC_BASIC_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        cpc_basic_export(ctx, crate::basic::cpc::Family::Rsx)
    }
}

/// SAM Coupé MODE 1 à 4 : sprite masqué (+ attributs en MODE 1/2) et CLUT.
pub struct SamLinear;

impl Exporter for SamLinear {
    fn id(&self) -> &'static str {
        "sam-linear"
    }
    fn name(&self) -> &'static str {
        t("SAM Coupé MODE 1 à 4 : sprite masqué (+ attributs en MODE 1/2) et CLUT")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "MODE 4 : par frame, lignes consécutives de largeur/2 octets, quartet fort = pixel de gauche \
         (comme l'écran MODE 4, 128 octets par ligne) ; sprite masqué : chaque octet précédé de son \
         masque (quartet F = transparent ; écran = (écran AND masque) OR donnée). MODE 1 : format \
         zx-linear masqué (masque puis graphique par octet, bit 7 = pixel de gauche, puis un attribut \
         par bloc 8×8, index CLUT = INK/PAPER + 8 × BRIGHT). MODE 2 : par octet, masque, forme, \
         attribut et octet à conserver (attributs 8×1 à +$2000). MODE 3 : 2 bits par pixel, masque \
         (11 = transparent) puis données par octet ; valeurs 1 et 2 permutées (entrées 2 et 1 de la \
         CLUT). Fichier .clut : 16 octets, valeurs CLUT (b6 G1, b5 R1, b4 B1, b3 demi-teinte, b2 G0, \
         b1 R0, b0 B0) à écrire sur les ports n×256 + &F8. Vérifié dans SimCoupe 1.2.15 \
         (sprite-verify).",
        )
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        sam_mode_status(mode)
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "sam-coupe" && sam_mode_number(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let n = sam_mode_number(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode SAM inconnu")))?;
        if n != 4 {
            return export_sam_mode(ctx, n);
        }
        let mut files = Vec::new();
        let mut manifest = Vec::new();
        let mut records = Vec::new();
        for &sref in &ctx.sprites {
            let sprite = ctx.project.sprite(sref)?;
            let masked = sprite_is_masked(ctx, sref);
            let frames = scoped_frames(ctx.project, &[sref]);
            let len =
                (sprite.size.width / 2 * sprite.size.height) as usize * if masked { 2 } else { 1 };
            let mut bytes = Vec::new();
            for f in &frames {
                bytes.extend(sam::encode_frame(f.frame, masked, ctx.mode.transparency)?);
            }
            let name = format!("{}_{}.sam4", ctx.base, sanitize(&sprite.name));
            manifest.push(tr!(
                "{name} : « {} » {}×{}, {}, {len} octets par frame",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                if masked {
                    t("masqué (masque, donnée)")
                } else {
                    t("sans masque")
                }
            ));
            records.push((name.clone(), offsets(frames.iter().map(|_| len))));
            files.push(OutputFile { name, bytes });
        }
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.clut", ctx.base),
                bytes: sam::encode_palette(&cc.codes),
            });
            manifest.push(tr!("CLUT (premier sprite) : .clut, 16 octets."));
        }
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Numéro de mode SAM (1–4) d'un identifiant de mode.
fn sam_mode_number(mode: &str) -> Option<u8> {
    match mode {
        "sw-mode1" => Some(1),
        "sw-mode2" => Some(2),
        "sw-mode3" => Some(3),
        "sw-mode4" => Some(4),
        _ => None,
    }
}

/// Statut des exports SAM selon le mode : les quatre modes sont vérifiés
/// dans SimCoupe (MODE 1–3 au jalon 5).
fn sam_mode_status(_mode: &str) -> ExportStatus {
    ExportStatus::EmulatorVerified
}

/// Encode une frame SAM MODE 1, 2 ou 3 (toujours masquée) ; renvoie aussi
/// la largeur en octets d'écran.
fn sam_encode_mode(
    f: &sprite_core::Frame,
    n: u8,
    t: Transparency,
) -> Result<(Vec<u8>, u32), FormatError> {
    let w = f.size().width;
    Ok(match n {
        1 => (sam::encode_mode1(f, t)?, w / 8),
        2 => (sam::encode_mode2(f, t)?, w / 8),
        _ => (sam::encode_mode3(f, t)?, w / 4),
    })
}

/// Export `sam-linear` des MODE 1 à 3.
fn export_sam_mode(ctx: &ExportContext<'_>, n: u8) -> Result<ExportOutput, FormatError> {
    let mut files = Vec::new();
    let mut manifest = Vec::new();
    let mut records = Vec::new();
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let frames = scoped_frames(ctx.project, &[sref]);
        let mut bytes = Vec::new();
        let mut sizes = Vec::new();
        for f in &frames {
            let (b, _) = sam_encode_mode(f.frame, n, ctx.mode.transparency)?;
            sizes.push(b.len());
            bytes.extend(b);
        }
        let name = format!("{}_{}.sam{n}", ctx.base, sanitize(&sprite.name));
        manifest.push(tr!(
            "{name} : « {} » {}×{}, MODE {n}, {} octets par frame",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            sizes.first().copied().unwrap_or(0)
        ));
        records.push((name.clone(), offsets(sizes)));
        files.push(OutputFile { name, bytes });
    }
    if let Some(sprite) = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        files.push(OutputFile {
            name: format!("{}.clut", ctx.base),
            bytes: sam::encode_palette(&cc.codes),
        });
        manifest.push(tr!("CLUT (premier sprite) : .clut, 16 octets."));
    }
    Ok(ExportOutput {
        files,
        manifest,
        records,
    })
}

/// Routine Z80 SAM Coupé + données + programme d'exemple `.sbt`.
pub struct SamAsm;

impl Exporter for SamAsm {
    fn id(&self) -> &'static str {
        "sam-asm"
    }
    fn name(&self) -> &'static str {
        t("SAM Coupé : routine Z80 d'affichage masqué MODE 1 à 4 (sjasmplus) + exemple .sbt")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "sam_draw.asm : routines sam_draw_masked (IX = données sam-linear masquées d'une frame, B = hauteur, \
         C = largeur en octets, HL = adresse dans l'écran mappé en &0000 ; ligne suivante +128) et \
         sam_scr_addr (D = ligne, E = octet → HL = D×128 + E). Détruisent AF, BC, DE, HL, IX. exemple.asm : \
         CLUT, écran MODE 4 en page 4, affichage de la première frame, fichier exemple.sbt (chargé en &8000 \
         et lancé par SimCoupe/SAMDOS). MODE 1 : routine zx_draw_masked (écran en &4000, disposition du \
         Spectrum) ; MODE 2 : sam_mode2_draw (bitmap en &0000, attributs 8×1 en &2000) ; MODE 3 : \
         sam_draw_masked. Vérifié dans SimCoupe 1.2.15.",
        )
    }
    fn status_for(&self, _machine: &str, mode: &str) -> ExportStatus {
        sam_mode_status(mode)
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "sam-coupe" && sam_mode_number(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let f = scoped_frames(ctx.project, &ctx.sprites)
            .into_iter()
            .next()
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
        let n = sam_mode_number(ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("mode SAM inconnu")))?;
        if n != 4 {
            let (data, width_bytes) = sam_encode_mode(f.frame, n, ctx.mode.transparency)?;
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
            let (dn, pn) = (format!("{}.sam{n}", ctx.base), format!("{}.clut", ctx.base));
            let program = crate::asm::sam_mode_example_sbt(&crate::asm::SamModeExample {
                mode: n,
                data: &dn,
                palette: &pn,
                sbt: "exemple.sbt",
                fill: 0x00,
                fill_attr: 0x07,
                width_bytes: width_bytes as u8,
                height: f.frame.size().height.min(192) as u8,
                positions: &[(40, 4)],
            });
            let routine = match n {
                1 => crate::asm::ZX_DRAW_MASKED,
                2 => crate::asm::SAM_MODE2_DRAW,
                _ => crate::asm::SAM_DRAW_MASKED,
            };
            return Ok(ExportOutput {
                files: vec![
                    OutputFile {
                        name: "sam_draw.asm".into(),
                        bytes: routine.as_bytes().to_vec(),
                    },
                    OutputFile {
                        name: dn,
                        bytes: data,
                    },
                    OutputFile {
                        name: pn,
                        bytes: sam::encode_palette(&cc.codes),
                    },
                    OutputFile {
                        name: "exemple.asm".into(),
                        bytes: program.into_bytes(),
                    },
                ],
                manifest: vec![tr!(
                    "exemple.asm (MODE {n}) : « {} », frame {}, ligne 40, octet 4.",
                    f.sprite.name,
                    f.frame_index
                )],
                records: Vec::new(),
            });
        }
        let data = sam::encode_frame(f.frame, true, ctx.mode.transparency)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        let (dn, pn) = (format!("{}.sam4", ctx.base), format!("{}.clut", ctx.base));
        let size = f.frame.size();
        let program = crate::asm::sam_example_sbt(
            &dn,
            &pn,
            "exemple.sbt",
            0x00,
            (size.width / 2) as u8,
            size.height as u8,
            &[(40, 20)],
        );
        Ok(ExportOutput {
            files: vec![
                OutputFile {
                    name: "sam_draw.asm".into(),
                    bytes: crate::asm::SAM_DRAW_MASKED.as_bytes().to_vec(),
                },
                OutputFile {
                    name: dn,
                    bytes: data,
                },
                OutputFile {
                    name: pn,
                    bytes: sam::encode_palette(&cc.codes),
                },
                OutputFile {
                    name: "exemple.asm".into(),
                    bytes: program.into_bytes(),
                },
            ],
            manifest: vec![tr!(
                "exemple.asm : « {} », frame {}, en ligne 40, octet 20.",
                f.sprite.name,
                f.frame_index
            )],
            records: Vec::new(),
        })
    }
}

// ---------------------------------------------------------------------------
// MSX2
// ---------------------------------------------------------------------------

/// Sprites MSX2 mode 2 : motifs, table de couleurs, palette.
pub struct Msx2Sprites;

impl Exporter for Msx2Sprites {
    fn id(&self) -> &'static str {
        "msx2-sprites"
    }
    fn name(&self) -> &'static str {
        t("MSX2 : sprites mode 2 (motifs, couleurs par ligne, palette V9938)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Fichier .pat : motifs comme le TMS9918 (8 ou 32 octets, blocs HG, BG, HD, BD). Fichier .col : \
         16 octets par sprite, un par ligne, bits 3–0 = code couleur (EC, CC, IC à 0), à placer dans la \
         table de couleurs des sprites (512 octets avant la table d'attributs). Fichier .pal : 16 entrées \
         × 2 octets (0RRR0BBB, 00000GGG) à envoyer sur le port #9A après R#16 = 0. Code 0 transparent \
         (TP de R#8 à 0). Limite : 8 sprites par ligne. Mode composé (hw-composite) : un motif et 16 octets \
         de couleur par plan, plan de devant d'abord, bit 6 (CC) posé sur les plans combinés par OU. Scènes \
         à placements combinés par OU ou à sprites composés : fichier <base>-sceneK.col, table de couleurs \
         des plans de la scène avec le bit CC posé. MSX2, MSX2+ et turbo R (mêmes sprites sur V9938 et V9958). \
         Vérifié dans msxec et openMSX 19.1 (C-BIOS MSX2, C-BIOS MSX2+, Panasonic FS-A1GT), mode \
         composé compris.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        is_msx2_family(machine) && matches!(mode, "hw-sprite-m2" | "hw-composite")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let mut out = if ctx.mode.composition.is_some() {
            msx2_composite_sprites(ctx)?
        } else {
            msx2_simple_sprites(ctx)?
        };
        msx2_scene_tables(ctx, &mut out)?;
        Ok(out)
    }
}

/// `msx2-sprites` en mode `hw-sprite-m2` : un motif et 16 octets de couleur
/// (CC à 0) par frame, palette du premier sprite.
fn msx2_simple_sprites(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let (mut pat, mut col) = (Vec::new(), Vec::new());
    let mut manifest = Vec::new();
    let mut sizes = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let p = msx2::encode_pattern(f.frame)?;
        sizes.push(p.len());
        manifest.push(tr!(
            "  sprite #{i:<3} {:<32} motif {:>3}, couleurs à l'offset {}",
            f.label(),
            pat.len() / 8,
            col.len()
        ));
        pat.extend(p);
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite);
        col.extend(msx2::encode_colors(f.frame, &cc.codes)?);
    }
    let mut files = vec![
        OutputFile {
            name: format!("{}.pat", ctx.base),
            bytes: pat,
        },
        OutputFile {
            name: format!("{}.col", ctx.base),
            bytes: col,
        },
    ];
    if let Some(sprite) = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let pal = msx2::encode_palette(&cc.codes);
        manifest.push(tr!(
            "Palette (premier sprite) : .pal, {} entrée(s), {} octets.",
            cc.codes.len(),
            pal.len()
        ));
        files.push(OutputFile {
            name: format!("{}.pal", ctx.base),
            bytes: pal,
        });
    }
    let records = vec![
        (format!("{}.pat", ctx.base), offsets(sizes)),
        (
            format!("{}.col", ctx.base),
            offsets(frames.iter().map(|_| 16)),
        ),
    ];
    Ok(ExportOutput {
        files,
        manifest,
        records,
    })
}

/// Table de couleurs d'un plan du mode composé V9938 : 16 octets (un par
/// ligne : bit 6 CC, bits 3–0 code ; EC et IC à 0), lignes 8 à 15 à 0 en
/// 8×8 (non lues par le VDP).
fn v9938_colour_table(layer: &sprite_hardware::compose::LayerFrame) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (o, a) in out.iter_mut().zip(&layer.line_attrs) {
        *o = *a;
    }
    out
}

/// `msx2-sprites` en mode composé (`hw-composite` des MSX2, MSX2+ et turbo
/// R, ADR-057) : chaque frame est décomposée par
/// `sprite_hardware::compose::decompose` ; pour chaque plan, du plan de devant
/// à celui de derrière, le motif est encodé par [`msx2::encode_pattern`]
/// (comme un sprite simple) et sa table de couleurs (16 octets) donne le code
/// de chaque ligne avec le **bit 6 (CC) posé** sur les plans combinés par OU
/// (tous sauf le premier). La couche de rang `r` est destinée au plan de
/// sprite `n + r` : le plus petit numéro est devant, et un plan à CC = 1 se
/// combine avec le plan à CC = 0 de numéro inférieur le plus proche (MSX2
/// Technical Handbook, ch. 4, § 5.3.2). Fichiers : `.pat` (motifs, frame
/// après frame, plans consécutifs), `.col` (16 octets par plan, même ordre),
/// `.pal` (palette du premier sprite).
fn msx2_composite_sprites(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use sprite_core::V9938Combine;
    use sprite_hardware::compose::{V9938_CC, effective_stack, layer_label, v9938_technique};
    let Some(rule) = ctx.mode.composition else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de sprites composés",
            ctx.mode.id
        )));
    };
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let (mut pat, mut col) = (Vec::new(), Vec::new());
    let (mut pat_sizes, mut col_sizes) = (Vec::new(), Vec::new());
    // Grille × couches (ADR-075) : le texte d'avant la grille est gardé tel
    // quel quand aucun sprite n'est plus grand qu'un sprite matériel.
    let mut any_grid = false;
    for &sref in &ctx.sprites {
        any_grid |= rule.is_multi_tile(ctx.project.sprite(sref)?.size);
    }
    let mut manifest = vec![if any_grid {
        tr!(
            "Mode composé : chaque frame donne, pour chaque sprite matériel (plan d'un sprite de 8×8 ou 16×16, ou tuile occupée d'un plan en grille × couches), dans l'ordre des numéros, un motif dans .pat et 16 octets de couleur dans .col ; bit 6 (CC) posé sur les plans combinés par OU, EC et IC à 0."
        )
    } else {
        tr!(
            "Mode composé : chaque frame donne, pour chaque plan (du plan de devant, plus petit numéro de sprite, à celui de derrière), un motif dans .pat et 16 octets de couleur dans .col ; bit 6 (CC) posé sur les plans combinés par OU, EC et IC à 0."
        )
    }];
    for (i, f) in frames.iter().enumerate() {
        let layers = decompose_scoped(ctx, f)?;
        let (p0, c0) = (pat.len(), col.len());
        let mut numbers = Vec::with_capacity(layers.len());
        for l in &layers {
            numbers.push((pat.len() / 8).to_string());
            pat.extend(msx2::encode_pattern(&l.frame)?);
            col.extend(v9938_colour_table(l));
        }
        manifest.push(if any_grid {
            tr!(
                "  frame #{i:<3} {:<32} motifs des sprites matériels (dans l'ordre des numéros) : {} ; couleurs à l'offset {c0}",
                f.label(),
                numbers.join(", ")
            )
        } else {
            tr!(
                "  frame #{i:<3} {:<32} motifs des plans (devant d'abord) : {} ; couleurs à l'offset {c0}",
                f.label(),
                numbers.join(", ")
            )
        });
        pat_sizes.push(pat.len() - p0);
        col_sizes.push(col.len() - c0);
    }
    if pat.len() > 2048 {
        manifest.push(tr!(
            "attention : {} octets de motifs, la table des générateurs de sprites n'en contient que 2048 (256 motifs 8×8 ou 64 motifs 16×16) : charger les frames par parties",
            pat.len()
        ));
    }
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = effective_stack(rule, sprite);
        if rule.is_multi_tile(sprite.size) {
            manifest.extend(v9938_grid_manifest(rule, sprite, &stack));
            continue;
        }
        let n = stack.len();
        let technique = match v9938_technique(&stack) {
            V9938Combine::Overlay => t("superposition (CC = 0 sur tous les plans)"),
            V9938Combine::OrCode(_) => {
                t("OU à codes fixes (plan de base CC = 0, plans suivants CC = 1)")
            }
            V9938Combine::OrFree => {
                t("OU à codes choisis ligne par ligne (plan de base CC = 0, plans suivants CC = 1)")
            }
        };
        manifest.push(tr!(
            "sprite « {} » : {n} plan(s) = plans de sprites n à n+{} (n = premier plan utilisé, 0 à {}) ; {technique}.",
            sprite.name,
            n.saturating_sub(1),
            32usize.saturating_sub(n)
        ));
        for (r, layer) in stack.layers.iter().enumerate() {
            let cc = if v9938_technique(&stack).is_or() && r > 0 {
                V9938_CC
            } else {
                0
            };
            manifest.push(tr!(
                "  couche {r} → plan n+{r} : {} ; CC = {}",
                layer_label(layer.kind, &layer.name),
                u8::from(cc != 0)
            ));
        }
        manifest.push(tr!(
            "  table d'attributs (4 octets par plan) : octet 0 = Y − 1, octet 1 = X, octet 2 = numéro de motif du plan dans la frame ; même Y et même X pour tous les plans de l'objet ; un objet de {n} plan(s) occupe {n} des 8 sprites de chacune de ses lignes (plans à CC = 1 compris)."
        ));
    }
    let mut files = vec![
        OutputFile {
            name: format!("{}.pat", ctx.base),
            bytes: pat,
        },
        OutputFile {
            name: format!("{}.col", ctx.base),
            bytes: col,
        },
    ];
    if let Some(sprite) = ctx
        .sprites
        .first()
        .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        files.push(OutputFile {
            name: format!("{}.pal", ctx.base),
            bytes: msx2::encode_palette(&cc.codes),
        });
        manifest.push(tr!(
            "Palette (premier sprite) : .pal, {} entrée(s) ; l'image composée est en codes de couleur : un OU de codes désigne l'entrée de palette de même numéro.",
            cc.codes.len()
        ));
    }
    Ok(ExportOutput {
        records: vec![
            (format!("{}.pat", ctx.base), offsets(pat_sizes)),
            (format!("{}.col", ctx.base), offsets(col_sizes)),
        ],
        files,
        manifest,
    })
}

/// Technique d'une pile V9938, pour les manifestes.
fn v9938_technique_text(stack: &sprite_core::LayerStack) -> &'static str {
    use sprite_core::V9938Combine;
    match sprite_hardware::compose::v9938_technique(stack) {
        V9938Combine::Overlay => t("superposition (CC = 0 sur tous les plans)"),
        V9938Combine::OrCode(_) => {
            t("OU à codes fixes (plan de base CC = 0, plans suivants CC = 1)")
        }
        V9938Combine::OrFree => {
            t("OU à codes choisis ligne par ligne (plan de base CC = 0, plans suivants CC = 1)")
        }
    }
}

/// Manifeste `msx2-sprites` d'un sprite composé en **grille × couches**
/// (image plus grande qu'un sprite matériel, ADR-075) : un sprite matériel
/// par tuile occupée, dans l'ordre des numéros (`compose::grid_sprites` :
/// case par case, plan de base puis plans en OU de la case), avec sa tuile,
/// son décalage et son bit CC ; sprites par rangée (8 au plus par ligne) ;
/// écriture de la table d'attributs tuile par tuile, avec les pièges de
/// coordonnées du sprite mode 2 (Y − 1, Y = 216 qui termine la table, X sur
/// 8 bits, EC par ligne).
fn v9938_grid_manifest(
    rule: sprite_hardware::model::CompositionRule,
    sprite: &sprite_core::Sprite,
    stack: &sprite_core::LayerStack,
) -> Vec<String> {
    use sprite_hardware::compose::{grid_cells, grid_row_counts, grid_sprites, layer_label};
    let tile = rule.grid_tile(sprite.size).unwrap_or(sprite.size);
    let (cols, rows) = grid_cells(tile, sprite.size);
    let sprites = grid_sprites(rule, stack, sprite);
    let k = sprites.len();
    let or = sprite_hardware::compose::v9938_technique(stack).is_or();
    let mut out = vec![tr!(
        "sprite « {} » : grille × couches de {cols}×{rows} tuiles de {}×{} ({}×{} pixels), {k} tuile(s) occupée(s) = sprites matériels n à n+{} (n = premier sprite utilisé, 0 à {}) ; {} ; chaque frame = {k} motif(s) et {k} table(s) de couleurs consécutifs, dans l'ordre des numéros : case par case (ligne par ligne), plan de base puis plans suivants de la case, chaque tuile avec sa propre table de couleurs par ligne.",
        sprite.name,
        tile.width,
        tile.height,
        sprite.size.width,
        sprite.size.height,
        k.saturating_sub(1),
        32usize.saturating_sub(k),
        v9938_technique_text(stack)
    )];
    for (i, g) in sprites.iter().enumerate() {
        let Some(layer) = stack.layers.get(g.rank) else {
            continue;
        };
        out.push(tr!(
            "  sprite n+{i} : couche {} « {} », tuile ({}, {}) → X + {}, Y + {} (doublés avec l'agrandissement) ; CC = {}",
            g.rank,
            layer_label(layer.kind, &layer.name),
            g.col,
            g.row,
            u32::from(g.col) * tile.width,
            u32::from(g.row) * tile.height,
            u8::from(or && g.rank > 0)
        ));
    }
    let counts: Vec<String> = grid_row_counts(rule, sprite.size, &sprites)
        .iter()
        .enumerate()
        .map(|(r, n)| tr!("rangée {r} : {n}"))
        .collect();
    out.push(tr!(
        "  sprites matériels par rangée de tuiles ({} au plus sur une ligne, plans à CC = 1 et sprites des autres objets compris) : {}",
        rule.per_line().unwrap_or(8),
        counts.join(", ")
    ));
    out.push(tr!(
        "  table d'attributs (4 octets par sprite), pour le sprite n+i : octet 0 = (Y + décalage Y − 1) modulo 256, jamais 216 (&D8, qui arrête la lecture de la table en sprite mode 2 : écrire 217, sprite caché sous les 212 lignes, pour une tuile qui y tomberait ; 208 est une valeur ordinaire) ; octet 1 = X + décalage X sur 8 bits (une tuile au-delà de 255 est à cacher par Y = 217 ; le décalage EC se pose ligne par ligne dans la table de couleurs, non géré) ; octet 2 = numéro de motif du sprite dans la frame ; table de couleurs : les 16 octets du sprite n+i, à l'adresse de la table + 16·(n+i) ; taille ({}×{}) et agrandissement globaux (R#1).",
        tile.width,
        tile.height
    ));
    out
}

/// Plan d'un placement de scène MSX2 : table de couleurs de 16 octets (bit
/// CC compris) et décalage `(dx, dy)` en pixels du sprite matériel par
/// rapport au placement (`(0, 0)` hors grille).
type Msx2PlacedPlane = ([u8; 16], (i32, i32));

/// Plans d'un placement de scène dans l'export `msx2-sprites` : pour chaque
/// sprite matériel, dans l'ordre des numéros, table de couleurs (16 octets,
/// bit CC compris) et décalage dans l'image. Sprite simple : un plan, CC = 1 si le placement est combiné ;
/// sprite composé : ses plans décomposés, CC du plan de base posé si le
/// placement est combiné.
fn msx2_placement_planes(
    ctx: &ExportContext<'_>,
    sprite: &sprite_core::Sprite,
    sref: SpriteRef,
    pl: &sprite_core::Placement,
) -> Result<Vec<Msx2PlacedPlane>, FormatError> {
    use sprite_hardware::compose::V9938_CC;
    let frame = sprite
        .animations
        .get(pl.anim)
        .and_then(|a| a.frames.get(pl.frame))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "sprite « {} » : frame {}/{} inexistante",
                sprite.name,
                pl.anim + 1,
                pl.frame + 1
            ))
        })?;
    let cc = if pl.combine { V9938_CC } else { 0 };
    if ctx.mode.composition.is_some() {
        let f = ScopedFrame {
            sprite_ref: sref,
            sprite,
            anim: pl.anim,
            frame_index: pl.frame,
            frame,
        };
        let layers = decompose_scoped(ctx, &f)?;
        // Placement combiné : bit CC sur le plan de base ; en grille ×
        // couches (ADR-075), sur la tuile du plan de base de chaque case.
        Ok(layers
            .iter()
            .map(|l| {
                let mut t = v9938_colour_table(l);
                if l.rank == 0 {
                    for b in &mut t {
                        *b |= cc;
                    }
                }
                (t, (l.offset.x, l.offset.y))
            })
            .collect())
    } else {
        let codes = ColorContext::for_sprite(ctx.mode, ctx.project, sprite).codes;
        let mut t = msx2::encode_colors(frame, &codes)?;
        for b in &mut t {
            *b |= cc;
        }
        Ok(vec![(t, (0, 0))])
    }
}

/// Tables de couleurs des scènes pour `msx2-sprites` (ADR-057) : pour chaque
/// scène qui combine des sprites par OU (case « OU » d'un placement) ou qui
/// place un sprite composé de plusieurs plans, un fichier
/// `<base>-scene<k>.col` (k = numéro de scène à partir de 1) donne la table
/// de couleurs des plans de la scène **dans l'ordre des plans matériels**
/// (premier placement d'abord, plans d'un sprite composé consécutifs), 16 octets
/// par plan, **bit 6 (CC) posé** sur les plans combinés ; le manifeste donne
/// pour chaque plan le placement, le numéro de motif (dans le `.pat` de
/// l'export, si la frame en fait partie) et la position. Les scènes sans OU
/// ni sprite composé n'ont pas de fichier.
fn msx2_scene_tables(ctx: &ExportContext<'_>, out: &mut ExportOutput) -> Result<(), FormatError> {
    let composite = ctx.mode.composition;
    // Premier numéro de motif de chaque frame exportée.
    let mut first_pattern = Vec::new();
    let mut next = 0usize;
    // Sprites matériels d'un sprite (tuiles occupées d'une grille × couches,
    // ADR-075 ; sinon plans) et blocs de 8 octets d'un motif.
    let hardware = |sprite: &sprite_core::Sprite| -> (usize, usize) {
        let side = sprite_hardware::validate::hardware_sprite_size(ctx.mode, sprite.size).width;
        let count = composite.map_or(1, |rule| {
            if rule.is_multi_tile(sprite.size) {
                sprite_hardware::compose::channels(ctx.mode, sprite)
            } else {
                sprite_hardware::compose::effective_stack(rule, sprite).len()
            }
        });
        (count, (side as usize / 8).pow(2))
    };
    for f in scoped_frames(ctx.project, &ctx.sprites) {
        let (planes, blocks) = hardware(f.sprite);
        first_pattern.push(((f.sprite.id, f.anim, f.frame_index), next));
        next += planes * blocks;
    }
    for (k, sc) in ctx.project.scenes.iter().enumerate() {
        let placed: Vec<_> = sc
            .placements
            .iter()
            .filter_map(|pl| {
                ctx.project
                    .sprite_by_id(pl.sprite)
                    .map(|(sref, s)| (pl, sref, s))
            })
            .collect();
        let needs = placed
            .iter()
            .any(|(pl, _, s)| pl.combine || (composite.is_some() && hardware(s).0 > 1));
        if !needs {
            continue;
        }
        let name = format!("{}-scene{}.col", ctx.base, k + 1);
        let mut bytes = Vec::new();
        out.manifest.push(tr!(
            "scène « {} » : {name}, table de couleurs de ses plans dans l'ordre des plans matériels (16 octets par plan, bit 6 CC posé sur les plans combinés) ; attributs : octet 0 = Y − 1, octet 1 = X, octet 2 = motif.",
            sc.name
        ));
        for (k, (pl, sref, sprite)) in placed.iter().enumerate() {
            // Placements numérotés à partir de 1, comme dans la fenêtre des
            // scènes et les diagnostics ; plans à partir de 0, comme le VDP.
            let i = k + 1;
            let planes = msx2_placement_planes(ctx, sprite, *sref, pl)?;
            let base = first_pattern
                .iter()
                .find(|(key, _)| *key == (sprite.id, pl.anim, pl.frame))
                .map(|(_, n)| *n);
            let blocks = hardware(sprite).1;
            for (r, (table, (dx, dy))) in planes.iter().enumerate() {
                let plane = bytes.len() / 16;
                let pattern = base.map_or_else(
                    || t("frame hors de l'export").to_owned(),
                    |b| (b + r * blocks).to_string(),
                );
                out.manifest.push(tr!(
                    "  plan {plane} : placement {i} (« {} », animation {}, frame {}), motif {pattern}, X = {}, Y = {}, CC = {}",
                    sprite.name,
                    pl.anim,
                    pl.frame,
                    pl.at.x + dx,
                    pl.at.y + dy,
                    u8::from(table.iter().any(|b| b & sprite_hardware::compose::V9938_CC != 0))
                ));
                bytes.extend_from_slice(table);
            }
        }
        if bytes.len() > 32 * 16 {
            out.manifest.push(tr!(
                "  attention : {} plans, le VDP n'en a que 32",
                bytes.len() / 16
            ));
        }
        out.files.push(OutputFile { name, bytes });
    }
    Ok(())
}

/// `msx2-rom` en mode composé : les plans de chaque frame sont placés à la
/// même position, plan de devant d'abord (numéros consécutifs), en rangées
/// d'au plus 8 plans ([`composite_rom_layout`]) pour respecter la limite de
/// 8 sprites par ligne ; la table de couleurs copiée en VRAM est celle des
/// plans placés (bit CC compris), dans le même ordre. Données identiques à
/// `msx2-sprites`.
fn msx2_composite_rom(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut decomposed = Vec::with_capacity(frames.len());
    for f in &frames {
        decomposed.push(decompose_scoped(ctx, f)?);
    }
    // Grille × couches (ADR-075) : disposition par profil de lignes.
    if let Some(rule) = ctx.mode.composition
        && frames.iter().any(|f| rule.is_multi_tile(f.sprite.size))
    {
        return msx2_grid_rom(ctx, &frames, &decomposed);
    }
    let size = frames.first().map_or(16, |f| f.frame.size().width);
    let planes: Vec<usize> = decomposed.iter().map(Vec::len).collect();
    let layout = composite_rom_layout(&planes, size, 8);
    let (mut pat, mut col, mut placed) = (Vec::new(), Vec::new(), Vec::new());
    for (layers, &(x, y)) in decomposed.iter().zip(&layout) {
        for l in layers {
            placed.push((x, y, (pat.len() / 8) as u8));
            pat.extend(msx2::encode_pattern(&l.frame)?);
            col.extend(v9938_colour_table(l));
        }
    }
    let cc = frames
        .first()
        .map(|f| ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite))
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (pn, cn, paln) = (
        format!("{}.pat", ctx.base),
        format!("{}.col", ctx.base),
        format!("{}.pal", ctx.base),
    );
    // R1 suit la taille des plans (bit SI : 16×16 ou 8×8).
    let program =
        crate::asm::msx2_example_rom_sized(&pn, &cn, &paln, "exemple.rom", 1, size == 16, &placed);
    let shown = layout.len();
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: pn,
                bytes: pat,
            },
            OutputFile {
                name: cn,
                bytes: col,
            },
            OutputFile {
                name: paln,
                bytes: msx2::encode_palette(&cc.codes),
            },
            OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            },
        ],
        manifest: vec![tr!(
            "exemple.asm : {shown} objet(s) composé(s) affiché(s), {} plan(s) ; plans d'un objet à la même position (plan de devant d'abord, bit CC posé sur les plans combinés par OU), au plus 8 plans par rangée (8 sprites par ligne).",
            placed.len()
        )],
        records: Vec::new(),
    })
}

/// `msx2-rom` en **grille × couches** (ADR-075) : les sprites matériels de
/// chaque frame (tuiles occupées, dans l'ordre des numéros, données de
/// `msx2-sprites`, chacune avec sa table de couleurs) sont placés à la
/// position de l'objet plus leur décalage, les objets étant disposés par
/// [`grid_rom_layout`] (8 sprites par ligne au plus, 32 en tout, 192 lignes :
/// aucune tuile n'a l'octet Y 216). Taille des sprites (R#1) : celle des
/// tuiles.
fn msx2_grid_rom(
    ctx: &ExportContext<'_>,
    frames: &[ScopedFrame<'_>],
    decomposed: &[Vec<sprite_hardware::compose::LayerFrame>],
) -> Result<ExportOutput, FormatError> {
    let tile = frames.first().map_or(sprite_core::Size::new(16, 16), |f| {
        sprite_hardware::validate::hardware_sprite_size(ctx.mode, f.sprite.size)
    });
    let objects: Vec<(u32, Vec<usize>, usize)> = frames
        .iter()
        .zip(decomposed)
        .map(|(f, layers)| {
            let size = f.sprite.size;
            let mut rows = vec![0usize; size.height as usize];
            for l in layers {
                let y0 = l.offset.y.max(0) as usize;
                for n in rows.iter_mut().skip(y0).take(tile.height as usize) {
                    *n += 1;
                }
            }
            (size.width, rows, layers.len())
        })
        .collect();
    let layout = grid_rom_layout(&objects, 8);
    let (mut pat, mut col, mut placed) = (Vec::new(), Vec::new(), Vec::new());
    for (layers, &(x, y)) in decomposed.iter().zip(&layout) {
        for l in layers {
            placed.push((
                x.saturating_add(l.offset.x.clamp(0, 255) as u8),
                y.saturating_add(l.offset.y.clamp(0, 255) as u8),
                (pat.len() / 8) as u8,
            ));
            pat.extend(msx2::encode_pattern(&l.frame)?);
            col.extend(v9938_colour_table(l));
        }
    }
    let cc = frames
        .first()
        .map(|f| ColorContext::for_sprite(ctx.mode, ctx.project, f.sprite))
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let (pn, cn, paln) = (
        format!("{}.pat", ctx.base),
        format!("{}.col", ctx.base),
        format!("{}.pal", ctx.base),
    );
    let program = crate::asm::msx2_example_rom_sized(
        &pn,
        &cn,
        &paln,
        "exemple.rom",
        1,
        tile.width == 16,
        &placed,
    );
    let shown = layout.len();
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: pn,
                bytes: pat,
            },
            OutputFile {
                name: cn,
                bytes: col,
            },
            OutputFile {
                name: paln,
                bytes: msx2::encode_palette(&cc.codes),
            },
            OutputFile {
                name: "exemple.asm".into(),
                bytes: program.into_bytes(),
            },
        ],
        manifest: vec![tr!(
            "exemple.asm : {shown} objet(s) composé(s) affiché(s) en grille × couches, {} sprite(s) matériel(s) (tuiles de {}×{}, chacune avec sa table de couleurs, bit CC compris) ; chaque tuile à la position de l'objet + son décalage, au plus 8 sprites par ligne et 32 en tout.",
            placed.len(),
            tile.width,
            tile.height
        )],
        records: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// CPC Plus
// ---------------------------------------------------------------------------

/// Sprites ASIC du CPC Plus.
pub struct CpcPlusAsic;

impl Exporter for CpcPlusAsic {
    fn id(&self) -> &'static str {
        "cpcplus-asic"
    }
    fn name(&self) -> &'static str {
        t("CPC Plus : sprites ASIC (256 octets) et palette des sprites")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Fichier .asp : 256 octets par frame, un pixel par octet (quartet bas), 16 octets par ligne, à \
         copier en &4000 + &100·n (ASIC déverrouillé, registres connectés par RMR2). Fichier .pal : couleurs \
         des sprites 1 à 15, 2 octets chacune (RRRRBBBB puis 0000GGGG), à écrire à partir de &6422. \
         Registre d'agrandissement (&6004 + 8·n) indiqué ci-dessous, à écrire en dernier.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "cpc-plus"
            && sprite_hardware::profiles::cpcplus::magnification_register(mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if sprite_hardware::profiles::cpcplus::is_composite_mode(ctx.mode.id) {
            return cpcplus_tiles(ctx).map(|t| t.output);
        }
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::new();
        for f in &frames {
            bytes.extend(cpcplus::encode_sprite(f.frame)?);
        }
        let mut manifest = frame_index_lines(&frames, |_| cpcplus::SPRITE_BYTES);
        if let Some(mag) = sprite_hardware::profiles::cpcplus::magnification_register(ctx.mode.id) {
            manifest.push(tr!(
                "Registre d'agrandissement : &{mag:02X} (X et Y codés sur 2 bits)."
            ));
        }
        let mut files = vec![OutputFile {
            name: format!("{}.asp", ctx.base),
            bytes,
        }];
        if let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
        {
            let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
            files.push(OutputFile {
                name: format!("{}.pal", ctx.base),
                bytes: cpcplus::encode_palette(&cc.codes),
            });
            manifest.extend(palette_lines(ctx, ctx.sprites[0]));
        }
        let records = vec![(
            format!("{}.asp", ctx.base),
            offsets(frames.iter().map(|_| cpcplus::SPRITE_BYTES)),
        )];
        Ok(ExportOutput {
            files,
            manifest,
            records,
        })
    }
}

/// Export `cpcplus-asic` d'un mode de méta-sprites, avec les tuiles de la
/// première frame (reprises par `cpcplus-cpr`).
struct CpcTiles {
    output: ExportOutput,
    /// Décalages des tuiles de la première frame exportée : X en pixels du
    /// mode 2, Y en lignes (dans l'ordre des sprites n, n + 1…).
    first: Vec<(u32, u32)>,
}

/// `cpcplus-asic` en mode méta-sprite (ADR-060) : chaque frame est
/// décomposée par `sprite_hardware::compose::decompose` en tuiles 16×16
/// (tuiles vides omises), chacune encodée par [`cpcplus::encode_sprite`]
/// (256 octets, un pixel par octet) dans l'ordre de la pile : la tuile `r`
/// d'une frame va dans le sprite `n + r` (`&4000 + &100·(n + r)`), sa
/// position est celle de l'objet plus `16·agrandissement·colonne` pixels du
/// mode 2 en X et `16·rangée` lignes en Y ([Arnold V Specs Revised],
/// `&6000 + 8·n`). Les frames se suivent dans le `.asp`, chacune de
/// `256 × tuiles` octets.
///
/// # Erreurs
/// Frame non représentable (pixels dans une case sans tuile, plus de
/// 16 tuiles…), mode qui n'est pas un mode de méta-sprites.
fn cpcplus_tiles(ctx: &ExportContext<'_>) -> Result<CpcTiles, FormatError> {
    use sprite_hardware::compose::{effective_stack, layer_label, stack_tiles};
    let (Some(rule), Some(xm), Some(mag)) = (
        ctx.mode.composition,
        sprite_hardware::profiles::cpcplus::x_magnification(ctx.mode.id),
        sprite_hardware::profiles::cpcplus::magnification_register(ctx.mode.id),
    ) else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de méta-sprites",
            ctx.mode.id
        )));
    };
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut bytes = Vec::new();
    let mut sizes = Vec::with_capacity(frames.len());
    let mut first = None;
    for f in &frames {
        let layers = decompose_scoped(ctx, f)?;
        for l in &layers {
            bytes.extend(cpcplus::encode_sprite(&l.frame)?);
        }
        first.get_or_insert_with(|| {
            layers
                .iter()
                .map(|l| (l.offset.x.max(0) as u32 * xm, l.offset.y.max(0) as u32))
                .collect::<Vec<_>>()
        });
        sizes.push(layers.len() * cpcplus::SPRITE_BYTES);
    }
    let mut manifest = vec![tr!(
        "Méta-sprites : chaque frame est découpée en tuiles 16×16 (tuiles vides omises) ; une tuile = 256 octets et un sprite de l'ASIC (16 au plus). La tuile r d'une frame va en &4000 + &100·(n + r) ; position du sprite n + r = position de l'objet + décalage ci-dessous (X en pixels du mode 2, Y en lignes) ; même registre d'agrandissement &{mag:02X} pour toutes les tuiles. Priorité : le sprite de plus petit numéro est devant."
    )];
    let mut offset = 0;
    for (i, (f, n)) in frames.iter().zip(&sizes).enumerate() {
        manifest.push(tr!(
            "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets ({} tuile(s))",
            f.label(),
            n / cpcplus::SPRITE_BYTES
        ));
        offset += n;
    }
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let stack = effective_stack(rule, sprite);
        manifest.push(tr!(
            "sprite « {} » ({}×{}) : {} tuile(s) = {} sprite(s) consécutifs de l'ASIC",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            stack.len(),
            stack.len()
        ));
        for (r, (layer, (c, row))) in stack.layers.iter().zip(stack_tiles(&stack)).enumerate() {
            manifest.push(tr!(
                "  tuile {r} → sprite n+{r} : {} ; X + {} pixels du mode 2, Y + {} lignes",
                layer_label(layer.kind, &layer.name),
                16 * xm * u32::from(c),
                16 * u32::from(row)
            ));
        }
    }
    manifest.push(tr!(
        "Registre d'agrandissement : &{mag:02X} (X et Y codés sur 2 bits)."
    ));
    let asp = format!("{}.asp", ctx.base);
    let mut files = vec![OutputFile {
        name: asp.clone(),
        bytes,
    }];
    if let Some(&sref) = ctx.sprites.first() {
        let sprite = ctx.project.sprite(sref)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        files.push(OutputFile {
            name: format!("{}.pal", ctx.base),
            bytes: cpcplus::encode_palette(&cc.codes),
        });
        manifest.extend(palette_lines(ctx, sref));
    }
    Ok(CpcTiles {
        output: ExportOutput {
            files,
            manifest,
            records: vec![(asp, offsets(sizes))],
        },
        first: first.unwrap_or_default(),
    })
}

// ---------------------------------------------------------------------------
// Amiga
// ---------------------------------------------------------------------------

/// Structures de sprites DMA Amiga.
pub struct AmigaSprites;

impl Exporter for AmigaSprites {
    fn id(&self) -> &'static str {
        "amiga-sprite"
    }
    fn name(&self) -> &'static str {
        t("Amiga OCS : structures de sprites DMA (mots de contrôle + données)")
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Une structure par frame, mots de 16 bits gros-boutistes, à placer en mémoire Chip (alignée sur un \
         mot) : SPRxPOS, SPRxCTL (VSTART $2C, HSTART $80, VSTOP = VSTART + hauteur), puis pour chaque ligne \
         SPRxDATA (bit faible) et SPRxDATB (bit fort), bit 15 = gauche, puis deux mots nuls. Couleurs : \
         registres 17–19 (paire 0/1), 21–23, 25–27 ou 29–31 selon la paire, valeurs 12 bits listées \
         ci-dessous. Mode attaché : par frame, structure du sprite pair (bits 0–1) puis du sprite impair \
         (bits 2–3, ATTACH = bit 7 de SPRxCTL), registres 17–31. Vérifié dans FS-UAE 3.0.3 (A500, Kickstart 1.3) : \
         structure exportée telle quelle et mots de contrôle réécrits (H0, bits 8), simple et attaché.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "amiga-ocs"
            && matches!(mode, "hw-sprite" | "hw-sprite-attached" | "hw-composite")
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        if sprite_hardware::profiles::amiga::is_composite_mode(ctx.mode.id) {
            return amiga_columns(ctx);
        }
        let frames = scoped_frames(ctx.project, &ctx.sprites);
        let mut bytes = Vec::new();
        let mut sizes = Vec::new();
        let attached = ctx.mode.id == "hw-sprite-attached";
        for f in &frames {
            if attached {
                // Paire : structure du sprite pair puis du sprite impair (ATTACH).
                let (even, odd) =
                    amiga::encode_attached(f.frame, amiga::DEFAULT_HSTART, amiga::DEFAULT_VSTART)?;
                sizes.push(even.len() + odd.len());
                bytes.extend(even);
                bytes.extend(odd);
            } else {
                let b =
                    amiga::encode_sprite(f.frame, amiga::DEFAULT_HSTART, amiga::DEFAULT_VSTART)?;
                sizes.push(b.len());
                bytes.extend(b);
            }
        }
        let mut manifest = Vec::new();
        if attached {
            manifest.push(tr!("Sprites attachés : chaque frame = structure du sprite pair (bits 0–1, canal 0/2/4/6) suivie de celle du sprite impair (bits 2–3, bit ATTACH, canal 1/3/5/7) ; couleurs COLOR17–31."));
        }
        let mut offset = 0;
        for (i, (f, n)) in frames.iter().zip(&sizes).enumerate() {
            manifest.push(tr!(
                "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets",
                f.label()
            ));
            offset += n;
        }
        for &sref in &ctx.sprites {
            let s = ctx.project.sprite(sref)?;
            manifest.push(tr!(
                "couleurs du sprite « {} » ({}) :",
                s.name,
                if attached {
                    t("COLOR17–31, toutes les paires attachées")
                } else {
                    t("COLOR17–19 pour la paire 0/1")
                }
            ));
            manifest.extend(palette_lines(ctx, sref));
        }
        Ok(ExportOutput {
            files: vec![OutputFile {
                name: format!("{}.spr", ctx.base),
                bytes,
            }],
            manifest,
            records: vec![(format!("{}.spr", ctx.base), offsets(sizes))],
        })
    }
}

/// `amiga-sprite` en mode `hw-composite` (colonnes de paires attachées
/// juxtaposées, ADR-061) et `amiga-aga-sprite` en mode `hw-composite-W`
/// (ADR-063) : chaque frame est décomposée par
/// `sprite_hardware::compose::decompose` ; la colonne de rang `r` de la pile
/// (décalage `W·c` de sa case `c`, `W` = 16 sur l'OCS/ECS, 16, 32 ou 64 sur
/// l'AGA) est encodée en deux structures : sprite pair `2r` (bits 0–1 de
/// chaque pixel), puis sprite impair `2r + 1` (bits 2–3, bit ATTACH = bit 7
/// de `SPRxCTL`).
///
/// - OCS/ECS ([`amiga::encode_attached`]) : mots gros-boutistes,
///   `HSTART = $80 + 16·c`, `VSTART = $2C`, `VSTOP = VSTART + hauteur` ;
///   couleurs : registres 17–31, communs à toutes les paires attachées (HRM,
///   nœud 00C6) ; une seule palette.
/// - AGA ([`amiga::encode_attached_aga`]) : unités de lecture de `W/8`
///   octets (2 ou 4 mots par ligne de données en 32 ou 64 pixels, alignement
///   sur `W/8` octets), `HSTART35 = $200 + 4·W·c` (unités de 35 ns, bits
///   SH10–SH0 répartis entre `SPRxPOS` et `SPRxCTL`), `VSTART = $2C` sur 10
///   bits ; `FMODE` bits 3–2 selon `W` ; couleurs : banque OSPRM de
///   `BPLCON4` (option `osprm`, 1 par défaut), registres `OSPRM × 16 +
///   1…15` communs à toutes les paires attachées ; fichier `.pal` 24 bits du
///   premier sprite (comme les modes AGA simples).
///
/// Le fichier `.spr` contient, frame après frame, les paires de structures
/// dans l'ordre de la pile.
fn amiga_columns(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use sprite_hardware::model::{AmigaChipset, CompositionRule, TileTarget};
    let Some(CompositionRule::Tiles {
        target: TileTarget::AmigaAttached { chipset, width },
    }) = ctx.mode.composition
    else {
        return Err(FormatError::Unsupported(tr!(
            "le mode {} n'a pas de colonnes attachées",
            ctx.mode.id
        )));
    };
    let width = u16::from(width);
    let frames = scoped_frames(ctx.project, &ctx.sprites);
    let mut bytes = Vec::new();
    let mut sizes = Vec::with_capacity(frames.len());
    let mut columns = Vec::with_capacity(frames.len());
    for f in &frames {
        let layers = decompose_scoped(ctx, f)?;
        let mut n = 0;
        for l in &layers {
            let dx = u16::try_from(l.offset.x).map_err(|_| {
                FormatError::Unsupported(tr!("décalage de colonne {} invalide", l.offset.x))
            })?;
            let (even, odd) = match chipset {
                AmigaChipset::Ocs => amiga::encode_attached(
                    &l.frame,
                    amiga::DEFAULT_HSTART + dx,
                    amiga::DEFAULT_VSTART,
                )?,
                AmigaChipset::Aga => amiga::encode_attached_aga(
                    &l.frame,
                    u32::from(width),
                    amiga::AGA_DEFAULT_HSTART35 + 4 * dx,
                    amiga::DEFAULT_VSTART,
                )?,
            };
            n += even.len() + odd.len();
            bytes.extend(even);
            bytes.extend(odd);
        }
        sizes.push(n);
        columns.push(layers.len());
    }
    let mut manifest = match chipset {
        AmigaChipset::Ocs => vec![tr!(
            "Colonnes attachées : chaque frame est découpée en colonnes de 16 pixels (colonnes vides omises si demandé) ; la colonne de rang r de la pile = structure du sprite pair 2(n+r) (bits 0–1) suivie de celle du sprite impair 2(n+r)+1 (bits 2–3, bit ATTACH), n = 0 pour un objet seul ; même VSTART ${:02X} pour toutes, HSTART = ${:02X} + 16·colonne (pixels basse résolution). Couleurs COLOR17–31, communes à toutes les paires attachées. Priorité : le sprite de plus petit numéro est devant (les colonnes ne se recouvrent pas). 8 canaux DMA : 4 colonnes au plus.",
            amiga::DEFAULT_VSTART,
            amiga::DEFAULT_HSTART
        )],
        AmigaChipset::Aga => aga_columns_header(ctx, width)?,
    };
    let mut offset = 0;
    for (i, ((f, n), k)) in frames.iter().zip(&sizes).zip(&columns).enumerate() {
        manifest.push(tr!(
            "  frame #{i:<3} {:<32} décalage {offset:>6} (0x{offset:04X}), {n} octets ({k} colonne(s))",
            f.label()
        ));
        offset += n;
    }
    let mut files = vec![OutputFile {
        name: format!("{}.spr", ctx.base),
        bytes,
    }];
    for &sref in &ctx.sprites {
        manifest.extend(amiga_column_lines(ctx, sref, chipset, width)?);
    }
    if chipset == AmigaChipset::Aga
        && let Some(sprite) = ctx
            .sprites
            .first()
            .and_then(|r| ctx.project.sprite(*r).ok())
    {
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        let codes: Vec<u32> = cc.codes.iter().map(|c| c.0).collect();
        files.push(OutputFile {
            name: format!("{}.pal", ctx.base),
            bytes: amiga::encode_palette_aga(&codes),
        });
        let osprm = aga_osprm(ctx, true)?;
        manifest.push(tr!(
            "Palette (premier sprite) : .pal, {} entrées × 2 mots (forts, faibles) ; entrée i → registre {} + i avec BPLCON4 = ${:04X}.",
            codes.len(),
            16 * osprm,
            aga_bplcon4(osprm)
        ));
    }
    Ok(ExportOutput {
        files,
        manifest,
        records: vec![(format!("{}.spr", ctx.base), offsets(sizes))],
    })
}

/// En-tête du manifeste des colonnes attachées AGA (voir [`amiga_columns`]) :
/// largeur et `FMODE`, unité de lecture, positions, banque OSPRM et
/// registres.
fn aga_columns_header(ctx: &ExportContext<'_>, width: u16) -> Result<Vec<String>, FormatError> {
    let osprm = aga_osprm(ctx, true)?;
    let fmode = sprite_hardware::profiles::amiga::aga::fmode_sprite_bits(u32::from(width));
    Ok(vec![
        tr!(
            "Colonnes attachées AGA de {width} pixels : FMODE bits 3–2 = ${fmode:04X} (largeur commune à tous les sprites de l'écran) ; unité de lecture {} octets (structures alignées sur {} octets en mémoire Chip) ; chaque frame est découpée en colonnes de {width} pixels (colonnes vides omises si demandé) ; la colonne de rang r de la pile = structure du sprite pair 2(n+r) (bits 0–1) suivie de celle du sprite impair 2(n+r)+1 (bits 2–3, bit ATTACH), n = 0 pour un objet seul.",
            width / 8,
            width / 8
        ),
        tr!(
            "Position : même VSTART ${:02X} pour toutes les colonnes, HSTART35 = ${:03X} + 4·{width}·colonne (unités de 35 ns, soit {width} pixels basse résolution par colonne ; BPLCON3.SPRES = 00). Priorité : le sprite de plus petit numéro est devant (les colonnes ne se recouvrent pas). 8 canaux DMA : 4 colonnes au plus.",
            amiga::DEFAULT_VSTART,
            amiga::AGA_DEFAULT_HSTART35
        ),
        tr!(
            "Couleurs : banque OSPRM = {osprm} (BPLCON4 = ${:04X}, ESPRM sans effet sur les paires attachées) : index i → registre {} + i, communs à toutes les paires attachées ; valeurs 24 bits écrites en deux mots (BPLCON3.LOCT = 0 puis 1).",
            aga_bplcon4(osprm),
            16 * osprm
        ),
    ])
}

/// Lignes du manifeste d'un sprite à colonnes attachées : nombre de
/// colonnes et de canaux, taille des structures, position de chaque
/// colonne, couleurs.
fn amiga_column_lines(
    ctx: &ExportContext<'_>,
    sref: SpriteRef,
    chipset: sprite_hardware::model::AmigaChipset,
    width: u16,
) -> Result<Vec<String>, FormatError> {
    use sprite_hardware::compose::{effective_stack, layer_label, stack_tiles};
    use sprite_hardware::model::AmigaChipset;
    let sprite = ctx.project.sprite(sref)?;
    let Some(rule) = ctx.mode.composition else {
        return Ok(Vec::new());
    };
    let stack = effective_stack(rule, sprite);
    let height = sprite.size.height as usize;
    // Unité de lecture : un mot sur l'OCS/ECS, W/8 octets sur l'AGA ; une
    // structure = 2 unités de contrôle, 2 par ligne, 2 de fin.
    let unit = match chipset {
        AmigaChipset::Ocs => 2,
        AmigaChipset::Aga => usize::from(width) / 8,
    };
    let mut out = vec![tr!(
        "sprite « {} » ({}×{}) : {} colonne(s) = {} canaux DMA ; structures de {} octets chacune",
        sprite.name,
        sprite.size.width,
        sprite.size.height,
        stack.len(),
        2 * stack.len(),
        2 * unit * (height + 2)
    )];
    for (r, (layer, (c, _))) in stack.layers.iter().zip(stack_tiles(&stack)).enumerate() {
        let dx = width * u16::from(c);
        out.push(match chipset {
            AmigaChipset::Ocs => tr!(
                "  colonne {r} → sprites 2(n+{r}) et 2(n+{r})+1 (ATTACH) : {} ; HSTART = ${:03X} (+{dx}), VSTART = ${:02X}",
                layer_label(layer.kind, &layer.name),
                amiga::DEFAULT_HSTART + dx,
                amiga::DEFAULT_VSTART
            ),
            AmigaChipset::Aga => tr!(
                "  colonne {r} → sprites 2(n+{r}) et 2(n+{r})+1 (ATTACH) : {} ; HSTART35 = ${:03X} (+{dx} pixels), VSTART = ${:02X}",
                layer_label(layer.kind, &layer.name),
                amiga::AGA_DEFAULT_HSTART35 + 4 * dx,
                amiga::DEFAULT_VSTART
            ),
        });
    }
    out.push(tr!(
        "couleurs du sprite « {} » ({}) :",
        sprite.name,
        match chipset {
            AmigaChipset::Ocs => t("COLOR17–31, toutes les paires attachées"),
            AmigaChipset::Aga => t("banque OSPRM, toutes les paires attachées"),
        }
    ));
    out.extend(palette_lines(ctx, sref));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Amiga : AMOS Basic
// ---------------------------------------------------------------------------

/// Amiga OCS : programme AMOS tokenisé avec sa banque de sprites
/// (ADR-064, [`crate::basic::amos`]) pour la version d'AMOS donnée :
/// [`AMIGA_AMOS`] (`amiga-amos`, AMOS The Creator 1.2) et
/// [`AMIGA_AMOS_PRO`] (`amiga-amospro`, AMOS Professional 2.00, ADR-065).
/// Les deux exports produisent le même programme et la même banque ; ils
/// diffèrent par l'en-tête du fichier `.AMOS`, le premier `Rem`, les
/// mots-clés admis par le tokeniseur et le manifeste.
pub struct AmigaAmos(pub crate::basic::amos::Version);

/// Export `amiga-amos` (AMOS The Creator 1.2).
pub static AMIGA_AMOS: AmigaAmos = AmigaAmos(crate::basic::amos::Version::Creator);
/// Export `amiga-amospro` (AMOS Professional 2.00).
pub static AMIGA_AMOS_PRO: AmigaAmos = AmigaAmos(crate::basic::amos::Version::Professional);

impl AmigaAmos {
    fn pro(&self) -> bool {
        self.0 == crate::basic::amos::Version::Professional
    }
}

impl Exporter for AmigaAmos {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        if self.pro() {
            "amiga-amospro"
        } else {
            "amiga-amos"
        }
    }
    fn name(&self) -> &'static str {
        if self.pro() {
            t(
                "Amiga OCS : programme AMOS Professional (sprites matériels ou bobs, banque de sprites intégrée)",
            )
        } else {
            t(
                "Amiga OCS : programme AMOS Basic (sprites matériels ou bobs, banque de sprites intégrée)",
            )
        }
    }
    /// Validé par émulateur dans les huit modes pris en charge : programme
    /// exécuté dans AMOS The Creator V1.2 (`sprite-verify amos`, ADR-064)
    /// ou dans AMOS Professional 2.00 (`sprite-verify amospro`, ADR-065)
    /// sous FS-UAE.
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        if self.pro() {
            return t(
                "Programme AMOS Professional tokenisé (.AMOS, en-tête « AMOS Pro101v », AMOS Professional 2.00) : \
             même programme et même banque de sprites intégrée que l'export amiga-amos (banque 1, AmSp : images \
             en plans successifs, point chaud (0, 0), palette de 32 couleurs $0RGB), avec la même banque seule \
             (.abk), le listing (texte) et une disquette de données .adf (OFS) qui contient les trois fichiers. \
             Modes matériels : Sprite 0,X Hard(x),Y Hard(y),image, images de 2 plans (3 couleurs) ou de 4 plans \
             (15 couleurs, paires attachées choisies par AMOS), 256 lignes au plus (Set Sprite Buffer au-delà de 126) ; modes logiciels : Screen Open \
             à la profondeur du mode (Extra Half-Brite, HAM6), Double Buffer, Bob 1,x,y,image, index 0 \
             transparent sauf dans les images sans pixel transparent (No Mask). Le programme est enregistré non \
             testé : AMOS Professional le teste au lancement ; nommé AutoExec.AMOS à la racine de la disquette \
             AMOSPro_System, il se lance au démarrage.",
            );
        }
        t(
            "Programme AMOS Basic tokenisé (.AMOS, AMOS The Creator 1.2 ou ultérieur) avec sa banque de sprites \
         intégrée (banque 1, AmSp : images en plans successifs, point chaud (0, 0), palette de 32 couleurs \
         $0RGB), la même banque seule (.abk), le listing (texte) et une disquette de données .adf (OFS) qui \
         contient les trois fichiers. Modes matériels : Sprite 0,X Hard(x),Y Hard(y),image ; images de 2 plans \
         (3 couleurs, registres 17–19 recopiés dans 21–23, 25–27 et 29–31) ou de 4 plans (15 couleurs, \
         paires attachées choisies par AMOS, registres 17–31), une image de 32 à 64 pixels occupant des \
         sprites consécutifs, 256 lignes au plus (au-delà de 126, Set Sprite Buffer agrandit le tampon des sprites d'AMOS avant Screen Open). Modes logiciels : Screen Open à la profondeur du mode (64 couleurs = Extra \
         Half-Brite, 4096 = HAM6), Double Buffer, Bob 1,x,y,image ; l'index 0 est transparent (masque \
         calculé par AMOS) sauf dans les images sans pixel transparent (No Mask). Toutes les frames de tous \
         les sprites sont dans la banque ; exemple : frames du premier sprite enchaînées au centre de \
         l'écran. Le programme est enregistré non testé : AMOS le teste au lancement.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        machine == "amiga-ocs"
            && (matches!(mode, "hw-sprite" | "hw-sprite-attached" | "hw-composite")
                || amiga_sw(machine, mode).is_some())
    }
    fn options(&self) -> &'static [ExportOption] {
        AMOS_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        amiga_amos_export(ctx, self.0)
    }
}

/// Options de l'export AMOS (pas de numéros de ligne en AMOS Basic).
const AMOS_OPTIONS: &[ExportOption] = &[
    ExportOption {
        name: "exemple",
        description: ts!("ajouter le programme d'exemple (oui/non)"),
        default: ts!("oui"),
    },
    ExportOption {
        name: "frames",
        description: ts!("frames exportées de chaque sprite, « a-b » (numéros à partir de 0)"),
        default: ts!("toutes"),
    },
];

/// Valeurs de pixels d'une frame pour la banque AMOS (`None` =
/// transparent) : index (modes indexés, Extra Half-Brite compris) ou
/// opérations HAM6.
fn amos_values(
    ctx: &ExportContext<'_>,
    cc: &ColorContext,
    frame: &sprite_core::Frame,
) -> Result<Vec<Option<u32>>, FormatError> {
    match ctx.mode.ham() {
        Some(ham) => amiga_planar::ham_values(
            ham,
            frame,
            &sprite_hardware::ham::base_codes(ham, &cc.base),
            ctx.mode.transparency,
        ),
        None => Ok(amiga_planar::index_values(frame, ctx.mode.transparency)),
    }
}

/// Programme AMOS Basic, banque `.abk`, listing et disquette `.adf`.
///
/// Les images de la banque sont, dans l'ordre des sprites exportés, les
/// frames retenues de chacun (numérotées à partir de 1). Une image a la
/// largeur du sprite arrondie au multiple de 16 supérieur (colonnes
/// ajoutées transparentes) et la profondeur du mode : 2 plans (sprites 3
/// couleurs), 4 (sprites 15 couleurs, attachés ou composés), sinon celle de
/// l'écran (4 à 6 plans). La palette de la banque est celle du premier
/// sprite : registres 17–31 pour les sprites matériels (seuls ceux-là sont
/// chargés par `Get Sprite Palette` avec masque), registres 0–31 de l'écran
/// pour les bobs (16 registres de base en HAM6, les autres à 0) ; tous les
/// sprites exportés doivent avoir les mêmes couleurs.
///
/// Transparence des bobs : AMOS rend l'index 0 transparent par un masque
/// calculé ; un pixel opaque d'index 0 (ou d'opération HAM « registre 0 »)
/// n'est donc admis que dans une frame sans pixel transparent, dessinée
/// sans masque (`No Mask`).
fn amiga_amos_export(
    ctx: &ExportContext<'_>,
    version: crate::basic::amos::Version,
) -> Result<ExportOutput, FormatError> {
    use crate::basic::amos::bank::{SpriteImage, amos_file, sprite_bank};
    use crate::basic::amos::{Display, Example, Object, Params, Version, program};
    use crate::native::adf::{AdfEntry, build_ofs};
    let range = frame_range(ctx.options)?;
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let sw = match ctx.mode.id {
        "hw-sprite" | "hw-sprite-attached" | "hw-composite" => None,
        _ => Some(
            amiga_sw(ctx.machine.id, ctx.mode.id)
                .ok_or_else(|| FormatError::Unsupported(ctx.mode.id.into()))?,
        ),
    };
    let three_colours = ctx.mode.id == "hw-sprite";
    // Couleurs qui vont dans la banque : index 1–3 ou 1–15 des sprites
    // matériels, registres de l'écran des bobs.
    let registers = |cc: &ColorContext| -> Vec<u32> {
        match &sw {
            None => cc
                .codes
                .iter()
                .take(if three_colours { 4 } else { 16 })
                .skip(1)
                .map(|c| c.0)
                .collect(),
            Some(sw) => amiga_codes(ctx, cc)
                .iter()
                .take(sw.registers.min(32))
                .map(|c| c.0)
                .collect(),
        }
    };
    let colours = registers(&ColorContext::for_sprite(ctx.mode, ctx.project, first));
    let mut palette = [0u16; 32];
    match &sw {
        None if three_colours => {
            for group in 0..4 {
                for (k, &c) in colours.iter().enumerate() {
                    palette[17 + 4 * group + k] = c as u16;
                }
            }
        }
        None => {
            for (k, &c) in colours.iter().enumerate() {
                palette[17 + k] = c as u16;
            }
        }
        Some(_) => {
            for (k, &c) in colours.iter().enumerate() {
                palette[k] = c as u16;
            }
        }
    }
    let depth = match &sw {
        None if three_colours => 2,
        None => 4,
        Some(sw) => sw.planes,
    };
    let (screen_width, display) = match &sw {
        None => (
            320,
            Display::Sprites {
                colours15: !three_colours,
            },
        ),
        Some(sw) => {
            let width = if sw.hires { 640 } else { 320 };
            let colours = match sw.view {
                amiga_planar::ViewMode::ExtraHalfBrite => 64,
                amiga_planar::ViewMode::Ham(_) => 4096,
                _ => 1 << sw.planes,
            };
            (width, Display::Bobs { width, colours })
        }
    };
    let mut images = Vec::new();
    let mut objects = Vec::new();
    let mut no_mask = Vec::new();
    let mut manifest = Vec::new();
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        if registers(&cc) != colours {
            return Err(FormatError::Unsupported(tr!(
                "sprites « {} » et « {} » : couleurs différentes ; la banque de sprites d'AMOS n'a qu'une palette",
                first.name,
                sprite.name
            )));
        }
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let start = images.len() + 1;
        for f in &frames {
            let size = f.frame.size();
            let values = amos_values(ctx, &cc, f.frame)?;
            let opaque = values.iter().all(Option::is_some);
            if !opaque
                && sw.is_some()
                && let Some(i) = values.iter().position(|v| *v == Some(0))
            {
                return Err(FormatError::NotCompliant {
                    count: values.iter().filter(|v| **v == Some(0)).count(),
                    first: tr!(
                        "{}, pixel ({}, {}) : valeur 0 opaque dans une frame qui a des pixels transparents ; AMOS rend la valeur 0 transparente (masque des bobs) : employez un autre index ou rendez la frame entièrement opaque",
                        f.label(),
                        i as u32 % size.width,
                        i as u32 / size.width
                    ),
                });
            }
            let width = size.width.div_ceil(16) * 16;
            let mut padded = Vec::with_capacity((width * size.height) as usize);
            for row in values.chunks(size.width as usize) {
                padded.extend(row.iter().map(|v| v.unwrap_or(0)));
                padded.resize(padded.len() + (width - size.width) as usize, 0);
            }
            images.push(SpriteImage::from_indices(
                width,
                size.height,
                depth,
                &padded,
            )?);
            if sw.is_some() && opaque && width == size.width {
                no_mask.push(images.len());
            }
        }
        manifest.push(tr!(
            "sprite « {} » : {}×{} pixels, {} frame(s) = images {start} à {} de la banque",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            frames.len(),
            images.len()
        ));
        objects.push(Object {
            name: crate::basic::ascii_text(&sprite.name),
            first: start,
            count: frames.len(),
        });
    }
    if images.len() > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "{} images : une banque de sprites AMOS en contient au plus 65535",
            images.len()
        )));
    }
    let example = if ctx.options.flag("exemple", true)? {
        let fps = first.animations.first().map_or(8.0, |a| a.fps);
        let wait = if fps > 0.0 {
            (50.0 / f64::from(fps)).round().clamp(1.0, 500.0) as u32
        } else {
            50
        };
        Some(Example {
            x: (screen_width as i32 - first.size.width as i32).max(0) / 2,
            y: (256 - first.size.height as i32).max(0) / 2,
            wait,
        })
    } else {
        None
    };
    let title = format!(
        "{} - Amiga OCS {}",
        crate::basic::ascii_text(&ctx.project.name),
        ctx.mode.id
    );
    let g = program(&Params {
        version,
        title: &title,
        display,
        images: &images,
        objects: &objects,
        no_mask: &no_mask,
        example,
    })?;
    let bank = sprite_bank(&images, &palette);
    let amos = amos_file(version, &g.source, std::slice::from_ref(&bank), false);
    let adf = build_ofs(
        "Sprites",
        None,
        &[
            AdfEntry {
                path: "Sprites.AMOS".into(),
                data: Some(amos.clone()),
            },
            AdfEntry {
                path: "Sprites.abk".into(),
                data: Some(bank.clone()),
            },
            AdfEntry {
                path: "Sprites.txt".into(),
                data: Some(g.text.clone().into_bytes()),
            },
        ],
    )?;
    let amos_name = format!("{}.AMOS", ctx.base);
    let mut head = vec![
        match version {
            Version::Creator => tr!(
                "{amos_name} : programme AMOS Basic tokenisé ({} lignes, {} octets de code), enregistré non testé (en-tête « AMOS Basic v1.00 ») ; banque 1 intégrée (sprites, {} image(s)) ; à charger dans AMOS The Creator 1.2 ou ultérieur (menu Load, Maj+F1) puis lancer (Run, F1).",
                g.text.lines().count(),
                g.source.len(),
                images.len()
            ),
            Version::Professional => tr!(
                "{amos_name} : programme AMOS Professional tokenisé ({} lignes, {} octets de code), enregistré non testé (en-tête « AMOS Pro101v ») ; banque 1 intégrée (sprites, {} image(s)) ; à charger dans AMOS Professional 2.00 (menu Project, Load) puis lancer (Project, Run).",
                g.text.lines().count(),
                g.source.len(),
                images.len()
            ),
        },
        tr!(
            "{}.abk : la même banque de sprites seule (AmSp, {} octets) ; {}_amos.txt : listing du programme tel qu'AMOS l'affiche.",
            ctx.base,
            bank.len(),
            ctx.base
        ),
        match display {
            Display::Sprites { colours15: false } => tr!(
                "sprites matériels 3 couleurs : images de 2 plans ; Get Sprite Palette $EEEE0000 charge les registres 17–19, 21–23, 25–27 et 29–31 (mêmes couleurs dans les quatre groupes, pour les sprites calculés d'AMOS)"
            ),
            Display::Sprites { colours15: true } => tr!(
                "sprites matériels 15 couleurs : images de 4 plans, affichées sur des paires attachées (0/1, 2/3…) choisies par AMOS ; une image de plus de 16 pixels prend des paires consécutives (64 pixels = les 8 sprites) ; Get Sprite Palette $FFFE0000 charge les registres 17–31"
            ),
            Display::Bobs { width, colours } => tr!(
                "bobs : écran Screen Open 0,{width},256,{colours} ({depth} plans), Double Buffer ; Get Sprite Palette charge les registres de l'écran ; valeur 0 transparente sauf pour les images {} (No Mask)",
                if no_mask.is_empty() {
                    t("(aucune)").to_owned()
                } else {
                    no_mask
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ),
        },
    ];
    // Tampon des sprites agrandi : ligne ajoutée seulement dans ce cas (les
    // manifestes des sprites de 126 lignes au plus ne changent pas).
    let tallest = images.iter().map(|i| i.height).max().unwrap_or(0);
    if let (Display::Sprites { .. }, Some(n)) =
        (display, crate::basic::amos::sprite_buffer(tallest))
    {
        head.push(tr!(
            "Set Sprite Buffer {n} avant Screen Open : tampon des sprites agrandi pour l'image la plus haute ({tallest} lignes ; 126 au plus avec le tampon d'origine de 128 lignes)"
        ));
    }
    head.append(&mut manifest);
    let mut manifest = head;
    manifest.push(tr!("palette de la banque (registres non nuls) :"));
    manifest.extend(
        palette
            .iter()
            .enumerate()
            .filter(|(_, c)| **c != 0)
            .map(|(i, c)| format!("    COLOR{i:02} = ${c:03X}")),
    );
    manifest.push(match version {
        Version::Creator => tr!(
            "{}.adf : disquette de données AmigaDOS (OFS, volume « Sprites ») avec Sprites.AMOS, Sprites.abk et Sprites.txt ; dans AMOS : menu Load (Maj+F1), disquette Sprites, Sprites.AMOS, puis Run (F1) ; copié sous le nom AUTOEXEC.AMOS sur une disquette AMOS amorçable, le programme se lance au démarrage.",
            ctx.base
        ),
        Version::Professional => tr!(
            "{}.adf : disquette de données AmigaDOS (OFS, volume « Sprites ») avec Sprites.AMOS, Sprites.abk et Sprites.txt ; dans AMOS Professional : menu Project, Load, disquette Sprites, Sprites.AMOS, puis Project, Run ; copié sous le nom AutoExec.AMOS à la racine d'une copie de la disquette AMOSPro_System, le programme se lance au démarrage, avant l'éditeur.",
            ctx.base
        ),
    });
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} (Do … Loop) : frames du premier sprite enchaînées au centre de l'écran ; Ctrl+C rend la main à l'éditeur."
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: amos_name,
                bytes: amos,
            },
            OutputFile {
                name: format!("{}.abk", ctx.base),
                bytes: bank,
            },
            OutputFile {
                name: format!("{}_amos.txt", ctx.base),
                bytes: g.text.into_bytes(),
            },
            OutputFile {
                name: format!("{}.adf", ctx.base),
                bytes: adf,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// Atari ST/STE : STOS Basic
// ---------------------------------------------------------------------------

/// Atari ST et STE : programme STOS Basic tokenisé avec sa banque de
/// sprites (ADR-067, [`crate::basic::stos`]).
pub struct AtariStos;

impl Exporter for AtariStos {
    fn is_basic_program(&self) -> bool {
        true
    }
    fn id(&self) -> &'static str {
        "atari-stos"
    }
    fn name(&self) -> &'static str {
        t("Atari ST/STE : programme STOS Basic (sprites, banque de sprites intégrée)")
    }
    /// Validé par émulateur : programme exécuté dans STOS Basic sous
    /// Hatari (`sprite-verify stos`, ADR-067), sur ST et STE, en basse et
    /// moyenne résolution.
    fn status(&self) -> ExportStatus {
        ExportStatus::EmulatorVerified
    }
    fn description(&self) -> &'static str {
        t(
            "Programme STOS Basic tokenisé (.BAS, STOS Basic 2.5 ou 2.6) avec sa banque de sprites intégrée (banque 1, \
         signature $19861987 : masque puis plans entrelacés comme l'écran, point chaud (0, 0)), la même banque \
         seule (.MBK), le listing (.ASC, fins de ligne CR LF) et une disquette de données .ST (FAT12, 720 Ko) \
         qui contient les trois fichiers. Le programme passe en basse (mode 0) ou moyenne (mode 1) résolution, \
         règle les couleurs du premier sprite (palette sur ST, colour avec les registres de 4 bits sur STE) et \
         affiche les images par sprite 1,x,y,image ; toutes les frames de tous les sprites sont dans la banque. \
         Exemple : frames du premier sprite enchaînées au centre de l'écran.",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        matches!(machine, "atari-st" | "atari-ste") && matches!(mode, "sw-low" | "sw-med")
    }
    fn options(&self) -> &'static [ExportOption] {
        AMOS_OPTIONS
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        atari_stos_export(ctx)
    }
}

/// Programme STOS Basic, banque `.MBK`, listing `.ASC` et disquette `.ST`.
///
/// Les images de la banque sont, dans l'ordre des sprites exportés, les
/// frames retenues de chacun (numérotées à partir de 1), dans la
/// résolution du mode ; une image a la largeur du sprite arrondie au
/// multiple de 16 supérieur (colonnes ajoutées transparentes). Les
/// couleurs sont celles du premier sprite ; tous les sprites exportés
/// doivent avoir les mêmes.
fn atari_stos_export(ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
    use crate::basic::stos::bank::{Resolution, SpriteImage, mbk_file, sprite_bank};
    use crate::basic::stos::tokenize::{ProgramBank, program_file};
    use crate::basic::stos::{
        Colours, Example, Object, Params, SPRITE_BUFFER_WORDS, ascii_listing, buffer_words,
        max_height, program,
    };
    use crate::native::fat12::{Fat12File, build_720k};
    let range = frame_range(ctx.options)?;
    let first = ctx
        .sprites
        .first()
        .map(|r| ctx.project.sprite(*r))
        .transpose()?
        .ok_or_else(|| FormatError::Unsupported(tr!("aucun sprite")))?;
    let ste = ctx.machine.id == "atari-ste";
    let (resolution, registers, screen_width) = if ctx.mode.id == "sw-med" {
        (Resolution::Medium, 4, 640)
    } else {
        (Resolution::Low, 16, 320)
    };
    let words = |cc: &ColorContext| -> Vec<u16> {
        atari::encode_palette(&cc.codes, registers, ste)
            .chunks_exact(2)
            .map(|w| u16::from_be_bytes([w[0], w[1]]))
            .collect()
    };
    let palette = words(&ColorContext::for_sprite(ctx.mode, ctx.project, first));
    let mut images = Vec::new();
    let mut objects = Vec::new();
    let mut manifest = Vec::new();
    for &sref in &ctx.sprites {
        let sprite = ctx.project.sprite(sref)?;
        let cc = ColorContext::for_sprite(ctx.mode, ctx.project, sprite);
        if words(&cc) != palette {
            return Err(FormatError::Unsupported(tr!(
                "sprites « {} » et « {} » : couleurs différentes ; un programme STOS n'a qu'une palette",
                first.name,
                sprite.name
            )));
        }
        let width = sprite.size.width.div_ceil(16) * 16;
        let words = buffer_words(width, sprite.size.height, resolution);
        if words > SPRITE_BUFFER_WORDS {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » de {}×{} : {words} mots dans le tampon de dessin des sprites de STOS, qui en a {SPRITE_BUFFER_WORDS} ((largeur / 16 + 1) × hauteur × {} plans) ; à cette largeur, {} lignes au plus",
                sprite.name,
                sprite.size.width,
                sprite.size.height,
                resolution.planes(),
                max_height(width, resolution)
            )));
        }
        let frames: Vec<_> = scoped_frames(ctx.project, &[sref])
            .into_iter()
            .enumerate()
            .filter(|(i, _)| range.is_none_or(|(a, b)| (a..=b).contains(i)))
            .map(|(_, f)| f)
            .collect();
        if frames.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : aucune frame dans l'intervalle demandé",
                sprite.name
            )));
        }
        let start = images.len() + 1;
        for f in &frames {
            let size = f.frame.size();
            let values = amiga_planar::index_values(f.frame, ctx.mode.transparency);
            let mut padded = Vec::with_capacity((width * size.height) as usize);
            for row in values.chunks(size.width as usize) {
                padded.extend(row.iter().map(|v| v.map(|i| i as u8)));
                padded.resize(padded.len() + (width - size.width) as usize, None);
            }
            images.push(SpriteImage::new(width as u16, size.height as u16, padded)?);
        }
        manifest.push(tr!(
            "sprite « {} » : {}×{} pixels, {} frame(s) = images {start} à {} de la banque",
            sprite.name,
            sprite.size.width,
            sprite.size.height,
            frames.len(),
            images.len()
        ));
        objects.push(Object {
            name: crate::basic::ascii_text(&sprite.name),
            first: start,
            count: frames.len(),
        });
    }
    let example = if ctx.options.flag("exemple", true)? {
        let fps = first.animations.first().map_or(8.0, |a| a.fps);
        let wait = if fps > 0.0 {
            (50.0 / f64::from(fps)).round().clamp(1.0, 500.0) as u32
        } else {
            50
        };
        Some(Example {
            x: (screen_width - first.size.width as i32).max(0) / 2,
            y: (200 - first.size.height as i32).max(0) / 2,
            wait,
        })
    } else {
        None
    };
    let title = format!(
        "{} - {} {}",
        crate::basic::ascii_text(&ctx.project.name),
        if ste { "Atari STE" } else { "Atari ST" },
        ctx.mode.id
    );
    let g = program(&Params {
        title: &title,
        resolution,
        colours: if ste {
            Colours::Colour
        } else {
            Colours::Palette
        },
        palette: &palette,
        images: images.len(),
        objects: &objects,
        example,
    })?;
    let mut full = [0u16; 16];
    full[..palette.len()].copy_from_slice(&palette);
    let bank = sprite_bank(resolution, &images, &full);
    let bas = program_file(
        &g.lines,
        &[ProgramBank {
            number: 1,
            flag: crate::basic::stos::bank::BANK_FLAG,
            bytes: bank.clone(),
        }],
    );
    let mbk = mbk_file(1, &bank);
    let asc = ascii_listing(&g.text);
    let st = build_720k(
        &[
            Fat12File {
                path: "SPRITES.BAS".into(),
                bytes: bas.clone(),
            },
            Fat12File {
                path: "SPRITES.MBK".into(),
                bytes: mbk.clone(),
            },
            Fat12File {
                path: "SPRITES.ASC".into(),
                bytes: asc.clone(),
            },
        ],
        |boot| {
            // Pas de code d'amorçage (somme des mots différente de $1234) :
            // nom OEM et numéro de série fixes, pour un export déterministe.
            boot[2..8].copy_from_slice(b"SPRITE");
            boot[8..11].copy_from_slice(b"STO");
        },
    )?;
    let mut head = vec![
        tr!(
            "{}.BAS : programme STOS Basic tokenisé ({} lignes), banque 1 intégrée (sprites, {} image(s) en {}) ; nommé SPRITES.BAS sur la disquette .ST : load \"SPRITES.BAS\" puis run.",
            ctx.base,
            g.lines.len(),
            images.len(),
            match resolution {
                Resolution::Low => t("basse résolution"),
                _ => t("moyenne résolution"),
            }
        ),
        tr!(
            "{}.MBK : la même banque de sprites seule ({} octets ; load \"SPRITES.MBK\" la place en banque 1) ; {}.ASC : listing du programme, fins de ligne CR LF (load \"SPRITES.ASC\" le retokenise).",
            ctx.base,
            bank.len(),
            ctx.base
        ),
        if ste {
            tr!(
                "couleurs : colour index,$xyz pour chaque registre (mot du registre de couleur du STE, 16 niveaux par composante)"
            )
        } else {
            tr!("couleurs : palette (niveaux de 0 à 7 par composante)")
        },
    ];
    head.append(&mut manifest);
    let mut manifest = head;
    manifest.push(tr!(
        "{}.ST : disquette de données (FAT12, 720 Ko, non amorçable) avec SPRITES.BAS, SPRITES.MBK et SPRITES.ASC ; copié sous le nom AUTOEXEC.BAS à côté de STOS, le programme se lance au démarrage.",
        ctx.base
    ));
    if let Some(l) = g.example_line {
        manifest.push(tr!(
            "exemple à partir de la ligne {l} (for … next, goto) : frames du premier sprite enchaînées au centre de l'écran ; Ctrl+C rend la main à l'éditeur."
        ));
    }
    Ok(ExportOutput {
        files: vec![
            OutputFile {
                name: format!("{}.BAS", ctx.base),
                bytes: bas,
            },
            OutputFile {
                name: format!("{}.MBK", ctx.base),
                bytes: mbk,
            },
            OutputFile {
                name: format!("{}.ASC", ctx.base),
                bytes: asc,
            },
            OutputFile {
                name: format!("{}.ST", ctx.base),
                bytes: st,
            },
        ],
        manifest,
        records: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point, Rgba8};
    use sprite_hardware::model::default_palette;

    #[test]
    fn status_depends_on_the_verified_machine() {
        let e = find_exporter("msx1-patterns").unwrap();
        assert_eq!(
            e.status_for("msx1", "hw-sprite"),
            ExportStatus::EmulatorVerified
        );
        // Même VDP, mais le TI-99/4A n'a pas été émulé.
        assert_eq!(
            e.status_for("ti99", "hw-sprite"),
            ExportStatus::TestedByVectors
        );
        let z = find_exporter("zx-linear").unwrap();
        assert_eq!(z.status_for("zx-spectrum", "sw-attr8x8"), z.status());
    }

    /// Modes logiciels du CPC Plus : mêmes octets d'écran que le CPC pour les
    /// mêmes index ; seules les encres (fichier .pal de l'ASIC) diffèrent.
    #[test]
    fn cpc_plus_software_modes_share_cpc_bytes() {
        for (mode, pens) in [("sw-mode0", 16u32), ("sw-mode1", 4), ("sw-mode2", 2)] {
            let mut cpc = project("cpc", mode);
            let size = cpc.sheets[0].sprites[0].size;
            let f = cpc
                .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
                .unwrap();
            for q in size.rect().points() {
                let v = ((q.x + 3 * q.y) as u32) % pens;
                f.paint(q, Ink::Color(v), Transparency::Mask);
                if (q.x + q.y) % 7 == 0 {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let mut plus = cpc.clone();
            plus.machine = "cpc-plus".into();
            let codes: Vec<HwColor> = (0..pens).map(|i| HwColor(0x110 * i + 0x00B)).collect();
            plus.palettes[0].entries = codes.clone();
            let a = run_export(&cpc, "cpc-linear", &ExportScope::Project).unwrap();
            let b = run_export(&plus, "cpc-linear", &ExportScope::Project).unwrap();
            let data = |v: &[OutputFile]| {
                v.iter()
                    .filter(|f| f.name.ends_with(".cpcs"))
                    .map(|f| f.bytes.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(data(&a), data(&b), "{mode}");
            let pal = b.iter().find(|f| f.name.ends_with(".pal")).unwrap();
            assert_eq!(pal.bytes, cpcplus::encode_inks(&codes), "{mode}");
            assert_eq!(pal.bytes.len(), 2 * pens as usize);
            // Encre 1 = 0x11B → RRRRBBBB = 0x1B, 0000GGGG = 0x01.
            assert_eq!(&pal.bytes[2..4], &[0x1B, 0x01], "{mode}");
            assert!(
                !b.iter().any(|f| f.name.ends_with(".bas")),
                "pas de BASIC INK"
            );
        }
        let e = find_exporter("cpc-linear").unwrap();
        assert!(!e.supports("cpc-plus", "hw-sprite-x1"));
        assert!(e.supports("cpc-plus", "sw-mode1"));
        assert!(
            find_exporter("cpc-asm")
                .unwrap()
                .supports("cpc-plus", "sw-mode2")
        );
        // Exécutés dans cpcec -m3 (sprite-verify cpcplus) : même statut que le CPC.
        for id in ["cpc-linear", "cpc-asm"] {
            let e = find_exporter(id).unwrap();
            assert_eq!(
                e.status_for("cpc-plus", "sw-mode0"),
                ExportStatus::EmulatorVerified
            );
        }
    }

    /// DAI : données relues par le décodeur inverse ; registres en 4 couleurs.
    #[test]
    fn dai_roundtrip_and_registers() {
        for mode in [
            "sw-528-16",
            "sw-528-4",
            "sw-352-16",
            "sw-352-4",
            "sw-176-16",
            "sw-176-4",
            "sw-88-16",
            "sw-88-4",
        ] {
            let sixteen = mode.ends_with("-16");
            let mut p = project("dai", mode);
            let (_, m) = find_mode("dai", mode).unwrap();
            let size = p.sheets[0].sprites[0].size;
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for q in size.rect().points() {
                // 16 couleurs : 2 couleurs par champ (qui dépendent du champ
                // et de la ligne), un champ sur trois transparent.
                let field = q.x / 8;
                let v = if sixteen {
                    let (a, b) = ((field + q.y) as u32 % 16, (field * 3 + 1) as u32 % 16);
                    if (q.x + q.y) % 3 == 0 { a } else { b }
                } else {
                    ((q.x + 2 * q.y) as u32) % 4
                };
                f.paint(q, Ink::Color(v), Transparency::Mask);
                let hole = if sixteen {
                    (field + q.y) % 3 == 0
                } else {
                    (q.x + q.y) % 5 == 0
                };
                if hole {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let files = run_export(&p, "dai-linear", &ExportScope::Project)
                .unwrap_or_else(|e| panic!("{mode} : {e}"));
            let data = files.iter().find(|f| f.name.ends_with(".dai")).unwrap();
            let per_frame = (size.width / 8 * size.height * 3) as usize;
            let decoded =
                dai::decode_frame(&data.bytes[..per_frame], size.width, size.height, sixteen)
                    .unwrap();
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for (i, q) in size.rect().points().enumerate() {
                let want = frame
                    .is_opaque(q, m.transparency)
                    .then(|| frame.pixels.get(q).unwrap());
                assert_eq!(decoded[i], want, "{mode} {q:?}");
            }
            let pal = files.iter().find(|f| f.name.ends_with(".pal"));
            assert_eq!(pal.is_some(), !sixteen, "{mode}");
            if let Some(pal) = pal {
                assert_eq!(pal.bytes, vec![0, 5, 10, 15], "COLORG par défaut");
            }
        }
    }

    /// Programmes d'exemple DAI : 8080 strict (sjasmplus --i8080).
    #[test]
    fn dai_examples_assemble_as_8080() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for mode in [
            "sw-528-16",
            "sw-528-4",
            "sw-352-16",
            "sw-352-4",
            "sw-176-16",
            "sw-176-4",
            "sw-88-16",
            "sw-88-4",
        ] {
            let p = project("dai", mode);
            let files = run_export(&p, "dai-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-dai-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--i8080", "--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let bin = std::fs::read(dir.join("exemple.bin")).unwrap();
            assert_eq!(bin[0], 0xF3, "{mode} : DI en tête");
            assert!(0x1000 + bin.len() <= 0x4000, "{mode} : banque A");
            // La liste d'affichage (depuis &BFFF) reste au-dessus de &4000.
            let l = sprite_hardware::profiles::dai::layout(mode).unwrap();
            let list = crate::asm::dai_list_bytes(l.fields, l.lines, l.repeat);
            assert!(list <= 0x8000, "{mode} : liste de {list} octets");
            std::fs::remove_dir_all(&dir).unwrap();
        }
        // Lignes de bourrage : 604 balayages au moins.
        assert_eq!(crate::asm::dai_padding_lines(260, 0), 3);
        assert_eq!(crate::asm::dai_padding_lines(240, 0), 4);
        assert_eq!(crate::asm::dai_list_bytes(66, 240, 0), 8 * 24 + 240 * 134);
    }

    /// Enterprise : données relues par le décodeur inverse, palette de LPT,
    /// FIXBIAS du mode 16 couleurs dans le manifeste.
    #[test]
    fn enterprise_roundtrip_palette_and_fixbias() {
        for (mode, ppb) in [
            ("sw-pixel2", 8u32),
            ("sw-pixel4", 4),
            ("sw-pixel16", 2),
            ("sw-pixel256", 1),
            ("sw-lpixel2", 8),
            ("sw-lpixel4", 4),
            ("sw-lpixel16", 2),
            ("sw-lpixel256", 1),
        ] {
            let mut p = project("enterprise", mode);
            let (_, m) = find_mode("enterprise", mode).unwrap();
            let size = p.sheets[0].sprites[0].size;
            let pens = 1u32 << (8 / ppb).min(4);
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for q in size.rect().points() {
                let v = if ppb == 1 {
                    enterprise::rgba_of_nick_byte(((q.x * 29 + q.y * 7) % 256) as u8).to_u32()
                } else {
                    ((q.x + 3 * q.y) as u32) % pens
                };
                f.paint(q, Ink::Color(v), Transparency::Mask);
                if (q.x + 2 * q.y) % 7 == 0 {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let files = run_export(&p, "ep-linear", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".eps")).unwrap();
            let per_frame = (size.width / ppb * size.height * 2) as usize;
            let decoded =
                enterprise::decode_frame(&data.bytes[..per_frame], size.width, size.height, ppb)
                    .unwrap();
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for (i, q) in size.rect().points().enumerate() {
                let want = frame.is_opaque(q, m.transparency).then(|| {
                    let v = frame.pixels.get(q).unwrap();
                    if ppb == 1 {
                        u32::from(enterprise::nick_byte_of_rgba(Rgba8::from_u32(v)).unwrap())
                    } else {
                        v
                    }
                });
                assert_eq!(decoded[i], want, "{mode} {q:?}");
            }
            let cc = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
            let pal = files.iter().find(|f| f.name.ends_with(".pal")).unwrap();
            assert_eq!(pal.bytes, enterprise::lpt_palette(&cc.codes).to_vec());
            let manifest = files
                .iter()
                .find(|f| f.bytes.starts_with(b"# Manifeste"))
                .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
                .unwrap();
            assert_eq!(
                manifest.contains("FIXBIAS (port &80) = 0"),
                ppb == 2,
                "{mode}"
            );
        }
        let e = find_exporter("ep-asm").unwrap();
        assert_eq!(
            e.status_for("enterprise", "sw-pixel16"),
            ExportStatus::EmulatorVerified
        );
        assert!(e.supports("enterprise", "sw-attr"));
    }

    /// `ep-asm memoire=64` : sans option ou avec `memoire=128`, programme
    /// d'exemple inchangé (Enterprise 128) ; avec `memoire=64`, segments &FD
    /// et &FE, image en &4000 et LPT en &9000 ; frame à la limite de la page
    /// 0 assemblée par sjasmplus dans les deux variantes et les neuf modes,
    /// frame d'une ligne de plus refusée.
    #[test]
    fn enterprise_ep64_example() {
        let opts_of = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let p = project("enterprise", "sw-pixel4");
        let example = |opts: &[&str]| {
            let files =
                run_export_with(&p, "ep-asm", &ExportScope::Project, &opts_of(opts)).unwrap();
            let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
            String::from_utf8(asm.bytes.clone()).unwrap()
        };
        let default = example(&[]);
        assert_eq!(default, example(&["memoire=128"]));
        assert!(default.contains("ld a, 0xFC "));
        assert!(default.contains("ld a, 0x05\n"));
        let ep64 = example(&["memoire=64"]);
        assert!(ep64.contains("ld a, 0xFD "));
        assert!(ep64.contains("ld a, 0xFE\n"));
        assert!(ep64.contains("0x00, 0x40, 0, 0 ; 256 lignes, image en &4000"));
        assert!(ep64.contains("ld a, 0xC9\n"));
        assert!(
            run_export_with(
                &p,
                "ep-asm",
                &ExportScope::Project,
                &opts_of(&["memoire=32"])
            )
            .is_err()
        );
        let sjasm = std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_ok();
        for m in sprite_hardware::profiles::enterprise::MODES {
            let l = sprite_hardware::profiles::enterprise::layout(m.id).unwrap();
            let attr = l.display == sprite_hardware::profiles::enterprise::NickDisplay::Attribute;
            let per = if attr { 3 } else { 2 };
            let wb = l.bytes_per_line.min(255);
            let h = (crate::asm::ep_com_frame_max(l.display) as u32 / (per * wb)).min(255);
            for (lines, fits) in [(h, true), (h + 1, false)] {
                let (_, mode) = find_mode("enterprise", m.id).unwrap();
                let size = sprite_core::Size::new(wb * l.pixels_per_byte, lines);
                let p = Project::new(
                    "Limite",
                    "enterprise",
                    m.id,
                    default_palette(mode),
                    size,
                    sprite_hardware::model::default_fill(mode),
                )
                .unwrap();
                for memoire in ["memoire=64", "memoire=128"] {
                    let files =
                        run_export_with(&p, "ep-asm", &ExportScope::Project, &opts_of(&[memoire]))
                            .unwrap();
                    let has = files.iter().any(|f| f.name == "exemple.asm");
                    assert_eq!(has, fits, "{} {lines} lignes {memoire}", m.id);
                    if !has || !sjasm {
                        continue;
                    }
                    let dir = std::env::temp_dir().join(format!(
                        "ex-ep-{}-{memoire}-{}",
                        m.id,
                        std::process::id()
                    ));
                    write_outputs(&dir, &files).unwrap();
                    let r = std::process::Command::new("sjasmplus")
                        .args(["--nologo", "exemple.asm"])
                        .current_dir(&dir)
                        .output()
                        .unwrap();
                    assert!(
                        r.status.success(),
                        "{} {memoire} : {}",
                        m.id,
                        String::from_utf8_lossy(&r.stdout)
                    );
                    std::fs::remove_dir_all(&dir).unwrap();
                }
            }
        }
    }

    /// Mode ATTRIBUTE : cellules (masque, attribut, motif) relues par le
    /// décodeur inverse ; cellule partiellement transparente refusée.
    #[test]
    fn enterprise_attribute_roundtrip() {
        let mut p = project("enterprise", "sw-attr");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            let cell = (q.x / 8 + q.y) as u32;
            // Deux couleurs par cellule ; une cellule sur trois transparente.
            let v = if q.x % 3 == 0 {
                cell % 16
            } else {
                (cell + 5) % 16
            };
            f.paint(q, Ink::Color(v), Transparency::Mask);
            if (q.x / 8 + q.y) % 3 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        assert!(!validate_project(&p).has_errors());
        let files = run_export(&p, "ep-linear", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".eps")).unwrap();
        let per_frame = (size.width / 8 * size.height * 3) as usize;
        let decoded =
            enterprise::decode_frame_attr(&data.bytes[..per_frame], size.width, size.height)
                .unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        // Comparaison des couleurs : deux index de même code (0 et 8, noirs
        // dans la palette par défaut) sont interchangeables.
        let code = |v: u32| p.palettes[0].entries[v as usize];
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| code(frame.pixels.get(q).unwrap()));
            assert_eq!(decoded[i].map(code), want, "{q:?}");
        }
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        f.paint(
            sprite_core::Point::new(1, 1),
            Ink::Erase,
            Transparency::Mask,
        );
        assert!(run_export(&p, "ep-linear", &ExportScope::Project).is_err());
    }

    /// Modes bitmap MSX2 : les données exportées se relisent par le décodeur
    /// inverse ; palette pour le port &9A (sauf SCREEN 8).
    #[test]
    fn msx2_bitmap_roundtrip_and_palette() {
        for (mode, ppb) in [
            ("sw-screen5", 2u32),
            ("sw-screen6", 4),
            ("sw-screen7", 2),
            ("sw-screen8", 1),
        ] {
            let mut p = project("msx2", mode);
            let (_, m) = find_mode("msx2", mode).unwrap();
            let size = p.sheets[0].sprites[0].size;
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for q in size.rect().points() {
                let v = if ppb == 1 {
                    // Couleurs 3-3-2 exactes.
                    let l3 = |v: i32| sprite_hardware::model::expand_level((v % 8) as u32, 3);
                    Rgba8::rgb(
                        l3(q.x),
                        l3(q.y),
                        sprite_hardware::model::expand_level((q.x % 4) as u32, 2),
                    )
                    .to_u32()
                } else {
                    ((q.x + 2 * q.y) as u32) % if ppb == 4 { 4 } else { 16 }
                };
                f.paint(q, Ink::Color(v), Transparency::Mask);
                if (q.x * 3 + q.y) % 7 == 0 {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let files = run_export(&p, "msx2-bitmap", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".m2b")).unwrap();
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            let per_frame = (size.width / ppb * size.height * 2) as usize;
            let decoded =
                msx2_bitmap::decode_frame(&data.bytes[..per_frame], size.width, size.height, ppb)
                    .unwrap();
            for (i, q) in size.rect().points().enumerate() {
                let want = frame.is_opaque(q, m.transparency).then(|| {
                    let v = frame.pixels.get(q).unwrap();
                    if ppb == 1 {
                        u32::from(msx2_bitmap::screen8_byte(Rgba8::from_u32(v)).unwrap())
                    } else {
                        v
                    }
                });
                assert_eq!(decoded[i], want, "{mode} {q:?}");
            }
            let pal = files.iter().find(|f| f.name.ends_with(".pal"));
            if ppb == 1 {
                assert!(pal.is_none(), "SCREEN 8 sans palette");
            } else {
                let cc = ColorContext::for_sprite(m, &p, &p.sheets[0].sprites[0]);
                assert_eq!(pal.unwrap().bytes, msx2_bitmap::encode_palette(&cc.codes));
            }
        }
        let e = find_exporter("msx2-bitmap").unwrap();
        assert!(!e.supports("msx2", "hw-sprite-m2"));
        assert!(e.supports("msx2plus", "sw-screen5"));
        assert!(e.supports("msx-turbo-r", "sw-screen8"));
    }

    /// Cartouche CPC Plus : une seule banque de 16 Ko. Une frame trop grande
    /// n'est pas tronquée en silence : pas de programme d'exemple, et le
    /// manifeste l'explique.
    #[test]
    fn cpc_plus_example_cartridge_is_omitted_when_too_large() {
        let (_, m) = find_mode("cpc-plus", "sw-mode0").unwrap();
        let p = Project::new(
            "Grand",
            "cpc-plus",
            "sw-mode0",
            default_palette(m),
            sprite_core::Size::new(160, 200),
            0,
        )
        .unwrap();
        let files = run_export(&p, "cpc-asm", &ExportScope::Project).unwrap();
        assert!(!files.iter().any(|f| f.name == "exemple.asm"));
        assert!(files.iter().any(|f| f.name.ends_with(".pal")));
        let manifest = files
            .iter()
            .find(|f| f.bytes.starts_with(b"# Manifeste"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap();
        assert!(
            manifest.contains("Pas de cartouche d'exemple"),
            "{manifest}"
        );
        // Taille par défaut : la cartouche est produite et n'inclut que la
        // première frame.
        let small = project("cpc-plus", "sw-mode0");
        let files = run_export(&small, "cpc-asm", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        assert!(
            text.contains(", 0, 256\n"),
            "16×16 mode 0 : 8 × 16 × 2 octets"
        );
        assert!(text.contains("ASSERT $ <= 0x4000"));
    }

    /// Modes repris du MSX2 (sprites matériels en mode 2, SCREEN 5 à 8) :
    /// MSX2+ et turbo R utilisent le même mode et les mêmes exporteurs ;
    /// seul le manifeste (qui nomme la machine) diffère.
    #[test]
    fn msx2_modes_are_shared_by_msx2plus_and_turbo_r() {
        let cases: [(&str, &[&str]); 5] = [
            ("hw-sprite-m2", &["msx2-sprites", "msx2-rom"]),
            ("sw-screen5", &["msx2-bitmap", "msx2-bitmap-asm"]),
            ("sw-screen6", &["msx2-bitmap", "msx2-bitmap-asm"]),
            ("sw-screen7", &["msx2-bitmap", "msx2-bitmap-asm"]),
            ("sw-screen8", &["msx2-bitmap", "msx2-bitmap-asm"]),
        ];
        let bytes = |v: &[OutputFile]| {
            v.iter()
                .filter(|f| !f.bytes.starts_with(b"# Manifeste"))
                .map(|f| (f.name.clone(), f.bytes.clone()))
                .collect::<Vec<_>>()
        };
        for (mode, ids) in cases {
            let mut base = project("msx2", mode);
            let size = base.sheets[0].sprites[0].size;
            let (_, m) = find_mode("msx2", mode).unwrap();
            let f = base
                .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
                .unwrap();
            for q in size.rect().points() {
                if (q.x + q.y) % 3 == 0 {
                    continue;
                }
                let v = if mode == "sw-screen8" {
                    let e = |v: u32, bits| sprite_hardware::model::expand_level(v, bits);
                    Rgba8::rgb(e(q.y as u32 % 8, 3), e(7, 3), e(q.x as u32 % 4, 2)).to_u32()
                } else if mode == "sw-screen6" {
                    1 + q.y as u32 % 3
                } else {
                    1 + q.y as u32 % 15
                };
                f.paint(q, Ink::Color(v), m.transparency);
            }
            for &id in ids {
                let want = bytes(&run_export(&base, id, &ExportScope::Project).unwrap());
                for machine in ["msx2plus", "msx-turbo-r"] {
                    assert!(find_mode(machine, mode).is_some(), "{machine} {mode}");
                    let mut p = base.clone();
                    p.machine = machine.into();
                    let e = find_exporter(id).unwrap();
                    assert!(e.supports(machine, mode), "{id} {machine} {mode}");
                    assert_eq!(e.status_for(machine, mode), ExportStatus::EmulatorVerified);
                    let got = run_export(&p, id, &ExportScope::Project).unwrap();
                    assert_eq!(bytes(&got), want, "{id} {machine} {mode}");
                }
            }
        }
    }

    /// Le turbo R a le même V9958 que le MSX2+ : mêmes octets YJK et même
    /// statut (cartouche exécutée sur FS-A1GT émulé).
    #[test]
    fn turbo_r_shares_msx2plus_yjk_bytes_with_its_own_status() {
        let mut plus = project("msx2plus", "sw-yjk");
        let f = plus
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for x in 0..4 {
            let (r, g, b) = sprite_hardware::yjk::to_rgb5(8 + 4 * x, 5, -7);
            let e = |v: u8| sprite_hardware::model::expand_level(v.into(), 5);
            let c = Rgba8::rgb(e(r), e(g), e(b));
            f.paint(Point::new(x, 0), Ink::Color(c.to_u32()), Transparency::Mask);
        }
        f.paint(Point::new(4, 1), Ink::Erase, Transparency::Mask);
        let mut turbo = plus.clone();
        turbo.machine = "msx-turbo-r".into();
        for id in ["msx2plus-yjk", "msx2plus-rom"] {
            let a = run_export(&plus, id, &ExportScope::Project);
            let b = run_export(&turbo, id, &ExportScope::Project);
            assert!(
                a.is_err() && b.is_err(),
                "{id} : groupe partiellement transparent accepté"
            );
        }
        // Groupe entier transparent : conforme.
        let ft = turbo
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for x in 5..8 {
            ft.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
        }
        let fp = plus
            .frame_mut(SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for x in 5..8 {
            fp.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
        }
        for id in ["msx2plus-yjk", "msx2plus-rom"] {
            let a = run_export(&plus, id, &ExportScope::Project).unwrap();
            let b = run_export(&turbo, id, &ExportScope::Project).unwrap();
            // Le manifeste nomme la machine : seules les données et le code
            // doivent être identiques.
            let bytes = |v: &[OutputFile]| {
                v.iter()
                    .filter(|f| !f.bytes.starts_with(b"# Manifeste"))
                    .map(|f| (f.name.clone(), f.bytes.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(bytes(&a).len() + 1, a.len(), "{id} : un seul manifeste");
            assert_eq!(bytes(&a), bytes(&b), "{id}");
        }
        let yjk = find_exporter("msx2plus-yjk").unwrap();
        let rom = find_exporter("msx2plus-rom").unwrap();
        assert_eq!(
            yjk.status_for("msx2plus", "sw-yjk"),
            ExportStatus::EmulatorVerified
        );
        // Cartouche exécutée sur FS-A1GT émulé, en Z80 et en R800
        // (`sprite-verify turbor`).
        assert_eq!(
            yjk.status_for("msx-turbo-r", "sw-yjk"),
            ExportStatus::EmulatorVerified
        );
        assert_eq!(
            rom.status_for("msx-turbo-r", "sw-yjk"),
            ExportStatus::EmulatorVerified
        );
        assert!(yjk.supports("msx-turbo-r", "sw-yjk"));
        assert!(!yjk.supports("msx-turbo-r", "hw-sprite-m2"));
    }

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
    fn zx_asm_export_assembles() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        let p = project("zx-spectrum", "sw-attr8x8");
        let files = run_export(&p, "zx-asm", &ExportScope::Project).unwrap();
        let dir = std::env::temp_dir().join(format!("zx-asm-export-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let out = std::process::Command::new("sjasmplus")
            .args(["--nologo", "exemple.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(dir.join("exemple.sna").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn example_programs_assemble() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for (machine, mode, id, out) in [
            ("cpc", "sw-mode0", "cpc-asm", "exemple.sna"),
            ("cpc-plus", "hw-sprite-x2", "cpcplus-cpr", "exemple.cpr"),
            ("cpc-plus", "sw-mode0", "cpc-asm", "exemple.cpr"),
            ("cpc-plus", "sw-mode1", "cpc-asm", "exemple.cpr"),
            ("cpc-plus", "sw-mode2", "cpc-asm", "exemple.cpr"),
            ("msx2", "sw-screen5", "msx2-bitmap-asm", "exemple.rom"),
            ("msx2", "sw-screen6", "msx2-bitmap-asm", "exemple.rom"),
            ("msx2", "sw-screen7", "msx2-bitmap-asm", "exemple.rom"),
            ("msx2", "sw-screen8", "msx2-bitmap-asm", "exemple.rom"),
            ("enterprise", "sw-pixel2", "ep-asm", "exemple.com"),
            ("enterprise", "sw-pixel4", "ep-asm", "exemple.com"),
            ("enterprise", "sw-pixel16", "ep-asm", "exemple.com"),
            ("enterprise", "sw-pixel256", "ep-asm", "exemple.com"),
            ("enterprise", "sw-lpixel2", "ep-asm", "exemple.com"),
            ("enterprise", "sw-lpixel256", "ep-asm", "exemple.com"),
            ("enterprise", "sw-attr", "ep-asm", "exemple.com"),
            ("msx1", "hw-sprite", "msx1-rom", "exemple.rom"),
            ("msx2", "hw-sprite-m2", "msx2-rom", "exemple.rom"),
            ("sam-coupe", "sw-mode4", "sam-asm", "exemple.sbt"),
            ("sam-coupe", "sw-mode1", "sam-asm", "exemple.sbt"),
            ("sam-coupe", "sw-mode2", "sam-asm", "exemple.sbt"),
            ("sam-coupe", "sw-mode3", "sam-asm", "exemple.sbt"),
            ("msx2plus", "sw-yjk", "msx2plus-rom", "exemple.rom"),
            ("msx-turbo-r", "sw-yjk", "msx2plus-rom", "exemple.rom"),
            ("msx2plus", "sw-yae", "msx2plus-yae-asm", "exemple.rom"),
            ("msx-turbo-r", "sw-yae", "msx2plus-yae-asm", "exemple.rom"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, id, &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-{id}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{id}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            assert!(dir.join(out).exists(), "{id}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn next_example_assembles() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for mode in ["hw-sprite-8bit", "hw-sprite-4bit"] {
            let p = project("spectrum-next", mode);
            let files = run_export(&p, "next-nex", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-next-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "--zxnext", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let nex = std::fs::read(dir.join("exemple.nex")).unwrap();
            assert_eq!(&nex[..4], b"Next", "en-tête NEX");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Projet Next composé 32×32 : tuiles (0, 0) ancre d'offset 0, (1, 0)
    /// d'offset 1, (0, 1) d'offset 2, (1, 1) d'offset 3 ; un pixel par tuile
    /// dans la tranche de la tuile (frame 0), frame 1 transparente.
    fn next_composite_project(mode: &str) -> Project {
        let mut p = project("spectrum-next", mode);
        let four = mode == "hw-composite-4bit";
        let offsets: [u8; 4] = if four { [0, 1, 2, 3] } else { [0; 4] };
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(sprite_hardware::compose::next_stack(
            &[
                (0, 0, offsets[0]),
                (1, 0, offsets[1]),
                (0, 1, offsets[2]),
                (1, 1, offsets[3]),
            ],
            false,
        ));
        let f = &mut s.animations[0].frames[0];
        let px: [(i32, i32, u32); 4] = if four {
            [(0, 0, 5), (16, 0, 23), (0, 16, 33), (17, 17, 63)]
        } else {
            [(0, 0, 5), (16, 0, 23), (0, 16, 33), (17, 17, 200)]
        };
        for (x, y, v) in px {
            f.pixels.set(Point::new(x, y), v);
        }
        p
    }

    #[test]
    fn next_composite_sprites_reference_vectors() {
        // 4 bits : un motif de 128 octets par tuile, offsets 0 à 3.
        let p = next_composite_project("hw-composite-4bit");
        let files = run_export(&p, "next-sprites", &ExportScope::Project).unwrap();
        let get = |ext: &str| &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
        let spr = get(".spr");
        assert_eq!(spr.len(), 2 * 4 * 128);
        // Quartet fort = pixel de gauche ; quartet bas de l'index seulement.
        assert_eq!(spr[0], 0x53);
        assert_eq!(spr[128], 0x73);
        assert_eq!(spr[256], 0x13);
        assert_eq!(spr[384 + 8], 0x3F);
        assert!(spr[512..].iter().all(|&b| b == 0x33));
        let att = get(".att");
        assert_eq!(
            att[..20],
            [
                0x00, 0x00, 0x00, 0xC0, 0x80, // ancre, motif 0, offset 0, H = 1
                0x10, 0x00, 0x10, 0xC0, 0x60, // relatif (+16, 0), motif 1, offset 1
                0x00, 0x10, 0x20, 0xC1, 0x40, // relatif (0, +16), motif 2, offset 2
                0x10, 0x10, 0x30, 0xC1, 0x60, // relatif (+16, +16), motif 3, offset 3
            ]
        );
        // Frame 1 : motifs 4 à 7.
        assert_eq!(att[20..25], [0x00, 0x00, 0x00, 0xC2, 0x80]);
        assert_eq!(att.len(), 40);
        assert_eq!(get(".nxp").len(), 512);
        // 8 bits : un motif de 256 octets par tuile, index bruts.
        let p = next_composite_project("hw-composite-8bit");
        let files = run_export(&p, "next-sprites", &ExportScope::Project).unwrap();
        let get = |ext: &str| &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
        let spr = get(".spr");
        assert_eq!(spr.len(), 2 * 4 * 256);
        assert_eq!((spr[0], spr[1], spr[256], spr[512]), (5, 0xE3, 23, 33));
        assert_eq!(spr[768 + 17], 200);
        assert_eq!(
            get(".att")[..10],
            [0x00, 0x00, 0x00, 0xC0, 0x00, 0x10, 0x00, 0x00, 0xC1, 0x40]
        );
    }

    #[test]
    fn next_composite_export_is_refused_when_a_pixel_leaves_its_slice() {
        let mut p = next_composite_project("hw-composite-4bit");
        // Index 23 (tranche 1) dans la tuile (0, 0) d'offset 0.
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(2, 2), 23);
        for id in ["next-sprites", "next-nex"] {
            assert!(
                matches!(
                    run_export(&p, id, &ExportScope::Project),
                    Err(FormatError::NotCompliant { .. })
                ),
                "{id}"
            );
        }
        // Tuile omise : un pixel dans sa case est refusé.
        let mut p = next_composite_project("hw-composite-8bit");
        p.sheets[0].sprites[0].layers = Some(sprite_hardware::compose::next_stack(
            &[(0, 0, 0), (1, 0, 0), (0, 1, 0)],
            true,
        ));
        assert!(matches!(
            run_export(&p, "next-sprites", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        // Sans ce pixel, le groupe unifié de 3 tuiles est exporté (bit T).
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(17, 17), 0xE3);
        let files = run_export(&p, "next-sprites", &ExportScope::Project).unwrap();
        let att = &files
            .iter()
            .find(|f| f.name.ends_with(".att"))
            .unwrap()
            .bytes;
        assert_eq!(att.len(), 2 * 3 * 5);
        assert_eq!(att[4], 0x20);
    }

    #[test]
    fn next_composite_example_assembles() {
        let p = next_composite_project("hw-composite-4bit");
        let files = run_export(&p, "next-nex", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        // Deux frames côte à côte : 8 sprites, 40 octets d'attributs.
        assert!(text.contains("ld b, 40"), "{text}");
        assert!(text.contains("db $28, $28, $00, $C0, $80"), "{text}");
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for mode in ["hw-composite-8bit", "hw-composite-4bit"] {
            let p = next_composite_project(mode);
            let files = run_export(&p, "next-nex", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-next-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "--zxnext", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let nex = std::fs::read(dir.join("exemple.nex")).unwrap();
            assert_eq!(&nex[..4], b"Next", "en-tête NEX");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Méta-sprite CPC Plus ou RP6502 (ADR-060) : un pixel dans chaque case
    /// d'une grille de 2×2 tuiles (frame 0), frame 1 transparente ; la tuile
    /// (1, 1) est omise de la pile si `omit` (son pixel est alors effacé).
    fn meta_project(machine: &str, mode: &str, omit: bool) -> Project {
        let (_, m) = find_mode(machine, mode).unwrap();
        let rule = m.composition.unwrap();
        let side = rule.tile_size().unwrap().width as i32;
        let size = sprite_core::Size::new(2 * side as u32, 2 * side as u32);
        let mut p = Project::new("Démo", machine, mode, default_palette(m), size, 0).unwrap();
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        let mut stack = sprite_hardware::compose::tile_grid(rule, s.size);
        if omit {
            stack.layers.pop();
        }
        s.layers = Some(stack);
        let f = &mut s.animations[0].frames[0];
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(side + 1, 0), 1);
        f.pixels.set(Point::new(2, side + 2), 1);
        if !omit {
            f.pixels.set(Point::new(side + 3, side + 3), 1);
        }
        p
    }

    /// Amiga AGA, colonnes attachées de 32 pixels (ADR-063) : objet de 128×1
    /// dont la colonne 2 (vide) est omise ; vecteur de référence (unités de 4
    /// octets, HSTART35 = $200 + 128·c), décodage inverse, manifeste (FMODE,
    /// banque OSPRM, option `osprm`), `.pal` ; une colonne de 16 pixels donne
    /// les octets de `hw-sprite-attached-16`.
    #[test]
    fn aga_attached_columns_reference_vectors() {
        let mut p = project("amiga-aga", "hw-composite-32");
        let rule = find_mode("amiga-aga", "hw-composite-32")
            .unwrap()
            .1
            .composition
            .unwrap();
        {
            let s = &mut p.sheets[0].sprites[0];
            *s = sprite_core::Sprite::new("objet", sprite_core::Size::new(128, 1), 0).unwrap();
            let f = &mut s.animations[0].frames[0];
            f.pixels.set(Point::new(0, 0), 1);
            f.pixels.set(Point::new(33, 0), 6);
            f.pixels.set(Point::new(127, 0), 15);
            let kept = sprite_hardware::compose::omit_empty_tiles(
                rule,
                &sprite_hardware::compose::tile_grid(rule, s.size),
                s,
            );
            s.layers = Some(kept);
        }
        p.assign_ids();
        let files = run_export(&p, "amiga-aga-sprite", &ExportScope::Project).unwrap();
        let spr = &files
            .iter()
            .find(|f| f.name.ends_with(".spr"))
            .unwrap()
            .bytes;
        // 3 colonnes × 2 structures × (2 + 2·1 + 2) unités de 4 octets.
        assert_eq!(spr.len(), 3 * 2 * 24);
        #[rustfmt::skip]
        let want: [u8; 144] = [
            // Colonne 0 (HSTART35 $200) : pair (pixel 0 d'index 1), impair (ATTACH).
            0x2C, 0x40, 0, 0, 0x2D, 0x00, 0, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0x2C, 0x40, 0, 0, 0x2D, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            // Colonne 1 (HSTART35 $280) : pixel 1 d'index 6 = %0110.
            0x2C, 0x50, 0, 0, 0x2D, 0x00, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0x2C, 0x50, 0, 0, 0x2D, 0x80, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            // Case 3 (HSTART35 $380) : pixel 31 d'index 15.
            0x2C, 0x70, 0, 0, 0x2D, 0x00, 0, 0, 0, 0, 0, 0x01, 0, 0, 0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0,
            0x2C, 0x70, 0, 0, 0x2D, 0x80, 0, 0, 0, 0, 0, 0x01, 0, 0, 0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(spr.as_slice(), &want);
        // Décodeur inverse : la paire de la case 3 redonne sa colonne.
        let (_, lo) = amiga::decode_sprite_aga(&spr[96..120], 32).unwrap();
        let (_, hi) = amiga::decode_sprite_aga(&spr[120..144], 32).unwrap();
        let col: Vec<u32> = lo.iter().zip(&hi).map(|(l, h)| l | h << 2).collect();
        assert_eq!(col[31], 15);
        assert_eq!(col.iter().filter(|&&v| v != 0).count(), 1);
        assert!(files.iter().any(|f| f.name.ends_with(".pal")));
        let manifest = |files: &[OutputFile]| {
            files
                .iter()
                .find(|f| f.name.ends_with(".manifest.txt"))
                .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
                .unwrap()
        };
        let m = manifest(&files);
        for needle in [
            "FMODE bits 3–2 = $0004",
            "unité de lecture 4 octets",
            "colonne 2 → sprites 2(n+2) et 2(n+2)+1 (ATTACH) : Tuile (3, 0) ; HSTART35 = $380 (+96 pixels), VSTART = $2C",
            "3 colonne(s) = 6 canaux DMA ; structures de 24 octets chacune",
            "banque OSPRM = 1 (BPLCON4 = $0011",
            "registre 16 + i avec BPLCON4 = $0011",
        ] {
            assert!(m.contains(needle), "{needle}\n{m}");
        }
        // Autre banque : seuls les numéros de registres changent.
        let opts = ExportOptions::parse(["osprm=3"]).unwrap();
        let other = run_export_with(&p, "amiga-aga-sprite", &ExportScope::Project, &opts).unwrap();
        assert_eq!(
            other
                .iter()
                .find(|f| f.name.ends_with(".spr"))
                .unwrap()
                .bytes,
            *spr
        );
        let m = manifest(&other);
        assert!(m.contains("registre 48 + i avec BPLCON4 = $0013"), "{m}");
        let bad = ExportOptions::parse(["osprm=16"]).unwrap();
        assert!(run_export_with(&p, "amiga-aga-sprite", &ExportScope::Project, &bad).is_err());
        // Sprites simples : option refusée (ESPRM joue aussi).
        let simple = project("amiga-aga", "hw-sprite-32");
        assert!(
            run_export_with(&simple, "amiga-aga-sprite", &ExportScope::Project, &opts).is_err()
        );
        // Pixel dans la colonne omise : export refusé.
        let mut wrong = p.clone();
        wrong.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(70, 0), 2);
        assert!(run_export(&wrong, "amiga-aga-sprite", &ExportScope::Project).is_err());
        // Colonne unique de 16 pixels : octets de la paire attachée simple.
        let mut one = project("amiga-aga", "hw-composite-16");
        one.sheets[0].sprites[0] =
            sprite_core::Sprite::new("s", sprite_core::Size::new(16, 3), 0).unwrap();
        one.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(5, 2), 9);
        one.assign_ids();
        let mut attached = one.clone();
        attached.mode = "hw-sprite-attached-16".into();
        let spr = |p: &Project| {
            run_export(p, "amiga-aga-sprite", &ExportScope::Project)
                .unwrap()
                .into_iter()
                .find(|f| f.name.ends_with(".spr"))
                .unwrap()
                .bytes
        };
        assert_eq!(spr(&one), spr(&attached));
    }

    /// Amiga, colonnes attachées (ADR-061) : objet de 64×2 dont la colonne 2
    /// (vide) est omise ; vecteur de référence des mots de contrôle et des
    /// données de chaque paire, décodage inverse, manifeste ; un sprite de 16
    /// pixels donne les mêmes octets que le mode `hw-sprite-attached`.
    #[test]
    fn amiga_attached_columns_reference_vectors() {
        let mut p = project("amiga-ocs", "hw-composite");
        let rule = find_mode("amiga-ocs", "hw-composite")
            .unwrap()
            .1
            .composition
            .unwrap();
        {
            let s = &mut p.sheets[0].sprites[0];
            *s = sprite_core::Sprite::new("objet", sprite_core::Size::new(64, 2), 0).unwrap();
            let f = &mut s.animations[0].frames[0];
            f.pixels.set(Point::new(0, 0), 1);
            f.pixels.set(Point::new(17, 1), 6);
            f.pixels.set(Point::new(63, 0), 15);
            s.animations[0].duplicate_frame(0).unwrap();
            let kept = sprite_hardware::compose::omit_empty_tiles(
                rule,
                &sprite_hardware::compose::tile_grid(rule, s.size),
                s,
            );
            s.layers = Some(kept);
        }
        p.assign_ids();
        let files = run_export(&p, "amiga-sprite", &ExportScope::Project).unwrap();
        let spr = &files
            .iter()
            .find(|f| f.name.ends_with(".spr"))
            .unwrap()
            .bytes;
        // 2 frames × 3 colonnes × 2 structures × (2 + 2·2 + 2 mots).
        assert_eq!(spr.len(), 2 * 3 * 2 * 16);
        let words: Vec<u16> = spr
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        #[rustfmt::skip]
        let frame: [u16; 48] = [
            // Colonne 0 (HSTART $80) : pair, impair (ATTACH).
            0x2C40, 0x2E00, 0x8000, 0x0000, 0x0000, 0x0000, 0, 0,
            0x2C40, 0x2E80, 0x0000, 0x0000, 0x0000, 0x0000, 0, 0,
            // Colonne 1 (HSTART $90) : pixel (1, 1) d'index 6 = %0110.
            0x2C48, 0x2E00, 0x0000, 0x0000, 0x0000, 0x4000, 0, 0,
            0x2C48, 0x2E80, 0x0000, 0x0000, 0x4000, 0x0000, 0, 0,
            // Colonne de la case 3 (HSTART $B0) : pixel (15, 0) d'index 15.
            0x2C58, 0x2E00, 0x0001, 0x0001, 0x0000, 0x0000, 0, 0,
            0x2C58, 0x2E80, 0x0001, 0x0001, 0x0000, 0x0000, 0, 0,
        ];
        assert_eq!(&words[..48], &frame);
        assert_eq!(&words[48..], &frame);
        // Décodeur inverse : la paire de la case 3 redonne sa colonne.
        let decoded = amiga::decode_attached(&spr[64..80], &spr[80..96]).unwrap();
        assert_eq!(decoded[15], 15);
        assert_eq!(decoded.iter().filter(|&&v| v != 0).count(), 1);
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap();
        assert!(
            manifest.contains(
                "colonne 2 → sprites 2(n+2) et 2(n+2)+1 (ATTACH) : Tuile (3, 0) ; HSTART = $0B0 (+48), VSTART = $2C"
            ),
            "{manifest}"
        );
        assert!(
            manifest.contains("3 colonne(s) = 6 canaux DMA"),
            "{manifest}"
        );
        assert!(manifest.contains("COLOR17–31"), "{manifest}");
        // Colonne omise contenant un pixel : export refusé.
        let mut bad = p.clone();
        bad.sheets[0].sprites[0].animations[0].frames[1]
            .pixels
            .set(Point::new(40, 0), 2);
        assert!(run_export(&bad, "amiga-sprite", &ExportScope::Project).is_err());
        // Sprite de 16 pixels : mêmes octets que la paire attachée simple.
        let mut one = project("amiga-ocs", "hw-composite");
        one.sheets[0].sprites[0] =
            sprite_core::Sprite::new("s", sprite_core::Size::new(16, 3), 0).unwrap();
        one.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(5, 2), 9);
        one.assign_ids();
        let mut attached = one.clone();
        attached.mode = "hw-sprite-attached".into();
        let spr = |p: &Project| {
            run_export(p, "amiga-sprite", &ExportScope::Project)
                .unwrap()
                .into_iter()
                .find(|f| f.name.ends_with(".spr"))
                .unwrap()
                .bytes
        };
        assert_eq!(spr(&one), spr(&attached));
    }

    #[test]
    fn cpcplus_meta_sprite_reference_vectors() {
        let p = meta_project("cpc-plus", "hw-composite-x2", false);
        let files = run_export(&p, "cpcplus-asic", &ExportScope::Project).unwrap();
        let asp = &files
            .iter()
            .find(|f| f.name.ends_with(".asp"))
            .unwrap()
            .bytes;
        // 2 frames × 4 tuiles × 256 octets ; un pixel par octet, ligne de 16.
        assert_eq!(asp.len(), 2 * 4 * 256);
        assert_eq!((asp[0], asp[256 + 1], asp[512 + 2 * 16 + 2]), (1, 1, 1));
        assert_eq!(asp[768 + 3 * 16 + 3], 1);
        assert_eq!(asp.iter().filter(|&&b| b != 0).count(), 4);
        let manifest = String::from_utf8_lossy(
            &files
                .iter()
                .find(|f| f.name.ends_with(".txt"))
                .unwrap()
                .bytes,
        )
        .into_owned();
        // ×2 : une colonne de tuiles = 32 pixels du mode 2.
        assert!(
            manifest.contains(
                "tuile 1 → sprite n+1 : Tuile (1, 0) ; X + 32 pixels du mode 2, Y + 0 lignes"
            ),
            "{manifest}"
        );
        assert!(
            manifest.contains(
                "tuile 3 → sprite n+3 : Tuile (1, 1) ; X + 32 pixels du mode 2, Y + 16 lignes"
            ),
            "{manifest}"
        );
        assert!(manifest.contains("&09"));
        // Tuile omise : 3 tuiles par frame.
        let p = meta_project("cpc-plus", "hw-composite-x2", true);
        let files = run_export(&p, "cpcplus-asic", &ExportScope::Project).unwrap();
        assert_eq!(files[0].bytes.len(), 2 * 3 * 256);
        // Un pixel dans la case omise : export refusé.
        let mut p = meta_project("cpc-plus", "hw-composite-x2", true);
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(20, 20), 1);
        for id in ["cpcplus-asic", "cpcplus-cpr"] {
            assert!(
                matches!(
                    run_export(&p, id, &ExportScope::Project),
                    Err(FormatError::NotCompliant { .. })
                ),
                "{id}"
            );
        }
    }

    /// `cpcplus-basic` (ADR-062) : les `DATA` redonnent octet pour octet le
    /// `.asp` et le `.pal` de `cpcplus-asic` ; en-tête, nombre de tuiles par
    /// frame, décalages ; disquette ; limites (16 sprites de l'ASIC, palette
    /// commune, option frames).
    /// Projet AMOS : 2 frames distinctes, pixels transparents et toutes les
    /// valeurs non nulles du mode (index 1… ; couleurs directes en HAM6).
    fn amos_project(mode: &str) -> Project {
        let mut p = project("amiga-ocs", mode);
        let t = find_mode("amiga-ocs", mode).unwrap().1.transparency;
        let n = p.palettes[0].entries.len().max(2) as u32;
        let ham = mode == "sw-ham6";
        let base = p.palettes[0].entries.clone();
        let size = p.sheets[0].sprites[0].size;
        for (k, frame) in p.sheets[0].sprites[0].animations[0]
            .frames
            .iter_mut()
            .enumerate()
        {
            for q in size.rect().points() {
                let ink = if (q.x + 2 * q.y + k as i32) % 5 == 0 {
                    Ink::Erase
                } else if ham {
                    // Couleurs de base (accessibles après tout pixel transparent).
                    let c = base[1 + (q.x as usize + 3 * q.y as usize + k) % (base.len() - 1)].0;
                    let v = |s: u32| ((c >> s & 15) * 17) as u8;
                    Ink::Color(Rgba8::new(v(8), v(4), v(0), 255).to_u32())
                } else {
                    Ink::Color(1 + (q.x as u32 + 3 * q.y as u32 + k as u32) % (n - 1))
                };
                frame.paint(q, ink, t);
            }
        }
        p
    }

    #[test]
    fn amiga_amos_exports() {
        use crate::basic::amos::bank::{parse_amos_file, parse_sprite_bank};
        use crate::basic::amos::tokenize::list_source;
        use crate::native::adf::read_ofs;
        let e = find_exporter("amiga-amos").unwrap();
        assert!(e.is_basic_program());
        assert!(!e.supports("amiga-aga", "hw-sprite-16"));
        assert!(!e.supports("amiga-aga", "sw-lores256"));
        for (mode, depth, sprites) in [
            ("hw-sprite", 2, true),
            ("hw-sprite-attached", 4, true),
            ("hw-composite", 4, true),
            ("sw-lores16", 4, false),
            ("sw-lores32", 5, false),
            ("sw-hires16", 4, false),
            ("sw-ehb", 6, false),
            ("sw-ham6", 6, false),
        ] {
            assert!(e.supports("amiga-ocs", mode), "{mode}");
            let p = amos_project(mode);
            let files = run_export(&p, "amiga-amos", &ExportScope::Project).unwrap();
            let get = |ext: &str| &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
            let amos = parse_amos_file(get(".AMOS")).unwrap();
            assert!(!amos.tested(), "{mode}");
            assert_eq!(amos.banks, vec![get(".abk").clone()], "{mode}");
            let listing = String::from_utf8(get("_amos.txt").clone()).unwrap();
            let listed: String = list_source(&amos.source)
                .unwrap()
                .lines()
                .map(|l| format!("{}\n", l.trim_end()))
                .collect();
            assert_eq!(listed, listing, "{mode}");
            assert!(listing.is_ascii());
            // Banque : images = frames (décodeur inverse), largeur arrondie à 16.
            let (images, palette, _) = parse_sprite_bank(get(".abk")).unwrap();
            let sprite = &p.sheets[0].sprites[0];
            let cc = ColorContext::for_sprite(find_mode("amiga-ocs", mode).unwrap().1, &p, sprite);
            assert_eq!(images.len(), 2, "{mode}");
            for (img, frame) in images.iter().zip(&sprite.animations[0].frames) {
                assert_eq!(img.depth, depth, "{mode}");
                let w = frame.size().width as usize;
                assert_eq!(usize::from(img.width), w.div_ceil(16) * 16);
                let got = img.indices();
                let ctx_values: Vec<u32> = if mode == "sw-ham6" {
                    amiga_planar::ham_values(
                        sprite_hardware::ham::HamMode::Ham6,
                        frame,
                        &sprite_hardware::ham::base_codes(
                            sprite_hardware::ham::HamMode::Ham6,
                            &cc.base,
                        ),
                        Transparency::Mask,
                    )
                    .unwrap()
                    .iter()
                    .map(|v| v.unwrap_or(0))
                    .collect()
                } else {
                    let t = find_mode("amiga-ocs", mode).unwrap().1.transparency;
                    amiga_planar::index_values(frame, t)
                        .iter()
                        .map(|v| v.unwrap_or(0))
                        .collect()
                };
                for (i, v) in ctx_values.iter().enumerate() {
                    let row = i / w;
                    assert_eq!(got[row * usize::from(img.width) + i % w], *v, "{mode} {i}");
                }
            }
            // Palette : registres 17–31 (sprites) ou de l'écran (bobs).
            if sprites {
                assert!(palette[..17].iter().all(|&c| c == 0), "{mode}");
                assert_eq!(u32::from(palette[17]), cc.codes[1].0, "{mode}");
                if mode == "hw-sprite" {
                    assert_eq!(palette[17..20], palette[29..32]);
                    assert!(listing.contains("\nGet Sprite Palette $EEEE0000\n"));
                } else {
                    assert_eq!(u32::from(palette[31]), cc.codes[15].0, "{mode}");
                    assert!(listing.contains("\nGet Sprite Palette $FFFE0000\n"));
                }
                assert!(listing.contains("Sprite 0,X Hard(X),Y Hard(Y),I"));
            } else {
                let regs = if mode == "sw-ham6" {
                    &cc.base
                } else {
                    &cc.codes
                };
                assert_eq!(u32::from(palette[1]), regs[1].0, "{mode}");
                assert!(listing.contains("\nGet Sprite Palette\nDouble Buffer\n"));
                assert!(listing.contains("Bob 1,X,Y,I"));
                // Toutes les frames ont des pixels transparents : pas de No Mask.
                assert!(!listing.contains("No Mask"), "{mode}");
            }
            // Disquette de données : les trois fichiers, à l'identique.
            let adf = read_ofs(get(".adf")).unwrap();
            let file = |n: &str| {
                adf.iter()
                    .find(|x| x.path == n)
                    .and_then(|x| x.data.clone())
            };
            assert_eq!(file("Sprites.AMOS").as_ref(), Some(get(".AMOS")), "{mode}");
            assert_eq!(file("Sprites.abk").as_ref(), Some(get(".abk")));
            assert_eq!(file("Sprites.txt").as_ref(), Some(get("_amos.txt")));
            // Déterminisme.
            let again = run_export(&p, "amiga-amos", &ExportScope::Project).unwrap();
            assert_eq!(again, files, "{mode}");
        }
    }

    /// Sprite matériel de plus de 126 lignes : `Set Sprite Buffer` à la plus
    /// petite valeur suffisante, avant `Screen Open`, dans les deux
    /// versions ; rien de changé jusqu'à 126 lignes.
    #[test]
    fn amiga_amos_tall_sprites() {
        use crate::basic::amos::MAX_SPRITE_HEIGHT;
        for id in ["amiga-amos", "amiga-amospro"] {
            for (h, ssb) in [
                (126, None),
                (127, Some(129)),
                (MAX_SPRITE_HEIGHT, Some(MAX_SPRITE_HEIGHT + 2)),
            ] {
                let (_, m) = find_mode("amiga-ocs", "hw-sprite").unwrap();
                let fill = sprite_hardware::model::default_fill(m);
                let size = sprite_core::Size::new(16, h.into());
                let mut p = Project::new(
                    "Haut",
                    "amiga-ocs",
                    "hw-sprite",
                    default_palette(m),
                    size,
                    fill,
                )
                .unwrap();
                let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
                f.paint(
                    Point::new(3, i32::from(h) - 1),
                    Ink::Color(1),
                    m.transparency,
                );
                let files = run_export(&p, id, &ExportScope::Project).unwrap();
                let text = String::from_utf8_lossy(&files[2].bytes).into_owned();
                match ssb {
                    None => assert!(!text.contains("Set Sprite Buffer"), "{text}"),
                    Some(n) => assert!(
                        text.contains(&format!("\nSet Sprite Buffer {n}\nScreen Open ")),
                        "{text}"
                    ),
                }
                let y = (256 - i32::from(h)) / 2;
                assert!(text.contains(&format!(" : Y={y} : ")), "{text}");
                let manifest = files
                    .iter()
                    .find(|f| f.name.ends_with("manifest.txt"))
                    .unwrap();
                let manifest = String::from_utf8_lossy(&manifest.bytes);
                assert_eq!(
                    manifest.contains(" avant Screen Open : tampon des sprites agrandi"),
                    ssb.is_some(),
                    "{manifest}"
                );
                if let Some(n) = ssb {
                    assert!(manifest.contains(&format!("\nSet Sprite Buffer {n} avant")));
                }
            }
        }
        // Juste au-dessus de la borne : refusé (profil et exporteur).
        let (_, m) = find_mode("amiga-ocs", "hw-sprite-attached").unwrap();
        let fill = sprite_hardware::model::default_fill(m);
        let size = sprite_core::Size::new(16, u32::from(MAX_SPRITE_HEIGHT) + 1);
        let p = Project::new(
            "Haut",
            "amiga-ocs",
            "hw-sprite-attached",
            default_palette(m),
            size,
            fill,
        );
        let p = p.unwrap();
        for id in ["amiga-amos", "amiga-amospro"] {
            let err = run_export(&p, id, &ExportScope::Project)
                .unwrap_err()
                .to_string();
            assert!(err.contains("257"), "{id} : {err}");
        }
    }

    #[test]
    fn amiga_amos_refusals_and_options() {
        // Index 0 opaque à côté de pixels transparents : refusé (masque des bobs).
        let mut p = amos_project("sw-lores32");
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(1)).unwrap();
        f.paint(Point::new(1, 0), Ink::Color(0), Transparency::Mask);
        let err = run_export(&p, "amiga-amos", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("(1, 0)"), "{err}");
        // Frame entièrement opaque : index 0 admis, image dessinée sans masque.
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(1)).unwrap();
        for q in size.rect().points() {
            if !f.is_opaque(q, Transparency::Mask) {
                f.paint(q, Ink::Color(0), Transparency::Mask);
            }
        }
        let files = run_export(&p, "amiga-amos", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[2].bytes).into_owned();
        assert!(text.contains("\nNo Mask 2\n"), "{text}");
        // Sprites matériels : l'index 0 est toujours transparent.
        let p = amos_project("hw-sprite-attached");
        let o = ExportOptions::parse(["frames=1-1", "exemple=non"]).unwrap();
        let files = run_export_with(&p, "amiga-amos", &ExportScope::Project, &o).unwrap();
        let text = String::from_utf8_lossy(&files[2].bytes).into_owned();
        assert!(
            text.contains("images 1 a 1") && !text.contains("\nDo\n"),
            "{text}"
        );
        // Deux sprites aux couleurs différentes : une seule palette par banque.
        let mut p = amos_project("hw-sprite");
        let mut other = p.sheets[0].sprites[0].clone();
        other.name = "autre".into();
        p.sheets[0].sprites.push(other);
        assert!(run_export(&p, "amiga-amos", &ExportScope::Project).is_ok());
        let mut pal = p.palettes[0].clone();
        pal.entries[1] = HwColor(0x0F0);
        p.palettes.push(pal);
        p.sheets[0].sprites[1].palette = 1;
        let err = run_export(&p, "amiga-amos", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("autre"), "{err}");
    }

    /// Projet STOS : deux frames, pixels transparents en motif, index 1 à
    /// n − 1.
    fn stos_project(machine: &str, mode: &str) -> Project {
        let mut p = project(machine, mode);
        let n = p.palettes[0].entries.len() as u32;
        let size = p.sheets[0].sprites[0].size;
        for (k, frame) in p.sheets[0].sprites[0].animations[0]
            .frames
            .iter_mut()
            .enumerate()
        {
            for q in size.rect().points() {
                let ink = if (q.x + 2 * q.y + k as i32) % 5 == 0 {
                    Ink::Erase
                } else {
                    Ink::Color(1 + (q.x as u32 + 3 * q.y as u32 + k as u32) % (n - 1))
                };
                frame.paint(q, ink, Transparency::Mask);
            }
        }
        p
    }

    /// `atari-stos` : quatre fichiers cohérents entre eux (banque du
    /// programme = banque du `.MBK`, listing = lignes du programme listées
    /// par STOS, disquette relue), images de la résolution du mode,
    /// instruction des couleurs selon la machine, déterminisme.
    #[test]
    fn atari_stos_exports() {
        use crate::basic::stos::bank::{BANK_FLAG, parse_mbk, parse_sprite_bank};
        use crate::basic::stos::tokenize::{Extensions, list_line, parse_program};
        use crate::native::fat12::read_files;
        let e = find_exporter("atari-stos").unwrap();
        assert!(e.is_basic_program());
        assert_eq!(e.status(), ExportStatus::EmulatorVerified);
        assert!(!e.supports("atari-falcon", "sw-low"));
        for (machine, mode) in [
            ("atari-st", "sw-low"),
            ("atari-st", "sw-med"),
            ("atari-ste", "sw-low"),
            ("atari-ste", "sw-med"),
        ] {
            assert!(e.supports(machine, mode), "{machine} {mode}");
            let p = stos_project(machine, mode);
            let files = run_export(&p, "atari-stos", &ExportScope::Project).unwrap();
            assert_eq!(
                files,
                run_export(&p, "atari-stos", &ExportScope::Project).unwrap()
            );
            let get = |ext: &str| {
                &files
                    .iter()
                    .find(|f| f.name.ends_with(ext))
                    .unwrap_or_else(|| panic!("{ext}"))
                    .bytes
            };
            let prog = parse_program(get(".BAS")).unwrap();
            assert_eq!(prog.banks.len(), 1);
            assert_eq!((prog.banks[0].number, prog.banks[0].flag), (1, BANK_FLAG));
            let (n, flag, body) = parse_mbk(get(".MBK")).unwrap();
            assert_eq!((n, flag, body), (1, BANK_FLAG, &prog.banks[0].bytes[..]));
            let bank = parse_sprite_bank(body).unwrap();
            let r = usize::from(mode == "sw-med");
            assert_eq!(bank.images[r].len(), 2, "{machine} {mode}");
            assert!(bank.images[1 - r].is_empty() && bank.images[2].is_empty());
            let size = p.sheets[0].sprites[0].size;
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(1)).unwrap();
            let img = &bank.images[r][1];
            for q in size.rect().points() {
                let want = frame
                    .is_opaque(q, Transparency::Mask)
                    .then(|| frame.pixels.get(q).unwrap() as u8);
                assert_eq!(
                    img.pixels[(q.y as u32 * u32::from(img.width) + q.x as u32) as usize],
                    want
                );
            }
            let mut listing = Vec::new();
            for l in &prog.lines {
                listing.extend(list_line(l, &Extensions::default()).unwrap());
                listing.extend(b"\r\n");
            }
            assert_eq!(&listing, get(".ASC"));
            let text = String::from_utf8(listing).unwrap();
            let ste = machine == "atari-ste";
            assert_eq!(text.contains(" colour 1,$"), ste, "{text}");
            assert_eq!(text.contains(" palette $"), !ste, "{text}");
            assert!(text.contains(&format!(" mode {r} : key off")), "{text}");
            assert!(text.contains(" sprite 1,X,Y,I : wait D\r\n"), "{text}");
            let disk = read_files(get(".ST")).unwrap();
            let names: Vec<&str> = disk.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["SPRITES.ASC", "SPRITES.BAS", "SPRITES.MBK"]);
            assert_eq!(&disk[1].1, get(".BAS"));
            assert_eq!(&disk[2].1, get(".MBK"));
            assert_eq!(&disk[0].1, get(".ASC"));
        }
    }

    #[test]
    fn atari_stos_refusals_and_options() {
        use crate::basic::stos::tokenize::{Extensions, list_line, parse_program};
        // Options : frames et exemple.
        let p = stos_project("atari-st", "sw-low");
        let o = ExportOptions::parse(["frames=1-1", "exemple=non"]).unwrap();
        let files = run_export_with(&p, "atari-stos", &ExportScope::Project, &o).unwrap();
        let prog = parse_program(&files[0].bytes).unwrap();
        let text: Vec<String> = prog
            .lines
            .iter()
            .map(|l| String::from_utf8(list_line(l, &Extensions::default()).unwrap()).unwrap())
            .collect();
        assert!(text.iter().any(|l| l.ends_with("images 1 a 1")), "{text:?}");
        assert!(!text.iter().any(|l| l.contains(" sprite 1,X")), "{text:?}");
        // Sprite plus grand que ce que STOS affiche.
        let (_, m) = find_mode("atari-st", "sw-low").unwrap();
        let big = sprite_core::Size::new(48, 157);
        let q = Project::new("Démo", "atari-st", "sw-low", default_palette(m), big, 0).unwrap();
        let err = run_export(&q, "atari-stos", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("2512") && err.contains("156"), "{err}");
        let ok = sprite_core::Size::new(48, 156);
        let q = Project::new("Démo", "atari-st", "sw-low", default_palette(m), ok, 0).unwrap();
        assert!(run_export(&q, "atari-stos", &ExportScope::Project).is_ok());
        // Deux sprites aux couleurs différentes : une seule palette.
        let mut p = stos_project("atari-ste", "sw-low");
        let mut other = p.sheets[0].sprites[0].clone();
        other.name = "autre".into();
        p.sheets[0].sprites.push(other);
        assert!(run_export(&p, "atari-stos", &ExportScope::Project).is_ok());
        let mut pal = p.palettes[0].clone();
        pal.entries[1] = HwColor(0x0F0);
        p.palettes.push(pal);
        p.sheets[0].sprites[1].palette = 1;
        let err = run_export(&p, "atari-stos", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("autre"), "{err}");
    }

    /// `amiga-amospro` : mêmes modes et mêmes fichiers que `amiga-amos`,
    /// banque et listing identiques hors premier `Rem`, en-tête
    /// « AMOS Pro101v », disquette cohérente ; mêmes refus.
    #[test]
    fn amiga_amospro_exports() {
        use crate::basic::amos::Version;
        use crate::basic::amos::bank::parse_amos_file;
        use crate::basic::amos::tokenize::split_lines;
        use crate::native::adf::read_ofs;
        let e = find_exporter("amiga-amospro").unwrap();
        assert!(e.is_basic_program());
        assert_eq!(e.status(), ExportStatus::EmulatorVerified);
        assert_eq!(e.options(), find_exporter("amiga-amos").unwrap().options());
        for mode in [
            "hw-sprite",
            "hw-sprite-attached",
            "hw-composite",
            "sw-lores16",
            "sw-lores32",
            "sw-hires16",
            "sw-ehb",
            "sw-ham6",
        ] {
            assert!(e.supports("amiga-ocs", mode), "{mode}");
            let p = amos_project(mode);
            let pro = run_export(&p, "amiga-amospro", &ExportScope::Project).unwrap();
            let old = run_export(&p, "amiga-amos", &ExportScope::Project).unwrap();
            let get = |files: &[OutputFile], ext: &str| {
                files
                    .iter()
                    .find(|f| f.name.ends_with(ext))
                    .unwrap()
                    .bytes
                    .clone()
            };
            assert_eq!(
                pro.iter().map(|f| &f.name).collect::<Vec<_>>(),
                old.iter().map(|f| &f.name).collect::<Vec<_>>()
            );
            let (a, b) = (
                parse_amos_file(&get(&pro, ".AMOS")).unwrap(),
                parse_amos_file(&get(&old, ".AMOS")).unwrap(),
            );
            assert_eq!(&a.header, b"AMOS Pro101v\0\0\0\0", "{mode}");
            assert_eq!((a.version(), a.tested()), (Version::Professional, false));
            assert_eq!(a.banks, b.banks, "{mode}");
            assert_eq!(get(&pro, ".abk"), get(&old, ".abk"));
            assert_eq!(
                split_lines(&a.source).unwrap()[1..],
                split_lines(&b.source).unwrap()[1..],
                "{mode}"
            );
            let text = String::from_utf8(get(&pro, "_amos.txt")).unwrap();
            assert!(
                text.starts_with("Rem ")
                    && text.lines().next().unwrap().contains("AMOS Professional")
            );
            let adf = read_ofs(&get(&pro, ".adf")).unwrap();
            let file = |n: &str| {
                adf.iter()
                    .find(|x| x.path == n)
                    .and_then(|x| x.data.clone())
            };
            assert_eq!(file("Sprites.AMOS"), Some(get(&pro, ".AMOS")), "{mode}");
            assert_eq!(file("Sprites.txt"), Some(text.into_bytes()));
            assert_eq!(
                run_export(&p, "amiga-amospro", &ExportScope::Project).unwrap(),
                pro
            );
        }
        let mut p = amos_project("sw-lores32");
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(1)).unwrap();
        f.paint(Point::new(1, 0), Ink::Color(0), Transparency::Mask);
        assert!(run_export(&p, "amiga-amospro", &ExportScope::Project).is_err());
        assert!(!e.supports("amiga-aga", "hw-sprite-16"));
    }

    #[test]
    fn cpcplus_basic_exports() {
        let p = meta_project("cpc-plus", "hw-composite-x2", false);
        let files = run_export(&p, "cpcplus-basic", &ExportScope::Project).unwrap();
        let bas = files.iter().find(|f| f.name == "Demo.bas").unwrap();
        let text = String::from_utf8_lossy(&bas.bytes).replace("\r\n", "\n");
        assert!(bas.bytes.ends_with(b"\r\n") && !bas.bytes.contains(&0x1A));
        let asic = run_export(&p, "cpcplus-asic", &ExportScope::Project).unwrap();
        let asp = &asic.iter().find(|f| f.name == "Demo.asp").unwrap().bytes;
        let pal = &asic.iter().find(|f| f.name == "Demo.pal").unwrap().bytes;
        // Chaînes des DATA : palette (60 chiffres) puis 4 lignes de 64
        // pixels par sprite de l'ASIC.
        let strings: Vec<&str> = text
            .lines()
            .filter_map(|l| l.split_once(" DATA \"").map(|(_, d)| d))
            .map(|d| d.split('"').next().unwrap())
            .collect();
        let pal_hex: String = pal.iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(strings[0], pal_hex);
        let pixels: Vec<u8> = strings[1..]
            .iter()
            .flat_map(|s| s.chars().map(|c| c.to_digit(16).unwrap() as u8))
            .collect();
        assert_eq!(&pixels, asp);
        // 2 frames × 4 tuiles = 8 sprites ; ×2 : colonne = 32 pixels du mode 2.
        assert!(text.contains(" DATA 9,8,1,2\n"), "{text}");
        assert!(text.contains(" DATA 2,4,4\n"), "{text}");
        assert!(text.contains(" DATA 0,0,32,0,0,16,32,16,0,0,32,0,0,16,32,16\n"));
        assert!(text.contains("MEMORY &3FFF"));
        let dsk = &files.iter().find(|f| f.name == "Demo.dsk").unwrap().bytes;
        let head = &bas.bytes[..64];
        assert!(dsk.windows(head.len()).any(|w| w == head));
        // Tuile omise : 3 tuiles par frame.
        let p3 = meta_project("cpc-plus", "hw-composite-x2", true);
        let files = run_export(&p3, "cpcplus-basic", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains(" DATA 2,3,3\r\n"), "{text}");
        assert!(text.contains(" DATA 0,0,32,0,0,16,0,0,32,0,0,16\r\n"));
        // frames=1-1 : 4 sprites ; sans exemple, pas de MODE.
        let o = ExportOptions::parse(["frames=1-1", "exemple=non"]).unwrap();
        let files = run_export_with(&p, "cpcplus-basic", &ExportScope::Project, &o).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains(" DATA 9,4,1,1\r\n") && !text.contains("MODE 1"));
        // Sprite simple (2 frames) : une tuile par frame, décalage nul.
        let mut s = project("cpc-plus", "hw-sprite-x4");
        let files = run_export(&s, "cpcplus-basic", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains(" DATA 13,2,1,2\r\n") && text.contains(" DATA 2,1,1\r\n"));
        assert!(text.contains("d=8\r\n"), "{text}");
        // 17 frames : plus de 16 sprites de l'ASIC.
        for _ in 0..15 {
            s.sheets[0].sprites[0].animations[0]
                .duplicate_frame(0)
                .unwrap();
        }
        let err = run_export(&s, "cpcplus-basic", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("17") && err.contains("16"), "{err}");
        let o = ExportOptions::parse(["frames=0-15"]).unwrap();
        assert!(run_export_with(&s, "cpcplus-basic", &ExportScope::Project, &o).is_ok());
        // Deux sprites aux couleurs différentes : une seule palette.
        let mut two = project("cpc-plus", "hw-sprite-x1");
        let mut other = two.sheets[0].sprites[0].clone();
        other.name = "autre".into();
        other.own_colors.insert(1, HwColor(0x123));
        two.sheets[0].sprites.push(other);
        let err = run_export(&two, "cpcplus-basic", &ExportScope::Project)
            .unwrap_err()
            .to_string();
        assert!(err.contains("une seule palette"), "{err}");
    }

    #[test]
    fn cpcplus_meta_sprite_cartridge_places_every_tile() {
        let p = meta_project("cpc-plus", "hw-composite-x4", false);
        let files = run_export(&p, "cpcplus-cpr", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes).into_owned();
        // ×4 : objet de 128 pixels du mode 2 en (200, 80) ; tuile (1, 1) =
        // sprite 3 en (264, 96).
        assert!(text.contains("ld bc, 1024"), "{text}");
        assert!(text.contains("INCBIN \"Demo.asp\", 0, 1024"), "{text}");
        assert!(
            text.contains("ld hl, 264\n        ld (0x6018), hl"),
            "{text}"
        );
        assert!(
            text.contains("ld hl, 96\n        ld (0x601A), hl"),
            "{text}"
        );
        assert!(
            text.contains("ld a, 0x0D\n        ld (0x601C), a"),
            "{text}"
        );
        assert_eq!(cpcplus_meta_origin(&[(0, 0), (600, 0)], 4), (0, 80));
        assert_eq!(cpcplus_meta_origin(&[(0, 0), (0, 160)], 1), (200, 24));
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for mode in ["hw-composite-x1", "hw-composite-x2", "hw-composite-x4"] {
            let p = meta_project("cpc-plus", mode, true);
            let files = run_export(&p, "cpcplus-cpr", &ExportScope::Project).unwrap();
            let dir =
                std::env::temp_dir().join(format!("ex-cpcmeta-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            assert!(dir.join("exemple.cpr").exists(), "{mode}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn rp6502_meta_sprite_exports() {
        // 4 bits par pixel : tuiles de 64×64 = 2048 octets par frame.
        let p = meta_project("rp6502", "hw-composite-4bpp", false);
        let files = run_export(&p, "rp6502-xram", &ExportScope::Project).unwrap();
        let xram = &files[0].bytes;
        let tile = 64 * 64 / 2;
        // Tuile par tuile, frames consécutives : (0, 0) f0, (0, 0) f1, (1, 0) f0…
        assert_eq!(xram[0], 0x10);
        assert!(xram[tile..2 * tile].iter().all(|&b| b == 0));
        assert_eq!(xram[2 * tile], 0x01);
        assert_eq!(xram[4 * tile + 2 * 32 + 1], 0x10);
        assert_eq!(xram[6 * tile + 3 * 32 + 1], 0x01);
        // Puis la palette (16 mots).
        assert_eq!(xram.len(), 8 * tile + 32);
        let asm = run_export(&p, "rp6502-asm", &ExportScope::Project).unwrap();
        let src = String::from_utf8_lossy(&asm[0].bytes).into_owned();
        // 4 entrées de 10 octets, mode 5 personnalisé ; tuile (1, 0) en
        // (8 + 64, 8), largeur/hauteur $FF (64×64), 4 bits ($02).
        assert!(
            src.contains("rb_params:\n        .byte $05,$38,$04,$0A,"),
            "{src}"
        );
        let params = rp6502::example_params(
            &rp6502::RbSetup {
                mode: 5,
                options: 0x38,
                entry_size: 10,
                table: 0,
                delay: 1,
            },
            &[],
        );
        assert!(params.is_err());
        let manifest =
            String::from_utf8_lossy(&asm.iter().find(|f| f.name.ends_with(".txt")).unwrap().bytes)
                .into_owned();
        assert!(
            manifest.contains("Tuile (1, 1) → entrée n+3 : 64×64, décalage (64, 64)"),
            "{manifest}"
        );
        // Bord de l'image : 100×64 donne une tuile de 64 et une de 36.
        let mut p = meta_project("rp6502", "hw-composite-4bpp", false);
        let s = &mut p.sheets[0].sprites[0];
        s.size = sprite_core::Size::new(100, 64);
        for f in &mut s.animations[0].frames {
            *f = sprite_core::tools::transform::resize_canvas(
                f,
                s.size,
                sprite_core::tools::transform::Anchor::TopLeft,
                Transparency::Index(0),
            )
            .unwrap();
        }
        s.layers = Some(sprite_hardware::compose::tile_grid(
            find_mode("rp6502", "hw-composite-4bpp")
                .unwrap()
                .1
                .composition
                .unwrap(),
            s.size,
        ));
        let files = run_export(&p, "rp6502-asm", &ExportScope::Project).unwrap();
        let manifest = String::from_utf8_lossy(
            &files
                .iter()
                .find(|f| f.name.ends_with(".txt"))
                .unwrap()
                .bytes,
        )
        .into_owned();
        assert!(
            manifest.contains("Tuile (1, 0) → entrée n+1 : 36×64, décalage (64, 0)"),
            "{manifest}"
        );
        // BASIC : l'exemple déplace les 4 tuiles du premier objet.
        let p = meta_project("rp6502", "hw-composite-4bpp", false);
        let files = run_export(&p, "rp6502-basic", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("READ U(I),O(I)"), "{text}");
        assert!(text.contains(" DATA 0,0,64,0,0,64,64,64\n"), "{text}");
        assert!(text.contains("X=R+U(N):Y=8+O(N)"), "{text}");
        assert!(text.lines().all(|l| l.len() <= 100));
        // Tuile omise et pixel dans sa case : refus.
        let mut p = meta_project("rp6502", "hw-composite-4bpp", true);
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(100, 100), 1);
        for id in ["rp6502-xram", "rp6502-asm", "rp6502-basic"] {
            assert!(
                matches!(
                    run_export(&p, id, &ExportScope::Project),
                    Err(FormatError::NotCompliant { .. })
                ),
                "{id}"
            );
        }
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : assemblage non vérifié");
            return;
        }
        let p = meta_project("rp6502", "hw-composite-8bpp", true);
        let files = run_export(&p, "rp6502-asm", &ExportScope::Project).unwrap();
        let dir = std::env::temp_dir().join(format!("ex-rpmeta-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        for (tool, args) in [
            (
                "ca65",
                vec!["--cpu", "65C02", "-o", "exemple.o", "exemple.s"],
            ),
            (
                "ld65",
                vec!["-C", "exemple.cfg", "-o", "exemple.bin", "exemple.o"],
            ),
        ] {
            let r = std::process::Command::new(tool)
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tool}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Attributs de la figure `next-relatifs` du manuel utilisateur (session
    /// réelle du tutoriel : offsets déduits 5, 8, 11 et 14).
    #[test]
    fn manual_figure_vector_next() {
        let tile = |pattern: u8, x: i32, y: i32, palette_offset: u8| NextTileExport {
            pattern,
            at: Point::new(x, y),
            palette_offset,
        };
        let g = NextGroupExport {
            label: String::new(),
            size: sprite_core::Size::new(32, 32),
            unified: false,
            tiles: vec![
                tile(0, 0, 0, 5),
                tile(1, 16, 0, 8),
                tile(2, 0, 16, 11),
                tile(3, 16, 16, 14),
            ],
        };
        assert_eq!(
            g.attributes(0, 0, true).concat(),
            [
                0x00, 0x00, 0x50, 0xC0, 0x80, 0x10, 0x00, 0x80, 0xC0, 0x60, 0x00, 0x10, 0xB0, 0xC1,
                0x40, 0x10, 0x10, 0xE0, 0xC1, 0x60
            ]
        );
    }

    #[test]
    fn next_example_layout_wraps_and_caps_at_51_sprites() {
        let group = |w: u32, h: u32, n: usize| NextGroupExport {
            label: String::new(),
            size: sprite_core::Size::new(w, h),
            unified: false,
            tiles: vec![
                NextTileExport {
                    pattern: 0,
                    at: Point::new(0, 0),
                    palette_offset: 0,
                };
                n
            ],
        };
        let l = next_example_layout(&[group(128, 32, 8), group(128, 32, 8), group(64, 64, 16)]);
        assert_eq!(l, vec![(40, 40), (40, 80), (176, 80)]);
        let many: Vec<_> = (0..20).map(|_| group(16, 16, 4)).collect();
        assert_eq!(next_example_layout(&many).len(), 12);
    }

    #[test]
    fn thomson_examples_assemble() {
        let vasm = find_vasm("VASM6809", "vasm6809_oldstyle");
        let Some(vasm) = vasm else {
            eprintln!("vasm6809_oldstyle absent : assemblage non vérifié");
            return;
        };
        for (machine, mode, size) in [
            ("thomson-mo5", "sw-attr8x1", None),
            ("thomson-to7", "sw-attr8x1-to770", Some(16384)),
            ("thomson-to7", "sw-attr8x1-to7", Some(16384)),
            ("thomson-to8", "sw-attr8x1", Some(16384)),
            ("thomson-to8", "sw-bitmap4", Some(16384)),
            ("thomson-to8", "sw-bitmap16", Some(16384)),
            ("thomson-to9", "sw-attr8x1", Some(16384)),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "thomson-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-th-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.rom", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{machine}/{mode}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let rom = std::fs::read(dir.join("exemple.rom")).unwrap();
            match size {
                Some(n) => {
                    assert_eq!(rom.len(), n, "{mode}");
                    let mut h = [0u8; 26];
                    h.copy_from_slice(&rom[..26]);
                    assert_eq!(
                        rom[0x1A],
                        crate::asm::memo7_checksum(&h),
                        "octet de contrôle"
                    );
                    assert_eq!(&rom[0x18..0x1A], &[0xA5, 0xA5]);
                }
                None => {
                    // MO5 : $B000–$EFFF, vecteur de démarrage en $EFFE.
                    assert_eq!(rom.len(), 0x4000, "taille MO5");
                    assert_eq!(&rom[0x3FFE..], &[0xB0, 0x00]);
                }
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn oric_example_assembles() {
        let vasm = find_vasm("VASM6502", "vasm6502_oldstyle");
        let Some(vasm) = vasm else {
            eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
            return;
        };
        let p = project("oric", "sw-hires");
        let files = run_export(&p, "oric-asm", &ExportScope::Project).unwrap();
        let dir = std::env::temp_dir().join(format!("ex-oric-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let r = std::process::Command::new(&vasm)
            .args(["-quiet", "-Fbin", "-o", "exemple.tap", "exemple.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let tap = std::fs::read(dir.join("exemple.tap")).unwrap();
        assert_eq!(&tap[..9], &[0x16, 0x16, 0x16, 0x16, 0x24, 0, 0, 0x80, 0xC7]);
        // Dernière adresse incluse = $0500 + longueur du code - 1.
        let code_len = tap.len() - (14 + b"SPRITES".len() + 1);
        let last = u16::from_be_bytes([tap[9], tap[10]]);
        assert_eq!(last as usize, 0x0500 + code_len - 1);
        assert_eq!(&tap[11..13], &[0x05, 0x00]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Projet Plus/4 de 8×8 (haute résolution) ou 4×8 (multicolore) : rouge
    /// luminance 3 et bleu luminance 5 en haute résolution, jaune et cyan en
    /// multicolore, plus les registres communs.
    fn plus4_cell_project(mode: &str) -> Project {
        let (_, m) = find_mode("plus4", mode).unwrap();
        let multi = mode == "sw-multicolor";
        let size = if multi {
            sprite_core::Size::new(4, 8)
        } else {
            sprite_core::Size::new(8, 8)
        };
        let mut p = Project::new("Démo", "plus4", mode, default_palette(m), size, 0).unwrap();
        let skip = if multi { 2 } else { 0 };
        let idx = |p: &Project, code: u32| {
            (p.palettes[0].entries[skip..]
                .iter()
                .position(|c| c.0 == code)
                .unwrap()
                + skip) as u32
        };
        let (a, b) = if multi {
            (idx(&p, 0x67), idx(&p, 0x23))
        } else {
            (idx(&p, 0x32), idx(&p, 0x56))
        };
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for pt in size.rect().points() {
            let v = match (multi, pt.y, pt.x) {
                (true, 0, 0) => 0,
                (true, 0, 1) => 1,
                (true, 0, 3) => b,
                (true, _, _) => a,
                (false, 0, x) if x < 4 => a,
                (false, _, _) => b,
            };
            f.paint(pt, Ink::Color(v), Transparency::Mask);
        }
        p
    }

    #[test]
    fn plus4_basic_program_vectors_and_refusals() {
        let opts = |items: &[&str]| ExportOptions::parse(items.iter().copied()).unwrap();
        let text_of = |files: &[OutputFile], ext: &str| {
            let f = files.iter().find(|f| f.name.ends_with(ext)).unwrap();
            String::from_utf8_lossy(&f.bytes).into_owned()
        };
        // Haute résolution : cellule de plus4_bitmap_reference_vectors.
        let p = plus4_cell_project("sw-hires");
        let files = run_export_with(
            &p,
            "plus4-basic",
            &ExportScope::Project,
            &opts(&["exemple=non", "fonds=0"]),
        )
        .unwrap();
        let bas = text_of(&files, ".bas");
        // 8 × $00 (masque), $F0, 7 × $00, puis $88 $53 $00 $26 ;
        // somme = 240 + 136 + 83 + 38 = 497.
        assert!(
            bas.contains(" data \"ggggggggf0ggggggg8853g26\",497\n"),
            "{bas}"
        );
        assert!(bas.contains(" data 1,1,1\n"));
        assert!(bas.contains("graphic 1,1"));
        assert!(bas.lines().all(|l| l.len() <= 80));
        let prg = files.iter().find(|f| f.name.ends_with(".prg")).unwrap();
        assert_eq!(prg.bytes, crate::native::plus4_prg::tokenize(&bas).unwrap());
        assert_eq!(&prg.bytes[..2], &[0x01, 0x10]);
        let manifest = text_of(&files, ".manifest.txt");
        assert!(manifest.contains("C16, C116 et Plus/4"), "{manifest}");
        assert!(manifest.contains("en $0800"), "{manifest}");
        // Multicolore : $FF15 = $00 → COLOR 0,1,0 ; $FF16 = $71 → COLOR 3,2,7.
        let p = plus4_cell_project("sw-multicolor");
        let files = run_export(&p, "plus4-basic", &ExportScope::Project).unwrap();
        let bas = text_of(&files, ".bas");
        assert!(
            bas.contains("color 2,7,2:color 0,1,0:color 3,2,7:graphic 3,1"),
            "{bas}"
        );
        // Mémoire 64 Ko demandée : table sous $FD00, fin du BASIC abaissée.
        let files = run_export_with(
            &p,
            "plus4-basic",
            &ExportScope::Project,
            &opts(&["memoire=64"]),
        )
        .unwrap();
        assert!(text_of(&files, ".bas").contains("poke 55,0:poke 56,252:clr"));
        // Refus : option invalide, couleurs communes différentes.
        assert!(
            run_export_with(
                &p,
                "plus4-basic",
                &ExportScope::Project,
                &opts(&["memoire=32"])
            )
            .is_err()
        );
        let mut two = p.clone();
        let mut pal = two.palettes[0].clone();
        pal.entries.swap(0, 1);
        two.palettes.push(pal);
        let mut second = two.sheets[0].sprites[0].clone();
        second.palette = 1;
        two.sheets[0].sprites.push(second);
        let e = run_export(&two, "plus4-basic", &ExportScope::Project).unwrap_err();
        assert!(e.to_string().contains("$FF15"), "{e}");
    }

    #[test]
    fn plus4_bitmap_reference_vectors() {
        let p = plus4_cell_project("sw-hires");
        let files = run_export(&p, "plus4-bitmap", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".p4s")).unwrap();
        assert_eq!(
            data.bytes,
            vec![
                0, 0, 0, 0, 0, 0, 0, 0, 0xF0, 0, 0, 0, 0, 0, 0, 0, 0x88, 0x53, 0x00, 0x26
            ]
        );
        let p = plus4_cell_project("sw-multicolor");
        let files = run_export(&p, "plus4-bitmap", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".p4s")).unwrap();
        assert_eq!(
            data.bytes,
            vec![
                0, 0, 0, 0, 0, 0, 0, 0, 0x36, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x55, 0x88, 0x26,
                0x00, 0x73
            ]
        );
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        let text = String::from_utf8_lossy(&manifest.bytes);
        assert!(
            text.contains("$FF15 = $00 (paire 00), $FF16 = $71 (paire 11)"),
            "{text}"
        );
        assert!(text.contains("1×1 cellules"), "{text}");
        // Code C : mêmes octets que l'export natif.
        let c = run_export(&p, "code-c", &ExportScope::Project).unwrap();
        let src = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert!(src.contains("0x36, 0x55"), "{src}");
    }

    #[test]
    fn plus4_example_assembles_into_a_c16_prg() {
        let vasm = find_vasm("VASM6502", "vasm6502_oldstyle");
        let Some(vasm) = vasm else {
            eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
            return;
        };
        for mode in ["sw-hires", "sw-multicolor"] {
            let p = project("plus4", mode);
            let files = run_export(&p, "plus4-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-plus4-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            for (src, out) in [
                ("exemple.s", "exemple.prg"),
                ("plus4_draw.s", "routine.bin"),
            ] {
                let r = std::process::Command::new(&vasm)
                    .args(["-quiet", "-Fbin", "-o", out, src])
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                assert!(
                    r.status.success(),
                    "{mode} {src} : {}",
                    String::from_utf8_lossy(&r.stderr)
                );
            }
            let prg = std::fs::read(dir.join("exemple.prg")).unwrap();
            // Adresse de chargement $1001, ligne 10 SYS4109, fin du BASIC.
            assert_eq!(
                &prg[..15],
                &[
                    0x01, 0x10, 0x0B, 0x10, 0x0A, 0x00, 0x9E, b'4', b'1', b'0', b'9', 0, 0, 0, 0x78
                ],
                "{mode}"
            );
            // Tout sous $2000 (C16 : 16 Ko, bitmap en $2000).
            assert!(
                prg.len() <= 2 + 0x2000 - 0x1001,
                "{mode} : {} octets",
                prg.len()
            );
            // Les données de la frame terminent le programme.
            let data = files
                .iter()
                .find(|f| f.name.ends_with("_exemple.p4s"))
                .unwrap();
            assert!(prg.ends_with(&data.bytes), "{mode}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Projet Atari d'un mode avec un dessin utilisant toutes les couleurs.
    fn atari_project(mode: &str, size: sprite_core::Size) -> Project {
        let (_, m) = find_mode("atari-xl", mode).unwrap();
        let mut p = Project::new("Atari", "atari-xl", mode, default_palette(m), size, 0).unwrap();
        let colours = match m.color {
            sprite_hardware::model::ColorModel::Indexed { max_entries, .. } => max_entries as i32,
            _ => 2,
        };
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for pt in size.rect().points() {
            let v = (pt.x + 2 * pt.y) % colours;
            let ink = if (pt.x * 3 + pt.y) % 5 == 0 {
                sprite_core::Ink::Erase
            } else {
                sprite_core::Ink::Color(v as u32)
            };
            f.paint(pt, ink, m.transparency);
        }
        assert!(
            !sprite_hardware::validate::validate_project(&p).has_errors(),
            "{mode}"
        );
        p
    }

    #[test]
    fn atari_examples_assemble_into_xex_files() {
        let Some(vasm) = find_vasm("VASM6502", "vasm6502_oldstyle") else {
            eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
            return;
        };
        use crate::native::atari8::{Memory, xex_segments};
        let cases: &[(&str, &str, u32, u32, &[&str])] = &[
            ("hw-player", "atari-pmg-asm", 8, 20, &[]),
            (
                "hw-player",
                "atari-pmg-asm",
                8,
                20,
                &["memoire=16", "lignes=2"],
            ),
            ("hw-multicolor", "atari-pmg-asm", 8, 24, &["memoire=16"]),
            ("sw-gr15", "atari-bitmap-asm", 16, 16, &["memoire=16"]),
            ("sw-gr7", "atari-bitmap-asm", 13, 9, &[]),
            ("sw-gr8", "atari-bitmap-asm", 24, 20, &["memoire=64"]),
        ];
        for (k, &(mode, exporter, w, h, opts)) in cases.iter().enumerate() {
            let p = atari_project(mode, sprite_core::Size::new(w, h));
            let options = ExportOptions::parse(opts.iter().copied()).unwrap();
            let files = run_export_with(&p, exporter, &ExportScope::Project, &options).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-atari8-{k}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.xex", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode} {opts:?} : {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let routine = files
                .iter()
                .find(|f| f.name.starts_with("atari_") && f.name.ends_with(".s"))
                .unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "routine.bin", &routine.name])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{mode} routine");
            let xex = std::fs::read(dir.join("exemple.xex")).unwrap();
            let (segments, run) = xex_segments(&xex).unwrap();
            let memory = if opts.contains(&"memoire=16") {
                Memory::K16
            } else {
                Memory::K64
            };
            assert_eq!(run, Some(memory.code()), "{mode} {opts:?}");
            assert_eq!(segments.len(), 2);
            let (start, body) = &segments[0];
            assert_eq!(*start, memory.code());
            // Programme et données sous la mémoire des joueurs ; code dans
            // la place réservée.
            assert!(
                usize::from(*start) + body.len() <= usize::from(memory.code_end()),
                "{mode} {opts:?}"
            );
            let data = files.iter().find(|f| f.name.contains("_exemple.")).unwrap();
            assert!(body.ends_with(&data.bytes), "{mode}");
            assert!(
                body.len() - data.bytes.len() <= ATARI_EXAMPLE_CODE,
                "{mode}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn atari_exports_and_statuses() {
        let p = atari_project("hw-player", sprite_core::Size::new(8, 3));
        let files = run_export(&p, "atari-pmg", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".apm")).unwrap();
        // Index x mod 2 (bits 6, 4, 2, 0), trous en (3x + y) mod 5 = 0.
        assert_eq!(&data.bytes[..4], &[3, 0x51, 0x45, 0x15]);
        let ex = find_exporter("atari-pmg").unwrap();
        assert_eq!(
            ex.status_for("atari-xl", "hw-player"),
            ExportStatus::EmulatorVerified
        );
        assert_eq!(
            ex.status_for("atari-xl", "hw-multicolor"),
            ExportStatus::TestedByVectors
        );
        assert!(!ex.supports("atari-xl", "sw-gr15"));
        assert!(!ex.supports("atari-st", "hw-player"));
        assert_eq!(
            crate::codegen::base_exporter("atari-xl", "sw-gr8").map(|e| e.id()),
            Some("atari-bitmap")
        );
        assert_eq!(
            crate::codegen::base_exporter("atari-xl", "hw-multicolor").map(|e| e.id()),
            Some("atari-pmg")
        );
        // Double ligne : 120 lignes au plus.
        let tall = atari_project("hw-player", sprite_core::Size::new(8, 121));
        let opts = ExportOptions::parse(["lignes=2"]).unwrap();
        assert!(run_export_with(&tall, "atari-pmg-asm", &ExportScope::Project, &opts).is_err());
        let bad = ExportOptions::parse(["memoire=32"]).unwrap();
        assert!(run_export_with(&p, "atari-pmg-asm", &ExportScope::Project, &bad).is_err());
        // Frame trop grande pour l'exemple en 16 Ko : routine seule.
        let big = atari_project("sw-gr8", sprite_core::Size::new(64, 64));
        let opts = ExportOptions::parse(["memoire=16"]).unwrap();
        let files =
            run_export_with(&big, "atari-bitmap-asm", &ExportScope::Project, &opts).unwrap();
        assert!(files.iter().all(|f| f.name != "exemple.s"));
        let files = run_export(&big, "atari-bitmap-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().any(|f| f.name == "exemple.s"));
    }

    #[test]
    fn atari_example_positions_show_every_shift() {
        use crate::native::atari8::Bitmap;
        let b = Bitmap::of_mode("sw-gr15").unwrap();
        let pos = atari_example_positions(b, 16, 16);
        let shifts: Vec<u32> = pos.iter().map(|&(x, _)| u32::from(x) % 4).collect();
        assert_eq!(shifts, vec![0, 1, 2, 3]);
        let g8 = Bitmap::of_mode("sw-gr8").unwrap();
        let pos = atari_example_positions(g8, 24, 20);
        let shifts: Vec<u32> = pos.iter().map(|&(x, _)| u32::from(x) % 8).collect();
        assert_eq!(shifts, vec![0, 3, 5, 7]);
        for &(x, y) in &pos {
            assert!(u32::from(x) + 24 <= 320 && u32::from(y) + 20 <= 192);
        }
        assert_eq!(atari_example_positions(b, 160, 192), vec![(0, 0)]);
    }

    #[test]
    fn plus4_example_is_omitted_for_a_frame_too_large_for_the_c16() {
        let (_, m) = find_mode("plus4", "sw-hires").unwrap();
        let p = Project::new(
            "Grand",
            "plus4",
            "sw-hires",
            default_palette(m),
            sprite_core::Size::new(320, 200),
            0,
        )
        .unwrap();
        let files = run_export(&p, "plus4-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().all(|f| f.name != "exemple.s"));
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        let text = String::from_utf8_lossy(&manifest.bytes);
        assert!(
            text.contains("Pas de programme d'exemple : la première frame (20000 octets)"),
            "{text}"
        );
        assert_eq!(plus4_example_positions(40, 25), vec![(0, 0)]);
        assert_eq!(plus4_example_positions(2, 2), vec![(2, 2), (6, 4)]);
    }

    #[test]
    fn plus4_export_refuses_a_non_compliant_cell() {
        let mut p = plus4_cell_project("sw-multicolor");
        // Troisième couleur propre dans la cellule.
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        f.paint(
            sprite_core::Point::new(2, 3),
            Ink::Color(40),
            Transparency::Mask,
        );
        let e = run_export(&p, "plus4-bitmap", &ExportScope::Project).unwrap_err();
        assert!(matches!(e, FormatError::NotCompliant { .. }), "{e}");
    }

    #[test]
    fn vga_example_assembles() {
        let vasm = find_vasm("VASMX86", "vasmx86_std");
        let Some(vasm) = vasm else {
            eprintln!("vasmx86_std absent : assemblage non vérifié");
            return;
        };
        let p = project("pc-vga", "sw-mode13h");
        let files = run_export(&p, "vga-asm", &ExportScope::Project).unwrap();
        let dir = std::env::temp_dir().join(format!("ex-vga-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let r = std::process::Command::new(&vasm)
            .args(["-quiet", "-Fbin", "-o", "exemple.com", "exemple.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let com = std::fs::read(dir.join("exemple.com")).unwrap();
        // CLD puis MOV AX, 0013h.
        assert_eq!(&com[..4], &[0xFC, 0xB8, 0x13, 0x00]);
        assert!(com.len() < 0xFF00, "un .COM tient dans un segment");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cga_examples_assemble() {
        let vasm = find_vasm("VASMX86", "vasmx86_std");
        let Some(vasm) = vasm else {
            eprintln!("vasmx86_std absent : assemblage non vérifié");
            return;
        };
        for (mode, data) in [("sw-160x100", ".cgt"), ("sw-320x200", ".cgs")] {
            let p = project("pc-cga", mode);
            let files = run_export(&p, "cga-asm", &ExportScope::Project).unwrap();
            assert!(files.iter().any(|f| f.name.ends_with(data)), "{mode}");
            assert_eq!(
                files.iter().any(|f| f.name.ends_with(".pal")),
                mode == "sw-320x200"
            );
            let dir = std::env::temp_dir().join(format!("ex-cga-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.com", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let com = std::fs::read(dir.join("exemple.com")).unwrap();
            if mode == "sw-160x100" {
                // CLD puis MOV AX, 0003h (texte 80×25).
                assert_eq!(&com[..4], &[0xFC, 0xB8, 0x03, 0x00]);
            } else {
                // CLD puis MOV AL, [palette] (mode BIOS lu dans le .pal).
                assert_eq!(&com[..2], &[0xFC, 0xA0]);
            }
            assert!(com.len() < 0xFF00, "un .COM tient dans un segment");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn cga_linear_vectors_and_refusals() {
        // 320×200 : palette 0 intense sur fond bleu, une ligne de 4 pixels.
        let codes = [1, 10, 12, 14].map(HwColor).to_vec();
        let mut p = Project::new(
            "v",
            "pc-cga",
            "sw-320x200",
            sprite_core::Palette::new("p", codes),
            sprite_core::Size::new(4, 1),
            0,
        )
        .unwrap();
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for (x, v) in [(0, 3u32), (1, 2), (2, 1)] {
            f.paint(
                sprite_core::Point::new(x, 0),
                sprite_core::Ink::Color(v),
                Transparency::Mask,
            );
        }
        f.paint(
            sprite_core::Point::new(3, 0),
            sprite_core::Ink::Erase,
            Transparency::Mask,
        );
        let files = run_export(&p, "cga-linear", &ExportScope::Project).unwrap();
        let get = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .unwrap()
                .bytes
                .clone()
        };
        // Masque 00 00 00 11, donnée 11 10 01 00.
        assert_eq!(get(".cgs"), vec![0x03, 0xE4]);
        // Mode 4, 3D9h = fond 1 + intensité (10h), palette 0.
        assert_eq!(get(".pal"), vec![4, 0x11]);
        // Palette non conforme (jaune non intense avec la palette 1) :
        // export natif refusé.
        p.palettes[0].entries = [0, 3, 5, 6].map(HwColor).to_vec();
        assert!(matches!(
            run_export(&p, "cga-linear", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        assert!(run_export(&p, "png-atlas", &ExportScope::Project).is_ok());
        // Les exporteurs CGA ne prennent pas les autres machines.
        let vga = project("pc-vga", "sw-mode13h");
        assert!(run_export(&vga, "cga-linear", &ExportScope::Project).is_err());
    }

    #[test]
    fn ega_examples_assemble() {
        let vasm = find_vasm("VASMX86", "vasmx86_std");
        let Some(vasm) = vasm else {
            eprintln!("vasmx86_std absent : assemblage non vérifié");
            return;
        };
        for (mode, code) in [("sw-mode0dh", 0x0Du8), ("sw-mode10h", 0x10)] {
            let p = project("pc-ega", mode);
            let files = run_export(&p, "ega-asm", &ExportScope::Project).unwrap();
            assert!(files.iter().any(|f| f.name.ends_with(".egs")), "{mode}");
            assert_eq!(
                files.iter().any(|f| f.name.ends_with(".pal")),
                mode == "sw-mode10h"
            );
            let dir = std::env::temp_dir().join(format!("ex-ega-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.com", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let com = std::fs::read(dir.join("exemple.com")).unwrap();
            // CLD puis MOV AX, 000Dh ou 0010h (mode BIOS).
            assert_eq!(&com[..4], &[0xFC, 0xB8, code, 0x00]);
            if mode == "sw-mode10h" {
                // MOV AX, 1002h : chargement des registres de palette.
                assert_eq!(&com[6..9], &[0xB8, 0x02, 0x10]);
            }
            assert!(com.len() < 0xFF00, "un .COM tient dans un segment");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn ega_planar_vectors_and_refusals() {
        // 10h : palette non triviale (16 codes parmi 64), une ligne de 10
        // pixels (vecteur de `native::ega`).
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor((i * 7 + 3) % 64)).collect();
        let mut p = Project::new(
            "v",
            "pc-ega",
            "sw-mode10h",
            sprite_core::Palette::new("p", codes.clone()),
            sprite_core::Size::new(10, 1),
            0,
        )
        .unwrap();
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        let pixels = [
            Some(1u32),
            None,
            Some(15),
            Some(0),
            Some(6),
            Some(9),
            Some(2),
            Some(12),
            Some(5),
            None,
        ];
        for (x, v) in pixels.iter().enumerate() {
            let ink = v.map_or(sprite_core::Ink::Erase, sprite_core::Ink::Color);
            f.paint(
                sprite_core::Point::new(x as i32, 0),
                ink,
                Transparency::Mask,
            );
        }
        let files = run_export(&p, "ega-planar", &ExportScope::Project).unwrap();
        let get = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .unwrap()
                .bytes
                .clone()
        };
        assert_eq!(
            get(".egs"),
            vec![0x40, 0xA4, 0x2A, 0x29, 0x25, 0x7F, 0x80, 0x00, 0x80, 0x00]
        );
        let pal: Vec<u8> = codes.iter().map(|c| c.0 as u8).collect();
        assert_eq!(get(".pal"), pal);
        // Plein écran 10h : 140 000 octets par frame, exemple .COM omis.
        let (_, m) = find_mode("pc-ega", "sw-mode10h").unwrap();
        let full = Project::new(
            "plein",
            "pc-ega",
            "sw-mode10h",
            default_palette(m),
            sprite_core::Size::new(640, 350),
            sprite_hardware::model::default_fill(m),
        )
        .unwrap();
        let files = run_export(&full, "ega-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().all(|f| f.name != "exemple.s"));
        assert!(files.iter().any(|f| f.name == "ega_draw.s"));
        // 0Dh : palette du BIOS imposée (index = code RGBI) ; une palette
        // permutée est refusée par l'export natif.
        let mut d = project("pc-ega", "sw-mode0dh");
        let files = run_export(&d, "ega-planar", &ExportScope::Project).unwrap();
        assert!(files.iter().all(|f| !f.name.ends_with(".pal")));
        d.palettes[0].entries.swap(1, 2);
        assert!(matches!(
            run_export(&d, "ega-planar", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        assert!(run_export(&d, "png-atlas", &ExportScope::Project).is_ok());
        // Les exporteurs EGA ne prennent pas les autres machines.
        let cga = project("pc-cga", "sw-320x200");
        assert!(run_export(&cga, "ega-planar", &ExportScope::Project).is_err());
    }

    #[test]
    fn tandy_example_assembles() {
        let vasm = find_vasm("VASMX86", "vasmx86_std");
        let Some(vasm) = vasm else {
            eprintln!("vasmx86_std absent : assemblage non vérifié");
            return;
        };
        let p = project("tandy-1000", "sw-640x200");
        let files = run_export(&p, "tandy-asm", &ExportScope::Project).unwrap();
        let tdy = files.iter().find(|f| f.name.ends_with(".tdy")).unwrap();
        let pal = files.iter().find(|f| f.name.ends_with(".pal")).unwrap();
        assert_eq!(pal.bytes, (0..16).collect::<Vec<u8>>());
        let dir = std::env::temp_dir().join(format!("ex-tandy-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let r = std::process::Command::new(&vasm)
            .args(["-quiet", "-Fbin", "-o", "exemple.com", "exemple.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let com = std::fs::read(dir.join("exemple.com")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let find = |needle: &[u8]| com.windows(needle.len()).position(|w| w == needle);
        // CLD puis MOV AX, FFFFh : les contrôles précèdent tout le reste.
        assert_eq!(&com[..4], &[0xFC, 0xB8, 0xFF, 0xFF]);
        // MOV AX, 000Ah ; INT 10h (mode BIOS 0Ah) après les contrôles :
        // CMP mot ES:[13h], 624 (0270h) puis CMP mot [2], 9C00h.
        let mode = find(&[0xB8, 0x0A, 0x00, 0xCD, 0x10]).unwrap();
        let memory = find(&[0x70, 0x02]).unwrap();
        let block = find(&[0x00, 0x9C]).unwrap();
        assert!(memory < mode && block < mode);
        // Registres du Video Array (bordure, 16 couleurs) et du 6845.
        assert!(find(&[2, 0, 3, 0x14]).is_some());
        assert!(find(&[4, 0xFF, 5, 6, 6, 0xC8, 7, 0xE0, 9, 0, 12, 0, 13, 0]).is_some());
        // Palette puis frame en fin de programme.
        assert!(com.ends_with(&[pal.bytes.as_slice(), tdy.bytes.as_slice()].concat()));
        assert!(com.len() < 0xFF00, "un .COM tient dans un segment");
    }

    #[test]
    fn tandy_linear_vectors_and_refusals() {
        // Palette remappée, 5 × 2 pixels (vecteur de `native::tandy`).
        let codes: Vec<HwColor> = (0..16).map(|i| HwColor((i * 7 + 3) % 16)).collect();
        let mut p = Project::new(
            "v",
            "tandy-1000",
            "sw-640x200",
            sprite_core::Palette::new("p", codes.clone()),
            sprite_core::Size::new(5, 2),
            0,
        )
        .unwrap();
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        let pixels = [
            Some(1u32),
            None,
            Some(15),
            Some(0),
            Some(6),
            Some(9),
            Some(2),
            None,
            Some(12),
            Some(5),
        ];
        for (i, v) in pixels.iter().enumerate() {
            let ink = v.map_or(sprite_core::Ink::Erase, sprite_core::Ink::Color);
            let pt = sprite_core::Point::new(i as i32 % 5, i as i32 / 5);
            f.paint(pt, ink, Transparency::Mask);
        }
        let files = run_export(&p, "tandy-linear", &ExportScope::Project).unwrap();
        let get = |ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .unwrap()
                .bytes
                .clone()
        };
        assert_eq!(
            get(".tdy"),
            vec![
                0x0F, 0x10, 0x00, 0xF0, 0x0F, 0x60, 0x00, 0x92, 0xF0, 0x0C, 0x0F, 0x50
            ]
        );
        let pal: Vec<u8> = codes.iter().map(|c| c.0 as u8).collect();
        assert_eq!(get(".pal"), pal);
        // Plein écran : 128 000 octets par frame, exemple .COM omis.
        let (_, m) = find_mode("tandy-1000", "sw-640x200").unwrap();
        let full = Project::new(
            "plein",
            "tandy-1000",
            "sw-640x200",
            default_palette(m),
            sprite_core::Size::new(640, 200),
            sprite_hardware::model::default_fill(m),
        )
        .unwrap();
        let files = run_export(&full, "tandy-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().all(|f| f.name != "exemple.s"));
        assert!(files.iter().any(|f| f.name == "tandy_draw.s"));
        // Code hors des 16 couleurs RGBI : refusé par l'export natif.
        let mut bad = project("tandy-1000", "sw-640x200");
        bad.palettes[0].entries[3] = HwColor(16);
        assert!(run_export(&bad, "tandy-linear", &ExportScope::Project).is_err());
        // Les exporteurs Tandy ne prennent pas les autres machines, et les
        // exports génériques prennent le Tandy.
        let cga = project("pc-cga", "sw-160x100");
        assert!(run_export(&cga, "tandy-linear", &ExportScope::Project).is_err());
        let p = project("tandy-1000", "sw-640x200");
        for id in ["png-atlas", "code-c", "code-rust", "code-python"] {
            assert!(run_export(&p, id, &ExportScope::Project).is_ok(), "{id}");
        }
    }

    #[test]
    fn gwbasic_exports_and_refusals() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for (machine, mode, screen) in [
            ("pc-cga", "sw-160x100", "SCREEN 0,1:WIDTH 40:WIDTH 80"),
            ("pc-cga", "sw-320x200", "SCREEN 1,0:COLOR 0,1:CLS"),
            ("pc-ega", "sw-mode0dh", "SCREEN 7:PALETTE:CLS"),
            (
                "pc-ega",
                "sw-mode10h",
                "SCREEN 9:CLS:FOR I=0 TO 15:READ V:PALETTE I,V:NEXT",
            ),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "pc-gwbasic", &ExportScope::Project).unwrap();
            assert_eq!(files.len(), 2, "{mode}");
            let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
            let text = String::from_utf8(bas.bytes.clone()).unwrap();
            assert!(text.contains(screen), "{mode}");
            assert!(text.contains("\r\n") && text.lines().all(|l| l.len() <= 255));
            // Palette du 320×200 par défaut : palette 1 intense, fond 0.
            if mode == "sw-320x200" {
                assert!(text.contains("OUT &H3D9,48:'"));
            }
            let e = |o: &[&str]| run_export_with(&p, "pc-gwbasic", &ExportScope::Project, &opts(o));
            assert!(e(&["fonds=17"]).is_err());
            assert!(e(&["frames=3-4"]).is_err());
            assert!(e(&["data=binaire"]).is_err());
            let none = e(&["fonds=0", "exemple=non"]).unwrap();
            let t0 = String::from_utf8(none[0].bytes.clone()).unwrap();
            assert!(
                t0.contains("NT=0:T=255") && !t0.contains("INKEY$"),
                "{mode}"
            );
        }
        // 0Dh : palette du BIOS imposée ; une palette permutée est refusée
        // par la validation, comme pour ega-planar.
        let mut d = project("pc-ega", "sw-mode0dh");
        d.palettes[0].entries.swap(1, 2);
        assert!(run_export(&d, "pc-gwbasic", &ExportScope::Project).is_err());
        // Les autres machines ne sont pas prises.
        let vga = project("pc-vga", "sw-mode13h");
        assert!(run_export(&vga, "pc-gwbasic", &ExportScope::Project).is_err());
        // Deux sprites aux couleurs différentes (fond du 320×200, registre
        // du 10h) : refusés ; mêmes couleurs : acceptés.
        for (machine, mode, entry, code) in [
            ("pc-cga", "sw-320x200", 0, 0x1),
            ("pc-ega", "sw-mode10h", 1, 0x2A),
        ] {
            let mut p = project(machine, mode);
            let mut other = p.sheets[0].sprites[0].clone();
            other.name = "autre".into();
            p.sheets[0].sprites.push(other);
            assert!(run_export(&p, "pc-gwbasic", &ExportScope::Project).is_ok());
            let mut pal = p.palettes[0].clone();
            pal.entries[entry] = HwColor(code);
            p.palettes.push(pal);
            p.sheets[0].sprites[1].palette = 1;
            let err = run_export(&p, "pc-gwbasic", &ExportScope::Project)
                .unwrap_err()
                .to_string();
            assert!(err.contains("autre"), "{mode} : {err}");
        }
    }

    #[test]
    fn archimedes_examples_assemble() {
        let vasm = find_vasm("VASMARM", "vasmarm_std");
        let Some(vasm) = vasm else {
            eprintln!("vasmarm_std absent : assemblage non vérifié");
            return;
        };
        for mode in ["sw-mode9", "sw-mode12", "sw-mode13"] {
            let p = project("archimedes", mode);
            let files = run_export(&p, "archimedes-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-arc-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-m2", "-Fbin", "-o", "exemple", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let bin = std::fs::read(dir.join("exemple")).unwrap();
            assert!(bin.len() > 64 && bin.len() < 0x8000, "{mode}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Assembleur vasm `binary` : variable d'environnement `var`, puis
    /// `PATH`, puis `~/Logiciels/vbcc/bin` (installation locale de vbcc).
    /// `None` si aucun n'est trouvé : le test d'assemblage est alors sauté
    /// avec un message, faute d'outil.
    fn find_vasm(var: &str, binary: &str) -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var(var) {
            return Some(p.into());
        }
        if std::process::Command::new(binary)
            .arg("-v")
            .output()
            .is_ok()
        {
            return Some(binary.into());
        }
        let p = std::path::Path::new(&std::env::var("HOME").ok()?)
            .join("Logiciels/vbcc/bin")
            .join(binary);
        p.exists().then_some(p)
    }

    /// vasm 68000 (`VASM`, `PATH`, puis `~/Logiciels/vbcc/bin`).
    fn vasm68k() -> Option<std::path::PathBuf> {
        find_vasm("VASM", "vasmm68k_mot")
    }

    #[test]
    fn atari_example_assembles() {
        let Some(vasm) = vasm68k() else {
            eprintln!("vasmm68k_mot absent : assemblage non vérifié");
            return;
        };
        for (machine, mode, id) in [
            ("atari-st", "sw-low", "atari-asm"),
            ("atari-ste", "sw-med", "atari-asm"),
            ("atari-falcon", "sw-256", "falcon-asm"),
            ("atari-falcon", "sw-tc", "falcon-asm"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, id, &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-atari-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Ftos", "-o", "exemple.prg", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{machine}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let prg = std::fs::read(dir.join("exemple.prg")).unwrap();
            assert_eq!(&prg[..2], &[0x60, 0x1A], "en-tête GEMDOS");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Apple //e : données relues par le décodeur inverse ; programme
    /// d'exemple assemblé par vasm (6502).
    #[test]
    fn a2_roundtrip_and_example_assembles() {
        let mut p = project("apple2e", "sw-hgr");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            // Un groupe par ligne : violet/vert, puis bleu/orange.
            let group: [u32; 4] = if q.y % 2 == 0 {
                [0, 5, 1, 2]
            } else {
                [0, 5, 3, 4]
            };
            f.paint(q, Ink::Color(group[(q.x % 4) as usize]), Transparency::Mask);
            if (q.x + q.y) % 5 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        assert!(!validate_project(&p).has_errors());
        let files = run_export(&p, "a2-asm", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".a2h")).unwrap();
        let per_frame = (4 * size.width / 7 * size.height) as usize;
        let decoded =
            apple2::decode_frame(&data.bytes[..per_frame], size.width, size.height).unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| frame.pixels.get(q).unwrap());
            assert_eq!(decoded[i], want, "{q:?}");
        }
        let Some(vasm) = find_vasm("VASM6502", "vasm6502_oldstyle") else {
            eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ex-a2-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let r = std::process::Command::new(&vasm)
            .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let bin = std::fs::read(dir.join("exemple.bin")).unwrap();
        assert_eq!(bin[0], 0x78, "SEI en tête");
        assert!(0x6000 + bin.len() <= 0xBF00);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Apple //e, basse et double basse résolution : données relues par le
    /// décodeur inverse ; programme d'exemple assemblé par vasm (6502).
    #[test]
    fn a2_lores_roundtrip_and_example_assembles() {
        for (mode, double) in [("sw-lgr", false), ("sw-dlgr", true)] {
            let mut p = project("apple2e", mode);
            let size = p.sheets[0].sprites[0].size;
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for q in size.rect().points() {
                f.paint(
                    q,
                    Ink::Color((q.x * 3 + q.y) as u32 % 16),
                    Transparency::Mask,
                );
                if (q.x + q.y) % 4 == 0 {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let files = run_export(&p, "a2-asm", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".a2l")).unwrap();
            let per_frame = (2 * size.width * size.height.div_ceil(2)) as usize;
            let decoded =
                apple2::decode_lores(&data.bytes[..per_frame], size.width, size.height, double)
                    .unwrap();
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for (i, q) in size.rect().points().enumerate() {
                let want = frame
                    .is_opaque(q, Transparency::Mask)
                    .then(|| frame.pixels.get(q).unwrap());
                assert_eq!(decoded[i], want, "{mode} {q:?}");
            }
            let Some(vasm) = find_vasm("VASM6502", "vasm6502_oldstyle") else {
                eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
                continue;
            };
            let dir = std::env::temp_dir().join(format!("ex-a2l-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode} : {}",
                String::from_utf8_lossy(&r.stderr)
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Apple //e double haute résolution : données relues par le décodeur
    /// inverse ; programme d'exemple assemblé par vasm.
    #[test]
    fn a2_dhgr_roundtrip_and_example_assembles() {
        let mut p = project("apple2e", "sw-dhgr");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            f.paint(
                q,
                Ink::Color((q.x * 3 + q.y) as u32 % 16),
                Transparency::Mask,
            );
            if (q.x + q.y) % 5 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        let files = run_export(&p, "a2-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().any(|f| f.name == "a2_dhgr.s"));
        let data = files.iter().find(|f| f.name.ends_with(".a2d")).unwrap();
        let per_frame = (4 * (2 * size.width / 7) * size.height) as usize;
        let decoded =
            apple2::decode_dhgr(&data.bytes[..per_frame], size.width, size.height).unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| frame.pixels.get(q).unwrap());
            assert_eq!(decoded[i], want, "{q:?}");
        }
        let Some(vasm) = find_vasm("VASM6502", "vasm6502_oldstyle") else {
            eprintln!("vasm6502_oldstyle absent : assemblage non vérifié");
            return;
        };
        let dir = std::env::temp_dir().join(format!("ex-a2d-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        let r = std::process::Command::new(&vasm)
            .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Apple IIGS : données relues par le décodeur inverse ; programme
    /// d'exemple assemblé par ca65 et lié par ld65.
    #[test]
    fn gs_roundtrip_and_example_assembles() {
        let mut p = project("apple2gs", "sw-shr320");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            f.paint(
                q,
                Ink::Color((q.x + 3 * q.y) as u32 % 16),
                Transparency::Mask,
            );
            if (q.x + q.y) % 4 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        let files = run_export(&p, "gs-asm", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".gss")).unwrap();
        let per_frame = (size.width * size.height) as usize;
        let decoded =
            apple2gs::decode_frame(&data.bytes[..per_frame], size.width, size.height).unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| frame.pixels.get(q).unwrap());
            assert_eq!(decoded[i], want, "{q:?}");
        }
        let pal = files.iter().find(|f| f.name.ends_with(".pal")).unwrap();
        assert_eq!(pal.bytes.len(), 32);
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : assemblage non vérifié");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ex-gs-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        for (tool, args) in [
            ("ca65", vec!["-o", "exemple.o", "exemple.s"]),
            (
                "ld65",
                vec!["-C", "exemple.cfg", "-o", "exemple.bin", "exemple.o"],
            ),
        ] {
            let r = std::process::Command::new(tool)
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tool}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
        }
        // SEI, CLC, XCE en tête.
        let bin = std::fs::read(dir.join("exemple.bin")).unwrap();
        assert_eq!(&bin[..3], &[0x78, 0x18, 0xFB]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// CPC BASIC : programme et disquette produits, options vérifiées
    /// (frames, data, adresse, option inconnue refusée).
    #[test]
    fn cpc_basic_exports_and_options() {
        let mut p = project("cpc", "sw-mode1");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            f.paint(
                q,
                Ink::Color((q.x as u32 + q.y as u32) % 4),
                Transparency::Mask,
            );
        }
        for id in ["cpc-basic", "cpc-basic-ext"] {
            let files = run_export(&p, id, &ExportScope::Project).unwrap();
            let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
            let text = String::from_utf8_lossy(&bas.bytes);
            assert!(text.contains("MEMORY &"), "{id}");
            assert!(text.contains("\r\n"), "{id} : fins de ligne CR LF");
            if id == "cpc-basic-ext" {
                // Fond sauvegardé par défaut (un tampon).
                assert!(text.contains("|EFFACE,0:|SPRITE,0,0,x,y,f"));
            } else {
                assert!(text.contains("CALL &"));
            }
            let files0 = run_export_with(
                &p,
                id,
                &ExportScope::Project,
                &ExportOptions::parse(["fonds=0"]).unwrap(),
            )
            .unwrap();
            let text0 = String::from_utf8_lossy(&files0[0].bytes).into_owned();
            assert!(text0.contains("CLS #1"), "{id} sans tampon");
            assert!(!text0.contains("tampons de fond"), "{id}");
            assert!(
                run_export_with(
                    &p,
                    id,
                    &ExportScope::Project,
                    &ExportOptions::parse(["fonds=17"]).unwrap()
                )
                .is_err()
            );
            let dsk = files.iter().find(|f| f.name.ends_with(".dsk")).unwrap();
            assert_eq!(dsk.bytes.len(), 256 + 40 * 0x1300);
            assert_eq!(&dsk.bytes[256 + 256 + 1..256 + 256 + 12], b"SPRITES BAS");
        }
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let files = run_export_with(
            &p,
            "cpc-basic",
            &ExportScope::Project,
            &opts(&[
                "data=decimal",
                "adresse=&9000",
                "ligne=100",
                "pas=5",
                "exemple=non",
            ]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("100 "));
        assert!(text.contains("MEMORY &8FFF"));
        assert!(!text.contains("MODE 1"));
        assert!(!text.contains("DATA \""));
        assert!(
            run_export_with(
                &p,
                "cpc-basic",
                &ExportScope::Project,
                &opts(&["inconnue=1"])
            )
            .is_err()
        );
        assert!(
            run_export_with(
                &p,
                "cpc-basic",
                &ExportScope::Project,
                &opts(&["frames=5-6"])
            )
            .is_err()
        );
    }

    /// Exports Applesoft de l'Apple //e : familles A et B, modes, options,
    /// refus.
    #[test]
    fn a2_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for mode in ["sw-hgr", "sw-lgr", "sw-dlgr"] {
            let p = project("apple2e", mode);
            for (id, needle) in [("a2-basic", "CALL 24576"), ("a2-basic-ext", "& 0,")] {
                let files = run_export(&p, id, &ExportScope::Project).unwrap();
                let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
                assert!(text.contains(needle), "{id} {mode}");
                assert!(text.contains("HIMEM: 24576"), "{id}");
                assert_eq!(text.contains("POKE 1013,76"), id == "a2-basic-ext");
                assert_eq!(text, text.to_uppercase(), "{id} {mode}");
            }
        }
        assert!(!A2Basic.supports("apple2e", "sw-dhgr"));
        // Fond sauvegardé par défaut (un tampon) ; fonds=0 revient aux
        // effacements par HPLOT.
        let p = project("apple2e", "sw-hgr");
        let text0 = |o: &[&str]| {
            let files = run_export_with(&p, "a2-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&[]).contains("POKE 24587,0 : CALL 24579"));
        assert!(!text0(&[]).contains("HPLOT"));
        assert!(text0(&["fonds=0"]).contains("HPLOT"));
        assert!(!text0(&["fonds=0"]).contains("CALL 24579"));
        // Le code de la haute résolution laisse peu de place au programme
        // ($801-$1FFF) : les DATA décimales du projet d'essai sont
        // refusées proprement, la basse résolution les accepte.
        assert!(
            run_export_with(
                &p,
                "a2-basic",
                &ExportScope::Project,
                &opts(&["data=decimal"])
            )
            .is_err()
        );
        let p = project("apple2e", "sw-lgr");
        let files = run_export_with(
            &p,
            "a2-basic",
            &ExportScope::Project,
            &opts(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("1000 "));
        assert!(!text.contains("HLIN"));
        assert!(text.contains("READ K : S = 0"));
        for bad in ["adresse=24576", "frames=2-3", "exemple=parfois", "fonds=17"] {
            assert!(
                run_export_with(&p, "a2-basic-ext", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Export BASIC 1.0 Thomson : machines, modes, palette et mode TO8,
    /// options, refus.
    #[test]
    fn thomson_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for (machine, mode, top) in [
            ("thomson-mo5", "sw-attr8x1", "CLEAR 300,"),
            ("thomson-to7", "sw-attr8x1-to770", "CLEAR 300,"),
            ("thomson-to8", "sw-attr8x1", "POKE &HE7DC,0"),
            ("thomson-to8", "sw-bitmap4", "POKE &HE7DC,33"),
            ("thomson-to8", "sw-bitmap16", "POKE &HE7DC,123"),
            ("thomson-to9", "sw-attr8x1", "POKE &HE7DC,0"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "thomson-basic", &ExportScope::Project).unwrap();
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(text.contains(top), "{machine} {mode}");
            assert!(text.contains("POKE B+9,0:EXEC B+2\n"), "{machine} {mode}");
            assert_eq!(text, text.to_uppercase(), "{machine} {mode}");
            assert_eq!(
                text.contains("E7DB"),
                machine == "thomson-to8" || machine == "thomson-to9"
            );
        }
        assert!(!ThomsonBasic.supports("thomson-to7", "sw-attr8x1-to7"));
        assert_eq!(
            ThomsonBasic.status_for("thomson-to7", "sw-attr8x1-to770"),
            ExportStatus::Experimental
        );
        let p = project("thomson-mo5", "sw-attr8x1");
        let text0 = |o: &[&str]| {
            let files =
                run_export_with(&p, "thomson-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&["fonds=0"]).contains(":CLS\n"));
        assert!(!text0(&["fonds=0"]).contains("EXEC B+2"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(t.contains("READ K:S=0"));
        for bad in [
            "adresse=1000",
            "frames=2-3",
            "exemple=parfois",
            "fonds=17",
            "ligne=64000",
        ] {
            assert!(
                run_export_with(&p, "thomson-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Exports RP6502 : image XRAM, programme ca65, ROM, refus.
    #[test]
    fn rp6502_exports() {
        for mode in [
            "hw-m5-1bpp",
            "hw-m5-2bpp",
            "hw-m5-4bpp",
            "hw-m5-8bpp",
            "hw-m5c-4bpp",
            "hw-m4-16bpp",
        ] {
            let p = project("rp6502", mode);
            let data = run_export(&p, "rp6502-xram", &ExportScope::Project).unwrap();
            let xram = data.iter().find(|f| f.name.ends_with(".xram")).unwrap();
            let files = run_export(&p, "rp6502-asm", &ExportScope::Project).unwrap();
            let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
            for n in ["exemple.s", "exemple.cfg", "xram.bin", "exemple.rp6502"] {
                assert!(names.contains(&n), "{mode} : {n}");
            }
            let bin = files.iter().find(|f| f.name == "xram.bin").unwrap();
            assert_eq!(bin.bytes, xram.bytes, "{mode}");
            assert_eq!(xram.bytes.len() % 2, 0, "{mode}");
            let rom = files.iter().find(|f| f.name == "exemple.rp6502").unwrap();
            assert!(rom.bytes.starts_with(b"#!RP6502\r\n#>$"), "{mode}");
            let text = String::from_utf8_lossy(&rom.bytes);
            assert!(text.contains("\r\n$0200 $"), "{mode}");
            assert!(text.contains("$FFFC $002 "), "{mode}");
            let src = files.iter().find(|f| f.name == "exemple.s").unwrap();
            let src = String::from_utf8_lossy(&src.bytes);
            assert!(src.contains("rb_params:\n        .byte $0"), "{mode}");
            let mode_byte = if mode.starts_with("hw-m4") {
                "$04"
            } else {
                "$05"
            };
            assert!(
                src.contains(&format!("rb_params:\n        .byte {mode_byte},")),
                "{mode}"
            );
        }
        // Mode 5 personnalisé : OPTIONS $38, entrées de 10 octets.
        let p = project("rp6502", "hw-m5c-4bpp");
        let files = run_export(&p, "rp6502-asm", &ExportScope::Project).unwrap();
        let src = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(src.contains("rb_params:\n        .byte $05,$38,$01,$0A,"));
        assert!(!RpAsm.supports("dai", "hw-m5-4bpp"));
        assert!(RpXram.supports("rp6502", "hw-m4-16bpp"));
    }

    /// Export Microsoft BASIC du RP6502 : chargeur, xreg, sous-programmes,
    /// options, refus.
    #[test]
    fn rp6502_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for mode in ["hw-m5-4bpp", "hw-m5c-8bpp", "hw-m4-16bpp"] {
            let p = project("rp6502", mode);
            let files = run_export(&p, "rp6502-basic", &ExportScope::Project).unwrap();
            assert!(files[0].name.ends_with(".bas"));
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(
                text.contains("POKE 65510,0:POKE 65511,0:POKE 65509,1:READ N"),
                "{mode}"
            );
            assert!(
                text.contains(" POKE 65519,1:WAIT 65522,128,128:RETURN\n"),
                "{mode}"
            );
            assert!(text.contains(" DATA 1,0,0,0,1\n"), "{mode}");
            assert!(
                text.contains("-> POSITION") && text.contains("-> IMAGE"),
                "{mode}"
            );
            assert_eq!(text, text.to_uppercase(), "{mode}");
            assert!(text.lines().all(|l| l.len() <= 100), "{mode}");
        }
        let p = project("rp6502", "hw-m5-4bpp");
        let text0 = |o: &[&str]| {
            let files =
                run_export_with(&p, "rp6502-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&[]).contains("WAIT 65507,255,V"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(t.contains("READ M:S=0"));
        assert!(!t.contains("WAIT 65507"));
        for bad in ["fonds=1", "frames=0-0", "exemple=parfois", "ligne=64000"] {
            assert!(
                run_export_with(&p, "rp6502-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
        assert!(RpBasic.is_basic_program());
    }

    /// Export IS-BASIC de l'Enterprise : GRAPHICS par mode, palette, FIXBIAS,
    /// options, refus.
    #[test]
    fn ep_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for (mode, open, palette) in [
            ("sw-pixel2", "GRAPHICS HIRES 2\n", true),
            ("sw-pixel4", "GRAPHICS HIRES 4\n", true),
            ("sw-pixel16", "GRAPHICS HIRES 16\n", true),
            ("sw-pixel256", "GRAPHICS HIRES 256\n", false),
            ("sw-lpixel2", "GRAPHICS LORES 2\n", true),
            ("sw-lpixel4", "GRAPHICS LORES 4\n", true),
            ("sw-lpixel16", "GRAPHICS LORES 16\n", true),
            ("sw-lpixel256", "GRAPHICS LORES 256\n", false),
        ] {
            let p = project("enterprise", mode);
            let files = run_export(&p, "ep-basic", &ExportScope::Project).unwrap();
            assert!(files[0].name.ends_with(".bas"));
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(text.contains(open), "{mode}");
            assert_eq!(text.contains("SET PALETTE"), palette, "{mode}");
            assert_eq!(text.contains("SET BIAS"), mode.ends_with("16"), "{mode}");
            assert!(text.contains(" Z=USR(B+6,101)\n"), "{mode}");
            assert!(text.contains(" CODE B=HEX$(\"00\")\n"), "{mode}");
            assert_eq!(text, text.to_uppercase(), "{mode}");
        }
        assert!(!EpBasic.supports("enterprise", "sw-attr"));
        assert!(!EpBasic.supports("dai", "sw-pixel4"));
        let p = project("enterprise", "sw-pixel4");
        let text0 = |o: &[&str]| {
            let files = run_export_with(&p, "ep-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&[]).contains(" Z=USR(B+3,0)\n"));
        assert!(!text0(&["fonds=0"]).contains("USR(B+3"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(t.contains(" READ K\n"));
        assert!(!t.contains("FOR F="));
        for bad in [
            "frames=2-3",
            "exemple=parfois",
            "fonds=17",
            "ligne=10000",
            "pas=2000",
        ] {
            assert!(
                run_export_with(&p, "ep-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Option `memoire` d'`ep-basic` : estimation de la place sur
    /// l'Enterprise 64, refus avec `memoire=64` au-delà, programme inchangé.
    #[test]
    fn ep_basic_ep64_memory() {
        use crate::basic::enterprise::{EP64_GRAPHICS_MIN, ep64_estimate};
        // Points mesurés dans MAME (pilote ep64) : FREE relevé avant
        // GRAPHICS (texte, bloc, FREE) ; l'estimation ne doit jamais le
        // dépasser.
        for (text, blob, free) in [
            (3_246, 760, 39_735),
            (9_452, 3_192, 31_297),
            (19_292, 7_032, 17_977),
            (19_948, 7_288, 17_089),
            (14_928, 3_192, 26_320),
        ] {
            assert!(ep64_estimate(text, blob) <= free, "{text} {blob}");
        }
        // 60 frames de 16×16 : « Insufficient memory » constaté.
        assert!(ep64_estimate(22_572, 8_312) < EP64_GRAPHICS_MIN as i64);
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let sized = |h: u32| {
            let (_, mode) = find_mode("enterprise", "sw-pixel4").unwrap();
            Project::new(
                "G",
                "enterprise",
                "sw-pixel4",
                default_palette(mode),
                sprite_core::Size::new(128, h),
                sprite_hardware::model::default_fill(mode),
            )
            .unwrap()
        };
        let manifest = |files: &[OutputFile]| {
            let m = files
                .iter()
                .find(|f| f.name.ends_with(".manifest.txt"))
                .unwrap();
            String::from_utf8_lossy(&m.bytes).into_owned()
        };
        // 128×92 tient (environ 16 453 octets), 128×96 non (environ 15 437).
        let small = sized(92);
        let a = run_export_with(&small, "ep-basic", &ExportScope::Project, &opts(&[])).unwrap();
        let b = run_export_with(
            &small,
            "ep-basic",
            &ExportScope::Project,
            &opts(&["memoire=64"]),
        )
        .unwrap();
        assert_eq!(a[0].bytes, b[0].bytes);
        assert!(manifest(&a).contains("mémoire : tient sur l'Enterprise 64 et l'Enterprise 128"));
        let big = sized(96);
        let a = run_export_with(&big, "ep-basic", &ExportScope::Project, &opts(&[])).unwrap();
        assert!(manifest(&a).contains("mémoire : Enterprise 128 seulement"));
        let err = run_export_with(
            &big,
            "ep-basic",
            &ExportScope::Project,
            &opts(&["memoire=64"]),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("Enterprise 64"), "{err}");
        assert!(err.contains("16393"), "{err}");
        assert!(err.contains("memoire=128"), "{err}");
        assert!(
            run_export_with(
                &big,
                "ep-basic",
                &ExportScope::Project,
                &opts(&["memoire=48"])
            )
            .is_err()
        );
    }

    /// Export BASIC du DAI : MODE et COLORG par mode, options, refus.
    #[test]
    fn dai_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for (mode, open) in [
            ("sw-352-16", "MODE 5\n"),
            ("sw-352-4", "MODE 6:COLORG "),
            ("sw-176-16", "MODE 3\n"),
            ("sw-176-4", "MODE 4:COLORG "),
            ("sw-88-16", "MODE 1\n"),
            ("sw-88-4", "MODE 2:COLORG "),
        ] {
            let p = project("dai", mode);
            let files = run_export(&p, "dai-basic", &ExportScope::Project).unwrap();
            assert!(files[0].name.ends_with(".bas"));
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(text.contains(open), "{mode}");
            assert!(text.contains("POKE B+11,0:CALLM B+3\n"), "{mode}");
            assert_eq!(text, text.to_uppercase(), "{mode}");
            assert!(text.lines().all(|l| l.len() <= 100), "{mode}");
            // Chargement en mode texte, puis ouverture de l'écran graphique.
            let load = text.find("READ N").unwrap();
            let first_mode = text.find(" MODE ").unwrap();
            assert!(load < first_mode, "{mode}");
        }
        for mode in ["sw-528-16", "sw-528-4"] {
            assert!(!DaiBasic.supports("dai", mode));
        }
        assert!(!DaiBasic.supports("thomson-mo5", "sw-352-16"));
        let p = project("dai", "sw-352-16");
        let text0 = |o: &[&str]| {
            let files = run_export_with(&p, "dai-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(
            text0(&["fonds=0"])
                .lines()
                .any(|l| l.contains(" FOR F=0 TO ") && l.ends_with(":MODE 5"))
        );
        assert!(!text0(&["fonds=0"]).contains("CALLM B+3"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(t.contains("READ K:S=0"));
        assert!(!t.contains("FOR F="));
        for bad in ["frames=2-3", "exemple=parfois", "fonds=17", "ligne=65536"] {
            assert!(
                run_export_with(&p, "dai-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Exports SAM BASIC : familles A et B, modes, disquette, options, refus.
    #[test]
    fn sam_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for mode in ["sw-mode1", "sw-mode2", "sw-mode3", "sw-mode4"] {
            let p = project("sam-coupe", mode);
            for (id, needle) in [("sam-basic", "CALL b,0\n"), ("sam-basic-ext", "efface 0\n")] {
                let files = run_export(&p, id, &ExportScope::Project).unwrap();
                let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
                let mgt = files.iter().find(|f| f.name.ends_with(".mgt")).unwrap();
                let text = String::from_utf8_lossy(&bas.bytes).into_owned();
                assert!(text.contains(needle), "{id} {mode}");
                assert!(
                    text.contains(&format!("MODE {}\n", &mode[7..])),
                    "{id} {mode}"
                );
                assert!(text.contains("CLEAR 65535\n"), "{id} {mode}");
                assert_eq!(text.contains("DEF PROC"), id == "sam-basic-ext");
                assert_eq!(mgt.bytes.len(), crate::native::sam_basic::MGT_SIZE);
                assert_eq!(&mgt.bytes[1..11], b"auto      ");
            }
        }
        assert!(!SamBasic.supports("zx-spectrum", "sw-mode4"));
        let p = project("sam-coupe", "sw-mode4");
        let text0 = |o: &[&str]| {
            let files = run_export_with(&p, "sam-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&["fonds=0"]).contains(": CLS\n"));
        assert!(!text0(&["fonds=0"]).contains("CALL b,0\n"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(!t.contains("PAUSE"));
        assert!(t.contains("READ k: LET s=0"));
        for bad in [
            "adresse=1000",
            "frames=2-3",
            "exemple=parfois",
            "fonds=17",
            "ligne=65300",
        ] {
            assert!(
                run_export_with(&p, "sam-basic-ext", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Exports BASIC de l'Oric : familles A et B, cassette, options, refus.
    #[test]
    fn oric_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let p = project("oric", "sw-hires");
        for (id, needle) in [("oric-basic", "CALL B+3"), ("oric-basic-ext", ":! 0\n")] {
            let files = run_export(&p, id, &ExportScope::Project).unwrap();
            let bas = files.iter().find(|f| f.name.ends_with(".bas")).unwrap();
            let tap = files.iter().find(|f| f.name.ends_with(".tap")).unwrap();
            let text = String::from_utf8_lossy(&bas.bytes).into_owned();
            assert!(text.contains(needle), "{id}");
            assert!(text.contains("HIMEM "), "{id}");
            assert!(
                text.contains("\n") && text.lines().all(|l| l.len() <= 78),
                "{id}"
            );
            assert_eq!(text.contains("DOKE 757,B+11"), id == "oric-basic-ext");
            assert_eq!(text, text.to_uppercase(), "{id}");
            // La cassette porte le programme tokenisé du texte.
            let tokens = crate::native::oric_tap::tokenize(&text).unwrap();
            assert_eq!(
                &tap.bytes[tap.bytes.len() - 1 - tokens.len()..tap.bytes.len() - 1],
                &tokens[..]
            );
        }
        assert!(!OricBasic.supports("oric", "sw-text"));
        let text0 = |o: &[&str]| {
            let files = run_export_with(&p, "oric-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&files[0].bytes).into_owned()
        };
        assert!(text0(&["fonds=0"]).contains("FILL "));
        assert!(!text0(&["fonds=0"]).contains("CALL B+3"));
        let t = text0(&["ligne=1000", "pas=5", "exemple=non", "data=decimal"]);
        assert!(t.starts_with("1000 "));
        assert!(!t.contains("WAIT"));
        assert!(t.contains("READ K:S=0"));
        for bad in [
            "adresse=24576",
            "frames=2-3",
            "exemple=parfois",
            "fonds=17",
            "ligne=64000",
        ] {
            assert!(
                run_export_with(&p, "oric-basic-ext", &ExportScope::Project, &opts(&[bad]))
                    .is_err(),
                "{bad}"
            );
        }
    }

    /// Exports SuperBASIC du QL : familles A et B, modes, options, refus.
    #[test]
    fn ql_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for mode in ["sw-mode4", "sw-mode8"] {
            let p = project("sinclair-ql", mode);
            for (id, needle) in [
                ("ql-basic", "CALL a+8,0,0,"),
                ("ql-basic-ext", "SPRITE 0,0,"),
            ] {
                let files = run_export(&p, id, &ExportScope::Project).unwrap();
                let bas = files.iter().find(|f| f.name.ends_with("_bas")).unwrap();
                let text = String::from_utf8_lossy(&bas.bytes).into_owned();
                assert!(text.contains(needle), "{id} {mode}");
                assert!(text.contains("a=RESPR("), "{id}");
                assert!(
                    text.contains(if mode == "sw-mode8" {
                        "MODE 8"
                    } else {
                        "MODE 4"
                    }),
                    "{id} {mode}"
                );
                assert_eq!(text.contains("CALL a:REMark"), id == "ql-basic-ext");
            }
        }
        let p = project("sinclair-ql", "sw-mode4");
        let files = run_export_with(
            &p,
            "ql-basic",
            &ExportScope::Project,
            &opts(&["ligne=100", "pas=5", "exemple=non", "data=decimal"]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("100 "));
        assert!(!text.contains("REPeat anime"));
        assert!(text.contains("READ k:s=0"));
        // Fond : fonds=0 revient à l'effacement par BLOCK, sans EFFACE.
        let t0 = run_export_with(
            &p,
            "ql-basic-ext",
            &ExportScope::Project,
            &opts(&["fonds=0"]),
        )
        .unwrap();
        let t0 =
            String::from_utf8_lossy(&t0.iter().find(|f| f.name.ends_with("_bas")).unwrap().bytes)
                .into_owned();
        assert!(t0.contains("BLOCK"));
        assert!(!t0.contains("EFFACE 0"));
        for bad in ["adresse=1000", "ligne=40000", "frames=2-3", "fonds=17"] {
            assert!(
                run_export_with(&p, "ql-basic-ext", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
    }

    /// Exports BASIC du C64 : familles D et A, .prg, options, refus.
    #[test]
    fn c64_basic_exports() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for mode in ["hw-hires", "hw-multicolor"] {
            let p = project("c64", mode);
            for (id, needle) in [
                ("c64-basic-sprites", "poke 2040+h,b"),
                ("c64-basic", "sys 49152"),
            ] {
                let files = run_export(&p, id, &ExportScope::Project).unwrap();
                let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
                assert!(text.contains(needle), "{id} {mode}");
                assert!(text.contains("poke 52,"), "{id}");
                assert_eq!(
                    text,
                    text.to_lowercase(),
                    "{id} : texte petcat en minuscules"
                );
                let prg = files.iter().find(|f| f.name.ends_with(".prg")).unwrap();
                assert_eq!(
                    prg.bytes,
                    crate::native::c64_prg::tokenize(&text).unwrap(),
                    "{id}"
                );
                assert_eq!(
                    text.contains("poke v+28,255"),
                    mode == "hw-multicolor",
                    "{id} {mode}"
                );
            }
        }
        let p = project("c64", "hw-hires");
        let files = run_export_with(
            &p,
            "c64-basic",
            &ExportScope::Project,
            &opts(&[
                "agrandi=oui",
                "ligne=100",
                "pas=5",
                "exemple=non",
                "data=decimal",
            ]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("100 "));
        assert!(text.contains("poke v+23,255:poke v+29,255"));
        assert!(!text.contains("ti-t"));
        assert!(!text.contains("data \""));
        for bad in ["adresse=49152", "frames=3-4", "agrandi=2"] {
            assert!(
                run_export_with(
                    &p,
                    "c64-basic-sprites",
                    &ExportScope::Project,
                    &opts(&[bad])
                )
                .is_err(),
                "{bad}"
            );
        }
        // Multicolore : un second sprite qui demande une autre couleur
        // partagée ($D025) est refusé.
        let mut m = project("c64", "hw-multicolor");
        let mut b = m.sheets[0].sprites[0].clone();
        b.id = m.next_sprite_id();
        b.name = "autre".into();
        b.own_colors.insert(1, sprite_core::HwColor(9));
        m.sheets[0].sprites.push(b);
        let err = run_export(&m, "c64-basic", &ExportScope::Project).unwrap_err();
        assert!(err.to_string().contains("partagées"), "{err}");
        // Nom de projet sans équivalent PETSCII direct : remplacé.
        let mut n = project("c64", "hw-hires");
        n.name = "mon_jeu{1}".into();
        let files = run_export(&n, "c64-basic-sprites", &ExportScope::Project).unwrap();
        assert!(String::from_utf8_lossy(&files[0].bytes).contains("rem mon-jeu-1-"));
    }

    /// Export MSX-BASIC des modes bitmap : modes, options, refus.
    #[test]
    fn msx_basic_bitmap_export() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        for (machine, mode, screen) in [
            ("msx2", "sw-screen5", "SCREEN 5:"),
            ("msx2", "sw-screen8", "SCREEN 8:"),
            ("msx2plus", "sw-yjk", "SCREEN 12:"),
            ("msx-turbo-r", "sw-yae", "SCREEN 10:"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "msx-basic", &ExportScope::Project)
                .unwrap_or_else(|e| panic!("{machine}/{mode} : {e}"));
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(text.contains(screen), "{mode}");
            assert!(
                text.contains("DEFUSR=B") && text.contains("U=USR(0)"),
                "{mode}"
            );
            // Fond sauvegardé par défaut (un tampon) : restauration par USR1.
            assert!(
                text.contains("DEFUSR1=B+3") && text.contains("U=USR1(0)"),
                "{mode}"
            );
            assert_eq!(
                text.contains("COLOR=("),
                mode != "sw-screen8" && mode != "sw-yjk"
            );
            assert!(files.iter().any(|f| f.name.ends_with(".dsk")));
        }
        let p = project("msx2", "sw-screen7");
        let files = run_export_with(
            &p,
            "msx-basic",
            &ExportScope::Project,
            &opts(&["ligne=500", "pas=2", "exemple=non", "data=decimal"]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("500 "));
        assert!(!text.contains("USR(0):TIME"));
        assert!(!text.contains("DATA \""));
        for bad in ["adresse=40000", "frames=2-3", "data=octal", "fonds=17"] {
            assert!(
                run_export_with(&p, "msx-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
        // Trop gros pour la mémoire du BASIC : 128×64 en SCREEN 8, 3 frames.
        let mut big = project("msx2", "sw-screen8");
        let sprite = &mut big.sheets[0].sprites[0];
        sprite.size = sprite_core::Size::new(128, 64);
        let (_, m8) = find_mode("msx2", "sw-screen8").unwrap();
        let frame =
            sprite_core::Frame::new(sprite.size, sprite_hardware::model::default_fill(m8)).unwrap();
        sprite.animations[0].frames = vec![frame.clone(), frame.clone(), frame];
        let err = run_export(&big, "msx-basic", &ExportScope::Project).unwrap_err();
        assert!(err.to_string().contains("mémoire"), "{err}");
    }

    /// Export MSX-BASIC à sprites matériels : MSX1 et mode 2, disquette,
    /// options, refus.
    #[test]
    fn msx_basic_sprites_export() {
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let mut p = project("msx1", "hw-sprite");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points().filter(|q| (q.x + q.y) % 2 == 0) {
            f.paint(q, Ink::Color(1), Transparency::Index(0));
        }
        let files = run_export(&p, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("SPRITE$(P)=S$"));
        assert!(text.contains("PUT SPRITE 0,("));
        let dsk = files.iter().find(|f| f.name.ends_with(".dsk")).unwrap();
        assert_eq!(dsk.bytes.len(), 737_280);
        assert_eq!(&dsk.bytes[7 * 512..7 * 512 + 11], b"AUTOEXECBAS");
        assert_eq!(&dsk.bytes[7 * 512 + 32..7 * 512 + 43], b"SPRITES BAS");
        let files = run_export_with(
            &p,
            "msx-basic-sprites",
            &ExportScope::Project,
            &opts(&[
                "screen=1",
                "agrandi=oui",
                "ligne=1000",
                "pas=5",
                "exemple=non",
                "data=decimal",
            ]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("1000 "));
        assert!(text.contains("SCREEN 1,"));
        assert!(!text.contains("PUT SPRITE 0,("));
        assert!(!text.contains("DATA \""));
        for bad in ["screen=5", "inconnue=1", "frames=4-5", "agrandi=peut-etre"] {
            assert!(
                run_export_with(
                    &p,
                    "msx-basic-sprites",
                    &ExportScope::Project,
                    &opts(&[bad])
                )
                .is_err(),
                "{bad}"
            );
        }
        let mut p2 = project("msx2", "hw-sprite-m2");
        let size = p2.sheets[0].sprites[0].size;
        let f = p2.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points().filter(|q| q.x % 3 != 0) {
            f.paint(q, Ink::Color(1 + q.y as u32 % 15), Transparency::Index(0));
        }
        let files = run_export(&p2, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("SCREEN 5,"));
        assert!(text.contains("COLOR=(1,"));
        assert!(text.contains("COLOR SPRITE$(0)=C$(F)"));
        assert!(
            run_export_with(
                &p2,
                "msx-basic-sprites",
                &ExportScope::Project,
                &opts(&["screen=2"])
            )
            .is_err()
        );
    }

    /// Exports BASIC du Spectrum : fichiers, options, refus.
    #[test]
    fn zx_basic_exports_and_options() {
        let p = project("zx-spectrum", "sw-attr8x8");
        let opts = |list: &[&str]| ExportOptions::parse(list.iter().copied()).unwrap();
        let files = run_export(&p, "zx-basic", &ExportScope::Project).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert!(
            names.iter().any(|n| n.ends_with(".bas")) && names.iter().any(|n| n.ends_with(".tap"))
        );
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("RANDOMIZE USR"));
        let files = run_export_with(
            &p,
            "zx-basic",
            &ExportScope::Project,
            &opts(&[
                "adresse=40000",
                "ligne=100",
                "pas=5",
                "exemple=non",
                "data=decimal",
            ]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.starts_with("100 "));
        assert!(text.contains("CLEAR 39999"));
        assert!(!text.contains("PAUSE"));
        assert!(!text.contains("DATA \""));
        // Fond : fonds=0 revient à l'effacement par PRINT AT et retire les
        // tampons ; 17 tampons sont refusés.
        let text0 = |o: &[&str]| {
            let f = run_export_with(&p, "zx-basic", &ExportScope::Project, &opts(o)).unwrap();
            String::from_utf8_lossy(&f[0].bytes).into_owned()
        };
        assert!(!text0(&[]).contains("PRINT AT"));
        assert!(text0(&["fonds=0"]).contains("PRINT AT"));
        let b0 =
            run_export_with(&p, "zx-boriel", &ExportScope::Project, &opts(&["fonds=0"])).unwrap();
        let b0 = String::from_utf8_lossy(&b0[0].bytes).into_owned();
        assert!(!b0.contains("SpriteShowSave(0, 0, "));
        for bad in [
            "adresse=20000",
            "ligne=10000",
            "inconnue=1",
            "frames=3-4",
            "fonds=17",
        ] {
            assert!(
                run_export_with(&p, "zx-basic", &ExportScope::Project, &opts(&[bad])).is_err(),
                "{bad}"
            );
        }
        let files = run_export(&p, "zx-boriel", &ExportScope::Project).unwrap();
        assert!(!files.iter().any(|f| f.name.ends_with(".tap")));
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("SpriteShowSave(0, 0, "));
        assert!(text.contains("DO\n"));
        let files = run_export_with(
            &p,
            "zx-boriel",
            &ExportScope::Project,
            &opts(&["exemple=non"]),
        )
        .unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(!text.contains("DO\n"));
        assert!(
            run_export_with(
                &p,
                "zx-boriel",
                &ExportScope::Project,
                &opts(&["adresse=40000"])
            )
            .is_err()
        );
    }

    /// Apple IIGS en mode 640 : octet de ligne $80, 4 points par octet,
    /// décodeur inverse, statut « validé par tests », programme assemblé.
    #[test]
    fn gs_640_export_and_example_assembles() {
        use sprite_hardware::profiles::apple2gs::shr640_base;
        let mut p = project("apple2gs", "sw-shr640");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            let v = shr640_base(q.x as u32) + (q.y as u32 % 4);
            f.paint(q, Ink::Color(v), Transparency::Mask);
            if (q.x + q.y) % 5 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        let files = run_export(&p, "gs-asm", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".gsc")).unwrap();
        let per_line = (size.width / 2) as usize + 1;
        assert!(data.bytes.chunks_exact(per_line).all(|l| l[0] == 0x80));
        let decoded = apple2gs::decode_frame_640(
            &data.bytes[..per_line * size.height as usize],
            size.width,
            size.height,
        )
        .unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| frame.pixels.get(q).unwrap());
            assert_eq!(decoded[i], want, "{q:?}");
        }
        for id in ["gs-shr", "gs-asm"] {
            let e = find_exporter(id).unwrap();
            assert_eq!(
                e.status_for("apple2gs", "sw-shr640"),
                ExportStatus::TestedByVectors
            );
            assert_eq!(
                e.status_for("apple2gs", "sw-shr320"),
                ExportStatus::EmulatorVerified
            );
        }
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : assemblage non vérifié");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ex-gs-640-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        for (tool, args) in [
            ("ca65", vec!["-o", "exemple.o", "exemple.s"]),
            (
                "ld65",
                vec!["-C", "exemple.cfg", "-o", "exemple.bin", "exemple.o"],
            ),
        ] {
            let r = std::process::Command::new(tool)
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tool}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Apple IIGS en remplissage : octet de ligne $20, index 0 conservé,
    /// programme d'exemple assemblé.
    #[test]
    fn gs_fill_export_and_example_assembles() {
        let mut p = project("apple2gs", "sw-shr320-fill");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            let v = if q.x == 0 || q.x % 3 != 0 { 5 } else { 0 };
            f.paint(q, Ink::Color(v), Transparency::Mask);
        }
        let files = run_export(&p, "gs-asm", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".gsc")).unwrap();
        let per_line = size.width as usize + 1;
        assert!(data.bytes.chunks_exact(per_line).all(|l| l[0] == 0x20));
        let decoded = apple2gs::decode_frame_scb(
            &data.bytes[..per_line * size.height as usize],
            size.width,
            size.height,
        )
        .unwrap();
        assert_eq!(decoded[3], Some(0));
        assert_eq!(decoded[0], Some(5));
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : assemblage non vérifié");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ex-gs-fill-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        for (tool, args) in [
            ("ca65", vec!["-o", "exemple.o", "exemple.s"]),
            (
                "ld65",
                vec!["-C", "exemple.cfg", "-o", "exemple.bin", "exemple.o"],
            ),
        ] {
            let r = std::process::Command::new(tool)
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tool}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Apple IIGS à palette par ligne : données relues par le décodeur
    /// inverse (octet de palette par ligne) ; programme d'exemple assemblé
    /// par ca65 et lié par ld65.
    #[test]
    fn gs_scb_roundtrip_and_example_assembles() {
        let mut p = project("apple2gs", "sw-shr320-scb");
        let size = p.sheets[0].sprites[0].size;
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for q in size.rect().points() {
            let bank = (q.y as u32 * 3) % 16;
            f.paint(
                q,
                Ink::Color(bank * 16 + (q.x + 3 * q.y) as u32 % 16),
                Transparency::Mask,
            );
            if q.y == 2 || (q.x + q.y) % 4 == 0 {
                f.paint(q, Ink::Erase, Transparency::Mask);
            }
        }
        let files = run_export(&p, "gs-asm", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".gsc")).unwrap();
        let per_frame = ((size.width + 1) * size.height) as usize;
        let decoded =
            apple2gs::decode_frame_scb(&data.bytes[..per_frame], size.width, size.height).unwrap();
        let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (i, q) in size.rect().points().enumerate() {
            let want = frame
                .is_opaque(q, Transparency::Mask)
                .then(|| frame.pixels.get(q).unwrap());
            assert_eq!(decoded[i], want, "{q:?}");
        }
        // Ligne 2 vide : octet de palette $FF.
        assert_eq!(data.bytes[2 * (size.width as usize + 1)], 0xFF);
        let pal = files.iter().find(|f| f.name.ends_with(".pal")).unwrap();
        assert_eq!(pal.bytes.len(), 512);
        let routines = files.iter().find(|f| f.name == "gs_draw.s").unwrap();
        assert!(String::from_utf8_lossy(&routines.bytes).contains("gs_draw_scb:"));
        if std::process::Command::new("ca65")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("ca65 absent : assemblage non vérifié");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ex-gs-scb-{}", std::process::id()));
        write_outputs(&dir, &files).unwrap();
        for (tool, args) in [
            ("ca65", vec!["-o", "exemple.o", "exemple.s"]),
            (
                "ld65",
                vec!["-C", "exemple.cfg", "-o", "exemple.bin", "exemple.o"],
            ),
        ] {
            let r = std::process::Command::new(tool)
                .args(&args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tool}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Sinclair QL : données relues par le décodeur inverse ; programme
    /// d'exemple assemblé pour le 68008 (vasm).
    #[test]
    fn ql_roundtrip_and_example_assembles() {
        for (mode, mode8) in [("sw-mode4", false), ("sw-mode8", true)] {
            let mut p = project("sinclair-ql", mode);
            let size = p.sheets[0].sprites[0].size;
            let n = p.palettes[0].len() as u32;
            let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for q in size.rect().points() {
                f.paint(
                    q,
                    Ink::Color((q.x + 2 * q.y) as u32 % n),
                    Transparency::Mask,
                );
                if (q.x + q.y) % 4 == 0 {
                    f.paint(q, Ink::Erase, Transparency::Mask);
                }
            }
            let files = run_export(&p, "ql-asm", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".qls")).unwrap();
            let per_frame = (size.width / if mode8 { 4 } else { 8 } * size.height * 4) as usize;
            let decoded =
                ql::decode_frame(&data.bytes[..per_frame], size.width, size.height, mode8).unwrap();
            let frame = p.frame(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
            for (i, q) in size.rect().points().enumerate() {
                let want = frame
                    .is_opaque(q, Transparency::Mask)
                    .then(|| p.palettes[0].entries[frame.pixels.get(q).unwrap() as usize].0);
                assert_eq!(decoded[i], want, "{mode} {q:?}");
            }
            let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
            assert!(names.contains(&"ql_draw.s") && names.contains(&"exemple.s"));
            let Some(vasm) = vasm68k() else {
                eprintln!("vasmm68k_mot absent : assemblage non vérifié");
                continue;
            };
            let dir = std::env::temp_dir().join(format!("ex-ql-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args([
                    "-quiet",
                    "-m68008",
                    "-Fbin",
                    "-o",
                    "exemple_bin",
                    "exemple.s",
                ])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mode}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            // TRAP #0 en tête : $4E40.
            let bin = std::fs::read(dir.join("exemple_bin")).unwrap();
            assert_eq!(&bin[..2], &[0x4E, 0x40], "{mode}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn amiga_example_assembles() {
        let Some(vasm) = vasm68k() else {
            eprintln!("vasmm68k_mot absent : assemblage non vérifié");
            return;
        };
        for (machine, mode) in [
            ("amiga-ocs", "sw-lores32"),
            ("amiga-ocs", "sw-hires16"),
            ("amiga-aga", "sw-lores256"),
            ("amiga-ocs", "sw-ehb"),
            ("amiga-ocs", "sw-ham6"),
            ("amiga-aga", "sw-ham8"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "amiga-asm", &ExportScope::Project).unwrap();
            let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
            assert!(names.contains(&"amiga_blit.s") && names.contains(&"amiga_draw.s"));
            let src = String::from_utf8(
                files
                    .iter()
                    .find(|f| f.name == "exemple.s")
                    .unwrap()
                    .bytes
                    .clone(),
            )
            .unwrap();
            assert!(src.contains("bsr     amiga_blit_masked") && src.contains("$8240"));
            // Registres de palette : 32 en EHB, 16 en HAM6 (jamais 64).
            let pal = files.iter().find(|f| f.name.ends_with(".pal")).unwrap();
            match mode {
                "sw-ehb" => assert_eq!(pal.bytes.len(), 64),
                "sw-ham6" => {
                    assert_eq!(pal.bytes.len(), 32);
                    assert!(src.contains("dc.w $100,$6A00"), "BPLCON0 HAM6");
                }
                "sw-ham8" => {
                    // .pal AGA : 256 quartets forts puis 256 faibles.
                    assert_eq!(pal.bytes.len(), 1024);
                    assert!(src.contains("dc.w $100,$0A10"), "BPLCON0 HAM8");
                }
                _ => {}
            }
            let dir = std::env::temp_dir().join(format!("ex-amiga-{mode}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            for format in ["-Fhunkexe", "-Fbin"] {
                let r = std::process::Command::new(&vasm)
                    .args(["-quiet", format, "-nosym", "-o", "exemple", "exemple.s"])
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                assert!(
                    r.status.success(),
                    "{machine} {mode} {format}: {}",
                    String::from_utf8_lossy(&r.stderr)
                );
                let exe = std::fs::read(dir.join("exemple")).unwrap();
                if format == "-Fhunkexe" {
                    assert_eq!(&exe[..4], &[0, 0, 3, 0xF3], "HUNK_HEADER");
                    // Code relogeable : aucun bloc HUNK_RELOC32 ($3EC).
                    assert!(
                        !exe.chunks_exact(4).any(|w| w == [0, 0, 3, 0xEC]),
                        "relogement"
                    );
                }
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn ham6_export_refuses_unreachable_pixels() {
        use sprite_hardware::ham::{HamMode, rgba_of};
        let mut p = project("amiga-ocs", "sw-ham6");
        assert!(run_export(&p, "amiga-planar", &ExportScope::Project).is_ok());
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        // Noir (registre 0) puis $5A5 : deux composantes changent.
        f.paint(
            sprite_core::Point::new(1, 0),
            sprite_core::Ink::Color(rgba_of(HamMode::Ham6, 0x5A5).to_u32()),
            Transparency::Mask,
        );
        assert!(validate_project(&p).has_errors());
        assert!(run_export(&p, "amiga-planar", &ExportScope::Project).is_err());
    }

    #[test]
    fn scene_errors_do_not_block_sprite_export() {
        let mut p = project("msx1", "hw-sprite");
        let mut sc = sprite_core::Scene::new("sc", sprite_core::Size::new(256, 192));
        for i in 0..5 {
            sc.placements.push(sprite_core::Placement {
                sprite: 1,
                anim: 0,
                frame: 0,
                at: sprite_core::Point::new(i * 20, 0),
                combine: false,
            });
        }
        p.scenes.push(sc);
        assert!(validate_project(&p).has_errors());
        assert!(run_export(&p, "msx1-patterns", &ExportScope::Project).is_ok());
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

    /// Projet `c64/hw-composite` d'un sprite de trois couches (haute
    /// résolution 1 devant, multicolore, haute résolution 2 derrière) et
    /// d'une frame dont la ligne 0 porte les pixels donnés.
    fn composite_project(row0: &[(i32, u32)]) -> Project {
        use sprite_core::{LayerKind, LayerStack};
        let (_, m) = find_mode("c64", "hw-composite").unwrap();
        let mut p = Project::new(
            "compose",
            "c64",
            "hw-composite",
            default_palette(m),
            m.default_size,
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 2 },
        ]));
        let f = &mut s.animations[0].frames[0];
        for &(x, v) in row0 {
            f.pixels.set(Point::new(x, 0), v);
        }
        p
    }

    /// Vecteur de référence du mode composé : un bloc de 64 octets par
    /// couche, de la couche de devant à celle de derrière, chaque couche
    /// encodée comme un sprite simple ; $D01C dans le manifeste.
    #[test]
    fn c64_composite_raw_reference_vector() {
        // x0 = 4 (haute résolution 1, devant), paire (2,3) = 1 ($D025),
        // x4 = 5 (haute résolution 2, derrière une paire transparente),
        // paire (6,7) = 2 ($D027+n de la couche multicolore).
        let p = composite_project(&[(0, 4), (2, 1), (3, 1), (4, 5), (6, 2), (7, 2)]);
        let files = run_export(&p, "c64-raw", &ExportScope::Project).unwrap();
        let spr = files.iter().find(|f| f.name.ends_with(".spr")).unwrap();
        let mut want = vec![0u8; 3 * c64::BLOCK_SIZE];
        want[0] = 0x80; // couche 0 : bit 7 = pixel 0
        want[64] = 0b00_01_00_10; // couche 1 : paires 0 à 3 = 00 01 00 10
        want[128] = 0x08; // couche 2 : pixel 4 = bit 3
        assert_eq!(spr.bytes, want);
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap();
        assert!(manifest.contains("$D01C = %00000010 ($02)"), "{manifest}");
        assert!(manifest.contains("192 octets (3 bloc(s))"), "{manifest}");
        // Statut : vérifié dans VICE (sprite-verify c64-composite).
        let e = find_exporter("c64-raw").unwrap();
        assert_eq!(
            e.status_for("c64", "hw-composite"),
            ExportStatus::EmulatorVerified
        );
    }

    /// Une paire multicolore incohérente (1 puis 2) n'est pas représentable :
    /// l'export natif échoue proprement.
    #[test]
    fn c64_composite_raw_refuses_an_unrepresentable_pair() {
        let p = composite_project(&[(0, 1), (1, 2)]);
        let err = run_export(&p, "c64-raw", &ExportScope::Project).unwrap_err();
        assert!(matches!(err, FormatError::NotCompliant { .. }), "{err}");
    }

    /// Projet `c64/hw-composite` d'un sprite en grille × couches (ADR-073) :
    /// 48×42, contour haute résolution 1 devant (tuile (1, 0)), corps
    /// multicolore derrière (tuiles (0, 0) et (1, 1)), tuile (0, 1) vide.
    fn grid_project() -> Project {
        use sprite_core::{LayerKind, LayerStack};
        let (_, m) = find_mode("c64", "hw-composite").unwrap();
        let size = sprite_core::Size::new(48, 42);
        let mut p =
            Project::new("grille", "c64", "hw-composite", default_palette(m), size, 0).unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        let f = &mut s.animations[0].frames[0];
        f.pixels.set(Point::new(24, 0), 4); // contour, tuile (1, 0), pixel 0
        f.pixels.set(Point::new(2, 0), 1); // corps, tuile (0, 0), paire 1
        f.pixels.set(Point::new(3, 0), 1);
        f.pixels.set(Point::new(46, 41), 3); // corps, tuile (1, 1), paire 11
        f.pixels.set(Point::new(47, 41), 3);
        p
    }

    /// Vecteur de référence de la grille × couches : un bloc par tuile
    /// occupée, dans l'ordre des numéros (contour, puis les tuiles du corps
    /// ligne par ligne) ; décalages et $D01C dans le manifeste.
    #[test]
    fn c64_grid_raw_reference_vector() {
        let p = grid_project();
        let files = run_export(&p, "c64-raw", &ExportScope::Project).unwrap();
        let spr = files.iter().find(|f| f.name.ends_with(".spr")).unwrap();
        let mut want = vec![0u8; 3 * c64::BLOCK_SIZE];
        want[0] = 0x80; // sprite n : contour, pixel 0 de la tuile (1, 0)
        want[64] = 0b00_01_00_00; // sprite n+1 : corps (0, 0), paire 1 = 01
        want[128 + 20 * 3 + 2] = 0b00_00_00_11; // sprite n+2 : corps (1, 1), paire 11 = 11
        assert_eq!(spr.bytes, want);
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap();
        for line in [
            "grille × couches de 2×2 tuiles de 24×21 (48×42 pixels), 3 tuile(s) occupée(s) = sprites matériels n à n+2",
            "sprite n+0 : couche 0 « Haute résolution 1 » (haute résolution, bit de $D01C à 0), tuile (1, 0) → X + 24, Y + 0",
            "sprite n+1 : couche 1 « Multicolore » (multicolore, bit de $D01C à 1), tuile (0, 0) → X + 0, Y + 0",
            "sprite n+2 : couche 1 « Multicolore » (multicolore, bit de $D01C à 1), tuile (1, 1) → X + 24, Y + 21",
            "$D01C = %00000110 ($06)",
            "192 octets (3 bloc(s))",
        ] {
            assert!(manifest.contains(line), "{line}\n{manifest}");
        }
    }

    /// Exports BASIC d'une grille × couches : forme grille (décalages), blocs
    /// de `c64-raw`, routine `c64g` et sa table en famille A.
    #[test]
    fn c64_basic_grid_programs() {
        use crate::basic::c64::C64G_CODE;
        let p = grid_project();
        let raw = run_export(&p, "c64-raw", &ExportScope::Project).unwrap();
        let spr = raw.iter().find(|f| f.name.ends_with(".spr")).unwrap();
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let d = run_export_with(&p, "c64-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&d[0].bytes).into_owned();
        assert_eq!(hex_data(&text), spr.bytes, "{text}");
        let c = |i: usize| p.palettes[0].entries[i].0;
        for want in [
            "rem   tuiles 1.0,0.0,1.1 (colonne.ligne, 24x21)".to_owned(),
            format!("k(0)={}:w(0)=0:dx(0)=24:dy(0)=0:k(1)={}:w(1)=1", c(4), c(2)),
            format!("dx(1)=0:dy(1)=0:k(2)={}:w(2)=1:dx(2)=24:dy(2)=21", c(2)),
            "x=x+dx(i):y=y+dy(i):gosub".to_owned(),
        ] {
            assert!(text.contains(&want), "{want}\n{text}");
        }
        let a = run_export_with(&p, "c64-basic", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&a[0].bytes).into_owned();
        let mut want = C64G_CODE.to_vec();
        want.extend([1, 252, 1, 3, 5]);
        want.extend([c(4) as u8, 24, 0, 0]);
        want.extend([c(2) as u8 | 0x80, 0, 0, 0]);
        want.extend([c(2) as u8 | 0x80, 24, 0, 21]);
        want.extend(&spr.bytes);
        assert_eq!(hex_data(&text), want, "{text}");
        // Une seule tuile occupée, décalée en (1, 0) : forme grille aussi.
        let mut one = grid_project();
        let f = &mut one.sheets[0].sprites[0].animations[0].frames[0];
        for v in f.pixels.data_mut() {
            *v = 0;
        }
        f.pixels.set(Point::new(30, 5), 4);
        let files =
            run_export_with(&one, "c64-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("rem   tuiles 1.0"), "{text}");
    }

    /// Octets des lignes `DATA "…"` (hexadécimal) d'un programme BASIC, dans
    /// l'ordre du texte.
    fn hex_data(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for l in text.lines() {
            let Some(rest) = l
                .split_once("ata \"")
                .or_else(|| l.split_once("ATA \""))
                .map(|(_, r)| r)
            else {
                continue;
            };
            let hex = rest.split('"').next().unwrap_or("");
            for i in (0..hex.len()).step_by(2) {
                out.push(u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
            }
        }
        out
    }

    /// Exports BASIC du mode composé (tranche 6) : un sprite de trois couches
    /// donne la forme « composée » du programme (blocs de `c64-raw`, tableaux
    /// des couches, routine `c64c`) ; un sprite d'une couche garde la forme
    /// des modes simples, octet pour octet.
    #[test]
    fn c64_basic_composite_programs() {
        use crate::basic::c64::{C64B_CODE, C64C_CODE};
        use sprite_core::{LayerKind, LayerStack};
        let mut p = composite_project(&[(0, 4), (2, 1), (3, 1), (4, 5), (6, 2), (7, 2)]);
        let raw = run_export(&p, "c64-raw", &ExportScope::Project).unwrap();
        let spr = raw.iter().find(|f| f.name.ends_with(".spr")).unwrap();
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let d = run_export_with(&p, "c64-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&d[0].bytes).into_owned();
        // Blocs : ceux de c64-raw (3 couches, couche de devant d'abord), en
        // $3F00 = pointeur 252.
        assert_eq!(hex_data(&text), spr.bytes, "{text}");
        let entries = &p.palettes[0].entries;
        let c = |i: usize| entries[i].0;
        for want in [
            "rem composer : h=1er sprite mat., s=sprite, f=frame, x, y : gosub ".to_owned(),
            "dim q(0),n(0),p(0),k(2),w(2)".to_owned(),
            format!(
                "q(0)=252:n(0)=3:p(0)=0:k(0)={}:w(0)=0:k(1)={}:w(1)=1:k(2)={}:w(2)=0",
                c(4),
                c(2),
                c(5)
            ),
            format!(
                "poke v+27,0:poke v+28,0:poke v+37,{}:poke v+38,{}",
                c(1),
                c(3)
            ),
            "poke v+28,(peek(v+28)and(255-m))or(u*m)".to_owned(),
            "for r=0 to n(s)-1:b=q(s)+f*n(s)+r:i=p(s)+r:c=k(i):u=w(i)".to_owned(),
            "h=0:s=0:x=172:y=139:gosub ".to_owned(),
        ] {
            assert!(text.contains(&want), "{want}\n{text}");
        }
        assert!(text.lines().all(|l| l.len() <= 80), "{text}");
        // Famille A : routine c64c et sa table (1 sprite : bloc 252, 1 frame,
        // 3 couches, couches à la position 5 ; bit 7 = multicolore).
        let a = run_export_with(&p, "c64-basic", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&a[0].bytes).into_owned();
        let mut want = C64C_CODE.to_vec();
        want.extend([1, 252, 1, 3, 5, c(4) as u8, c(2) as u8 | 0x80, c(5) as u8]);
        want.extend(&spr.bytes);
        assert_eq!(hex_data(&text), want, "{text}");
        assert_ne!(C64C_CODE[..], C64B_CODE[..]);
        for id in ["c64-basic-sprites", "c64-basic"] {
            assert_eq!(
                find_exporter(id).unwrap().status_for("c64", "hw-composite"),
                ExportStatus::EmulatorVerified
            );
        }
        // Une seule couche haute résolution (emplacement 2, index 5).
        p = composite_project(&[(4, 5)]);
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 2 }]));
        for id in ["c64-basic-sprites", "c64-basic"] {
            let files = run_export(&p, id, &ExportScope::Project).unwrap();
            let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
            assert!(!text.contains("poke v+28,255"), "{id} : haute résolution");
            assert!(!text.contains("rem composer"), "{id} : forme simple");
        }
        let mut h = project("c64", "hw-hires");
        h.sheets[0].sprites[0].animations[0].frames.truncate(1);
        h.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(4, 0), 1);
        h.name = p.name.clone();
        h.sheets[0].sprites[0].name = p.sheets[0].sprites[0].name.clone();
        h.palettes[0].entries[1] = p.palettes[0].entries[5];
        for id in ["c64-basic-sprites", "c64-basic"] {
            let a = run_export(&p, id, &ExportScope::Project).unwrap();
            let b = run_export(&h, id, &ExportScope::Project).unwrap();
            assert_eq!(a[0].bytes, b[0].bytes, "{id}");
            assert_eq!(a[1].bytes, b[1].bytes, "{id} (.prg)");
        }
        // Un second sprite multicolore mélangé à la couche haute résolution :
        // forme « composée » (réglages par sprite matériel).
        let mut mixed = p.clone();
        let mut b2 = mixed.sheets[0].sprites[0].clone();
        b2.id = mixed.next_sprite_id();
        b2.name = "corps".into();
        b2.layers = None; // couche multicolore seule
        b2.animations[0].frames[0].pixels.set(Point::new(4, 0), 0);
        mixed.sheets[0].sprites.push(b2);
        let files = run_export(&mixed, "c64-basic-sprites", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(text.contains("n(0)=1:p(0)=0:q(1)="), "{text}");
        assert!(text.contains("w(0)=0:k(1)="), "{text}");
        assert!(text.contains(":w(1)=1"), "{text}");
        // Couleurs partagées différentes d'un sprite multicolore à l'autre :
        // refus (registres communs).
        let mut two = mixed.clone();
        two.sheets[0].sprites[0].layers = None;
        two.sheets[0].sprites[0].own_colors.insert(1, HwColor(9));
        two.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(4, 0), 0);
        let mut b3 = two.sheets[0].sprites[1].clone();
        b3.id = two.next_sprite_id();
        b3.layers = Some(LayerStack::new([
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 1 },
        ]));
        two.sheets[0].sprites.push(b3);
        let err = run_export(&two, "c64-basic", &ExportScope::Project).unwrap_err();
        assert!(err.to_string().contains("$D025/$D026"), "{err}");
    }

    /// Projet `machine/hw-composite` 8×8 d'un sprite de trois plans (plan 2
    /// devant, puis 1, puis 3) dont la ligne 0 porte les pixels donnés.
    fn tms_composite_project(machine: &str, row0: &[(i32, u32)]) -> Project {
        use sprite_core::{LayerKind, LayerStack};
        let (_, m) = find_mode(machine, "hw-composite").unwrap();
        let mut p = Project::new(
            "compose",
            machine,
            "hw-composite",
            default_palette(m),
            sprite_core::Size::new(8, 8),
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 2 },
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 3 },
        ]));
        s.own_colors.insert(3, HwColor(6));
        let f = &mut s.animations[0].frames[0];
        for &(x, v) in row0 {
            f.pixels.set(Point::new(x, 0), v);
        }
        p
    }

    fn manifest_of(files: &[OutputFile]) -> String {
        files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap()
    }

    /// Vecteur de référence du mode composé TMS9918A : un motif de 8 octets
    /// par plan, du plan de devant à celui de derrière, chaque plan encodé
    /// comme un sprite simple ; couleurs et attributs dans le manifeste.
    #[test]
    fn msx1_composite_patterns_reference_vector() {
        for machine in ["msx1", "ti99"] {
            // x0 = plan 1, x1 = plan 2, x7 = plan 3.
            let p = tms_composite_project(machine, &[(0, 1), (1, 2), (7, 3)]);
            let files = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
            let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
            let mut want = vec![0u8; 3 * 8];
            want[0] = 0x40; // couche 0 = plan 2 : pixel 1 = bit 6
            want[8] = 0x80; // couche 1 = plan 1 : pixel 0 = bit 7
            want[16] = 0x01; // couche 2 = plan 3 : pixel 7 = bit 0
            assert_eq!(pat.bytes, want, "{machine}");
            let manifest = manifest_of(&files);
            assert!(
                manifest.contains("numéros de motif des plans (devant d'abord) : 0, 1, 2"),
                "{manifest}"
            );
            assert!(
                manifest.contains("couche 0 → plan n+0 : Plan 2"),
                "{manifest}"
            );
            // Couleur propre du plan 3 : rouge foncé (code 6).
            assert!(
                manifest.contains("couche 2 → plan n+2 : Plan 3"),
                "{manifest}"
            );
            assert!(
                manifest.contains("6 rouge foncé") || manifest.contains("rouge foncé"),
                "{manifest}"
            );
        }
        let e = find_exporter("msx1-patterns").unwrap();
        assert_eq!(
            e.status_for("msx1", "hw-composite"),
            ExportStatus::EmulatorVerified
        );
        assert_eq!(
            e.status_for("ti99", "hw-composite"),
            ExportStatus::TestedByVectors
        );
    }

    /// 16×16 : quatre blocs par plan, numéros de motif multiples de 4.
    #[test]
    fn msx1_composite_patterns_16x16_numbers() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = project("msx1", "hw-composite");
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 2 },
        ]));
        p.sheets[0].sprites[0].animations[0].frames[1]
            .pixels
            .set(Point::new(15, 15), 2);
        let files = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        assert_eq!(pat.bytes.len(), 2 * 2 * 32);
        // Frame 1, plan 2 (4e motif) : pixel (15, 15) = dernier octet, bit 0.
        assert_eq!(pat.bytes[4 * 32 - 1], 0x01);
        let manifest = manifest_of(&files);
        assert!(manifest.contains(": 0, 4"), "{manifest}");
        assert!(manifest.contains(": 8, 12"), "{manifest}");
    }

    /// Un pixel d'un 5e plan (jamais affiché) n'est pas représentable :
    /// l'export natif échoue proprement ; un 5e plan vide est exporté avec un
    /// avertissement dans le manifeste.
    #[test]
    fn msx1_composite_patterns_refuse_a_fifth_plane_pixel() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = tms_composite_project("msx1", &[(0, 5)]);
        p.sheets[0].sprites[0].layers = Some(LayerStack::new(
            (1..=5).map(|slot| LayerKind::TmsPlane { slot }),
        ));
        let err = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap_err();
        assert!(matches!(err, FormatError::NotCompliant { .. }), "{err}");
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(0, 0), 4);
        let files = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        assert!(
            manifest_of(&files)
                .contains("seules les couches 0 à 3 (plans n+0 à n+3) sont affichées")
        );
        // Index sans plan : refusé aussi.
        let q = tms_composite_project("msx1", &[(0, 9)]);
        assert!(run_export(&q, "msx1-patterns", &ExportScope::Project).is_err());
    }

    /// Cartouche d'exemple composée : plans d'un objet à la même position,
    /// rangées d'au plus 4 plans.
    #[test]
    fn msx1_composite_rom_keeps_four_planes_per_row() {
        assert_eq!(
            composite_rom_layout(&[3, 2, 1, 4], 16, 4),
            vec![(8, 8), (8, 32), (32, 32), (8, 56)]
        );
        assert_eq!(composite_rom_layout(&[1; 40], 8, 4).len(), 32);
        assert_eq!(composite_rom_layout(&[20, 20], 8, 4).len(), 1);
        let p = tms_composite_project("msx1", &[(0, 1), (1, 2), (7, 3)]);
        let files = run_export(&p, "msx1-rom", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        // Attributs : Y − 1 = 7, X = 8, motifs 0 à 2, couleurs des plans 2,
        // 1 et 3 (8, 15, 6).
        assert!(text.contains("db 7, 8, 0, 8\n"), "{text}");
        assert!(text.contains("db 7, 8, 1, 15\n"), "{text}");
        assert!(text.contains("db 7, 8, 2, 6\n"), "{text}");
        let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        let raw = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        assert_eq!(
            pat.bytes,
            raw.iter().find(|f| f.name.ends_with(".pat")).unwrap().bytes
        );
    }

    /// Export BASIC du mode composé : sprite de trois plans (forme
    /// « composée » : motifs de `msx1-patterns`, couleurs des plans,
    /// sous-programme `composer`) ; sprite d'un plan : même programme qu'un
    /// sprite simple.
    #[test]
    fn msx_basic_composite_programs() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = tms_composite_project("msx1", &[(0, 3), (1, 2), (7, 1)]);
        let raw = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        let pat = raw.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let c = run_export_with(&p, "msx-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert_eq!(hex_data(&text), pat.bytes, "{text}");
        let e = &p.palettes[0].entries;
        for want in [
            "' Composer : H=premier plan, S=sprite, F=frame, X, Y : GOSUB ".to_owned(),
            "DIM Q(0),N(0),O(0),K(2)".to_owned(),
            // Plans 2, 1, 3 (couleur propre 6 pour l'index 3).
            format!(
                "Q(0)=0:N(0)=3:O(0)=0:K(0)={}:K(1)={}:K(2)=6",
                e[2].0, e[1].0
            ),
            "FOR R=0 TO N(S)-1:PUT SPRITE H+R,(X,Y),K(O(S)+R),Q(S)+F*N(S)+R:NEXT R:RETURN"
                .to_owned(),
            "FOR F=0 TO 0:H=0:S=0:X=124:Y=91:GOSUB ".to_owned(),
        ] {
            assert!(text.contains(&want), "{want}\n{text}");
        }
        assert_eq!(
            find_exporter("msx-basic-sprites")
                .unwrap()
                .status_for("msx1", "hw-composite"),
            ExportStatus::EmulatorVerified
        );
        // Un seul plan, de rang 3 (index 3, couleur propre 6).
        p = tms_composite_project("msx1", &[(0, 3)]);
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([LayerKind::TmsPlane { slot: 3 }]));
        let a = run_export(&p, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let mut h = project("msx1", "hw-sprite");
        h.sheets[0].sprites[0].animations[0].frames.truncate(1);
        h.sheets[0].sprites[0].size = sprite_core::Size::new(8, 8);
        h.sheets[0].sprites[0].animations[0].frames[0] =
            sprite_core::Frame::new(sprite_core::Size::new(8, 8), 0).unwrap();
        h.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(0, 0), 1);
        h.sheets[0].sprites[0].own_colors.insert(1, HwColor(6));
        h.name = p.name.clone();
        h.sheets[0].sprites[0].name = p.sheets[0].sprites[0].name.clone();
        let b = run_export(&h, "msx-basic-sprites", &ExportScope::Project).unwrap();
        assert_eq!(a[0].bytes, b[0].bytes);
    }

    /// Projet `machine/hw-composite` (TMS9918A) d'un sprite composé en
    /// grille × couches de taille `size`, de plans `slots` (devant d'abord)
    /// et de pixels `(x, y, index)` sur la frame 0.
    fn tms_grid_project(
        machine: &str,
        size: sprite_core::Size,
        slots: &[u8],
        pixels: &[(i32, i32, u32)],
    ) -> Project {
        use sprite_core::{LayerKind, LayerStack};
        let (_, m) = find_mode(machine, "hw-composite").unwrap();
        let mut p = Project::new(
            "grille",
            machine,
            "hw-composite",
            default_palette(m),
            size,
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new(
            slots.iter().map(|&slot| LayerKind::TmsPlane { slot }),
        ));
        let f = &mut s.animations[0].frames[0];
        for &(x, y, v) in pixels {
            f.pixels.set(Point::new(x, y), v);
        }
        p
    }

    /// Vecteur de référence de la grille × couches du TMS9918A (ADR-074) :
    /// 16×8 en tuiles de 8×8, plan 1 sur les deux tuiles, plan 2 sur la
    /// seconde ; un motif par tuile occupée, dans l'ordre des numéros.
    #[test]
    fn msx1_grid_patterns_reference_vector() {
        let size = sprite_core::Size::new(16, 8);
        let mut out = Vec::new();
        for machine in ["msx1", "ti99"] {
            let p = tms_grid_project(machine, size, &[1, 2], &[(0, 0, 1), (9, 0, 1), (15, 7, 2)]);
            let files = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
            let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
            let mut want = vec![0u8; 3 * 8];
            want[0] = 0x80; // n+0 : plan 1, tuile (0, 0), pixel (0, 0)
            want[8] = 0x40; // n+1 : plan 1, tuile (1, 0), pixel (9, 0) = bit 6
            want[23] = 0x01; // n+2 : plan 2, tuile (1, 0), pixel (15, 7)
            assert_eq!(pat.bytes, want, "{machine}");
            let manifest = manifest_of(&files);
            for line in [
                "grille × couches de 2×1 tuiles de 8×8 (16×8 pixels), 3 tuile(s) occupée(s)",
                "numéros de motif des sprites matériels (dans l'ordre des numéros) : 0, 1, 2",
                "sprite n+1 : couche 0 « Plan 1 », tuile (1, 0) → X + 8, Y + 0",
                "sprite n+2 : couche 1 « Plan 2 », tuile (1, 0) → X + 8, Y + 0",
                "rangée 0 : 3",
                "jamais 208 (&D0",
            ] {
                assert!(manifest.contains(line), "{line}\n{manifest}");
            }
            out.push(pat.bytes.clone());
        }
        assert_eq!(out[0], out[1]);
        // 32×32 en tuiles de 16×16 : blocs HG, BG, HD, BD de chaque tuile ;
        // tuile (0, 1) vide omise.
        let p = tms_grid_project(
            "msx1",
            sprite_core::Size::new(32, 32),
            &[1],
            &[(0, 0, 1), (24, 0, 1), (31, 31, 1)],
        );
        let files = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        assert_eq!(pat.bytes.len(), 3 * 32);
        assert_eq!(pat.bytes[0], 0x80);
        // Tuile (1, 0), pixel local (8, 0) : bloc HD (octets 16 à 23), bit 7.
        assert_eq!(pat.bytes[32 + 16], 0x80);
        // Tuile (1, 1), pixel local (15, 15) : dernier octet, bit 0.
        assert_eq!(pat.bytes[3 * 32 - 1], 0x01);
        assert!(manifest_of(&files).contains(": 0, 4, 8"));
    }

    /// Une 5ᵉ tuile occupée sur une rangée (4 sprites par ligne) ou un 33ᵉ
    /// sprite : l'export natif échoue proprement ; 4 tuiles passent.
    #[test]
    fn msx1_grid_exports_refuse_a_fifth_tile_on_a_row() {
        let size = sprite_core::Size::new(64, 16);
        let four: Vec<(i32, i32, u32)> = (0..4).map(|c| (16 * c, 0, 1)).collect();
        let p = tms_grid_project("msx1", size, &[1, 2], &four);
        assert!(run_export(&p, "msx1-patterns", &ExportScope::Project).is_ok());
        let mut five = four.clone();
        five.push((20, 3, 2));
        let q = tms_grid_project("ti99", size, &[1, 2], &five);
        let err = run_export(&q, "msx1-patterns", &ExportScope::Project).unwrap_err();
        assert!(matches!(err, FormatError::NotCompliant { .. }), "{err}");
        let q = tms_grid_project("msx1", size, &[1, 2], &five);
        for e in ["msx1-patterns", "msx1-rom", "msx-basic-sprites"] {
            let err = run_export(&q, e, &ExportScope::Project).unwrap_err();
            assert!(
                matches!(err, FormatError::NotCompliant { .. }),
                "{e} : {err}"
            );
        }
    }

    /// Cartouche d'exemple en grille : chaque tuile à la position de l'objet
    /// plus son décalage, octet Y = haut − 1, motifs des tuiles.
    #[test]
    fn msx1_grid_rom_places_tiles_at_their_offsets() {
        assert_eq!(
            grid_rom_layout(&[(16, vec![2; 8], 2), (16, vec![3; 8], 3)], 4),
            vec![(8, 8), (8, 24)]
        );
        let p = tms_grid_project(
            "msx1",
            sprite_core::Size::new(16, 8),
            &[1, 2],
            &[(0, 0, 1), (9, 0, 1), (15, 7, 2)],
        );
        let files = run_export(&p, "msx1-rom", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        let e = &p.palettes[0].entries;
        for want in [
            format!("db 7, 8, 0, {}\n", e[1].0),
            format!("db 7, 16, 1, {}\n", e[1].0),
            format!("db 7, 16, 2, {}\n", e[2].0),
        ] {
            assert!(text.contains(&want), "{want}\n{text}");
        }
        let pat = files.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        assert_eq!(pat.bytes.len(), 24);
        assert!(manifest_of(&files).contains("3 sprite(s) matériel(s) (tuiles de 8×8)"));
    }

    /// Export BASIC MSX1 en grille × couches : forme « grille » (tableaux
    /// DX/DY, garde de l'octet Y 208 et du X au-delà de 255), décalages
    /// doublés par `agrandi`, exemple centré sur toute la grille.
    #[test]
    fn msx_basic_grid_programs() {
        let p = tms_grid_project(
            "msx1",
            sprite_core::Size::new(16, 8),
            &[1, 2],
            &[(0, 0, 1), (9, 0, 1), (15, 7, 2)],
        );
        let raw = run_export(&p, "msx1-patterns", &ExportScope::Project).unwrap();
        let pat = raw.iter().find(|f| f.name.ends_with(".pat")).unwrap();
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let c = run_export_with(&p, "msx-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert_eq!(hex_data(&text), pat.bytes, "{text}");
        let e = &p.palettes[0].entries;
        let (c1, c2) = (e[1].0, e[2].0);
        for want in [
            "' Composer : H=premier sprite, S=sprite, F=frame, X, Y : GOSUB ".to_owned(),
            "'   tuiles 0.0,1.0,1.0 (colonne.ligne, 8x8)".to_owned(),
            "SCREEN 2,0:".to_owned(),
            "DIM Q(0),N(0),O(0),K(2),DX(2),DY(2)".to_owned(),
            format!(
                "Q(0)=0:N(0)=3:O(0)=0:K(0)={c1}:DX(0)=0:DY(0)=0:K(1)={c1}:DX(1)=8:DY(1)=0:K(2)={c2}:DX(2)=8:DY(2)=0"
            ),
            "FOR R=0 TO N(S)-1:I=O(S)+R:U=X+DX(I):V=(Y+DY(I)) AND 255:IF U>255 THEN U=0:V=209"
                .to_owned(),
            "IF V=208 THEN V=209".to_owned(),
            "PUT SPRITE H+R,(U,V),K(I),Q(S)+F*N(S)+R:NEXT R:RETURN".to_owned(),
            // Objet de 16×8 centré : X = (256 − 16) / 2, Y = (192 − 8) / 2 − 1.
            "FOR F=0 TO 0:H=0:S=0:X=120:Y=91:GOSUB ".to_owned(),
        ] {
            assert!(text.contains(&want), "{want}\n{text}");
        }
        let manifest = manifest_of(&c);
        assert!(
            manifest.contains("(+8, +0) couleur") && manifest.contains("devient 209"),
            "{manifest}"
        );
        // Agrandi : décalages et étendue doublés.
        let mag = ExportOptions::parse(["data=hex", "agrandi=oui"]).unwrap();
        let c = run_export_with(&p, "msx-basic-sprites", &ExportScope::Project, &mag).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert!(text.contains("SCREEN 2,1:"), "{text}");
        assert!(text.contains(":DX(1)=16:DY(1)=0:"), "{text}");
        assert!(text.contains("X=112:Y=87:GOSUB "), "{text}");
        // Un seul plan sur une grille 32×16 : forme grille aussi ; un sprite
        // d'une tuile garde la forme simple (voir msx_basic_composite_programs).
        let one = tms_grid_project(
            "msx1",
            sprite_core::Size::new(32, 16),
            &[1],
            &[(0, 0, 1), (16, 0, 1)],
        );
        let c = run_export(&one, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert!(text.contains("SCREEN 2,2:"), "{text}");
        assert!(text.contains(":DX(1)=16:DY(1)=0"), "{text}");
        // Tailles de sprites matériels différentes (tuiles 16×16 et 8×8) :
        // refusé (registre 1 global).
        let mut mixed = one.clone();
        let small = tms_grid_project("msx1", sprite_core::Size::new(24, 8), &[1], &[(0, 0, 1)]);
        let mut s2 = small.sheets[0].sprites[0].clone();
        s2.name = "petit".into();
        mixed.sheets[0].sprites.push(s2);
        mixed.assign_ids();
        assert!(run_export(&mixed, "msx-basic-sprites", &ExportScope::Project).is_err());
    }

    /// Projet `machine/hw-composite` (V9938) 8×8 d'un sprite de pile `stack`
    /// dont la ligne 0 porte les pixels donnés.
    fn v9938_project(
        machine: &str,
        stack: sprite_core::LayerStack,
        row0: &[(i32, u32)],
    ) -> Project {
        let (_, m) = find_mode(machine, "hw-composite").unwrap();
        let mut p = Project::new(
            "compose",
            machine,
            "hw-composite",
            default_palette(m),
            sprite_core::Size::new(8, 8),
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(stack);
        let f = &mut s.animations[0].frames[0];
        for &(x, v) in row0 {
            f.pixels.set(Point::new(x, 0), v);
        }
        p
    }

    fn or_planes(codes: &[u8]) -> sprite_core::LayerStack {
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        LayerStack::new(
            codes
                .iter()
                .enumerate()
                .map(|(i, &c)| LayerKind::V9938Plane {
                    slot: i as u8 + 1,
                    combine: V9938Combine::OrCode(c),
                }),
        )
    }

    /// Vecteur de référence du mode composé V9938 : un motif et 16 octets de
    /// couleur par plan, plan de devant d'abord ; bit 6 (CC) posé sur les
    /// plans combinés par OU, code fixe sur chaque ligne ; lignes 8 à 15 à 0
    /// en 8×8.
    #[test]
    fn msx2_composite_sprites_reference_vector() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let p = v9938_project(
                machine,
                or_planes(&[1, 2, 4]),
                &[(0, 1), (1, 3), (2, 7), (7, 4)],
            );
            let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
            let get = |ext: &str| &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
            let mut pat = vec![0u8; 3 * 8];
            pat[0] = 0xE0; // code 1 : pixels 0, 1, 2
            pat[8] = 0x60; // code 2 : pixels 1, 2
            pat[16] = 0x21; // code 4 : pixels 2, 7
            assert_eq!(get(".pat"), &pat, "{machine}");
            let mut col = Vec::new();
            for b in [0x01u8, 0x42, 0x44] {
                col.extend([b; 8]);
                col.extend([0u8; 8]);
            }
            assert_eq!(get(".col"), &col, "{machine}");
            assert_eq!(get(".pal").len(), 32);
            let manifest = manifest_of(&files);
            assert!(
                manifest.contains("motifs des plans (devant d'abord) : 0, 1, 2"),
                "{manifest}"
            );
            assert!(
                manifest.contains("couche 2 → plan n+2 : Plan 3 (OU, code 4) ; CC = 1"),
                "{manifest}"
            );
            // Mode composé vérifié en émulateur sur les trois machines,
            // turbo R compris (Panasonic FS-A1GT, sprite-verify
            // msx2-composite).
            let want = ExportStatus::EmulatorVerified;
            assert_eq!(
                find_exporter("msx2-sprites")
                    .unwrap()
                    .status_for(machine, "hw-composite"),
                want
            );
            assert_eq!(
                find_exporter("msx2-rom")
                    .unwrap()
                    .status_for(machine, "hw-composite"),
                want
            );
            assert_eq!(
                find_exporter("msx2-sprites")
                    .unwrap()
                    .status_for(machine, "hw-sprite-m2"),
                ExportStatus::EmulatorVerified
            );
        }
        // Superposition : CC à 0, une couleur par plan et par ligne.
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        let overlay = LayerStack::new((1..=2).map(|slot| LayerKind::V9938Plane {
            slot,
            combine: V9938Combine::Overlay,
        }));
        let p = v9938_project("msx2", overlay, &[(0, 9), (1, 3)]);
        let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let col = &files
            .iter()
            .find(|f| f.name.ends_with(".col"))
            .unwrap()
            .bytes;
        assert_eq!(col[0], 3);
        assert_eq!(col[16], 9);
        assert!(col.iter().all(|b| b & 0x40 == 0));
    }

    /// Projet `machine/hw-composite` (V9938/V9958) d'un sprite composé en
    /// grille × couches de taille `size`, de pile `stack` et de pixels
    /// `(x, y, code)` sur la frame 0.
    fn v9938_grid_project(
        machine: &str,
        size: sprite_core::Size,
        stack: sprite_core::LayerStack,
        pixels: &[(i32, i32, u32)],
    ) -> Project {
        let (_, m) = find_mode(machine, "hw-composite").unwrap();
        let mut p = Project::new(
            "grille",
            machine,
            "hw-composite",
            default_palette(m),
            size,
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(stack);
        let f = &mut s.animations[0].frames[0];
        for &(x, y, v) in pixels {
            f.pixels.set(Point::new(x, y), v);
        }
        p
    }

    fn overlay_planes(n: u8) -> sprite_core::LayerStack {
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        LayerStack::new((1..=n).map(|slot| LayerKind::V9938Plane {
            slot,
            combine: V9938Combine::Overlay,
        }))
    }

    /// Vecteur de référence de la grille × couches du V9938 (ADR-075) :
    /// 16×8 en tuiles de 8×8, OU de codes 1 et 2 ; un motif et une table de
    /// couleurs par tuile occupée, case par case (plan de base puis plan en
    /// OU), plan de base gardé, CC posé sur le plan en OU.
    #[test]
    fn msx2_grid_sprites_reference_vector() {
        let size = sprite_core::Size::new(16, 8);
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let p = v9938_grid_project(
                machine,
                size,
                or_planes(&[1, 2]),
                &[(0, 0, 1), (9, 0, 3), (15, 7, 2)],
            );
            let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
            let get = |ext: &str| &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
            let mut pat = vec![0u8; 3 * 8];
            pat[0] = 0x80; // n+0 : plan de base, case (0, 0), pixel (0, 0)
            pat[8] = 0x40; // n+1 : plan de base, case (1, 0), pixel (9, 0)
            pat[16] = 0x40; // n+2 : plan en OU, case (1, 0), pixel (9, 0)
            pat[23] = 0x01; // n+2 : pixel (15, 7)
            assert_eq!(get(".pat"), &pat, "{machine}");
            let mut col = Vec::new();
            for b in [0x01u8, 0x01, 0x42] {
                col.extend([b; 8]);
                col.extend([0u8; 8]);
            }
            assert_eq!(get(".col"), &col, "{machine}");
            let manifest = manifest_of(&files);
            for line in [
                "grille × couches de 2×1 tuiles de 8×8 (16×8 pixels), 3 tuile(s) occupée(s)",
                "motifs des sprites matériels (dans l'ordre des numéros) : 0, 1, 2",
                "sprite n+1 : couche 0 « Plan 1 (OU, code 1) », tuile (1, 0) → X + 8, Y + 0",
                "sprite n+2 : couche 1 « Plan 2 (OU, code 2) », tuile (1, 0) → X + 8, Y + 0 (doublés avec l'agrandissement) ; CC = 1",
                "rangée 0 : 3",
                "jamais 216 (&D8",
            ] {
                assert!(manifest.contains(line), "{line}\n{manifest}");
            }
        }
        // Superposition : chaque tuile a sa propre couleur par ligne.
        let p = v9938_grid_project(
            "msx2",
            sprite_core::Size::new(32, 16),
            overlay_planes(1),
            &[(0, 0, 5), (16, 0, 9)],
        );
        let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let col = &files
            .iter()
            .find(|f| f.name.ends_with(".col"))
            .unwrap()
            .bytes;
        assert_eq!(col.len(), 32);
        assert_eq!((col[0], col[16]), (5, 9));
    }

    /// Une 9ᵉ tuile occupée sur une rangée (8 sprites par ligne) : les
    /// exports natifs et BASIC échouent proprement ; 8 tuiles passent.
    #[test]
    fn msx2_grid_exports_refuse_a_ninth_tile_on_a_row() {
        let size = sprite_core::Size::new(144, 16);
        let eight: Vec<(i32, i32, u32)> = (0..8).map(|c| (16 * c, 0, 3)).collect();
        let p = v9938_grid_project("msx2", size, overlay_planes(1), &eight);
        for e in ["msx2-sprites", "msx2-rom", "msx-basic-sprites"] {
            assert!(run_export(&p, e, &ExportScope::Project).is_ok(), "{e}");
        }
        let mut nine = eight.clone();
        nine.push((140, 3, 4));
        let q = v9938_grid_project("msx-turbo-r", size, overlay_planes(1), &nine);
        for e in ["msx2-sprites", "msx2-rom", "msx-basic-sprites"] {
            let err = run_export(&q, e, &ExportScope::Project).unwrap_err();
            assert!(
                matches!(err, FormatError::NotCompliant { .. }),
                "{e} : {err}"
            );
        }
    }

    /// Cartouche `msx2-rom` hors grille : R1 suit la taille des sprites du
    /// projet (bit SI du V9938 : `&42` en 16×16, `&40` en 8×8), en sprite
    /// simple comme en mode composé, sur les trois machines du V9938/V9958.
    /// Régression : la cartouche d'un projet 8×8 réglait R1 = `&42`.
    #[test]
    fn msx2_rom_register1_follows_sprite_size() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            for mode in ["hw-sprite-m2", "hw-composite"] {
                for (side, r1) in [(8, "0x40"), (16, "0x42")] {
                    let (_, m) = find_mode(machine, mode).unwrap();
                    let p = Project::new(
                        "Démo",
                        machine,
                        mode,
                        default_palette(m),
                        sprite_core::Size::new(side, side),
                        sprite_hardware::model::default_fill(m),
                    )
                    .unwrap();
                    let files = run_export(&p, "msx2-rom", &ExportScope::Project).unwrap();
                    let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
                    let text = String::from_utf8_lossy(&asm.bytes);
                    let want = format!("db 0x06, 0, {r1}, 1,");
                    assert!(text.contains(&want), "{machine}/{mode} {side}×{side}");
                }
            }
        }
    }

    /// Cartouche d'exemple en grille : chaque tuile à la position de l'objet
    /// plus son décalage, octet Y = haut − 1, R1 = &40 pour des tuiles 8×8
    /// (&42 inchangé en 16×16), tables de couleurs des tuiles.
    #[test]
    fn msx2_grid_rom_places_tiles_at_their_offsets() {
        let p = v9938_grid_project(
            "msx2",
            sprite_core::Size::new(16, 8),
            or_planes(&[1, 2]),
            &[(0, 0, 1), (9, 0, 3), (15, 7, 2)],
        );
        let files = run_export(&p, "msx2-rom", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        for want in [
            "db 7, 8, 0, 0\n",
            "db 7, 16, 1, 0\n",
            "db 7, 16, 2, 0\n",
            "db 0x06, 0, 0x40, 1,",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        let col = files.iter().find(|f| f.name.ends_with(".col")).unwrap();
        assert_eq!(col.bytes[32], 0x42);
        assert!(manifest_of(&files).contains("3 sprite(s) matériel(s) (tuiles de 8×8"));
        let q = v9938_grid_project(
            "msx2plus",
            sprite_core::Size::new(32, 16),
            overlay_planes(1),
            &[(0, 0, 5), (16, 0, 9)],
        );
        let files = run_export(&q, "msx2-rom", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(
            &files
                .iter()
                .find(|f| f.name == "exemple.asm")
                .unwrap()
                .bytes,
        )
        .into_owned();
        assert!(text.contains("db 0x06, 0, 0x42, 1,"), "{text}");
        assert!(
            text.contains("db 7, 8, 0, 0\n") && text.contains("db 7, 24, 4, 0\n"),
            "{text}"
        );
    }

    /// Export BASIC du mode 2 en grille × couches (ADR-075) : forme « grille »
    /// (tableaux O/DX/DY, COLOR SPRITE$ par tuile, garde de l'octet Y 216 et
    /// du X au-delà de 255), données identiques à `msx2-sprites`.
    #[test]
    fn msx_basic_mode2_grid_programs() {
        let p = v9938_grid_project(
            "msx2",
            sprite_core::Size::new(16, 8),
            or_planes(&[1, 2]),
            &[(0, 0, 1), (9, 0, 3), (15, 7, 2)],
        );
        let raw = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let get = |ext: &str| {
            raw.iter()
                .find(|f| f.name.ends_with(ext))
                .unwrap()
                .bytes
                .clone()
        };
        let (pat, col) = (get(".pat"), get(".col"));
        let mut want_data: Vec<u8> = Vec::new();
        for k in 0..3 {
            want_data.extend(&pat[8 * k..8 * k + 8]);
            want_data.extend(&col[16 * k..16 * k + 16]);
        }
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let c = run_export_with(&p, "msx-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert_eq!(hex_data(&text), want_data, "{text}");
        for want in [
            "' Composer : H=premier sprite, S=sprite, F=frame, X, Y : GOSUB ",
            "Y=216 devient 217",
            "'   tuiles 0.0,1.0,1.0 (colonne.ligne, 8x8)",
            "SCREEN 5,0:",
            "DIM Q(0),N(0),O(0),DX(2),DY(2)",
            "Q(0)=0:N(0)=3:O(0)=0:DX(0)=0:DY(0)=0:DX(1)=8:DY(1)=0:DX(2)=8:DY(2)=0",
            "FOR R=0 TO N(S)-1:I=O(S)+R:M=Q(S)+F*N(S)+R:U=X+DX(I):V=(Y+DY(I)) AND 255:IF U>255 THEN U=0:V=217",
            "IF V=216 THEN V=217",
            "COLOR SPRITE$(H+R)=C$(M):PUT SPRITE H+R,(U,V),,M:NEXT R:RETURN",
            "FOR F=0 TO 0:H=0:S=0:X=120:Y=91:GOSUB ",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        let manifest = manifest_of(&c);
        assert!(
            manifest.contains("(+8, +0)") && manifest.contains("devient 217"),
            "{manifest}"
        );
        // Un sprite 16×16 d'un plan garde la forme simple (inchangée).
        let one = v9938_grid_project(
            "msx2",
            sprite_core::Size::new(16, 16),
            overlay_planes(1),
            &[(0, 0, 5)],
        );
        let c = run_export(&one, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert!(!text.contains("DX("), "{text}");
    }

    /// Scène d'un sprite en grille : `-scene1.col` donne une table par tuile
    /// occupée, dans l'ordre des numéros, chacune à sa position.
    #[test]
    fn msx2_grid_scene_colour_table_lists_every_tile() {
        let mut p = v9938_grid_project(
            "msx2",
            sprite_core::Size::new(32, 16),
            overlay_planes(1),
            &[(0, 0, 5), (16, 0, 9)],
        );
        p.assign_ids();
        let mut sc = sprite_core::Scene::new("sc", sprite_core::Size::new(256, 212));
        sc.placements.push(sprite_core::Placement {
            sprite: p.sheets[0].sprites[0].id,
            anim: 0,
            frame: 0,
            at: Point::new(40, 50),
            combine: false,
        });
        p.scenes = vec![sc];
        let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let t = files
            .iter()
            .find(|f| f.name.ends_with("-scene1.col"))
            .unwrap();
        assert_eq!(t.bytes.len(), 32);
        assert_eq!((t.bytes[0], t.bytes[16]), (5, 9));
        let manifest = manifest_of(&files);
        assert!(
            manifest.contains("plan 1 : placement 1 (« ")
                && manifest.contains("motif 4, X = 56, Y = 50"),
            "{manifest}"
        );
    }

    /// Un code qui n'est pas un OU des codes des plans : export refusé
    /// proprement (frame non conforme).
    #[test]
    fn msx2_composite_sprites_refuse_unrepresentable_codes() {
        let p = v9938_project("msx2", or_planes(&[1, 2]), &[(0, 4)]);
        let err = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap_err();
        assert!(matches!(err, FormatError::NotCompliant { .. }), "{err}");
        assert!(err.to_string().contains("OU"), "{err}");
    }

    /// Cartouche d'exemple composée : plans d'un objet à la même position,
    /// rangées d'au plus 8 plans, table de couleurs des plans placés (CC
    /// compris), données identiques à `msx2-sprites`.
    #[test]
    fn msx2_composite_rom_places_planes_and_copies_cc_colours() {
        let p = v9938_project("msx2", or_planes(&[1, 2, 4, 8]), &[(0, 15)]);
        let files = run_export(&p, "msx2-rom", &ExportScope::Project).unwrap();
        let asm = String::from_utf8_lossy(
            &files
                .iter()
                .find(|f| f.name == "exemple.asm")
                .unwrap()
                .bytes,
        )
        .into_owned();
        for k in 0..4 {
            assert!(asm.contains(&format!("db 7, 8, {k}, 0\n")), "{asm}");
        }
        let raw = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        for ext in [".pat", ".col", ".pal"] {
            let a = &files.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
            let b = &raw.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
            assert_eq!(a, b, "{ext}");
        }
        assert_eq!(
            composite_rom_layout(&[4, 4, 1], 16, 8),
            vec![(8, 8), (32, 8), (8, 32)]
        );
    }

    /// Scène MSX2 : la table de couleurs de la scène pose le bit CC du
    /// placement combiné (et des plans d'un sprite composé en OU) ; une
    /// scène sans OU ni sprite composé n'a pas de fichier.
    #[test]
    fn msx2_scene_colour_table_sets_cc() {
        use sprite_core::{Placement, Scene};
        let mut p = project("msx2", "hw-sprite-m2");
        let id = p.sheets[0].sprites[0].id;
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(0, 3), 5);
        let place = |combine| Placement {
            sprite: id,
            anim: 0,
            frame: 0,
            at: Point::new(10, 20),
            combine,
        };
        let mut sc = Scene::new("s", sprite_core::Size::new(256, 212));
        sc.placements = vec![place(false), place(false)];
        p.scenes.push(sc.clone());
        let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        assert!(!files.iter().any(|f| f.name.contains("-scene")));
        sc.placements[1].combine = true;
        p.scenes = vec![sc];
        let files = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let table = &files
            .iter()
            .find(|f| f.name.ends_with("-scene1.col"))
            .unwrap()
            .bytes;
        assert_eq!(table.len(), 32);
        assert_eq!(table[3], 5);
        assert_eq!(table[16 + 3], 0x40 | 5);
        let manifest = manifest_of(&files);
        assert!(manifest.contains("plan 1 : placement 2"), "{manifest}");
        assert!(manifest.contains("CC = 1"), "{manifest}");
        // Mode composé : un objet de trois plans en OU = trois plans de la
        // table, CC sur les deux derniers.
        let mut q = v9938_project("msx2", or_planes(&[1, 2, 4]), &[(0, 7)]);
        let qid = q.sheets[0].sprites[0].id;
        let mut sc = Scene::new("s", sprite_core::Size::new(256, 212));
        sc.placements.push(Placement {
            sprite: qid,
            anim: 0,
            frame: 0,
            at: Point::new(0, 0),
            combine: false,
        });
        q.scenes.push(sc);
        let files = run_export(&q, "msx2-sprites", &ExportScope::Project).unwrap();
        let table = &files
            .iter()
            .find(|f| f.name.ends_with("-scene1.col"))
            .unwrap()
            .bytes;
        assert_eq!(table.len(), 48);
        assert_eq!((table[0], table[16], table[32]), (1, 0x42, 0x44));
    }

    /// Export BASIC du mode composé V9938 : deux plans en OU (forme
    /// « composée » : motif et 16 octets de couleur de `msx2-sprites` par
    /// plan, bit CC posé sur le second, `COLOR SPRITE$` par plan) ; sprite d'un
    /// plan : même programme qu'un sprite simple du mode 2.
    #[test]
    fn msx_basic_v9938_composite_programs() {
        let mut p = v9938_project("msx2", or_planes(&[1, 2]), &[(0, 3), (1, 2)]);
        let raw = run_export(&p, "msx2-sprites", &ExportScope::Project).unwrap();
        let get = |ext: &str| &raw.iter().find(|f| f.name.ends_with(ext)).unwrap().bytes;
        let (pat, col) = (get(".pat"), get(".col"));
        let mut want: Vec<u8> = Vec::new();
        for k in 0..2 {
            want.extend(&pat[k * 8..k * 8 + 8]);
            want.extend(&col[k * 16..k * 16 + 16]);
        }
        // Plan 2 : code 2 avec CC (bit 6) sur la ligne 0.
        assert_eq!(col[16], 0x42);
        let hex = ExportOptions::parse(["data=hex"]).unwrap();
        let c = run_export_with(&p, "msx-basic-sprites", &ExportScope::Project, &hex).unwrap();
        let text = String::from_utf8_lossy(&c[0].bytes).into_owned();
        assert_eq!(hex_data(&text), want, "{text}");
        for want in [
            "DIM Q(0),N(0)\n",
            "Q(0)=0:N(0)=2\n",
            "M=Q(S)+F*N(S)+R:COLOR SPRITE$(H+R)=C$(M):PUT SPRITE H+R,(X,Y),,M",
            "' Plans en OU : bit 6 (CC)",
        ] {
            assert!(text.contains(want), "{want}\n{text}");
        }
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            assert_eq!(
                find_exporter("msx-basic-sprites")
                    .unwrap()
                    .status_for(machine, "hw-composite"),
                ExportStatus::EmulatorVerified
            );
        }
        p = v9938_project("msx2", or_planes(&[1, 2]), &[(0, 3)]);
        p.sheets[0].sprites[0].layers = None;
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(0, 0), 9);
        let a = run_export(&p, "msx-basic-sprites", &ExportScope::Project).unwrap();
        let mut h = p.clone();
        h.mode = "hw-sprite-m2".into();
        let b = run_export(&h, "msx-basic-sprites", &ExportScope::Project).unwrap();
        assert_eq!(a[0].bytes, b[0].bytes);
        assert!(String::from_utf8_lossy(&a[0].bytes).contains("COLOR SPRITE$"));
    }

    // -----------------------------------------------------------------------
    // Coleco ADAM (TMS9928A) : Graphic II et cartouche d'exemple (ADR-078)
    // -----------------------------------------------------------------------

    /// Projet Graphic II de 8×2 : ligne 0 = 3 rouges foncés (code 6) puis
    /// 5 blancs (code 15) ; ligne 1 = un pixel noir (code 1) à gauche, le
    /// reste transparent.
    fn adam_g2_project() -> Project {
        let (_, m) = find_mode("coleco-adam", "sw-graphic2").unwrap();
        let size = sprite_core::Size::new(8, 2);
        let mut p = Project::new(
            "Démo",
            "coleco-adam",
            "sw-graphic2",
            default_palette(m),
            size,
            0,
        )
        .unwrap();
        let f = p
            .frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap();
        for pt in size.rect().points() {
            // Palette imposée : index = code − 1.
            let ink = match (pt.y, pt.x) {
                (0, x) if x < 3 => Ink::Color(5),
                (0, _) => Ink::Color(14),
                (_, 0) => Ink::Color(0),
                _ => Ink::Erase,
            };
            f.paint(pt, ink, Transparency::Mask);
        }
        p
    }

    #[test]
    fn tms_graphic2_reference_vector_and_refusal() {
        let p = adam_g2_project();
        let files = run_export(&p, "tms-graphic2", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
        assert_eq!(
            data.bytes,
            vec![0x00, 0xE0, 0x00, 0x6F, 0x7F, 0x80, 0x0F, 0x10],
            "masque, données, couleur AND, couleur OR par segment"
        );
        let text = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
            .unwrap();
        assert!(
            text.contains("1 segment(s) par ligne, 1 frame(s) de 8 octets"),
            "{text}"
        );
        // Code C : mêmes octets que l'export natif (exporteur de base).
        let c = run_export(&p, "code-c", &ExportScope::Project).unwrap();
        assert!(String::from_utf8_lossy(&c[0].bytes).contains("0x00, 0xE0, 0x00, 0x6F"));
        // Troisième couleur dans le segment de la ligne 0 : refusé.
        let mut bad = p.clone();
        bad.frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap()
            .paint(
                sprite_core::Point::new(7, 0),
                Ink::Color(1),
                Transparency::Mask,
            );
        let e = run_export(&bad, "tms-graphic2", &ExportScope::Project).unwrap_err();
        assert!(matches!(e, FormatError::NotCompliant { .. }), "{e}");
        assert!(run_export(&bad, "coleco-rom", &ExportScope::Project).is_err());
    }

    /// `adam-smartbasic` : vecteurs de référence (frame Graphic II de
    /// `tms_graphic2_reference_vector_and_refusal`, motifs de
    /// `msx1-patterns`), disquette EOS relue, refus.
    #[test]
    fn adam_smartbasic_reference_vectors() {
        let opts = |items: &[&str]| ExportOptions::parse(items.iter().copied()).unwrap();
        let file = |files: &[OutputFile], ext: &str| {
            files
                .iter()
                .find(|f| f.name.ends_with(ext))
                .unwrap()
                .bytes
                .clone()
        };
        let p = adam_g2_project();
        let files = run_export_with(
            &p,
            "adam-smartbasic",
            &ExportScope::Project,
            &opts(&["exemple=non", "data=hex"]),
        )
        .unwrap();
        let bas = String::from_utf8(file(&files, ".bas")).unwrap();
        // Frame : 00 E0 00 6F 7F 80 0F 10, somme 621 ; un sprite de
        // 1 segment × 2 lignes, 1 frame de 8 octets en 28054 (après la
        // routine de 339 octets en 27712 et 3 octets libres) ; un tampon de
        // 4 + 2 × 2 × 2 = 12 octets en 28062 ; LOMEM: 28075.
        assert!(bas.contains(" DATA \"00E0006F7F800F10\",621\n"), "{bas}");
        assert!(bas.contains(" DATA 1,1,2,28054,8\n"), "{bas}");
        assert!(bas.contains("G=28062+12*T"), "{bas}");
        assert!(bas.contains(" LOMEM: 28075:"), "{bas}");
        // Routine : première ligne de DATA (hexadécimal, 32 octets).
        let first: String = crate::basic::adam::ROUTINE[..32]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        assert!(bas.contains(&format!(" DATA \"{first}\",")), "{bas}");
        assert!(
            bas.lines()
                .all(|l| l.len() <= crate::basic::adam::MAX_LINE_LEN)
        );
        // Disquette : le programme, lignes terminées par CR, type A.
        let dsk = file(&files, ".dsk");
        let entries = crate::native::adam_dsk::list(&dsk).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "DEMO");
        assert_eq!(
            crate::native::adam_dsk::read_file(&dsk, "DEMO", b'A').unwrap(),
            bas.replace('\n', "\r").into_bytes()
        );
        // Sprites matériels : mêmes motifs que msx1-patterns, R1 = $C2.
        let hw = project("coleco-adam", "hw-sprite");
        let files = run_export_with(
            &hw,
            "adam-smartbasic",
            &ExportScope::Project,
            &opts(&["data=hex"]),
        )
        .unwrap();
        let bas = String::from_utf8(file(&files, ".bas")).unwrap();
        let pat = file(
            &run_export(&hw, "msx1-patterns", &ExportScope::Project).unwrap(),
            ".pat",
        );
        let hex: String = pat[..32].iter().map(|b| format!("{b:02X}")).collect();
        let sum: u32 = pat[..32].iter().map(|&b| u32::from(b)).sum();
        assert!(bas.contains(&format!(" DATA \"{hex}\",{sum}\n")), "{bas}");
        assert!(bas.contains("HGR2:POKE 27738,1:POKE 27739,194:CALL 27717"));
        assert!(bas.contains("GET K$:TEXT:END"), "exemple : {bas}");
        // Données décimales demandées.
        let files = run_export_with(
            &hw,
            "adam-smartbasic",
            &ExportScope::Project,
            &opts(&["data=decimal"]),
        )
        .unwrap();
        let bas = String::from_utf8(file(&files, ".bas")).unwrap();
        assert!(bas.contains(" DATA 16,33,127,108,24,29,"), "{bas}");
        // Refus : mode non pris en charge, option invalide.
        assert!(
            run_export(
                &project("msx1", "hw-sprite"),
                "adam-smartbasic",
                &ExportScope::Project
            )
            .is_err()
        );
        assert!(
            run_export_with(
                &p,
                "adam-smartbasic",
                &ExportScope::Project,
                &opts(&["fonds=17"])
            )
            .is_err()
        );
    }

    /// Les sprites matériels de l'ADAM sont ceux du MSX1 : mêmes motifs,
    /// même statut, même cartouche (aux ports et à l'en-tête près).
    #[test]
    fn adam_hardware_sprites_reuse_the_msx1_exports() {
        for mode in ["hw-sprite", "hw-composite"] {
            let msx = project("msx1", mode);
            let adam = sprite_hardware::convert::convert_project(
                &msx,
                "coleco-adam",
                mode,
                sprite_hardware::convert::ConversionOptions::default(),
            )
            .unwrap()
            .project;
            let bytes = |p: &Project, id: &str| {
                run_export(p, id, &ExportScope::Project)
                    .unwrap()
                    .into_iter()
                    .filter(|f| f.name.ends_with(".pat"))
                    .map(|f| f.bytes)
                    .collect::<Vec<_>>()
            };
            assert_eq!(bytes(&msx, "msx1-patterns"), bytes(&adam, "msx1-patterns"));
            assert_eq!(
                bytes(&msx, "msx1-rom"),
                bytes(&adam, "coleco-rom"),
                "{mode}"
            );
            let e = find_exporter("msx1-patterns").unwrap();
            assert_eq!(
                e.status_for("coleco-adam", mode),
                ExportStatus::EmulatorVerified
            );
            assert!(
                !find_exporter("msx1-rom")
                    .unwrap()
                    .supports("coleco-adam", mode)
            );
            let asm = run_export(&adam, "coleco-rom", &ExportScope::Project)
                .unwrap()
                .into_iter()
                .find(|f| f.name == "exemple.asm")
                .unwrap();
            let text = String::from_utf8_lossy(&asm.bytes);
            assert!(text.contains("VDP_DATA    EQU 0xBE"), "{text}");
            assert!(text.contains("db 0x55, 0xAA"));
            assert!(!text.contains("0x98"), "pas de port MSX");
        }
        assert_eq!(
            crate::codegen::base_exporter("coleco-adam", "sw-graphic2").map(|e| e.id()),
            Some("tms-graphic2")
        );
        assert_eq!(
            crate::codegen::base_exporter("coleco-adam", "hw-sprite").map(|e| e.id()),
            Some("msx1-patterns")
        );
    }

    #[test]
    fn coleco_example_cartridges_assemble() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        let (_, g2) = find_mode("coleco-adam", "sw-graphic2").unwrap();
        let full = Project::new(
            "Plein",
            "coleco-adam",
            "sw-graphic2",
            default_palette(g2),
            sprite_core::Size::new(256, 192),
            0,
        )
        .unwrap();
        let cases = [
            ("hw-sprite", project("coleco-adam", "hw-sprite")),
            ("hw-composite", project("coleco-adam", "hw-composite")),
            ("sw-graphic2", adam_g2_project()),
            ("sw-graphic2-plein", full),
        ];
        for (tag, p) in cases {
            let files = run_export(&p, "coleco-rom", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-coleco-{tag}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let rom = std::fs::read(dir.join("exemple.rom")).unwrap();
            // En-tête $55 $AA (OS7 : pas d'écran titre), START_GAME = $8024,
            // NMI ($8021) = RETN.
            assert_eq!(&rom[..2], &[0x55, 0xAA], "{tag}");
            assert_eq!(&rom[0x0A..0x0C], &[0x24, 0x80], "{tag}");
            assert_eq!(&rom[0x21..0x23], &[0xED, 0x45], "{tag}");
            assert_eq!(rom[0x24], 0xF3, "{tag} : DI");
            assert_eq!(rom.len() % 0x2000, 0, "{tag}");
            assert!(rom.len() <= crate::asm::COLECO_ROM_MAX, "{tag}");
            if tag.starts_with("sw") {
                let data = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
                assert!(
                    rom.windows(data.bytes.len()).any(|w| w == data.bytes),
                    "{tag} : données incluses"
                );
                // Routine seule, ports du MSX : assemblable telle quelle.
                let msx = "VDP_DATA EQU 0x98\nVDP_CTRL EQU 0x99\nG2_PATTERNS EQU 0x0000\n\
                           G2_COLOURS EQU 0x2000\n        OUTPUT \"routine.bin\"\n\
                           \x20       ORG 0x4000\n        INCLUDE \"tms_g2_draw.asm\"\n";
                std::fs::write(dir.join("msx.asm"), msx).unwrap();
                let r = std::process::Command::new("sjasmplus")
                    .args(["--nologo", "msx.asm"])
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
                let bin = std::fs::read(dir.join("routine.bin")).unwrap();
                assert!(bin.windows(2).any(|w| w == [0xD3, 0x99]), "OUT (&99),A");
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
        assert_eq!(tms_g2_example_positions(32, 192), vec![(0, 0)]);
    }

    // -----------------------------------------------------------------------
    // Graphic II sur MSX1 et TI-99/4A (ADR-079)
    // -----------------------------------------------------------------------

    /// Le projet de 8×2 de l'ADAM converti vers `machine` (même VDP).
    fn g2_project_on(machine: &str) -> Project {
        sprite_hardware::convert::convert_project(
            &adam_g2_project(),
            machine,
            "sw-graphic2",
            sprite_hardware::convert::ConversionOptions::default(),
        )
        .unwrap()
        .project
    }

    /// Même vecteur de référence sur les trois machines ; manifeste propre à
    /// la machine ; statuts ; exporteurs proposés.
    #[test]
    fn tms_graphic2_reference_vector_on_msx1_and_ti99() {
        let vector = vec![0x00, 0xE0, 0x00, 0x6F, 0x7F, 0x80, 0x0F, 0x10];
        let adam = run_export(&adam_g2_project(), "tms-graphic2", &ExportScope::Project).unwrap();
        assert!(!manifest_of(&adam).contains("Machine :"), "ADAM : inchangé");
        let e = find_exporter("tms-graphic2").unwrap();
        for (machine, line, status) in [
            ("msx1", "ports $98", ExportStatus::EmulatorVerified),
            ("ti99", ">8C00", ExportStatus::TestedByVectors),
        ] {
            let p = g2_project_on(machine);
            assert!(!validate_project(&p).has_errors(), "{machine}");
            let files = run_export(&p, "tms-graphic2", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
            assert_eq!(data.bytes, vector, "{machine}");
            let text = manifest_of(&files);
            assert!(text.contains(line), "{machine} : {text}");
            assert!(text.contains(&format!("({machine})")), "{text}");
            assert_eq!(e.status_for(machine, "sw-graphic2"), status);
            assert_eq!(
                crate::codegen::base_exporter(machine, "sw-graphic2").map(|e| e.id()),
                Some("tms-graphic2")
            );
            let ids: Vec<&str> = exporters_for(&p).iter().map(|e| e.id()).collect();
            assert!(
                !ids.contains(&"coleco-rom") && !ids.contains(&"msx1-rom"),
                "{ids:?}"
            );
            assert_eq!(ids.contains(&"msx1-g2-rom"), machine == "msx1", "{ids:?}");
        }
        assert_eq!(
            e.status_for("coleco-adam", "sw-graphic2"),
            ExportStatus::EmulatorVerified
        );
        // Les modes matériels ne sont pas des modes Graphic II.
        assert!(!e.supports("msx1", "hw-sprite"));
        let rom = find_exporter("msx1-g2-rom").unwrap();
        assert!(!rom.supports("ti99", "sw-graphic2"));
        assert!(!rom.supports("coleco-adam", "sw-graphic2"));
        assert!(!rom.supports("msx1", "hw-composite"));
    }

    #[test]
    fn msx1_g2_cartridge_assembles_and_refuses_large_frames() {
        let (_, g2) = find_mode("msx1", "sw-graphic2").unwrap();
        let sized = |w, h| {
            Project::new(
                "Grand",
                "msx1",
                "sw-graphic2",
                default_palette(g2),
                sprite_core::Size::new(w, h),
                0,
            )
            .unwrap()
        };
        // Écran entier : 24 576 octets, refusé proprement (données seules).
        let e = run_export(&sized(256, 192), "msx1-g2-rom", &ExportScope::Project).unwrap_err();
        assert!(matches!(e, FormatError::Unsupported(_)), "{e}");
        assert!(e.to_string().contains("tms-graphic2"), "{e}");
        assert!(run_export(&sized(256, 192), "tms-graphic2", &ExportScope::Project).is_ok());
        // 256×120 : exactement la limite (15 Ko, 4 octets par segment).
        assert_eq!(
            tms_graphic2::encoded_len(sprite_core::Size::new(256, 120)),
            MSX1_G2_MAX_DATA
        );
        assert!(run_export(&sized(256, 128), "msx1-g2-rom", &ExportScope::Project).is_err());
        // Segment à trois couleurs : refusé avant tout.
        let mut bad = g2_project_on("msx1");
        bad.frame_mut(sprite_core::SpriteRef::new(0, 0).anim(0).frame(0))
            .unwrap()
            .paint(
                sprite_core::Point::new(7, 0),
                Ink::Color(1),
                Transparency::Mask,
            );
        assert!(matches!(
            run_export(&bad, "msx1-g2-rom", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        let small = g2_project_on("msx1");
        let files = run_export(&small, "msx1-g2-rom", &ExportScope::Project).unwrap();
        let asm = files.iter().find(|f| f.name == "exemple.asm").unwrap();
        let text = String::from_utf8_lossy(&asm.bytes);
        assert!(text.contains("VDP_DATA    EQU 0x98"), "{text}");
        assert!(text.contains("db 0x02, 0x80, 0x06, 0xFF, 0x03, 0x36, 0x07, 0x01"));
        assert!(!text.contains("0xBE"), "pas de port Coleco");
        let routine = files.iter().find(|f| f.name == "tms_g2_draw.asm").unwrap();
        assert_eq!(routine.bytes, crate::asm::TMS_G2_DRAW.as_bytes());
        assert!(manifest_of(&files).contains("colonne 2, ligne 16"));
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        for (tag, p) in [("petit", small), ("limite", sized(256, 120))] {
            let files = run_export(&p, "msx1-g2-rom", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-msx1g2-{tag}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let rom = std::fs::read(dir.join("exemple.rom")).unwrap();
            // En-tête « AB », INIT = &4010 ; DI puis IN A,(&99).
            assert_eq!(&rom[..4], b"AB\x10\x40", "{tag}");
            assert_eq!(&rom[0x10..0x13], &[0xF3, 0xDB, 0x99], "{tag}");
            assert_eq!(rom.len(), 0x4000, "{tag}");
            let data = files.iter().find(|f| f.name.ends_with(".g2s")).unwrap();
            assert!(
                rom.windows(data.bytes.len()).any(|w| w == data.bytes),
                "{tag} : données incluses"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    // -----------------------------------------------------------------------
    // Micronique Hector HRX / MX (ADR-081)
    // -----------------------------------------------------------------------

    /// 3×2 : ligne 0 = registres 1, 2, 3 ; ligne 1 = 0, transparent, 3
    /// (vecteur de `native::hector::tests::reference_vector`).
    fn hector_project() -> Project {
        let (_, m) = find_mode("hector", "sw-hr").unwrap();
        let mut p = Project::new(
            "Démo",
            "hector",
            "sw-hr",
            default_palette(m),
            sprite_core::Size::new(3, 2),
            0,
        )
        .unwrap();
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (x, y, v) in [(0, 0, 1), (1, 0, 2), (2, 0, 3), (0, 1, 0), (2, 1, 3)] {
            f.paint(
                sprite_core::Point::new(x, y),
                sprite_core::Ink::Color(v),
                Transparency::Mask,
            );
        }
        f.paint(
            sprite_core::Point::new(1, 1),
            sprite_core::Ink::Erase,
            Transparency::Mask,
        );
        p
    }

    #[test]
    fn hector_hr_reference_vector_and_manifest() {
        let p = hector_project();
        let files = run_export(&p, "hector-hr", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".hhr")).unwrap();
        #[rustfmt::skip]
        let want: &[u8] = &[
            2, 1, 13, 0, 1, 17, 0, 2, 21, 0, 2, 29, 0,
            0xC0, 0x39, 0xCC, 0x30,
            0x03, 0xE4, 0x33, 0xC0,
            0x0F, 0x90, 0xFC, 0x03, 0xCF, 0x00, 0xFC, 0x03,
            0x3F, 0x40, 0xF0, 0x0E, 0x3F, 0x00, 0xF3, 0x0C,
        ];
        assert_eq!(data.bytes, want);
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        let text = String::from_utf8_lossy(&manifest.bytes);
        assert!(text.contains("$1000 = $38, $1800 = $19"), "{text}");
        assert!(text.contains("1, 1, 2, 2"), "{text}");
        assert_eq!(
            find_exporter("hector-hr").unwrap().status(),
            ExportStatus::EmulatorVerified
        );
        let ids: Vec<&str> = exporters_for(&p).iter().map(|e| e.id()).collect();
        assert!(ids.contains(&"hector-hr") && ids.contains(&"hector-asm"));
    }

    #[test]
    fn hector_export_refuses_a_non_compliant_project() {
        let mut p = hector_project();
        p.palettes[0].entries[0] = HwColor(9); // demi-teinte hors du registre 2
        assert!(matches!(
            run_export(&p, "hector-hr", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        let mut q = hector_project();
        q.palettes[0].entries.pop();
        assert!(run_export(&q, "hector-asm", &ExportScope::Project).is_err());
    }

    #[test]
    fn hector_example_positions_show_the_four_shifts() {
        let pos = hector_example_positions(16, 16);
        assert_eq!(pos, vec![(4, 6), (25, 6), (50, 6), (75, 6)]);
        for (k, (x, _)) in pos.iter().enumerate() {
            assert_eq!(usize::from(*x) % 4, k);
        }
        // Trop large pour quatre copies par rangée : rangée suivante.
        let big = hector_example_positions(96, 64);
        assert_eq!(big, vec![(4, 6), (105, 6), (6, 74), (111, 74)]);
        assert_eq!(hector_example_positions(244, 228), vec![(0, 0)]);
        assert_eq!(hector_example_positions(240, 10), vec![(4, 6)]);
    }

    /// Programme `hector-forth` du sprite 3×2 de [`hector_project`] sans
    /// exemple ni tampon : texte complet (vecteur de référence).
    const HECTOR_FORTH_REFERENCE: &str = "( DEMO )
DECIMAL
: HX DUP 96 > IF 32 - ENDIF 16 DIGIT
 DROP ;
: H, BL WORD HERE COUNT 2 / DUP >R 0
 DO DUP I 2 * + DUP C@ HX 16 * SWAP
 1+ C@ HX + HERE I + C! LOOP DROP R>
 ALLOT ;
HERE
H, 02010D00011100021500021D00C039CC30
H, 03E433C00F90FC03CF00FC033F40F00E3F
H, 00F30C
CONSTANT FD
HERE
0 ,
CONSTANT FO
HERE
0 ,
CONSTANT S1
HERE
1 ,
CONSTANT SN
1 CONSTANT NS
0 CONSTANT NB 0 CONSTANT BS
0 CONSTANT BF
0 VARIABLE SX 0 VARIABLE SY
 0 VARIABLE SH 0 VARIABLE SL
 0 VARIABLE SB
: FA ( S F -- A ) OVER NS U< IF OVER
 2 * SN + @ OVER SWAP U< IF SWAP 2 *
 S1 + @ + 2 * FO + @ FD + EXIT ENDIF
 ENDIF 2DROP 0 ;
: PB ( B V -- B+2 V+1 ) DUP VC@ SB @
 IF DUP SB @ C! 1 SB +! ENDIF ROT DUP
 C@ ROT AND OVER 1+ C@ OR ROT DUP >R
 VC! 2+ R> 1+ ;
: AFFICHE ( X Y S F T -- ) >R FA DUP
 0= IF 2DROP DROP R> DROP EXIT ENDIF
 >R SY ! SX ! R> DUP C@ SH ! SX @ 3
 AND 3 * 1+ OVER + DUP C@ SL ! 1+ @ +
 SX @ 0< SY @ 0< OR SY @ 228 SH @ - >
 OR SX @ 4 / SL @ + 64 > OR IF DROP
 R> DROP EXIT ENDIF SY @ 64 * SX @ 4
 / + -16384 + R> DUP NB U< IF BS * BF
 + OVER OVER ! SL @ OVER 2+ ! SH @
 OVER 4 + ! 6 + ELSE DROP 0 ENDIF SB
 ! SH @ 0 DO SL @ 0 DO PB LOOP 64 SL
 @ - + LOOP 2DROP ;
: RESTAURE ( T -- ) DUP NB U< 0= IF
 DROP EXIT ENDIF BS * BF + DUP 4 + @
 0= IF DROP EXIT ENDIF DUP 2+ @ SL !
 DUP 4 + @ SH ! 0 OVER 4 + ! DUP @
 SWAP 6 + SWAP SH @ 0 DO SL @ 0 DO
 OVER C@ OVER VC! SWAP 1+ SWAP 1+
 LOOP 64 SL @ - + LOOP 2DROP ;
: COULEURS 0 1 7 3 COLOR 1 BRIGHT ;
";

    #[test]
    fn hector_forth_reference_program() {
        let p = hector_project();
        let opts = ExportOptions::parse(["exemple=non", "fonds=0"]).unwrap();
        let files = run_export_with(&p, "hector-forth", &ExportScope::Project, &opts).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Demo.fth", "Demo.for", "Demo.manifest.txt"]);
        // Les octets de `H,` sont ceux de `hector-hr`.
        let hhr = run_export(&p, "hector-hr", &ExportScope::Project).unwrap();
        let data = &hhr.iter().find(|f| f.name.ends_with(".hhr")).unwrap().bytes;
        let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
        assert!(HECTOR_FORTH_REFERENCE.contains(&hex[..34]));
        assert_eq!(
            String::from_utf8_lossy(&files[0].bytes),
            HECTOR_FORTH_REFERENCE
        );
        // Cassette : trois écrans de 822 octets, nom puis 21 lignes de 38.
        let tape = &files[1].bytes;
        assert_eq!(tape.len(), 3 * 822);
        assert_eq!(&tape[..24], b"DEMO 1/3                ");
        assert_eq!(&tape[24..24 + 38], format!("{:<38}", "( DEMO )").as_bytes());
        let screens = crate::native::hector_for::read(tape).unwrap();
        assert_eq!(screens[0].lines.last().unwrap(), "-->");
        assert_eq!(screens[1].lines.last().unwrap(), "-->");
        assert_eq!(
            screens[2].lines.last().unwrap(),
            ": COULEURS 0 1 7 3 COLOR 1 BRIGHT ;"
        );
        let manifest = String::from_utf8_lossy(&files[2].bytes);
        for want in [
            "dictionnaire de $6000 à $6386 (902 octets : données 37, tampons 0, mots 865)",
            "$1000 = $38 et $1800 = $19 (COLOR 0 1 7 3, 1 BRIGHT)",
            "1 LOAD",
        ] {
            assert!(manifest.contains(want), "{want} : {manifest}");
        }
        let e = find_exporter("hector-forth").unwrap();
        assert_eq!(e.status(), ExportStatus::EmulatorVerified);
        assert!(e.is_basic_program());
        let ids: Vec<&str> = exporters_for(&p).iter().map(|e| e.id()).collect();
        assert!(ids.contains(&"hector-forth"));
    }

    #[test]
    fn hector_forth_example_frames_and_half_tone() {
        let mut p = hector_project();
        p.palettes[0].entries = vec![HwColor(4), HwColor(0), HwColor(13), HwColor(6)];
        let s = SpriteRef::new(0, 0).anim(0);
        let f0 = p.frame(s.frame(0)).unwrap().clone();
        let a = p.animation_mut(s).unwrap();
        a.frames.push(f0.clone());
        a.frames.push(f0);
        let files = run_export(&p, "hector-forth", &ExportScope::Project).unwrap();
        let text = String::from_utf8_lossy(&files[0].bytes).into_owned();
        assert!(
            text.contains(": COULEURS 4 0 5 6 COLOR 0 BRIGHT ;"),
            "{text}"
        );
        assert!(text.contains("1 CONSTANT NB 10 CONSTANT BS"), "{text}");
        assert!(
            text.contains(": DEMO COULEURS FOND\n 4 6 0 0 255 AFFICHE"),
            "{text}"
        );
        assert!(text.contains("I 4 - 3 MOD 0"), "{text}");
        assert!(
            text.contains("HERE\n0 , 37 , 74 ,\nCONSTANT FO\n"),
            "{text}"
        );
        let manifest = String::from_utf8_lossy(&files[2].bytes);
        assert!(manifest.contains("$1800 = $70"), "{manifest}");
        assert!(manifest.contains("3 frame(s) de 37 octets"), "{manifest}");
        // Une seule frame (option frames) : une seule ligne de données.
        let opts = ExportOptions::parse(["frames=1-1"]).unwrap();
        let one = run_export_with(&p, "hector-forth", &ExportScope::Project, &opts).unwrap();
        let t1 = String::from_utf8_lossy(&one[0].bytes).into_owned();
        assert!(t1.contains("HERE\n0 ,\nCONSTANT FO\n"), "{t1}");
        assert!(t1.contains("I 4 - 1 MOD 0"), "{t1}");
    }

    #[test]
    fn hector_forth_refusals() {
        // Profil non conforme.
        let mut p = hector_project();
        p.palettes[0].entries[0] = HwColor(9);
        assert!(matches!(
            run_export(&p, "hector-forth", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        // Mode non pris en charge.
        let (_, m) = find_mode("cpc-plus", "sw-mode0").unwrap();
        let other = Project::new(
            "x",
            "cpc-plus",
            "sw-mode0",
            default_palette(m),
            sprite_core::Size::new(8, 8),
            0,
        )
        .unwrap();
        let e = run_export(&other, "hector-forth", &ExportScope::Project).unwrap_err();
        assert!(e.to_string().contains("ne prend pas en charge"), "{e}");
        // Options hors bornes.
        let p = hector_project();
        for bad in [["fonds=17"], ["frames=3-4"], ["exemple=peut-être"]] {
            let opts = ExportOptions::parse(bad).unwrap();
            assert!(
                run_export_with(&p, "hector-forth", &ExportScope::Project, &opts).is_err(),
                "{bad:?}"
            );
        }
        // Registres différents entre deux sprites (deuxième palette).
        let mut q = hector_project();
        let mut second = q.palettes[0].clone();
        second.entries[3] = HwColor(5);
        q.palettes.push(second);
        let mut s = q.sheets[0].sprites[0].clone();
        s.id = q.next_sprite_id();
        s.name = "bleu".into();
        s.palette = 1;
        q.sheets[0].sprites.push(s);
        assert!(!sprite_hardware::validate::validate_project(&q).has_errors());
        let e = run_export(&q, "hector-forth", &ExportScope::Project).unwrap_err();
        assert!(e.to_string().contains("« bleu »"), "{e}");
    }

    #[test]
    fn hector_forth_refuses_a_program_too_large_for_the_dictionary() {
        let (_, m) = find_mode("hector", "sw-hr").unwrap();
        let mut p = Project::new(
            "Grand",
            "hector",
            "sw-hr",
            default_palette(m),
            sprite_core::Size::new(96, 64),
            1,
        )
        .unwrap();
        // Une frame de 96×64 fait 13 + 64 × 2 × (24 + 25 + 25 + 25) = 12 685
        // octets : deux tiennent dans les 32 060 octets, trois non.
        let s = SpriteRef::new(0, 0).anim(0);
        let f0 = p.frame(s.frame(0)).unwrap().clone();
        p.animation_mut(s).unwrap().frames.push(f0.clone());
        assert!(run_export(&p, "hector-forth", &ExportScope::Project).is_ok());
        p.animation_mut(s).unwrap().frames.push(f0);
        let e = run_export(&p, "hector-forth", &ExportScope::Project).unwrap_err();
        assert!(e.to_string().contains("trop grand"), "{e}");
        assert!(e.to_string().contains("$DDBC"), "{e}");
    }

    /// Blocs d'un fichier `.k7` : [longueur][octets], longueur 0 = 256.
    fn k7_blocks(k7: &[u8]) -> Vec<&[u8]> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < k7.len() {
            let n = if k7[i] == 0 { 256 } else { usize::from(k7[i]) };
            out.push(&k7[i + 1..i + 1 + n]);
            i += 1 + n;
        }
        out
    }

    #[test]
    fn hector_example_k7_assembles() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        let (_, m) = find_mode("hector", "sw-hr").unwrap();
        let big = Project::new(
            "Grand",
            "hector",
            "sw-hr",
            default_palette(m),
            sprite_core::Size::new(96, 64),
            1,
        )
        .unwrap();
        for (tag, p) in [("petit", hector_project()), ("grand", big)] {
            let files = run_export(&p, "hector-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-hector-{tag}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let k7 = std::fs::read(dir.join("exemple.k7")).unwrap();
            let blocks = k7_blocks(&k7);
            // En-tête : $6000, longueur, type $FF ; exécution : $6000, pile
            // $C000, type $FD.
            let head = blocks[0];
            assert_eq!(head.len(), 5);
            assert_eq!(&head[..2], &[0x00, 0x60], "{tag}");
            assert_eq!(head[4], 0xFF);
            let len = usize::from(u16::from_le_bytes([head[2], head[3]]));
            assert_eq!(*blocks.last().unwrap(), &[0x00, 0x60, 0x00, 0xC0, 0xFD]);
            let body: Vec<u8> = blocks[1..blocks.len() - 1].concat();
            assert_eq!(body.len(), len, "{tag}");
            assert!(blocks[1..blocks.len() - 2].iter().all(|b| b.len() == 256));
            // DI ; LD SP,$C000 ; LD ($0800),A ; LD A,$38 ; LD ($1000),A ;
            // LD A,$19 ; LD ($1800),A.
            assert_eq!(
                &body[..16],
                &[
                    0xF3, 0x31, 0x00, 0xC0, 0x32, 0x00, 0x08, 0x3E, 0x38, 0x32, 0x00, 0x10, 0x3E,
                    0x19, 0x32, 0x00
                ],
                "{tag}"
            );
            let data = files.iter().find(|f| f.name.ends_with(".hhr")).unwrap();
            assert!(body.ends_with(&data.bytes), "{tag} : données à la fin");
            assert!(0x6000 + len <= 0xBF00);
            // Routine seule : assemblable avec les deux constantes.
            let alone = "HEC_VRAM EQU 0xC000\nHEC_LINES EQU 228\n        OUTPUT \"r.bin\"\n\
                         \x20       ORG 0x8000\n        INCLUDE \"hector_draw.asm\"\n";
            std::fs::write(dir.join("seule.asm"), alone).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "seule.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    // -----------------------------------------------------------------------
    // Camputers Lynx 48K, 96K et 128K (ADR-084)
    // -----------------------------------------------------------------------

    /// 10×2 du mode `mode_id` : ligne 0 = couleurs 0 à 7 puis 7, 1 ; ligne 1
    /// = jaune en 1, cyan en 9, le reste transparent (vecteur de
    /// `native::lynx::tests::reference_vector`).
    fn lynx_project(mode_id: &str) -> Project {
        let (_, m) = find_mode("lynx", mode_id).unwrap();
        let mut p = Project::new(
            "Démo",
            "lynx",
            mode_id,
            default_palette(m),
            sprite_core::Size::new(10, 2),
            0,
        )
        .unwrap();
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for (x, v) in [0, 1, 2, 3, 4, 5, 6, 7, 7, 1].into_iter().enumerate() {
            f.paint(
                sprite_core::Point::new(x as i32, 0),
                sprite_core::Ink::Color(v),
                Transparency::Mask,
            );
        }
        for x in 0..10 {
            let ink = match x {
                1 => sprite_core::Ink::Color(6),
                9 => sprite_core::Ink::Color(5),
                _ => sprite_core::Ink::Erase,
            };
            f.paint(sprite_core::Point::new(x, 1), ink, Transparency::Mask);
        }
        p
    }

    #[test]
    fn lynx_planar_reference_vector_and_manifest() {
        for mode_id in ["sw-48k", "sw-128k"] {
            let p = lynx_project(mode_id);
            let files = run_export(&p, "lynx-planar", &ExportScope::Project).unwrap();
            let data = files.iter().find(|f| f.name.ends_with(".lyp")).unwrap();
            #[rustfmt::skip]
            let want: &[u8] = &[
                2, 2, 10, 0,
                0x00, 0x3F, 0x55, 0xC0, 0x33, 0x80, 0x0F, 0x80,
                0xBF, 0xBF, 0x00, 0x40, 0x40, 0x00, 0x40, 0x40,
            ];
            assert_eq!(data.bytes, want, "{mode_id}");
            let manifest = files
                .iter()
                .find(|f| f.name.ends_with(".manifest.txt"))
                .unwrap();
            let text = String::from_utf8_lossy(&manifest.bytes);
            assert!(text.contains("20 octets"), "{text}");
            let ids: Vec<&str> = exporters_for(&p).iter().map(|e| e.id()).collect();
            assert!(ids.contains(&"lynx-planar") && ids.contains(&"lynx-asm"));
        }
        assert_eq!(
            find_exporter("lynx-asm").unwrap().status(),
            ExportStatus::EmulatorVerified
        );
    }

    #[test]
    fn lynx_export_refuses_a_non_compliant_project() {
        let mut p = lynx_project("sw-48k");
        p.palettes[0].entries[0] = HwColor(9); // hors des 8 couleurs
        assert!(matches!(
            run_export(&p, "lynx-planar", &ExportScope::Project),
            Err(FormatError::NotCompliant { .. })
        ));
        assert!(run_export(&p, "lynx-asm", &ExportScope::Project).is_err());
        // Plus haut que l'écran.
        let (_, m) = find_mode("lynx", "sw-48k").unwrap();
        let tall = Project::new(
            "Haut",
            "lynx",
            "sw-48k",
            default_palette(m),
            sprite_core::Size::new(8, 253),
            1,
        )
        .unwrap();
        assert!(run_export(&tall, "lynx-planar", &ExportScope::Project).is_err());
    }

    #[test]
    fn lynx_example_positions_show_the_shifts() {
        let pos = lynx_example_positions(256, 10, 2);
        assert_eq!(pos, vec![(8, 6), (27, 6), (53, 6), (79, 6)]);
        for ((x, _), s) in pos.iter().zip([0, 3, 5, 7]) {
            assert_eq!(x % 8, s);
        }
        assert_eq!(
            lynx_example_positions(256, 96, 64),
            vec![(8, 6), (115, 6), (13, 74), (127, 74)]
        );
        assert_eq!(
            lynx_example_positions(512, 96, 64),
            vec![(8, 6), (115, 6), (221, 6), (335, 6)]
        );
        assert_eq!(lynx_example_positions(256, 256, 252), vec![(0, 0)]);
        assert_eq!(lynx_example_positions(256, 248, 10), vec![(8, 6)]);
        assert_eq!(
            lynx_example_positions(256, 240, 10),
            vec![(8, 6), (11, 20), (13, 34), (15, 48)]
        );
    }

    #[test]
    fn lynx_asm_without_example_when_the_frame_is_too_large() {
        let (_, m) = find_mode("lynx", "sw-128k").unwrap();
        let p = Project::new(
            "Plein",
            "lynx",
            "sw-128k",
            default_palette(m),
            sprite_core::Size::new(512, 252),
            1,
        )
        .unwrap();
        let files = run_export(&p, "lynx-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().any(|f| f.name == "lynx_draw.asm"));
        assert!(!files.iter().any(|f| f.name == "exemple.asm"));
    }

    #[test]
    fn lynx_example_tap_assembles() {
        if std::process::Command::new("sjasmplus")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("sjasmplus absent : assemblage non vérifié");
            return;
        }
        let big = |mode_id: &str| {
            let (_, m) = find_mode("lynx", mode_id).unwrap();
            Project::new(
                "Grand",
                "lynx",
                mode_id,
                default_palette(m),
                sprite_core::Size::new(96, 64),
                1,
            )
            .unwrap()
        };
        for (tag, p, end) in [
            ("48-petit", lynx_project("sw-48k"), 0x9E00),
            ("48-grand", big("sw-48k"), 0x9E00),
            ("128-petit", lynx_project("sw-128k"), 0xDE00),
            ("128-grand", big("sw-128k"), 0xDE00),
        ] {
            let files = run_export(&p, "lynx-asm", &ExportScope::Project).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-lynx-{tag}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "exemple.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&r.stdout)
            );
            let tap = std::fs::read(dir.join("exemple.tap")).unwrap();
            let prog = crate::native::lynx_tap::read(&tap).unwrap();
            assert_eq!(prog.name, LYNX_TAPE_NAME);
            assert_eq!((prog.load, prog.exec), (0x7000, 0x7000), "{tag}");
            assert!(0x7000 + prog.data.len() <= end, "{tag}");
            // DI, puis LD A,n du premier remplissage.
            assert_eq!(&prog.data[..2], &[0xF3, 0x3E], "{tag}");
            let data = files.iter().find(|f| f.name.ends_with(".lyp")).unwrap();
            assert!(prog.data.ends_with(&data.bytes), "{tag} : données à la fin");
            // Routine seule : assemblable sans le programme.
            let alone =
                "        OUTPUT \"r.bin\"\n        ORG 0x8000\n        INCLUDE \"lynx_draw.asm\"\n";
            std::fs::write(dir.join("seule.asm"), alone).unwrap();
            let r = std::process::Command::new("sjasmplus")
                .args(["--nologo", "seule.asm"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stdout));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    fn lynx_basic(p: &Project, opts: &[(&str, &str)]) -> Result<Vec<OutputFile>, FormatError> {
        let o = ExportOptions(
            opts.iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        );
        run_export_with(p, "lynx-basic", &ExportScope::Project, &o)
    }

    #[test]
    fn lynx_basic_reference_program_and_tape() {
        use crate::native::lynx_tap::{Block, read_blocks};
        let p = lynx_project("sw-48k");
        let files = lynx_basic(&p, &[]).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert!(
            names.contains(&"Demo.bas") && names.contains(&"Demo.tap"),
            "{names:?}"
        );
        assert!(names.contains(&"lynx_bas.asm"));
        let bas =
            String::from_utf8_lossy(&files.iter().find(|f| f.name == "Demo.bas").unwrap().bytes)
                .into_owned();
        let tap = &files.iter().find(|f| f.name == "Demo.tap").unwrap().bytes;
        let blocks = read_blocks(tap).unwrap();
        let [Block::Basic(prog), Block::Code(code)] = &blocks[..] else {
            panic!("blocs {blocks:?}");
        };
        assert_eq!(prog.name, "SPRITES");
        assert_eq!(code.name, "SPRITESM");
        assert_eq!(code.exec, 0, "retour au BASIC après MLOAD");
        // Bloc de code collé sous HIMEM (40952 sur le 48K).
        let base = 0x9FF8 - code.data.len();
        assert_eq!(usize::from(code.load), base);
        assert_eq!(code.data[0], 0xC3, "JP lyb_draw");
        // Frame lynx-planar (vecteur de référence) en fin de bloc.
        #[rustfmt::skip]
        let frame: &[u8] = &[
            2, 2, 10, 0,
            0x00, 0x3F, 0x55, 0xC0, 0x33, 0x80, 0x0F, 0x80,
            0xBF, 0xBF, 0x00, 0x40, 0x40, 0x00, 0x40, 0x40,
        ];
        assert!(code.data.ends_with(frame));
        let want = format!(
            "10 REM DEMO - CAMPUTERS LYNX 48K, 96K ET 128K\n\
             20 REM S=SPRITE F=FRAME X=0-255 Y=0-251 : GOSUB 150\n\
             30 REM HL : 0 DESSINE, 1 HORS ECRAN, 2 INCONNU\n\
             40 RESERVE {base}\n\
             50 MLOAD \"SPRITESM\"\n\
             60 PAPER 0\n\
             70 INK 7\n\
             80 CLS\n\
             90 S=0\n\
             100 F=0\n\
             110 X=8\n\
             120 Y=6\n\
             130 GOSUB 150\n\
             140 GOTO 140\n\
             150 POKE {},S\n\
             160 POKE {},F\n\
             170 DPOKE {},X\n\
             180 POKE {},Y\n\
             190 CALL {base}\n\
             200 RETURN\n",
            base + 3,
            base + 4,
            base + 5,
            base + 7
        );
        assert_eq!(bas, want);
        // Programme en mémoire : première ligne (REM) et octet de fin $80.
        assert_eq!(&prog.program[..6], &[0xC1, 0x10, 0, 0, 0, prog.program[5]]);
        assert_eq!(prog.program[6], 0x17, "REM");
        assert_eq!(prog.program.last(), Some(&0x80));
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        let text = String::from_utf8_lossy(&manifest.bytes);
        assert!(text.contains("LOAD \"SPRITES\" puis RUN"), "{text}");
        assert!(text.contains(&format!("CALL {base}")), "{text}");
        assert!(text.contains("validé par émulateur"), "{text}");
        assert_eq!(
            find_exporter("lynx-basic").unwrap().status(),
            ExportStatus::EmulatorVerified
        );
        assert!(find_exporter("lynx-basic").unwrap().is_basic_program());
        // 128K : programme en $69E6, écran de 512 pixels.
        let files = lynx_basic(
            &lynx_project("sw-128k"),
            &[("exemple", "non"), ("nom", "A1")],
        )
        .unwrap();
        let bas =
            String::from_utf8_lossy(&files.iter().find(|f| f.name == "Demo.bas").unwrap().bytes)
                .into_owned();
        assert!(bas.contains("X=0-511"), "{bas}");
        assert!(bas.contains("MLOAD \"A1M\""), "{bas}");
        assert!(bas.contains("90 END"), "{bas}");
        let tap = &files.iter().find(|f| f.name == "Demo.tap").unwrap().bytes;
        let blocks = read_blocks(tap).unwrap();
        let [Block::Basic(_), Block::Code(code)] = &blocks[..] else {
            panic!();
        };
        assert_eq!(usize::from(code.load) + code.data.len(), 0xDFF8);
    }

    #[test]
    fn lynx_basic_refusals() {
        let p = lynx_project("sw-48k");
        for (k, v) in [
            ("papier", "8"),
            ("encre", "x"),
            ("nom", "trop-long-nom"),
            ("nom", ""),
            ("memoire", "128"),
            ("ligne", "40000"),
        ] {
            assert!(lynx_basic(&p, &[(k, v)]).is_err(), "{k}={v}");
        }
        assert!(lynx_basic(&lynx_project("sw-128k"), &[("memoire", "96")]).is_err());
        // Autre machine : non pris en charge.
        assert!(
            !find_exporter("lynx-basic")
                .unwrap()
                .supports("cpc", "sw-mode0")
        );
        let (_, m) = find_mode("cpc", "sw-mode0").unwrap();
        let cpc = Project::new(
            "c",
            "cpc",
            "sw-mode0",
            default_palette(m),
            sprite_core::Size::new(8, 8),
            0,
        )
        .unwrap();
        assert!(lynx_basic(&cpc, &[]).is_err());
        // Projet non conforme.
        let mut bad = lynx_project("sw-48k");
        bad.palettes[0].entries[0] = HwColor(9);
        assert!(lynx_basic(&bad, &[]).is_err());
        // Trop grand pour le 48K (HIMEM 40952) : refus qui propose le 96K ;
        // accepté avec memoire=96 (HIMEM 57336).
        let (_, m) = find_mode("lynx", "sw-48k").unwrap();
        let mut big = Project::new(
            "Grand",
            "lynx",
            "sw-48k",
            default_palette(m),
            sprite_core::Size::new(128, 100),
            1,
        )
        .unwrap();
        let f0 = big.sheets[0].sprites[0].animations[0].frames[0].clone();
        big.sheets[0].sprites[0].animations[0].frames.push(f0);
        let e = lynx_basic(&big, &[]).unwrap_err().to_string();
        assert!(e.contains("memoire=96"), "{e}");
        assert!(lynx_basic(&big, &[("memoire", "96")]).is_ok());
        // Une frame seulement : tient sur le 48K.
        assert!(lynx_basic(&big, &[("frames", "0-0")]).is_ok());
        // Trop grand même pour le 96K et le 128K.
        for mode_id in ["sw-48k", "sw-128k"] {
            let (_, m) = find_mode("lynx", mode_id).unwrap();
            let mut huge = Project::new(
                "Enorme",
                "lynx",
                mode_id,
                default_palette(m),
                sprite_core::Size::new(256, 200),
                1,
            )
            .unwrap();
            let f0 = huge.sheets[0].sprites[0].animations[0].frames[0].clone();
            huge.sheets[0].sprites[0].animations[0].frames.push(f0);
            let opts: &[(&str, &str)] = if mode_id == "sw-48k" {
                &[("memoire", "96")]
            } else {
                &[]
            };
            let e = lynx_basic(&huge, opts).unwrap_err().to_string();
            assert!(e.contains("octets"), "{e}");
        }
    }

    // -----------------------------------------------------------------------
    // Dragon 32 et Dragon 64 (ADR-088)
    // -----------------------------------------------------------------------

    /// Projet Dragon `mode_id` d'un sprite `w`×`h`, pixels `paint(x, y)`.
    fn dragon_project(
        mode_id: &str,
        w: u32,
        h: u32,
        paint: impl Fn(i32, i32) -> Option<u32>,
    ) -> Project {
        let (_, m) = find_mode("dragon", mode_id).unwrap();
        let mut p = Project::new(
            "Démo",
            "dragon",
            mode_id,
            default_palette(m),
            sprite_core::Size::new(w, h),
            0,
        )
        .unwrap();
        let f = p.frame_mut(SpriteRef::new(0, 0).anim(0).frame(0)).unwrap();
        for pt in sprite_core::Size::new(w, h).rect().points() {
            let ink = paint(pt.x, pt.y).map_or(sprite_core::Ink::Erase, sprite_core::Ink::Color);
            f.paint(pt, ink, Transparency::Mask);
        }
        p
    }

    #[test]
    fn dragon_bitmap_reference_vector_and_manifest() {
        // 3×2 en PMODE 3 (vecteur de crate::native::dragon::tests).
        let p = dragon_project("sw-pmode3-css1", 3, 2, |x, y| match (x, y) {
            (1, 1) => None,
            (0, 1) => Some(0),
            (_, 1) => Some(3),
            _ => Some(x as u32 + 1),
        });
        let files = run_export(&p, "dragon-bitmap", &ExportScope::Project).unwrap();
        let data = files.iter().find(|f| f.name.ends_with(".dgb")).unwrap();
        assert_eq!(data.bytes.len(), 38);
        assert_eq!(&data.bytes[..6], &[2, 4, 1, 0, 14, 1]);
        assert_eq!(
            &data.bytes[14..18],
            &[0x03, 0b01_10_11_00, 0x33, 0b00_00_11_00]
        );
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        let text = String::from_utf8_lossy(&manifest.bytes);
        assert!(text.contains("PMODE 3, CSS 1"), "{text}");
        assert!(text.contains("38 octets"), "{text}");
        let ids: Vec<&str> = exporters_for(&p).iter().map(|e| e.id()).collect();
        assert!(ids.contains(&"dragon-bitmap") && ids.contains(&"dragon-asm"));
        for id in ["dragon-bitmap", "dragon-asm"] {
            assert_eq!(
                find_exporter(id).unwrap().status(),
                ExportStatus::EmulatorVerified
            );
        }
    }

    #[test]
    fn dragon_export_refuses_a_non_compliant_project() {
        let mut p = dragon_project("sw-pmode4-css0", 8, 2, |_, _| Some(1));
        // Chamois dans le jeu noir et vert : palette imposée violée.
        p.palettes[0].entries[1] = HwColor(4);
        for id in ["dragon-bitmap", "dragon-asm"] {
            assert!(matches!(
                run_export(&p, id, &ExportScope::Project),
                Err(FormatError::NotCompliant { .. })
            ));
        }
        // Plus haut que l'écran de 96 lignes.
        let tall = dragon_project("sw-pmode1-css0", 8, 97, |_, _| Some(0));
        assert!(run_export(&tall, "dragon-bitmap", &ExportScope::Project).is_err());
        // Option memoire inconnue.
        let ok = dragon_project("sw-pmode4-css0", 8, 2, |_, _| Some(1));
        let opts = ExportOptions::parse(["memoire=16"]).unwrap();
        let e = run_export_with(&ok, "dragon-asm", &ExportScope::Project, &opts).unwrap_err();
        assert!(e.to_string().contains("32 ou 64"), "{e}");
    }

    #[test]
    fn dragon_example_positions_show_the_shifts() {
        use sprite_hardware::profiles::dragon::graphics_of;
        let g4 = graphics_of("sw-pmode3-css0").unwrap();
        let pos = dragon_example_positions(g4, 13, 9);
        assert_eq!(pos, vec![(8, 6), (29, 6), (50, 6), (71, 6)]);
        for ((x, _), s) in pos.iter().zip([0, 1, 2, 3]) {
            assert_eq!(u32::from(*x) % 4, s);
        }
        let g2 = graphics_of("sw-pmode4-css0").unwrap();
        let pos = dragon_example_positions(g2, 16, 16);
        assert_eq!(pos, vec![(8, 6), (35, 6), (61, 6), (95, 6)]);
        let g1 = graphics_of("sw-pmode1-css1").unwrap();
        assert_eq!(dragon_example_positions(g1, 128, 96), vec![(0, 0)]);
        assert_eq!(dragon_example_positions(g1, 60, 40)[1], (8 + 1, 45));
    }

    #[test]
    fn dragon_asm_memory_option_and_cassette() {
        // 120×96 en PMODE 4 : 24 410 octets, trop pour memoire=32.
        let big = dragon_project("sw-pmode4-css0", 120, 96, |x, y| Some(((x + y) % 2) as u32));
        let files = run_export(&big, "dragon-asm", &ExportScope::Project).unwrap();
        assert!(files.iter().any(|f| f.name == "dragon_draw.s"));
        assert!(!files.iter().any(|f| f.name == "exemple.cas"));
        let manifest = files
            .iter()
            .find(|f| f.name.ends_with(".manifest.txt"))
            .unwrap();
        assert!(String::from_utf8_lossy(&manifest.bytes).contains("memoire=64"));
        let opts = ExportOptions::parse(["memoire=64"]).unwrap();
        let files = run_export_with(&big, "dragon-asm", &ExportScope::Project, &opts).unwrap();
        let cas = files.iter().find(|f| f.name == "exemple.cas").unwrap();
        let f = crate::native::dragon::read_cas(&cas.bytes).unwrap();
        assert_eq!((f.name.as_str(), f.file_type), (DRAGON_TAPE_NAME, 2));
        assert_eq!(f.load, crate::native::dragon::Memory::ORG);
        assert_eq!(f.exec, f.load + crate::asm::DRAGON_EXAMPLE_START);
        assert!(
            usize::from(f.load) + f.data.len()
                <= usize::from(crate::native::dragon::Memory::K64.end())
        );
        assert!(f.data.starts_with(crate::asm::DRAGON_EXAMPLE_CODE));
        let frame = files.iter().find(|f| f.name.ends_with(".dgb")).unwrap();
        assert!(f.data.ends_with(&frame.bytes));
        // Table des paramètres : écran $0C00, 32 octets, 192 lignes, PIA $F0,
        // SAM 6, motif, une position.
        let params = &f.data[crate::asm::DRAGON_EXAMPLE_CODE.len()..][..11];
        assert_eq!(params, &[0x0C, 0x00, 32, 192, 0xF0, 6, 0x5A, 0xC3, 1, 8, 6]);
    }

    #[test]
    fn dragon_example_matches_vasm() {
        let Some(vasm) = find_vasm("VASM6809", "vasm6809_oldstyle") else {
            eprintln!("vasm6809_oldstyle absent : assemblage non vérifié");
            return;
        };
        for (tag, p, mem) in [
            (
                "p3",
                dragon_project("sw-pmode3-css0", 16, 16, |x, y| Some(((x + y) % 4) as u32)),
                "32",
            ),
            (
                "p0",
                dragon_project("sw-pmode0-css1", 13, 9, |x, _| (x % 3 != 0).then_some(1)),
                "32",
            ),
            (
                "p4",
                dragon_project("sw-pmode4-css1", 120, 96, |x, y| Some(((x ^ y) & 1) as u32)),
                "64",
            ),
        ] {
            let opt = format!("memoire={mem}");
            let opts = ExportOptions::parse([opt.as_str()]).unwrap();
            let files = run_export_with(&p, "dragon-asm", &ExportScope::Project, &opts).unwrap();
            let dir = std::env::temp_dir().join(format!("ex-dragon-{tag}-{}", std::process::id()));
            write_outputs(&dir, &files).unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "exemple.bin", "exemple.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{tag}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            let bin = std::fs::read(dir.join("exemple.bin")).unwrap();
            let cas =
                crate::native::dragon::read_cas(&std::fs::read(dir.join("exemple.cas")).unwrap())
                    .unwrap();
            assert_eq!(bin, cas.data, "{tag} : binaire vasm ≠ cassette");
            // Routine seule : assemblable et identique au début du code.
            std::fs::write(
                dir.join("seule.s"),
                "        org     $4000\n        include \"dragon_draw.s\"\n",
            )
            .unwrap();
            let r = std::process::Command::new(&vasm)
                .args(["-quiet", "-Fbin", "-o", "seule.bin", "seule.s"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
            let alone = std::fs::read(dir.join("seule.bin")).unwrap();
            assert_eq!(
                &crate::asm::DRAGON_EXAMPLE_CODE[..alone.len()],
                &alone[..],
                "routine relogeable"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
