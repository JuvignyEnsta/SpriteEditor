//! Sprites composés dans l'interface (ADR-055) :
//!
//! - panneau « Couches » : liste des couches de l'avant vers l'arrière, avec
//!   le numéro de sprite matériel, un œil par couche (affichage seulement,
//!   jamais enregistré), l'aperçu matériel et le coût en sprites ;
//! - dialogue « Couches du sprite composé » : création d'un sprite composé ou
//!   conversion du sprite courant (C64 : couche multicolore oui/non, couches
//!   haute résolution ; TMS9918A du MSX1 et du TI-99/4A : plans
//!   monochromes, ADR-056 ; V9938 des MSX2, MSX2+ et turbo R : technique
//!   superposition, OU à codes fixes ou OU à codes libres par ligne, plans et
//!   codes, ADR-057 ; Spectrum Next : tuiles 16×16 de l'image, ancre et
//!   relatifs, groupe composite ou unifié, offset de palette par tuile en
//!   4 bits, ADR-058 ; méta-sprites du CPC Plus et du RP6502 : tuiles de
//!   16×16 ou de 64×64 au plus, ADR-060 ; colonnes de paires attachées de
//!   l'Amiga OCS/ECS : 16 pixels de large, toute la hauteur, ADR-061, et
//!   AGA : 16, 32 ou 64 pixels selon FMODE, ADR-063 ; ordre
//!   libre) ; l'application est
//!   **une** étape
//!   annulable ; les erreurs de la pile bloquent, les avertissements (plus de
//!   4 plans TMS9918A) sont seulement affichés ;
//! - groupes de la palette : une ligne d'entrées par couche, avec un en-tête
//!   (V9938 : codes de chaque plan, puis leurs OU, puis les codes non
//!   représentables) ;
//! - V9938 : tableau des codes et du bit CC de chaque plan, ligne par ligne,
//!   pour la frame courante (affichage seulement) ;
//! - tuiles (Spectrum Next, CPC Plus, RP6502, colonnes de l'Amiga) : carte
//!   des cases (ajouter ou
//!   omettre une tuile), liste des tuiles avec leur position (Next :
//!   décalage par rapport à l'ancre et offset de palette ; palette groupée
//!   par tranche de 16 entrées).
//!
//! Les règles (nombre de couches, sens des index) viennent de
//! `sprite_hardware::compose` ; ce module ne fait que les présenter.

use crate::app::EditorApp;
use eframe::egui::{self, Color32, RichText, Vec2};
use sprite_core::{LayerKind, LayerStack, Px, Size, Sprite, SpriteRef, V9938Combine};
use sprite_hardware::ModeProfile;
use sprite_hardware::compose::{
    V9938_CC, decompose_frame, effective_stack, grid_cells, grid_sprites, layer_label,
    next_deduce_offsets, next_stack, next_tiles, next_unified, omit_empty_tiles, or_closure,
    set_layers, sprite_stack_diagnostics, stack_diagnostics, stack_tiles, tile_diagnostics,
    tile_grid, v9938_or_stack, v9938_technique,
};
use sprite_hardware::model::{AmigaChipset, CompositionRule, TileTarget};
use sprite_hardware::validate::{Location, Severity};
use sprite_i18n::{t, tr};

/// État du dialogue des couches.
pub struct LayersState {
    /// Sprite converti (`None` : nouveau sprite composé).
    target: Option<SpriteRef>,
    /// Couches en préparation, de l'avant vers l'arrière.
    draft: Vec<LayerKind>,
    /// Règle de composition du mode.
    rule: CompositionRule,
    /// Taille de l'image du sprite (Spectrum Next : grille des tuiles).
    size: Size,
}

impl LayersState {
    /// Dialogue de création : par défaut, C64, un contour haute résolution
    /// devant un corps multicolore (la combinaison classique) ; TMS9918A,
    /// deux plans (deux objets côte à côte par ligne) ; V9938, quatre plans
    /// combinés par OU de codes 1, 2, 4 et 8 (les 15 couleurs sur chaque
    /// ligne) ; tuiles (Spectrum Next, CPC Plus, RP6502), la grille complète
    /// des tuiles d'une image de taille `size` (taille du sprite qui sera
    /// créé ; Next : groupe composite).
    pub fn for_new(rule: CompositionRule, size: Size) -> Self {
        let draft = match rule {
            CompositionRule::NextRelative { .. } | CompositionRule::Tiles { .. } => {
                tile_grid(rule, size)
                    .layers
                    .iter()
                    .map(|l| l.kind)
                    .collect()
            }
            CompositionRule::C64MulticolorHires { .. } => {
                vec![LayerKind::C64Hires { slot: 1 }, LayerKind::C64Multicolor]
            }
            CompositionRule::PriorityOverlay { .. } => {
                vec![
                    LayerKind::TmsPlane { slot: 1 },
                    LayerKind::TmsPlane { slot: 2 },
                ]
            }
            CompositionRule::V9938Planes { .. } => {
                v9938_or_stack().layers.iter().map(|l| l.kind).collect()
            }
        };
        Self {
            target: None,
            draft,
            rule,
            size,
        }
    }

    /// Dialogue de conversion du sprite `r`, partant de sa pile effective.
    pub fn for_sprite(rule: CompositionRule, r: SpriteRef, sprite: &Sprite) -> Self {
        Self {
            target: Some(r),
            draft: effective_stack(rule, sprite)
                .layers
                .iter()
                .map(|l| l.kind)
                .collect(),
            rule,
            size: sprite.size,
        }
    }
}

/// Prochaine couche à ajouter : C64, couche haute résolution de plus petit
/// rang libre (1 à `max - 1`) ; TMS9918A, plan de plus petit rang libre (1 à
/// `max`) ; V9938, plan de plus petit rang libre (1 à 8), de la technique de
/// la pile (OU à codes fixes : code `2^r` pour le plan de rang `r` < 4, le
/// plus petit code absent sinon). Tuiles (Spectrum Next, CPC Plus, RP6502) :
/// aucune (les tuiles s'ajoutent sur la carte des cases, voir
/// [`tiles_layers_body`]).
fn free_layer(rule: CompositionRule, draft: &[LayerKind]) -> Option<LayerKind> {
    let max = rule.max_layers().min(usize::from(u8::MAX)) as u8;
    match rule {
        CompositionRule::NextRelative { .. } | CompositionRule::Tiles { .. } => None,
        CompositionRule::V9938Planes { .. } => {
            let used = |k: u8| {
                draft
                    .iter()
                    .any(|d| matches!(d, LayerKind::V9938Plane { slot, .. } if *slot == k))
            };
            let slot = (1..=max).find(|&k| !used(k))?;
            let stack = LayerStack::new(draft.iter().copied());
            let combine = match v9938_technique(&stack) {
                V9938Combine::OrCode(_) => {
                    let codes: Vec<u8> = draft.iter().filter_map(|d| fixed_code(*d)).collect();
                    let pow = 1u8 << draft.len().min(3);
                    let code = if draft.len() < 4 && !codes.contains(&pow) {
                        pow
                    } else {
                        (1..=15).find(|c| !codes.contains(c)).unwrap_or(1)
                    };
                    V9938Combine::OrCode(code)
                }
                other => other,
            };
            Some(LayerKind::V9938Plane { slot, combine })
        }
        CompositionRule::C64MulticolorHires { .. } => (1..max)
            .map(|slot| LayerKind::C64Hires { slot })
            .find(|k| !draft.contains(k)),
        CompositionRule::PriorityOverlay { .. } => (1..=max)
            .map(|slot| LayerKind::TmsPlane { slot })
            .find(|k| !draft.contains(k)),
    }
}

/// Code fixe d'un plan V9938 en OU à codes fixes.
fn fixed_code(kind: LayerKind) -> Option<u8> {
    match kind {
        LayerKind::V9938Plane {
            combine: V9938Combine::OrCode(c),
            ..
        } => Some(c),
        _ => None,
    }
}

/// Réécrit les plans V9938 du brouillon avec la technique `combine` (mêmes
/// rangs ; OU à codes fixes : codes 1, 2, 4, 8 puis les suivants libres).
fn set_technique(draft: &mut [LayerKind], combine: V9938Combine) {
    let mut used = Vec::new();
    for (r, kind) in draft.iter_mut().enumerate() {
        if let LayerKind::V9938Plane { combine: c, .. } = kind {
            *c = match combine {
                V9938Combine::OrCode(_) => {
                    let pow = 1u8 << r.min(3);
                    let code = if r < 4 {
                        pow
                    } else {
                        (1..=15).find(|x| !used.contains(x)).unwrap_or(1)
                    };
                    used.push(code);
                    V9938Combine::OrCode(code)
                }
                other => other,
            };
        }
    }
}

/// Pixels des frames de `sprite` qu'une pile V9938 `stack` ne représente pas
/// (problèmes de décomposition).
fn unrepresentable_pixels(rule: CompositionRule, sprite: &Sprite, stack: &LayerStack) -> usize {
    sprite
        .animations
        .iter()
        .flat_map(|a| &a.frames)
        .map(|f| decompose_frame(rule, stack, f).issues.len())
        .sum()
}

/// Sprites matériels d'une **grille × couches** (image plus grande qu'une
/// tuile : 24×21 sur le C64, ADR-073 ; 8×8 ou 16×16 sur le TMS9918A,
/// ADR-074), par rang de couche : `(numéro, colonne, ligne)` de chaque tuile
/// occupée. `None` hors grille (une couche = un sprite matériel).
fn grid_numbers(
    rule: CompositionRule,
    stack: &LayerStack,
    sprite: &Sprite,
) -> Option<Vec<Vec<(usize, u8, u8)>>> {
    if !rule.is_multi_tile(sprite.size) {
        return None;
    }
    let mut out = vec![Vec::new(); stack.len()];
    for (n, g) in grid_sprites(rule, stack, sprite).iter().enumerate() {
        if let Some(v) = out.get_mut(g.rank) {
            v.push((n, g.col, g.row));
        }
    }
    Some(out)
}

/// Libellé des sprites matériels d'une couche en grille : « sprites n+1 à
/// n+3 : tuiles (0, 0), (1, 0), (1, 1) », ou « aucune tuile occupée ».
fn grid_layer_text(tiles: &[(usize, u8, u8)]) -> String {
    let cells: Vec<String> = tiles
        .iter()
        .map(|&(_, c, r)| format!("({c}, {r})"))
        .collect();
    // Numéros consécutifs (couche par couche : C64, TMS9918A) ou non (V9938,
    // case par case, ADR-075).
    let consecutive = tiles.windows(2).all(|w| w[1].0 == w[0].0 + 1);
    match tiles {
        [] => t("aucune tuile occupée (aucun sprite matériel)").to_owned(),
        [(n, ..)] => tr!("sprite n+{n} : tuile {}", cells.join(", ")),
        [(a, ..), .., (b, ..)] if consecutive => {
            tr!("sprites n+{a} à n+{b} : tuiles {}", cells.join(", "))
        }
        _ => {
            let numbers: Vec<String> = tiles.iter().map(|&(n, ..)| format!("n+{n}")).collect();
            tr!(
                "sprites {} : tuiles {}",
                numbers.join(", "),
                cells.join(", ")
            )
        }
    }
}

