//! Conversion d'un projet vers une autre machine / un autre mode.
//!
//! La conversion est **non destructive** : elle produit un nouveau projet et
//! un rapport des pertes ([`Conversion::losses`]) que l'interface montre avant
//! confirmation. Le projet d'origine n'est jamais modifié.
//!
//! Étapes, pour chaque sprite :
//! 1. rendu de chaque frame en RGBA + carte d'opacité dans le mode source ;
//! 2. palette cible : palette imposée (palette fixe), palette par rôles
//!    (couleurs les plus représentatives affectées aux entrées peignables),
//!    ou palette libre (couleurs uniques ramenées à la palette physique,
//!    réduites par *median cut* si nécessaire) ;
//! 3. taille : adaptation à la règle de taille (canevas étendu ou rogné en
//!    haut à gauche) ;
//! 4. pixels : couleur cible la plus proche ; transparence traduite dans le
//!    modèle cible (masque, index transparent, alpha) ou perdue ;
//! 5. réparation optionnelle des contraintes de bloc ;
//! 6. validation finale.
//!
//! Le ratio des pixels n'est pas rééchantillonné : une différence est
//! signalée dans les pertes.
//!
//! ## Sprites composés (ADR-055)
//!
//! Les conversions entre modes du C64 qui touchent le mode composé
//! `hw-composite` sont des **remaniements d'index**, pas des rendus :
//!
//! - `hw-multicolor` → `hw-composite` : sans perte ; chaque pixel double est
//!   recopié sur deux pixels haute résolution, le sprite garde une seule
//!   couche multicolore (`layers` absent), les index 1 à 3 gardent leur
//!   sens ;
//! - `hw-hires` → `hw-composite` : sans perte ; une couche haute résolution
//!   de rang 1, l'index 1 devient l'index 4 (couleur propre comprise) ;
//! - `hw-composite` → `hw-multicolor` : la couche multicolore est gardée
//!   telle que le circuit l'affiche ; les couches haute résolution sont
//!   perdues (signalé) ;
//! - `hw-composite` → `hw-hires` : un sprite d'une seule couche haute
//!   résolution est converti sans perte ; sinon tous les pixels affichés
//!   prennent l'unique couleur du sprite (signalé) ;
//! - `hw-composite` → `hw-multicolor` ou `hw-hires`, sprite plus grand que
//!   24×21 (grille × couches, ADR-073) : seule la tuile du coin supérieur
//!   gauche est gardée (rognage signalé, même message que la conversion
//!   générique), les index gardant leur sens comme ci-dessus.
//!
//! Vers `hw-composite` depuis une autre machine ou un autre mode, la taille
//! est ramenée à la grille de tuiles de 24×21 la plus proche qui loge une
//! couche pleine dans le budget de 8 sprites ([`fit_size`] : au plus 8
//! cases, rognage minimal), au lieu de 24×21.
//!
//! Vers un autre mode composé depuis une autre machine, la conversion
//! générique produit une couche multicolore, dont les paires sont ensuite
//! uniformisées ([`crate::compose::repair`], signalé) ; depuis un mode
//! composé vers un mode sans composition, l'image composée est convertie et
//! les couches sont abandonnées (signalé). Entre deux modes composés de
//! techniques différentes (C64 → TMS9918A, par exemple), la conversion
//! générique ramène chaque sprite à la pile par défaut de la cible
//! (signalé).
//!
//! ## Plans superposés du TMS9918A (ADR-056)
//!
//! Entre les modes `hw-sprite` et `hw-composite` du MSX1 et du TI-99/4A
//! (même VDP, mêmes modes), la conversion est aussi un remaniement d'index :
//!
//! - `hw-sprite` → `hw-composite` : sans perte ; le sprite devient un plan
//!   unique d'index 1 (`layers` absent), couleur propre comprise ;
//! - `hw-composite` → `hw-sprite` : un sprite d'un seul plan est converti
//!   sans perte (index du plan → 1, sa couleur devient la couleur du
//!   sprite) ; un sprite de plusieurs plans garde les pixels que le VDP
//!   affiche, tous dans la couleur du plan le plus utilisé (signalé) ;
//! - `hw-composite` d'une machine à l'autre (MSX1 ↔ TI-99/4A) : copie à
//!   l'identique, grilles comprises ;
//! - `hw-composite` → `hw-sprite`, sprite plus grand qu'un sprite matériel
//!   (grille × couches, ADR-074) : seule la tuile du coin supérieur gauche
//!   (16×16 ou 8×8) est gardée, d'après ce que le VDP affiche (budgets
//!   compris), avec la perte « taille W×H → T×T (rognage) ».
//!
//! Vers `msx1/hw-composite` (ou `ti99/hw-composite`) depuis une autre
//! machine ou un autre mode, [`fit_size`] choisit la grille la plus proche
//! dont une couche pleine tient dans les budgets du TMS9918A : 4 tuiles par
//! rangée au plus (4 sprites par ligne) et 32 en tout, en tuiles de 16×16 de
//! préférence (8×8 pour une petite image : 8×8 reste 8×8).
//!
//! ## Plans du mode 2 du V9938 (ADR-057)
//!
//! Entre les modes `hw-sprite-m2` et `hw-composite` des MSX2, MSX2+ et turbo
//! R (mêmes sprites, mêmes codes de couleur) :
//!
//! - `hw-sprite-m2` → `hw-composite` : sans perte ; chaque sprite devient un
//!   plan unique superposé (`layers` absent) ;
//! - `hw-composite` → `hw-sprite-m2` : l'image affichée par le VDP est
//!   gardée, puis, sur chaque ligne, seule la couleur la plus employée (le
//!   plus petit code à égalité) ; les autres pixels deviennent transparents
//!   (signalé) ;
//! - `hw-composite` d'une machine à l'autre : copie à l'identique, grilles
//!   comprises ;
//! - `hw-composite` → `hw-sprite-m2`, sprite plus grand qu'un sprite
//!   matériel (grille × couches, ADR-075) : seule la tuile du coin supérieur
//!   gauche (16×16 ou 8×8) est gardée, d'après ce que le VDP affiche
//!   (budgets compris), avec la perte « taille W×H → T×T (rognage) ».
//!
//! Vers `hw-composite` depuis une autre machine, [`fit_size`] choisit la
//! grille la plus proche dont un plan plein tient dans les budgets du V9938
//! (8 tuiles par rangée, 32 en tout), puis la conversion générique répartit
//! chaque sprite qui a plus d'une couleur sur une ligne d'une tuile en
//! quatre plans combinés par OU de codes 1, 2, 4 et 8, qui représentent les
//! 15 codes sans perte (signalé). Si les tuiles occupées de ces quatre plans
//! dépassent alors les budgets, l'image est rognée à une grille où quatre
//! plans pleins tiennent : 2 cases par rangée et 8 en tout (signalé,
//! « (rognage) »).
//!
//! ## Sprites relatifs du Spectrum Next (ADR-058)
//!
//! Entre les sprites simples et les sprites relatifs de même profondeur
//! (`hw-sprite-8bit` ↔ `hw-composite-8bit`, `hw-sprite-4bit` ↔
//! `hw-composite-4bit`) :
//!
//! - simple → relatifs : sans perte ; chaque sprite 16×16 devient une ancre
//!   seule (`layers` absent) ; en 4 bits, la palette de 16 entrées devient
//!   la tranche 0 et les tranches 1 à 15 viennent de la palette par défaut ;
//! - relatifs → simple : sans perte seulement si chaque sprite est une tuile
//!   16×16 unique d'offset 0, sans problème de décomposition (palette
//!   tronquée à la taille du mode) ; sinon conversion générique.
//!
//! Vers un mode de sprites relatifs depuis une autre machine (ou un autre
//! mode du Next), la conversion générique produit la grille complète des
//! tuiles ; en 4 bits, les couleurs sont réduites à la tranche 0 et toutes
//! les tuiles ont l'offset 0 (signalé ; « Déduire les offsets » et le
//! dialogue « Couches… » permettent ensuite d'employer d'autres tranches).
//!
//! ## Méta-sprites du CPC Plus et du RP6502 (ADR-060)
//!
//! Entre les sprites simples et les méta-sprites de même réglage
//! (`hw-sprite-xN` ↔ `hw-composite-xN` du CPC Plus ; `hw-m5c-Nbpp` ou
//! `hw-m5-Nbpp` ↔ `hw-composite-Nbpp` du RP6502), les index et la palette
//! sont les mêmes :
//!
//! - simple → méta-sprite : sans perte si la taille de chaque sprite est
//!   admise par le mode cible (toujours sur le CPC Plus ; jusqu'à 256 sur le
//!   RP6502) ; le sprite devient la grille complète de ses tuiles (`layers`
//!   absent) ;
//! - méta-sprite → simple : sans perte si chaque sprite a une taille admise
//!   par le mode cible (16×16 sur le CPC Plus, 4 à 64 par pas de 4 en mode 5
//!   personnalisé…) et qu'aucun pixel ne tombe dans une tuile omise ; sinon
//!   conversion générique (rognage signalé).
//!
//! Même règle pour les colonnes attachées de l'Amiga (ADR-061) :
//! `hw-sprite-attached` ↔ `hw-composite` d'`amiga-ocs` (mêmes index 0–15,
//! mêmes registres 17–31) ; le retour vers la paire attachée simple n'est
//! sans perte que pour des sprites de 16 pixels de large. De même sur l'AGA
//! (ADR-063) : `hw-sprite-attached-W` ↔ `hw-composite-W` d'`amiga-aga`, à
//! largeur de colonne `W` égale (même `FMODE`, mêmes index, même banque
//! OSPRM) ; retour sans perte pour des sprites de `W` pixels de large.

use crate::catalog::find_mode;
use crate::context::ColorContext;
use crate::model::{ColorModel, ModeProfile, PaletteRule, SizeRule, SpriteKind, default_palette};
use crate::quantize::{median_cut, unique_colors};
use crate::repair::repair_frame;
use crate::validate::{Report, validate_project};
use sprite_core::tools::transform::{Anchor, resize_canvas};
use sprite_core::{Frame, HwColor, Ink, Palette, Project, Px, Raster, Rgba8, Size, Transparency};
use sprite_i18n::{t, tr};
use std::fmt;

/// Options de conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConversionOptions {
    /// Applique la réparation assistée des contraintes de bloc après
    /// conversion.
    pub repair_blocks: bool,
}

/// Résultat d'une conversion.
#[derive(Debug, Clone)]
pub struct Conversion {
    /// Projet converti.
    pub project: Project,
    /// Pertes et adaptations (dans la langue courante).
    pub losses: Vec<String>,
    /// Validation du projet converti.
    pub report: Report,
}

/// Erreur de conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertError {
    /// Mode source introuvable.
    UnknownSource(String),
    /// Mode cible introuvable ou non éditable.
    BadTarget(String),
    /// Erreur du noyau.
    Core(String),
}

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConvertError::UnknownSource(s) => f.write_str(&tr!("mode source inconnu : {s}")),
            ConvertError::BadTarget(s) => f.write_str(&tr!("mode cible invalide : {s}")),
            ConvertError::Core(s) => f.write_str(&tr!("erreur interne : {s}")),
        }
    }
}

impl std::error::Error for ConvertError {}

impl From<sprite_core::CoreError> for ConvertError {
    fn from(e: sprite_core::CoreError) -> Self {
        ConvertError::Core(e.to_string())
    }
}

/// Image intermédiaire : couleurs et opacité.
struct Rendered {
    rgba: Raster<Rgba8>,
    opaque: Raster<bool>,
}

fn render(frame: &Frame, ctx: &ColorContext, t: Transparency) -> Result<Rendered, ConvertError> {
    let size = frame.size();
    // Mode remplissage (IIGS) : couleur affichée, propagée de gauche à droite.
    let filled = ctx
        .mode
        .fill_mode()
        .then(|| crate::fill::resolved_colors(frame, ctx, t));
    let rgba = Raster::from_fn(size, |p| {
        if let Some(d) = &filled {
            return d[(p.y as u32 * size.width + p.x as u32) as usize].unwrap_or(Rgba8::BLACK);
        }
        frame.pixels.get(p).map_or(Rgba8::BLACK, |v| ctx.rgba(v))
    })?;
    let opaque = Raster::from_fn(size, |p| frame.is_opaque(p, t))?;
    Ok(Rendered { rgba, opaque })
}

/// Taille acceptée par la règle la plus proche de `size`.
pub fn fit_size(rule: SizeRule, size: Size) -> Size {
    match rule {
        SizeRule::Fixed(s) => s,
        SizeRule::OneOf(list) => list
            .iter()
            .copied()
            .filter(|s| s.width >= size.width && s.height >= size.height)
            .min_by_key(|s| s.area())
            .or_else(|| list.iter().copied().max_by_key(|s| s.area()))
            .unwrap_or(size),
        SizeRule::Aligned {
            width_multiple,
            max,
        } => {
            let m = width_multiple.max(1);
            let w = size.width.div_ceil(m) * m;
            Size::new(
                w.min(max.width / m * m).max(m),
                size.height.clamp(1, max.height),
            )
        }
        SizeRule::Any { max } => Size::new(
            size.width.clamp(1, max.width),
            size.height.clamp(1, max.height),
        ),
        SizeRule::Grid { step, min, max } => {
            let s = step.max(1);
            let fit = |d: u32| (d.div_ceil(s) * s).clamp(min, max / s * s);
            Size::new(fit(size.width), fit(size.height))
        }
        SizeRule::TileMultiple {
            tile,
            large_tile,
            max,
            max_tiles,
            max_per_row,
        } => fit_tiles(tile, large_tile, max, (max_tiles, max_per_row), size),
        SizeRule::Cells { cell, max } => {
            let fit = |d: u32, c: u32, m: u32| (d.div_ceil(c) * c).clamp(c, (m / c).max(1) * c);
            let (cw, ch) = (cell.width.max(1), cell.height.max(1));
            Size::new(
                fit(size.width, cw, max.width),
                fit(size.height, ch, max.height),
            )
        }
    }
}

