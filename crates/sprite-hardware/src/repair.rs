//! Réparations explicites (mode assisté).
//!
//! Une réparation **ne s'applique jamais silencieusement** : elle calcule une
//! nouvelle frame et la liste des actions effectuées ; l'application montre
//! l'aperçu puis enregistre le résultat comme une édition annulable.
//!
//! Réparations disponibles :
//! - index hors palette → première entrée peignable ;
//! - couleur directe non représentable → arrondi au niveau le plus proche ;
//! - alpha partiel dans un mode sans alpha → masque binaire (seuil 50 %) ;
//! - trop de couleurs par bloc → conservation des couleurs majoritaires du
//!   bloc et remplacement des autres par la plus proche conservée ;
//! - trop de couleurs propres dans une cellule multicolore du TED
//!   (`SharedColorsPerBlock`) → les couleurs des registres communs restent
//!   disponibles, plus les couleurs propres majoritaires de la cellule ; les
//!   autres pixels prennent la plus proche de ces couleurs ;
//! - mélange BRIGHT (Spectrum) → luminosité majoritaire du bloc ;
//! - cellule SAM MODE 1/2 (`BrightHalves`) → moitié de CLUT la plus utilisée
//!   (égalité : moitié 0–7), puis ses deux index les plus fréquents ;
//! - groupe YJK du MSX2+ (`YjkGroups`) → masque uniformisé (opaque si au
//!   moins 2 pixels sur 4 le sont, sinon effacé), puis quantification sur la
//!   chrominance commune d'erreur minimale (`yjk::best`) ;
//! - cellule semi-graphique à blocs non unis (`Mosaic`, Aquarius) → chaque
//!   bloc prend la couleur majoritaire de ses pixels opaques (égalité : plus
//!   petit index) ;
//! - bloc à masque partiel (`UniformBlockMask`, champs 8×1 du DAI) → bloc
//!   rendu opaque si au moins la moitié de ses pixels le sont (couleur du
//!   pixel opaque le plus proche), sinon effacé ;
//! - groupe SCREEN 10/11 non conforme (`YjkPalette`) →
//!   `yae::approximate_group` : couleurs de palette les plus proches si le
//!   groupe a un pixel transparent, sinon la meilleure solution « YJK » /
//!   « palette » / mixte ; les couleurs de palette ne sont jamais arrondies
//!   à la grille 5 bits ;
//! - plusieurs palettes sur une ligne (`LinePalette`, Apple IIGS) →
//!   palette majoritaire de la ligne (en pixels, égalité : plus petit
//!   numéro), autres pixels ramenés à sa couleur la plus proche ;
//! - point du mode 640 hors de la sous-palette de sa colonne
//!   (`Shr640Columns`, Apple IIGS) → couleur la plus proche de cette
//!   sous-palette ;
//! - point de remplissage en début de suite (`FillMode`, Apple IIGS) →
//!   premier index non nul à sa droite dans la suite, sinon l'index 1 ;
//! - groupes de couleurs de la haute résolution Apple II (`AppleHgrGroups`)
//!   → groupe majoritaire de l'octet, passes répétées jusqu'à conformité ;
//! - pixels Hold-And-Modify inaccessibles (`HoldAndModify`) → approximation
//!   gloutonne de chaque ligne fautive (`ham::approximate_row`) : couleur
//!   accessible la plus proche (registre de base ou une composante changée) ;
//! - sprite composé (mode doté d'une règle de composition, voir
//!   [`crate::compose::repair`]) → la frame devient ce que le circuit
//!   affichera : paire multicolore uniformisée (pixel de gauche), pixel
//!   masqué remplacé par la couleur affichée, index sans couche effacé ;
//!   grille × couches (C64, ADR-073 ; TMS9918A, ADR-074 ; V9938, ADR-075),
//!   pixels des tuiles en surnombre (au-delà des 8 ou 32 sprites matériels)
//!   ou au-delà de la limite de sprites par ligne (4 sur le TMS9918A, 8 sur
//!   le V9938) remplacés par ce que le circuit affiche ; [`repair_sprite_frame`] l'enchaîne après les réparations
//!   ci-dessus.