/// Coût d'une grille × couches : texte (tuiles occupées = sprites matériels
/// sur le budget de la machine, grille de `cols`×`rows` tuiles de `tile` ;
/// pour une règle limitée par ligne, sprites de chaque rangée de tuiles,
/// `per_row`) et vrai si un budget est dépassé (affichage en rouge).
fn grid_cost_text(
    rule: CompositionRule,
    tile: Size,
    k: usize,
    (cols, rows): (u32, u32),
    per_row: &[usize],
) -> (String, bool) {
    let max = rule.total_sprites();
    let mut text = if matches!(rule, CompositionRule::V9938Planes { .. }) {
        tr!(
            "grille de {cols}×{rows} tuiles de {}×{} : {k} tuile(s) occupée(s) = {k} sprite(s) matériel(s) sur {max} (chaque tuile occupée d'un plan est un sprite, avec sa propre table de couleurs par ligne ; numéros case par case, plan de base puis plans en OU)",
            tile.width,
            tile.height
        )
    } else {
        tr!(
            "grille de {cols}×{rows} tuiles de {}×{} : {k} tuile(s) occupée(s) = {k} sprite(s) matériel(s) sur {max} (chaque tuile occupée d'une couche est un sprite, de sa couleur propre)",
            tile.width,
            tile.height
        )
    };
    let mut over = k > max;
    if k > max {
        text.push_str(&tr!(
            " ; les tuiles au-delà du sprite n+{} ne seraient pas affichées (réparation assistée : les effacer)",
            max - 1
        ));
    }
    if let Some(line) = rule.per_line() {
        let list: Vec<String> = per_row.iter().map(usize::to_string).collect();
        text.push_str(&tr!(
            " ; sprites par rangée de tuiles (le VDP en affiche {line} par ligne) : {}",
            list.join(", ")
        ));
        let full: Vec<String> = per_row
            .iter()
            .enumerate()
            .filter(|&(_, &n)| n > line)
            .map(|(r, _)| r.to_string())
            .collect();
        if !full.is_empty() {
            over = true;
            text.push_str(&tr!(
                " ; rangée(s) {} au-delà : leurs dernières tuiles ne seraient pas affichées (réparation assistée : les effacer)",
                full.join(", ")
            ));
        }
    }
    (text, over)
}

/// Sprites matériels par rangée de tuiles d'une grille × couches (voir
/// `compose::grid_row_counts`), d'après les tuiles occupées de `grid`.
fn grid_rows(rule: CompositionRule, size: Size, grid: &[Vec<(usize, u8, u8)>]) -> Vec<usize> {
    let rows = rule
        .grid_tile(size)
        .map_or(1, |t| grid_cells(t, size).1 as usize);
    let mut out = vec![0; rows];
    for &(n, _, row) in grid.iter().flatten() {
        if n < rule.total_sprites()
            && let Some(c) = out.get_mut(usize::from(row))
        {
            *c += 1;
        }
    }
    out
}

/// Texte du coût d'une pile de `k` couches selon la technique.
fn cost_text(rule: CompositionRule, k: usize) -> String {
    let max = rule.total_sprites();
    match rule.per_line() {
        None => tr!(
            "{k} sprite(s) matériel(s) sur {max} ; {} objet(s) de ce type au plus sur une ligne sans multiplexage",
            max / k.max(1)
        ),
        Some(line) => tr!(
            "{k} sprite(s) sur {max}, et {k} sprite(s) sur chacune des lignes de l'objet ; le VDP en affiche {line} par ligne : {} objet(s) de ce type côte à côte",
            line / k.max(1)
        ),
    }
}

/// Texte du coût d'une pile de tuiles (sprites matériels, objets de ce type
/// au plus, tuiles de la rangée la plus large) : Spectrum Next, le circuit
/// affiche au moins 100 sprites non agrandis par ligne (voir
/// `profiles::next`) ; CPC Plus, 16 sprites et aucune limite par ligne
/// documentée ; RP6502, pas de nombre fixe de sprites (budget de cycles par
/// ligne non modélisé) ; Amiga, deux canaux DMA sur 8 par colonne attachée.
fn tiles_cost_text(rule: CompositionRule, stack: &LayerStack) -> String {
    let max = rule.total_sprites();
    let tiles = stack_tiles(stack);
    let k = tiles.len();
    let widest = (0..=u8::MAX)
        .map(|row| tiles.iter().filter(|t| t.1 == row).count())
        .max()
        .unwrap_or(0);
    match rule {
        CompositionRule::Tiles {
            target:
                TileTarget::AmigaAttached {
                    chipset: AmigaChipset::Ocs,
                    ..
                },
        } => tr!(
            "{k} colonne(s) attachée(s) = {} canaux DMA sur {max} (une paire de sprites par colonne), soit {} objet(s) de ce type au plus ; les registres 17–31 sont communs à toutes les colonnes",
            2 * k,
            max / (2 * k).max(1)
        ),
        CompositionRule::Tiles {
            target: TileTarget::AmigaAttached { width, .. },
        } => tr!(
            "{k} colonne(s) attachée(s) de {width} pixels = {} canaux DMA sur {max} (une paire de sprites par colonne), soit {} objet(s) de ce type au plus ; la banque OSPRM (registres 17–31 avec BPLCON4 = $0011) est commune à toutes les colonnes",
            2 * k,
            max / (2 * k).max(1)
        ),
        CompositionRule::Tiles {
            target: TileTarget::Rp6502 { .. },
        } => tr!(
            "{k} tuile(s) = {k} entrée(s) du tableau des sprites (aucun nombre fixe de sprites) ; {widest} tuile(s) sur la rangée la plus large (budget de cycles par ligne du VGA non modélisé)"
        ),
        CompositionRule::Tiles { .. } => tr!(
            "{k} tuile(s) = {k} sprite(s) de l'ASIC sur {max}, soit {} objet(s) de ce type au plus ; {widest} tuile(s) sur la rangée la plus large (aucune limite par ligne documentée)",
            max / k.max(1)
        ),
        _ => tr!(
            "{k} tuile(s) = {k} sprite(s) matériel(s) sur {max}, soit {} objet(s) de ce type au plus ; {widest} tuile(s) sur la rangée la plus large (le circuit affiche au moins 100 sprites non agrandis par ligne)",
            max / k.max(1)
        ),
    }
}

/// Texte du coût d'une pile selon la technique (voir [`cost_text`] et
/// [`tiles_cost_text`]).
fn stack_cost_text(rule: CompositionRule, stack: &LayerStack) -> String {
    if rule.is_tiled() {
        tiles_cost_text(rule, stack)
    } else {
        cost_text(rule, stack.len())
    }
}

/// Pixels des frames de `sprite` dont l'index n'a plus de couche dans
/// `stack` (index de couche 1 à [`CompositionRule::max_index`] ; les autres
/// sont signalés ailleurs).
fn orphan_pixels(rule: CompositionRule, sprite: &Sprite, stack: &LayerStack) -> usize {
    let max = rule.max_index();
    sprite
        .animations
        .iter()
        .flat_map(|a| &a.frames)
        .flat_map(|f| f.pixels.data())
        .filter(|&&v| v != 0 && v <= max && stack.layer_of(v).is_none())
        .count()
}

