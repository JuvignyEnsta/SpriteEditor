//! Sélecteur de couleur « roue » : anneau de teinte et carré
//! saturation/valeur, dessinés au pinceau d'egui (maillage coloré, sans
//! texture).
//!
//! Toute la géométrie (position ↔ teinte, saturation, valeur) et
//! l'aimantation sur la palette physique sont dans
//! `sprite_hardware::color_wheel`, testées sans interface : ce module ne
//! fait que dessiner et transmettre le pointeur.
//!
//! - [`hsv_wheel`] : la roue seule, liée à une couleur TSV **demandée**
//!   (continue) ; l'appelant fournit la couleur affichée de chaque point
//!   (couleur aimantée) et la position de la marque (couleur obtenue) ;
//! - [`physical_wheel`] : roue d'une palette physique RGB, avec la couleur
//!   obtenue, son code exact et des curseurs R/V/B en niveaux natifs ;
//! - [`view_toggle`] : bascule « Roue / Liste », mémorisée pour la session.
//!
//! Coût : le maillage compte 180 segments d'anneau et 32 × 32 cases
//! (≈ 4 800 sommets), reconstruit à chaque image où la roue est visible ;
//! les couleurs sont calculées par arrondi direct
//! (`PhysicalPalette::nearest` d'une palette RGB est un calcul, pas une
//! recherche).

use eframe::egui::{self, Color32, Mesh, Pos2, Sense, Shape, Stroke, Vec2};
use sprite_core::color::Hsv;
use sprite_core::{HwColor, Rgba8};
use sprite_hardware::color_wheel::{self as geo, WheelPoint, WheelZone};
use sprite_hardware::model::PhysicalPalette;
use sprite_i18n::t;

/// Diamètre de la roue dans le dialogue « Couleur de palette », en points.
pub const DIALOG_WHEEL_SIZE: f32 = 200.0;

/// Diamètre maximal de la roue dans le panneau latéral, en points.
pub const PANEL_WHEEL_SIZE: f32 = 170.0;

/// Segments de l'anneau de teinte (2° chacun).
const RING_SEGMENTS: usize = 180;

/// Cases du carré saturation/valeur par côté.
const SQUARE_CELLS: usize = 32;

/// Présentation du choix d'une couleur physique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PickerView {
    /// Roue TSV aimantée (par défaut pour les grandes palettes RGB).
    #[default]
    Wheel,
    /// Liste paginée des couleurs physiques.
    List,
}

fn view_id() -> egui::Id {
    egui::Id::new("vue-selecteur-couleur")
}

/// Présentation choisie (mémoire temporaire d'egui : elle vaut pour toute
/// la session, dans tous les sélecteurs).
pub fn picker_view(ctx: &egui::Context) -> PickerView {
    ctx.data(|d| d.get_temp(view_id())).unwrap_or_default()
}

/// Change la présentation choisie (voir [`picker_view`]).
pub fn set_picker_view(ctx: &egui::Context, view: PickerView) {
    ctx.data_mut(|d| d.insert_temp(view_id(), view));
}

/// Bascule « Roue / Liste » ; retourne la présentation à afficher.
pub fn view_toggle(ui: &mut egui::Ui) -> PickerView {
    let mut view = picker_view(ui.ctx());
    ui.horizontal(|ui| {
        ui.selectable_value(&mut view, PickerView::Wheel, t("Roue"));
        ui.selectable_value(&mut view, PickerView::List, t("Liste"));
    });
    set_picker_view(ui.ctx(), view);
    view
}

