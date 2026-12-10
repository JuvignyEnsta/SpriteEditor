//! # sprite-render — rendu pixel-perfect sans interface graphique
//!
//! Produit des images RGBA ([`Image`]) à partir du modèle :
//!
//! - [`render_frame`] : une frame seule (pixels transparents à alpha 0) ;
//! - [`render_view`] : vue d'édition composée — fond (damier/uni), images
//!   fantômes de la **table lumineuse** (onion skin), frame courante ;
//! - [`Image::scaled`] : agrandissement entier au plus proche voisin, avec
//!   ratio de pixel éventuel.
//!
//! Le rendu ne modifie **jamais** le projet : la table lumineuse et le fond
//! sont des aides visuelles absentes des exports.
//!
//! Sprites composés ([`LayerView`]) : la vue d'édition peut masquer des
//! couches, ou montrer l'**aperçu matériel** — couches décomposées par
//! `sprite_hardware::compose`, empilées selon la priorité du circuit — avec
//! les pixels qui diffèrent de l'image éditée surlignés en magenta (ce qui
//! n'arrive que sur une frame non représentable).

use sprite_core::{CoreError, Frame, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_hardware::{ColorContext, ModeProfile};
use sprite_i18n::tr;

/// Image RGBA 8 bits, ligne par ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Taille en pixels.
    pub size: Size,
    /// Pixels (`size.area()` éléments).
    pub pixels: Vec<Rgba8>,
}

impl Image {
    /// Image remplie de `fill`.
    pub fn new(size: Size, fill: Rgba8) -> Self {
        Self {
            size,
            pixels: vec![fill; size.area()],
        }
    }

    /// Pixel en `(x, y)` (`None` hors limites).
    pub fn get(&self, x: u32, y: u32) -> Option<Rgba8> {
        (x < self.size.width && y < self.size.height)
            .then(|| self.pixels[(y * self.size.width + x) as usize])
    }

    /// Écrit un pixel (ignoré hors limites).
    pub fn set(&mut self, x: u32, y: u32, c: Rgba8) {
        if x < self.size.width && y < self.size.height {
            self.pixels[(y * self.size.width + x) as usize] = c;
        }
    }

    /// Octets RGBA consécutifs (pour PNG ou texture GPU).
    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        self.pixels
            .iter()
            .flat_map(|c| [c.r, c.g, c.b, c.a])
            .collect()
    }

    /// Superpose `top` en `(x, y)` avec une opacité supplémentaire.
    pub fn draw(&mut self, top: &Image, x: i32, y: i32, opacity: f32) {
        for ty in 0..top.size.height {
            for tx in 0..top.size.width {
                let (dx, dy) = (x + tx as i32, y + ty as i32);
                if dx < 0 || dy < 0 {
                    continue;
                }
                let (Some(t), Some(d)) = (top.get(tx, ty), self.get(dx as u32, dy as u32)) else {
                    continue;
                };
                if t.a == 0 {
                    continue;
                }
                self.set(dx as u32, dy as u32, d.blend(t, opacity));
            }
        }
    }

    /// Agrandissement au plus proche voisin : chaque pixel devient un bloc
    /// `sx × sy`.
    pub fn scaled(&self, sx: u32, sy: u32) -> Image {
        let (sx, sy) = (sx.max(1), sy.max(1));
        let size = Size::new(self.size.width * sx, self.size.height * sy);
        let mut out = Image::new(size, Rgba8::TRANSPARENT);
        for y in 0..size.height {
            for x in 0..size.width {
                if let Some(c) = self.get(x / sx, y / sy) {
                    out.set(x, y, c);
                }
            }
        }
        out
    }
}

/// Fond de la vue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Background {
    /// Transparent (alpha 0).
    Transparent,
    /// Couleur unie.
    Solid(Rgba8),
    /// Damier de cases de `cell` pixels logiques, pour vérifier les masques.
    Checker {
        /// Taille d'une case.
        cell: u32,
        /// Couleur claire.
        light: Rgba8,
        /// Couleur foncée.
        dark: Rgba8,
    },
}

impl Background {
    /// Damier gris par défaut.
    pub const CHECKER: Background = Background::Checker {
        cell: 4,
        light: Rgba8::rgb(0xCC, 0xCC, 0xCC),
        dark: Rgba8::rgb(0x99, 0x99, 0x99),
    };

    /// Image de fond de la taille donnée.
    pub fn image(&self, size: Size) -> Image {
        match *self {
            Background::Transparent => Image::new(size, Rgba8::TRANSPARENT),
            Background::Solid(c) => Image::new(size, c),
            Background::Checker { cell, light, dark } => {
                let cell = cell.max(1);
                let mut img = Image::new(size, light);
                for y in 0..size.height {
                    for x in 0..size.width {
                        if (x / cell + y / cell) % 2 == 1 {
                            img.set(x, y, dark);
                        }
                    }
                }
                img
            }
        }
    }
}

/// Réglages de la table lumineuse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnionSkin {
    /// Nombre de frames précédentes affichées.
    pub before: u8,
    /// Nombre de frames suivantes affichées.
    pub after: u8,
    /// Opacité de la frame fantôme la plus proche (0–1), décroissante
    /// ensuite.
    pub opacity: f32,
    /// Teinte rouge (précédentes) / bleue (suivantes).
    pub tint: bool,
    /// Boucle aux extrémités de l'animation.
    pub wrap: bool,
}