/// Taille d'une grille × couches ([`SizeRule::TileMultiple`]) la plus proche
/// de `size` : `c` colonnes et `l` lignes de tuiles de taille `tile` ou
/// `large_tile`, au plus celles qui couvrent `size` et celles que permet
/// `max`, avec `c·l ≤ max_tiles` et `c ≤ max_per_row` (`limits`) : une couche
/// pleine reste dans le budget de sprites matériels, au total et par ligne.
/// Parmi ces grilles, celle qui couvre le plus de pixels de `size` (rognage
/// minimal), puis la plus petite en surface, puis celle qui a le moins de
/// tuiles. Au moins une tuile.
fn fit_tiles(
    tile: Size,
    large_tile: Option<Size>,
    max: Size,
    limits: (u32, u32),
    size: Size,
) -> Size {
    let (max_tiles, max_per_row) = limits;
    let candidates = |t: Size| {
        let (tw, th) = (t.width.max(1), t.height.max(1));
        let cols = size
            .width
            .div_ceil(tw)
            .clamp(1, (max.width / tw).clamp(1, max_per_row.max(1)));
        let rows = size.height.div_ceil(th).clamp(1, (max.height / th).max(1));
        (1..=cols)
            .flat_map(move |c| (1..=rows).map(move |r| (c, r)))
            .filter(move |&(c, r)| c * r <= max_tiles.max(1))
            .map(move |(c, r)| (Size::new(c * tw, r * th), c * r))
    };
    let covered =
        |s: Size| u64::from(s.width.min(size.width)) * u64::from(s.height.min(size.height));
    candidates(tile)
        .chain(large_tile.into_iter().flat_map(candidates))
        .max_by_key(|&(s, n)| {
            (
                covered(s),
                std::cmp::Reverse(s.area()),
                std::cmp::Reverse(n),
            )
        })
        .map_or(tile, |(s, _)| s)
}

/// V9938, grille × couches répartie en quatre plans OU (ADR-075) : taille à
/// laquelle rogner `sprite` si ses tuiles occupées dépassent les budgets du
/// VDP (`compose.grid-budget`, `compose.grid-line`) ; `None` s'il y tient.
/// La grille retenue ([`fit_tiles`]) admet quatre plans pleins par case :
/// au plus `max_per_row / 4` cases par rangée et `max_tiles / 4` en tout.
fn v9938_or_budget_fit(
    rule: crate::model::CompositionRule,
    size_rule: SizeRule,
    sprite: &sprite_core::Sprite,
) -> Option<Size> {
    let SizeRule::TileMultiple {
        tile,
        large_tile,
        max,
        max_tiles,
        max_per_row,
    } = size_rule
    else {
        return None;
    };
    let stack = crate::compose::effective_stack(rule, sprite);
    let over = crate::compose::grid_diagnostics(
        rule,
        &stack,
        sprite,
        crate::validate::Location::default(),
    )
    .iter()
    .any(|d| d.severity == crate::validate::Severity::Error);
    if !over {
        return None;
    }
    let planes = stack.len().max(1) as u32;
    let fit = fit_tiles(
        tile,
        large_tile,
        max,
        ((max_tiles / planes).max(1), (max_per_row / planes).max(1)),
        sprite.size,
    );
    (fit != sprite.size).then_some(fit)
}

/// Convertit `src` vers `machine`/`mode`.
///
/// # Erreurs
/// Mode source/cible inconnu ou non éditable.
pub fn convert_project(
    src: &Project,
    machine: &str,
    mode: &str,
    options: ConversionOptions,
) -> Result<Conversion, ConvertError> {
    let (_, src_mode) = find_mode(&src.machine, &src.mode)
        .ok_or_else(|| ConvertError::UnknownSource(format!("{}/{}", src.machine, src.mode)))?;
    let (dst_machine, dst_mode) = find_mode(machine, mode)
        .ok_or_else(|| ConvertError::BadTarget(format!("{machine}/{mode}")))?;
    if !dst_mode.support.is_editable() {
        return Err(ConvertError::BadTarget(format!(
            "{} / {} : {}",
            t(dst_machine.name),
            t(dst_mode.name),
            dst_mode.support.label()
        )));
    }
    if let Some(done) = convert_c64_layers(src, src_mode, dst_machine.id, dst_mode)? {
        return Ok(done);
    }
    if let Some(done) = convert_tms_layers(src, src_mode, dst_machine.id, dst_mode)? {
        return Ok(done);
    }
    if let Some(done) = convert_v9938_layers(src, src_mode, dst_machine.id, dst_mode)? {
        return Ok(done);
    }
    if let Some(done) = convert_next_layers(src, src_mode, dst_machine.id, dst_mode)? {
        return Ok(done);
    }
    if let Some(done) = convert_tile_layers(src, src_mode, dst_machine.id, dst_mode) {
        return Ok(done);
    }
    let mut losses = Vec::new();
    let mut out = src.clone();
    out.machine = machine.to_owned();
    out.mode = mode.to_owned();

    // 1. Rendu de toutes les frames, groupées par palette source.
    let mut rendered: Vec<Vec<Vec<Rendered>>> = Vec::new(); // [sprite global][anim][frame]
    let mut palette_samples: Vec<Vec<Rgba8>> = vec![Vec::new(); src.palettes.len()];
    // Lignes de pixels opaques par palette source (palettes par ligne).
    let mut palette_rows: Vec<Vec<Vec<Rgba8>>> = vec![Vec::new(); src.palettes.len()];
    // Couleurs par classe de colonnes (x mod 4) et par palette (mode 640).
    let mut palette_cols: Vec<[Vec<Rgba8>; 4]> = vec![Default::default(); src.palettes.len()];
    for (_, sprite) in src.sprites() {
        let ctx = ColorContext::for_sprite(src_mode, src, sprite);
        let mut anims = Vec::new();
        for anim in &sprite.animations {
            let mut frames = Vec::new();
            for f in &anim.frames {
                let r = render(f, &ctx, src_mode.transparency)?;
                if let Some(cols) = palette_cols.get_mut(sprite.palette) {
                    for p in r.rgba.size().rect().points() {
                        if r.opaque.get(p).unwrap_or(false)
                            && let Some(c) = r.rgba.get(p)
                        {
                            cols[(p.x as usize) % 4].push(c);
                        }
                    }
                }
                if let Some(rows) = palette_rows.get_mut(sprite.palette) {
                    let size = r.rgba.size();
                    for y in 0..size.height as i32 {
                        rows.push(
                            (0..size.width as i32)
                                .map(|x| sprite_core::Point::new(x, y))
                                .filter(|&p| r.opaque.get(p).unwrap_or(false))
                                .filter_map(|p| r.rgba.get(p))
                                .collect(),
                        );
                    }
                }
                if let Some(samples) = palette_samples.get_mut(sprite.palette) {
                    samples.extend(
                        r.rgba
                            .data()
                            .iter()
                            .zip(r.opaque.data())
                            .filter(|(_, o)| **o)
                            .map(|(c, _)| *c),
                    );
                }
                frames.push(r);
            }
            anims.push(frames);
        }
        rendered.push(anims);
    }

    // 2. Palettes cibles.
    out.palettes = palette_samples
        .iter()
        .enumerate()
        .map(|(i, samples)| match (dst_mode.line_palette(), dst_mode.color) {
            // Palettes par ligne : 16 palettes tirées des lignes du dessin.
            (Some(bank), ColorModel::Indexed { max_entries, .. }) => {
                let banks = max_entries / usize::from(bank.max(1));
                let codes = crate::line_palette::build_banks(
                    &palette_rows[i],
                    dst_mode.color.physical(),
                    banks,
                    usize::from(bank),
                );
                losses.push(tr!("palette « {} » : {banks} palettes de {bank} couleurs construites à partir des lignes du dessin",
                    src.palettes[i].name
                ));
                Palette::new(&src.palettes[i].name, codes)
            }
            _ if dst_mode
                .constraints
                .contains(&crate::model::Constraint::Shr640Columns) =>
            {
                losses.push(tr!("palette « {} » : 4 sous-palettes de 4 couleurs construites colonne par colonne (mode 640)",
                    src.palettes[i].name
                ));
                Palette::new(
                    &src.palettes[i].name,
                    crate::profiles::apple2gs::shr640_palette(&palette_cols[i]),
                )
            }
            _ => build_palette(dst_mode, &src.palettes[i].name, samples, &mut losses),
        })
        .collect();
    // Palettes temporaires : outil d'édition jamais exporté, conservées ;
    // arrondies à la profondeur d'un mode direct cible (ailleurs, elles ne
    // sont pas affichées et restent telles quelles pour un retour éventuel).
    for (dst, from) in out.palettes.iter_mut().zip(&src.palettes) {
        dst.scratch = match dst_mode.color {
            ColorModel::Direct {
                r_bits,
                g_bits,
                b_bits,
                alpha,
            } => from
                .scratch
                .iter()
                .map(|&c| crate::context::snap_direct(c, r_bits, g_bits, b_bits, alpha))
                .collect(),
            ColorModel::Indexed { .. } => from.scratch.clone(),
        };
    }

    // 3–4. Sprites.
    let aspect_changed = src_mode.pixel_aspect != dst_mode.pixel_aspect;
    let mut transparency_lost = false;
    let mut recolored = 0usize;
    let mut flattened = 0usize;
    let mut restacked = 0usize;
    let mut pairs_fixed = 0usize;
    let mut or_stacked = 0usize;
    let mut global = 0;
    for sheet in &mut out.sheets {
        for sprite in &mut sheet.sprites {
            let anims = &rendered[global];
            global += 1;
            if dst_mode.composition.is_none() && sprite.layers.take().is_some() {
                flattened += 1;
            } else if src_mode.composition.is_some()
                && src_mode.composition != dst_mode.composition
                && sprite.layers.take().is_some()
            {
                // Couches d'une autre technique : sans objet dans la cible.
                restacked += 1;
            }
            if !matches!(
                dst_mode.color,
                ColorModel::Indexed {
                    rule: PaletteRule::Roles(_),
                    ..
                }
            ) {
                sprite.own_colors.clear();
            } else {
                sprite
                    .own_colors
                    .retain(|_, c| dst_mode.color.physical().contains(*c));
            }
            let target_size = fit_size(dst_mode.size_rule, sprite.size);
            if target_size != sprite.size {
                losses.push(tr!(
                    "sprite « {} » : taille {}×{} → {}×{}{}",
                    sprite.name,
                    sprite.size.width,
                    sprite.size.height,
                    target_size.width,
                    target_size.height,
                    if target_size.width < sprite.size.width
                        || target_size.height < sprite.size.height
                    {
                        t(" (rognage)")
                    } else {
                        ""
                    }
                ));
            }
            let empty = Palette::new("", Vec::new());
            let palette = out.palettes.get(sprite.palette).unwrap_or(&empty).clone();
            let ctx = ColorContext::new(dst_mode, &palette, Some(sprite));
            for (ai, anim) in sprite.animations.iter_mut().enumerate() {
                for (fi, frame) in anim.frames.iter_mut().enumerate() {
                    let r = &anims[ai][fi];
                    let (f, lost, changed) = convert_frame(r, frame, dst_mode, &ctx)?;
                    transparency_lost |= lost;
                    recolored += changed;
                    *frame = if target_size != f.size() {
                        resize_canvas(&f, target_size, Anchor::TopLeft, dst_mode.transparency)?
                    } else {
                        f
                    };
                    if options.repair_blocks
                        && !dst_mode.constraints.is_empty()
                        && let Some(rep) = repair_frame(dst_mode, &ctx, frame)
                    {
                        *frame = rep.frame;
                    }
                    // Mode composé : paires multicolores rendues
                    // représentables (la quantification travaille pixel par
                    // pixel, en pleine résolution).
                    if let Some(rule) = dst_mode.composition.filter(|r| r.index_per_layer()) {
                        let stack = crate::compose::default_stack(rule);
                        if let Some(rep) = crate::compose::repair(rule, &stack, frame) {
                            pairs_fixed += rep.changed;
                            *frame = rep.frame;
                        }
                    }
                }
            }
            sprite.size = target_size;
            // V9938 : un sprite à plusieurs couleurs par ligne est réparti en
            // quatre plans combinés par OU (codes 1, 2, 4, 8), qui
            // représentent tous les codes 1 à 15 sans perte.
            if let Some(rule @ crate::model::CompositionRule::V9938Planes { .. }) =
                dst_mode.composition
            {
                let simple = crate::compose::default_stack(rule);
                let needs = sprite.animations.iter().flat_map(|a| &a.frames).any(|f| {
                    !crate::compose::decompose_frame(rule, &simple, f)
                        .issues
                        .is_empty()
                });
                if needs {
                    sprite.layers = Some(crate::compose::v9938_or_stack());
                    or_stacked += 1;
                    // Grille × couches (ADR-075) : quatre plans peuvent
                    // occuper chaque case ; si les tuiles occupées dépassent
                    // les budgets (32 sprites, 8 par ligne), l'image est
                    // rognée à une grille où quatre plans pleins tiennent
                    // (2 cases par rangée, 8 en tout).
                    if let Some(fit) = v9938_or_budget_fit(rule, dst_mode.size_rule, sprite) {
                        losses.push(tr!(
                            "sprite « {} » : taille {}×{} → {}×{}{}",
                            sprite.name,
                            sprite.size.width,
                            sprite.size.height,
                            fit.width,
                            fit.height,
                            t(" (rognage)")
                        ));
                        for frame in sprite.animations.iter_mut().flat_map(|a| &mut a.frames) {
                            *frame =
                                resize_canvas(frame, fit, Anchor::TopLeft, dst_mode.transparency)?;
                        }
                        sprite.size = fit;
                    }
                }
            }
        }
    }
    // Spectrum Next, sprites relatifs 4 bits : la palette construite (16
    // entrées, tranche 0, voir `build_palette`) est complétée par les
    // tranches 1 à 15 de la palette par défaut ; toutes les tuiles gardent
    // l'offset 0, donc chaque frame reste représentable.
    if next_four_bit_composite(dst_mode) {
        pad_palettes(&mut out, dst_mode);
        losses.push(
            t("sprites relatifs 4 bits : couleurs réduites à la tranche 0 (16 entrées) ; offsets de palette par tuile à choisir ensuite (dialogue « Couches… »)")
                .to_owned(),
        );
    }
    if or_stacked > 0 {
        losses.push(tr!(
            "{or_stacked} sprite(s) répartis en 4 plans combinés par OU (codes 1, 2, 4 et 8) : plus d'une couleur sur certaines lignes"
        ));
    }
    if recolored > 0 {
        losses.push(tr!(
            "{recolored} pixel(s) ont changé de couleur (couleur cible la plus proche)"
        ));
    }
    if flattened > 0 {
        losses.push(tr!(
            "{flattened} sprite(s) composé(s) aplati(s) : le mode cible n'a pas de couches matérielles"
        ));
    }
    if restacked > 0 {
        losses.push(tr!(
            "{restacked} sprite(s) composé(s) ramené(s) à la pile par défaut : la technique de composition du mode cible est différente"
        ));
    }
    if pairs_fixed > 0 {
        losses.push(match dst_mode.composition {
            Some(crate::model::CompositionRule::PriorityOverlay { .. }) => tr!(
                "{pairs_fixed} pixel(s) hors du plan du sprite rendus transparents"
            ),
            _ => tr!(
                "{pairs_fixed} pixel(s) modifiés pour former des paires multicolores (pixels doubles en largeur)"
            ),
        });
    }
    if transparency_lost {
        losses.push(t("le mode cible n'a pas de transparence : les pixels transparents deviennent la couleur 0").into());
    }
    if aspect_changed {
        losses.push(tr!("ratio de pixel différent ({}:{} → {}:{}) : l'image paraîtra déformée, aucun rééchantillonnage n'est appliqué",
            src_mode.pixel_aspect.x, src_mode.pixel_aspect.y, dst_mode.pixel_aspect.x, dst_mode.pixel_aspect.y
        ));
    }
    let report = validate_project(&out);
    Ok(Conversion {
        project: out,
        losses,
        report,
    })
}