/// Corps du dialogue ; retourne `true` pour le fermer.
pub fn layers_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut LayersState) -> bool {
    let max = st.rule.max_layers();
    match st.target.and_then(|r| app.doc.project.sprite(r).ok()) {
        Some(s) => ui.label(tr!("Couches du sprite « {} »", s.name)),
        None => ui.label(t("Nouveau sprite composé")),
    };
    if st.rule.is_tiled() {
        return tiles_layers_body(app, ui, st);
    }
    let tms = matches!(st.rule, CompositionRule::PriorityOverlay { .. });
    let v9938 = matches!(st.rule, CompositionRule::V9938Planes { .. });
    ui.label(
        RichText::new(if v9938 {
            t(
                "Le plan du haut est devant : il reçoit le plus petit numéro de sprite. L'image est dessinée en codes de couleur (0 à 15) ; la décomposition répartit les pixels entre les plans ligne par ligne. Superposition : un plan = une couleur par ligne. OU : le premier plan a le bit CC à 0, les suivants à 1, et là où ils se recouvrent le VDP affiche le OU de leurs codes.",
            )
        } else if tms {
            t(
                "Le plan du haut est devant : il reçoit le plus petit numéro de sprite. Chaque pixel appartient à un seul plan, d'une seule couleur ; l'ordre ne compte que si l'objet a plus de 4 plans : le VDP n'affiche que les 4 premiers sprites d'une ligne.",
            )
        } else {
            t(
                "La couche du haut est devant : elle reçoit le plus petit numéro de sprite matériel. Une couche haute résolution placée derrière la couche multicolore n'est visible que là où celle-ci est transparente.",
            )
        })
        .weak(),
    );
    if v9938 {
        let current = v9938_technique(&LayerStack::new(st.draft.iter().copied()));
        let mut chosen = current;
        ui.horizontal(|ui| {
            ui.label(t("Technique :"));
            ui.radio_value(&mut chosen, V9938Combine::Overlay, t("Superposition"))
                .on_hover_text(t("CC = 0 : chaque pixel vient d'un seul plan ; N plans = N couleurs par ligne"));
            if ui
                .radio(matches!(current, V9938Combine::OrCode(_)), t("OU, codes fixes"))
                .on_hover_text(t("Chaque plan a un code sur toutes ses lignes ; codes 1, 2, 4 et 8 : les 15 couleurs avec 4 plans"))
                .clicked()
            {
                chosen = V9938Combine::OrCode(1);
            }
            ui.radio_value(&mut chosen, V9938Combine::OrFree, t("OU, codes libres par ligne"))
                .on_hover_text(t("Les codes des plans sont cherchés ligne par ligne pour couvrir les couleurs de la ligne"));
        });
        let changed = std::mem::discriminant(&chosen) != std::mem::discriminant(&current);
        if changed {
            set_technique(&mut st.draft, chosen);
        }
    } else if !tms {
        let mut has_mc = st.draft.contains(&LayerKind::C64Multicolor);
        if ui
            .checkbox(
                &mut has_mc,
                t("Couche multicolore (3 couleurs, pixels doubles en largeur)"),
            )
            .changed()
        {
            if has_mc {
                if st.draft.len() < max {
                    st.draft.push(LayerKind::C64Multicolor);
                }
            } else {
                st.draft.retain(|k| *k != LayerKind::C64Multicolor);
            }
        }
    }
    let next = free_layer(st.rule, &st.draft).filter(|_| st.draft.len() < max);
    let add_label = if tms || v9938 {
        t("+ Plan")
    } else {
        t("+ Couche haute résolution")
    };
    if ui
        .add_enabled(next.is_some(), egui::Button::new(add_label))
        .clicked()
        && let Some(kind) = next
    {
        // C64 : nouvelle couche devant (contour) ; TMS9918A et V9938 :
        // nouveau plan derrière (les premiers restent affichés ; en OU, le
        // plan de base reste en tête).
        if tms || v9938 {
            st.draft.push(kind);
        } else {
            st.draft.insert(0, kind);
        }
    }
    let mut action: Option<(usize, isize)> = None; // (rang, −1 haut, +1 bas, 0 supprimer)
    // Grille × couches (ADR-073) : sprites matériels de chaque couche du
    // brouillon, d'après les pixels du sprite converti.
    let draft_stack = LayerStack::new(st.draft.iter().copied());
    let grid = st
        .target
        .and_then(|r| app.doc.project.sprite(r).ok())
        .and_then(|s| grid_numbers(st.rule, &draft_stack, s));
    egui::Grid::new("couches-brouillon")
        .striped(true)
        .show(ui, |ui| {
            let n = st.draft.len();
            let or = v9938 && v9938_technique(&LayerStack::new(st.draft.iter().copied())).is_or();
            for (r, kind) in st.draft.iter_mut().enumerate() {
                match grid.as_ref().and_then(|g| g.get(r)) {
                    Some(tiles) => ui.label(grid_layer_text(tiles)),
                    None => ui.label(tr!("sprite n+{r}")),
                };
                ui.label(layer_label(*kind, ""));
                if v9938 {
                    ui.label(if or && r > 0 { "CC = 1" } else { "CC = 0" });
                    if let LayerKind::V9938Plane {
                        combine: V9938Combine::OrCode(code),
                        ..
                    } = kind
                    {
                        ui.add(egui::DragValue::new(code).range(1..=15).prefix(t("code ")))
                            .on_hover_text(t(
                                "Code couleur du plan sur toutes ses lignes (1 à 15)",
                            ));
                    } else {
                        ui.label("");
                    }
                }
                if ui
                    .add_enabled(r > 0, egui::Button::new("↑"))
                    .on_hover_text(t("Placer devant"))
                    .clicked()
                {
                    action = Some((r, -1));
                }
                if ui
                    .add_enabled(r + 1 < n, egui::Button::new("↓"))
                    .on_hover_text(t("Placer derrière"))
                    .clicked()
                {
                    action = Some((r, 1));
                }
                if ui
                    .add_enabled(n > 1, egui::Button::new("✕"))
                    .on_hover_text(t("Retirer la couche"))
                    .clicked()
                {
                    action = Some((r, 0));
                }
                ui.end_row();
            }
        });
    match action {
        Some((r, 0)) => {
            st.draft.remove(r);
        }
        Some((r, d)) => {
            let to = (r as isize + d) as usize;
            st.draft.swap(r, to);
        }
        None => {}
    }
    match (&grid, st.rule.grid_tile(st.size)) {
        (Some(g), Some(tile)) => {
            let (text, over) = grid_cost_text(
                st.rule,
                tile,
                g.iter().map(Vec::len).sum(),
                grid_cells(tile, st.size),
                &grid_rows(st.rule, st.size, g),
            );
            if over {
                ui.colored_label(Color32::from_rgb(220, 50, 40), text);
            } else {
                ui.label(text);
            }
        }
        (None, Some(tile)) if st.size != tile => {
            let (cols, rows) = grid_cells(tile, st.size);
            if matches!(st.rule, CompositionRule::V9938Planes { .. }) {
                ui.label(tr!(
                    "Grille de {cols}×{rows} tuiles de {}×{} : chaque tuile occupée d'un plan sera un sprite matériel, avec sa propre table de couleurs par ligne (couleurs choisies tuile par tuile) ; {} au plus en tout, plans compris ; en OU, la tuile du plan de base d'une case occupée est toujours gardée.",
                    tile.width,
                    tile.height,
                    st.rule.total_sprites()
                ));
            } else {
                ui.label(tr!(
                    "Grille de {cols}×{rows} tuiles de {}×{} : chaque tuile occupée d'une couche sera un sprite matériel, de la couleur propre de la couche ; {} au plus en tout, couches comprises.",
                    tile.width,
                    tile.height,
                    st.rule.total_sprites()
                ));
            }
            if let Some(line) = st.rule.per_line() {
                ui.label(tr!(
                    "Au plus {line} tuiles occupées par rangée, tous plans confondus : le VDP n'affiche que {line} sprites par ligne."
                ));
            }
        }
        _ => {
            ui.label(cost_text(st.rule, st.draft.len()));
        }
    }
    let stack = draft_stack;
    let diagnostics = sprite_stack_diagnostics(st.rule, &stack, st.size, Location::default());
    for d in &diagnostics {
        let colour = if d.severity == Severity::Error {
            Color32::from_rgb(220, 50, 40)
        } else {
            Color32::from_rgb(220, 140, 30)
        };
        ui.colored_label(colour, d.message.as_str());
    }
    let blocking = diagnostics.iter().any(|d| d.severity == Severity::Error);
    if v9938 && let V9938Combine::OrCode(_) = v9938_technique(&stack) {
        let codes: Vec<u8> = st.draft.iter().filter_map(|k| fixed_code(*k)).collect();
        let set = or_closure(&codes);
        let shown: Vec<String> = (1..16)
            .filter(|v| set & (1 << v) != 0)
            .map(|v: u16| v.to_string())
            .collect();
        ui.label(tr!(
            "Codes affichables ({}) : {}",
            shown.len(),
            shown.join(", ")
        ));
    }
    let target = st.target.and_then(|r| app.doc.project.sprite(r).ok());
    if v9938 {
        let lost = target.map_or(0, |s| unrepresentable_pixels(st.rule, s, &stack));
        if lost > 0 && !blocking {
            ui.colored_label(
                Color32::from_rgb(220, 140, 30),
                tr!(
                    "{lost} pixel(s) ne seront pas représentables avec ces plans : la validation les signalera (réparation assistée possible)."
                ),
            );
        }
    } else {
        let orphans = target.map_or(0, |s| orphan_pixels(st.rule, s, &stack));
        if orphans > 0 {
            ui.colored_label(
                Color32::from_rgb(220, 140, 30),
                tr!(
                    "{orphans} pixel(s) appartiennent à des couches retirées : ils seront effacés."
                ),
            );
        }
    }
    apply_buttons(app, ui, st, &stack, blocking)
}

/// Pied du dialogue : boutons « Créer »/« Appliquer » (désactivé si
/// `blocking`) et « Annuler » ; retourne `true` pour fermer le dialogue.
fn apply_buttons(
    app: &mut EditorApp,
    ui: &mut egui::Ui,
    st: &LayersState,
    stack: &LayerStack,
    blocking: bool,
) -> bool {
    ui.label(
        RichText::new(t(
            "L'opération est enregistrée comme une étape annulable (Ctrl+Z).",
        ))
        .weak(),
    );
    let mut close = false;
    ui.horizontal(|ui| {
        let label = if st.target.is_some() {
            t("Appliquer")
        } else {
            t("Créer")
        };
        if ui
            .add_enabled(!blocking, egui::Button::new(label))
            .clicked()
        {
            match apply(app, st, stack.clone()) {
                Ok(msg) => app.notify(msg),
                Err(e) => app.notify(e),
            }
            close = true;
        }
        if ui.button(t("Annuler")).clicked() {
            close = true;
        }
    });
    close
}