use crate::context::{ColorContext, snap_direct};
use crate::ham::{HamMode, approximate_frame_row, base_codes};
use crate::model::{ColorModel, Constraint, ModeProfile};
use crate::profiles::spectrum;
use crate::validate::block_issues;
use sprite_core::{Frame, HwColor, Ink, Px, Rgba8, color::nearest_index};
use sprite_i18n::tr;
use std::collections::BTreeMap;

/// Résultat d'une réparation.
#[derive(Debug, Clone, PartialEq)]
pub struct RepairOutcome {
    /// Frame réparée.
    pub frame: Frame,
    /// Nombre de pixels modifiés.
    pub changed: usize,
    /// Actions effectuées (dans la langue courante).
    pub actions: Vec<String>,
}

/// Réparation d'une frame **d'un sprite** : [`repair_frame`], puis, dans un
/// mode composé, [`crate::compose::repair_sprite`] avec la pile de couches
/// du sprite (budget d'une grille × couches compris : les tuiles en surnombre
/// sont calculées sur le sprite tel qu'il est). `None` si rien n'est à
/// réparer.
pub fn repair_sprite_frame(
    mode: &ModeProfile,
    ctx: &ColorContext,
    sprite: &sprite_core::Sprite,
    frame: &Frame,
) -> Option<RepairOutcome> {
    let first = repair_frame(mode, ctx, frame);
    let Some(rule) = mode.composition else {
        return first;
    };
    let stack = crate::compose::effective_stack(rule, sprite);
    let base = first.as_ref().map_or(frame, |o| &o.frame);
    match (
        crate::compose::repair_sprite(rule, &stack, sprite, base),
        first,
    ) {
        (None, first) => first,
        (Some(second), None) => Some(second),
        (Some(second), Some(mut first)) => {
            first.actions.extend(second.actions);
            first.changed = count_changes(frame, &second.frame);
            first.frame = second.frame;
            Some(first)
        }
    }
}