/// Conversions entre modes du C64 qui touchent le mode composé (voir la
/// documentation du module) ; `None` pour les autres conversions.
fn convert_c64_layers(
    src: &Project,
    src_mode: &'static ModeProfile,
    machine: &str,
    dst_mode: &'static ModeProfile,
) -> Result<Option<Conversion>, ConvertError> {
    use sprite_core::{LayerKind, LayerStack, Point};
    if src.machine != "c64" || machine != "c64" || src_mode.id == dst_mode.id {
        return Ok(None);
    }
    let composite = |m: &ModeProfile| m.composition.is_some();
    if !composite(src_mode) && !composite(dst_mode) {
        return Ok(None);
    }
    let mut out = src.clone();
    out.machine = machine.to_owned();
    out.mode = dst_mode.id.to_owned();
    let mut losses = Vec::new();
    let defaults = dst_mode.default_palette;
    let code = |pal: &Palette, i: usize| {
        pal.get(i)
            .unwrap_or(HwColor(defaults.get(i).copied().unwrap_or(0)))
    };
    match (src_mode.id, dst_mode.id) {
        ("hw-multicolor" | "hw-hires", "hw-composite") => {
            let multi = src_mode.id == "hw-multicolor";
            for pal in &mut out.palettes {
                let old = pal.clone();
                pal.entries = (0..defaults.len())
                    .map(|i| match (multi, i) {
                        (true, 0..=3) | (false, 0) => code(&old, i),
                        (false, 4) => code(&old, 1),
                        _ => HwColor(defaults[i]),
                    })
                    .collect();
            }
            for sheet in &mut out.sheets {
                for sprite in &mut sheet.sprites {
                    sprite.size = Size::new(24, 21);
                    if !multi {
                        sprite.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
                        sprite.own_colors = std::mem::take(&mut sprite.own_colors)
                            .into_iter()
                            .map(|(k, c)| (if k == 1 { 4 } else { k }, c))
                            .collect();
                    }
                    for anim in &mut sprite.animations {
                        for frame in &mut anim.frames {
                            let old = frame.clone();
                            let pixels = Raster::from_fn(Size::new(24, 21), |p| {
                                let v = if multi {
                                    old.pixels.get(Point::new(p.x / 2, p.y))
                                } else {
                                    old.pixels.get(p)
                                }
                                .unwrap_or(0);
                                match (multi, v) {
                                    (false, 1) => 4,
                                    (false, _) => 0,
                                    (true, v) => v,
                                }
                            })?;
                            frame.pixels = pixels;
                            frame.mask = None;
                        }
                    }
                }
            }
            losses.push(if multi {
                t("conversion sans perte : chaque sprite devient une couche multicolore, ses pixels doubles sont recopiés sur deux pixels haute résolution").to_owned()
            } else {
                t("conversion sans perte : chaque sprite devient une couche haute résolution (index 1 → index 4)").to_owned()
            });
        }
        ("hw-composite", "hw-multicolor" | "hw-hires") => {
            let Some(rule) = src_mode.composition else {
                return Ok(None);
            };
            let multi = dst_mode.id == "hw-multicolor";
            // Palette : index 0 à 3 (multicolore) ; haute résolution : la
            // couleur de la première couche haute résolution du premier
            // sprite qui en a une, à défaut l'index 4.
            let first_slot = src
                .sprites()
                .find_map(|(_, s)| effective_slots(rule, s).first().copied())
                .unwrap_or(1);
            for pal in &mut out.palettes {
                let old = pal.clone();
                pal.entries = if multi {
                    (0..4).map(|i| code(&old, i)).collect()
                } else {
                    vec![code(&old, 0), code(&old, 3 + usize::from(first_slot))]
                };
            }
            let mut dropped = 0usize;
            let mut merged = 0usize;
            let mut fixed = 0usize;
            for sheet in &mut out.sheets {
                for sprite in &mut sheet.sprites {
                    let stack = crate::compose::effective_stack(rule, sprite).into_owned();
                    let slots = effective_slots(rule, sprite);
                    let lossless_hires = !multi && stack.len() == 1 && slots.len() == 1;
                    if multi {
                        dropped += slots.len();
                    } else if !lossless_hires {
                        merged += 1;
                    }
                    let own_slot = slots.first().copied();
                    sprite.own_colors = std::mem::take(&mut sprite.own_colors)
                        .into_iter()
                        .filter_map(|(k, c)| match (multi, own_slot) {
                            (true, _) if k <= 3 => Some((k, c)),
                            (false, Some(s)) if k == 3 + u32::from(s) => Some((1, c)),
                            _ => None,
                        })
                        .collect();
                    sprite.layers = None;
                    let size = Size::new(if multi { 12 } else { 24 }, 21);
                    // Grille × couches (ADR-073) : seule la tuile du coin
                    // supérieur gauche tient dans un sprite simple.
                    if sprite.size != Size::new(24, 21) {
                        losses.push(tr!(
                            "sprite « {} » : taille {}×{} → {}×{}{}",
                            sprite.name,
                            sprite.size.width,
                            sprite.size.height,
                            24,
                            21,
                            t(" (rognage)")
                        ));
                    }
                    sprite.size = size;
                    for anim in &mut sprite.animations {
                        for frame in &mut anim.frames {
                            let d = crate::compose::decompose_frame(rule, &stack, frame);
                            if !d.issues.is_empty() {
                                fixed += 1;
                            }
                            let shown = crate::compose::hardware_indices(&d, frame, |_| true);
                            let mc = d.layers.iter().find(|l| l.kind == LayerKind::C64Multicolor);
                            let pixels = Raster::from_fn(size, |p| {
                                if multi {
                                    mc.and_then(|l| l.frame.pixels.get(p)).unwrap_or(0)
                                } else {
                                    Px::from(shown.get(p).unwrap_or(0) != 0)
                                }
                            })?;
                            frame.pixels = pixels;
                            frame.mask = None;
                        }
                    }
                }
            }
            if dropped > 0 {
                losses.push(tr!(
                    "{dropped} couche(s) haute résolution perdue(s) : le mode multicolore n'a qu'un sprite par objet"
                ));
            }
            if merged > 0 {
                losses.push(tr!(
                    "{merged} sprite(s) de plusieurs couches réduit(s) à une seule couleur (haute résolution : une couleur propre par sprite)"
                ));
            }
            if fixed > 0 {
                losses.push(tr!(
                    "{fixed} frame(s) non représentables converties d'après l'aperçu matériel"
                ));
            }
            if losses.is_empty() {
                losses.push(t("conversion sans perte").to_owned());
            }
        }
        _ => return Ok(None),
    }
    // Scènes : le mode multicolore compte en pixels doubles (écran de 160
    // pixels de large), le mode composé en pixels haute résolution.
    let factor = |m: &ModeProfile| if m.id == "hw-multicolor" { 2 } else { 1 };
    let (from, to) = (factor(src_mode), factor(dst_mode));
    if from != to {
        for scene in &mut out.scenes {
            scene.size.width = scene.size.width * from / to;
            for pl in &mut scene.placements {
                pl.at.x = pl.at.x * from as i32 / to as i32;
            }
        }
    }
    let report = validate_project(&out);
    Ok(Some(Conversion {
        project: out,
        losses,
        report,
    }))
}

/// Rangs des couches haute résolution d'un sprite d'un mode composé C64,
/// dans l'ordre de la pile.
fn effective_slots(rule: crate::model::CompositionRule, sprite: &sprite_core::Sprite) -> Vec<u8> {
    crate::compose::effective_stack(rule, sprite)
        .layers
        .iter()
        .filter_map(|l| match l.kind {
            sprite_core::LayerKind::C64Hires { slot } => Some(slot),
            sprite_core::LayerKind::C64Multicolor
            | sprite_core::LayerKind::TmsPlane { .. }
            | sprite_core::LayerKind::V9938Plane { .. }
            | sprite_core::LayerKind::NextAnchor { .. }
            | sprite_core::LayerKind::NextRelative { .. }
            | sprite_core::LayerKind::Tile { .. } => None,
        })
        .collect()
}

/// Vrai pour les machines dotées du VDP TMS9918A/9928A (mêmes modes de
/// sprites matériels).
fn is_tms_machine(machine: &str) -> bool {
    matches!(machine, "msx1" | "ti99" | "coleco-adam")
}

/// Conversions entre modes du TMS9918A (MSX1, TI-99/4A, Coleco ADAM) qui touchent le mode
/// composé (voir la documentation du module) ; `None` pour les autres
/// conversions.
fn convert_tms_layers(
    src: &Project,
    src_mode: &'static ModeProfile,
    machine: &str,
    dst_mode: &'static ModeProfile,
) -> Result<Option<Conversion>, ConvertError> {
    use std::collections::BTreeMap;
    // Seuls les modes de sprites matériels sont concernés : le Graphic II
    // logiciel (Coleco ADAM) suit la conversion générale.
    if !is_tms_machine(&src.machine)
        || !is_tms_machine(machine)
        || src_mode.kind != SpriteKind::Hardware
        || dst_mode.kind != SpriteKind::Hardware
        || (src_mode.composition.is_none() && dst_mode.composition.is_none())
    {
        return Ok(None);
    }
    let mut out = src.clone();
    out.machine = machine.to_owned();
    out.mode = dst_mode.id.to_owned();
    let mut losses = Vec::new();
    let defaults = dst_mode.default_palette;
    let code = |pal: &Palette, i: usize| {
        pal.get(i)
            .unwrap_or(HwColor(defaults.get(i).copied().unwrap_or(0)))
    };
    match (src_mode.composition, dst_mode.composition) {
        // Même mode composé d'une machine à l'autre : même VDP.
        (Some(_), Some(_)) => {
            losses.push(t("conversion sans perte : même VDP TMS9918A, mêmes plans").to_owned());
        }
        // hw-sprite → hw-composite : index 1 = plan 1.
        (None, Some(_)) => {
            for pal in &mut out.palettes {
                let old = pal.clone();
                pal.entries = (0..defaults.len())
                    .map(|i| {
                        if i < 2 {
                            code(&old, i)
                        } else {
                            HwColor(defaults[i])
                        }
                    })
                    .collect();
            }
            for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
                sprite.layers = None;
            }
            losses.push(
                t("conversion sans perte : chaque sprite devient un plan unique (index 1)")
                    .to_owned(),
            );
        }
        // hw-composite → hw-sprite : pixels affichés, couleur d'un plan.
        (Some(rule), None) => {
            // Plan retenu pour chaque sprite (dans l'ordre de `src.sprites`) :
            // le plan affiché qui a le plus de pixels, le plus en avant en
            // cas d'égalité.
            let mut chosen: Vec<(u8, HwColor)> = Vec::new();
            let mut merged = 0usize;
            let mut fixed = 0usize;
            for (_, sprite) in src.sprites() {
                let stack = crate::compose::effective_stack(rule, sprite);
                let ctx = ColorContext::for_sprite(src_mode, src, sprite);
                let mut count: BTreeMap<usize, usize> = BTreeMap::new();
                // Grille × couches (ADR-074) : seule la tuile (0, 0) est
                // gardée ; les plans sont comptés sur elle.
                let kept = tms_kept_area(rule, sprite.size);
                for frame in sprite.animations.iter().flat_map(|a| &a.frames) {
                    let d = crate::compose::decompose_sprite_frame(rule, &stack, sprite, frame);
                    if !d.issues.is_empty() {
                        fixed += 1;
                    }
                    for lp in d.layers.iter().filter(|l| l.displayed) {
                        *count.entry(lp.rank).or_default() += kept
                            .points()
                            .filter(|&p| lp.frame.pixels.get(p).unwrap_or(0) != 0)
                            .count();
                    }
                }
                let best = (0..stack.len())
                    .max_by_key(|r| (count.get(r).copied().unwrap_or(0), std::cmp::Reverse(*r)))
                    .unwrap_or(0);
                let slot = match stack.layers.get(best).map(|l| l.kind) {
                    Some(sprite_core::LayerKind::TmsPlane { slot }) => slot,
                    _ => 1,
                };
                if stack.len() > 1 {
                    merged += 1;
                }
                let effective = ctx
                    .codes
                    .get(usize::from(slot))
                    .copied()
                    .unwrap_or(HwColor(0));
                chosen.push((slot, effective));
            }
            let first_slot = chosen.first().map_or(1, |c| c.0);
            let mut cropped: Vec<String> = Vec::new();
            for pal in &mut out.palettes {
                let old = pal.clone();
                pal.entries = vec![code(&old, 0), code(&old, usize::from(first_slot))];
            }
            let mut k = 0;
            for sheet in &mut out.sheets {
                for sprite in &mut sheet.sprites {
                    let (_, effective) = chosen.get(k).copied().unwrap_or((1, HwColor(0)));
                    k += 1;
                    let stack = crate::compose::effective_stack(rule, sprite).into_owned();
                    let entry = out
                        .palettes
                        .get(sprite.palette)
                        .and_then(|p| p.get(1))
                        .unwrap_or(HwColor(0));
                    sprite.own_colors = if effective != entry {
                        BTreeMap::from([(1, effective)])
                    } else {
                        BTreeMap::new()
                    };
                    let original = sprite.clone();
                    let kept = tms_kept_area(rule, sprite.size);
                    if kept.size() != sprite.size {
                        cropped.push(tr!(
                            "sprite « {} » : taille {}×{} → {}×{}{}",
                            sprite.name,
                            sprite.size.width,
                            sprite.size.height,
                            kept.width,
                            kept.height,
                            t(" (rognage)")
                        ));
                    }
                    sprite.layers = None;
                    sprite.size = kept.size();
                    for frame in sprite.animations.iter_mut().flat_map(|a| &mut a.frames) {
                        let d =
                            crate::compose::decompose_sprite_frame(rule, &stack, &original, frame);
                        let shown = crate::compose::hardware_indices(&d, frame, |_| true);
                        frame.pixels = Raster::from_fn(kept.size(), |p| {
                            Px::from(shown.get(p).unwrap_or(0) != 0)
                        })?;
                        frame.mask = None;
                    }
                }
            }
            losses.append(&mut cropped);
            if merged > 0 {
                losses.push(tr!(
                    "{merged} sprite(s) de plusieurs plans réduit(s) à une seule couleur (celle du plan le plus utilisé) : un sprite simple n'a qu'une couleur"
                ));
            }
            if fixed > 0 {
                losses.push(tr!(
                    "{fixed} frame(s) non représentables converties d'après l'aperçu matériel"
                ));
            }
            if losses.is_empty() {
                losses.push(t("conversion sans perte").to_owned());
            }
        }
        (None, None) => return Ok(None),
    }
    let report = validate_project(&out);
    Ok(Some(Conversion {
        project: out,
        losses,
        report,
    }))
}