impl Default for OnionSkin {
    fn default() -> Self {
        Self {
            before: 1,
            after: 1,
            opacity: 0.35,
            tint: true,
            wrap: false,
        }
    }
}

/// Affichage des couches d'un sprite composé (aide visuelle, sans effet sur
/// les données ni sur les exports ; ignoré hors d'un mode composé).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LayerView {
    /// Couches masquées : le bit `r` masque la couche de rang `r` (0 =
    /// devant ; 128 bits, autant que de sprites du Spectrum Next, une tuile
    /// par couche).
    pub hidden: u128,
    /// Aperçu matériel : rendu des couches décomposées, empilées selon la
    /// priorité du circuit ; les pixels qui diffèrent de l'image éditée sont
    /// surlignés.
    pub hardware: bool,
}

impl LayerView {
    /// Vrai si la couche de rang `rank` est affichée.
    pub fn is_visible(&self, rank: usize) -> bool {
        rank >= 128 || self.hidden & (1 << rank) == 0
    }

    /// Vrai si l'affichage est celui de l'image éditée, sans filtre.
    pub fn is_plain(&self) -> bool {
        self.hidden == 0 && !self.hardware
    }
}

/// Couleur de surlignage des pixels de l'aperçu matériel qui diffèrent de
/// l'image éditée.
pub const MISMATCH_COLOR: Rgba8 = Rgba8::rgb(255, 0, 255);

/// Options de la vue d'édition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewOptions {
    /// Fond.
    pub background: Background,
    /// Table lumineuse (désactivée si `None`).
    pub onion: Option<OnionSkin>,
    /// Aperçu NTSC des modes haute et double haute résolution Apple II
    /// ([`sprite_hardware::profiles::apple2::ntsc_preview`]) : la frame est
    /// rendue avec les couleurs et les franges d'un moniteur couleur
    /// (algorithme de MAME), en **4 colonnes par point logique** ; ignoré
    /// dans les autres modes.
    pub ntsc: bool,
    /// Couches d'un sprite composé (visibilité, aperçu matériel).
    pub layers: LayerView,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            background: Background::CHECKER,
            onion: None,
            ntsc: false,
            layers: LayerView::default(),
        }
    }
}

/// Frame affichée d'un sprite composé selon `view`, et les pixels à
/// surligner (aperçu matériel) ; `None` hors d'un mode composé ou sans
/// filtre.
fn layered_frame(
    mode: &ModeProfile,
    sprite: &sprite_core::Sprite,
    frame: &Frame,
    view: LayerView,
) -> Option<(Frame, Vec<sprite_core::Point>)> {
    let rule = mode.composition?;
    if view.is_plain() {
        return None;
    }
    let stack = sprite_hardware::compose::effective_stack(rule, sprite);
    let mut shown = frame.clone();
    let mut mismatches = Vec::new();
    if view.hardware {
        // Décomposition du sprite : budget d'une grille × couches compris
        // (tuiles en surnombre non affichées, ADR-073).
        let d = sprite_hardware::compose::decompose_sprite_frame(rule, &stack, sprite, frame);
        shown.pixels =
            sprite_hardware::compose::hardware_indices(&d, frame, |r| view.is_visible(r));
        // Écarts entre le circuit (toutes couches) et l'image éditée.
        let all = sprite_hardware::compose::hardware_indices(&d, frame, |_| true);
        mismatches = frame
            .size()
            .rect()
            .points()
            .filter(|&p| all.get(p) != frame.pixels.get(p))
            .collect();
    } else if rule.index_per_layer() {
        for p in frame.size().rect().points() {
            let v = frame.pixels.get(p).unwrap_or(0);
            if stack.layer_of(v).is_some_and(|r| !view.is_visible(r)) {
                shown.pixels.set(p, 0);
            }
        }
    } else if rule.is_tiled() {
        // Tuiles (Spectrum Next, méta-sprites du CPC Plus et du RP6502) : une
        // tuile masquée devient transparente ; les autres pixels restent ceux
        // de l'image éditée.
        let transparent = match mode.transparency {
            Transparency::Index(t) => t,
            _ => 0,
        };
        for p in frame.size().rect().points() {
            if sprite_hardware::compose::tile_rank(rule, &stack, p)
                .is_some_and(|r| !view.is_visible(r))
            {
                shown.pixels.set(p, transparent);
            }
        }
    } else {
        // V9938 : un pixel ne désigne pas une couche ; masquer un plan montre
        // ce que les plans visibles affichent (OU compris).
        let d = sprite_hardware::compose::decompose_frame(rule, &stack, frame);
        shown.pixels =
            sprite_hardware::compose::hardware_indices(&d, frame, |r| view.is_visible(r));
    }
    Some((shown, mismatches))
}

/// Rend une frame : couleurs du contexte, pixels transparents à alpha 0.
pub fn render_frame(frame: &Frame, ctx: &ColorContext, transparency: Transparency) -> Image {
    let size = frame.size();
    let mut img = Image::new(size, Rgba8::TRANSPARENT);
    // Mode remplissage (Apple IIGS) : l'index 0 répète la couleur du point
    // de gauche, calculée de gauche à droite.
    if ctx.mode.fill_mode() {
        let colours = sprite_hardware::fill::display_colors(frame, ctx, transparency);
        for (i, c) in colours.into_iter().enumerate() {
            if let Some(c) = c {
                img.set(i as u32 % size.width, i as u32 / size.width, c);
            }
        }
        return img;
    }
    for p in size.rect().points() {
        if !frame.is_opaque(p, transparency) {
            continue;
        }
        if let Some(v) = frame.pixels.get(p) {
            let mut c = ctx.rgba(v);
            if transparency != Transparency::Alpha {
                c.a = 255;
            }
            img.set(p.x as u32, p.y as u32, c);
        }
    }
    img
}