/// Calcule la réparation d'une frame ; `None` si rien n'est à réparer.
pub fn repair_frame(
    mode: &ModeProfile,
    ctx: &ColorContext,
    frame: &Frame,
) -> Option<RepairOutcome> {
    let mut out = frame.clone();
    let mut actions = Vec::new();
    match mode.color {
        ColorModel::Indexed { .. } => {
            let n = ctx.colors.len() as Px;
            let fallback = ctx.paintable.first().copied().unwrap_or(0);
            let mut count = 0;
            for v in out.pixels.data_mut() {
                if *v >= n {
                    *v = fallback;
                    count += 1;
                }
            }
            if count > 0 {
                actions.push(tr!(
                    "{count} index hors palette remplacés par l'index {fallback}"
                ));
            }
        }
        ColorModel::Direct {
            r_bits,
            g_bits,
            b_bits,
            alpha,
        } => {
            let mut snapped = 0;
            let mut thresholded = 0;
            let size = out.size();
            let palette = ctx.direct_palette();
            for p in size.rect().points() {
                let Some(v) = out.pixels.get(p) else { continue };
                let c = Rgba8::from_u32(v);
                let mut s = if palette.iter().any(|q| q.to_rgb24() == c.to_rgb24()) {
                    c
                } else {
                    snap_direct(c, r_bits, g_bits, b_bits, true)
                };
                if s.to_u32() & 0xFFFF_FF00 != c.to_u32() & 0xFFFF_FF00 {
                    snapped += 1;
                }
                if !alpha && c.a != 255 {
                    // Pixel déjà masqué (agrandissement, décalage… d'un mode
                    // à masque) : sa valeur est rendue opaque sans être
                    // comptée, comme la validation l'ignore.
                    if !out.is_opaque(p, mode.transparency) {
                        s.a = 255;
                        out.pixels.set(p, s.to_u32());
                        continue;
                    }
                    thresholded += 1;
                    let visible = c.a >= 128;
                    s.a = 255;
                    out.pixels.set(p, s.to_u32());
                    if !visible {
                        out.paint(p, Ink::Erase, mode.transparency);
                    }
                    continue;
                }
                out.pixels.set(p, s.to_u32());
            }
            if snapped > 0 {
                actions.push(tr!(
                    "{snapped} couleur(s) arrondie(s) en {r_bits}-{g_bits}-{b_bits} bits"
                ));
            }
            if thresholded > 0 {
                actions.push(tr!(
                    "{thresholded} pixel(s) d'alpha partiel convertis en transparence binaire"
                ));
            }
        }
    }
    for &c in mode.constraints {
        let issues = block_issues(c, ctx, &out, mode.transparency);
        if issues.is_empty() {
            continue;
        }
        if c == Constraint::YjkGroups {
            actions.push(repair_yjk(&mut out, &issues, mode));
            continue;
        }
        if c == Constraint::YjkPalette {
            actions.push(repair_yae(&mut out, &issues, ctx, mode));
            continue;
        }
        if let Constraint::LinePalette { bank } = c {
            actions.push(repair_line_palette(&mut out, &issues, ctx, mode, bank));
            continue;
        }
        if c == Constraint::Shr640Columns {
            let t = mode.transparency;
            let mut pixels = 0;
            for issue in &issues {
                for p in crate::validate::shr640_wrong_points(&out, ctx, t, issue.rect.y) {
                    let v = out.pixels.get(p).unwrap_or(0);
                    let q = shr640_nearest(ctx, ctx.rgba(v), p.x as u32);
                    out.paint(p, Ink::Color(q), t);
                    pixels += 1;
                }
            }
            actions.push(tr!("{pixels} point(s) ramenés à la couleur la plus proche de la sous-palette de leur colonne (mode 640)"
            ));
            continue;
        }
        if c == Constraint::FillMode {
            let t = mode.transparency;
            let mut pixels = 0;
            for issue in &issues {
                for p in crate::fill::start_points(&out, t, issue.rect.y) {
                    let v = crate::fill::replacement(&out, t, p);
                    out.paint(p, Ink::Color(v), t);
                    pixels += 1;
                }
            }
            actions.push(tr!("{pixels} point(s) de remplissage en début de suite remplacés par la couleur de leur aplat"
            ));
            continue;
        }
        if let Constraint::HoldAndModify(ham) = c {
            actions.push(repair_ham(&mut out, &issues, ctx, mode, ham));
            continue;
        }
        if c == Constraint::AppleHgrGroups {
            actions.push(repair_hgr(&mut out, &issues, ctx, mode));
            continue;
        }
        if let Constraint::Ef9345Characters { .. } = c {
            // Budget de caractères : aucune réparation automatique sûre
            // (choisir les cellules à fusionner est une décision de dessin).
            continue;
        }
        if let Constraint::UniformBlockMask { .. } = c {
            actions.push(repair_uniform_mask(&mut out, &issues, mode));
            continue;
        }
        if let Constraint::Mosaic(layout) = c {
            actions.push(repair_mosaic(&mut out, &issues, mode, layout));
            continue;
        }
        let blocks = issues.len();
        let mut recolored = 0;
        for issue in issues {
            let keep = choose_kept(c, ctx, &issue.usage);
            let keep_rgb: Vec<Rgba8> = keep.iter().map(|&i| ctx.rgba(i)).collect();
            for p in issue.rect.points() {
                if !out.is_opaque(p, mode.transparency) {
                    continue;
                }
                let Some(v) = out.pixels.get(p) else { continue };
                if keep.contains(&v) {
                    continue;
                }
                if let Some(k) = nearest_index(&keep_rgb, ctx.rgba(v)) {
                    out.pixels.set(p, keep[k]);
                    recolored += 1;
                }
            }
        }
        actions.push(tr!("{blocks} bloc(s) réduits à leurs couleurs majoritaires ({recolored} pixel(s) recolorés)"
        ));
    }
    let changed = count_changes(frame, &out);
    (changed > 0 || !actions.is_empty()).then_some(RepairOutcome {
        frame: out,
        changed,
        actions,
    })
}

/// Cellules semi-graphiques (`Mosaic`) : chaque bloc non uni prend sur tous
/// ses pixels opaques la valeur la plus fréquente du bloc (égalité : la plus
/// petite valeur, [`crate::mosaic::majority`]). Le nombre de couleurs de la
/// cellule ne peut pas augmenter.
fn repair_mosaic(
    frame: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    mode: &ModeProfile,
    layout: crate::mosaic::MosaicLayout,
) -> String {
    let t = mode.transparency;
    let mut blocks = 0;
    let mut pixels = 0;
    for issue in issues {
        let origin = sprite_core::Point::new(issue.rect.x, issue.rect.y);
        for rect in layout.block_rects(origin) {
            let Some(v) = crate::mosaic::majority(frame, rect, t) else {
                continue;
            };
            let mut changed = 0;
            for p in rect
                .intersect(frame.size().rect())
                .unwrap_or_default()
                .points()
            {
                if frame.is_opaque(p, t) && frame.pixels.get(p) != Some(v) {
                    frame.pixels.set(p, v);
                    changed += 1;
                }
            }
            if changed > 0 {
                blocks += 1;
                pixels += changed;
            }
        }
    }
    tr!(
        "{blocks} bloc(s) semi-graphique(s) unifié(s) à leur couleur majoritaire ({pixels} pixel(s) recolorés)"
    )
}