/// Zone gardée d'un sprite composé du TMS9918A ou du V9938 converti en
/// sprite simple : toute l'image (8×8 ou 16×16), ou la tuile du coin
/// supérieur gauche d'une grille × couches (ADR-074, ADR-075 : un sprite
/// simple n'a qu'un sprite matériel).
fn tms_kept_area(rule: crate::model::CompositionRule, size: Size) -> sprite_core::Rect {
    let tile = rule.grid_tile(size).unwrap_or(size);
    sprite_core::Rect::new(
        0,
        0,
        tile.width.min(size.width),
        tile.height.min(size.height),
    )
}

/// Vrai pour les machines dotées du VDP V9938 ou V9958 (mêmes sprites du
/// mode 2, mêmes modes `hw-sprite-m2` et `hw-composite`).
fn is_v9938_machine(machine: &str) -> bool {
    matches!(machine, "msx2" | "msx2plus" | "msx-turbo-r")
}

/// Conversions entre les modes `hw-sprite-m2` et `hw-composite` des MSX2,
/// MSX2+ et turbo R (voir la documentation du module) ; `None` pour les
/// autres conversions.
fn convert_v9938_layers(
    src: &Project,
    src_mode: &'static ModeProfile,
    machine: &str,
    dst_mode: &'static ModeProfile,
) -> Result<Option<Conversion>, ConvertError> {
    let sprite_modes = ["hw-sprite-m2", "hw-composite"];
    if !is_v9938_machine(&src.machine)
        || !is_v9938_machine(machine)
        || !sprite_modes.contains(&src_mode.id)
        || !sprite_modes.contains(&dst_mode.id)
        || (src_mode.composition.is_none() && dst_mode.composition.is_none())
    {
        return Ok(None);
    }
    let mut out = src.clone();
    out.machine = machine.to_owned();
    out.mode = dst_mode.id.to_owned();
    let mut losses = Vec::new();
    match (src_mode.composition, dst_mode.composition) {
        // hw-sprite-m2 → hw-composite : un plan superposé (pile par défaut),
        // mêmes codes ; même mode composé d'une machine à l'autre.
        (None, Some(_)) => {
            for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
                sprite.layers = None;
            }
            losses.push(
                t("conversion sans perte : chaque sprite devient un plan unique (une couleur par ligne)")
                    .to_owned(),
            );
        }
        (Some(_), Some(_)) => {
            losses.push(t("conversion sans perte : mêmes sprites du mode 2").to_owned());
        }
        // hw-composite → hw-sprite-m2 : image affichée par le VDP, puis une
        // couleur par ligne (la plus employée, le plus petit code à égalité).
        (Some(rule), None) => {
            let (mut merged, mut dropped) = (0usize, 0usize);
            let mut cropped: Vec<String> = Vec::new();
            for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
                let stack = crate::compose::effective_stack(rule, sprite).into_owned();
                if sprite.layers.take().is_some() {
                    merged += 1;
                }
                // Grille × couches (ADR-075) : un sprite simple n'a qu'un
                // sprite matériel, seule la tuile (0, 0) est gardée.
                let original = sprite.clone();
                let kept = tms_kept_area(rule, sprite.size);
                if kept.size() != sprite.size {
                    cropped.push(tr!(
                        "sprite « {} » : taille {}×{} → {}×{}{}",
                        sprite.name,
                        sprite.size.width,
                        sprite.size.height,
                        kept.width,
                        kept.height,
                        t(" (rognage)")
                    ));
                }
                sprite.size = kept.size();
                for frame in sprite.animations.iter_mut().flat_map(|a| &mut a.frames) {
                    let d = crate::compose::decompose_sprite_frame(rule, &stack, &original, frame);
                    let full = crate::compose::hardware_indices(&d, frame, |_| true);
                    let shown = Raster::from_fn(kept.size(), |p| full.get(p).unwrap_or(0))?;
                    let source =
                        Raster::from_fn(kept.size(), |p| frame.pixels.get(p).unwrap_or(0))?;
                    let size = kept.size();
                    let mut pixels = shown.clone();
                    for y in 0..size.height as i32 {
                        let mut counts = [0usize; 16];
                        for x in 0..size.width as i32 {
                            let v = shown.get(sprite_core::Point::new(x, y)).unwrap_or(0);
                            if (1..16).contains(&v) {
                                counts[v as usize] += 1;
                            }
                        }
                        let keep = (1..16usize)
                            .filter(|&v| counts[v] > 0)
                            .max_by_key(|&v| (counts[v], std::cmp::Reverse(v)));
                        for x in 0..size.width as i32 {
                            let p = sprite_core::Point::new(x, y);
                            let v = shown.get(p).unwrap_or(0);
                            if v != 0 && Some(v as usize) != keep {
                                pixels.set(p, 0);
                            }
                        }
                    }
                    dropped += source
                        .data()
                        .iter()
                        .zip(pixels.data())
                        .filter(|(a, b)| a != b)
                        .count();
                    frame.pixels = pixels;
                    frame.mask = None;
                }
            }
            losses.append(&mut cropped);
            if merged > 0 {
                losses.push(tr!(
                    "{merged} sprite(s) composé(s) ramené(s) à un seul plan : un sprite simple du mode 2 n'a qu'une couleur par ligne"
                ));
            }
            if dropped > 0 {
                losses.push(tr!(
                    "{dropped} pixel(s) modifiés : image affichée par le VDP, puis la couleur la plus employée de chaque ligne"
                ));
            }
            if losses.is_empty() {
                losses.push(t("conversion sans perte").to_owned());
            }
        }
        (None, None) => return Ok(None),
    }
    let report = validate_project(&out);
    Ok(Some(Conversion {
        project: out,
        losses,
        report,
    }))
}

/// Vrai pour le mode des sprites relatifs 4 bits du Spectrum Next.
fn next_four_bit_composite(mode: &ModeProfile) -> bool {
    matches!(
        mode.composition,
        Some(crate::model::CompositionRule::NextRelative { four_bit: true, .. })
    )
}

/// Complète chaque palette du projet jusqu'à la taille de la palette par
/// défaut du mode, avec les entrées de celle-ci (entrées existantes gardées).
fn pad_palettes(project: &mut Project, mode: &ModeProfile) {
    for pal in &mut project.palettes {
        let have = pal.entries.len();
        pal.entries
            .extend(mode.default_palette.iter().skip(have).map(|&c| HwColor(c)));
    }
}

/// Vrai pour le Spectrum Next.
fn is_next_machine(machine: &str) -> bool {
    machine == "spectrum-next"
}

/// Conversions entre sprites simples et sprites relatifs du Spectrum Next
/// (voir la documentation du module) ; `None` pour les autres conversions.
fn convert_next_layers(
    src: &Project,
    src_mode: &'static ModeProfile,
    machine: &str,
    dst_mode: &'static ModeProfile,
) -> Result<Option<Conversion>, ConvertError> {
    let pairs = [
        ("hw-sprite-8bit", "hw-composite-8bit"),
        ("hw-sprite-4bit", "hw-composite-4bit"),
    ];
    if !is_next_machine(&src.machine) || !is_next_machine(machine) {
        return Ok(None);
    }
    let mut out = src.clone();
    out.mode = dst_mode.id.to_owned();
    let mut losses = Vec::new();
    if pairs.contains(&(src_mode.id, dst_mode.id)) {
        // Sprite simple → sprites relatifs : une ancre par sprite 16×16, mêmes
        // index ; en 4 bits, la palette de 16 entrées devient la tranche 0.
        for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
            sprite.layers = None;
        }
        pad_palettes(&mut out, dst_mode);
        losses.push(
            t("conversion sans perte : chaque sprite devient une ancre seule (tranche de palette 0)")
                .to_owned(),
        );
    } else if pairs.contains(&(dst_mode.id, src_mode.id)) {
        // Sprites relatifs → sprite simple : possible sans perte si chaque
        // sprite est une tuile 16×16 d'offset 0 et sans problème.
        let Some(rule) = src_mode.composition else {
            return Ok(None);
        };
        let simple = src.sprites().all(|(_, sprite)| {
            let stack = crate::compose::effective_stack(rule, sprite);
            sprite.size == Size::new(16, 16)
                && crate::compose::next_tiles(&stack)
                    .iter()
                    .all(|&(c, r, o)| (c, r, o) == (0, 0, 0))
                && sprite.animations.iter().flat_map(|a| &a.frames).all(|f| {
                    crate::compose::decompose_frame(rule, &stack, f)
                        .issues
                        .is_empty()
                })
        });
        if !simple {
            return Ok(None);
        }
        let max = match dst_mode.color {
            ColorModel::Indexed { max_entries, .. } => max_entries,
            ColorModel::Direct { .. } => usize::MAX,
        };
        for pal in &mut out.palettes {
            pal.entries.truncate(max);
        }
        for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
            sprite.layers = None;
        }
        losses.push(t("conversion sans perte : sprites d'une seule tuile 16×16").to_owned());
    } else {
        return Ok(None);
    }
    let report = validate_project(&out);
    Ok(Some(Conversion {
        project: out,
        losses,
        report,
    }))
}

/// Conversions entre sprites simples et méta-sprites du CPC Plus et du
/// RP6502 (voir la documentation du module) ; `None` pour les autres
/// conversions ou quand la conversion n'est pas sans perte (la conversion
/// générique s'applique alors).
fn convert_tile_layers(
    src: &Project,
    src_mode: &'static ModeProfile,
    machine: &str,
    dst_mode: &'static ModeProfile,
) -> Option<Conversion> {
    use crate::model::CompositionRule;
    if src.machine != machine || src_mode.id == dst_mode.id {
        return None;
    }
    // Mode simple équivalent d'un mode de méta-sprites.
    let simple_of = |m: &ModeProfile| match m.composition {
        Some(CompositionRule::Tiles { target }) => Some(target.simple_mode().1),
        _ => None,
    };
    let rp6502_standard = |m: &ModeProfile, composite: &ModeProfile| {
        machine == "rp6502"
            && crate::profiles::rp6502::bits_per_pixel(m.id)
                == crate::profiles::rp6502::bits_per_pixel(composite.id)
    };
    let (to_tiles, rule) = match (simple_of(src_mode), simple_of(dst_mode)) {
        (None, Some(simple)) if simple == src_mode.id || rp6502_standard(src_mode, dst_mode) => {
            (true, dst_mode.composition?)
        }
        (Some(simple), None) if simple == dst_mode.id || rp6502_standard(dst_mode, src_mode) => {
            (false, src_mode.composition?)
        }
        _ => return None,
    };
    let lossless = src.sprites().all(|(_, sprite)| {
        dst_mode.size_rule.accepts(sprite.size)
            && (to_tiles || {
                let stack = crate::compose::effective_stack(rule, sprite);
                sprite.animations.iter().flat_map(|a| &a.frames).all(|f| {
                    crate::compose::decompose_frame(rule, &stack, f)
                        .issues
                        .is_empty()
                })
            })
    });
    if !lossless {
        return None;
    }
    let mut out = src.clone();
    out.mode = dst_mode.id.to_owned();
    for sprite in out.sheets.iter_mut().flat_map(|s| &mut s.sprites) {
        sprite.layers = None;
    }
    let losses = vec![if to_tiles {
        t("conversion sans perte : chaque sprite devient la grille complète de ses tuiles")
            .to_owned()
    } else {
        t("conversion sans perte : mêmes index, mêmes couleurs, tailles admises par le mode simple")
            .to_owned()
    }];
    let report = validate_project(&out);
    Some(Conversion {
        project: out,
        losses,
        report,
    })
}