/// Quadrilatère `p` (sens des aiguilles d'une montre ou l'inverse) aux
/// couleurs de sommet `c`.
fn quad(mesh: &mut Mesh, p: [Pos2; 4], c: [Color32; 4]) {
    let i = mesh.vertices.len() as u32;
    for (pos, color) in p.into_iter().zip(c) {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

fn color32(c: Rgba8) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Maillage de la roue de centre `center` et de rayon `radius` points :
/// anneau peint aux teintes pures, carré à la teinte `hue`. `paint` donne
/// la couleur affichée d'une demande TSV ; `posterized` peint chaque case
/// d'un aplat (couleur de son centre) au lieu d'un dégradé.
fn wheel_mesh(
    center: Pos2,
    radius: f32,
    hue: f32,
    paint: &dyn Fn(Hsv) -> Rgba8,
    posterized: bool,
) -> Mesh {
    let at = |p: WheelPoint| center + Vec2::new(p.x, p.y) * radius;
    let polar = |r: f32, h: f32| {
        let a = h.to_radians();
        at(WheelPoint::new(r * a.cos(), -r * a.sin()))
    };
    let pure = |h: f32| color32(paint(Hsv { h, s: 1.0, v: 1.0 }));
    let mut mesh = Mesh::default();
    let step = 360.0 / RING_SEGMENTS as f32;
    for i in 0..RING_SEGMENTS {
        let (h0, h1) = (i as f32 * step, (i + 1) as f32 * step);
        let (c0, c1) = if posterized {
            let c = pure((h0 + h1) / 2.0);
            (c, c)
        } else {
            (pure(h0), pure(h1))
        };
        quad(
            &mut mesh,
            [
                polar(geo::RING_INNER, h0),
                polar(1.0, h0),
                polar(1.0, h1),
                polar(geo::RING_INNER, h1),
            ],
            [c0, c0, c1, c1],
        );
    }
    let n = SQUARE_CELLS as f32;
    let sv = |s: f32, v: f32| color32(paint(Hsv { h: hue, s, v }));
    for i in 0..SQUARE_CELLS {
        for j in 0..SQUARE_CELLS {
            let (s0, s1) = (i as f32 / n, (i + 1) as f32 / n);
            let (v0, v1) = (1.0 - j as f32 / n, 1.0 - (j + 1) as f32 / n);
            let colors = if posterized {
                [sv((s0 + s1) / 2.0, (v0 + v1) / 2.0); 4]
            } else {
                [sv(s0, v0), sv(s1, v0), sv(s1, v1), sv(s0, v1)]
            };
            quad(
                &mut mesh,
                [
                    at(geo::sv_point(s0, v0)),
                    at(geo::sv_point(s1, v0)),
                    at(geo::sv_point(s1, v1)),
                    at(geo::sv_point(s0, v1)),
                ],
                colors,
            );
        }
    }
    mesh
}

/// Marque circulaire bicolore (lisible sur fond clair comme sombre).
fn ring_mark(painter: &egui::Painter, pos: Pos2, r: f32) {
    painter.circle_stroke(pos, r, Stroke::new(3.0, Color32::BLACK));
    painter.circle_stroke(pos, r, Stroke::new(1.5, Color32::WHITE));
}

/// Résultat d'une image de la roue (voir [`hsv_wheel`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelInput {
    /// La couleur demandée a changé à cette image.
    pub changed: bool,
    /// Un clic ou un glissement est **en cours** (bouton enfoncé sur la
    /// roue) : l'appelant peut attendre le relâchement pour appliquer la
    /// couleur en une seule étape d'annulation.
    pub active: bool,
}

/// Roue TSV de `size` points de diamètre, liée à la couleur **demandée**
/// `wanted`.
///
/// - `marker` : couleur **obtenue** (après aimantation), où se placent les
///   marques de l'anneau et du carré ;
/// - `paint` : couleur affichée d'une demande TSV (en pratique la couleur
///   aimantée, pour que la roue ne montre que des couleurs disponibles) ;
/// - `posterized` : cases en aplats (palettes de peu de niveaux) plutôt
///   qu'en dégradé.
///
/// Un glissement reste attaché à la zone où il a commencé (anneau : la
/// teinte ; carré : saturation et valeur, ramenées sur le bord quand le
/// pointeur en sort).
pub fn hsv_wheel(
    ui: &mut egui::Ui,
    size: f32,
    wanted: &mut Hsv,
    marker: Hsv,
    paint: &dyn Fn(Hsv) -> Rgba8,
    posterized: bool,
) -> WheelInput {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let center = rect.center();
    let radius = size / 2.0;
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        let p = WheelPoint::new((pos.x - center.x) / radius, (pos.y - center.y) / radius);
        let zone_id = resp.id.with("zone");
        let zone = if resp.drag_started() || resp.clicked() {
            let z = geo::zone(p);
            ui.data_mut(|d| d.insert_temp(zone_id, z));
            z
        } else {
            ui.data(|d| d.get_temp(zone_id))
                .unwrap_or(WheelZone::Outside)
        };
        if resp.clicked() || resp.drag_started() || resp.dragged() {
            let next = geo::apply(*wanted, zone, p);
            if next != *wanted {
                *wanted = next;
                changed = true;
            }
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect.expand(2.0));
        painter.add(Shape::mesh(wheel_mesh(
            center, radius, wanted.h, paint, posterized,
        )));
        let at = |p: WheelPoint| center + Vec2::new(p.x, p.y) * radius;
        let thickness = (1.0 - geo::RING_INNER) * radius;
        ring_mark(&painter, at(geo::hue_point(marker.h)), thickness / 2.0);
        ring_mark(&painter, at(geo::sv_point(marker.s, marker.v)), 5.0);
    }
    let active = resp.is_pointer_button_down_on() || resp.dragged();
    resp.on_hover_text(t(
        "Anneau : teinte. Carré : saturation (de gauche à droite) et valeur (de bas en haut). La couleur est aimantée sur la couleur disponible la plus proche.",
    ));
    WheelInput { changed, active }
}