/// Corps du dialogue des tuiles : Spectrum Next (sprites relatifs : type du
/// groupe, la première tuile est l'ancre, décalage par rapport à l'ancre,
/// offset de palette en 4 bits, « Déduire les offsets ») et méta-sprites du
/// CPC Plus et du RP6502 (tuiles juxtaposées et leur position) ; carte des
/// cases (cliquer ajoute ou omet une tuile), ordre, aides « Grille
/// complète » et « Omettre les tuiles vides » ; retourne `true` pour fermer
/// le dialogue.
fn tiles_layers_body(app: &mut EditorApp, ui: &mut egui::Ui, st: &mut LayersState) -> bool {
    let next = matches!(st.rule, CompositionRule::NextRelative { .. });
    let four_bit = matches!(
        st.rule,
        CompositionRule::NextRelative { four_bit: true, .. }
    );
    let tile = st.rule.tile_size().unwrap_or(Size::new(16, 16));
    let amiga = matches!(
        st.rule,
        CompositionRule::Tiles {
            target: TileTarget::AmigaAttached { .. }
        }
    );
    ui.label(
        RichText::new(match st.rule {
            CompositionRule::Tiles {
                target:
                    TileTarget::AmigaAttached {
                        chipset: AmigaChipset::Ocs,
                        ..
                    },
            } => t(
                "L'image est découpée en colonnes de 16 pixels sur toute sa hauteur : chaque colonne est une paire de sprites attachés (sprite pair et sprite impair, deux canaux DMA sur 8), placée à HSTART + 16 × colonne, au même VSTART que les autres. Toutes les colonnes affichent les registres 17–31, communs à toutes les paires attachées : 4 colonnes au plus. Une colonne omise n'est pas affichée.",
            ),
            CompositionRule::Tiles {
                target: TileTarget::AmigaAttached { .. },
            } => t(
                "L'image est découpée en colonnes de la largeur des sprites fixée par FMODE (16, 32 ou 64 pixels, commune à tout l'écran) sur toute sa hauteur : chaque colonne est une paire de sprites attachés (sprite pair et sprite impair, deux canaux DMA sur 8), placée à HSTART + largeur × colonne, au même VSTART que les autres. Toutes les colonnes affichent la banque de 16 registres choisie par OSPRM (BPLCON4, registres 17–31 par défaut), commune à toutes les paires attachées : 4 colonnes au plus. Une colonne omise n'est pas affichée.",
            ),
            CompositionRule::Tiles {
                target: TileTarget::CpcPlus { .. },
            } => t(
                "L'image est découpée en tuiles 16×16 : chaque tuile est un sprite de l'ASIC (16 au plus), placé à la position de l'objet plus celle de sa case, avec le même agrandissement et la palette commune des sprites. Une case sans tuile n'est pas affichée.",
            ),
            CompositionRule::Tiles { .. } => t(
                "L'image est découpée en tuiles de 64×64 au plus (bord droit et bas réduits au reste) : chaque tuile est une entrée du tableau des sprites du mode 5 personnalisé, placée à la position de l'objet plus celle de sa case, avec la palette du sprite. Une case sans tuile n'est pas affichée.",
            ),
            _ => t(
                "L'image est découpée en tuiles 16×16 : chaque tuile est un sprite matériel. La première tuile est l'ancre (position à l'écran, visibilité, format 4 ou 8 bits) ; les suivantes sont des sprites relatifs qui la suivent dans la table des attributs, placés par rapport à elle (décalage signé de −128 à 127 pixels). Une case sans tuile n'est pas affichée.",
            ),
        })
        .weak(),
    );
    let current = LayerStack::new(st.draft.iter().copied());
    // (colonne, ligne, offset de palette du Next ; 0 sinon).
    let mut tiles: Vec<(u8, u8, u8)> = if next {
        next_tiles(&current)
    } else {
        stack_tiles(&current)
            .into_iter()
            .map(|(c, r)| (c, r, 0))
            .collect()
    };
    let mut unified = next_unified(&current);
    let rule = st.rule;
    let build = |tiles: &[(u8, u8, u8)], unified: bool| -> LayerStack {
        if next {
            next_stack(tiles, unified)
        } else {
            LayerStack::new(
                tiles
                    .iter()
                    .map(|&(col, row, _)| LayerKind::Tile { col, row }),
            )
        }
    };
    let cells = |stack: &LayerStack| -> Vec<(u8, u8, u8)> {
        if next {
            next_tiles(stack)
        } else {
            stack_tiles(stack)
                .into_iter()
                .map(|(c, r)| (c, r, 0))
                .collect()
        }
    };
    if next {
        ui.horizontal(|ui| {
            ui.label(t("Groupe :"));
            ui.radio_value(&mut unified, false, t("Composite"))
                .on_hover_text(t("Chaque relatif garde ses propres miroirs, rotation et agrandissement ; l'ancre ne transmet que sa position, sa visibilité et son format"));
            ui.radio_value(&mut unified, true, t("Unifié"))
                .on_hover_text(t("Les miroirs, la rotation et l'agrandissement de l'ancre s'appliquent à tout le groupe, comme à un seul grand sprite"));
        });
    }
    let target = st.target.and_then(|r| app.doc.project.sprite(r).ok());
    ui.horizontal(|ui| {
        if ui
            .button(t("Grille complète"))
            .on_hover_text(if next {
                t("Une tuile par case 16×16 de l'image, l'ancre en haut à gauche")
            } else {
                t("Une tuile par case de l'image, ligne par ligne à partir du coin supérieur gauche")
            })
            .clicked()
        {
            tiles = cells(&build(&cells(&tile_grid(rule, st.size)), unified));
        }
        if ui
            .add_enabled(target.is_some(), egui::Button::new(t("Omettre les tuiles vides")))
            .on_hover_text(t("Retire les tuiles transparentes dans toutes les frames (moins de sprites matériels)"))
            .clicked()
            && let Some(s) = target
        {
            tiles = cells(&omit_empty_tiles(rule, &build(&tiles, unified), s));
        }
        if four_bit
            && ui
                .add_enabled(target.is_some(), egui::Button::new(t("Déduire les offsets")))
                .on_hover_text(t("Offset de chaque tuile : la tranche de 16 couleurs la plus employée par ses pixels"))
                .clicked()
            && let Some(s) = target
        {
            tiles = next_tiles(&next_deduce_offsets(rule, &next_stack(&tiles, unified), s));
        }
    });
    // Carte des cases : « ancre » (Next), rang de la tuile, ou « — » (case
    // omise).
    let cols = st.size.width.div_ceil(tile.width).min(255) as u8;
    let rows = st.size.height.div_ceil(tile.height).min(255) as u8;
    egui::Grid::new("tuiles-carte").show(ui, |ui| {
        for row in 0..rows {
            for col in 0..cols {
                let rank = tiles.iter().position(|t| (t.0, t.1) == (col, row));
                let text = match rank {
                    Some(0) if next => t("ancre").to_owned(),
                    Some(r) => tr!("n+{r}"),
                    None => "—".to_owned(),
                };
                if ui
                    .selectable_label(rank.is_some(), text)
                    .on_hover_text(tr!(
                        "Case ({col}, {row}) : cliquer pour ajouter ou omettre la tuile"
                    ))
                    .clicked()
                {
                    match rank {
                        Some(r) => {
                            tiles.remove(r);
                        }
                        None => tiles.push((col, row, 0)),
                    }
                }
            }
            ui.end_row();
        }
    });
    let anchor = tiles.first().map(|t| (t.0, t.1)).filter(|_| next);
    let x_mag = match rule {
        CompositionRule::Tiles {
            target: TileTarget::CpcPlus { x_mag },
        } => Some(u32::from(x_mag)),
        _ => None,
    };
    let mut action: Option<(usize, isize)> = None; // (rang, −1 avant, +1 après, 0 omettre)
    egui::Grid::new("tuiles-liste").striped(true).show(ui, |ui| {
        let n = tiles.len();
        for (r, cell) in tiles.iter_mut().enumerate() {
            if amiga {
                ui.label(tr!("paire n+{r}"));
            } else {
                ui.label(tr!("sprite n+{r}"));
            }
            let (x, y) = (
                u32::from(cell.0) * tile.width,
                u32::from(cell.1) * tile.height,
            );
            match (anchor.filter(|_| r > 0), next, x_mag) {
                (None, false, None) if amiga => ui.label(tr!(
                    "Colonne {} : HSTART + {x} pixels basse résolution, même VSTART",
                    cell.0
                )),
                (None, true, _) => ui.label(tr!("Ancre ({}, {})", cell.0, cell.1)),
                (Some((ac, ar)), _, _) => ui.label(tr!(
                    "Relatif ({}, {}) : décalage ({}, {})",
                    cell.0,
                    cell.1,
                    (i32::from(cell.0) - i32::from(ac)) * 16,
                    (i32::from(cell.1) - i32::from(ar)) * 16
                )),
                (None, false, Some(m)) => ui.label(tr!(
                    "Tuile ({}, {}) : X + {} pixels du mode 2, Y + {} lignes",
                    cell.0,
                    cell.1,
                    x * m,
                    y
                )),
                (None, false, None) => ui.label(tr!(
                    "Tuile ({}, {}) : position + ({x}, {y})",
                    cell.0,
                    cell.1
                )),
            };
            if four_bit {
                ui.add(egui::DragValue::new(&mut cell.2).range(0..=15).prefix(t("offset ")))
                    .on_hover_text(t("Offset de palette de la tuile (4 bits) : ses pixels emploient les entrées 16·offset à 16·offset + 15"));
            }
            if ui
                .add_enabled(r > 0, egui::Button::new("↑"))
                .on_hover_text(if next {
                    t("Placer avant (la première tuile est l'ancre)")
                } else {
                    t("Placer avant (numéro de sprite plus petit)")
                })
                .clicked()
            {
                action = Some((r, -1));
            }
            if ui
                .add_enabled(r + 1 < n, egui::Button::new("↓"))
                .on_hover_text(t("Placer après"))
                .clicked()
            {
                action = Some((r, 1));
            }
            if ui
                .add_enabled(n > 1, egui::Button::new("✕"))
                .on_hover_text(t("Omettre la tuile"))
                .clicked()
            {
                action = Some((r, 0));
            }
            ui.end_row();
        }
    });
    match action {
        Some((r, 0)) => {
            tiles.remove(r);
        }
        Some((r, d)) => tiles.swap(r, (r as isize + d) as usize),
        None => {}
    }
    // Next : la première tuile devient l'ancre, avec le type du groupe.
    let stack = build(&tiles, unified);
    st.draft = stack.layers.iter().map(|l| l.kind).collect();
    ui.label(tiles_cost_text(st.rule, &stack));
    let mut diagnostics = stack_diagnostics(st.rule, &stack, Location::default());
    diagnostics.extend(tile_diagnostics(
        st.rule,
        &stack,
        st.size,
        Location::default(),
    ));
    if stack.is_empty() {
        diagnostics.clear();
        ui.colored_label(
            Color32::from_rgb(220, 50, 40),
            if next {
                t("aucune tuile : ajouter au moins l'ancre (carte des cases)")
            } else {
                t("aucune tuile : ajouter au moins une tuile (carte des cases)")
            },
        );
    }
    for d in &diagnostics {
        let colour = if d.severity == Severity::Error {
            Color32::from_rgb(220, 50, 40)
        } else {
            Color32::from_rgb(220, 140, 30)
        };
        ui.colored_label(colour, d.message.as_str());
    }
    let blocking = stack.is_empty() || diagnostics.iter().any(|d| d.severity == Severity::Error);
    let target = st.target.and_then(|r| app.doc.project.sprite(r).ok());
    let lost = target.map_or(0, |s| unrepresentable_pixels(st.rule, s, &stack));
    if lost > 0 && !blocking {
        ui.colored_label(
            Color32::from_rgb(220, 140, 30),
            if next {
                tr!(
                    "{lost} pixel(s) ne seront pas affichés tels quels avec ces tuiles (case omise, tranche de palette) : la validation les signalera (réparation assistée possible)."
                )
            } else {
                tr!(
                    "{lost} pixel(s) tombent dans des cases sans tuile et ne seront pas affichés : la validation les signalera (réparation assistée possible)."
                )
            },
        );
    }
    apply_buttons(app, ui, st, &stack, blocking)
}

/// Applique la pile : conversion du sprite visé (pixels des couches
/// retirées effacés) ou création d'un sprite composé.
///
/// # Erreurs
/// Message pour la barre d'état (pile invalide, sprite introuvable).
fn apply(app: &mut EditorApp, st: &LayersState, stack: LayerStack) -> Result<String, String> {
    stack.check().map_err(|e| e.to_string())?;
    match st.target {
        Some(r) => {
            let mut sprite = app
                .doc
                .project
                .sprite(r)
                .map_err(|e| e.to_string())?
                .clone();
            let erased = set_layers(st.rule, &mut sprite, stack.clone());
            app.doc.replace_sprite(r, sprite)?;
            app.reset_inks();
            Ok(if erased > 0 {
                tr!("Couches modifiées ; {erased} pixel(s) de couches retirées effacés.")
            } else {
                t("Couches modifiées.").to_owned()
            })
        }
        None => {
            let sheet = app.doc.cursor.sprite.sheet;
            let n = app
                .doc
                .project
                .sheets
                .get(sheet)
                .map_or(0, |s| s.sprites.len());
            let mut sprite = app
                .new_sprite_for_mode(tr!("composé{}", n + 1))
                .ok_or_else(|| t("Impossible de créer le sprite.").to_owned())?;
            set_layers(st.rule, &mut sprite, stack.clone());
            app.doc.insert_new_sprite(sheet, n, sprite)?;
            app.doc.cursor.sprite = SpriteRef::new(sheet, n);
            app.doc.cursor.anim = 0;
            app.doc.cursor.frame = 0;
            app.reset_inks();
            Ok(tr!("Sprite composé de {} couche(s) créé.", stack.len()))
        }
    }
}

/// Groupes d'entrées de la palette : `(en-tête, index)`. Hors d'un mode
/// composé, un seul groupe sans en-tête ; sinon le premier groupe contient
/// l'index transparent, puis un groupe par couche (de l'avant vers
/// l'arrière, « Multicolore — sprite n+1 »…), puis les index sans couche.
/// TMS9918A : seuls les index sans couche **employés** par le sprite sont
/// listés (la palette a 33 entrées, une par plan possible).
pub(crate) fn palette_groups(
    mode: &ModeProfile,
    sprite: Option<&Sprite>,
    entries: usize,
) -> Vec<(Option<String>, Vec<usize>)> {
    let (Some(rule), Some(sprite)) = (mode.composition, sprite) else {
        return vec![(None, (0..entries).collect())];
    };
    let stack = effective_stack(rule, sprite);
    if let CompositionRule::NextRelative { four_bit, .. } = rule {
        return next_palette_groups(four_bit, &stack, entries);
    }
    // Méta-sprite juxtaposé : toutes les tuiles ont la même palette.
    if let CompositionRule::Tiles { .. } = rule {
        return vec![(None, (0..entries).collect())];
    }
    let mut groups = vec![(None, vec![0])];
    if !rule.index_per_layer() {
        return v9938_palette_groups(&stack, groups, entries);
    }
    let grid = grid_numbers(rule, &stack, sprite);
    for (r, layer) in stack.layers.iter().enumerate() {
        let indices: Vec<usize> = layer
            .kind
            .indices()
            .into_iter()
            .map(|i| i as usize)
            .filter(|&i| i < entries)
            .collect();
        let header = match grid.as_ref().and_then(|g| g.get(r)) {
            Some(tiles) => format!(
                "{} — {}",
                layer_label(layer.kind, &layer.name),
                grid_layer_text(tiles)
            ),
            None => tr!("{} — sprite n+{r}", layer_label(layer.kind, &layer.name)),
        };
        groups.push((Some(header), indices));
    }
    let used = |i: usize| {
        sprite
            .animations
            .iter()
            .flat_map(|a| &a.frames)
            .any(|f| f.pixels.data().contains(&(i as Px)))
    };
    let all_orphans = rule.per_line().is_none();
    let orphans: Vec<usize> = (1..entries)
        .filter(|&i| stack.layer_of(i as Px).is_none())
        .filter(|&i| all_orphans || used(i))
        .collect();
    if !orphans.is_empty() {
        groups.push((Some(t("Sans couche (non affichés)").to_owned()), orphans));
    }
    groups
}

