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

use crate::catalog::find_mode;
use crate::context::ColorContext;
use crate::model::{ColorModel, ModeProfile, PaletteRule, SizeRule, default_palette};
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
    }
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
    let mut global = 0;
    for sheet in &mut out.sheets {
        for sprite in &mut sheet.sprites {
            let anims = &rendered[global];
            global += 1;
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
                }
            }
            sprite.size = target_size;
        }
    }
    if recolored > 0 {
        losses.push(tr!(
            "{recolored} pixel(s) ont changé de couleur (couleur cible la plus proche)"
        ));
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
}