fn build_palette(
    mode: &ModeProfile,
    name: &str,
    samples: &[Rgba8],
    losses: &mut Vec<String>,
) -> Palette {
    match mode.color {
        ColorModel::Direct { .. } => match mode.ham() {
            // Registres de base HAM : réduction des couleurs du dessin ; les
            // autres couleurs s'obtiendront par modification d'une
            // composante (approximation dans convert_frame).
            Some(ham) => {
                let physical = mode.color.physical();
                let uniq = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                let codes =
                    crate::quantize::free_palette(physical, ham.base_entries(), None, &uniq);
                if codes.is_empty() {
                    return default_palette(mode);
                }
                Palette::new(name, codes)
            }
            // SCREEN 10/11 : 16 couleurs de palette tirées du dessin ; les
            // autres pixels seront des couleurs YJK (approximate_yae).
            None if mode
                .constraints
                .contains(&crate::model::Constraint::YjkPalette) =>
            {
                let physical = crate::yae::PALETTE_PHYSICAL;
                let uniq = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                let codes = crate::quantize::free_palette(physical, 16, None, &uniq);
                if codes.is_empty() {
                    return default_palette(mode);
                }
                Palette::new(name, codes)
            }
            None => Palette::new(name, Vec::new()),
        },
        ColorModel::Indexed {
            physical,
            max_entries,
            rule,
        } => match rule {
            PaletteRule::Fixed(_) => default_palette(mode),
            PaletteRule::Roles(roles) => {
                let mut pal = default_palette(mode);
                let paintable: Vec<usize> = roles
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| **r != crate::model::SlotRole::Transparent)
                    .map(|(i, _)| i)
                    .collect();
                let uniq = unique_colors(samples.iter().copied());
                let reduced = median_cut(&uniq, paintable.len());
                if uniq.len() > paintable.len() {
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs réduites à {}",
                        uniq.len(),
                        paintable.len()
                    ));
                }
                for (slot, c) in paintable.iter().zip(reduced) {
                    pal.entries[*slot] = physical.nearest(c);
                }
                pal.name = name.to_owned();
                pal
            }
            PaletteRule::NickFixBias => {
                // Entrées 0 à 7 libres (réduction des couleurs du dessin),
                // entrées 8 à 15 : bloc FIXBIAS de la palette par défaut.
                let mut pal = default_palette(mode);
                let uniq = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                if uniq.len() > 8 {
                    losses.push(tr!("palette « {name} » : {} couleurs réduites à 8 (entrées 8 à 15 : bloc FIXBIAS par défaut)",
                        uniq.len()
                    ));
                }
                for (slot, c) in median_cut(&uniq, 8).into_iter().enumerate() {
                    if let Some(e) = pal.entries.get_mut(slot) {
                        *e = physical.nearest(c);
                    }
                }
                pal.name = name.to_owned();
                pal
            }
            PaletteRule::BackgroundAndSet(sets) => {
                // CGA 320×200 : fond et jeu fixe les plus proches du dessin.
                let uniq = unique_colors(samples.iter().copied());
                if uniq.len() > max_entries {
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs réduites à {max_entries} (fond + jeu imposé)",
                        uniq.len()
                    ));
                }
                let codes = crate::quantize::background_and_set_palette(physical, sets, &uniq);
                if codes.is_empty() {
                    return default_palette(mode);
                }
                Palette::new(name, codes)
            }
            PaletteRule::SharedThenFixed { shared, fixed } => {
                // TED multicolore : registres communs ($FF15, $FF16) = les
                // couleurs les plus fréquentes du dessin ; la partie imposée
                // suit.
                let uniq = unique_colors(samples.iter().copied());
                let defaults: Vec<HwColor> =
                    mode.default_palette.iter().map(|&c| HwColor(c)).collect();
                Palette::new(
                    name,
                    crate::quantize::shared_then_fixed_palette(
                        physical, shared, fixed, &defaults, &uniq,
                    ),
                )
            }
            PaletteRule::Slots(slots) => {
                // Registres communs aux couleurs possibles propres (Hector
                // HR) : meilleure combinaison d'un code par registre.
                let uniq = unique_colors(samples.iter().copied());
                let distinct = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                let defaults: Vec<HwColor> =
                    mode.default_palette.iter().map(|&c| HwColor(c)).collect();
                let codes = crate::quantize::slots_palette(physical, slots, &defaults, &uniq);
                // Couleurs (ramenées à la palette physique) sans registre
                // exact : trop de couleurs, ou deux demi-teintes.
                let kept: Vec<Option<sprite_core::Rgba8>> =
                    codes.iter().map(|&c| physical.to_rgba(c)).collect();
                let missing = distinct
                    .iter()
                    .filter(|(c, _)| !kept.contains(&Some(*c)))
                    .count();
                if missing > 0 && slots.windows(2).all(|w| w[0] == w[1]) {
                    // Registres équivalents (Atari 8 bits, GRAPHICS 7 et 15).
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs pour {} registres communs à l'écran ; {missing} couleur(s) remplacée(s) par la plus proche",
                        distinct.len(),
                        slots.len()
                    ));
                } else if missing > 0 {
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs pour {} registres communs à l'écran (demi-teinte sur le registre 2 seulement) ; {missing} couleur(s) remplacée(s) par la plus proche",
                        distinct.len(),
                        slots.len()
                    ));
                }
                Palette::new(name, codes)
            }
            PaletteRule::Gtia(g) => {
                // Atari 8 bits : registres libres choisis ensemble, entrée
                // calculée par le GTIA refaite (OU de la paire multicolore,
                // teinte du fond de GRAPHICS 8).
                let uniq = unique_colors(samples.iter().copied());
                let distinct = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                let defaults: Vec<HwColor> =
                    mode.default_palette.iter().map(|&c| HwColor(c)).collect();
                let codes = crate::quantize::gtia_palette(physical, g, &defaults, &uniq);
                let kept: Vec<Option<sprite_core::Rgba8>> =
                    codes.iter().map(|&c| physical.to_rgba(c)).collect();
                let missing = distinct
                    .iter()
                    .filter(|(c, _)| !kept.contains(&Some(*c)))
                    .count();
                if missing > 0 {
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs pour une palette du GTIA ({}) ; {missing} couleur(s) remplacée(s) par la plus proche",
                        distinct.len(),
                        g.describe()
                    ));
                }
                Palette::new(name, codes)
            }
            PaletteRule::HalfBrite => {
                // 32 registres libres, puis leurs demi-teintes (calculées
                // par Denise). La conversion ne cherche pas à obtenir des
                // couleurs sombres par les demi-teintes : elle choisit les
                // 32 registres comme une palette libre.
                let uniq = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                if uniq.len() > 32 {
                    losses.push(tr!("palette « {name} » : {} couleurs réduites à 32 registres (+ 32 demi-teintes)",
                        uniq.len()
                    ));
                }
                let codes = crate::quantize::half_brite_palette(physical, &uniq);
                Palette::new(name, codes)
            }
            PaletteRule::Free => {
                let uniq = unique_colors(
                    samples
                        .iter()
                        .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
                );
                // Entrée transparente réservée (ex. code 0 des sprites MSX2).
                let transparent = match mode.transparency {
                    sprite_core::Transparency::Index(t) => Some((
                        t as usize,
                        mode.default_palette
                            .get(t as usize)
                            .map_or(HwColor(0), |&c| HwColor(c)),
                    )),
                    // Remplissage (IIGS) : l'entrée 0 n'est jamais affichée
                    // (index 0 = répéter le point de gauche) ; réservée.
                    _ if mode.fill_mode() => Some((
                        0,
                        mode.default_palette
                            .first()
                            .map_or(HwColor(0), |&c| HwColor(c)),
                    )),
                    _ => None,
                };
                // Sprites relatifs 4 bits du Next : la conversion générique
                // remplit la tranche 0 (16 entrées) ; les autres tranches
                // viennent de la palette par défaut (`pad_palettes`).
                let max_entries = if next_four_bit_composite(mode) {
                    16
                } else {
                    max_entries
                };
                let room = max_entries - usize::from(transparent.is_some());
                if uniq.len() > room {
                    losses.push(tr!(
                        "palette « {name} » : {} couleurs réduites à {room}",
                        uniq.len()
                    ));
                }
                let codes =
                    crate::quantize::free_palette(physical, max_entries, transparent, &uniq);
                if codes.len() <= usize::from(transparent.is_some()) {
                    return default_palette(mode);
                }
                Palette::new(name, codes)
            }
        },
    }
}

/// Retourne `(frame, transparence perdue, pixels recolorés)`.
fn convert_frame(
    r: &Rendered,
    original: &Frame,
    mode: &ModeProfile,
    ctx: &ColorContext,
) -> Result<(Frame, bool, usize), ConvertError> {
    let size = r.rgba.size();
    let mut f = Frame::new(size, 0)?;
    f.duration_ms = original.duration_ms;
    f.events = original.events.clone();
    let mut lost = false;
    let mut changed = 0;
    for p in size.rect().points() {
        let c = r.rgba.get(p).unwrap_or(Rgba8::BLACK);
        let opaque = r.opaque.get(p).unwrap_or(true);
        // Couleur directe : arrondi à la grille du mode (ou couleur de la
        // palette égale, en SCREEN 10/11) ; indexé : entrée la plus proche
        // (en remplissage, hors de l'index 0, qui répète le point de gauche).
        let v: Px = if mode.fill_mode() {
            crate::fill::quantize_explicit(ctx, c)
        } else {
            ctx.quantize(c)
        };
        if opaque {
            if ctx.rgba(v).to_rgb24() != c.to_rgb24() {
                changed += 1;
            }
            f.paint(p, Ink::Color(v), mode.transparency);
        } else {
            match mode.transparency {
                Transparency::None => {
                    lost = true;
                    f.paint(p, Ink::Color(0), mode.transparency);
                }
                t => {
                    f.pixels.set(p, v);
                    f.paint(p, Ink::Erase, t);
                }
            }
        }
    }
    if let Some(ham) = mode.ham() {
        changed += approximate_ham(&mut f, r, mode, ctx, ham);
    }
    if mode
        .constraints
        .contains(&crate::model::Constraint::YjkPalette)
    {
        changed += approximate_yae(&mut f, r, mode, ctx);
    }
    if let Some(bank) = mode.line_palette() {
        changed += approximate_lines(&mut f, r, mode, ctx, bank);
    }
    if mode
        .constraints
        .contains(&crate::model::Constraint::Shr640Columns)
    {
        // Mode 640 : chaque point dans la sous-palette de sa colonne.
        let t = mode.transparency;
        for p in f.size().rect().points() {
            if !f.is_opaque(p, t) {
                continue;
            }
            let source = r.rgba.get(p).unwrap_or(Rgba8::BLACK);
            let old = f.pixels.get(p).unwrap_or(0);
            let q = crate::repair::shr640_nearest(ctx, source, p.x as u32);
            if q != old {
                // Compté s'il avait la couleur d'origine et la perd (une autre
                // entrée de même couleur ne change rien à l'affichage).
                if ctx.rgba(old).to_rgb24() == source.to_rgb24()
                    && ctx.rgba(q).to_rgb24() != source.to_rgb24()
                {
                    changed += 1;
                }
                f.paint(p, Ink::Color(q), t);
            }
        }
    }
    Ok((f, lost, changed))
}

/// Palettes par ligne : chaque ligne prend la palette la plus fidèle aux
/// couleurs d'origine, ses pixels la couleur la plus proche de cette
/// palette ; retourne le nombre de pixels qui s'écartent **en plus** de la
/// couleur d'origine.
fn approximate_lines(
    f: &mut Frame,
    r: &Rendered,
    mode: &ModeProfile,
    ctx: &ColorContext,
    bank: u8,
) -> usize {
    use crate::line_palette::{best_bank, nearest_in_bank};
    let t = mode.transparency;
    let size = f.size();
    let mut extra = 0;
    for y in 0..size.height as i32 {
        let points: Vec<sprite_core::Point> = (0..size.width as i32)
            .map(|x| sprite_core::Point::new(x, y))
            .filter(|&p| f.is_opaque(p, t))
            .collect();
        let source: Vec<Rgba8> = points
            .iter()
            .map(|&p| r.rgba.get(p).unwrap_or(Rgba8::BLACK))
            .collect();
        let Some((b, _)) = best_bank(&source, &ctx.colors, bank) else {
            continue;
        };
        for (&p, &c) in points.iter().zip(&source) {
            let old = f.pixels.get(p).unwrap_or(0);
            if let Some((q, _)) = nearest_in_bank(c, &ctx.colors, b, bank)
                && q != old
            {
                // Pixel déjà compté s'il différait de la source.
                if ctx.rgba(old).to_rgb24() == c.to_rgb24()
                    && ctx.rgba(q).to_rgb24() != c.to_rgb24()
                {
                    extra += 1;
                }
                f.paint(p, Ink::Color(q), t);
            }
        }
    }
    extra
}

/// Approximation SCREEN 10/11 des groupes non conformes d'une frame
/// convertie (voir [`crate::yae::approximate_group`]) ; retourne le nombre
/// de pixels opaques qui s'écartent **en plus** de la couleur d'origine.
fn approximate_yae(f: &mut Frame, r: &Rendered, mode: &ModeProfile, ctx: &ColorContext) -> usize {
    let t = mode.transparency;
    let palette = ctx.direct_palette();
    let size = f.size();
    let mut extra = 0;
    for y in 0..size.height as i32 {
        for gx in (0..size.width as i32).step_by(4) {
            let points: Vec<sprite_core::Point> = (gx..(gx + 4).min(size.width as i32))
                .map(|x| sprite_core::Point::new(x, y))
                .collect();
            let colours: Vec<Option<Rgba8>> = points
                .iter()
                .map(|&p| {
                    f.is_opaque(p, t)
                        .then(|| Rgba8::from_u32(f.pixels.get(p).unwrap_or(0)))
                })
                .collect();
            let fixed = crate::yae::approximate_group(&colours, &palette);
            for ((&p, old), new) in points.iter().zip(&colours).zip(&fixed) {
                if let (Some(old), Some(new)) = (old, new)
                    && old.to_rgb24() != new.to_rgb24()
                {
                    let source = r.rgba.get(p).unwrap_or(Rgba8::BLACK);
                    // Pixel déjà compté s'il différait de la source.
                    if old.to_rgb24() == source.to_rgb24() {
                        extra += 1;
                    }
                    f.paint(p, Ink::Color(new.to_u32()), t);
                }
            }
        }
    }
    extra
}

/// Approximation Hold-And-Modify de toutes les lignes d'une frame convertie
/// (voir [`crate::ham::approximate_row`]) ; retourne le nombre de pixels
/// opaques qui s'écartent **en plus** de la couleur d'origine.
fn approximate_ham(
    f: &mut Frame,
    r: &Rendered,
    mode: &ModeProfile,
    ctx: &ColorContext,
    ham: crate::ham::HamMode,
) -> usize {
    use crate::ham::{approximate_frame_row, base_codes, rgba_of};
    let base = base_codes(ham, &ctx.base);
    let mut extra = 0;
    for y in 0..f.size().height as i32 {
        for (p, old, _) in approximate_frame_row(ham, f, y, mode.transparency, &base) {
            // Pixel déjà compté s'il avait changé à l'arrondi des composantes.
            let source = r.rgba.get(p).unwrap_or(Rgba8::BLACK);
            if rgba_of(ham, old).to_rgb24() == source.to_rgb24() {
                extra += 1;
            }
        }
    }
    extra
}

#[cfg(test)]
mod tests {

    #[test]
    fn grid_rule_fit_and_accept() {
        let g = SizeRule::Grid {
            step: 4,
            min: 4,
            max: 64,
        };
        assert!(g.accepts(Size::new(4, 64)));
        assert!(!g.accepts(Size::new(6, 8)));
        assert!(!g.accepts(Size::new(0, 8)));
        assert_eq!(g.describe(), "largeur et hauteur de 4 à 64 par pas de 4");
        assert_eq!(fit_size(g, Size::new(10, 3)), Size::new(12, 4));
        assert_eq!(fit_size(g, Size::new(100, 70)), Size::new(64, 64));
    }