/// Groupes de la palette d'un sprite du Spectrum Next : 8 bits, un seul
/// groupe (les 256 entrées) ; 4 bits, l'entrée transparente 3, puis une
/// tranche de 16 entrées par offset employé par les tuiles (« Tranche 1
/// (entrées 16 à 31) — tuiles (0, 0), (1, 0) »), sans les entrées
/// `16·k + 3` (quartet transparent), puis les autres tranches.
fn next_palette_groups(
    four_bit: bool,
    stack: &LayerStack,
    entries: usize,
) -> Vec<(Option<String>, Vec<usize>)> {
    if !four_bit {
        return vec![(None, (0..entries).collect())];
    }
    let tiles = next_tiles(stack);
    let slice = |k: usize| -> Vec<usize> {
        (16 * k..16 * k + 16)
            .filter(|&i| i % 16 != 3 && i < entries)
            .collect()
    };
    let mut groups = vec![(None, vec![3])];
    let mut used: Vec<usize> = tiles.iter().map(|t| usize::from(t.2)).collect();
    used.sort_unstable();
    used.dedup();
    for &k in &used {
        let names: Vec<String> = tiles
            .iter()
            .filter(|t| usize::from(t.2) == k)
            .map(|t| format!("({}, {})", t.0, t.1))
            .collect();
        groups.push((
            Some(tr!(
                "Tranche {k} (entrées {} à {}) — tuiles {}",
                16 * k,
                16 * k + 15,
                names.join(", ")
            )),
            slice(k),
        ));
    }
    let others: Vec<usize> = (0..entries.div_ceil(16))
        .filter(|k| !used.contains(k))
        .flat_map(slice)
        .collect();
    if !others.is_empty() {
        groups.push((
            Some(t("Autres tranches (aucune tuile de cet offset)").to_owned()),
            others,
        ));
    }
    groups
}

/// Groupes de la palette d'un sprite V9938 : OU à codes fixes, le code de
/// chaque plan (« Plan 1 (OU, code 1) — sprite n+0 »), puis les autres OU
/// de ces codes, puis les codes non représentables ; superposition et OU à
/// codes libres, tous les codes en un groupe (la décomposition les attribue
/// aux plans ligne par ligne).
fn v9938_palette_groups(
    stack: &LayerStack,
    mut groups: Vec<(Option<String>, Vec<usize>)>,
    entries: usize,
) -> Vec<(Option<String>, Vec<usize>)> {
    let all: Vec<usize> = (1..entries.min(16)).collect();
    if !matches!(v9938_technique(stack), V9938Combine::OrCode(_)) {
        groups.push((
            Some(t("Codes de couleur (plans attribués ligne par ligne)").to_owned()),
            all,
        ));
        return groups;
    }
    let mut placed = Vec::new();
    let mut codes = Vec::new();
    for (r, layer) in stack.layers.iter().enumerate() {
        if let Some(c) = fixed_code(layer.kind) {
            let c = usize::from(c);
            codes.push(c as u8);
            let indices: Vec<usize> = (c < entries && !placed.contains(&c))
                .then_some(c)
                .into_iter()
                .collect();
            placed.extend(&indices);
            groups.push((
                Some(tr!(
                    "{} — sprite n+{r}",
                    layer_label(layer.kind, &layer.name)
                )),
                indices,
            ));
        }
    }
    let set = or_closure(&codes);
    let (combined, lost): (Vec<usize>, Vec<usize>) = all
        .into_iter()
        .filter(|i| !placed.contains(i))
        .partition(|&i| set & (1 << i) != 0);
    if !combined.is_empty() {
        groups.push((Some(t("OU de plusieurs plans").to_owned()), combined));
    }
    if !lost.is_empty() {
        groups.push((
            Some(t("Non représentables (pas un OU des codes des plans)").to_owned()),
            lost,
        ));
    }
    groups
}

impl EditorApp {
    /// Panneau « Couches » d'un sprite d'un mode composé.
    pub fn layers_panel(&mut self, ui: &mut egui::Ui) {
        let Some(rule) = self.doc.mode().and_then(|m| m.composition) else {
            return;
        };
        let Some(sprite) = self.doc.sprite().cloned() else {
            return;
        };
        let ctx = self.doc.color_context();
        let stack = effective_stack(rule, &sprite).into_owned();
        let grid = grid_numbers(rule, &stack, &sprite);
        match (&grid, rule.grid_tile(sprite.size)) {
            (Some(g), Some(tile)) => {
                let (text, over) = grid_cost_text(
                    rule,
                    tile,
                    g.iter().map(Vec::len).sum(),
                    grid_cells(tile, sprite.size),
                    &grid_rows(rule, sprite.size, g),
                );
                if over {
                    ui.colored_label(Color32::from_rgb(220, 50, 40), text);
                } else {
                    ui.label(text);
                }
            }
            _ => {
                ui.label(stack_cost_text(rule, &stack));
            }
        }
        // Grille de plusieurs tuiles (ADR-074) : la limite par ligne porte sur
        // les tuiles de chaque rangée (coût ci-dessus), pas sur les plans.
        let line = rule
            .per_line()
            .filter(|_| grid.is_none())
            .unwrap_or(usize::MAX);
        let four_bit = matches!(rule, CompositionRule::NextRelative { four_bit: true, .. });
        for (r, layer) in stack.layers.iter().enumerate() {
            ui.horizontal(|ui| {
                let bit = 1u128 << r.min(127);
                let mut visible = self.view.hidden_layers & bit == 0;
                if ui
                    .checkbox(&mut visible, "")
                    .on_hover_text(t(
                        "Afficher la couche (affichage seulement : les données ne changent pas)",
                    ))
                    .changed()
                {
                    self.view.hidden_layers ^= bit;
                }
                // Couleur propre de la couche ($D027+n, attribut du plan ;
                // V9938 : code fixe du plan, aucune pour un code par ligne).
                let own: Option<Px> = match layer.kind {
                    LayerKind::C64Multicolor => Some(2),
                    LayerKind::C64Hires { slot } => {
                        Some(LayerKind::C64_HIRES_BASE + Px::from(slot))
                    }
                    LayerKind::TmsPlane { slot } => Some(Px::from(slot)),
                    LayerKind::V9938Plane { .. } => fixed_code(layer.kind).map(Px::from),
                    // Tuiles : pas de couleur propre (motif indexé).
                    LayerKind::NextAnchor { .. }
                    | LayerKind::NextRelative { .. }
                    | LayerKind::Tile { .. } => None,
                };
                if let (Some(i), Some(ctx)) = (own, ctx.as_ref()) {
                    let c = ctx.rgba(i);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgb(c.r, c.g, c.b));
                }
                if let Some(tiles) = grid.as_ref().and_then(|g| g.get(r)) {
                    // Grille × couches : une couche = ses tuiles occupées.
                    ui.label(format!(
                        "{} — {}",
                        layer_label(layer.kind, &layer.name),
                        grid_layer_text(tiles)
                    ));
                } else if rule.sprites_per_layer() == 2 {
                    // Amiga : une colonne = la paire attachée n+r (sprites
                    // 2(n+r) et 2(n+r)+1).
                    ui.label(tr!(
                        "paire n+{r} : {} (sprites pair et impair attachés)",
                        layer_label(layer.kind, &layer.name)
                    ));
                } else {
                    ui.label(tr!(
                        "sprite n+{r} : {}",
                        layer_label(layer.kind, &layer.name)
                    ));
                }
                if let LayerKind::V9938Plane { combine, .. } = layer.kind {
                    ui.label(if combine.is_or() && r > 0 {
                        "CC = 1"
                    } else {
                        "CC = 0"
                    });
                }
                if let Some((_, _, offset)) = layer.kind.next_tile().filter(|_| four_bit) {
                    ui.label(tr!("offset {offset}"));
                }
                if r >= line {
                    ui.colored_label(Color32::from_rgb(220, 140, 30), t("jamais affiché"))
                        .on_hover_text(tr!(
                            "Le VDP n'affiche que {line} sprites par ligne et tous les plans de l'objet couvrent les mêmes lignes."
                        ));
                }
            });
        }
        ui.checkbox(
            &mut self.view.hardware_preview,
            t("Aperçu matériel (couches décomposées, écarts surlignés)"),
        )
        .on_hover_text(match rule {
            CompositionRule::C64MulticolorHires { .. } => t(
                "Montre ce que le VIC-II affichera ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
            ),
            CompositionRule::PriorityOverlay { .. } => t(
                "Montre ce que le VDP TMS9918A affichera (4 sprites par ligne) ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
            ),
            CompositionRule::V9938Planes { .. } => t(
                "Montre ce que le VDP V9938 affichera (priorité et OU des plans à CC = 1) ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
            ),
            CompositionRule::NextRelative { .. } => t(
                "Montre ce que le circuit des sprites du Next affichera (tuiles omises transparentes, tranche de palette de chaque tuile en 4 bits) ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
            ),
            CompositionRule::Tiles { .. } => t(
                "Montre ce que les sprites matériels afficheront (tuiles omises transparentes) ; un pixel surligné en magenta ne peut pas être représenté (voir les diagnostics).",
            ),
        });
        if matches!(rule, CompositionRule::V9938Planes { .. }) {
            self.v9938_line_table(ui, rule, &stack);
        }
        if self.view.hidden_layers != 0 && ui.button(t("Tout afficher")).clicked() {
            self.view.hidden_layers = 0;
        }
        if ui.button(t("Couches…")).clicked() {
            self.dialog = Some(crate::dialogs::Dialog::Layers(LayersState::for_sprite(
                rule,
                self.doc.cursor.sprite,
                &sprite,
            )));
        }
    }
}

