//! Validation de scène : limites matérielles **en contexte**.
//!
//! Une scène (`sprite_core::Scene`) place des frames de sprites sur l'écran.
//! Ce module vérifie ce qui ne peut pas l'être sprite par sprite :
//!
//! - références des placements (sprite, animation, frame existants) ;
//! - nombre de sprites matériels simultanés (`HardwareLimits::max_sprites`) ;
//!   un sprite composé (mode doté d'une règle de composition) occupe
//!   **autant de canaux que de couches** (`compose::channels`), et, dans
//!   une grille × couches (C64, ADR-073 ; TMS9918A, ADR-074 ; V9938,
//!   ADR-075), autant que de
//!   tuiles occupées de toutes ses couches, chacune comptée sur les lignes de
//!   sa rangée seulement (`compose::channels_per_row`) ;
//! - sprites par ligne de balayage (`HardwareLimits::max_per_line`) : le
//!   matériel compte un sprite sur toutes les lignes de sa hauteur, pixels
//!   transparents compris ; au-delà de la limite, les sprites de plus faible
//!   priorité (placements de numéro élevé) ne sont pas affichés ; les
//!   couches d'un sprite composé comptent chacune, sur les lignes qu'elles
//!   couvrent (une tuile d'un sprite relatif du Spectrum Next ne compte que
//!   sur les 16 lignes de sa rangée, `compose::channels_per_row`) ;
//! - C64 : les registres `$D025` et `$D026` sont communs à tous les sprites
//!   multicolores (vic-ii.txt § 3.8) ; deux placements multicolores qui en
//!   demandent des valeurs différentes sont une erreur
//!   (`scene.c64-mc-shared`) ;
//! - Amiga OCS/ECS, sprites attachés (`hw-sprite-attached` et colonnes
//!   attachées de `hw-composite`) : la table de couleurs 17–31 est commune à
//!   toutes les paires attachées (HRM, nœud 00C6, *Attached Sprites*) ; deux
//!   placements qui en demandent des valeurs différentes sont une erreur
//!   (`scene.amiga-attached-colors`) ; une colonne attachée occupe deux
//!   canaux DMA sur 8 ;
//! - Amiga AGA, sprites attachés (`hw-sprite-attached-16/32/64` et colonnes
//!   de `hw-composite-16/32/64`) : même règle avec la banque de 16 registres
//!   choisie par OSPRM (`BPLCON4` bits 3–0), commune à toutes les paires
//!   attachées (spécification AA, référence `amiga-aga` ; ADR-063), en
//!   24 bits ;
//! - taille commune (`HardwareLimits::uniform_size`) : celle des sprites
//!   matériels, donc des tuiles d'une grille × couches (ADR-074) ;
//! - TMS9918A : aucun sprite matériel (tuile comprise) dont l'octet Y de la
//!   table d'attributs vaudrait 208 (&D0), valeur qui arrête la table
//!   (`scene.tms-y208`) ; V9938/V9958 en sprite mode 2 (MSX2, MSX2+,
//!   turbo R) : 216 (&D8), `scene.v9938-y216` (ADR-075) ;
//! - écrans à attributs : le color clash est vérifié sur l'**image assemblée**
//!   (pixels opaques de tous les sprites, le premier placement devant), avec
//!   les blocs de l'écran ; un placement non aligné sur la grille des blocs
//!   est signalé. L'image assemblée garde ce que la contrainte examine
//!   (`CompositeKind`) : le code matériel pour les règles qui comptent des
//!   couleurs, l'index de CLUT pour les moitiés du SAM, la couleur directe
//!   pour les groupes YJK du MSX2+ (un groupe partiellement couvert y est une
//!   erreur, car sa chrominance se mélangerait à celle du fond).
//!
//! Les régions des diagnostics sont en coordonnées de la scène.

use crate::catalog::find_mode;
use crate::context::ColorContext;
use crate::model::{AmigaChipset, Constraint};
use crate::validate::{
    BlockIssue, BlockProblem, Diagnostic, Location, Severity, block_issues, diag,
};
use sprite_core::{Frame, HwColor, Palette, Point, Project, Rect, Size, Transparency};
use sprite_i18n::{t, tr};

/// Placement résolu : sprite, frame et rectangle occupé dans la scène.
struct Resolved<'a> {
    index: usize,
    sprite: &'a sprite_core::Sprite,
    frame: &'a Frame,
    rect: Rect,
    /// Sprites matériels occupés (couches d'un sprite composé, sinon 1).
    channels: usize,
    /// Sprites matériels sur chaque ligne du sprite (une entrée par ligne).
    row_channels: Vec<usize>,
}

/// Valide la scène `index` du projet.
pub fn validate_scene(project: &Project, index: usize) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let Some(scene) = project.scenes.get(index) else {
        return out;
    };
    let base = Location {
        scene: Some(index),
        ..Location::default()
    };
    let Some((_, mode)) = find_mode(&project.machine, &project.mode) else {
        return out;
    };
    // 1. Références.
    let mut placed: Vec<Resolved<'_>> = Vec::new();
    for (i, pl) in scene.placements.iter().enumerate() {
        let loc = Location {
            placement: Some(i),
            ..base
        };
        let Some((_, sprite)) = project.sprite_by_id(pl.sprite) else {
            out.push(diag(
                Severity::Error,
                "scene.missing-sprite",
                tr!("le sprite n° {} n'existe plus", pl.sprite),
                Some(t("supprimer ce placement ou choisir un autre sprite")),
                loc,
            ));
            continue;
        };
        let Some(frame) = sprite
            .animations
            .get(pl.anim)
            .and_then(|a| a.frames.get(pl.frame))
        else {
            out.push(diag(
                Severity::Error,
                "scene.missing-frame",
                tr!(
                    "« {} » : animation {} / frame {} inexistante",
                    sprite.name,
                    pl.anim + 1,
                    pl.frame + 1
                ),
                Some(t("choisir une frame existante")),
                loc,
            ));
            continue;
        };
        let rect = Rect::new(pl.at.x, pl.at.y, sprite.size.width, sprite.size.height);
        if rect.intersect(scene.size.rect()).is_some() {
            placed.push(Resolved {
                index: i,
                sprite,
                frame,
                rect,
                channels: crate::compose::channels(mode, sprite),
                row_channels: crate::compose::channels_per_row(mode, sprite),
            });
        }
    }

    // Combinaison OU (bit CC) : machine compatible et placement non premier.
    let or_capable = mode.limits.is_some_and(|l| l.or_combine);
    for (i, pl) in scene.placements.iter().enumerate() {
        if !pl.combine {
            continue;
        }
        let loc = Location {
            placement: Some(i),
            ..base
        };
        if !or_capable {
            out.push(diag(
                Severity::Warning,
                "scene.combine-unsupported",
                t("combinaison OU demandée mais cette machine ne combine pas les couleurs des sprites : ignorée"),
                Some(t("décocher la case « OU » du placement")),
                loc,
            ));
        } else if i == 0 {
            out.push(diag(
                Severity::Warning,
                "scene.combine-first",
                t("le placement le plus prioritaire ne peut pas être combiné : aucun sprite plus prioritaire"),
                Some(t("placer d'abord le sprite non combiné, puis le sprite combiné juste derrière")),
                loc,
            ));
        }
    }

    // 2. Limites des sprites matériels.
    if let Some(limits) = mode.limits {
        let used: usize = placed.iter().map(|p| p.channels).sum();
        if let Some(max_sprites) = limits.max_sprites
            && used as u32 > max_sprites
        {
            out.push(diag(
                Severity::Error,
                "scene.too-many-sprites",
                if used == placed.len() {
                    tr!("{used} sprites visibles pour {max_sprites} sprites matériels")
                } else {
                    tr!(
                        "{used} sprites matériels nécessaires ({} placements, couches des sprites composés comprises) pour {max_sprites}",
                        placed.len()
                    )
                },
                Some(t(
                    "réduire le nombre de sprites ou prévoir un multiplexage logiciel",
                )),
                base,
            ));
        }
        if let Some(max) = limits.max_per_line {
            out.extend(per_line(scene.size, &placed, max, base));
        }
        // Taille des sprites matériels (tuiles d'une grille × couches,
        // ADR-074) : c'est elle que fixe le réglage global.
        let hw = |p: &Resolved<'_>| crate::validate::hardware_sprite_size(mode, p.sprite.size);
        if limits.uniform_size
            && let Some(first) = placed.first()
            && let Some(other) = placed.iter().find(|p| hw(p) != hw(first))
        {
            out.push(diag(
                        Severity::Error,
                        "scene.uniform-size",
                        tr!("« {} » ({}×{}) et « {} » ({}×{}) : la taille des sprites est un réglage global",
                            first.sprite.name,
                            first.sprite.size.width,
                            first.sprite.size.height,
                            other.sprite.name,
                            other.sprite.size.width,
                            other.sprite.size.height
                        ),
                        Some(t("utiliser la même taille pour tous les sprites de la scène")),
                        Location {
                            placement: Some(other.index),
                            ..base
                        },
                    ));
        }
    }

    // TMS9918A : un octet Y de 208 arrête la table d'attributs ; V9938 et
    // V9958 en sprite mode 2 : 216 (ADR-075).
    if mode.kind == crate::model::SpriteKind::Hardware {
        if mode.references.contains(&"tms9918") {
            out.extend(y_terminator(project, mode, scene, base, false));
        } else if mode.references.contains(&"v9938") {
            out.extend(y_terminator(project, mode, scene, base, true));
        }
    }
    // C64 : $D025/$D026 communs à tous les sprites multicolores.
    if project.machine == "c64" {
        out.extend(c64_shared_multicolor(project, mode, &placed, base));
    }
    // Amiga : registres 17–31 (OCS/ECS) ou banque OSPRM (AGA) communs à
    // toutes les paires attachées.
    if let Some(chipset) = amiga_attached_chipset(&project.machine, mode.id) {
        out.extend(amiga_shared_attached(project, mode, chipset, &placed, base));
    }

    // 3. Écrans à attributs : clash sur l'image assemblée.
    if let Some(block) = mode.attribute_block() {
        for p in &placed {
            if p.rect.x.rem_euclid(block.width as i32) != 0
                || p.rect.y.rem_euclid(block.height as i32) != 0
            {
                out.push(diag(
                    Severity::Warning,
                    "scene.unaligned",
                    tr!("« {} » en ({}, {}) n'est pas aligné sur les blocs {}×{} : ses couleurs débordent sur les blocs voisins",
                        p.sprite.name, p.rect.x, p.rect.y, block.width, block.height
                    ),
                    Some(t("placer le sprite sur une coordonnée multiple de la taille des blocs")),
                    Location {
                        placement: Some(p.index),
                        region: Some(p.rect),
                        ..base
                    },
                ));
            }
        }
        out.extend(composite_clash(project, mode, scene.size, &placed, base));
    } else if mode.line_palette().is_some() {
        // Palette par ligne (IIGS) : une palette par ligne de l'écran, sans
        // alignement de blocs.
        out.extend(composite_clash(project, mode, scene.size, &placed, base));
    }
    out
}