/// Mémoire d'une roue de palette physique entre deux images.
#[derive(Debug, Clone, Copy)]
struct WheelMemory {
    /// Code courant quand la mémoire a été écrite : s'il a changé ailleurs
    /// (annulation, autre outil), la demande repart de la nouvelle couleur.
    code: HwColor,
    /// Couleur demandée (continue).
    wanted: Hsv,
    /// Code aimanté pendant un glissement, appliqué au relâchement.
    pending: Option<HwColor>,
}

/// Couleur demandée de départ (avant tout choix) : rouge pur.
const START: Hsv = Hsv {
    h: 0.0,
    s: 1.0,
    v: 1.0,
};

/// Roue de choix d'une couleur de la palette physique RGB `physical`
/// (Amiga, Atari STE, CPC Plus, MSX2…), de `size` points de diamètre ;
/// retourne le code choisi s'il diffère de `current`.
///
/// Le choix est **toujours** un code exact de la palette : la roue est
/// aimantée par `sprite_hardware::color_wheel::snap`, et les curseurs
/// Rouge/Vert/Bleu règlent directement les niveaux natifs (0 à 15 pour
/// 4 bits). Le code obtenu est affiché dans la notation de
/// [`PhysicalPalette::describe`] (`$F80`…). Pendant un glissement (roue ou
/// curseur), la couleur obtenue est montrée sans être appliquée : le code
/// n'est retourné qu'au relâchement, pour **une seule** étape d'annulation
/// par geste.
pub fn physical_wheel(
    ui: &mut egui::Ui,
    physical: &PhysicalPalette,
    current: HwColor,
    size: f32,
) -> Option<HwColor> {
    let id = ui.id().with("roue-physique");
    let stored: Option<WheelMemory> = ui.data(|d| d.get_temp(id));
    let mut memory = match stored {
        Some(m) if m.code == current => m,
        _ => WheelMemory {
            code: current,
            wanted: geo::marker(physical, current, stored.map_or(START, |m| m.wanted))
                .unwrap_or(START),
            pending: None,
        },
    };
    let shown = memory.pending.unwrap_or(current);
    let shown_rgb = physical.to_rgba(shown).unwrap_or(Rgba8::BLACK);
    let marker = geo::marker_of(shown_rgb, memory.wanted);
    let mut active = false;
    ui.horizontal(|ui| {
        let paint = |h: Hsv| geo::snapped_rgba(physical, h);
        let input = hsv_wheel(
            ui,
            size,
            &mut memory.wanted,
            marker,
            &paint,
            geo::posterized(physical),
        );
        if input.changed {
            memory.pending = Some(geo::snap(physical, memory.wanted));
        }
        active |= input.active;
        ui.vertical(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 32.0), Sense::hover());
            ui.painter().rect_filled(rect, 2.0, color32(shown_rgb));
            ui.painter().rect_stroke(
                rect,
                2.0,
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            ui.label(
                egui::RichText::new(physical.describe(shown))
                    .monospace()
                    .strong(),
            );
            let levels = level_sliders(ui, physical, shown);
            if let Some(code) = levels.code {
                memory.pending = Some(code);
                memory.wanted = geo::marker(physical, code, memory.wanted).unwrap_or(memory.wanted);
            }
            active |= levels.dragging;
        });
    });
    // Geste terminé : la couleur obtenue est appliquée.
    let mut chosen = None;
    if !active && let Some(code) = memory.pending.take() {
        memory.code = code;
        chosen = (code != current).then_some(code);
    }
    ui.data_mut(|d| d.insert_temp(id, memory));
    chosen
}