/// Haute résolution Apple II : dans chaque octet signalé, le groupe le plus
/// représenté est gardé ; les points de l'autre groupe dont le point allumé
/// tombe dans cet octet prennent la couleur la plus proche parmi noir,
/// blanc et les deux couleurs du groupe gardé.
///
/// Un point à cheval sur deux octets (x ≡ 3 mod 7) recoloré en vert ou
/// orange déplace son point allumé dans l'octet suivant, qui peut alors
/// présenter un conflit : la réparation est répétée jusqu'à ce qu'il n'en
/// reste plus (un conflit ne peut que se propager vers la droite, d'un
/// octet par passe).
fn repair_hgr(
    frame: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    ctx: &ColorContext,
    mode: &ModeProfile,
) -> String {
    let mut changed = repair_hgr_once(frame, issues, ctx, mode);
    for _ in 0..=(2 * frame.size().width / 7) {
        let again = block_issues(Constraint::AppleHgrGroups, ctx, frame, mode.transparency);
        if again.is_empty() {
            break;
        }
        changed += repair_hgr_once(frame, &again, ctx, mode);
    }
    tr!(
        "{} octet(s) ramenés à un seul groupe de couleurs ({changed} point(s) recolorés)",
        issues.len()
    )
}

/// Une passe de [`repair_hgr`] ; retourne le nombre de points recolorés.
fn repair_hgr_once(
    frame: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    ctx: &ColorContext,
    mode: &ModeProfile,
) -> usize {
    use crate::profiles::apple2::{PALETTE, hgr_byte_of, hgr_group};
    use crate::validate::BlockProblem;
    let code_of = |v: u32| ctx.codes.get(v as usize).map_or(0, |c| c.0);
    let index_of = |code: u32| ctx.codes.iter().position(|c| c.0 == code).map(|i| i as u32);
    let rgb = |code: u32| {
        PALETTE
            .iter()
            .find(|c| c.code == code)
            .map_or(Rgba8::BLACK, |c| c.rgb)
    };
    let mut changed = 0;
    for issue in issues {
        let BlockProblem::HgrGroups { byte } = issue.problem else {
            continue;
        };
        let y = issue.rect.y;
        let width = frame.size().width;
        let members: Vec<(u32, u32, bool)> = (0..width)
            .filter_map(|x| {
                let p = sprite_core::Point::new(x as i32, y);
                let v = frame
                    .is_opaque(p, mode.transparency)
                    .then(|| frame.pixels.get(p))
                    .flatten()?;
                let (g, odd) = hgr_group(code_of(v))?;
                (hgr_byte_of(x, odd) == byte).then_some((x, v, g))
            })
            .collect();
        let ones = members.iter().filter(|m| m.2).count();
        let keep = ones * 2 > members.len();
        let allowed: Vec<u32> = [0u32, 5]
            .into_iter()
            .chain((1..=4).filter(|&c| hgr_group(c).is_some_and(|(g, _)| g == keep)))
            .collect();
        for &(x, v, g) in &members {
            if g == keep {
                continue;
            }
            let target = rgb(code_of(v));
            let best = allowed
                .iter()
                .copied()
                .min_by_key(|&c| rgb(c).distance2(target))
                .unwrap_or(0);
            if let Some(i) = index_of(best) {
                frame.pixels.set(sprite_core::Point::new(x as i32, y), i);
                changed += 1;
            }
        }
    }
    changed
}