fn tinted(img: &Image, tint: Rgba8) -> Image {
    let mut out = img.clone();
    for c in &mut out.pixels {
        if c.a > 0 {
            let a = c.a;
            *c = c.blend(tint, 0.5);
            c.a = a;
        }
    }
    out
}

/// Rend la vue d'édition d'une frame : fond, table lumineuse, frame.
///
/// # Erreurs
/// Référence invalide.
pub fn render_view(
    project: &Project,
    mode: &'static ModeProfile,
    sprite_ref: SpriteRef,
    anim: usize,
    frame: usize,
    options: &ViewOptions,
) -> Result<Image, CoreError> {
    let sprite = project.sprite(sprite_ref)?;
    let animation = project.animation(sprite_ref.anim(anim))?;
    let ctx = ColorContext::for_sprite(mode, project, sprite);
    let current = animation
        .frames
        .get(frame)
        .ok_or_else(|| CoreError::BadReference(tr!("frame {frame}")))?;
    let mut img = options.background.image(sprite.size);
    if let Some(onion) = options.onion {
        let n = animation.frames.len() as isize;
        let mut ghosts: Vec<(isize, bool)> = Vec::new();
        for d in (1..=onion.before as isize).rev() {
            ghosts.push((-d, true));
        }
        for d in (1..=onion.after as isize).rev() {
            ghosts.push((d, false));
        }
        for (offset, before) in ghosts {
            let mut idx = frame as isize + offset;
            if onion.wrap {
                idx = idx.rem_euclid(n);
            }
            if idx < 0 || idx >= n || idx == frame as isize {
                continue;
            }
            let ghost = render_frame(&animation.frames[idx as usize], &ctx, mode.transparency);
            let ghost = if onion.tint {
                tinted(
                    &ghost,
                    if before {
                        Rgba8::rgb(255, 40, 40)
                    } else {
                        Rgba8::rgb(40, 80, 255)
                    },
                )
            } else {
                ghost
            };
            let fade = onion.opacity / offset.unsigned_abs() as f32;
            img.draw(&ghost, 0, 0, fade);
        }
    }
    match layered_frame(mode, sprite, current, options.layers) {
        Some((shown, mismatches)) => {
            img.draw(&render_frame(&shown, &ctx, mode.transparency), 0, 0, 1.0);
            for p in mismatches {
                if let Some(c) = img.get(p.x as u32, p.y as u32) {
                    img.set(p.x as u32, p.y as u32, c.blend(MISMATCH_COLOR, 0.6));
                }
            }
        }
        None => img.draw(&render_frame(current, &ctx, mode.transparency), 0, 0, 1.0),
    }
    if options.ntsc
        && let Some(kind) = sprite_hardware::profiles::apple2::ntsc_preview(mode.id)
    {
        return Ok(apple_ntsc(&img, current, &ctx, mode.transparency, kind));
    }
    Ok(img)
}

/// Aperçu NTSC d'une frame haute ou double haute résolution Apple II :
/// image 4 fois plus large que `base` (fond, table lumineuse et frame déjà
/// composés), dont les colonnes des points opaques prennent la couleur
/// calculée par l'algorithme de MAME pour la ligne du sprite (points
/// transparents comptés noirs dans le signal ; leurs colonnes gardent le
/// fond). Le sprite est supposé placé comme l'impose le mode (multiple de
/// 7 points logiques).
fn apple_ntsc(
    base: &Image,
    frame: &Frame,
    ctx: &ColorContext,
    t: Transparency,
    kind: sprite_hardware::profiles::apple2::NtscPreview,
) -> Image {
    use sprite_hardware::profiles::apple2::{
        NTSC_PALETTE, NtscPreview, dhgr_row_bytes, hgr_row_bytes, ntsc_render_dhgr_row,
        ntsc_render_row,
    };
    let size = base.size;
    let mut out = Image::new(Size::new(4 * size.width, size.height), Rgba8::TRANSPARENT);
    for y in 0..size.height {
        let colours: Vec<Option<u32>> = (0..size.width)
            .map(|x| {
                let p = sprite_core::Point::new(x as i32, y as i32);
                frame
                    .is_opaque(p, t)
                    .then(|| frame.pixels.get(p))
                    .flatten()
                    .map(|v| ctx.codes.get(v as usize).map_or(0, |c| c.0))
            })
            .collect();
        let cols = match kind {
            NtscPreview::Hgr => ntsc_render_row(&hgr_row_bytes(&colours)),
            NtscPreview::Dhgr => {
                let (aux, main) = dhgr_row_bytes(&colours);
                ntsc_render_dhgr_row(&aux, &main)
            }
        };
        for x in 0..size.width {
            for k in 0..4 {
                let c = match colours[x as usize] {
                    Some(_) => NTSC_PALETTE[cols[(4 * x + k) as usize] as usize],
                    None => base.get(x, y).unwrap_or(Rgba8::TRANSPARENT),
                };
                out.set(4 * x + k, y, c);
            }
        }
    }
    out
}