/// Résultat des curseurs de niveaux.
struct LevelInput {
    /// Nouveau code, si un niveau a changé.
    code: Option<HwColor>,
    /// Un curseur est en cours de glissement.
    dragging: bool,
}

/// Curseurs Rouge/Vert/Bleu dans les niveaux natifs de la palette, avec
/// des boutons −/+ d'un niveau, réglés sur le code `shown`.
fn level_sliders(ui: &mut egui::Ui, physical: &PhysicalPalette, shown: HwColor) -> LevelInput {
    let mut out = LevelInput {
        code: None,
        dragging: false,
    };
    let (Some(bits), Some(levels)) = (physical.rgb_bits(), physical.levels(shown)) else {
        return out;
    };
    let mut next = levels;
    ui.spacing_mut().slider_width = 90.0;
    for (k, label) in [t("Rouge"), t("Vert"), t("Bleu")].into_iter().enumerate() {
        let max = (1u32 << bits[k]) - 1;
        let v = &mut next[k];
        ui.horizontal(|ui| {
            ui.label(label);
            if ui
                .add_enabled(*v > 0, egui::Button::new("−").small())
                .clicked()
            {
                *v -= 1;
            }
            out.dragging |= ui.add(egui::Slider::new(v, 0..=max)).dragged();
            if ui
                .add_enabled(*v < max, egui::Button::new("+").small())
                .clicked()
            {
                *v += 1;
            }
        });
    }
    if next != levels {
        out.code = physical.from_levels(next);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMIGA: PhysicalPalette = PhysicalPalette::Rgb {
        r_bits: 4,
        g_bits: 4,
        b_bits: 4,
    };

    /// Affiche la roue en haut à gauche d'un panneau sans marge et
    /// retourne son rectangle et la couleur demandée.
    fn frame(ctx: &egui::Context, input: egui::RawInput, wanted: &mut Hsv) -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let marker = *wanted;
                    let paint = |h: Hsv| geo::snapped_rgba(&AMIGA, h);
                    hsv_wheel(ui, 200.0, wanted, marker, &paint, true);
                    rect = ui.min_rect();
                });
        });
        rect
    }

    fn click(ctx: &egui::Context, pos: Pos2, wanted: &mut Hsv) {
        let ev = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![egui::Event::PointerMoved(pos)],
            vec![ev(true)],
            vec![ev(false)],
        ] {
            frame(
                ctx,
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                wanted,
            );
        }
    }

    /// Un clic sur l'anneau change la teinte, un clic dans le carré la
    /// saturation et la valeur, avec l'orientation documentée.
    #[test]
    fn clicks_on_ring_and_square() {
        let ctx = egui::Context::default();
        let mut wanted = START;
        let rect = frame(&ctx, egui::RawInput::default(), &mut wanted);
        let c = rect.min + Vec2::splat(100.0);
        // Haut de l'anneau : 90° (entre le jaune et le vert).
        click(&ctx, c + Vec2::new(0.0, -90.0), &mut wanted);
        assert!((wanted.h - 90.0).abs() < 1.0, "{wanted:?}");
        assert_eq!((wanted.s, wanted.v), (1.0, 1.0));
        // Coin bas gauche du carré : saturation et valeur nulles.
        let corner = c + Vec2::new(-geo::SQUARE_HALF, geo::SQUARE_HALF) * 100.0;
        click(&ctx, corner + Vec2::new(1.0, -1.0), &mut wanted);
        assert!(wanted.s < 0.05 && wanted.v < 0.05, "{wanted:?}");
        assert!((wanted.h - 90.0).abs() < 1.0, "le carré garde la teinte");
        // Un clic entre le carré et l'anneau ne change rien.
        let before = wanted;
        click(&ctx, c + Vec2::new(60.0, 45.0), &mut wanted);
        assert_eq!(wanted, before);
    }

    /// Une image de [`physical_wheel`] (en haut à gauche d'un panneau sans
    /// marge) ; le code retourné est appliqué à `current`, comme le fait le
    /// dialogue. Retourne le rectangle du panneau et le code retourné.
    fn physical_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        current: &mut HwColor,
    ) -> (egui::Rect, Option<HwColor>) {
        let mut rect = egui::Rect::NOTHING;
        let mut chosen = None;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        rect = ui.min_rect();
                        chosen = physical_wheel(ui, &AMIGA, *current, 200.0);
                    });
            },
        );
        if let Some(code) = chosen {
            *current = code;
        }
        (rect, chosen)
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Position de la teinte `h` (degrés) au milieu de l'anneau.
    fn on_ring(rect: egui::Rect, h: f32) -> Pos2 {
        let a = h.to_radians();
        rect.min + Vec2::splat(100.0) + Vec2::new(a.cos(), -a.sin()) * 90.0
    }

    /// Le clic sur la roue d'une palette physique retourne un code exact.
    #[test]
    fn physical_wheel_click_returns_an_exact_code() {
        let ctx = egui::Context::default();
        let mut current = HwColor(0xF80);
        let (rect, chosen) = physical_frame(&ctx, Vec::new(), &mut current);
        assert_eq!(chosen, None, "l'affichage seul ne choisit rien");
        // Teinte 120° (vert) sur l'anneau, saturation et valeur gardées.
        let pos = on_ring(rect, 120.0);
        physical_frame(&ctx, vec![egui::Event::PointerMoved(pos)], &mut current);
        let (_, during) = physical_frame(&ctx, vec![button(pos, true)], &mut current);
        assert_eq!(during, None, "rien n'est appliqué bouton enfoncé");
        physical_frame(&ctx, vec![button(pos, false)], &mut current);
        assert_eq!(current, HwColor(0x0F0));
        assert!(AMIGA.contains(current));
    }

    /// Un glissement sur l'anneau n'applique qu'une couleur, au
    /// relâchement : une seule étape d'annulation par geste.
    #[test]
    fn physical_wheel_drag_applies_once_on_release() {
        let ctx = egui::Context::default();
        let mut current = HwColor(0xF00);
        let (rect, _) = physical_frame(&ctx, Vec::new(), &mut current);
        let mut chosen = Vec::new();
        let start = on_ring(rect, 0.0);
        let mut events = vec![
            vec![egui::Event::PointerMoved(start)],
            vec![button(start, true)],
        ];
        for h in [20.0, 60.0, 100.0, 120.0] {
            events.push(vec![egui::Event::PointerMoved(on_ring(rect, h))]);
        }
        events.push(vec![button(on_ring(rect, 120.0), false)]);
        let last = events.len() - 1;
        for (i, ev) in events.into_iter().enumerate() {
            let (_, c) = physical_frame(&ctx, ev, &mut current);
            if i < last {
                assert_eq!(
                    c, None,
                    "image {i} : rien n'est appliqué pendant le glissement"
                );
            }
            chosen.extend(c);
        }
        assert_eq!(chosen, vec![HwColor(0x0F0)]);
        assert_eq!(current, HwColor(0x0F0));
    }

    #[test]
    fn toggle_defaults_to_wheel_and_is_remembered() {
        let ctx = egui::Context::default();
        assert_eq!(picker_view(&ctx), PickerView::Wheel);
        set_picker_view(&ctx, PickerView::List);
        assert_eq!(picker_view(&ctx), PickerView::List);
    }

    #[test]
    fn mesh_size_is_bounded() {
        let paint = |h: Hsv| geo::snapped_rgba(&AMIGA, h);
        let mesh = wheel_mesh(Pos2::ZERO, 100.0, 30.0, &paint, true);
        assert_eq!(
            mesh.vertices.len(),
            4 * (RING_SEGMENTS + SQUARE_CELLS * SQUARE_CELLS)
        );
        // Aplats : chaque case ne montre qu'une couleur disponible.
        let available: Vec<Color32> = AMIGA
            .enumerate(4096)
            .unwrap()
            .into_iter()
            .map(|(_, c)| color32(c))
            .collect();
        assert!(mesh.vertices.iter().all(|v| available.contains(&v.color)));
    }
}