    #[test]
    fn tile_multiple_fit_keeps_a_full_layer_in_the_budget() {
        let g = SizeRule::TileMultiple {
            tile: Size::new(24, 21),
            large_tile: None,
            max: Size::new(192, 168),
            max_tiles: 8,
            max_per_row: 8,
        };
        assert_eq!(fit_size(g, Size::new(24, 21)), Size::new(24, 21));
        assert_eq!(fit_size(g, Size::new(16, 16)), Size::new(24, 21));
        assert_eq!(fit_size(g, Size::new(40, 40)), Size::new(48, 42));
        // 64×64 : 3×4 = 12 cases > 8 ; 2×4 (48×64 couverts) bat 3×2 (64×42).
        assert_eq!(fit_size(g, Size::new(64, 64)), Size::new(48, 84));
        // Très large : 8 colonnes sur une ligne.
        assert_eq!(fit_size(g, Size::new(320, 10)), Size::new(192, 21));
        let s = fit_size(g, Size::new(320, 200));
        assert!(g.accepts(s));
        assert!((s.width / 24) * (s.height / 21) <= 8, "{s:?}");
    }
    use super::*;
    use sprite_core::{Point, SpriteRef};

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn rgba_project() -> Project {
        let (_, mode) = find_mode("pc-modern", "rgba32").unwrap();
        let mut p = Project::new(
            "t",
            "pc-modern",
            "rgba32",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        let f = p.frame_mut(fr()).unwrap();
        for y in 0..16 {
            for x in 0..16 {
                let c = if x < 8 {
                    Rgba8::rgb(250, 10, 10)
                } else {
                    Rgba8::rgb(10, 10, 240)
                };
                f.pixels.set(Point::new(x, y), c.to_u32());
            }
        }
        f.pixels.set(Point::new(0, 0), Rgba8::TRANSPARENT.to_u32());
        p
    }

    /// Dégradé de 32×16 couleurs (bien plus que 16 registres).
    fn gradient_project() -> Project {
        let mut p = rgba_project();
        p.sheets[0].sprites[0].size = Size::new(32, 16);
        let mut f = Frame::new(Size::new(32, 16), 0).unwrap();
        for pt in Size::new(32, 16).rect().points() {
            let c = Rgba8::rgb((pt.x * 8) as u8, (pt.y * 16) as u8, (255 - pt.x * 4) as u8);
            f.pixels.set(pt, c.to_u32());
        }
        f.pixels.set(Point::new(5, 3), Rgba8::TRANSPARENT.to_u32());
        *p.frame_mut(fr()).unwrap() = f;
        p
    }

    #[test]
    fn conversion_to_plus4_modes_with_repair_is_compliant() {
        for mode in ["sw-hires", "sw-multicolor"] {
            // Sans réparation, le dégradé dépasse 2 couleurs par cellule.
            let plain = convert_project(
                &gradient_project(),
                "plus4",
                mode,
                ConversionOptions::default(),
            )
            .unwrap();
            assert!(plain.report.has_errors(), "{mode}");
            let c = convert_project(
                &gradient_project(),
                "plus4",
                mode,
                ConversionOptions {
                    repair_blocks: true,
                },
            )
            .unwrap();
            assert!(
                !c.report.has_errors(),
                "{mode} : {:?}",
                c.report.diagnostics
            );
            let pal = &c.project.palettes[0];
            if mode == "sw-multicolor" {
                assert_eq!(pal.entries.len(), 123);
                // Registres communs : couleurs du dessin, distinctes.
                assert_ne!(pal.entries[0], pal.entries[1]);
            } else {
                assert_eq!(pal.entries.len(), 121);
            }
        }
        // D'une machine rétro à l'autre : Spectrum (attributs 8×8) vers la
        // haute résolution du TED, et retour vers le Spectrum.
        let zx = convert_project(
            &gradient_project(),
            "zx-spectrum",
            "sw-attr8x8",
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        let ted = convert_project(
            &zx.project,
            "plus4",
            "sw-hires",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!ted.report.has_errors(), "{:?}", ted.report.diagnostics);
        let mc = convert_project(
            &ted.project,
            "plus4",
            "sw-multicolor",
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        assert!(!mc.report.has_errors(), "{:?}", mc.report.diagnostics);
        let back = convert_project(
            &mc.project,
            "c64",
            "hw-multicolor",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors(), "{:?}", back.report.diagnostics);
    }

    #[test]
    fn conversion_to_cga_modes_is_compliant() {
        for mode in ["sw-160x100", "sw-320x200"] {
            let c = convert_project(
                &gradient_project(),
                "pc-cga",
                mode,
                ConversionOptions::default(),
            )
            .unwrap();
            assert!(
                !c.report.has_errors(),
                "{mode} : {:?}",
                c.report.diagnostics
            );
            let f = c.project.frame(fr()).unwrap();
            assert!(!f.is_opaque(Point::new(5, 3), Transparency::Mask), "{mode}");
        }
        // Retour vers le VGA : la palette CGA devient une palette libre.
        let c = convert_project(
            &gradient_project(),
            "pc-cga",
            "sw-320x200",
            ConversionOptions::default(),
        )
        .unwrap();
        let back = convert_project(
            &c.project,
            "pc-vga",
            "sw-mode13h",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors());
    }

    #[test]
    fn conversion_to_ega_modes_is_compliant() {
        for mode in ["sw-mode0dh", "sw-mode10h"] {
            let c = convert_project(
                &gradient_project(),
                "pc-ega",
                mode,
                ConversionOptions::default(),
            )
            .unwrap();
            assert!(
                !c.report.has_errors(),
                "{mode} : {:?}",
                c.report.diagnostics
            );
            assert_eq!(c.project.palettes[0].len(), 16, "{mode}");
            let f = c.project.frame(fr()).unwrap();
            assert!(!f.is_opaque(Point::new(5, 3), Transparency::Mask), "{mode}");
        }
        // 10h vers 0Dh : les seize couleurs libres (parmi 64) sont ramenées
        // à la palette RGBI imposée du 0Dh.
        let c = convert_project(
            &gradient_project(),
            "pc-ega",
            "sw-mode10h",
            ConversionOptions::default(),
        )
        .unwrap();
        let back = convert_project(
            &c.project,
            "pc-ega",
            "sw-mode0dh",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors());
        let codes: Vec<u32> = back.project.palettes[0]
            .entries
            .iter()
            .map(|c| c.0)
            .collect();
        assert_eq!(codes, (0..16).collect::<Vec<u32>>());
    }

    #[test]
    fn conversion_to_tandy_is_compliant() {
        // Les deux modes de toute la famille, palette RGBI libre.
        for mode in ["sw-160x200", "sw-320x200"] {
            let c = convert_project(
                &gradient_project(),
                "tandy-1000",
                mode,
                ConversionOptions::default(),
            )
            .unwrap();
            assert!(
                !c.report.has_errors(),
                "{mode} : {:?}",
                c.report.diagnostics
            );
            assert!(c.project.palettes[0].entries.iter().all(|e| e.0 < 16));
            // Entre modes Tandy : mêmes règles de couleur, rien à perdre.
            let other = convert_project(
                &c.project,
                "tandy-1000",
                "sw-640x200",
                ConversionOptions::default(),
            )
            .unwrap();
            assert!(!other.report.has_errors());
            assert_eq!(other.project.palettes[0], c.project.palettes[0]);
        }
        let c = convert_project(
            &gradient_project(),
            "tandy-1000",
            "sw-640x200",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert!(c.project.palettes[0].len() <= 16);
        assert!(c.project.palettes[0].entries.iter().all(|e| e.0 < 16));
        let f = c.project.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(5, 3), Transparency::Mask));
        // Retour vers le 10h de l'EGA : les codes RGBI restent exprimables.
        let back = convert_project(
            &c.project,
            "pc-ega",
            "sw-mode10h",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors());
    }

    #[test]
    fn gradient_to_ham6_is_compliant() {
        let c = convert_project(
            &gradient_project(),
            "amiga-ocs",
            "sw-ham6",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert_eq!(c.project.palettes[0].len(), 16);
        let f = c.project.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(5, 3), Transparency::Mask));
        // HAM conserve bien plus de 16 couleurs distinctes.
        let mut colours: Vec<u32> = f.pixels.data().to_vec();
        colours.sort_unstable();
        colours.dedup();
        assert!(colours.len() > 64, "{} couleurs", colours.len());
    }

    #[test]
    fn gradient_to_ham8_is_compliant() {
        let c = convert_project(
            &gradient_project(),
            "amiga-aga",
            "sw-ham8",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert!(c.project.palettes[0].len() <= 64);
        let f = c.project.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(5, 3), Transparency::Mask));
        let mut colours: Vec<u32> = f.pixels.data().to_vec();
        colours.sort_unstable();
        colours.dedup();
        assert!(colours.len() > 256, "{} couleurs", colours.len());
    }

    #[test]
    fn gradient_to_ehb_has_half_brite_palette() {
        let c = convert_project(
            &gradient_project(),
            "amiga-ocs",
            "sw-ehb",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        let pal = &c.project.palettes[0];
        assert_eq!(pal.len(), 64);
        for i in 0..32 {
            assert_eq!(
                pal.entries[i + 32].0,
                crate::profiles::amiga::half_brite(pal.entries[i].0)
            );
        }
    }

    #[test]
    fn rgba_to_spectrum_keeps_transparency_and_validates() {
        let c = convert_project(
            &rgba_project(),
            "zx-spectrum",
            "sw-attr8x8",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        let f = c.project.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(0, 0), Transparency::Mask));
        assert!(f.is_opaque(Point::new(1, 0), Transparency::Mask));
        // rouge → index 10 (rouge brillant), bleu → 9 (bleu brillant)
        assert_eq!(f.pixels.get(Point::new(1, 0)), Some(10));
        assert_eq!(f.pixels.get(Point::new(9, 0)), Some(9));
    }