/// Approxime en Hold-And-Modify les lignes signalées : chaque ligne fautive
/// est recalculée entièrement (le choix d'un pixel conditionne les suivants).
fn repair_ham(
    frame: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    ctx: &ColorContext,
    mode: &ModeProfile,
    ham: HamMode,
) -> String {
    let base = base_codes(ham, &ctx.base);
    let changed: usize = issues
        .iter()
        .map(|issue| {
            approximate_frame_row(ham, frame, issue.rect.y, mode.transparency, &base).len()
        })
        .sum();
    tr!(
        "{} ligne(s) approximée(s) en {} ({changed} pixel(s) recolorés vers la couleur accessible la plus proche)",
        issues.len(),
        ham.label()
    )
}

/// Masque uniforme par bloc : un bloc dont au moins la moitié des pixels
/// sont opaques devient entièrement opaque (chaque pixel transparent prend
/// la couleur du pixel opaque le plus proche sur la même ligne, puis le plus
/// proche du bloc) ; sinon il est entièrement effacé.
fn repair_uniform_mask(
    out: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    mode: &ModeProfile,
) -> String {
    let t = mode.transparency;
    let (mut filled, mut erased) = (0, 0);
    for issue in issues {
        let points: Vec<sprite_core::Point> = issue.rect.points().collect();
        let opaque: Vec<sprite_core::Point> = points
            .iter()
            .copied()
            .filter(|&p| out.is_opaque(p, t))
            .collect();
        if opaque.len() * 2 >= points.len() {
            for &p in &points {
                if !out.is_opaque(p, t) {
                    let src = opaque
                        .iter()
                        .min_by_key(|q| ((q.y - p.y).abs(), (q.x - p.x).abs()))
                        .copied()
                        .unwrap_or(p);
                    let v = out.pixels.get(src).unwrap_or(0);
                    out.paint(p, Ink::Color(v), t);
                }
            }
            filled += 1;
        } else {
            for &p in &points {
                out.paint(p, Ink::Erase, t);
            }
            erased += 1;
        }
    }
    tr!("masque uniformisé : {filled} bloc(s) rendus opaques, {erased} effacé(s)")
}

/// Entrée de la sous-palette de la colonne `x` (mode 640) la plus proche de
/// `c` (une entrée de même couleur l'emporte).
pub fn shr640_nearest(ctx: &ColorContext, c: Rgba8, x: u32) -> Px {
    let base = crate::profiles::apple2gs::shr640_base(x);
    let dist = |a: Rgba8| {
        let d = |p: u8, q: u8| (i32::from(p) - i32::from(q)).pow(2);
        d(a.r, c.r) + d(a.g, c.g) + d(a.b, c.b)
    };
    (base..base + 4)
        .filter(|&i| (i as usize) < ctx.colors.len())
        .min_by_key(|&i| dist(ctx.rgba(i)))
        .unwrap_or(base)
}

/// Lignes à plusieurs palettes → palette majoritaire (en pixels) gardée,
/// autres pixels ramenés à la couleur la plus proche de cette palette.
fn repair_line_palette(
    out: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    ctx: &ColorContext,
    mode: &ModeProfile,
    bank: u8,
) -> String {
    use crate::line_palette::{bank_of, nearest_in_bank};
    let t = mode.transparency;
    let mut pixels = 0;
    for issue in issues {
        let mut weight: BTreeMap<u32, usize> = BTreeMap::new();
        for &(v, n) in &issue.usage {
            *weight.entry(bank_of(v, bank)).or_default() += n;
        }
        // Égalité : la palette de plus petit numéro.
        let Some(keep) = weight
            .iter()
            .max_by_key(|&(b, n)| (*n, std::cmp::Reverse(*b)))
            .map(|(b, _)| *b)
        else {
            continue;
        };
        for p in issue.rect.points() {
            let Some(v) = out.pixels.get(p) else { continue };
            if !out.is_opaque(p, t) || bank_of(v, bank) == keep {
                continue;
            }
            if let Some((q, _)) = nearest_in_bank(ctx.rgba(v), &ctx.colors, keep, bank) {
                out.paint(p, Ink::Color(q), t);
                pixels += 1;
            }
        }
    }
    tr!(
        "{} ligne(s) ramenée(s) à une seule palette ({pixels} pixel(s) recolorés)",
        issues.len()
    )
}

