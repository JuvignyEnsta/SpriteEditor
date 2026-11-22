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

use sprite_core::{CoreError, Frame, Project, Rgba8, Size, SpriteRef, Transparency};
use sprite_hardware::{ColorContext, ModeProfile};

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

/// Options de la vue d'édition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewOptions {
    /// Fond.
    pub background: Background,
    /// Table lumineuse (désactivée si `None`).
    pub onion: Option<OnionSkin>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            background: Background::CHECKER,
            onion: None,
        }
    }
}

/// Rend une frame : couleurs du contexte, pixels transparents à alpha 0.
pub fn render_frame(frame: &Frame, ctx: &ColorContext, transparency: Transparency) -> Image {
    let size = frame.size();
    let mut img = Image::new(size, Rgba8::TRANSPARENT);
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
        .ok_or_else(|| CoreError::BadReference(format!("frame {frame}")))?;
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
    img.draw(&render_frame(current, &ctx, mode.transparency), 0, 0, 1.0);
    Ok(img)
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
        .ok_or_else(|| CoreError::BadReference(format!("scène {scene}")))?;
    let mut img = background.image(sc.size);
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
        });
        sc.placements.push(sprite_core::Placement {
            sprite: 1,
            anim: 0,
            frame: 0,
            at: Point::new(0, 0),
        });
        p.scenes.push(sc);
        let img = render_scene(&p, mode, 0, Background::Solid(Rgba8::BLACK)).unwrap();
        // Encre 2 (fw 20, cyan vif) devant l'encre 1 (jaune vif) sur x 2..3.
        assert_eq!(img.get(2, 0), Some(Rgba8::rgb(0, 255, 255)));
        assert_eq!(img.get(1, 0), Some(Rgba8::rgb(255, 255, 0)));
        assert_eq!(img.get(7, 0), Some(Rgba8::BLACK));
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
}