    #[test]
    fn rgba_to_iigs_640_respects_column_subpalettes() {
        let c = convert_project(
            &rgba_project(),
            "apple2gs",
            "sw-shr640",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert!(c.losses.iter().any(|l| l.contains("colonne par colonne")));
    }

    #[test]
    fn rgba_to_iigs_fill_never_uses_index_0() {
        // L'index 0 signifie « répéter le point de gauche » : la conversion
        // ne l'emploie pas et réserve l'entrée 0 de la palette.
        let c = convert_project(
            &rgba_project(),
            "apple2gs",
            "sw-shr320-fill",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        let f = c.project.frame(fr()).unwrap();
        assert!(
            f.size()
                .rect()
                .points()
                .filter(|&p| f.is_opaque(p, Transparency::Mask))
                .all(|p| f.pixels.get(p) != Some(0))
        );
    }

    #[test]
    fn rgba_to_iigs_line_palettes_is_compliant() {
        // 16 palettes construites à partir des lignes ; une par ligne.
        let c = convert_project(
            &rgba_project(),
            "apple2gs",
            "sw-shr320-scb",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert_eq!(c.project.palettes[0].entries.len(), 256);
        assert!(c.losses.iter().any(|l| l.contains("16 palettes")));
    }

    #[test]
    fn rgba_to_screen_10_11_is_compliant() {
        // Palette de 16 couleurs tirée de l'image, groupes approchés.
        let c = convert_project(
            &rgba_project(),
            "msx2plus",
            "sw-yae",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report.diagnostics);
        assert!(!c.project.palettes[0].entries.is_empty());
        let f = c.project.frame(fr()).unwrap();
        assert!(!f.is_opaque(Point::new(0, 0), Transparency::Mask));
    }

    #[test]
    fn rgba_to_c64_resizes_and_maps_transparency() {
        let c = convert_project(
            &rgba_project(),
            "c64",
            "hw-hires",
            ConversionOptions::default(),
        )
        .unwrap();
        let f = c.project.frame(fr()).unwrap();
        assert_eq!(f.size(), Size::new(24, 21));
        assert_eq!(f.pixels.get(Point::new(0, 0)), Some(0));
        assert!(c.losses.iter().any(|l| l.contains("taille")));
        assert!(c.losses.iter().any(|l| l.contains("réduites")));
    }

    #[test]
    fn scratch_palette_survives_conversion_rounded_to_the_target() {
        let mut src = rgba_project();
        src.palettes[0].scratch = vec![Rgba8::new(13, 130, 250, 7)];
        let c = convert_project(&src, "pc-modern", "rgb565", ConversionOptions::default()).unwrap();
        let expected = crate::context::snap_direct(Rgba8::new(13, 130, 250, 7), 5, 6, 5, false);
        assert_eq!(c.project.palettes[0].scratch, vec![expected]);
        let c = convert_project(&src, "cpc", "sw-mode0", ConversionOptions::default()).unwrap();
        assert_eq!(c.project.palettes[0].scratch, src.palettes[0].scratch);
    }

    #[test]
    fn rgba_to_enterprise_16_keeps_a_fixbias_block() {
        // Palette libre 0–7, entrées 8–15 = bloc FIXBIAS : le projet converti
        // doit être conforme (pas de palette.fixbias).
        let c = convert_project(
            &rgba_project(),
            "enterprise",
            "sw-pixel16",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(
            !c.report
                .diagnostics
                .iter()
                .any(|d| d.code == "palette.fixbias"),
            "{:?}",
            c.report.diagnostics
        );
        let codes: Vec<u32> = c.project.palettes[0].entries.iter().map(|e| e.0).collect();
        assert_eq!(codes.len(), 16);
        assert!(crate::profiles::enterprise::fixbias(&codes).is_some());
    }

    #[test]
    fn cpc_to_rgba_roundtrip_is_lossless() {
        let (_, mode) = find_mode("cpc", "sw-mode0").unwrap();
        let mut p = Project::new(
            "t",
            "cpc",
            "sw-mode0",
            default_palette(mode),
            Size::new(8, 4),
            3,
        )
        .unwrap();
        p.frame_mut(fr())
            .unwrap()
            .paint(Point::new(1, 1), Ink::Color(5), Transparency::Mask);
        let to_rgba =
            convert_project(&p, "pc-modern", "rgba32", ConversionOptions::default()).unwrap();
        assert!(!to_rgba.report.has_errors());
        assert!(
            to_rgba
                .losses
                .iter()
                .all(|l| !l.contains("changé de couleur"))
        );
        let back = convert_project(
            &to_rgba.project,
            "cpc",
            "sw-mode0",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors());
        let ctx_a = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let ctx_b =
            ColorContext::for_sprite(mode, &back.project, &back.project.sheets[0].sprites[0]);
        let fa = p.frame(fr()).unwrap();
        let fb = back.project.frame(fr()).unwrap();
        for pt in fa.size().rect().points() {
            assert_eq!(
                ctx_a.rgba(fa.pixels.get(pt).unwrap()),
                ctx_b.rgba(fb.pixels.get(pt).unwrap())
            );
        }
    }

    #[test]
    fn repair_option_fixes_clash() {
        let mut p = rgba_project();
        let f = p.frame_mut(fr()).unwrap();
        f.pixels
            .set(Point::new(3, 3), Rgba8::rgb(0, 250, 0).to_u32());
        f.pixels
            .set(Point::new(4, 3), Rgba8::rgb(10, 10, 240).to_u32());
        let plain = convert_project(
            &p,
            "zx-spectrum",
            "sw-attr8x8",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(plain.report.has_errors());
        let fixed = convert_project(
            &p,
            "zx-spectrum",
            "sw-attr8x8",
            ConversionOptions {
                repair_blocks: true,
            },
        )
        .unwrap();
        assert!(!fixed.report.has_errors(), "{:?}", fixed.report.diagnostics);
    }

    fn tms_project(machine: &str, mode_id: &str) -> Project {
        let (_, mode) = find_mode(machine, mode_id).unwrap();
        Project::new(
            "t",
            machine,
            mode_id,
            default_palette(mode),
            mode.default_size,
            0,
        )
        .unwrap()
    }

    #[test]
    fn v9938_sprite_to_composite_is_lossless_and_back() {
        use sprite_core::Point;
        let mut p = tms_project("msx2", "hw-sprite-m2");
        let f = p.frame_mut(fr()).unwrap();
        f.pixels.set(Point::new(0, 0), 5);
        f.pixels.set(Point::new(3, 0), 5);
        f.pixels.set(Point::new(1, 2), 9);
        let c =
            convert_project(&p, "msx2plus", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert_eq!(c.project.palettes, p.palettes);
        assert_eq!(c.project.sheets[0].sprites[0].layers, None);
        assert_eq!(c.project.frame(fr()).unwrap(), p.frame(fr()).unwrap());
        // Retour : sans perte pour un plan unique.
        let back = convert_project(
            &c.project,
            "msx2",
            "hw-sprite-m2",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!back.report.has_errors(), "{:?}", back.report);
        assert_eq!(back.project.frame(fr()).unwrap(), p.frame(fr()).unwrap());
        // Sprite de quatre plans en OU : image affichée, puis une couleur par
        // ligne (la plus employée).
        let mut q = c.project.clone();
        q.sheets[0].sprites[0].layers = Some(crate::compose::v9938_or_stack());
        let f = q.frame_mut(fr()).unwrap();
        f.pixels.set(Point::new(5, 0), 7);
        let flat =
            convert_project(&q, "msx2", "hw-sprite-m2", ConversionOptions::default()).unwrap();
        assert!(!flat.report.has_errors(), "{:?}", flat.report);
        let g = flat.project.frame(fr()).unwrap();
        assert_eq!(g.pixels.get(Point::new(0, 0)), Some(5));
        assert_eq!(g.pixels.get(Point::new(5, 0)), Some(0));
        assert_eq!(flat.project.sheets[0].sprites[0].layers, None);
        assert!(
            flat.losses.iter().any(|l| l.contains("1 pixel(s)")),
            "{:?}",
            flat.losses
        );
    }

    #[test]
    fn generic_conversion_to_v9938_composite_uses_or_planes_when_needed() {
        use sprite_core::Point;
        // Sprite CPC mode 0 à 4 couleurs sur une ligne : réparti en quatre
        // plans en OU (codes 1, 2, 4, 8), sans perte de couleurs par ligne.
        let mut p = tms_project("cpc", "sw-mode0");
        let f = p.frame_mut(fr()).unwrap();
        for x in 0..4 {
            f.pixels.set(Point::new(2 * x, 0), x as u32 + 1);
            f.pixels.set(Point::new(2 * x + 1, 0), x as u32 + 1);
        }
        let c = convert_project(&p, "msx2", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert_eq!(
            c.project.sheets[0].sprites[0].layers,
            Some(crate::compose::v9938_or_stack())
        );
        assert!(c.losses.iter().any(|l| l.contains("OU")), "{:?}", c.losses);
    }

    /// Grille × couches du V9938 (ADR-075) : taille ajustée dans les
    /// budgets d'un plan plein (8 tuiles par rangée, 32 en tout).
    #[test]
    fn v9938_tile_multiple_fit_keeps_eight_tiles_per_row() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            let g = mode.size_rule;
            assert_eq!(fit_size(g, Size::new(16, 16)), Size::new(16, 16));
            assert_eq!(fit_size(g, Size::new(8, 8)), Size::new(8, 8));
            // 40×40 : 5×5 tuiles de 8×8 tiennent (5 par rangée, 25 en tout).
            assert_eq!(fit_size(g, Size::new(40, 40)), Size::new(40, 40));
            assert_eq!(fit_size(g, Size::new(320, 10)), Size::new(128, 16));
            for big in [Size::new(320, 230), Size::new(100, 90), Size::new(256, 212)] {
                let s = fit_size(g, big);
                assert!(g.accepts(s), "{s:?}");
                let t = mode.composition.unwrap().grid_tile(s).unwrap();
                assert!(s.width / t.width <= 8, "{s:?}");
                assert!((s.width / t.width) * (s.height / t.height) <= 32, "{s:?}");
            }
        }
    }

    /// Conversion générique vers `hw-composite` du V9938 : un sprite à deux
    /// couleurs par ligne de tuile reçoit les quatre plans en OU, puis est
    /// rogné à une grille où quatre plans pleins tiennent dans les budgets.
    #[test]
    fn rgba_to_v9938_composite_gives_a_grid_within_the_budgets() {
        let mut p = rgba_project();
        let size = Size::new(40, 40);
        p.sheets[0].sprites[0].size = size;
        let mut f = Frame::new(size, 0).unwrap();
        for pt in size.rect().points() {
            let c = if pt.x < 20 {
                Rgba8::rgb(250, 10, 10)
            } else {
                Rgba8::rgb(10, 10, 240)
            };
            f.pixels.set(pt, c.to_u32());
        }
        *p.frame_mut(fr()).unwrap() = f;
        for machine in ["msx2", "msx-turbo-r"] {
            let c =
                convert_project(&p, machine, "hw-composite", ConversionOptions::default()).unwrap();
            let s = &c.project.sheets[0].sprites[0];
            assert!(!c.report.has_errors(), "{machine} : {:?}", c.report);
            assert_eq!(s.layers, Some(crate::compose::v9938_or_stack()));
            assert_eq!(s.size, Size::new(32, 48), "{:?}", c.losses);
            assert!(
                c.losses
                    .iter()
                    .any(|l| l.contains("40×40 → 32×48 (rognage)")),
                "{:?}",
                c.losses
            );
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            let rows = crate::compose::channels_per_row(mode, s);
            assert!(rows.iter().all(|&n| n <= 8), "{rows:?}");
            assert!(crate::compose::channels(mode, s) <= 32);
        }
        // Une seule couleur par ligne de tuile : un plan, pas de rognage.
        let mut q = rgba_project();
        let size = Size::new(48, 32);
        q.sheets[0].sprites[0].size = size;
        let mut f = Frame::new(size, 0).unwrap();
        for pt in size.rect().points() {
            let c = if pt.x < 16 {
                Rgba8::rgb(250, 10, 10)
            } else {
                Rgba8::rgb(10, 10, 240)
            };
            f.pixels.set(pt, c.to_u32());
        }
        *q.frame_mut(fr()).unwrap() = f;
        let c = convert_project(&q, "msx2", "hw-composite", ConversionOptions::default()).unwrap();
        let s = &c.project.sheets[0].sprites[0];
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert_eq!((s.size, s.layers.clone()), (size, None));
    }

    #[test]
    fn v9938_grid_composite_to_sprite_crops_the_first_tile() {
        use sprite_core::{LayerKind, LayerStack, Point, V9938Combine};
        let mut p = tms_project("msx2", "hw-composite");
        let size = Size::new(32, 32);
        p.sheets[0].sprites[0].size = size;
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::Overlay,
            },
            LayerKind::V9938Plane {
                slot: 2,
                combine: V9938Combine::Overlay,
            },
        ]));
        let mut f = Frame::new(size, 0).unwrap();
        f.pixels.set(Point::new(3, 2), 5);
        f.pixels.set(Point::new(4, 2), 5);
        f.pixels.set(Point::new(5, 2), 9);
        f.pixels.set(Point::new(30, 30), 7);
        *p.frame_mut(fr()).unwrap() = f;
        assert!(!validate_project(&p).has_errors());
        let c =
            convert_project(&p, "msx2plus", "hw-sprite-m2", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert!(
            c.losses
                .iter()
                .any(|l| l.contains("32×32 → 16×16 (rognage)")),
            "{:?}",
            c.losses
        );
        let g = c.project.frame(fr()).unwrap();
        assert_eq!(g.size(), Size::new(16, 16));
        // Une couleur par ligne : la plus employée (5) est gardée.
        assert_eq!(g.pixels.get(Point::new(3, 2)), Some(5));
        assert_eq!(g.pixels.get(Point::new(5, 2)), Some(0));
        // Composé → composé : la grille est conservée telle quelle.
        let t = convert_project(
            &p,
            "msx-turbo-r",
            "hw-composite",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(t.project.sheets, p.sheets);
    }

    #[test]
    fn next_sprite_to_relative_sprites_is_lossless_and_back() {
        use sprite_core::Point;
        for (simple, composite, entries) in [
            ("hw-sprite-4bit", "hw-composite-4bit", 16),
            ("hw-sprite-8bit", "hw-composite-8bit", 256),
        ] {
            let mut p = tms_project("spectrum-next", simple);
            let f = p.frame_mut(fr()).unwrap();
            f.pixels.set(Point::new(0, 0), 5);
            f.pixels.set(Point::new(15, 15), 9);
            let c = convert_project(&p, "spectrum-next", composite, ConversionOptions::default())
                .unwrap();
            assert!(!c.report.has_errors(), "{composite}: {:?}", c.report);
            assert_eq!(c.project.palettes[0].entries.len(), 256);
            assert_eq!(
                &c.project.palettes[0].entries[..entries],
                &p.palettes[0].entries[..]
            );
            assert_eq!(c.project.sheets[0].sprites[0].layers, None);
            assert_eq!(c.project.frame(fr()).unwrap(), p.frame(fr()).unwrap());
            let back = convert_project(
                &c.project,
                "spectrum-next",
                simple,
                ConversionOptions::default(),
            )
            .unwrap();
            assert_eq!(back.project, p, "{simple}");
        }
    }

    #[test]
    fn relative_sprites_of_several_tiles_and_other_machines_use_the_generic_path() {
        use sprite_core::Point;
        // C64 haute résolution → sprites relatifs 4 bits : tranche 0, offsets 0.
        let mut p = tms_project("c64", "hw-hires");
        p.frame_mut(fr()).unwrap().pixels.set(Point::new(0, 0), 1);
        let c = convert_project(
            &p,
            "spectrum-next",
            "hw-composite-4bit",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert_eq!(c.project.palettes[0].entries.len(), 256);
        assert!(
            c.losses.iter().any(|l| l.contains("tranche 0")),
            "{:?}",
            c.losses
        );
        let s = &c.project.sheets[0].sprites[0];
        let stack = crate::compose::effective_stack(
            crate::model::CompositionRule::NextRelative {
                four_bit: true,
                max_sprites: 128,
            },
            s,
        );
        assert!(crate::compose::next_tiles(&stack).iter().all(|t| t.2 == 0));
        // Groupe de 4 tuiles → sprite simple 16×16 : pas de raccourci sans
        // perte (conversion générique, couches abandonnées).
        let mut q = tms_project("spectrum-next", "hw-composite-4bit");
        q.frame_mut(fr()).unwrap().pixels.set(Point::new(20, 20), 5);
        let flat = convert_project(
            &q,
            "spectrum-next",
            "hw-sprite-4bit",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(flat.project.sheets[0].sprites[0].layers, None);
        assert_eq!(flat.project.sheets[0].sprites[0].size, Size::new(16, 16));
        assert!(!flat.losses.is_empty());
    }

    #[test]
    fn tms_sprite_to_composite_is_lossless_and_back() {
        use sprite_core::Point;
        let mut p = tms_project("msx1", "hw-sprite");
        p.sheets[0].sprites[0].own_colors.insert(1, HwColor(6));
        let f = p.frame_mut(fr()).unwrap();
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(15, 15), 1);
        let c = convert_project(&p, "msx1", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let q = &c.project;
        assert_eq!(q.palettes[0].entries.len(), 33);
        assert_eq!(&q.palettes[0].entries[..2], &p.palettes[0].entries[..]);
        assert_eq!(q.sheets[0].sprites[0].layers, None);
        assert_eq!(q.frame(fr()).unwrap(), p.frame(fr()).unwrap());
        let back = convert_project(q, "msx1", "hw-sprite", ConversionOptions::default()).unwrap();
        assert_eq!(back.project, p);
        // Vers le TI-99/4A, même VDP : copie à l'identique.
        let ti = convert_project(q, "ti99", "hw-composite", ConversionOptions::default()).unwrap();
        assert_eq!(ti.project.machine, "ti99");
        assert_eq!(ti.project.sheets, q.sheets);
        assert_eq!(ti.project.palettes, q.palettes);
    }

    #[test]
    fn tms_composite_to_sprite_keeps_the_most_used_plane_colour() {
        use sprite_core::{LayerKind, LayerStack, Point};
        let mut p = tms_project("ti99", "hw-composite");
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 2 },
        ]));
        let f = p.frame_mut(fr()).unwrap();
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(1, 0), 2);
        f.pixels.set(Point::new(2, 0), 2);
        let c = convert_project(&p, "msx1", "hw-sprite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        assert!(
            c.losses
                .iter()
                .any(|l| l.contains("1 sprite(s) de plusieurs plans")),
            "{:?}",
            c.losses
        );
        let q = &c.project;
        // Plan 2 (deux pixels) retenu : sa couleur devient celle du sprite.
        assert_eq!(q.palettes[0].entries, vec![HwColor(0), HwColor(8)]);
        let g = q.frame(fr()).unwrap();
        for x in 0..3 {
            assert_eq!(g.pixels.get(Point::new(x, 0)), Some(1));
        }
        assert!(q.sheets[0].sprites[0].own_colors.is_empty());
    }