/// Rend une scène : fond puis placements du moins prioritaire (dernier) au
/// plus prioritaire (premier, devant). Les placements invalides sont
/// ignorés (ils sont signalés par la validation de scène).
///
/// # Erreurs
/// Scène inexistante.
pub fn render_scene(
    project: &Project,
    mode: &'static ModeProfile,
    scene: usize,
    background: Background,
) -> Result<Image, CoreError> {
    let sc = project
        .scenes
        .get(scene)
        .ok_or_else(|| CoreError::BadReference(tr!("scène {scene}")))?;
    let mut img = background.image(sc.size);
    if mode.limits.is_some_and(|l| l.or_combine) && sc.placements.iter().any(|p| p.combine) {
        draw_or_combined(project, mode, sc, &mut img);
        return Ok(img);
    }
    for pl in sc.placements.iter().rev() {
        let Some((_, sprite)) = project.sprite_by_id(pl.sprite) else {
            continue;
        };
        let Some(frame) = sprite
            .animations
            .get(pl.anim)
            .and_then(|a| a.frames.get(pl.frame))
        else {
            continue;
        };
        let ctx = ColorContext::for_sprite(mode, project, sprite);
        img.draw(
            &render_frame(frame, &ctx, mode.transparency),
            pl.at.x,
            pl.at.y,
            1.0,
        );
    }
    Ok(img)
}