/// Groupes SCREEN 10/11 non conformes → `yae::approximate_group`.
fn repair_yae(
    out: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    ctx: &ColorContext,
    mode: &ModeProfile,
) -> String {
    let t = mode.transparency;
    let palette = ctx.direct_palette();
    let mut pixels = 0;
    for issue in issues {
        let points: Vec<sprite_core::Point> = issue.rect.points().collect();
        let colours: Vec<Option<Rgba8>> = points
            .iter()
            .map(|&p| {
                out.is_opaque(p, t)
                    .then(|| Rgba8::from_u32(out.pixels.get(p).unwrap_or(0)))
            })
            .collect();
        let fixed = crate::yae::approximate_group(&colours, &palette);
        for ((&p, old), new) in points.iter().zip(&colours).zip(&fixed) {
            if let (Some(old), Some(new)) = (old, new)
                && old.to_rgb24() != new.to_rgb24()
            {
                out.paint(p, Ink::Color(new.to_u32()), t);
                pixels += 1;
            }
        }
    }
    tr!(
        "{} groupe(s) SCREEN 10/11 rendus conformes ({pixels} pixel(s) recolorés : couleurs de palette ou chrominance YJK commune à luminance paire)",
        issues.len()
    )
}

/// Répare des groupes YJK : masque rendu uniforme dans chaque groupe (opaque
/// si au moins 2 pixels sur 4 le sont), puis couleurs remplacées par la
/// meilleure approximation YJK à chrominance commune.
fn repair_yjk(
    out: &mut Frame,
    issues: &[crate::validate::BlockIssue],
    mode: &ModeProfile,
) -> String {
    use crate::model::expand_level;
    let t = mode.transparency;
    let (mut masks, mut quantized) = (0, 0);
    for issue in issues {
        let points: Vec<sprite_core::Point> = issue.rect.points().collect();
        let opaque: Vec<sprite_core::Point> = points
            .iter()
            .copied()
            .filter(|&p| out.is_opaque(p, t))
            .collect();
        if opaque.len() != points.len() {
            masks += 1;
            if opaque.len() >= 2 {
                for &p in &points {
                    if !out.is_opaque(p, t) {
                        let src = opaque
                            .iter()
                            .min_by_key(|q| (q.x - p.x).abs())
                            .copied()
                            .unwrap_or(p);
                        let v = out.pixels.get(src).unwrap_or(0);
                        out.paint(p, Ink::Color(v), t);
                    }
                }
            } else {
                for &p in &points {
                    out.paint(p, Ink::Erase, t);
                }
                continue;
            }
        }
        let cols: Vec<(u8, u8, u8)> = points
            .iter()
            .map(|&p| {
                let c = Rgba8::from_u32(out.pixels.get(p).unwrap_or(0));
                (c.r >> 3, c.g >> 3, c.b >> 3)
            })
            .collect();
        if crate::yjk::solve(&cols).is_some() {
            continue;
        }
        let (g, _) = crate::yjk::best(&cols);
        for (i, &p) in points.iter().enumerate() {
            let (r, gg, b) = crate::yjk::to_rgb5(i32::from(g.y[i]), g.j, g.k);
            let c = Rgba8::rgb(
                expand_level(r.into(), 5),
                expand_level(gg.into(), 5),
                expand_level(b.into(), 5),
            );
            out.pixels.set(p, c.to_u32());
        }
        quantized += 1;
    }
    tr!("{masks} groupe(s) YJK au masque uniformisé, {quantized} groupe(s) quantifiés en YJK")
}