impl EditorApp {
    /// Tableau repliable des octets de couleur de chaque plan V9938, ligne
    /// par ligne, pour la frame courante : code (bits 3–0) et bit CC
    /// (affichage seulement).
    fn v9938_line_table(&self, ui: &mut egui::Ui, rule: CompositionRule, stack: &LayerStack) {
        let Some(frame) = self.doc.frame() else {
            return;
        };
        let d = decompose_frame(rule, stack, frame);
        egui::CollapsingHeader::new(t("Codes par ligne (frame courante)"))
            .id_salt("v9938-codes-par-ligne")
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t(
                        "Octet de la table de couleurs de chaque plan : code (bits 3–0), « + » quand le bit CC (6) est posé.",
                    ))
                    .weak(),
                );
                // Grille × couches (ADR-075) : une table par tuile, donc une
                // colonne par plan et par colonne de tuiles.
                let size = frame.size();
                let cols = d
                    .layers
                    .first()
                    .map_or(1, |l| (l.line_attrs.len() / size.height.max(1) as usize).max(1));
                let tw = (size.width as usize / cols).max(1) as i32;
                egui::Grid::new("v9938-codes").striped(true).show(ui, |ui| {
                    ui.label(t("ligne"));
                    for c in 0..cols {
                        for l in &d.layers {
                            if cols > 1 {
                                ui.label(tr!("plan {} col. {c}", l.rank));
                            } else {
                                ui.label(tr!("n+{}", l.rank));
                            }
                        }
                    }
                    ui.end_row();
                    for y in 0..size.height as i32 {
                        ui.label(y.to_string());
                        for c in 0..cols as i32 {
                            for l in &d.layers {
                                let a = l.line_attr(sprite_core::Point::new(c * tw, y));
                                let cc = if a & V9938_CC != 0 { "+" } else { "" };
                                ui.label(format!("{cc}{}", a & 15));
                            }
                        }
                        ui.end_row();
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogs::Dialog;
    use sprite_core::{Point, Project};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;

    fn composite_app() -> (egui::Context, EditorApp) {
        let ctx = egui::Context::default();
        let mut app = EditorApp::with_context(&ctx, None);
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let p = Project::new(
            "t",
            "c64",
            "hw-composite",
            default_palette(mode),
            mode.default_size,
            0,
        )
        .unwrap();
        app.set_document(crate::document::Document::new(p, None));
        (ctx, app)
    }

    fn rule() -> CompositionRule {
        CompositionRule::C64MulticolorHires { max_sprites: 8 }
    }

    #[test]
    fn palette_is_grouped_by_layer() {
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let mut s = Sprite::new("s", sprite_core::Size::new(24, 21), 0).unwrap();
        s.layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 2 },
            LayerKind::C64Multicolor,
        ]));
        let g = palette_groups(mode, Some(&s), 11);
        assert_eq!(g[0], (None, vec![0]));
        assert_eq!(g[1].1, vec![5]);
        assert_eq!(g[2].1, vec![1, 2, 3]);
        // Index sans couche : 4, 6 à 10.
        assert_eq!(g[3].1, vec![4, 6, 7, 8, 9, 10]);
        let (_, simple) = find_mode("c64", "hw-multicolor").unwrap();
        assert_eq!(
            palette_groups(simple, Some(&s), 4),
            vec![(None, vec![0, 1, 2, 3])]
        );
    }

    #[test]
    fn converting_a_sprite_is_one_undo_step_and_erases_orphans() {
        let (_, mut app) = composite_app();
        // Sprite simple (multicolore) avec une paire peinte.
        app.doc.begin_stroke();
        let f = app.doc.stroke_frame().unwrap();
        f.pixels.set(Point::new(0, 0), 2);
        f.pixels.set(Point::new(1, 0), 2);
        app.doc.end_stroke(crate::document::EditMode::Strict);
        let r = app.doc.cursor.sprite;
        let before = app.doc.project.clone();
        // Couches haute résolution seules : la paire multicolore est effacée.
        let mut st = LayersState::for_sprite(rule(), r, app.doc.sprite().unwrap());
        st.draft = vec![LayerKind::C64Hires { slot: 1 }];
        let stack = LayerStack::new(st.draft.iter().copied());
        assert_eq!(orphan_pixels(rule(), app.doc.sprite().unwrap(), &stack), 2);
        apply(&mut app, &st, stack).unwrap();
        let s = app.doc.sprite().unwrap();
        assert!(s.layers.is_some());
        assert_eq!(
            s.animations[0].frames[0].pixels.get(Point::new(0, 0)),
            Some(0)
        );
        app.undo();
        assert_eq!(app.doc.project, before);
    }

    #[test]
    fn creating_a_composite_sprite_and_panel_render() {
        let (ctx, mut app) = composite_app();
        let st = LayersState::for_new(rule(), sprite_core::Size::new(24, 21));
        let stack = LayerStack::new(st.draft.iter().copied());
        apply(&mut app, &st, stack).unwrap();
        assert_eq!(app.doc.project.sheets[0].sprites.len(), 2);
        assert_eq!(app.doc.cursor.sprite, SpriteRef::new(0, 1));
        assert_eq!(
            app.doc
                .sprite()
                .unwrap()
                .layers
                .as_ref()
                .map(LayerStack::len),
            Some(2)
        );
        // L'encre par défaut appartient à une couche du sprite.
        let ink = match app.primary {
            sprite_core::Ink::Color(v) => v,
            sprite_core::Ink::Erase => 0,
        };
        let stack = app.doc.sprite().unwrap().layers.clone().unwrap();
        assert!(stack.layer_of(ink).is_some());
        // Rendu sans fenêtre : panneaux, palette groupée, dialogue.
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            rule(),
            app.doc.cursor.sprite,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        app.view.hidden_layers = 1;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
        // L'affichage seul ne crée aucune étape d'historique.
        assert_eq!(app.doc.history.undo_len(), 1);
    }

    /// Grille × couches du V9938 (ADR-075) : numéros case par case (non
    /// consécutifs pour un plan), coût comparé aux 8 sprites par ligne,
    /// tableau des codes par ligne avec une colonne par plan et par colonne
    /// de tuiles.
    #[test]
    fn v9938_grid_numbers_and_cost() {
        let rule = CompositionRule::V9938Planes {
            per_line: 8,
            max_or: 4,
        };
        let size = sprite_core::Size::new(48, 16);
        let mut s = Sprite::new("grand", size, 0).unwrap();
        s.layers = Some(LayerStack::new([
            LayerKind::V9938Plane {
                slot: 1,
                combine: V9938Combine::OrCode(1),
            },
            LayerKind::V9938Plane {
                slot: 2,
                combine: V9938Combine::OrCode(2),
            },
        ]));
        let f = &mut s.animations[0].frames[0];
        for c in 0..3 {
            f.pixels.set(sprite_core::Point::new(16 * c, 0), 3);
        }
        let stack = s.layers.clone().unwrap();
        let g = grid_numbers(rule, &stack, &s).unwrap();
        assert_eq!(g[0], vec![(0, 0, 0), (2, 1, 0), (4, 2, 0)]);
        assert_eq!(
            grid_layer_text(&g[0]),
            "sprites n+0, n+2, n+4 : tuiles (0, 0), (1, 0), (2, 0)"
        );
        let rows = grid_rows(rule, size, &g);
        assert_eq!(rows, vec![6]);
        let tile = rule.grid_tile(size).unwrap();
        let (text, over) = grid_cost_text(rule, tile, 6, (3, 1), &rows);
        assert!(
            text.contains("propre table de couleurs par ligne"),
            "{text}"
        );
        assert!(
            text.contains("le VDP en affiche 8 par ligne) : 6") && !over,
            "{text}"
        );
        let (_, over) = grid_cost_text(rule, tile, 10, (5, 1), &[10]);
        assert!(over);
        // Le panneau et sa table des codes s'affichent sans erreur.
        let (ctx, mut app) = composite_app();
        let (_, mode) = find_mode("msx2", "hw-composite").unwrap();
        let mut p =
            sprite_core::Project::new("t", "msx2", "hw-composite", default_palette(mode), size, 0)
                .unwrap();
        p.sheets[0].sprites[0] = s.clone();
        app.set_document(crate::document::Document::new(p, None));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.v9938_line_table(ui, rule, &stack);
            });
        });
    }

    /// Grille × couches du TMS9918A (ADR-074) : tuiles de 16×16 ou 8×8 selon
    /// l'image, sprites par rangée de tuiles comparés aux 4 sprites par
    /// ligne (rouge au-delà).
    #[test]
    fn tms_grid_cost_shows_sprites_per_row_against_the_line_limit() {
        let rule = CompositionRule::PriorityOverlay {
            max_sprites: 32,
            per_line: 4,
        };
        let size = sprite_core::Size::new(64, 32);
        let mut s = Sprite::new("grand", size, 0).unwrap();
        s.layers = Some(LayerStack::new(
            (1..=2).map(|slot| LayerKind::TmsPlane { slot }),
        ));
        let f = &mut s.animations[0].frames[0];
        for c in 0..4 {
            f.pixels.set(Point::new(16 * c, 16), 1);
        }
        f.pixels.set(Point::new(0, 0), 2);
        let stack = s.layers.clone().unwrap();
        let g = grid_numbers(rule, &stack, &s).unwrap();
        assert_eq!(g[0].len(), 4);
        assert_eq!(g[1], vec![(4, 0, 0)]);
        let rows = grid_rows(rule, size, &g);
        assert_eq!(rows, vec![1, 4]);
        let tile = rule.grid_tile(size).unwrap();
        let (text, over) = grid_cost_text(rule, tile, 5, (4, 2), &rows);
        assert!(
            text.contains("grille de 4×2 tuiles de 16×16 : 5 tuile(s)"),
            "{text}"
        );
        assert!(
            text.contains("le VDP en affiche 4 par ligne) : 1, 4"),
            "{text}"
        );
        assert!(!over, "{text}");
        let (text, over) = grid_cost_text(rule, tile, 6, (4, 2), &[1, 5]);
        assert!(over && text.contains("rangée(s) 1 au-delà"), "{text}");
        // 16×16 : pas de grille, la règle par plan d'ADR-056 demeure.
        let small = Sprite::new("p", sprite_core::Size::new(16, 16), 0).unwrap();
        assert!(grid_numbers(rule, &stack, &small).is_none());
        // 24×8 : tuiles de 8×8.
        assert_eq!(
            rule.grid_tile(sprite_core::Size::new(24, 8)),
            Some(sprite_core::Size::new(8, 8))
        );
    }

    /// Grille × couches (ADR-073) : libellés des tuiles par couche, coût et
    /// rendu du panneau, de la palette et du dialogue avec un sprite 72×42.
    #[test]
    fn grid_sprite_lists_tiles_per_layer_and_budget() {
        let (ctx, mut app) = composite_app();
        let (_, mode) = find_mode("c64", "hw-composite").unwrap();
        let size = sprite_core::Size::new(72, 42);
        let mut s = Sprite::new("grand", size, 0).unwrap();
        s.layers = Some(LayerStack::new([
            LayerKind::C64Hires { slot: 1 },
            LayerKind::C64Multicolor,
        ]));
        let f = &mut s.animations[0].frames[0];
        f.pixels.set(Point::new(30, 0), 4); // contour, tuile (1, 0)
        for (x, y) in [(0, 0), (48, 0), (0, 21), (24, 21), (48, 21)] {
            f.pixels.set(Point::new(x, y), 2);
            f.pixels.set(Point::new(x + 1, y), 2);
        }
        let stack = s.layers.clone().unwrap();
        let g = grid_numbers(rule(), &stack, &s).unwrap();
        assert_eq!(g[0], vec![(0, 1, 0)]);
        assert_eq!(g[1].len(), 5);
        assert_eq!(grid_layer_text(&g[0]), "sprite n+0 : tuile (1, 0)");
        assert_eq!(
            grid_layer_text(&g[1]),
            "sprites n+1 à n+5 : tuiles (0, 0), (2, 0), (0, 1), (1, 1), (2, 1)"
        );
        let tile = sprite_core::Size::new(24, 21);
        let (text, over) = grid_cost_text(rule(), tile, 6, (3, 2), &[]);
        assert!(text.contains("tuiles de 24×21 : 6 tuile(s)"), "{text}");
        assert!(text.contains("6 sprite(s) matériel(s) sur 8") && !over);
        let (text, over) = grid_cost_text(rule(), tile, 9, (3, 3), &[]);
        assert!(text.contains("au-delà du sprite n+7") && over);
        // Hors grille (24×21) : une couche = un sprite.
        let small = Sprite::new("p", sprite_core::Size::new(24, 21), 0).unwrap();
        assert!(grid_numbers(rule(), &stack, &small).is_none());
        let groups = palette_groups(mode, Some(&s), 16);
        assert!(
            groups[2]
                .0
                .as_deref()
                .unwrap()
                .contains("sprites n+1 à n+5")
        );
        // Rendu sans fenêtre du panneau et du dialogue.
        app.doc.project.sheets[0].sprites[0] = s;
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            rule(),
            app.doc.cursor.sprite,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
    }

    #[test]
    fn strokes_snap_multicolor_pairs() {
        let (_, mut app) = composite_app();
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(4, 2), 3);
        // Le mode strict accepte : la paire a été complétée.
        let out = app.doc.end_stroke(crate::document::EditMode::Strict);
        assert_eq!(out, crate::document::StrokeOutcome::Committed(None));
        let f = app.doc.frame().unwrap();
        assert_eq!(f.pixels.get(Point::new(5, 2)), Some(3));
        assert_eq!(app.doc.history.undo_len(), 1);
    }

    #[test]
    fn strict_mode_rejects_a_hidden_pixel() {
        let (_, mut app) = composite_app();
        let r = app.doc.cursor.sprite;
        let mut s = app.doc.sprite().unwrap().clone();
        // Couche haute résolution derrière la couche multicolore.
        s.layers = Some(LayerStack::new([
            LayerKind::C64Multicolor,
            LayerKind::C64Hires { slot: 1 },
        ]));
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 1);
        s.animations[0].frames[0].pixels.set(Point::new(1, 0), 1);
        app.doc.replace_sprite(r, s).unwrap();
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(1, 0), 4);
        assert!(matches!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Rejected(_)
        ));
        assert_eq!(
            app.doc.frame().unwrap().pixels.get(Point::new(1, 0)),
            Some(1)
        );
        // La réparation assistée existe pour une frame fautive.
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(1, 0), 4);
        app.doc.end_stroke(crate::document::EditMode::Assisted);
        assert!(matches!(Dialog::repair(&app), Dialog::Repair { .. }));
    }

    fn tms_app(machine: &str) -> (egui::Context, EditorApp) {
        tms_app_mode(machine, "hw-composite")
    }

    fn tms_app_mode(machine: &str, mode_id: &str) -> (egui::Context, EditorApp) {
        let ctx = egui::Context::default();
        let mut app = EditorApp::with_context(&ctx, None);
        let (_, mode) = find_mode(machine, mode_id).unwrap();
        let p = Project::new(
            "t",
            machine,
            mode_id,
            default_palette(mode),
            mode.default_size,
            sprite_hardware::model::default_fill(mode),
        )
        .unwrap();
        app.set_document(crate::document::Document::new(p, None));
        (ctx, app)
    }

    fn tms_rule() -> CompositionRule {
        CompositionRule::PriorityOverlay {
            max_sprites: 32,
            per_line: 4,
        }
    }

    #[test]
    fn tms_palette_groups_list_planes_and_used_orphans_only() {
        let (_, mode) = find_mode("ti99", "hw-composite").unwrap();
        let mut s = Sprite::new("s", sprite_core::Size::new(16, 16), 0).unwrap();
        s.layers = Some(LayerStack::new([
            LayerKind::TmsPlane { slot: 3 },
            LayerKind::TmsPlane { slot: 1 },
        ]));
        let g = palette_groups(mode, Some(&s), 33);
        assert_eq!(g.len(), 3);
        assert_eq!(g[1].1, vec![3]);
        assert_eq!(g[2].1, vec![1]);
        // Un index sans plan employé par le sprite apparaît.
        s.animations[0].frames[0].pixels.set(Point::new(0, 0), 7);
        let g = palette_groups(mode, Some(&s), 33);
        assert_eq!(g[3].1, vec![7]);
    }

    #[test]
    fn tms_dialog_adds_planes_and_warns_beyond_four() {
        let mut st = LayersState::for_new(tms_rule(), sprite_core::Size::new(16, 16));
        assert_eq!(
            st.draft,
            vec![
                LayerKind::TmsPlane { slot: 1 },
                LayerKind::TmsPlane { slot: 2 }
            ]
        );
        for _ in 0..3 {
            let k = free_layer(st.rule, &st.draft).unwrap();
            st.draft.push(k);
        }
        assert_eq!(st.draft[4], LayerKind::TmsPlane { slot: 5 });
        let stack = LayerStack::new(st.draft.iter().copied());
        let d = stack_diagnostics(st.rule, &stack, Location::default());
        // Avertissement seulement : la création reste possible.
        assert!(d.iter().all(|d| d.severity == Severity::Warning));
        assert!(cost_text(st.rule, 2).contains("2 objet(s)"));
        assert!(
            cost_text(v9938_rule(), 4).starts_with("4 sprite(s) sur 32,"),
            "{}",
            cost_text(v9938_rule(), 4)
        );
        assert!(cost_text(v9938_rule(), 4).contains(": 2 objet(s)"));
        // 32 plans au plus.
        st.draft = (1..=32).map(|slot| LayerKind::TmsPlane { slot }).collect();
        assert_eq!(free_layer(st.rule, &st.draft), None);
    }

    #[test]
    fn tms_composite_creation_panel_and_strict_line_limit() {
        let (ctx, mut app) = tms_app("msx1");
        let mut st = LayersState::for_new(tms_rule(), sprite_core::Size::new(16, 16));
        st.draft = (1..=5).map(|slot| LayerKind::TmsPlane { slot }).collect();
        let stack = LayerStack::new(st.draft.iter().copied());
        apply(&mut app, &st, stack).unwrap();
        assert_eq!(app.doc.cursor.sprite, SpriteRef::new(0, 1));
        // Un pixel du 5e plan est refusé en mode strict (jamais affiché).
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(3, 3), 5);
        assert!(matches!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Rejected(_)
        ));
        // Un pixel du 4e plan est accepté.
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(3, 3), 4);
        assert_eq!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Committed(None)
        );
        // Rendu sans fenêtre : panneau des couches, palette groupée, dialogue.
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            tms_rule(),
            app.doc.cursor.sprite,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
        // Création + un trait accepté : deux étapes d'historique.
        assert_eq!(app.doc.history.undo_len(), 2);
    }

    fn v9938_rule() -> CompositionRule {
        CompositionRule::V9938Planes {
            per_line: 8,
            max_or: 4,
        }
    }

    fn v9938(slot: u8, combine: V9938Combine) -> LayerKind {
        LayerKind::V9938Plane { slot, combine }
    }

    #[test]
    fn v9938_dialog_defaults_to_or_1_2_4_8_and_switches_technique() {
        let mut st = LayersState::for_new(v9938_rule(), sprite_core::Size::new(16, 16));
        let codes: Vec<u8> = st.draft.iter().filter_map(|k| fixed_code(*k)).collect();
        assert_eq!(codes, vec![1, 2, 4, 8]);
        // 5e plan en OU à codes fixes : premier code libre.
        assert_eq!(
            free_layer(st.rule, &st.draft),
            Some(v9938(5, V9938Combine::OrCode(3)))
        );
        set_technique(&mut st.draft, V9938Combine::Overlay);
        assert!(st.draft.iter().all(|k| matches!(
            k,
            LayerKind::V9938Plane {
                combine: V9938Combine::Overlay,
                ..
            }
        )));
        assert_eq!(
            free_layer(st.rule, &st.draft),
            Some(v9938(5, V9938Combine::Overlay))
        );
        set_technique(&mut st.draft, V9938Combine::OrCode(1));
        let codes: Vec<u8> = st.draft.iter().filter_map(|k| fixed_code(*k)).collect();
        assert_eq!(codes, vec![1, 2, 4, 8]);
        // 5 plans en OU : erreur de pile (4 au plus).
        st.draft.push(free_layer(st.rule, &st.draft).unwrap());
        let stack = LayerStack::new(st.draft.iter().copied());
        let d = stack_diagnostics(st.rule, &stack, Location::default());
        assert!(d.iter().any(|d| d.severity == Severity::Error));
        // 8 plans au plus.
        st.draft = (1..=8).map(|k| v9938(k, V9938Combine::Overlay)).collect();
        assert_eq!(free_layer(st.rule, &st.draft), None);
    }

    #[test]
    fn v9938_palette_groups_follow_the_technique() {
        let (_, mode) = find_mode("msx2", "hw-composite").unwrap();
        let mut s = Sprite::new("s", sprite_core::Size::new(16, 16), 0).unwrap();
        s.layers = Some(LayerStack::new([
            v9938(1, V9938Combine::OrCode(1)),
            v9938(2, V9938Combine::OrCode(2)),
        ]));
        let g = palette_groups(mode, Some(&s), 16);
        assert_eq!(g.len(), 5);
        assert_eq!(g[1].1, vec![1]);
        assert_eq!(g[2].1, vec![2]);
        assert_eq!(g[3].1, vec![3]);
        assert_eq!(g[4].1, (4..16).collect::<Vec<_>>());
        s.layers = Some(LayerStack::new([v9938(1, V9938Combine::OrFree)]));
        let g = palette_groups(mode, Some(&s), 16);
        assert_eq!(g.len(), 2);
        assert_eq!(g[1].1, (1..16).collect::<Vec<_>>());
    }

    #[test]
    fn v9938_composite_creation_panel_and_strict_codes() {
        let (ctx, mut app) = tms_app("msx2plus");
        let mut st = LayersState::for_new(v9938_rule(), sprite_core::Size::new(16, 16));
        st.draft = vec![
            v9938(1, V9938Combine::OrCode(1)),
            v9938(2, V9938Combine::OrCode(2)),
        ];
        let stack = LayerStack::new(st.draft.iter().copied());
        apply(&mut app, &st, stack).unwrap();
        assert_eq!(app.doc.cursor.sprite, SpriteRef::new(0, 1));
        // Code 4 : pas un OU de 1 et 2, refusé en mode strict.
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(3, 3), 4);
        assert!(matches!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Rejected(_)
        ));
        // Code 3 = 1 | 2 : accepté.
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(3, 3), 3);
        assert_eq!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Committed(None)
        );
        // Rendu sans fenêtre : panneau (tableau des codes par ligne), palette
        // groupée, aperçu matériel et dialogue.
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            v9938_rule(),
            app.doc.cursor.sprite,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
        assert_eq!(app.doc.history.undo_len(), 2);
        // Conversion en superposition : pas d'effacement des pixels.
        let sprite = app.doc.sprite().unwrap().clone();
        let over = LayerStack::new([
            v9938(1, V9938Combine::Overlay),
            v9938(2, V9938Combine::Overlay),
        ]);
        assert_eq!(unrepresentable_pixels(v9938_rule(), &sprite, &over), 0);
        let st = LayersState::for_sprite(v9938_rule(), app.doc.cursor.sprite, &sprite);
        apply(&mut app, &st, over).unwrap();
        assert_eq!(
            app.doc.sprite().unwrap().animations[0].frames[0]
                .pixels
                .get(Point::new(3, 3)),
            Some(3)
        );
    }

    fn next_rule() -> CompositionRule {
        CompositionRule::NextRelative {
            four_bit: true,
            max_sprites: 128,
        }
    }

    #[test]
    fn next_dialog_defaults_to_the_full_grid_with_an_anchor_first() {
        let st = LayersState::for_new(next_rule(), sprite_core::Size::new(48, 32));
        assert_eq!(st.draft.len(), 6);
        assert!(matches!(
            st.draft[0],
            LayerKind::NextAnchor {
                col: 0,
                row: 0,
                unified: false,
                ..
            }
        ));
        assert!(
            st.draft[1..]
                .iter()
                .all(|k| matches!(k, LayerKind::NextRelative { .. }))
        );
        // Les tuiles ne s'ajoutent que sur la carte des cases.
        assert_eq!(free_layer(st.rule, &st.draft), None);
        let stack = LayerStack::new(st.draft.iter().copied());
        let text = tiles_cost_text(st.rule, &stack);
        assert!(
            text.starts_with("6 tuile(s) = 6 sprite(s) matériel(s) sur 128, soit 21 objet(s)"),
            "{text}"
        );
        assert!(
            text.contains("; 3 tuile(s) sur la rangée la plus large"),
            "{text}"
        );
    }

    #[test]
    fn next_palette_groups_follow_tile_offsets() {
        let (_, mode) = find_mode("spectrum-next", "hw-composite-4bit").unwrap();
        let mut s = Sprite::new("s", sprite_core::Size::new(32, 16), 3).unwrap();
        s.layers = Some(next_stack(&[(0, 0, 2), (1, 0, 2)], false));
        let g = palette_groups(mode, Some(&s), 256);
        assert_eq!(g[0], (None, vec![3]));
        assert!(
            g[1].0
                .as_deref()
                .unwrap()
                .contains("Tranche 2 (entrées 32 à 47)")
        );
        // Sans l'entrée 35 (quartet 3, transparent).
        assert_eq!(g[1].1.len(), 15);
        assert!(!g[1].1.contains(&35));
        assert_eq!(g[2].1.len(), 15 * 15);
        let (_, eight) = find_mode("spectrum-next", "hw-composite-8bit").unwrap();
        assert_eq!(palette_groups(eight, Some(&s), 256).len(), 1);
    }

    #[test]
    fn next_composite_offsets_panel_and_strict_slices() {
        let (ctx, mut app) = tms_app_mode("spectrum-next", "hw-composite-4bit");
        let r = app.doc.cursor.sprite;
        assert_eq!(
            app.doc.sprite().unwrap().size,
            sprite_core::Size::new(32, 32)
        );
        // Offsets 0 à 3 par tuile : une étape annulable, aucun pixel effacé.
        let st = LayersState::for_sprite(next_rule(), r, app.doc.sprite().unwrap());
        assert_eq!(st.draft.len(), 4);
        let stack = next_stack(&[(0, 0, 0), (1, 0, 1), (0, 1, 2), (1, 1, 3)], false);
        apply(&mut app, &st, stack).unwrap();
        // Index 23 (tranche 1) : accepté dans la tuile (1, 0)…
        app.doc.begin_stroke();
        app.doc
            .stroke_frame()
            .unwrap()
            .pixels
            .set(Point::new(16, 0), 23);
        assert_eq!(
            app.doc.end_stroke(crate::document::EditMode::Strict),
            crate::document::StrokeOutcome::Committed(None)
        );
        // … refusé dans la tuile (0, 0) d'offset 0 ; quartet 3 refusé.
        for v in [23, 19] {
            app.doc.begin_stroke();
            app.doc
                .stroke_frame()
                .unwrap()
                .pixels
                .set(Point::new(0, 0), v);
            assert!(matches!(
                app.doc.end_stroke(crate::document::EditMode::Strict),
                crate::document::StrokeOutcome::Rejected(_)
            ));
        }
        // « Déduire les offsets » retrouve l'offset 1 de la tuile (1, 0).
        let s = app.doc.sprite().unwrap();
        let deduced = next_deduce_offsets(next_rule(), &tile_grid(next_rule(), s.size), s);
        assert_eq!(next_tiles(&deduced)[1], (1, 0, 1));
        // Rendu sans fenêtre : panneau (œil d'une tuile de rang > 31),
        // palette par tranches, aperçu matériel et dialogue.
        app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
            next_rule(),
            r,
            app.doc.sprite().unwrap(),
        )));
        app.view.hardware_preview = true;
        app.view.hidden_layers = 1 << 2 | 1 << 100;
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                crate::dialogs::show(&mut app, ctx);
            });
        }
        assert!(matches!(app.dialog, Some(Dialog::Layers(_))));
        assert_eq!(app.doc.history.undo_len(), 2);
        app.undo();
        app.undo();
        assert_eq!(app.doc.sprite().unwrap().layers, None);
    }

    fn cpc_rule() -> CompositionRule {
        CompositionRule::Tiles {
            target: TileTarget::CpcPlus { x_mag: 2 },
        }
    }

    fn rp_rule() -> CompositionRule {
        CompositionRule::Tiles {
            target: TileTarget::Rp6502 { bpp: 4 },
        }
    }

    fn amiga_rule() -> CompositionRule {
        CompositionRule::Tiles {
            target: TileTarget::AmigaAttached {
                chipset: AmigaChipset::Ocs,
                width: 16,
            },
        }
    }

    fn aga_rule() -> CompositionRule {
        CompositionRule::Tiles {
            target: TileTarget::AmigaAttached {
                chipset: AmigaChipset::Aga,
                width: 64,
            },
        }
    }

    /// Amiga AGA (ADR-063) : colonnes de 64 pixels, deux canaux chacune,
    /// banque OSPRM commune.
    #[test]
    fn aga_column_dialog_counts_channels() {
        let st = LayersState::for_new(aga_rule(), sprite_core::Size::new(192, 40));
        assert_eq!(st.draft.len(), 3);
        let text = tiles_cost_text(st.rule, &LayerStack::new(st.draft.iter().copied()));
        assert!(
            text.starts_with("3 colonne(s) attachée(s) de 64 pixels = 6 canaux DMA sur 8"),
            "{text}"
        );
        assert!(text.contains("banque OSPRM"), "{text}");
        let (_, mode) = find_mode("amiga-aga", "hw-composite-64").unwrap();
        let s = Sprite::new("s", sprite_core::Size::new(256, 16), 0).unwrap();
        assert_eq!(palette_groups(mode, Some(&s), 16).len(), 1);
    }

    /// Amiga (ADR-061) : colonnes de 16 pixels sur toute la hauteur, deux
    /// canaux par colonne, palette commune.
    #[test]
    fn amiga_column_dialog_counts_channels() {
        let st = LayersState::for_new(amiga_rule(), sprite_core::Size::new(48, 40));
        assert_eq!(
            st.draft,
            vec![
                LayerKind::Tile { col: 0, row: 0 },
                LayerKind::Tile { col: 1, row: 0 },
                LayerKind::Tile { col: 2, row: 0 }
            ]
        );
        let text = tiles_cost_text(st.rule, &LayerStack::new(st.draft.iter().copied()));
        assert!(
            text.starts_with("3 colonne(s) attachée(s) = 6 canaux DMA sur 8"),
            "{text}"
        );
        assert!(text.contains("1 objet(s)"), "{text}");
        let (_, mode) = find_mode("amiga-ocs", "hw-composite").unwrap();
        let s = Sprite::new("s", sprite_core::Size::new(64, 16), 0).unwrap();
        assert_eq!(palette_groups(mode, Some(&s), 16).len(), 1);
    }

    #[test]
    fn meta_sprite_dialog_defaults_to_the_full_grid_and_counts_sprites() {
        let st = LayersState::for_new(cpc_rule(), sprite_core::Size::new(48, 32));
        assert_eq!(st.draft.len(), 6);
        assert!(st.draft.iter().all(|k| matches!(k, LayerKind::Tile { .. })));
        assert_eq!(st.draft[3], LayerKind::Tile { col: 0, row: 1 });
        assert_eq!(free_layer(st.rule, &st.draft), None);
        let stack = LayerStack::new(st.draft.iter().copied());
        let text = tiles_cost_text(st.rule, &stack);
        assert!(
            text.starts_with("6 tuile(s) = 6 sprite(s) de l'ASIC sur 16, soit 2 objet(s)"),
            "{text}"
        );
        assert!(
            text.contains("aucune limite par ligne documentée"),
            "{text}"
        );
        // RP6502 : tuiles de 64, aucun nombre fixe de sprites.
        let st = LayersState::for_new(rp_rule(), sprite_core::Size::new(100, 72));
        assert_eq!(st.draft.len(), 4);
        let text = tiles_cost_text(st.rule, &LayerStack::new(st.draft.iter().copied()));
        assert!(text.contains("aucun nombre fixe de sprites"), "{text}");
        assert!(text.contains("non modélisé"), "{text}");
        // Une seule palette pour toutes les tuiles.
        let (_, mode) = find_mode("cpc-plus", "hw-composite-x2").unwrap();
        let s = Sprite::new("s", sprite_core::Size::new(32, 32), 0).unwrap();
        assert_eq!(palette_groups(mode, Some(&s), 16).len(), 1);
    }

    #[test]
    fn meta_sprite_omitted_tile_panel_and_strict_mode() {
        for (machine, mode_id, rule, side, tiles) in [
            ("cpc-plus", "hw-composite-x2", cpc_rule(), 16, 4),
            ("rp6502", "hw-composite-4bpp", rp_rule(), 64, 2),
            ("amiga-ocs", "hw-composite", amiga_rule(), 16, 2),
            ("amiga-aga", "hw-composite-64", aga_rule(), 64, 2),
        ] {
            let (ctx, mut app) = tms_app_mode(machine, mode_id);
            let r = app.doc.cursor.sprite;
            // Grille complète par défaut (CPC Plus 32×32, RP6502 128×64).
            let st = LayersState::for_sprite(rule, r, app.doc.sprite().unwrap());
            assert_eq!(st.draft.len(), tiles, "{machine}");
            // Tuile (0, 0) omise : une étape annulable, aucun pixel effacé.
            let stack = LayerStack::new(
                st.draft
                    .iter()
                    .copied()
                    .filter(|k| *k != LayerKind::Tile { col: 0, row: 0 }),
            );
            apply(&mut app, &st, stack).unwrap();
            // Pixel dans une tuile présente : accepté ; dans la case omise :
            // refusé en mode strict.
            for (p, ok) in [(Point::new(side, 0), true), (Point::new(0, 0), false)] {
                app.doc.begin_stroke();
                app.doc.stroke_frame().unwrap().pixels.set(p, 1);
                let out = app.doc.end_stroke(crate::document::EditMode::Strict);
                assert_eq!(
                    matches!(out, crate::document::StrokeOutcome::Committed(_)),
                    ok,
                    "{machine} {p:?} : {out:?}"
                );
            }
            // « Omettre les tuiles vides » : seule la tuile (1, 0) peinte reste.
            let s = app.doc.sprite().unwrap();
            let kept = omit_empty_tiles(rule, &tile_grid(rule, s.size), s);
            assert_eq!(stack_tiles(&kept), vec![(1, 0)], "{machine}");
            // Rendu sans fenêtre : panneau, aperçu matériel et dialogue.
            app.dialog = Some(Dialog::Layers(LayersState::for_sprite(
                rule,
                r,
                app.doc.sprite().unwrap(),
            )));
            app.view.hardware_preview = true;
            app.view.hidden_layers = 1 << 1;
            for _ in 0..3 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::SidePanel::left("g").show(ctx, |ui| app.left_panel(ui));
                    egui::SidePanel::right("d").show(ctx, |ui| app.right_panel(ui));
                    egui::CentralPanel::default().show(ctx, |ui| app.canvas_panel(ui));
                    crate::dialogs::show(&mut app, ctx);
                });
            }
            assert!(matches!(app.dialog, Some(Dialog::Layers(_))), "{machine}");
            assert_eq!(app.doc.history.undo_len(), 2, "{machine}");
            app.undo();
            app.undo();
            assert_eq!(app.doc.sprite().unwrap().layers, None, "{machine}");
        }
    }
}