/// Sprites matériels d'un sprite dans `mode` : `(colonne, ligne, case dans
/// l'image)` de chaque tuile occupée d'une grille × couches (ADR-073 à 075),
/// sinon l'image entière (un sprite par couche, tous à la même position).
fn hardware_cells(
    mode: &crate::model::ModeProfile,
    sprite: &sprite_core::Sprite,
) -> Vec<(u8, u8, Rect)> {
    match mode
        .composition
        .and_then(|r| r.grid_tile(sprite.size).map(|t| (r, t)))
    {
        Some((rule, tile)) => {
            let stack = crate::compose::effective_stack(rule, sprite);
            crate::compose::grid_sprites(rule, &stack, sprite)
                .iter()
                .map(|g| {
                    let c = crate::compose::tile_cell(tile, g.col, g.row, sprite.size);
                    (g.col, g.row, c)
                })
                .collect()
        }
        None => vec![(0, 0, sprite.size.rect())],
    }
}

/// Sprites matériels dont l'octet Y de la table d'attributs vaudrait la
/// valeur qui **arrête** la lecture de la table : ce sprite et tous ceux de
/// numéro supérieur disparaîtraient, alors que le rendu de la scène les
/// montre. Tous les placements valides sont examinés, même hors de l'écran
/// (ils occupent la table d'attributs comme les autres) ; chaque tuile d'une
/// grille × couches est un sprite, à sa propre ligne.
///
/// - TMS9918A (MSX1, TI-99/4A, `v9938` faux) : **208 (&D0)** (MSX Red Book,
///   ch. 2, *Sprite Attribute Table* ; MSX2 Technical Handbook, ch. 4,
///   § 5.2.2) ; l'octet Y vaut la ligne du haut − 1 modulo 256
///   (`profiles::msx1::attribute_y`) : lignes 209 et −47 (`scene.tms-y208`,
///   ADR-074) ;
/// - V9938/V9958 en sprite mode 2 (MSX2, MSX2+, turbo R, `v9938` vrai) :
///   **216 (&D8)** (« setting this value to 216 (D8H) causes sprites after
///   this sprite plane not to be displayed », MSX2 Technical Handbook,
///   ch. 4, § 5.3.2 ; vérifié par `sprite-verify msx2-composite`) ; même
///   octet Y = ligne du haut − 1 (`profiles::msx2::attribute_y`) : lignes
///   217 et −39 (`scene.v9938-y216`, ADR-075). En mode 2, 208 est une valeur
///   ordinaire (ligne 209, visible sur 212 lignes).
fn y_terminator(
    project: &Project,
    mode: &crate::model::ModeProfile,
    scene: &sprite_core::Scene,
    base: Location,
    v9938: bool,
) -> Vec<Diagnostic> {
    let (terminator, code) = if v9938 {
        (crate::profiles::msx2::Y_TERMINATOR, "scene.v9938-y216")
    } else {
        (crate::profiles::msx1::Y_TERMINATOR, "scene.tms-y208")
    };
    let mut out = Vec::new();
    for (i, pl) in scene.placements.iter().enumerate() {
        let Some((_, sprite)) = project.sprite_by_id(pl.sprite) else {
            continue;
        };
        let mut seen = Vec::new();
        for (col, row, cell) in hardware_cells(mode, sprite) {
            let top = pl.at.y + cell.y;
            if crate::profiles::msx1::attribute_y(top) != terminator || seen.contains(&(col, row)) {
                continue;
            }
            seen.push((col, row));
            let (message, hint) = if v9938 {
                (
                    tr!(
                        "« {} », tuile ({col}, {row}) : ligne du haut {top}, l'octet Y de la table d'attributs vaudrait 216 (&D8), valeur qui arrête la lecture de la table en sprite mode 2 : ce sprite matériel et tous les suivants ne seraient pas affichés",
                        sprite.name
                    ),
                    t(
                        "décaler le placement d'une ligne ; un programme doit écrire 217 (sprite caché, sous les 212 lignes) pour un sprite qui tombe sur 216",
                    ),
                )
            } else {
                (
                    tr!(
                        "« {} », tuile ({col}, {row}) : ligne du haut {top}, l'octet Y de la table d'attributs vaudrait 208 (&D0), valeur qui arrête la lecture de la table : ce sprite matériel et tous les suivants ne seraient pas affichés",
                        sprite.name
                    ),
                    t(
                        "décaler le placement d'une ligne ; un programme doit écrire 209 (sprite caché) pour un sprite qui tombe sur 208",
                    ),
                )
            };
            out.push(diag(
                Severity::Error,
                code,
                message,
                Some(hint),
                Location {
                    placement: Some(i),
                    region: Some(Rect::new(pl.at.x + cell.x, top, cell.width, cell.height)),
                    ..base
                },
            ));
        }
    }
    out
}

/// Vrai si le sprite a une couche multicolore C64 (mode `hw-multicolor`, ou
/// couche `C64Multicolor` dans un mode composé).
fn has_c64_multicolor(mode: &crate::model::ModeProfile, sprite: &sprite_core::Sprite) -> bool {
    match mode.composition {
        Some(rule) => crate::compose::effective_stack(rule, sprite)
            .layers
            .iter()
            .any(|l| l.kind == sprite_core::LayerKind::C64Multicolor),
        None => mode.id == "hw-multicolor",
    }
}

