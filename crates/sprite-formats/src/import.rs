//! Import PNG avec quantification contrôlée (niveau B).
//!
//! Une image importée est convertie dans le modèle de couleur du mode cible :
//!
//! - mode direct : couleurs arrondies à la profondeur du mode ;
//! - mode indexé : soit **projection sur la palette courante**
//!   ([`PaletteStrategy::MapToCurrent`]), soit **reconstruction** d'une
//!   palette (median cut puis couleur physique la plus proche,
//!   [`PaletteStrategy::Rebuild`], seulement pour les palettes libres, les
//!   registres matériels et, en 16 couleurs Enterprise, les entrées 0 à 7).
//!
//! La transparence PNG (alpha < seuil) devient masque, index transparent ou
//! alpha selon le mode. Le résultat peut **ne pas respecter** les contraintes
//! locales (color clash…) : il est alors signalé par le validateur et ne
//! peut pas être exporté nativement avant réparation.

use crate::error::FormatError;
use crate::png_io::decode_png;
use sprite_core::{Frame, HwColor, Ink, Palette, Point, Rgba8, Size, Sprite, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::model::{ColorModel, ModeProfile, PaletteRule, SlotRole};
use sprite_hardware::quantize::{free_palette, median_cut, unique_colors};
use sprite_i18n::tr;
use sprite_render::Image;

/// Stratégie de palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PaletteStrategy {
    /// Couleur la plus proche dans la palette courante.
    #[default]
    MapToCurrent,
    /// Nouvelle palette calculée à partir de l'image (palettes libres).
    Rebuild,
}

/// Options d'import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportOptions {
    /// Découpe en cellules de cette taille (une frame par cellule, lecture
    /// ligne par ligne). `None` = image entière en une frame.
    pub cell: Option<Size>,
    /// Stratégie de palette.
    pub palette: PaletteStrategy,
    /// Seuil d'alpha en dessous duquel un pixel est transparent.
    pub alpha_threshold: u8,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            cell: None,
            palette: PaletteStrategy::MapToCurrent,
            alpha_threshold: 128,
        }
    }
}

/// Résultat d'un import.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportResult {
    /// Frames importées (même taille).
    pub frames: Vec<Frame>,
    /// Palette à utiliser (nouvelle si reconstruite, sinon copie de la
    /// palette courante).
    pub palette: Palette,
    /// Remarques (couleurs réduites…).
    pub notes: Vec<String>,
}

/// Importe un PNG.
///
/// # Erreurs
/// PNG invalide, découpe impossible.
pub fn import_png(
    bytes: &[u8],
    mode: &'static ModeProfile,
    current: &Palette,
    sprite: Option<&Sprite>,
    opts: &ImportOptions,
) -> Result<ImportResult, FormatError> {
    let img = decode_png(bytes)?;
    import_image(&img, mode, current, sprite, opts)
}