    #[test]
    fn composite_layers_of_another_technique_are_dropped() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = c64_project("hw-composite");
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        let c = convert_project(&p, "msx1", "hw-composite", ConversionOptions::default()).unwrap();
        assert_eq!(c.project.sheets[0].sprites[0].layers, None);
        assert!(
            c.losses.iter().any(|l| l.contains("pile par défaut")),
            "{:?}",
            c.losses
        );
        assert!(!c.report.has_errors(), "{:?}", c.report);
    }

    fn c64_project(mode_id: &str) -> Project {
        let (_, mode) = find_mode("c64", mode_id).unwrap();
        Project::new(
            "t",
            "c64",
            mode_id,
            default_palette(mode),
            mode.default_size,
            0,
        )
        .unwrap()
    }

    #[test]
    fn c64_multicolor_to_composite_is_lossless_and_back() {
        let mut p = c64_project("hw-multicolor");
        p.sheets[0].sprites[0].own_colors.insert(2, HwColor(7));
        let f = p.frame_mut(fr()).unwrap();
        f.pixels.set(sprite_core::Point::new(0, 0), 1);
        f.pixels.set(sprite_core::Point::new(5, 3), 2);
        f.pixels.set(sprite_core::Point::new(11, 20), 3);
        let mut sc = sprite_core::Scene::new("s", Size::new(160, 200));
        sc.placements.push(sprite_core::Placement {
            sprite: 1,
            anim: 0,
            frame: 0,
            at: sprite_core::Point::new(10, 5),
            combine: false,
        });
        p.scenes.push(sc);
        let c = convert_project(&p, "c64", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let q = &c.project;
        let g = q.frame(fr()).unwrap();
        assert_eq!(g.size(), Size::new(24, 21));
        assert_eq!(g.pixels.get(sprite_core::Point::new(10, 3)), Some(2));
        assert_eq!(g.pixels.get(sprite_core::Point::new(11, 3)), Some(2));
        assert_eq!(q.sheets[0].sprites[0].layers, None);
        assert_eq!(q.palettes[0].entries.len(), 11);
        assert_eq!(&q.palettes[0].entries[..4], &p.palettes[0].entries[..]);
        assert_eq!(q.scenes[0].size.width, 320);
        assert_eq!(q.scenes[0].placements[0].at.x, 20);
        // Retour : identique à l'original.
        let back =
            convert_project(q, "c64", "hw-multicolor", ConversionOptions::default()).unwrap();
        assert_eq!(back.project, p);
    }

    #[test]
    fn c64_hires_to_composite_and_back_keeps_the_own_colour() {
        let mut p = c64_project("hw-hires");
        p.sheets[0].sprites[0].own_colors.insert(1, HwColor(13));
        p.frame_mut(fr())
            .unwrap()
            .pixels
            .set(sprite_core::Point::new(23, 0), 1);
        let c = convert_project(&p, "c64", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let s = &c.project.sheets[0].sprites[0];
        assert_eq!(s.own_colors.get(&4), Some(&HwColor(13)));
        assert_eq!(
            c.project
                .frame(fr())
                .unwrap()
                .pixels
                .get(sprite_core::Point::new(23, 0)),
            Some(4)
        );
        let back =
            convert_project(&c.project, "c64", "hw-hires", ConversionOptions::default()).unwrap();
        assert_eq!(back.project, p);
    }

    #[test]
    fn c64_composite_to_multicolor_reports_lost_layers() {
        use sprite_core::{LayerKind, LayerStack, Point};
        let mut p = c64_project("hw-composite");
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        let f = p.frame_mut(fr()).unwrap();
        f.pixels.set(Point::new(0, 0), 4);
        f.pixels.set(Point::new(1, 0), 3);
        let c = convert_project(&p, "c64", "hw-multicolor", ConversionOptions::default()).unwrap();
        assert!(
            c.losses.iter().any(|l| l.contains("1 couche(s)")),
            "{:?}",
            c.losses
        );
        // La paire garde la valeur multicolore affichée sous le contour.
        assert_eq!(
            c.project.frame(fr()).unwrap().pixels.get(Point::new(0, 0)),
            Some(3)
        );
        let h = convert_project(&p, "c64", "hw-hires", ConversionOptions::default()).unwrap();
        assert!(
            h.losses.iter().any(|l| l.contains("une seule couleur")),
            "{:?}",
            h.losses
        );
        assert!(!h.report.has_errors());
    }

    #[test]
    fn rgba_to_composite_forms_representable_pairs() {
        let p = gradient_project();
        let c = convert_project(&p, "c64", "hw-composite", ConversionOptions::default()).unwrap();
        assert!(
            !c.report
                .diagnostics
                .iter()
                .any(|d| d.code.starts_with("compose.")),
            "{:?}",
            c.report
        );
        // Grille × couches (ADR-073) : 32×16 → 2 tuiles de 24×21, sans rognage.
        assert_eq!(c.project.sheets[0].sprites[0].size, Size::new(48, 21));
        assert!(
            c.losses
                .iter()
                .any(|l| l.contains("32×16 → 48×21") && !l.contains("rognage")),
            "{:?}",
            c.losses
        );
        // Et depuis un sprite composé vers le PC : couches abandonnées.
        let mut q = c.project.clone();
        q.sheets[0].sprites[0].layers = Some(sprite_core::LayerStack::new([
            sprite_core::LayerKind::C64Multicolor,
        ]));
        let back =
            convert_project(&q, "pc-modern", "rgba32", ConversionOptions::default()).unwrap();
        assert!(back.project.sheets[0].sprites[0].layers.is_none());
        assert!(
            back.losses.iter().any(|l| l.contains("aplati")),
            "{:?}",
            back.losses
        );
    }

    #[test]
    fn large_images_to_composite_stay_in_the_sprite_budget() {
        let mut p = rgba_project();
        let size = Size::new(100, 90);
        p.sheets[0].sprites[0].size = size;
        let mut f = Frame::new(size, 0).unwrap();
        for pt in size.rect().points() {
            let c = Rgba8::rgb((pt.x * 2) as u8, (pt.y * 2) as u8, 128);
            f.pixels.set(pt, c.to_u32());
        }
        *p.frame_mut(fr()).unwrap() = f;
        let c = convert_project(&p, "c64", "hw-composite", ConversionOptions::default()).unwrap();
        let s = &c.project.sheets[0].sprites[0];
        assert!(
            s.size.width / 24 * (s.size.height / 21) <= 8,
            "{:?}",
            s.size
        );
        assert!(s.size.width > 24 || s.size.height > 21, "{:?}", s.size);
        assert!(
            c.losses.iter().any(|l| l.contains("rognage")),
            "{:?}",
            c.losses
        );
        assert!(!c.report.has_errors(), "{:?}", c.report);
    }

    #[test]
    fn c64_grid_composite_to_simple_modes_crops_the_first_tile() {
        use sprite_core::{LayerKind, LayerStack, Point};
        let mut p = c64_project("hw-composite");
        let size = Size::new(48, 42);
        p.sheets[0].sprites[0].size = size;
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
        let mut f = Frame::new(size, 0).unwrap();
        f.pixels.set(Point::new(3, 2), 4);
        f.pixels.set(Point::new(30, 30), 4);
        *p.frame_mut(fr()).unwrap() = f;
        assert!(!validate_project(&p).has_errors());
        for mode in ["hw-hires", "hw-multicolor"] {
            let c = convert_project(&p, "c64", mode, ConversionOptions::default()).unwrap();
            let g = c.project.frame(fr()).unwrap();
            assert_eq!(g.size().height, 21, "{mode}");
            assert!(
                c.losses
                    .iter()
                    .any(|l| l.contains("48×42 → 24×21 (rognage)")),
                "{mode} : {:?}",
                c.losses
            );
            assert!(!c.report.has_errors(), "{mode} : {:?}", c.report);
        }
        let h = convert_project(&p, "c64", "hw-hires", ConversionOptions::default()).unwrap();
        let g = h.project.frame(fr()).unwrap();
        assert_eq!(g.pixels.get(Point::new(3, 2)), Some(1));
        assert_eq!(g.pixels.data().iter().filter(|&&v| v != 0).count(), 1);
    }

    /// Grille × couches du TMS9918A (ADR-074) : taille ajustée dans les
    /// budgets (4 tuiles par rangée, 32 en tout), tuiles de 16×16 dès que
    /// possible.
    #[test]
    fn tms_tile_multiple_fit_keeps_four_tiles_per_row() {
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        let g = mode.size_rule;
        assert_eq!(fit_size(g, Size::new(16, 16)), Size::new(16, 16));
        assert_eq!(fit_size(g, Size::new(8, 8)), Size::new(8, 8));
        assert_eq!(fit_size(g, Size::new(32, 32)), Size::new(32, 32));
        // 40×40 : 5 tuiles de 8 par rangée > 4 ; 3×3 tuiles de 16 (48×48).
        assert_eq!(fit_size(g, Size::new(40, 40)), Size::new(48, 48));
        // Très large : 4 tuiles de 16 au plus sur une rangée.
        assert_eq!(fit_size(g, Size::new(320, 10)), Size::new(64, 16));
        for big in [Size::new(320, 200), Size::new(100, 90), Size::new(256, 192)] {
            let s = fit_size(g, big);
            assert!(g.accepts(s), "{s:?}");
            let t = mode.composition.unwrap().grid_tile(s).unwrap();
            assert!(s.width / t.width <= 4, "{s:?}");
            assert!((s.width / t.width) * (s.height / t.height) <= 32, "{s:?}");
        }
    }

    #[test]
    fn rgba_to_tms_composite_gives_a_grid_within_the_budgets() {
        let mut p = rgba_project();
        let size = Size::new(40, 40);
        p.sheets[0].sprites[0].size = size;
        let mut f = Frame::new(size, 0).unwrap();
        for pt in size.rect().points() {
            let c = if pt.x < 20 {
                Rgba8::rgb(250, 10, 10)
            } else {
                Rgba8::rgb(10, 10, 240)
            };
            f.pixels.set(pt, c.to_u32());
        }
        *p.frame_mut(fr()).unwrap() = f;
        for machine in ["msx1", "ti99"] {
            let c =
                convert_project(&p, machine, "hw-composite", ConversionOptions::default()).unwrap();
            let s = &c.project.sheets[0].sprites[0];
            assert_eq!(s.size, Size::new(48, 48), "{machine}");
            assert!(!c.report.has_errors(), "{machine} : {:?}", c.report);
            let (_, mode) = find_mode(machine, "hw-composite").unwrap();
            // La conversion générique remplit le plan 1 (comme pour une image
            // 16×16) : 3 tuiles par rangée, 9 sprites matériels.
            let rows = crate::compose::channels_per_row(mode, s);
            assert!(rows.iter().all(|&n| n <= 4), "{rows:?}");
            assert_eq!(crate::compose::channels(mode, s), 9, "{machine}");
        }
    }

    #[test]
    fn tms_grid_composite_to_sprite_crops_the_first_tile() {
        use sprite_core::{LayerKind, LayerStack, Point};
        for machine in ["msx1", "ti99"] {
            let mut p = tms_project(machine, "hw-composite");
            let size = Size::new(32, 32);
            p.sheets[0].sprites[0].size = size;
            p.sheets[0].sprites[0].layers = Some(LayerStack::new([
                LayerKind::TmsPlane { slot: 1 },
                LayerKind::TmsPlane { slot: 2 },
            ]));
            let mut f = Frame::new(size, 0).unwrap();
            f.pixels.set(Point::new(3, 2), 2);
            f.pixels.set(Point::new(4, 2), 2);
            f.pixels.set(Point::new(5, 2), 1);
            f.pixels.set(Point::new(30, 30), 1);
            *p.frame_mut(fr()).unwrap() = f;
            assert!(!validate_project(&p).has_errors());
            let c = convert_project(&p, "msx1", "hw-sprite", ConversionOptions::default()).unwrap();
            assert!(!c.report.has_errors(), "{:?}", c.report);
            assert!(
                c.losses
                    .iter()
                    .any(|l| l.contains("32×32 → 16×16 (rognage)")),
                "{:?}",
                c.losses
            );
            let g = c.project.frame(fr()).unwrap();
            assert_eq!(g.size(), Size::new(16, 16));
            assert_eq!(g.pixels.data().iter().filter(|&&v| v != 0).count(), 3);
            // Plan 2 (deux pixels sur la tuile gardée) donne la couleur.
            assert_eq!(c.project.palettes[0].entries[1], HwColor(8));
            // Composé → composé : la grille est conservée telle quelle.
            let ti =
                convert_project(&p, "ti99", "hw-composite", ConversionOptions::default()).unwrap();
            assert_eq!(ti.project.sheets, p.sheets);
        }
    }

    #[test]
    fn planned_target_is_refused() {
        assert!(
            convert_project(
                &rgba_project(),
                "sam-coupe",
                "x",
                ConversionOptions::default()
            )
            .is_err()
        );
    }

    /// Méta-sprites du CPC Plus et du RP6502 (ADR-060) : simple → méta-sprite
    /// sans perte ; retour sans perte pour un sprite de la taille du mode
    /// simple, conversion générique (rognage signalé) sinon.
    #[test]
    fn meta_sprite_conversions_between_simple_and_tiled_modes() {
        use sprite_core::Point;
        let (_, simple) = find_mode("cpc-plus", "hw-sprite-x2").unwrap();
        let mut p = Project::new(
            "p",
            "cpc-plus",
            simple.id,
            default_palette(simple),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(3, 4), 9);
        let c = convert_project(
            &p,
            "cpc-plus",
            "hw-composite-x2",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(c.project.mode, "hw-composite-x2");
        assert_eq!(c.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        assert!(
            c.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            c.losses
        );
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let back = convert_project(
            &c.project,
            "cpc-plus",
            "hw-sprite-x2",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(back.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        // Méta-sprite 32×16 → sprite 16×16 : conversion générique (rognage).
        let mut big = c.project.clone();
        big.sheets[0].sprites[0] = sprite_core::Sprite::new("g", Size::new(32, 16), 0).unwrap();
        big.assign_ids();
        let crop = convert_project(
            &big,
            "cpc-plus",
            "hw-sprite-x2",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(crop.project.sheets[0].sprites[0].size, Size::new(16, 16));
        assert!(
            crop.losses.iter().any(|l| l.contains("rognage")),
            "{:?}",
            crop.losses
        );
        // RP6502 : mode 5 standard 4 bits → méta-sprite 4 bits, sans perte.
        let (_, m5) = find_mode("rp6502", "hw-m5-4bpp").unwrap();
        let q = Project::new(
            "q",
            "rp6502",
            m5.id,
            default_palette(m5),
            Size::new(128, 128),
            0,
        )
        .unwrap();
        let c = convert_project(
            &q,
            "rp6502",
            "hw-composite-4bpp",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(
            c.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            c.losses
        );
        assert_eq!(c.project.sheets[0].sprites[0].size, Size::new(128, 128));
        // Profondeur différente : conversion générique.
        let g = convert_project(
            &q,
            "rp6502",
            "hw-composite-8bpp",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(
            !g.losses
                .iter()
                .any(|l| l.starts_with("conversion sans perte : chaque"))
        );
    }

    /// Amiga AGA (ADR-063) : paire attachée de 32 pixels ↔ colonnes de 32
    /// pixels, sans perte ; vers des colonnes d'une autre largeur (autre
    /// FMODE) : conversion générique.
    #[test]
    fn aga_attached_conversions_to_and_from_columns() {
        use sprite_core::Point;
        let (_, simple) = find_mode("amiga-aga", "hw-sprite-attached-32").unwrap();
        let mut p = Project::new(
            "p",
            "amiga-aga",
            simple.id,
            default_palette(simple),
            Size::new(32, 12),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(31, 11), 14);
        let c = convert_project(
            &p,
            "amiga-aga",
            "hw-composite-32",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(c.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        assert_eq!(c.project.palettes, p.palettes);
        assert!(
            c.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            c.losses
        );
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let back = convert_project(
            &c.project,
            "amiga-aga",
            "hw-sprite-attached-32",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(back.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        let other = convert_project(
            &p,
            "amiga-aga",
            "hw-composite-64",
            ConversionOptions::default(),
        )
        .unwrap();
        assert!(
            !other.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            other.losses
        );
    }

    /// Amiga (ADR-061) : paire attachée simple ↔ colonnes attachées, sans
    /// perte ; objet de 32 pixels → paire simple : conversion générique.
    #[test]
    fn amiga_attached_conversions_to_and_from_columns() {
        use sprite_core::Point;
        let (_, simple) = find_mode("amiga-ocs", "hw-sprite-attached").unwrap();
        let mut p = Project::new(
            "p",
            "amiga-ocs",
            simple.id,
            default_palette(simple),
            Size::new(16, 20),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(15, 19), 13);
        let c = convert_project(
            &p,
            "amiga-ocs",
            "hw-composite",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(c.project.mode, "hw-composite");
        assert_eq!(c.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        assert_eq!(c.project.palettes, p.palettes);
        assert!(
            c.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            c.losses
        );
        assert!(!c.report.has_errors(), "{:?}", c.report);
        let back = convert_project(
            &c.project,
            "amiga-ocs",
            "hw-sprite-attached",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(back.project.sheets[0].sprites[0], p.sheets[0].sprites[0]);
        let mut wide = c.project.clone();
        wide.sheets[0].sprites[0] = sprite_core::Sprite::new("w", Size::new(32, 16), 0).unwrap();
        wide.assign_ids();
        let crop = convert_project(
            &wide,
            "amiga-ocs",
            "hw-sprite-attached",
            ConversionOptions::default(),
        )
        .unwrap();
        assert_eq!(crop.project.sheets[0].sprites[0].size, Size::new(16, 16));
        assert!(
            !crop.losses[0].starts_with("conversion sans perte"),
            "{:?}",
            crop.losses
        );
    }
}