/// `scene.c64-mc-shared` : les placements multicolores doivent demander les
/// mêmes `$D025` (index 1) et `$D026` (index 3), registres communs du VIC-II.
fn c64_shared_multicolor(
    project: &Project,
    mode: &'static crate::model::ModeProfile,
    placed: &[Resolved<'_>],
    base: Location,
) -> Vec<Diagnostic> {
    let mut first: Option<(&Resolved<'_>, HwColor, HwColor)> = None;
    let mut out = Vec::new();
    for p in placed.iter().filter(|p| has_c64_multicolor(mode, p.sprite)) {
        let ctx = ColorContext::for_sprite(mode, project, p.sprite);
        let code = |i: usize| ctx.codes.get(i).copied().unwrap_or(HwColor(0));
        let (a, b) = (code(1), code(3));
        match first {
            None => first = Some((p, a, b)),
            Some((f, fa, fb)) if (fa, fb) != (a, b) => out.push(diag(
                Severity::Error,
                "scene.c64-mc-shared",
                tr!(
                    "« {} » demande $D025 = {} et $D026 = {}, mais « {} » demande {} et {} : ces registres sont communs à tous les sprites multicolores",
                    p.sprite.name,
                    a.0,
                    b.0,
                    f.sprite.name,
                    fa.0,
                    fb.0
                ),
                Some(t("donner les mêmes couleurs partagées (entrées 1 et 3) aux sprites multicolores de la scène")),
                Location {
                    placement: Some(p.index),
                    ..base
                },
            )),
            Some(_) => {}
        }
    }
    out
}

/// Jeu de circuits d'un mode Amiga à sprites attachés (paires simples ou
/// colonnes juxtaposées) ; `None` pour les autres modes et machines.
fn amiga_attached_chipset(machine: &str, mode: &str) -> Option<AmigaChipset> {
    use crate::profiles::amiga::aga;
    match machine {
        "amiga-ocs" => {
            matches!(mode, "hw-sprite-attached" | "hw-composite").then_some(AmigaChipset::Ocs)
        }
        "amiga-aga" => (aga::layout(mode).is_some_and(|(_, attached)| attached)
            || aga::composite_width(mode).is_some())
        .then_some(AmigaChipset::Aga),
        _ => None,
    }
}

/// `scene.amiga-attached-colors` : les placements de sprites attachés de
/// l'Amiga doivent demander les mêmes couleurs aux index 1 à 15 : registres
/// 17–31 sur l'OCS/ECS (HRM, nœud 00C6), banque OSPRM sur l'AGA
/// (spécification AA, `BPLCON4`), table commune à toutes les paires
/// attachées.
fn amiga_shared_attached(
    project: &Project,
    mode: &'static crate::model::ModeProfile,
    chipset: AmigaChipset,
    placed: &[Resolved<'_>],
    base: Location,
) -> Vec<Diagnostic> {
    let mut first: Option<(&Resolved<'_>, Vec<HwColor>)> = None;
    let mut out = Vec::new();
    for p in placed {
        let ctx = ColorContext::for_sprite(mode, project, p.sprite);
        let codes: Vec<HwColor> = (1..16)
            .map(|i| ctx.codes.get(i).copied().unwrap_or(HwColor(0)))
            .collect();
        match &first {
            None => first = Some((p, codes)),
            Some((f, fc)) if *fc != codes => {
                let i = fc.iter().zip(&codes).position(|(a, b)| a != b).unwrap_or(0);
                let message = match chipset {
                    AmigaChipset::Ocs => tr!(
                        "« {} » demande COLOR{} = ${:03X}, mais « {} » demande ${:03X} : les registres 17–31 sont communs à toutes les paires de sprites attachés",
                        p.sprite.name,
                        17 + i,
                        codes[i].0,
                        f.sprite.name,
                        fc[i].0
                    ),
                    AmigaChipset::Aga => tr!(
                        "« {} » demande le registre OSPRM × 16 + {} = ${:06X}, mais « {} » demande ${:06X} : la banque OSPRM de BPLCON4 (registres 17–31 avec $0011) est commune à toutes les paires de sprites attachés",
                        p.sprite.name,
                        1 + i,
                        codes[i].0,
                        f.sprite.name,
                        fc[i].0
                    ),
                };
                out.push(diag(
                    Severity::Error,
                    "scene.amiga-attached-colors",
                    message,
                    Some(t("donner les mêmes couleurs (entrées 1 à 15) à tous les sprites attachés de la scène")),
                    Location {
                        placement: Some(p.index),
                        ..base
                    },
                ));
            }
            Some(_) => {}
        }
    }
    out
}

fn per_line(size: Size, placed: &[Resolved<'_>], max: u32, base: Location) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut run: Option<(i32, usize)> = None; // (première ligne, maximum atteint)
    let flush = |out: &mut Vec<Diagnostic>, start: i32, end: i32, worst: usize| {
        out.push(diag(
            Severity::Error,
            "scene.per-line",
            tr!("{worst} sprites sur les lignes {start}–{} (maximum {max} par ligne) : les sprites de plus faible priorité ne seront pas affichés",
                end - 1
            ),
            Some(t("décaler verticalement des sprites ou réduire leur nombre sur ces lignes")),
            Location {
                region: Some(Rect::new(0, start, size.width, (end - start) as u32)),
                ..base
            },
        ));
    };
    for y in 0..size.height as i32 {
        let n: usize = placed
            .iter()
            .filter(|p| y >= p.rect.y && y < p.rect.bottom())
            .map(|p| {
                p.row_channels
                    .get((y - p.rect.y) as usize)
                    .copied()
                    .unwrap_or(p.channels)
            })
            .sum();
        match (n > max as usize, run) {
            (true, None) => run = Some((y, n)),
            (true, Some((s, w))) => run = Some((s, w.max(n))),
            (false, Some((s, w))) => {
                flush(&mut out, s, y, w);
                run = None;
            }
            (false, None) => {}
        }
    }
    if let Some((s, w)) = run {
        flush(&mut out, s, size.height as i32, w);
    }
    out
}

fn composite_clash(
    project: &Project,
    mode: &'static crate::model::ModeProfile,
    size: Size,
    placed: &[Resolved<'_>],
    base: Location,
) -> Vec<Diagnostic> {
    let Some(constraint) = mode.screen_constraint() else {
        return Vec::new();
    };
    let kind = CompositeKind::for_mode(mode, constraint);
    // Codes matériels rencontrés (CompositeKind::Codes) : palette de scène.
    // Registres communs à l'écran (TED multicolore : $FF15, $FF16) : ceux
    // du premier sprite placé occupent les premières entrées, comme dans la
    // palette de chaque sprite (la validation du projet signale des
    // palettes aux registres communs différents).
    let mut codes: Vec<HwColor> = match (constraint, placed.first()) {
        (Constraint::SharedColorsPerBlock { shared, .. }, Some(p)) => {
            crate::validate::shared_codes(
                &ColorContext::for_sprite(mode, project, p.sprite),
                shared,
            )
        }
        _ => Vec::new(),
    };
    let Ok(mut composite) = Frame::new(size, 0) else {
        return Vec::new();
    };
    composite.ensure_mask();
    if let Some(m) = composite.mask.as_mut() {
        m.fill(false);
    }
    for p in placed.iter().rev() {
        let ctx = ColorContext::for_sprite(mode, project, p.sprite);
        for q in p.frame.size().rect().points() {
            if !p.frame.is_opaque(q, mode.transparency) {
                continue;
            }
            let Some(v) = p.frame.pixels.get(q) else {
                continue;
            };
            let value = match kind {
                CompositeKind::ClutIndex | CompositeKind::DirectColor => v,
                CompositeKind::Codes => {
                    let Some(code) = ctx.codes.get(v as usize).copied() else {
                        continue;
                    };
                    let idx = codes.iter().position(|c| *c == code).unwrap_or_else(|| {
                        codes.push(code);
                        codes.len() - 1
                    });
                    idx as u32
                }
            };
            composite.paint(
                Point::new(p.rect.x + q.x, p.rect.y + q.y),
                sprite_core::Ink::Color(value),
                Transparency::Mask,
            );
        }
    }
    let scene_ctx = match kind {
        CompositeKind::Codes => ColorContext::new(mode, &Palette::new("scène", codes), None),
        // Les index de CLUT renvoient à la palette (unique sur la machine) :
        // celle du premier sprite placé sert à nommer les couleurs.
        CompositeKind::ClutIndex => placed.first().map_or_else(
            || ColorContext::new(mode, &Palette::new("scène", Vec::new()), None),
            |p| ColorContext::for_sprite(mode, project, p.sprite),
        ),
        CompositeKind::DirectColor => {
            ColorContext::new(mode, &Palette::new("scène", Vec::new()), None)
        }
    };
    block_issues(constraint, &scene_ctx, &composite, Transparency::Mask)
        .into_iter()
        .map(|issue| scene_clash_diagnostic(&issue, base))
        .collect()
}

/// Ce que l'image assemblée d'une scène conserve de chaque pixel opaque :
/// la grandeur que la contrainte de l'écran examine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompositeKind {
    /// Rang du code matériel parmi les codes de la scène : les contraintes
    /// qui comptent des **couleurs** (Spectrum, blocs 8×1…) ne dépendent que
    /// de l'égalité des codes, quel que soit le sprite d'origine.
    Codes,
    /// Index de CLUT d'origine : la règle des moitiés du SAM (index / 8)
    /// porte sur l'index, qui désigne la même entrée de la CLUT matérielle
    /// pour tous les sprites ; de même le numéro de palette du IIGS
    /// (index / 16). Renuméroter ferait perdre la moitié ou la palette.
    ClutIndex,
    /// Couleur directe RGBA d'origine (YJK) : un mode direct n'a pas de
    /// codes indexés, la contrainte lit la couleur de chaque pixel.
    DirectColor,
}

impl CompositeKind {
    fn for_mode(mode: &crate::model::ModeProfile, constraint: Constraint) -> Self {
        if !mode.color.is_indexed() {
            Self::DirectColor
        } else if matches!(
            constraint,
            Constraint::BrightHalves { .. } | Constraint::LinePalette { .. }
        ) {
            // Index d'origine : la moitié de CLUT (SAM) ou le numéro de
            // palette (IIGS, index / 16 = palette du SCB) en dépend.
            Self::ClutIndex
        } else {
            Self::Codes
        }
    }
}

/// Diagnostic de scène pour une violation de bloc de l'image assemblée.
fn scene_clash_diagnostic(issue: &BlockIssue, base: Location) -> Diagnostic {
    let (x, y) = (issue.rect.x, issue.rect.y);
    let (message, suggestion) = match issue.problem {
        BlockProblem::YjkPartialMask => (
            tr!(
                "groupe YJK ({x}, {y}) de la scène partiellement couvert : la chrominance des sprites s'y mélangerait à celle du fond"
            ),
            t(
                "aligner les sprites sur des multiples de 4 pixels, avec des groupes entièrement opaques ou transparents",
            ),
        ),
        BlockProblem::YjkColors => (
            tr!(
                "groupe YJK ({x}, {y}) de la scène : les sprites qui s'y superposent ou s'y touchent n'ont pas de chrominance commune"
            ),
            t("déplacer un sprite ou harmoniser leurs couleurs"),
        ),
        BlockProblem::LinePalettes { count } => (
            tr!(
                "ligne {y} de la scène : les sprites qui s'y trouvent emploient {count} palettes ; le SCB d'une ligne n'en choisit qu'une"
            ),
            t(
                "décaler un sprite verticalement ou faire employer la même palette aux sprites de cette ligne",
            ),
        ),
        BlockProblem::BrightMix if issue.code.starts_with("sam.") => (
            tr!(
                "bloc ({x}, {y}) de la scène : les sprites qui s'y superposent ou s'y touchent mélangent les deux moitiés de la CLUT (index 0–7 et 8–15)"
            ),
            t("déplacer un sprite ou n'utiliser dans ce bloc que des index de la même moitié"),
        ),
        _ => (
            tr!(
                "color clash dans le bloc ({x}, {y}) de la scène : les sprites qui s'y superposent ou s'y touchent dépassent les couleurs permises"
            ),
            t("déplacer un sprite, harmoniser leurs couleurs ou aligner les sprites sur les blocs"),
        ),
    };
    diag(
        Severity::Error,
        "scene.attr-clash",
        message,
        Some(suggestion),
        Location {
            region: Some(issue.rect),
            ..base
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::default_palette;
    use sprite_core::{Ink, Placement, Scene, Sprite};

    fn project(machine: &str, mode_id: &str, n: usize) -> Project {
        let (_, mode) = find_mode(machine, mode_id).unwrap();
        let mut p = Project::new(
            "t",
            machine,
            mode_id,
            default_palette(mode),
            mode.default_size,
            0,
        )
        .unwrap();
        for i in 1..n {
            p.sheets[0]
                .sprites
                .push(Sprite::new(format!("s{i}"), mode.default_size, 0).unwrap());
        }
        p.assign_ids();
        p
    }

    fn place(p: &mut Project, ids: &[(u64, i32, i32)]) {
        let mut s = Scene::new("sc", Size::new(256, 192));
        for &(id, x, y) in ids {
            s.placements.push(Placement {
                sprite: id,
                anim: 0,
                frame: 0,
                at: Point::new(x, y),
                combine: false,
            });
        }
        p.scenes = vec![s];
    }

    /// Spectrum Next, sprites relatifs : une tuile ne compte que sur les 16
    /// lignes de sa rangée (limite de 100 sprites ×1 par ligne), et chaque
    /// tuile compte dans les 128 sprites.
    #[test]
    fn next_tiles_count_on_their_rows_only() {
        // 128×32 : 8 tuiles par rangée, 16 tuiles par objet.
        let mut p = project("spectrum-next", "hw-composite-8bit", 1);
        p.sheets[0].sprites[0] = Sprite::new("grand", Size::new(128, 32), 0xE3).unwrap();
        p.assign_ids();
        let id = p.sheets[0].sprites[0].id;
        // 12 objets décalés de 16 lignes : chaque ligne voit au plus
        // 2 × 8 = 16 tuiles ; 12 × 16 = 192 tuiles > 128 sprites.
        let ids: Vec<(u64, i32, i32)> = (0..12).map(|i| (id, 0, i * 16)).collect();
        place(&mut p, &ids);
        let d = validate_scene(&p, 0);
        assert!(
            d.iter().any(|d| d.code == "scene.too-many-sprites"),
            "{d:?}"
        );
        assert!(!d.iter().any(|d| d.code == "scene.per-line"), "{d:?}");
        // 13 objets sur les mêmes lignes : 13 × 8 = 104 tuiles > 100 sur
        // les lignes 0 à 15 seulement (la 2e rangée aussi : 104).
        let ids: Vec<(u64, i32, i32)> = (0..13).map(|_| (id, 0, 0)).collect();
        place(&mut p, &ids);
        let d = validate_scene(&p, 0);
        let per_line: Vec<_> = d.iter().filter(|d| d.code == "scene.per-line").collect();
        assert_eq!(per_line.len(), 1, "{d:?}");
        assert!(
            per_line[0].message.starts_with("104 sprites"),
            "{}",
            per_line[0].message
        );
        // Tailles différentes admises (motifs toujours 16×16).
        assert!(!d.iter().any(|d| d.code == "scene.uniform-size"));
    }

    /// MSX1 / TI-99/4A composés : un objet de N plans compte N sprites sur
    /// chacune de ses lignes (pixels transparents compris), y compris pour
    /// la limite de 4 par ligne.
    /// MSX2 composés (V9938) : un objet de N plans compte N sprites sur
    /// chacune de ses lignes, plans à CC = 1 compris (vérifié en émulateur,
    /// `sprite-verify msx2-composite`), pour la limite de 8 par ligne.
    #[test]
    fn v9938_composite_planes_count_per_line_cc_included() {
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let mut p = project(machine, "hw-composite", 3);
            p.sheets[0].sprites[0].layers = Some(crate::compose::v9938_or_stack());
            p.sheets[0].sprites[1].layers = Some(crate::compose::v9938_or_stack());
            // 4 + 4 + 1 sur des lignes disjointes deux à deux : accepté.
            place(&mut p, &[(1, 0, 10), (2, 40, 30), (3, 80, 60)]);
            assert!(
                validate_scene(&p, 0)
                    .iter()
                    .all(|d| d.severity != Severity::Error),
                "{machine}"
            );
            // Lignes 112 à 115 communes : 9 sprites (dont 6 à CC = 1).
            place(&mut p, &[(1, 40, 100), (2, 80, 108), (3, 120, 112)]);
            let d = validate_scene(&p, 0);
            let pl = d.iter().find(|d| d.code == "scene.per-line").unwrap();
            assert_eq!(pl.location.region, Some(Rect::new(0, 112, 256, 4)));
            assert!(pl.message.starts_with('9'), "{}", pl.message);
        }
    }

    #[test]
    fn tms_composite_planes_count_per_line() {
        use sprite_core::{LayerKind, LayerStack};
        for machine in ["msx1", "ti99"] {
            let mut p = project(machine, "hw-composite", 2);
            p.sheets[0].sprites[0].layers = Some(LayerStack::new(
                (1..=3).map(|slot| LayerKind::TmsPlane { slot }),
            ));
            p.sheets[0].sprites[1].layers = Some(LayerStack::new(
                (1..=2).map(|slot| LayerKind::TmsPlane { slot }),
            ));
            // 3 + 2 plans sur des lignes disjointes : accepté.
            place(&mut p, &[(1, 0, 10), (2, 40, 30)]);
            assert!(
                validate_scene(&p, 0)
                    .iter()
                    .all(|d| d.severity != Severity::Error),
                "{machine}"
            );
            // Lignes 20 à 25 communes : 5 sprites, le 5e n'est pas affiché.
            place(&mut p, &[(1, 0, 10), (2, 40, 20)]);
            let d = validate_scene(&p, 0);
            let pl = d.iter().find(|d| d.code == "scene.per-line").unwrap();
            assert_eq!(pl.location.region, Some(Rect::new(0, 20, 256, 6)));
            assert!(pl.message.starts_with('5'), "{}", pl.message);
        }
    }

    /// Grille × couches du TMS9918A (ADR-074) : chaque tuile occupée compte
    /// dans les 32 sprites et sur les lignes de sa rangée seulement ; la
    /// taille commune est celle des tuiles (16×16 pour 32×32 et 16×16).
    #[test]
    fn tms_grid_tiles_count_per_row_and_tile_size_is_global() {
        use sprite_core::{LayerKind, LayerStack};
        for machine in ["msx1", "ti99"] {
            let mut p = project(machine, "hw-composite", 2);
            let size = Size::new(32, 32);
            let s = &mut p.sheets[0].sprites[0];
            s.size = size;
            s.layers = Some(LayerStack::new([LayerKind::TmsPlane { slot: 1 }]));
            let mut f = sprite_core::Frame::new(size, 0).unwrap();
            // Rangée 0 : 2 tuiles ; rangée 1 : 1 tuile.
            for (x, y) in [(0, 0), (20, 0), (0, 20)] {
                f.pixels.set(Point::new(x, y), 1);
            }
            s.animations[0].frames[0] = f;
            let (_, mode) = crate::catalog::find_mode(machine, "hw-composite").unwrap();
            assert_eq!(crate::compose::channels(mode, &p.sheets[0].sprites[0]), 3);
            // L'objet en (0, 10) (rangée 0 sur les lignes 10–25, rangée 1 sur
            // 26–41) et un objet 16×16 de 2 plans en (100, 30) : 1 + 2 = 3
            // sprites sur les lignes 30–41, accepté.
            p.sheets[0].sprites[1].layers = Some(LayerStack::new(
                (1..=2).map(|slot| LayerKind::TmsPlane { slot }),
            ));
            place(&mut p, &[(1, 0, 10), (2, 100, 30)]);
            let d = validate_scene(&p, 0);
            assert!(d.iter().all(|d| d.severity != Severity::Error), "{d:?}");
            // Un troisième objet de 2 plans sur la rangée 0 : 2 + 2 + 2 = 6
            // sprites sur les lignes 12–25.
            let copy = p.sheets[0].sprites[1].clone();
            p.sheets[0].sprites.push(copy);
            p.sheets[0].sprites[2].id = 3;
            place(&mut p, &[(1, 0, 10), (2, 100, 10), (3, 150, 12)]);
            let d = validate_scene(&p, 0);
            let pl = d.iter().find(|d| d.code == "scene.per-line").unwrap();
            assert_eq!(pl.location.region, Some(Rect::new(0, 12, 256, 14)));
            assert!(pl.message.starts_with('6'), "{}", pl.message);
            // Taille commune : 32×32 (tuiles 16×16) et 16×16 : accepté ;
            // 24×16 (tuiles 8×8) : refusé.
            assert!(!d.iter().any(|d| d.code == "scene.uniform-size"));
            p.sheets[0].sprites[1].size = Size::new(24, 16);
            for f in p.sheets[0].sprites[1].animations[0].frames.iter_mut() {
                *f = sprite_core::Frame::new(Size::new(24, 16), 0).unwrap();
            }
            let d = validate_scene(&p, 0);
            assert!(d.iter().any(|d| d.code == "scene.uniform-size"), "{d:?}");
            let r = crate::validate::validate_project(&p);
            assert!(
                r.diagnostics
                    .iter()
                    .any(|d| d.code == "project.uniform-size"
                        && d.message.contains("16×16")
                        && d.message.contains("8×8")),
                "{:?}",
                r.diagnostics
            );
        }
    }

    /// TMS9918A : un sprite matériel (tuile comprise) dont l'octet Y vaudrait
    /// 208 (&D0) arrête la table d'attributs : erreur `scene.tms-y208`.
    #[test]
    fn tms_y_208_terminator_is_refused_for_every_tile() {
        use sprite_core::{LayerKind, LayerStack};
        // Sprite simple : ligne du haut 209 → octet Y 208.
        let mut p = project("msx1", "hw-sprite", 1);
        place(&mut p, &[(1, 10, 209)]);
        let d = validate_scene(&p, 0);
        let y = d.iter().find(|d| d.code == "scene.tms-y208").unwrap();
        assert_eq!(y.severity, Severity::Error);
        assert_eq!(y.location.placement, Some(0));
        place(&mut p, &[(1, 10, 208)]);
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.tms-y208")
        );
        place(&mut p, &[(1, 10, -47)]);
        assert!(
            validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.tms-y208")
        );
        // Grille : la tuile de la rangée 1 d'un objet placé en y = 193 a sa
        // ligne du haut en 209 ; la rangée 0 (ligne 193) non.
        let mut p = project("ti99", "hw-composite", 1);
        let size = Size::new(16, 32);
        let s = &mut p.sheets[0].sprites[0];
        s.size = size;
        s.layers = Some(LayerStack::new([LayerKind::TmsPlane { slot: 1 }]));
        let mut f = sprite_core::Frame::new(size, 0).unwrap();
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(0, 16), 1);
        s.animations[0].frames[0] = f;
        place(&mut p, &[(1, 30, 193)]);
        let d = validate_scene(&p, 0);
        let y: Vec<_> = d.iter().filter(|d| d.code == "scene.tms-y208").collect();
        assert_eq!(y.len(), 1, "{d:?}");
        assert_eq!(y[0].location.region, Some(Rect::new(30, 209, 16, 16)));
        assert!(y[0].message.contains("tuile (0, 1)"), "{}", y[0].message);
        // Rangée 1 vide (tuile omise) : aucun sprite, aucune erreur.
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(0, 16), 0);
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.tms-y208")
        );
        // Autres machines : sans objet.
        let mut c = project("c64", "hw-hires", 1);
        place(&mut c, &[(1, 10, 209)]);
        assert!(
            !validate_scene(&c, 0)
                .iter()
                .any(|d| d.code == "scene.tms-y208")
        );
    }

    /// Grille × couches du V9938 (ADR-075) : chaque tuile occupée compte
    /// dans les 32 sprites et sur les lignes de sa rangée seulement (8 par
    /// ligne) ; la taille commune est celle des tuiles.
    #[test]
    fn v9938_grid_tiles_count_per_row_and_tile_size_is_global() {
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        for machine in ["msx2", "msx2plus", "msx-turbo-r"] {
            let mut p = project(machine, "hw-composite", 2);
            let size = Size::new(64, 32);
            let s = &mut p.sheets[0].sprites[0];
            s.size = size;
            s.layers = Some(LayerStack::new([LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::Overlay,
            }]));
            let mut f = sprite_core::Frame::new(size, 0).unwrap();
            // Rangée 0 : 4 tuiles ; rangée 1 : 1 tuile.
            for (x, y) in [(0, 0), (16, 0), (32, 0), (48, 0), (0, 20)] {
                f.pixels.set(Point::new(x, y), 5);
            }
            s.animations[0].frames[0] = f;
            let (_, mode) = crate::catalog::find_mode(machine, "hw-composite").unwrap();
            assert_eq!(crate::compose::channels(mode, &p.sheets[0].sprites[0]), 5);
            // Objet 16×16 de 4 plans en OU : 4 + 4 = 8 sprites sur les lignes
            // 10–25, accepté.
            p.sheets[0].sprites[1].layers = Some(crate::compose::v9938_or_stack());
            place(&mut p, &[(1, 0, 10), (2, 100, 10)]);
            let d = validate_scene(&p, 0);
            assert!(d.iter().all(|d| d.severity != Severity::Error), "{d:?}");
            // Un 9ᵉ sprite (sprite simple de 16×16 en OU 1 plan) : refusé.
            let mut extra = p.sheets[0].sprites[1].clone();
            extra.id = 3;
            extra.layers = None;
            p.sheets[0].sprites.push(extra);
            place(&mut p, &[(1, 0, 10), (2, 100, 10), (3, 150, 12)]);
            let d = validate_scene(&p, 0);
            let pl = d.iter().find(|d| d.code == "scene.per-line").unwrap();
            assert_eq!(pl.location.region, Some(Rect::new(0, 12, 256, 14)));
            assert!(pl.message.starts_with('9'), "{}", pl.message);
            // Taille commune : 64×32 (tuiles 16×16) et 16×16 acceptés, 24×16
            // (tuiles 8×8) refusé.
            assert!(!d.iter().any(|d| d.code == "scene.uniform-size"));
            p.sheets[0].sprites[1].size = Size::new(24, 16);
            for f in p.sheets[0].sprites[1].animations[0].frames.iter_mut() {
                *f = sprite_core::Frame::new(Size::new(24, 16), 0).unwrap();
            }
            let d = validate_scene(&p, 0);
            assert!(d.iter().any(|d| d.code == "scene.uniform-size"), "{d:?}");
        }
    }

    /// V9938 en sprite mode 2 : c'est l'octet Y 216 (&D8) qui arrête la
    /// table (`scene.v9938-y216`), pour les sprites simples et chaque
    /// tuile ; 208 y est une valeur ordinaire.
    #[test]
    fn v9938_y_216_terminator_is_refused_for_every_tile() {
        use sprite_core::{LayerKind, LayerStack, V9938Combine};
        let mut p = project("msx2", "hw-sprite-m2", 1);
        place(&mut p, &[(1, 10, 217)]);
        let d = validate_scene(&p, 0);
        let y = d.iter().find(|d| d.code == "scene.v9938-y216").unwrap();
        assert_eq!(y.severity, Severity::Error);
        assert!(y.message.contains("216 (&D8)"), "{}", y.message);
        // 209 (octet 208) : valeur ordinaire en mode 2, ni 216 ni 208.
        place(&mut p, &[(1, 10, 209)]);
        let d = validate_scene(&p, 0);
        assert!(
            !d.iter()
                .any(|d| d.code == "scene.v9938-y216" || d.code == "scene.tms-y208")
        );
        place(&mut p, &[(1, 10, -39)]);
        assert!(
            validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.v9938-y216")
        );
        // Grille : la rangée 1 d'un objet placé en y = 201 a sa ligne du haut
        // en 217.
        for machine in ["msx2plus", "msx-turbo-r"] {
            let mut p = project(machine, "hw-composite", 1);
            let size = Size::new(16, 32);
            let s = &mut p.sheets[0].sprites[0];
            s.size = size;
            s.layers = Some(LayerStack::new([LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::Overlay,
            }]));
            let mut f = sprite_core::Frame::new(size, 0).unwrap();
            f.pixels.set(Point::new(0, 0), 4);
            f.pixels.set(Point::new(0, 16), 4);
            s.animations[0].frames[0] = f;
            place(&mut p, &[(1, 30, 201)]);
            let d = validate_scene(&p, 0);
            let y: Vec<_> = d.iter().filter(|d| d.code == "scene.v9938-y216").collect();
            assert_eq!(y.len(), 1, "{d:?}");
            assert_eq!(y[0].location.region, Some(Rect::new(30, 217, 16, 16)));
            assert!(y[0].message.contains("tuile (0, 1)"), "{}", y[0].message);
        }
    }

    #[test]
    fn msx1_four_per_line_ok_five_refused() {
        let mut p = project("msx1", "hw-sprite", 5);
        place(&mut p, &[(1, 0, 10), (2, 20, 10), (3, 40, 10), (4, 60, 10)]);
        assert!(
            validate_scene(&p, 0)
                .iter()
                .all(|d| d.severity != Severity::Error)
        );
        place(
            &mut p,
            &[
                (1, 0, 10),
                (2, 20, 12),
                (3, 40, 14),
                (4, 60, 10),
                (5, 80, 20),
            ],
        );
        let d = validate_scene(&p, 0);
        let line = d.iter().find(|d| d.code == "scene.per-line").unwrap();
        // Les 5 sprites 16×16 se chevauchent sur les lignes 20 à 25.
        assert_eq!(line.location.region, Some(Rect::new(0, 20, 256, 6)));
        assert_eq!(line.location.scene, Some(0));
    }

    #[test]
    fn c64_composite_counts_one_channel_per_layer() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = project("c64", "hw-composite", 3);
        // Trois couches pour le premier sprite, deux pour le second.
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 2 },
        ]));
        p.sheets[0].sprites[1].layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        // 3 + 2 + 1 + 2 = 8 canaux : accepté.
        place(&mut p, &[(1, 0, 0), (2, 30, 0), (3, 60, 0), (2, 90, 0)]);
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.too-many-sprites")
        );
        // Un sprite de 3 couches de plus : 11 canaux pour 8.
        place(
            &mut p,
            &[(1, 0, 0), (2, 30, 0), (3, 60, 0), (2, 90, 0), (1, 120, 0)],
        );
        let d = validate_scene(&p, 0);
        let too_many = d
            .iter()
            .find(|d| d.code == "scene.too-many-sprites")
            .unwrap();
        assert!(too_many.message.contains("11"), "{}", too_many.message);
    }

    /// Grille × couches du C64 (ADR-073) : chaque tuile occupée compte pour
    /// un sprite matériel dans la scène, les tuiles vides non.
    #[test]
    fn c64_grid_counts_one_channel_per_occupied_tile() {
        use sprite_core::{LayerKind, LayerStack};
        let mut p = project("c64", "hw-composite", 2);
        let size = Size::new(48, 42);
        let s = &mut p.sheets[0].sprites[0];
        s.size = size;
        s.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
        let mut f = sprite_core::Frame::new(size, 0).unwrap();
        // Trois tuiles occupées sur quatre.
        for (x, y) in [(0, 0), (30, 0), (0, 30)] {
            f.pixels.set(Point::new(x, y), 4);
        }
        s.animations[0].frames[0] = f;
        let (_, mode) = crate::catalog::find_mode("c64", "hw-composite").unwrap();
        assert_eq!(crate::compose::channels(mode, &p.sheets[0].sprites[0]), 3);
        // 3 + 3 + 1 + 1 = 8 : accepté ; 3 + 3 + 3 = 9 : refusé.
        place(&mut p, &[(1, 0, 0), (1, 60, 0), (2, 120, 0), (2, 150, 0)]);
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.too-many-sprites")
        );
        place(&mut p, &[(1, 0, 0), (1, 60, 0), (1, 120, 0)]);
        let d = validate_scene(&p, 0);
        let too_many = d
            .iter()
            .find(|d| d.code == "scene.too-many-sprites")
            .unwrap();
        assert!(too_many.message.contains('9'), "{}", too_many.message);
    }

    #[test]
    fn c64_shared_multicolor_registers() {
        let mut p = project("c64", "hw-composite", 2);
        place(&mut p, &[(1, 0, 0), (2, 40, 0)]);
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.c64-mc-shared")
        );
        // Second sprite sur une autre palette dont $D026 diffère.
        let mut other = p.palettes[0].clone();
        other.entries[3] = HwColor(5);
        p.palettes.push(other);
        p.sheets[0].sprites[1].palette = 1;
        let d = validate_scene(&p, 0);
        let shared = d.iter().find(|d| d.code == "scene.c64-mc-shared").unwrap();
        assert_eq!(shared.location.placement, Some(1));
        // Un sprite composé de couches haute résolution seules n'est pas
        // multicolore : pas de conflit.
        p.sheets[0].sprites[1].layers = Some(sprite_core::LayerStack::new([
            sprite_core::LayerKind::C64Hires { slot: 1 },
        ]));
        assert!(
            !validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.c64-mc-shared")
        );
        // Même règle dans le mode multicolore simple.
        let mut m = project("c64", "hw-multicolor", 2);
        let mut other = m.palettes[0].clone();
        other.entries[1] = HwColor(2);
        m.palettes.push(other);
        m.sheets[0].sprites[1].palette = 1;
        place(&mut m, &[(1, 0, 0), (2, 40, 0)]);
        assert!(
            validate_scene(&m, 0)
                .iter()
                .any(|d| d.code == "scene.c64-mc-shared")
        );
    }

    /// Amiga : une colonne attachée occupe deux canaux (4 colonnes au plus en
    /// tout) ; la table 17–31 est commune à toutes les paires attachées.
    #[test]
    fn amiga_attached_columns_channels_and_shared_colours() {
        let mut p = project("amiga-ocs", "hw-composite", 2);
        // Deux objets de 32 pixels (2 colonnes chacun) : 8 canaux, admis.
        place(&mut p, &[(1, 0, 0), (2, 100, 0)]);
        let d = validate_scene(&p, 0);
        assert!(
            !d.iter().any(|d| d.code == "scene.too-many-sprites"),
            "{d:?}"
        );
        // Un troisième objet : 12 canaux pour 8.
        p.sheets[0]
            .sprites
            .push(Sprite::new("s3", Size::new(16, 16), 0).unwrap());
        p.assign_ids();
        place(&mut p, &[(1, 0, 0), (2, 100, 0), (3, 200, 0)]);
        let d = validate_scene(&p, 0);
        let too_many = d
            .iter()
            .find(|d| d.code == "scene.too-many-sprites")
            .unwrap();
        assert!(too_many.message.contains("10"), "{}", too_many.message);
        assert!(!d.iter().any(|d| d.code == "scene.amiga-attached-colors"));
        // Une autre palette pour le second sprite : registres en conflit.
        let mut other = p.palettes[0].clone();
        other.entries[4] = HwColor(0x123);
        p.palettes.push(other);
        p.sheets[0].sprites[1].palette = 1;
        let d = validate_scene(&p, 0);
        let shared = d
            .iter()
            .find(|d| d.code == "scene.amiga-attached-colors")
            .unwrap();
        assert_eq!(shared.location.placement, Some(1));
        assert!(shared.message.contains("COLOR20"), "{}", shared.message);
        // Même règle pour les sprites attachés simples.
        let mut a = project("amiga-ocs", "hw-sprite-attached", 2);
        let mut other = a.palettes[0].clone();
        other.entries[15] = HwColor(0x321);
        a.palettes.push(other);
        a.sheets[0].sprites[1].palette = 1;
        place(&mut a, &[(1, 0, 0), (2, 40, 0)]);
        assert!(
            validate_scene(&a, 0)
                .iter()
                .any(|d| d.code == "scene.amiga-attached-colors")
        );
        // Sprites simples : chaque paire a ses registres, pas de conflit.
        let mut simple = project("amiga-ocs", "hw-sprite", 2);
        let mut other = simple.palettes[0].clone();
        other.entries[1] = HwColor(0x321);
        simple.palettes.push(other);
        simple.sheets[0].sprites[1].palette = 1;
        place(&mut simple, &[(1, 0, 0), (2, 40, 0)]);
        assert!(
            !validate_scene(&simple, 0)
                .iter()
                .any(|d| d.code == "scene.amiga-attached-colors")
        );
    }

    /// Amiga AGA (ADR-063) : colonnes de 32 pixels, deux canaux chacune ;
    /// banque OSPRM commune à toutes les paires attachées (colonnes et
    /// paires simples attachées), couleurs 24 bits ; sprites simples libres.
    #[test]
    fn aga_attached_columns_channels_and_shared_bank() {
        // Taille par défaut 64×16 : 2 colonnes de 32 pixels par objet.
        let mut p = project("amiga-aga", "hw-composite-32", 3);
        place(&mut p, &[(1, 0, 0), (2, 100, 0)]);
        let d = validate_scene(&p, 0);
        assert!(
            !d.iter()
                .any(|d| d.code == "scene.too-many-sprites"
                    || d.code == "scene.amiga-attached-colors"),
            "{d:?}"
        );
        place(&mut p, &[(1, 0, 0), (2, 100, 0), (3, 0, 100)]);
        assert!(
            validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.too-many-sprites")
        );
        place(&mut p, &[(1, 0, 0), (2, 100, 0)]);
        let mut other = p.palettes[0].clone();
        other.entries[6] = HwColor(0x12_34_56);
        p.palettes.push(other);
        p.sheets[0].sprites[1].palette = 1;
        let d = validate_scene(&p, 0);
        let shared = d
            .iter()
            .find(|d| d.code == "scene.amiga-attached-colors")
            .unwrap();
        assert_eq!(shared.location.placement, Some(1));
        assert!(
            shared.message.contains("OSPRM × 16 + 6 = $123456"),
            "{}",
            shared.message
        );
        // Paires attachées simples de 64 pixels : même règle.
        let mut a = project("amiga-aga", "hw-sprite-attached-64", 2);
        let mut other = a.palettes[0].clone();
        other.entries[15] = HwColor(0x65_43_21);
        a.palettes.push(other);
        a.sheets[0].sprites[1].palette = 1;
        place(&mut a, &[(1, 0, 0), (2, 80, 0)]);
        assert!(
            validate_scene(&a, 0)
                .iter()
                .any(|d| d.code == "scene.amiga-attached-colors")
        );
        // Sprites simples : chaque paire a ses registres.
        let mut simple = project("amiga-aga", "hw-sprite-32", 2);
        let mut other = simple.palettes[0].clone();
        other.entries[1] = HwColor(0x65_43_21);
        simple.palettes.push(other);
        simple.sheets[0].sprites[1].palette = 1;
        place(&mut simple, &[(1, 0, 0), (2, 40, 0)]);
        assert!(
            !validate_scene(&simple, 0)
                .iter()
                .any(|d| d.code == "scene.amiga-attached-colors")
        );
    }

    #[test]
    fn combine_warnings() {
        let mut p = project("msx1", "hw-sprite", 2);
        place(&mut p, &[(1, 0, 0), (2, 4, 4)]);
        p.scenes[0].placements[1].combine = true;
        assert!(
            validate_scene(&p, 0)
                .iter()
                .any(|d| d.code == "scene.combine-unsupported")
        );
        let mut q = project("msx2", "hw-sprite-m2", 2);
        place(&mut q, &[(1, 0, 0), (2, 4, 4)]);
        q.scenes[0].placements[0].combine = true;
        assert!(
            validate_scene(&q, 0)
                .iter()
                .any(|d| d.code == "scene.combine-first")
        );
        q.scenes[0].placements[0].combine = false;
        q.scenes[0].placements[1].combine = true;
        assert!(
            validate_scene(&q, 0)
                .iter()
                .all(|d| !d.code.starts_with("scene.combine"))
        );
    }

    #[test]
    fn c64_total_limit() {
        let mut p = project("c64", "hw-hires", 1);
        let ids: Vec<(u64, i32, i32)> = (0..9).map(|i| (1, i * 30, 0)).collect();
        place(&mut p, &ids);
        let d = validate_scene(&p, 0);
        assert!(d.iter().any(|d| d.code == "scene.too-many-sprites"));
        // Le C64 n'a pas de limite par ligne inférieure à 8 : pas d'erreur par ligne.
        assert!(!d.iter().any(|d| d.code == "scene.per-line"));
    }

    #[test]
    fn missing_references_are_reported() {
        let mut p = project("msx1", "hw-sprite", 1);
        place(&mut p, &[(42, 0, 0)]);
        p.scenes[0].placements.push(Placement {
            sprite: 1,
            anim: 0,
            frame: 3,
            at: Point::new(0, 0),
            combine: false,
        });
        let codes: Vec<_> = validate_scene(&p, 0).iter().map(|d| d.code).collect();
        assert_eq!(codes, vec!["scene.missing-sprite", "scene.missing-frame"]);
    }

    #[test]
    fn iigs_one_palette_per_screen_line() {
        let mut p = project("apple2gs", "sw-shr320-scb", 2);
        // Sprite 1 en palette 0, sprite 2 en palette 1.
        for (i, v) in [(0usize, 1u32), (1, 23)] {
            let f = &mut p.sheets[0].sprites[i].animations[0].frames[0];
            for q in Size::new(16, 16).rect().points() {
                f.paint(q, Ink::Color(v), Transparency::Mask);
            }
        }
        // Lignes différentes : conforme.
        place(&mut p, &[(1, 0, 0), (2, 40, 16)]);
        assert!(
            validate_scene(&p, 0).is_empty(),
            "{:?}",
            validate_scene(&p, 0)
        );
        // Mêmes lignes (10–25), côte à côte : deux palettes sur une ligne.
        place(&mut p, &[(1, 0, 10), (2, 40, 10)]);
        let d = validate_scene(&p, 0);
        assert_eq!(
            d.iter().filter(|d| d.code == "scene.attr-clash").count(),
            16,
            "{d:?}"
        );
        assert!(d[0].message.contains("2 palettes"), "{}", d[0].message);
        // Même palette côte à côte : conforme.
        let f = &mut p.sheets[0].sprites[1].animations[0].frames[0];
        for q in Size::new(16, 16).rect().points() {
            f.paint(q, Ink::Color(7), Transparency::Mask);
        }
        assert!(validate_scene(&p, 0).is_empty());
    }

    #[test]
    fn spectrum_composite_clash_and_alignment() {
        let mut p = project("zx-spectrum", "sw-attr8x8", 2);
        // Sprite 1 : rouge opaque 16×16 ; sprite 2 : vert opaque.
        for (i, colour) in [(0usize, 2u32), (1, 4)] {
            let f = &mut p.sheets[0].sprites[i].animations[0].frames[0];
            for q in Size::new(16, 16).rect().points() {
                f.paint(q, Ink::Color(colour), Transparency::Mask);
            }
        }
        // Côte à côte, alignés : pas de clash.
        place(&mut p, &[(1, 0, 0), (2, 16, 0)]);
        assert!(validate_scene(&p, 0).is_empty());
        // Non aligné : rouge + vert dans un même bloc = 2 couleurs, permis,
        // mais le placement est signalé.
        place(&mut p, &[(1, 0, 0), (2, 12, 0)]);
        let d = validate_scene(&p, 0);
        assert!(d.iter().any(|d| d.code == "scene.unaligned"));
        assert!(!d.iter().any(|d| d.code == "scene.attr-clash"));
        // Un 3ᵉ sprite jaune dans le même bloc → clash.
        let mut copy = p.sheets[0].sprites[0].clone();
        copy.id = 0;
        p.sheets[0].sprites.push(copy);
        p.assign_ids();
        let f = &mut p.sheets[0].sprites[2].animations[0].frames[0];
        for q in Size::new(16, 16).rect().points() {
            f.paint(q, Ink::Color(6), Transparency::Mask);
        }
        // Rouge devant (x −6..9), vert (12..27), jaune derrière (8..23) : le
        // bloc x 8..15 voit rouge (8–9), jaune (10–11) et vert (12–15).
        place(&mut p, &[(1, -6, 0), (2, 12, 0), (3, 8, 0)]);
        let d = validate_scene(&p, 0);
        let clash = d.iter().find(|d| d.code == "scene.attr-clash").unwrap();
        assert_eq!(clash.location.region, Some(Rect::new(8, 0, 8, 8)));
    }

    /// Peint la frame 0 du sprite `i` : `f(x, y)` donne la valeur du pixel,
    /// ou `None` pour un pixel transparent (masque).
    fn fill(p: &mut Project, i: usize, f: impl Fn(i32, i32) -> Option<u32>) {
        let frame = &mut p.sheets[0].sprites[i].animations[0].frames[0];
        for q in frame.size().rect().points() {
            let ink = f(q.x, q.y).map_or(Ink::Erase, Ink::Color);
            frame.paint(q, ink, Transparency::Mask);
        }
    }

    fn clashes(p: &Project) -> Vec<Diagnostic> {
        validate_scene(p, 0)
            .into_iter()
            .filter(|d| d.code == "scene.attr-clash")
            .collect()
    }

    #[test]
    fn sam_scene_checks_clut_halves_across_sprites() {
        // MODE 2 : cellules 8×1, deux index de la même moitié de la CLUT.
        let mut p = project("sam-coupe", "sw-mode2", 2);
        // Sprite 1 : index 2 sur ses 4 premières colonnes, transparent ailleurs.
        fill(&mut p, 0, |x, _| (x < 4).then_some(2));
        // Sprite 2 : index 5 (même moitié que 2) partout.
        fill(&mut p, 1, |_, _| Some(5));
        // Sprite 2 juste à droite des 4 colonnes du sprite 1, dans la même
        // cellule : 2 et 5 cohabitent, c'est permis.
        place(&mut p, &[(1, 0, 0), (2, 4, 0)]);
        assert!(clashes(&p).is_empty(), "{:?}", validate_scene(&p, 0));
        // Index 10 (autre moitié) : 2 et 10 dans la même cellule. Avant la
        // correction, la renumérotation des codes masquait ce conflit.
        fill(&mut p, 1, |_, _| Some(10));
        let c = clashes(&p);
        assert_eq!(
            c.first().and_then(|d| d.location.region),
            Some(Rect::new(0, 0, 8, 1))
        );
        assert!(
            c[0].message.contains("moitiés de la CLUT"),
            "{}",
            c[0].message
        );
    }

    #[test]
    fn sam_scene_with_many_indices_has_no_false_clash() {
        // L'ancienne image assemblée numérotait les codes par ordre de
        // rencontre (placements du dernier au premier). Sept sprites d'index
        // 2 à 8, chacun seul dans sa cellule, prenaient les rangs 0 à 6 ; la
        // cellule (0, 0) qui réunit les index 1 et 0 (même moitié) recevait
        // les rangs 8 et 7, de moitiés différentes : fausse alerte.
        let mut p = project("sam-coupe", "sw-mode2", 9);
        fill(&mut p, 0, |x, y| (x < 4 && y == 0).then_some(1));
        fill(&mut p, 1, |x, y| (x < 4 && y == 0).then_some(0));
        for i in 2..9 {
            fill(&mut p, i, |x, y| (x < 8 && y == 0).then_some(i as u32));
        }
        let mut ids = vec![(1, 0, 0), (2, 4, 0)];
        ids.extend((2..9i32).map(|i| (i as u64 + 1, 16 * i, 0)));
        place(&mut p, &ids);
        assert!(clashes(&p).is_empty(), "{:?}", clashes(&p));
        // Témoin : l'index 9 (autre moitié) à la place du 0 est bien refusé.
        fill(&mut p, 1, |x, y| (x < 4 && y == 0).then_some(9));
        assert_eq!(clashes(&p).len(), 1);
    }

    #[test]
    fn yjk_scene_checks_groups_of_the_composite() {
        use crate::model::expand_level;
        let rgb5 = |r: u32, g: u32, b: u32| {
            sprite_core::Rgba8::rgb(expand_level(r, 5), expand_level(g, 5), expand_level(b, 5))
                .to_u32()
        };
        let (red, cyan) = (rgb5(31, 0, 0), rgb5(0, 31, 31));
        let mut p = project("msx2plus", "sw-yjk", 2);
        // Sprite 1 : rouge sur les 2 premières colonnes seulement.
        fill(&mut p, 0, |x, _| (x < 2).then_some(red));
        // Sprite 2 : rouge partout.
        fill(&mut p, 1, |_, _| Some(red));
        // Même position : le groupe (0, y) est rouge, rouge, rouge, rouge.
        place(&mut p, &[(1, 0, 0), (2, 0, 0)]);
        assert!(clashes(&p).is_empty(), "{:?}", clashes(&p));
        // Sprite 2 cyan : rouge, rouge, cyan, cyan n'ont pas de chrominance
        // commune. Avant la correction, l'image assemblée restait vide.
        fill(&mut p, 1, |_, _| Some(cyan));
        let c = clashes(&p);
        assert!(!c.is_empty());
        assert_eq!(c[0].location.region, Some(Rect::new(0, 0, 4, 1)));
        assert!(
            c[0].message.contains("chrominance commune"),
            "{}",
            c[0].message
        );
        // Sprite opaque non aligné sur 4 pixels : ses groupes sont à cheval
        // et partiellement couverts.
        fill(&mut p, 1, |_, _| Some(red));
        place(&mut p, &[(2, 2, 0)]);
        let d = validate_scene(&p, 0);
        assert!(d.iter().any(|d| d.code == "scene.unaligned"));
        let c = clashes(&p);
        assert!(
            c.iter()
                .any(|d| d.message.contains("partiellement couvert")),
            "{c:?}"
        );
    }
}