/// Importe une image déjà décodée.
///
/// # Erreurs
/// Découpe impossible.
pub fn import_image(
    img: &Image,
    mode: &'static ModeProfile,
    current: &Palette,
    sprite: Option<&Sprite>,
    opts: &ImportOptions,
) -> Result<ImportResult, FormatError> {
    let mut notes = Vec::new();
    let cell = opts.cell.unwrap_or(img.size);
    if cell.width == 0
        || cell.height == 0
        || cell.width > img.size.width
        || cell.height > img.size.height
    {
        return Err(FormatError::Unsupported(tr!(
            "cellule {}×{} incompatible avec l'image {}×{}",
            cell.width,
            cell.height,
            img.size.width,
            img.size.height
        )));
    }
    let shr640 = mode
        .constraints
        .contains(&sprite_hardware::model::Constraint::Shr640Columns);
    let palette = match (mode.color, opts.palette) {
        // Mode 640 (IIGS) : une sous-palette de 4 couleurs par classe de
        // colonnes (x mod 4).
        (_, PaletteStrategy::Rebuild) if shr640 => {
            let mut cols: [Vec<Rgba8>; 4] = Default::default();
            for y in 0..img.size.height {
                for x in 0..img.size.width {
                    if let Some(c) = img.get(x, y).filter(|c| c.a >= opts.alpha_threshold) {
                        cols[(x % 4) as usize].push(c);
                    }
                }
            }
            notes.push(tr!(
                "4 sous-palettes de 4 couleurs construites colonne par colonne (mode 640)"
            ));
            Palette::new(
                current.name.clone(),
                sprite_hardware::profiles::apple2gs::shr640_palette(&cols),
            )
        }
        // Palettes par ligne (IIGS) : 16 palettes tirées des lignes de
        // l'image (sprite_hardware::line_palette::build_banks).
        (
            ColorModel::Indexed {
                physical,
                max_entries,
                ..
            },
            PaletteStrategy::Rebuild,
        ) if mode.line_palette().is_some() => {
            let bank = usize::from(mode.line_palette().unwrap_or(16).max(1));
            let rows: Vec<Vec<Rgba8>> = (0..img.size.height)
                .map(|y| {
                    (0..img.size.width)
                        .filter_map(|x| img.get(x, y))
                        .filter(|c| c.a >= opts.alpha_threshold)
                        .collect()
                })
                .collect();
            notes.push(tr!(
                "{} palettes de {bank} couleurs construites à partir des lignes de l'image",
                max_entries / bank
            ));
            Palette::new(
                current.name.clone(),
                sprite_hardware::line_palette::build_banks(
                    &rows,
                    physical,
                    max_entries / bank,
                    bank,
                ),
            )
        }
        (
            ColorModel::Indexed {
                physical,
                max_entries,
                rule: PaletteRule::Free,
            },
            PaletteStrategy::Rebuild,
        ) => {
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            // Entrée transparente réservée (ex. code 0 des sprites MSX2) :
            // aucune couleur de l'image n'y est placée.
            let transparent = match mode.transparency {
                Transparency::Index(t) => {
                    Some((t as usize, current.get(t as usize).unwrap_or(HwColor(0))))
                }
                // Remplissage (IIGS) : l'entrée 0 n'est jamais affichée.
                _ if mode.fill_mode() => Some((0, current.get(0).unwrap_or(HwColor(0)))),
                _ => None,
            };
            let room = max_entries - usize::from(transparent.is_some());
            if uniq.len() > room {
                notes.push(tr!("{} couleurs réduites à {room}", uniq.len()));
            }
            let mut codes = free_palette(physical, max_entries, transparent, &uniq);
            if codes.is_empty() {
                codes.push(physical.nearest(Rgba8::BLACK));
            }
            Palette::new(current.name.clone(), codes)
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::NickFixBias,
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // Enterprise 16 couleurs : entrées 0 à 7 recalculées depuis
            // l'image ; le bloc FIXBIAS (entrées 8 à 15) de la palette
            // courante est conservé.
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            if uniq.len() > 8 {
                notes.push(tr!(
                    "{} couleurs réduites à 8 (entrées 8 à 15 : bloc FIXBIAS de la palette courante conservé)",
                    uniq.len()
                ));
            }
            let rebuilt = free_palette(physical, 8, None, &uniq);
            let codes: Vec<HwColor> = (0..current.entries.len().max(8))
                .map(|i| {
                    rebuilt
                        .get(i)
                        .filter(|_| i < 8)
                        .or_else(|| current.entries.get(i))
                        .copied()
                        .unwrap_or_else(|| physical.nearest(Rgba8::BLACK))
                })
                .collect();
            Palette::new(current.name.clone(), codes)
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::Roles(roles),
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // Registres matériels : les couleurs les plus représentatives
            // sont affectées aux entrées peignables (partagées ou propres),
            // l'entrée transparente reste inchangée.
            let slots: Vec<usize> = roles
                .iter()
                .enumerate()
                .filter(|(_, r)| **r != SlotRole::Transparent)
                .map(|(i, _)| i)
                .collect();
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            let reduced = median_cut(&uniq, slots.len());
            if uniq.len() > slots.len() {
                notes.push(tr!("{} couleurs réduites à {}", uniq.len(), slots.len()));
            }
            let mut pal = current.clone();
            for (slot, c) in slots.iter().zip(reduced) {
                if let Some(e) = pal.entries.get_mut(*slot) {
                    *e = physical.nearest(c);
                }
            }
            pal
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::HalfBrite,
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // Amiga EHB : 32 registres recalculés, puis leurs demi-teintes.
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            if uniq.len() > 32 {
                notes.push(tr!(
                    "{} couleurs réduites à 32 registres (+ 32 demi-teintes)",
                    uniq.len()
                ));
            }
            Palette::new(
                current.name.clone(),
                sprite_hardware::quantize::half_brite_palette(physical, &uniq),
            )
        }
        (
            ColorModel::Indexed {
                physical,
                max_entries,
                rule: PaletteRule::BackgroundAndSet(sets),
            },
            PaletteStrategy::Rebuild,
        ) => {
            // CGA 320×200 : fond et jeu fixe les plus proches de l'image.
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            if uniq.len() > max_entries {
                notes.push(tr!(
                    "{} couleurs réduites à {max_entries} (fond + jeu de couleurs fixes)",
                    uniq.len()
                ));
            }
            let codes =
                sprite_hardware::quantize::background_and_set_palette(physical, sets, &uniq);
            if codes.is_empty() {
                current.clone()
            } else {
                Palette::new(current.name.clone(), codes)
            }
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::SharedThenFixed { shared, fixed },
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // TED multicolore : registres communs = couleurs les plus
            // fréquentes de l'image ; les 121 couleurs imposées suivent.
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            Palette::new(
                current.name.clone(),
                sprite_hardware::quantize::shared_then_fixed_palette(
                    physical,
                    shared,
                    fixed,
                    &current.entries,
                    &uniq,
                ),
            )
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::Slots(slots),
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // Hector HR : un code par registre commun, la demi-teinte
            // seulement sur le registre 2.
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            if uniq.len() > slots.len() {
                notes.push(tr!(
                    "{} couleurs réduites à {} registres communs à l'écran",
                    uniq.len(),
                    slots.len()
                ));
            }
            Palette::new(
                current.name.clone(),
                sprite_hardware::quantize::slots_palette(physical, slots, &current.entries, &uniq),
            )
        }
        (
            ColorModel::Indexed {
                physical,
                rule: PaletteRule::Gtia(g),
                ..
            },
            PaletteStrategy::Rebuild,
        ) => {
            // Atari 8 bits : registres choisis ensemble, l'entrée calculée
            // par le GTIA refaite (OU de la paire, teinte du fond en
            // GRAPHICS 8).
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .copied(),
            );
            notes.push(tr!("palette du GTIA : {}", g.describe()));
            Palette::new(
                current.name.clone(),
                sprite_hardware::quantize::gtia_palette(physical, g, &current.entries, &uniq),
            )
        }
        (ColorModel::Direct { .. }, PaletteStrategy::Rebuild) if mode.base_palette().is_some() => {
            // HAM : registres de base recalculés (median cut) ; SCREEN 10/11 :
            // 16 couleurs de palette (3 bits par composante). Les pixels non
            // conformes sont approchés par la réparation assistée ci-dessous.
            let (physical, n) = mode.base_palette().unwrap_or((mode.color.physical(), 16));
            let uniq = unique_colors(
                img.pixels
                    .iter()
                    .filter(|c| c.a >= opts.alpha_threshold)
                    .map(|&c| physical.to_rgba(physical.nearest(c)).unwrap_or(c)),
            );
            if uniq.len() > n {
                notes.push(if mode.ham().is_some() {
                    tr!(
                        "{n} registres de base choisis parmi {} couleurs ; les autres s'obtiennent en Hold-And-Modify",
                        uniq.len()
                    )
                } else {
                    tr!(
                        "{n} couleurs de palette choisies parmi {} ; les autres sont en YJK",
                        uniq.len()
                    )
                });
            }
            let mut codes = free_palette(physical, n, None, &uniq);
            if codes.is_empty() {
                codes.push(physical.nearest(Rgba8::BLACK));
            }
            Palette::new(current.name.clone(), codes)
        }
        (_, PaletteStrategy::Rebuild) => {
            notes.push(tr!(
                "palette imposée par le mode : projection sur la palette courante"
            ));
            current.clone()
        }
        _ => current.clone(),
    };
    let ctx = ColorContext::new(mode, &palette, sprite);
    let cols = img.size.width / cell.width;
    let rows = img.size.height / cell.height;
    if cols * cell.width != img.size.width || rows * cell.height != img.size.height {
        notes.push(tr!(
            "bords de l'image ignorés (taille non multiple de la cellule)"
        ));
    }
    let mut frames = Vec::new();
    let mut changed = 0usize;
    for r in 0..rows {
        for c in 0..cols {
            let mut f = Frame::new(cell, 0)?;
            for p in cell.rect().points() {
                let src = img
                    .get(c * cell.width + p.x as u32, r * cell.height + p.y as u32)
                    .unwrap_or(Rgba8::TRANSPARENT);
                // Couleur directe : grille du mode (ou couleur de palette
                // égale en SCREEN 10/11) ; indexé : entrée la plus proche.
                let v = if shr640 {
                    // Sous-palette de la colonne (x mod 4).
                    sprite_hardware::repair::shr640_nearest(&ctx, src, p.x as u32)
                } else if mode.fill_mode() {
                    // L'index 0 signifierait « répéter le point de gauche ».
                    sprite_hardware::fill::quantize_explicit(&ctx, src)
                } else {
                    ctx.quantize(src)
                };
                if src.a < opts.alpha_threshold
                    && mode.transparency != sprite_core::Transparency::Alpha
                {
                    f.pixels.set(p, v);
                    f.paint(Point::new(p.x, p.y), Ink::Erase, mode.transparency);
                } else {
                    if ctx.rgba(v).to_rgb24() != src.to_rgb24() {
                        changed += 1;
                    }
                    f.paint(p, Ink::Color(v), mode.transparency);
                }
            }
            if let Some(bank) = mode.line_palette() {
                // Une palette par ligne : la plus fidèle aux couleurs de
                // l'image, pixels ramenés à sa couleur la plus proche.
                use sprite_hardware::line_palette::{best_bank, nearest_in_bank};
                for y in 0..cell.height as i32 {
                    let pts: Vec<Point> = (0..cell.width as i32)
                        .map(|x| Point::new(x, y))
                        .filter(|&p| f.is_opaque(p, mode.transparency))
                        .collect();
                    let src: Vec<Rgba8> = pts
                        .iter()
                        .map(|p| {
                            img.get(c * cell.width + p.x as u32, r * cell.height + p.y as u32)
                                .unwrap_or(Rgba8::BLACK)
                        })
                        .collect();
                    if let Some((b, _)) = best_bank(&src, &ctx.colors, bank) {
                        for (&p, &s) in pts.iter().zip(&src) {
                            if let Some((q, _)) = nearest_in_bank(s, &ctx.colors, b, bank) {
                                f.paint(p, Ink::Color(q), mode.transparency);
                            }
                        }
                    }
                }
            }
            if mode.base_palette().is_some()
                && let Some(r) = sprite_hardware::repair::repair_frame(mode, &ctx, &f)
            {
                // Hold-And-Modify, SCREEN 10/11 : l'image n'est presque jamais
                // conforme telle quelle ; l'approximation (annulable comme
                // tout import) est signalée dans les notes.
                notes.extend(r.actions);
                f = r.frame;
            }
            frames.push(f);
        }
    }
    if changed > 0 {
        notes.push(tr!(
            "{changed} pixel(s) ramenés à la couleur autorisée la plus proche"
        ));
    }
    Ok(ImportResult {
        frames,
        palette,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png_io::encode_png;

    use sprite_hardware::find_mode;
    use sprite_hardware::model::default_palette;

    fn img() -> Image {
        let mut i = Image::new(Size::new(4, 2), Rgba8::rgb(255, 0, 0));
        i.set(0, 0, Rgba8::TRANSPARENT);
        i.set(3, 1, Rgba8::rgb(0, 0, 250));
        i
    }

    #[test]
    fn import_to_cpc_with_rebuilt_palette() {
        let (_, mode) = find_mode("cpc", "sw-mode1").unwrap();
        let bytes = encode_png(&img()).unwrap();
        let opts = ImportOptions {
            palette: PaletteStrategy::Rebuild,
            ..ImportOptions::default()
        };
        let r = import_png(&bytes, mode, &default_palette(mode), None, &opts).unwrap();
        assert_eq!(r.frames.len(), 1);
        assert_eq!(r.palette.entries.len(), 2);
        let f = &r.frames[0];
        assert!(!f.is_opaque(Point::new(0, 0), Transparency::Mask));
        assert!(f.is_opaque(Point::new(1, 0), Transparency::Mask));
    }

    #[test]
    fn import_slices_cells() {
        let (_, mode) = find_mode("pc-modern", "rgba32").unwrap();
        let opts = ImportOptions {
            cell: Some(Size::new(2, 2)),
            ..ImportOptions::default()
        };
        let r = import_image(&img(), mode, &default_palette(mode), None, &opts).unwrap();
        assert_eq!(r.frames.len(), 2);
        assert_eq!(
            Rgba8::from_u32(r.frames[1].pixels.get(Point::new(1, 1)).unwrap()),
            Rgba8::rgb(0, 0, 250)
        );
        assert_eq!(
            Rgba8::from_u32(r.frames[0].pixels.get(Point::new(0, 0)).unwrap()).a,
            0
        );
    }

    #[test]
    fn enterprise_16_rebuild_keeps_the_fixbias_block() {
        use sprite_hardware::profiles::enterprise::{code_of_nick, fixbias};
        let (_, mode) = find_mode("enterprise", "sw-pixel16").unwrap();
        let mut current = default_palette(mode);
        for n in 0..8u8 {
            current.entries[8 + n as usize] = HwColor(code_of_nick(9 << 3 | n));
        }
        let opts = ImportOptions {
            palette: PaletteStrategy::Rebuild,
            ..ImportOptions::default()
        };
        let r = import_image(&img(), mode, &current, None, &opts).unwrap();
        let codes: Vec<u32> = r.palette.entries.iter().map(|c| c.0).collect();
        assert_eq!(codes.len(), 16);
        assert_eq!(fixbias(&codes), Some(9), "bloc FIXBIAS courant conservé");
        assert_eq!(&r.palette.entries[8..], &current.entries[8..]);
        // Les deux couleurs de l'image occupent les premières entrées.
        let red = mode.color.physical().nearest(Rgba8::rgb(255, 0, 0));
        assert!(r.palette.entries[..8].contains(&red));
    }

    #[test]
    fn rebuild_assigns_hardware_registers() {
        let (_, mode) = find_mode("c64", "hw-multicolor").unwrap();
        let mut i = Image::new(Size::new(12, 21), Rgba8::TRANSPARENT);
        for x in 0..12 {
            i.set(x, 0, Rgba8::rgb(0x68, 0x37, 0x2B)); // rouge C64
            i.set(x, 1, Rgba8::rgb(0x58, 0x8D, 0x43)); // vert C64
            i.set(x, 2, Rgba8::rgb(0x35, 0x28, 0x79)); // bleu C64
        }
        let opts = ImportOptions {
            palette: PaletteStrategy::Rebuild,
            ..ImportOptions::default()
        };
        let r = import_image(&i, mode, &default_palette(mode), None, &opts).unwrap();
        let mut codes: Vec<u32> = r.palette.entries[1..].iter().map(|c| c.0).collect();
        codes.sort_unstable();
        assert_eq!(codes, vec![2, 5, 6]);
        assert_eq!(r.palette.entries[0].0, 0);
        assert_eq!(r.frames[0].pixels.get(Point::new(0, 5)), Some(0));
    }

    #[test]
    fn msx2_rebuild_keeps_transparent_entry() {
        let (_, mode) = find_mode("msx2", "hw-sprite-m2").unwrap();
        let mut i = Image::new(Size::new(8, 8), Rgba8::TRANSPARENT);
        i.set(0, 0, Rgba8::rgb(255, 0, 0));
        i.set(1, 1, Rgba8::rgb(0, 0, 255));
        i.set(2, 2, Rgba8::rgb(255, 255, 0));
        let opts = ImportOptions {
            palette: PaletteStrategy::Rebuild,
            ..ImportOptions::default()
        };
        let r = import_image(&i, mode, &default_palette(mode), None, &opts).unwrap();
        assert_eq!(r.palette.entries.len(), 4);
        let f = &r.frames[0];
        for p in [Point::new(0, 0), Point::new(1, 1), Point::new(2, 2)] {
            assert!(
                f.is_opaque(p, Transparency::Index(0)),
                "{p:?} devenu transparent"
            );
        }
        assert!(!f.is_opaque(Point::new(5, 5), Transparency::Index(0)));
    }

    #[test]
    fn bad_cell_is_rejected() {
        let (_, mode) = find_mode("pc-modern", "rgba32").unwrap();
        let opts = ImportOptions {
            cell: Some(Size::new(9, 9)),
            ..ImportOptions::default()
        };
        assert!(import_image(&img(), mode, &default_palette(mode), None, &opts).is_err());
    }
}