/// Choisit les index conservés dans un bloc.
fn choose_kept(c: Constraint, ctx: &ColorContext, usage: &[(Px, usize)]) -> Vec<Px> {
    if let Constraint::SharedColorsPerBlock { shared, max, .. } = c {
        // TED multicolore : les registres communs (entrées 0 à shared − 1)
        // restent toujours disponibles ; on garde en plus les `max`
        // couleurs propres les plus fréquentes du bloc.
        let common = crate::validate::shared_codes(ctx, shared);
        let code_of = |i: Px| ctx.codes.get(i as usize).copied();
        let mut by_code: BTreeMap<HwColor, usize> = BTreeMap::new();
        for &(i, n) in usage {
            if let Some(code) = code_of(i).filter(|c| !common.contains(c)) {
                *by_code.entry(code).or_default() += n;
            }
        }
        let mut local: Vec<(HwColor, usize)> = by_code.into_iter().collect();
        local.sort_by_key(|&(code, n)| (std::cmp::Reverse(n), code));
        local.truncate(usize::from(max));
        let kept: Vec<HwColor> = local.into_iter().map(|(c, _)| c).collect();
        let mut out: Vec<Px> = (0..Px::from(shared))
            .filter(|&i| (i as usize) < ctx.codes.len())
            .collect();
        for &(i, _) in usage {
            if !out.contains(&i)
                && code_of(i).is_some_and(|c| kept.contains(&c) || common.contains(&c))
            {
                out.push(i);
            }
        }
        return out;
    }
    if let Constraint::BrightHalves { .. } = c {
        // SAM : on garde la moitié de palette la plus utilisée, puis ses deux
        // index les plus fréquents.
        let weight = |half: Px| {
            usage
                .iter()
                .filter(|(i, _)| i / 8 == half)
                .map(|(_, n)| n)
                .sum::<usize>()
        };
        let half = if weight(1) > weight(0) { 1 } else { 0 };
        let mut kept: Vec<(Px, usize)> = usage
            .iter()
            .copied()
            .filter(|(i, _)| i / 8 == half)
            .collect();
        kept.sort_by_key(|&(i, n)| (std::cmp::Reverse(n), i));
        return kept.into_iter().take(2).map(|(i, _)| i).collect();
    }
    // Regroupe les index par code matériel (deux index de même code comptent
    // ensemble ; le noir brillant Spectrum est fusionné avec le noir).
    let is_spectrum = c == Constraint::SpectrumAttributes;
    let code_of = |i: Px| -> HwColor {
        let code = ctx
            .codes
            .get(i as usize)
            .copied()
            .unwrap_or(HwColor(u32::MAX));
        if is_spectrum && code.0 == 8 {
            HwColor(0)
        } else {
            code
        }
    };
    let mut by_code: BTreeMap<HwColor, (usize, Px)> = BTreeMap::new();
    for &(i, n) in usage {
        let e = by_code.entry(code_of(i)).or_insert((0, i));
        e.0 += n;
    }
    let max = match c {
        Constraint::ColorsPerBlock { max, .. } | Constraint::ColorsPerSpriteLine { max } => {
            max as usize
        }
        Constraint::SpectrumAttributes | Constraint::BrightHalves { .. } => 2,
        // Traitée au début de la fonction.
        Constraint::SharedColorsPerBlock { max, .. } => usize::from(max),
        Constraint::YjkGroups => 4,
        // Traitées à part (repair_uniform_mask, repair_ham) : aucune
        // couleur à retirer.
        Constraint::UniformBlockMask { .. }
        | Constraint::HoldAndModify(_)
        | Constraint::AppleHgrGroups
        | Constraint::YjkPalette
        | Constraint::LinePalette { .. }
        | Constraint::FillMode
        | Constraint::Shr640Columns
        | Constraint::Ef9345Characters { .. }
        | Constraint::Mosaic(_) => usize::MAX,
    };
    let mut candidates: Vec<(HwColor, usize, Px)> = by_code
        .into_iter()
        .map(|(code, (n, i))| (code, n, i))
        .collect();
    if is_spectrum {
        let weight = |bright: bool| {
            candidates
                .iter()
                .filter(|(code, _, _)| code.0 & 7 != 0 && spectrum::split_code(code.0).1 == bright)
                .map(|(_, n, _)| n)
                .sum::<usize>()
        };
        let bright = weight(true) > weight(false);
        candidates
            .retain(|(code, _, _)| code.0 & 7 == 0 || spectrum::split_code(code.0).1 == bright);
    }
    candidates.sort_by_key(|&(code, n, _)| (std::cmp::Reverse(n), code));
    candidates.truncate(max);
    // Index conservés : tous les index dont le code fait partie des codes
    // retenus (évite de recolorer un doublon de même couleur).
    let kept_codes: Vec<HwColor> = candidates.iter().map(|(c, _, _)| *c).collect();
    usage
        .iter()
        .map(|&(i, _)| i)
        .filter(|&i| kept_codes.contains(&code_of(i)))
        .collect()
}

fn count_changes(a: &Frame, b: &Frame) -> usize {
    let px = a
        .pixels
        .data()
        .iter()
        .zip(b.pixels.data())
        .filter(|(x, y)| x != y)
        .count();
    let mask = match (&a.mask, &b.mask) {
        (Some(x), Some(y)) => x
            .data()
            .iter()
            .zip(y.data())
            .filter(|(p, q)| p != q)
            .count(),
        (None, Some(y)) => y.data().iter().filter(|v| !**v).count(),
        _ => 0,
    };
    px + mask
}