/// Composition avec combinaison OU (bit CC des sprites MSX2) : les
/// placements sont traités du plus prioritaire au moins prioritaire. Un
/// placement « combiné » combine par OU ses index avec ceux déjà présents ;
/// hors recouvrement, il n'est affiché que sur les lignes où un placement
/// plus prioritaire non combiné est présent. Un placement non combiné ne
/// s'affiche que sur les pixels encore libres (il est derrière).
fn draw_or_combined(
    project: &Project,
    mode: &'static ModeProfile,
    sc: &sprite_core::Scene,
    img: &mut Image,
) {
    let (w, h) = (sc.size.width as i32, sc.size.height as i32);
    let mut idx: Vec<Option<(u32, usize)>> = vec![None; (w * h).max(0) as usize];
    let mut line_cc0 = vec![false; h.max(0) as usize];
    let mut contexts = Vec::new();
    for pl in &sc.placements {
        let Some((_, sprite)) = project.sprite_by_id(pl.sprite) else {
            continue;
        };
        let Some(frame) = sprite
            .animations
            .get(pl.anim)
            .and_then(|a| a.frames.get(pl.frame))
        else {
            continue;
        };
        contexts.push(ColorContext::for_sprite(mode, project, sprite));
        let ci = contexts.len() - 1;
        for p in frame.size().rect().points() {
            if !frame.is_opaque(p, mode.transparency) {
                continue;
            }
            let (sx, sy) = (pl.at.x + p.x, pl.at.y + p.y);
            if sx < 0 || sy < 0 || sx >= w || sy >= h {
                continue;
            }
            let own = frame.pixels.get(p).unwrap_or(0);
            let slot = &mut idx[(sy * w + sx) as usize];
            *slot = match (*slot, pl.combine) {
                (Some((v, c)), true) => Some((v | own, c)),
                (None, true) if line_cc0[sy as usize] => Some((own, ci)),
                (None, true) => None,
                (Some(v), false) => Some(v),
                (None, false) => Some((own, ci)),
            };
        }
        if !pl.combine {
            for y in pl.at.y.max(0)..(pl.at.y + sprite.size.height as i32).min(h) {
                line_cc0[y as usize] = true;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            if let Some((v, c)) = idx[(y * w + x) as usize] {
                let mut colour = contexts[c].rgba(v);
                colour.a = 255;
                img.set(x as u32, y as u32, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Point};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;

    fn project() -> (Project, &'static ModeProfile) {
        let (_, mode) = find_mode("cpc", "sw-mode1").unwrap();
        let p = Project::new(
            "t",
            "cpc",
            "sw-mode1",
            default_palette(mode),
            Size::new(4, 4),
            1,
        )
        .unwrap();
        (p, mode)
    }

    #[test]
    fn transparent_pixels_show_background() {
        let (mut p, mode) = project();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        p.frame_mut(fr)
            .unwrap()
            .paint(Point::new(0, 0), Ink::Erase, Transparency::Mask);
        let img = render_view(
            &p,
            mode,
            SpriteRef::new(0, 0),
            0,
            0,
            &ViewOptions::default(),
        )
        .unwrap();
        assert_eq!(img.get(0, 0), Some(Rgba8::rgb(0xCC, 0xCC, 0xCC)));
        // Encre 1 = couleur firmware 24 (jaune vif).
        assert_eq!(img.get(1, 0), Some(Rgba8::rgb(255, 255, 0)));
    }

    #[test]
    fn onion_skin_never_modifies_project() {
        let (mut p, mode) = project();
        let a = p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(a);
        for pt in Size::new(4, 4).rect().points() {
            p.frame_mut(fr)
                .unwrap()
                .paint(pt, Ink::Erase, Transparency::Mask);
        }
        let before = p.clone();
        let opts = ViewOptions {
            background: Background::Solid(Rgba8::BLACK),
            onion: Some(OnionSkin::default()),
            ntsc: false,
            layers: LayerView::default(),
        };
        let img = render_view(&p, mode, SpriteRef::new(0, 0), 0, 1, &opts).unwrap();
        assert_eq!(p, before);
        // La frame 1 est transparente : on voit le fantôme de la frame 0.
        let c = img.get(2, 2).unwrap();
        assert!(c.r > 0 && c != Rgba8::rgb(255, 255, 0));
    }

    #[test]
    fn scene_priority_first_placement_in_front() {
        let (mut p, mode) = project();
        let mut b = p.sheets[0].sprites[0].clone();
        b.id = 0;
        b.animations[0].frames[0].pixels.fill(2);
        p.sheets[0].sprites.push(b);
        p.assign_ids();
        let mut sc = sprite_core::Scene::new("s", Size::new(8, 4));
        sc.placements.push(sprite_core::Placement {
            sprite: 2,
            anim: 0,
            frame: 0,
            at: Point::new(2, 0),
            combine: false,
        });
        sc.placements.push(sprite_core::Placement {
            sprite: 1,
            anim: 0,
            frame: 0,
            at: Point::new(0, 0),
            combine: false,
        });
        p.scenes.push(sc);
        let img = render_scene(&p, mode, 0, Background::Solid(Rgba8::BLACK)).unwrap();
        // Encre 2 (fw 20, cyan vif) devant l'encre 1 (jaune vif) sur x 2..3.
        assert_eq!(img.get(2, 0), Some(Rgba8::rgb(0, 255, 255)));
        assert_eq!(img.get(1, 0), Some(Rgba8::rgb(255, 255, 0)));
        assert_eq!(img.get(7, 0), Some(Rgba8::BLACK));
    }

    #[test]
    fn msx2_or_combination() {
        use sprite_core::{Placement, Scene, Sprite, Transparency};
        let (_, mode) = find_mode("msx2", "hw-sprite-m2").unwrap();
        let mut p = Project::new(
            "t",
            "msx2",
            "hw-sprite-m2",
            default_palette(mode),
            Size::new(8, 8),
            0,
        )
        .unwrap();
        let mut b = Sprite::new("b", Size::new(8, 8), 0).unwrap();
        b.id = 2;
        p.sheets[0].sprites.push(b);
        for (i, v) in [(0usize, 1u32), (1, 2)] {
            let f = &mut p.sheets[0].sprites[i].animations[0].frames[0];
            for q in Size::new(8, 8).rect().points() {
                f.paint(q, Ink::Color(v), Transparency::Index(0));
            }
        }
        let mut sc = Scene::new("s", Size::new(20, 20));
        sc.placements.push(Placement {
            sprite: 1,
            anim: 0,
            frame: 0,
            at: Point::new(0, 0),
            combine: false,
        });
        sc.placements.push(Placement {
            sprite: 2,
            anim: 0,
            frame: 0,
            at: Point::new(4, 4),
            combine: true,
        });
        p.scenes.push(sc);
        let img = render_scene(&p, mode, 0, Background::Solid(Rgba8::BLACK)).unwrap();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        assert_eq!(img.get(5, 5), Some(ctx.rgba(3))); // 1 OU 2
        assert_eq!(img.get(9, 5), Some(ctx.rgba(2))); // ligne avec un sprite CC=0 : affiché
        assert_eq!(img.get(9, 10), Some(Rgba8::BLACK)); // pas de sprite CC=0 sur la ligne
        assert_eq!(img.get(1, 1), Some(ctx.rgba(1)));
    }

    #[test]
    fn scaled_nearest() {
        let mut img = Image::new(Size::new(2, 1), Rgba8::BLACK);
        img.set(1, 0, Rgba8::WHITE);
        let s = img.scaled(2, 3);
        assert_eq!(s.size, Size::new(4, 3));
        assert_eq!(s.get(2, 2), Some(Rgba8::WHITE));
        assert_eq!(s.get(1, 2), Some(Rgba8::BLACK));
    }

    #[test]
    fn checker_pattern() {
        let img = Background::Checker {
            cell: 2,
            light: Rgba8::WHITE,
            dark: Rgba8::BLACK,
        }
        .image(Size::new(4, 4));
        assert_eq!(img.get(0, 0), Some(Rgba8::WHITE));
        assert_eq!(img.get(2, 0), Some(Rgba8::BLACK));
        assert_eq!(img.get(2, 2), Some(Rgba8::WHITE));
    }

    #[test]
    fn ntsc_preview_for_apple_hgr() {
        use sprite_hardware::profiles::apple2::PALETTE;
        let (_, mode) = sprite_hardware::find_mode("apple2e", "sw-hgr").unwrap();
        let mut p = Project::new(
            "t",
            "apple2e",
            "sw-hgr",
            sprite_hardware::model::default_palette(mode),
            Size::new(14, 1),
            0,
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        {
            let f = p.frame_mut(fr).unwrap();
            // Points 0–5 verts (code 2), point 13 transparent.
            for x in 0..6 {
                f.paint(
                    sprite_core::Point::new(x, 0),
                    Ink::Color(2),
                    Transparency::Mask,
                );
            }
            f.paint(
                sprite_core::Point::new(13, 0),
                Ink::Erase,
                Transparency::Mask,
            );
        }
        let opts = ViewOptions {
            background: Background::Solid(Rgba8::rgb(1, 2, 3)),
            onion: None,
            ntsc: true,
            layers: LayerView::default(),
        };
        let img = render_view(&p, mode, SpriteRef::new(0, 0), 0, 0, &opts).unwrap();
        assert_eq!(img.size, Size::new(56, 1));
        // Intérieur de l'aplat vert : couleur de l'éditeur.
        assert_eq!(img.get(4 * 3 + 1, 0), Some(PALETTE[2].rgb));
        // Point transparent : fond conservé.
        assert_eq!(img.get(4 * 13 + 2, 0), Some(Rgba8::rgb(1, 2, 3)));
        // Sans aperçu, ou hors Apple II : taille du sprite.
        let plain = ViewOptions {
            ntsc: false,
            ..opts
        };
        assert_eq!(
            render_view(&p, mode, SpriteRef::new(0, 0), 0, 0, &plain)
                .unwrap()
                .size,
            Size::new(14, 1)
        );
    }

    fn composite() -> (Project, &'static ModeProfile) {
        use sprite_core::{LayerKind, LayerStack};
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "c64",
            "hw-composite",
            default_palette(mode),
            Size::new(24, 21),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        // Contour (index 4) sur la paire (0,1), corps 2 dessous.
        f.pixels.set(Point::new(0, 0), 4);
        f.pixels.set(Point::new(1, 0), 2);
        (p, mode)
    }

    fn view(p: &Project, mode: &'static ModeProfile, layers: LayerView) -> Image {
        let opts = ViewOptions {
            background: Background::Solid(Rgba8::BLACK),
            layers,
            ..ViewOptions::default()
        };
        render_view(p, mode, SpriteRef::new(0, 0), 0, 0, &opts).unwrap()
    }

    #[test]
    fn hidden_layers_and_hardware_preview_never_change_the_data() {
        let (p, mode) = composite();
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let (outline, body) = (ctx.rgba(4), ctx.rgba(2));
        let plain = view(&p, mode, LayerView::default());
        assert_eq!(plain.get(0, 0), Some(outline));
        assert_eq!(plain.get(1, 0), Some(body));
        // Contour masqué (édition) : le pixel devient transparent (fond).
        let no_outline = view(
            &p,
            mode,
            LayerView {
                hidden: 1,
                hardware: false,
            },
        );
        assert_eq!(no_outline.get(0, 0), Some(Rgba8::BLACK));
        // Aperçu matériel sans le contour : la paire multicolore réapparaît.
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 1,
                hardware: true,
            },
        );
        assert_eq!(hw.get(0, 0), Some(body));
        // Aperçu matériel complet : identique à l'image éditée (frame valide).
        assert_eq!(
            view(
                &p,
                mode,
                LayerView {
                    hidden: 0,
                    hardware: true
                }
            ),
            plain
        );
        assert_eq!(p, before);
    }

    #[test]
    fn hardware_preview_highlights_unrepresentable_pixels() {
        let (mut p, mode) = composite();
        // Demi-paire multicolore : le circuit afficherait aussi le pixel 3.
        p.sheets[0].sprites[0].animations[0].frames[0]
            .pixels
            .set(Point::new(2, 0), 1);
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(2, 0), Some(ctx.rgba(1)));
        assert_eq!(hw.get(3, 0), Some(ctx.rgba(1).blend(MISMATCH_COLOR, 0.6)));
        // Hors d'un mode composé, le réglage est ignoré.
        let (q, cpc) = project();
        let a = render_view(&q, cpc, SpriteRef::new(0, 0), 0, 0, &ViewOptions::default()).unwrap();
        let b = render_view(
            &q,
            cpc,
            SpriteRef::new(0, 0),
            0,
            0,
            &ViewOptions {
                layers: LayerView {
                    hidden: 3,
                    hardware: true,
                },
                ..ViewOptions::default()
            },
        )
        .unwrap();
        assert_eq!(a, b);
    }

    /// Grille × couches du C64 (ADR-073) : l'aperçu matériel n'affiche pas
    /// une tuile au-delà des 8 sprites et la surligne.
    #[test]
    fn c64_grid_hardware_preview_drops_tiles_beyond_the_budget() {
        use sprite_core::{Frame, LayerKind, LayerStack};
        let (mut p, mode) = composite();
        let size = Size::new(72, 63);
        let s = &mut p.sheets[0].sprites[0];
        s.size = size;
        s.layers = Some(LayerStack::new([LayerKind::C64Hires { slot: 1 }]));
        let mut f = Frame::new(size, 0).unwrap();
        for i in 0..9 {
            f.pixels.set(Point::new(24 * (i % 3), 21 * (i / 3)), 4);
        }
        s.animations[0].frames[0] = f;
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        // Huitième tuile (1, 2) affichée, neuvième (2, 2) non (fond noir
        // surligné).
        assert_eq!(hw.get(24, 42), Some(ctx.rgba(4)));
        assert_eq!(
            hw.get(48, 42),
            Some(Rgba8::BLACK.blend(MISMATCH_COLOR, 0.6))
        );
    }

    /// TMS9918A : l'aperçu matériel n'affiche pas un 5e plan (4 sprites par
    /// ligne) et surligne ses pixels ; masquer un plan n'en promeut aucun.
    #[test]
    fn tms_hardware_preview_drops_the_fifth_plane() {
        use sprite_core::{LayerKind, LayerStack};
        let (_, mode) = find_mode("msx1", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "msx1",
            "hw-composite",
            default_palette(mode),
            Size::new(8, 8),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].layers = Some(LayerStack::new(
            (1..=5).map(|slot| LayerKind::TmsPlane { slot }),
        ));
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.pixels.set(Point::new(0, 0), 1);
        f.pixels.set(Point::new(1, 0), 5);
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let plain = view(&p, mode, LayerView::default());
        assert_eq!(plain.get(1, 0), Some(ctx.rgba(5)));
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(0, 0), Some(ctx.rgba(1)));
        assert_eq!(hw.get(1, 0), Some(Rgba8::BLACK.blend(MISMATCH_COLOR, 0.6)));
        let hidden_first = view(
            &p,
            mode,
            LayerView {
                hidden: 1,
                hardware: true,
            },
        );
        assert_eq!(hidden_first.get(0, 0), Some(Rgba8::BLACK));
        assert_eq!(
            hidden_first.get(1, 0),
            Some(Rgba8::BLACK.blend(MISMATCH_COLOR, 0.6))
        );
        assert_eq!(p, before);
    }

    /// Grille × couches du TMS9918A (ADR-074) : l'aperçu matériel n'affiche
    /// pas la 5ᵉ tuile occupée d'une rangée (4 sprites par ligne) et la
    /// surligne ; les autres rangées restent intactes.
    #[test]
    fn tms_grid_hardware_preview_drops_the_fifth_tile_of_a_row() {
        use sprite_core::{Frame, LayerKind, LayerStack};
        let (_, mode) = find_mode("ti99", "hw-composite").unwrap();
        let size = Size::new(64, 32);
        let mut p =
            Project::new("t", "ti99", "hw-composite", default_palette(mode), size, 0).unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 1 },
            LayerKind::TmsPlane { slot: 2 },
        ]));
        let mut f = Frame::new(size, 0).unwrap();
        // Rangée 0 : 4 tuiles du plan 1 et une du plan 2 (5ᵉ, cachée).
        for c in 0..4 {
            f.pixels.set(Point::new(16 * c, 0), 1);
        }
        f.pixels.set(Point::new(17, 1), 2);
        // Rangée 1 : une tuile du plan 2, affichée.
        f.pixels.set(Point::new(40, 20), 2);
        s.animations[0].frames[0] = f;
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(48, 0), Some(ctx.rgba(1)));
        assert_eq!(hw.get(17, 1), Some(Rgba8::BLACK.blend(MISMATCH_COLOR, 0.6)));
        assert_eq!(hw.get(40, 20), Some(ctx.rgba(2)));
    }

    /// Grille × couches du V9938 (ADR-075) : l'aperçu matériel n'affiche
    /// pas la 9ᵉ tuile occupée d'une rangée (8 sprites par ligne) et la
    /// surligne ; chaque tuile garde ses propres couleurs par ligne.
    #[test]
    fn v9938_grid_hardware_preview_drops_the_ninth_tile_of_a_row() {
        use sprite_core::{Frame, LayerKind, LayerStack, V9938Combine};
        let (_, mode) = find_mode("msx2plus", "hw-composite").unwrap();
        let size = Size::new(144, 32);
        let mut p = Project::new(
            "t",
            "msx2plus",
            "hw-composite",
            default_palette(mode),
            size,
            0,
        )
        .unwrap();
        let s = &mut p.sheets[0].sprites[0];
        s.layers = Some(LayerStack::new([LayerKind::V9938Plane {
            slot: 1,
            combine: V9938Combine::Overlay,
        }]));
        let mut f = Frame::new(size, 0).unwrap();
        // Rangée 0 : 9 tuiles d'un plan, une couleur différente par tuile.
        for c in 0..9 {
            f.pixels.set(Point::new(16 * c, 0), 2 + c as u32);
        }
        // Rangée 1 : une tuile, affichée.
        f.pixels.set(Point::new(40, 20), 3);
        s.animations[0].frames[0] = f;
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(0, 0), Some(ctx.rgba(2)));
        assert_eq!(hw.get(112, 0), Some(ctx.rgba(9)));
        assert_eq!(
            hw.get(128, 0),
            Some(Rgba8::BLACK.blend(MISMATCH_COLOR, 0.6))
        );
        assert_eq!(hw.get(40, 20), Some(ctx.rgba(3)));
    }

    /// V9938 : l'image composée est en codes ; masquer un plan affiche ce que
    /// le VDP montrerait sans lui (le OU perd son bit), sans toucher aux
    /// données.
    #[test]
    fn v9938_hidden_plane_removes_its_bit_from_the_or() {
        let (_, mode) = find_mode("msx2", "hw-composite").unwrap();
        let mut p = Project::new(
            "t",
            "msx2",
            "hw-composite",
            default_palette(mode),
            Size::new(16, 16),
            0,
        )
        .unwrap();
        p.sheets[0].sprites[0].layers = Some(sprite_hardware::compose::v9938_or_stack());
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.pixels.set(Point::new(0, 0), 7);
        f.pixels.set(Point::new(1, 0), 2);
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let plain = view(&p, mode, LayerView::default());
        assert_eq!(plain.get(0, 0), Some(ctx.rgba(7)));
        assert_eq!(
            view(
                &p,
                mode,
                LayerView {
                    hidden: 0,
                    hardware: true
                }
            ),
            plain
        );
        // Plan de code 1 (le plan de base, CC = 0) masqué : il garde sa place
        // dans la table, motif vide ; les plans à CC = 1 qui le suivent
        // restent affichés (vérifié en émulateur) : 7 devient 6, 2 reste 2.
        let hidden = view(
            &p,
            mode,
            LayerView {
                hidden: 1,
                hardware: false,
            },
        );
        assert_eq!(hidden.get(0, 0), Some(ctx.rgba(6)));
        assert_eq!(hidden.get(1, 0), Some(ctx.rgba(2)));
        // Plan de code 4 (CC = 1) masqué : 7 devient 3, 2 reste 2.
        let hidden = view(
            &p,
            mode,
            LayerView {
                hidden: 1 << 2,
                hardware: false,
            },
        );
        assert_eq!(hidden.get(0, 0), Some(ctx.rgba(3)));
        assert_eq!(hidden.get(1, 0), Some(ctx.rgba(2)));
        assert_eq!(p, before);
    }

    /// Spectrum Next 4 bits : masquer une tuile la rend transparente sans
    /// toucher aux autres ; l'aperçu matériel montre la couleur affichée par
    /// le circuit (tranche de la tuile) et surligne le pixel hors tranche.
    #[test]
    fn next_hidden_tile_and_hardware_slice() {
        let (_, mode) = find_mode("spectrum-next", "hw-composite-4bit").unwrap();
        let mut p = Project::new(
            "t",
            "spectrum-next",
            "hw-composite-4bit",
            default_palette(mode),
            Size::new(32, 16),
            3,
        )
        .unwrap();
        p.sheets[0].sprites[0].layers = Some(sprite_hardware::compose::next_stack(
            &[(0, 0, 0), (1, 0, 1)],
            false,
        ));
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.pixels.set(Point::new(0, 0), 2);
        f.pixels.set(Point::new(16, 0), 17);
        f.pixels.set(Point::new(17, 0), 5); // hors de la tranche 1
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let plain = view(&p, mode, LayerView::default());
        assert_eq!(plain.get(17, 0), Some(ctx.rgba(5)));
        let hidden = view(
            &p,
            mode,
            LayerView {
                hidden: 1 << 1,
                hardware: false,
            },
        );
        assert_eq!(hidden.get(0, 0), Some(ctx.rgba(2)));
        assert_eq!(hidden.get(16, 0), plain.get(16, 1));
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(16, 0), Some(ctx.rgba(17)));
        assert_eq!(hw.get(17, 0), Some(ctx.rgba(21).blend(MISMATCH_COLOR, 0.6)));
        assert_eq!(p, before);
    }

    /// Méta-sprite du RP6502 : masquer une tuile de 64×64 la rend
    /// transparente ; l'aperçu matériel surligne le pixel d'une tuile omise.
    #[test]
    fn meta_sprite_hidden_tile_and_omitted_tile() {
        let (_, mode) = find_mode("rp6502", "hw-composite-8bpp").unwrap();
        let mut p = Project::new(
            "t",
            "rp6502",
            "hw-composite-8bpp",
            default_palette(mode),
            Size::new(96, 64),
            0,
        )
        .unwrap();
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.pixels.set(Point::new(10, 10), 9);
        f.pixels.set(Point::new(70, 10), 12);
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hidden = view(
            &p,
            mode,
            LayerView {
                hidden: 1 << 1,
                hardware: false,
            },
        );
        assert_eq!(hidden.get(10, 10), Some(ctx.rgba(9)));
        assert_eq!(hidden.get(70, 10), Some(Rgba8::BLACK));
        p.sheets[0].sprites[0].layers = Some(sprite_core::LayerStack::new([
            sprite_core::LayerKind::Tile { col: 0, row: 0 },
        ]));
        let hw = view(
            &p,
            mode,
            LayerView {
                hidden: 0,
                hardware: true,
            },
        );
        assert_eq!(hw.get(10, 10), Some(ctx.rgba(9)));
        assert_ne!(hw.get(70, 10), Some(ctx.rgba(12)));
        p.sheets[0].sprites[0].layers = None;
        assert_eq!(p, before);
    }

    /// Colonnes attachées de l'Amiga (ADR-061) : masquer une colonne la rend
    /// transparente sur toute la hauteur ; les données ne changent pas.
    #[test]
    fn amiga_hidden_column_is_transparent_over_the_full_height() {
        let (_, mode) = find_mode("amiga-ocs", "hw-composite").unwrap();
        let mut p = Project::new(
            "a",
            "amiga-ocs",
            "hw-composite",
            default_palette(mode),
            Size::new(48, 40),
            0,
        )
        .unwrap();
        let f = &mut p.sheets[0].sprites[0].animations[0].frames[0];
        f.pixels.set(Point::new(3, 39), 5);
        f.pixels.set(Point::new(20, 30), 11);
        let before = p.clone();
        let ctx = ColorContext::for_sprite(mode, &p, &p.sheets[0].sprites[0]);
        let hidden = view(
            &p,
            mode,
            LayerView {
                hidden: 1 << 1,
                hardware: true,
            },
        );
        assert_eq!(hidden.get(3, 39), Some(ctx.rgba(5)));
        assert_ne!(hidden.get(20, 30), Some(ctx.rgba(11)));
        assert_eq!(p, before);
    }
}