#[cfg(test)]
mod tests {
    #[test]
    fn hgr_repair_reaches_compliance() {
        use crate::model::default_palette;
        use sprite_core::{Point, Project, Size, SpriteRef};
        let (_, mode) = crate::find_mode("apple2e", "sw-hgr").unwrap();
        let mut p = Project::new(
            "t",
            "apple2e",
            "sw-hgr",
            default_palette(mode),
            Size::new(28, 8),
            0,
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        // Couleurs pseudo-aléatoires des deux groupes : nombreux conflits,
        // dont des points à cheval sur deux octets.
        for pt in Size::new(28, 8).rect().points() {
            let v = ((pt.x * 7 + pt.y * 13 + pt.x * pt.y) % 6) as u32;
            p.frame_mut(fr).unwrap().paint(
                Point::new(pt.x, pt.y),
                Ink::Color(v),
                sprite_core::Transparency::Mask,
            );
        }
        assert!(crate::validate::validate_project(&p).has_errors());
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let out = repair_frame(mode, &ctx, p.frame(fr).unwrap()).unwrap();
        *p.frame_mut(fr).unwrap() = out.frame;
        assert!(!crate::validate::validate_project(&p).has_errors());
    }

    use super::*;
    use crate::catalog::find_mode;
    use crate::model::default_palette;
    use crate::validate::Location;
    use crate::validate::validate_frame;
    use sprite_core::{Point, Size, Transparency};

    #[test]
    fn spectrum_block_repair_keeps_majority() {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        let pal = default_palette(mode);
        let ctx = ColorContext::new(mode, &pal, None);
        let mut f = Frame::new(Size::new(8, 8), 1).unwrap(); // bleu
        for x in 0..8 {
            f.paint(Point::new(x, 0), Ink::Color(2), Transparency::Mask); // rouge ×8
        }
        f.paint(Point::new(0, 1), Ink::Color(14), Transparency::Mask); // jaune brillant ×1
        assert!(!validate_frame(mode, &ctx, &f, Location::default()).is_empty());
        let r = repair_frame(mode, &ctx, &f).unwrap();
        assert!(validate_frame(mode, &ctx, &r.frame, Location::default()).is_empty());
        assert_eq!(r.changed, 1);
        let p = r.frame.pixels.get(Point::new(0, 1)).unwrap();
        assert!(p == 1 || p == 2);
    }

    #[test]
    fn spectrum_bright_repair() {
        let (_, mode) = find_mode("zx-spectrum", "sw-attr8x8").unwrap();
        let pal = default_palette(mode);
        let ctx = ColorContext::new(mode, &pal, None);
        let mut f = Frame::new(Size::new(8, 8), 9).unwrap(); // bleu brillant majoritaire
        f.paint(Point::new(0, 0), Ink::Color(2), Transparency::Mask); // rouge normal
        let r = repair_frame(mode, &ctx, &f).unwrap();
        assert!(validate_frame(mode, &ctx, &r.frame, Location::default()).is_empty());
    }

    #[test]
    fn nothing_to_repair() {
        let (_, mode) = find_mode("cpc", "sw-mode1").unwrap();
        let pal = default_palette(mode);
        let ctx = ColorContext::new(mode, &pal, None);
        let f = Frame::new(Size::new(8, 8), 1).unwrap();
        assert!(repair_frame(mode, &ctx, &f).is_none());
    }

    #[test]
    fn alpha_to_mask() {
        let (_, mode) = find_mode("pc-modern", "rgb24").unwrap();
        let pal = default_palette(mode);
        let ctx = ColorContext::new(mode, &pal, None);
        let mut f = Frame::new(Size::new(2, 1), Rgba8::WHITE.to_u32()).unwrap();
        f.pixels
            .set(Point::new(0, 0), Rgba8::new(10, 10, 10, 20).to_u32());
        let r = repair_frame(mode, &ctx, &f).unwrap();
        assert!(!r.frame.is_opaque(Point::new(0, 0), Transparency::Mask));
        assert!(r.frame.is_opaque(Point::new(1, 0), Transparency::Mask));
        assert!(validate_frame(mode, &ctx, &r.frame, Location::default()).is_empty());
    }
}
