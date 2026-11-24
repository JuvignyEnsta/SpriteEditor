//! Amiga (OCS/ECS et AGA) : sprite logiciel en bitplans avec masque, et
//! image IFF ILBM.
//!
//! Référence : `[amiga-planar]` dans `docs/hardware/verification.md`.
//!
//! Disposition d'une frame (mots de 16 bits **gros-boutistes**, bit 15 =
//! pixel de gauche du mot) : pour chaque ligne, de haut en bas, `planes`
//! rangées de `largeur / 16` mots (plan 0 = bit de poids faible de l'index),
//! puis **une rangée de masque** (bit à 1 = pixel opaque). Un pixel
//! transparent a des bits de plans nuls. C'est exactement l'ordre du
//! chunk `BODY` d'un fichier ILBM non compressé avec `masking = 1`
//! (`mskHasMask`) : le fichier `.iff` exporté reprend ces octets tels quels.
//!
//! Modes à 6 bitplans de l'OCS/ECS (référence `[amiga-ham-ehb]`) :
//! **Extra Half-Brite**, où la valeur est l'index (0–63) comme ailleurs, et
//! **HAM6**, où la valeur de 6 bits est l'opération Hold-And-Modify calculée
//! par [`ham6_values`] (`sprite_hardware::ham`). Le `CAMG` de l'ILBM porte
//! alors le bit EHB (`$0080`) ou HAM (`$0800`), et la `CMAP` contient les 32
//! registres suivis de leurs demi-teintes (EHB, 64 entrées) ou les 16
//! registres de base (HAM).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ham::{self, HamOp};

/// Taille en octets d'une frame.
pub fn frame_len(width: u32, height: u32, planes: u32) -> usize {
    (width / 16 * 2 * (planes + 1) * height) as usize
}

/// Affichage associé aux données (bits `CAMG` et taille de la `CMAP` de
/// l'ILBM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Basse résolution, valeur = index.
    Lores,
    /// Haute résolution (`CAMG` `$8000`).
    Hires,
    /// Extra Half-Brite (`CAMG` `$0080`) : la `CMAP` contient les 32
    /// registres **et** leurs 32 demi-teintes exactes (`(code >> 1) & $777`
    /// étendu sur 8 bits). Avec 32 entrées seulement, un lecteur comme
    /// `ilbmtoppm` divise par deux les valeurs **8 bits** (`$F` → 127 au lieu
    /// de `$7` → 119) ; les lecteurs qui n'utilisent que 32 entrées
    /// recalculent leurs demi-teintes et ne sont pas gênés.
    ExtraHalfBrite,
    /// Hold-And-Modify à 6 plans (`CAMG` `$0800`, 16 registres de base).
    Ham6,
}

impl ViewMode {
    /// Valeur du chunk `CAMG` (`ViewModes` de la graphics.library).
    pub fn camg(self) -> u32 {
        match self {
            ViewMode::Lores => 0,
            ViewMode::Hires => 0x8000,
            ViewMode::ExtraHalfBrite => 0x0080,
            ViewMode::Ham6 => 0x0800,
        }
    }

    /// Nombre d'entrées de la `CMAP` pour `planes` bitplans.
    pub fn cmap_entries(self, planes: u32) -> usize {
        match self {
            ViewMode::Ham6 => 16,
            ViewMode::Lores | ViewMode::Hires | ViewMode::ExtraHalfBrite => 1 << planes,
        }
    }
}

/// Encode des valeurs de pixels déjà calculées (`None` = transparent, ligne
/// par ligne, `width × height` éléments) sur `planes` bitplans.
///
/// # Erreurs
/// Largeur non multiple de 16, nombre de plans invalide, nombre de valeurs
/// incohérent, valeur trop grande pour `planes` bits.
pub fn encode_values(
    size: Size,
    planes: u32,
    values: &[Option<u32>],
) -> Result<Vec<u8>, FormatError> {
    if !size.width.is_multiple_of(16) {
        return Err(FormatError::Unsupported(format!(
            "largeur {} : multiple de 16 requis (mots des bitplans)",
            size.width
        )));
    }
    if !(1..=8).contains(&planes) {
        return Err(FormatError::Unsupported(format!("{planes} bitplans")));
    }
    if values.len() != (size.width * size.height) as usize {
        return Err(FormatError::Unsupported(format!(
            "{} valeurs pour {}×{} pixels",
            values.len(),
            size.width,
            size.height
        )));
    }
    let words = (size.width / 16) as usize;
    let max = (1u32 << planes) - 1;
    let mut out = Vec::with_capacity(frame_len(size.width, size.height, planes));
    for (y, line) in values.chunks_exact(size.width as usize).enumerate() {
        // rows[0..planes] = plans, rows[planes] = masque.
        let mut rows = vec![vec![0u16; words]; planes as usize + 1];
        for (x, v) in line.iter().enumerate() {
            let Some(v) = *v else { continue };
            if v > max {
                return Err(FormatError::NotCompliant {
                    count: 1,
                    first: format!("pixel ({x}, {y}) : valeur {v} > {max}"),
                });
            }
            let (w, bit) = (x / 16, 0x8000u16 >> (x % 16));
            rows[planes as usize][w] |= bit;
            for (n, row) in rows.iter_mut().take(planes as usize).enumerate() {
                if v >> n & 1 != 0 {
                    row[w] |= bit;
                }
            }
        }
        for row in rows {
            out.extend(row.iter().flat_map(|w| w.to_be_bytes()));
        }
    }
    Ok(out)
}

/// Valeurs (`None` = transparent) d'une frame indexée.
fn index_values(frame: &Frame, t: Transparency) -> Vec<Option<u32>> {
    frame
        .size()
        .rect()
        .points()
        .map(|p| {
            frame
                .is_opaque(p, t)
                .then(|| frame.pixels.get(p).unwrap_or(0))
        })
        .collect()
}

/// Encode une frame indexée avec `planes` bitplans (1 à 8).
///
/// # Erreurs
/// Celles d'[`encode_values`] (index trop grand compris).
pub fn encode_frame(frame: &Frame, planes: u32, t: Transparency) -> Result<Vec<u8>, FormatError> {
    encode_values(frame.size(), planes, &index_values(frame, t))
}

/// Valeurs HAM6 (opérations `cc nnnn`, `None` = transparent) d'une frame en
/// couleur directe, avec les registres de base `base` (codes 12 bits).
///
/// # Erreurs
/// [`FormatError::NotCompliant`] si un pixel est inaccessible en
/// Hold-And-Modify (voir `sprite_hardware::ham::encode_row`).
pub fn ham6_values(
    frame: &Frame,
    base: &[u16],
    t: Transparency,
) -> Result<Vec<Option<u32>>, FormatError> {
    let size = frame.size();
    let mut out = Vec::with_capacity((size.width * size.height) as usize);
    let (mut count, mut first) = (0, None);
    for y in 0..size.height as i32 {
        let row: Vec<Option<u16>> = (0..size.width as i32)
            .map(|x| {
                let p = Point::new(x, y);
                frame
                    .is_opaque(p, t)
                    .then(|| frame.pixels.get(p))
                    .flatten()
                    .map(|v| ham::code_of(sprite_core::Rgba8::from_u32(v)))
            })
            .collect();
        match ham::encode_row(&row, base) {
            Ok(ops) => out.extend(ops.iter().map(|op| op.map(|o| u32::from(o.value())))),
            Err(bad) => {
                count += bad.len();
                first.get_or_insert(format!(
                    "pixel ({}, {y}) : couleur inaccessible en Hold-And-Modify",
                    bad[0]
                ));
            }
        }
    }
    match first {
        Some(first) => Err(FormatError::NotCompliant { count, first }),
        None => Ok(out),
    }
}

/// Encode une frame HAM6 (6 bitplans + masque).
///
/// # Erreurs
/// Celles de [`ham6_values`].
pub fn encode_frame_ham6(
    frame: &Frame,
    base: &[u16],
    t: Transparency,
) -> Result<Vec<u8>, FormatError> {
    encode_values(frame.size(), 6, &ham6_values(frame, base, t)?)
}

/// Décode des valeurs HAM6 en codes 12 bits, ligne par ligne (`None` =
/// transparent) ; inverse de [`ham6_values`].
///
/// # Erreurs
/// Pixel « modifier » sans voisin de gauche connu (début de ligne ou après
/// un pixel transparent), registre absent.
pub fn decode_ham6(
    values: &[Option<u32>],
    width: u32,
    base: &[u16],
) -> Result<Vec<Option<u16>>, FormatError> {
    let mut out = Vec::with_capacity(values.len());
    for (y, line) in values.chunks(width as usize).enumerate() {
        let ops: Vec<Option<HamOp>> = line
            .iter()
            .map(|v| v.map(|v| HamOp::from_value(v as u8)))
            .collect();
        out.extend(ham::decode_row(&ops, base).map_err(|x| {
            FormatError::Corrupt(format!(
                "HAM6 : pixel ({x}, {y}) sans couleur de gauche connue"
            ))
        })?);
    }
    Ok(out)
}

/// Décode une frame : `None` = transparent, sinon index.
///
/// # Erreurs
/// Longueur incohérente.
pub fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    planes: u32,
) -> Result<Vec<Option<u32>>, FormatError> {
    if !width.is_multiple_of(16) || bytes.len() != frame_len(width, height, planes) {
        return Err(FormatError::Corrupt(format!(
            "{} octets au lieu de {}",
            bytes.len(),
            frame_len(width, height, planes)
        )));
    }
    let row_bytes = (width / 8) as usize;
    let mut out = Vec::with_capacity((width * height) as usize);
    for line in bytes.chunks_exact(row_bytes * (planes as usize + 1)) {
        let bit = |row: usize, x: usize| line[row * row_bytes + x / 8] >> (7 - x % 8) & 1;
        for x in 0..width as usize {
            out.push((bit(planes as usize, x) != 0).then(|| {
                (0..planes as usize)
                    .map(|n| u32::from(bit(n, x)) << n)
                    .sum()
            }));
        }
    }
    Ok(out)
}

/// Palette OCS/ECS : `entries` mots gros-boutistes (valeurs des registres
/// `COLOR00…`, code `$0RGB`), entrées absentes à 0.
pub fn encode_palette_ocs(codes: &[u32], entries: usize) -> Vec<u8> {
    (0..entries)
        .flat_map(|i| (codes.get(i).copied().unwrap_or(0) as u16 & 0xFFF).to_be_bytes())
        .collect()
}

/// Palette AGA pour un programme : 256 mots des **quartets forts**
/// (`BPLCON3.LOCT = 0`) puis 256 mots des **quartets faibles** (`LOCT = 1`),
/// registres `COLOR00…31` de chacune des 8 banques dans l'ordre.
pub fn encode_palette_aga_split(codes: &[u32]) -> Vec<u8> {
    let nib = |c: u32, shift: u32| {
        ((c >> (16 + shift) & 15) << 8 | (c >> (8 + shift) & 15) << 4 | (c >> shift & 15)) as u16
    };
    let mut out = Vec::with_capacity(1024);
    for shift in [4, 0] {
        for i in 0..256 {
            out.extend(nib(codes.get(i).copied().unwrap_or(0), shift).to_be_bytes());
        }
    }
    out
}

/// Fichier IFF ILBM d'une frame : `BMHD` (masque `mskHasMask`, sans
/// compression), `CMAP` (entrées RVB 8 bits, nombre selon `view`), `CAMG`
/// (`view`) et `BODY` = `body` (sortie d'[`encode_frame`] ou de
/// [`encode_frame_ham6`] pour une frame de taille `size`).
///
/// `rgb` : couleurs `$RRGGBB` des registres.
pub fn ilbm(size: Size, planes: u32, body: &[u8], rgb: &[u32], view: ViewMode) -> Vec<u8> {
    let hires = view == ViewMode::Hires;
    let mut bmhd = Vec::with_capacity(20);
    bmhd.extend((size.width as u16).to_be_bytes());
    bmhd.extend((size.height as u16).to_be_bytes());
    bmhd.extend([0, 0, 0, 0]); // x, y
    bmhd.extend([planes as u8, 1, 0, 0]); // nPlanes, masking, compression, pad
    bmhd.extend([0, 0]); // transparentColor
    bmhd.extend(if hires { [1, 2] } else { [1, 1] }); // xAspect, yAspect
    bmhd.extend((if hires { 640u16 } else { 320 }).to_be_bytes());
    bmhd.extend(256u16.to_be_bytes());
    let cmap: Vec<u8> = (0..view.cmap_entries(planes))
        .flat_map(|i| {
            let c = rgb.get(i).copied().unwrap_or(0);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        })
        .collect();
    let camg = view.camg().to_be_bytes();
    let mut form = b"ILBM".to_vec();
    for (id, data) in [
        (b"BMHD", &bmhd[..]),
        (b"CMAP", &cmap[..]),
        (b"CAMG", &camg[..]),
        (b"BODY", body),
    ] {
        form.extend(id);
        form.extend((data.len() as u32).to_be_bytes());
        form.extend(data);
        if data.len() % 2 == 1 {
            form.push(0);
        }
    }
    let mut out = b"FORM".to_vec();
    out.extend((form.len() as u32).to_be_bytes());
    out.extend(form);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Size};

    #[test]
    fn reference_vectors() {
        let mut f = Frame::new(Size::new(16, 2), 0).unwrap();
        f.pixels.set(Point::new(0, 0), 5);
        f.pixels.set(Point::new(1, 0), 2);
        for x in 2..16 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        f.paint(Point::new(15, 0), Ink::Color(7), Transparency::Mask);
        for x in 0..16 {
            f.paint(Point::new(x, 1), Ink::Erase, Transparency::Mask);
        }
        let b = encode_frame(&f, 3, Transparency::Mask).unwrap();
        // Ligne 0 : plan 0 = pixels 0 et 15 → 8001 ; plan 1 = pixels 1, 15 →
        // 4001 ; plan 2 = pixels 0, 15 → 8001 ; masque C001. Ligne 1 : vide.
        assert_eq!(
            b,
            vec![
                0x80, 0x01, 0x40, 0x01, 0x80, 0x01, 0xC0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
        let d = decode_frame(&b, 16, 2, 3).unwrap();
        assert_eq!(&d[..3], &[Some(5), Some(2), None]);
        assert_eq!(d[15], Some(7));
        assert!(d[16..].iter().all(Option::is_none));
        assert!(encode_frame(&f, 2, Transparency::Mask).is_err()); // index 5 > 3
        assert_eq!(
            encode_palette_ocs(&[0xF00, 0x123], 3),
            vec![0x0F, 0x00, 0x01, 0x23, 0, 0]
        );
        let aga = encode_palette_aga_split(&[0x12_34_56]);
        assert_eq!(&aga[..2], &[0x01, 0x35]);
        assert_eq!(&aga[512..514], &[0x02, 0x46]);
        let iff = ilbm(f.size(), 3, &b, &[0xFF0000], ViewMode::Lores);
        assert_eq!(&iff[..4], b"FORM");
        assert_eq!(&iff[8..16], b"ILBMBMHD");
        assert_eq!(&iff[48 - 8..48 - 4], b"CMAP");
        assert_eq!(u32::from_be_bytes(iff[44..48].try_into().unwrap()), 24); // 8 × RVB
        assert_eq!(iff[16 + 4 + 8], 3); // nPlanes
        assert_eq!(iff[16 + 4 + 9], 1); // mskHasMask
        assert_eq!(&iff[iff.len() - b.len()..], &b[..]);
        assert_eq!(
            u32::from_be_bytes(iff[4..8].try_into().unwrap()) as usize,
            iff.len() - 8
        );
    }

    #[test]
    fn ham6_reference_vector() {
        use sprite_hardware::ham::rgba_of;
        // Ligne 0 : base 1 ($F00), bleu → $A ($F0A), transparent, base 2,
        // vert → 5 ($050 → $0F0 devient $050). Ligne 1 : inaccessible.
        let base = [0x000u16, 0xF00, 0x0F0];
        let mut f = Frame::new(Size::new(16, 1), 0).unwrap();
        let px = |c: u16| Ink::Color(rgba_of(c).to_u32());
        for x in 0..16 {
            f.paint(Point::new(x, 0), Ink::Erase, Transparency::Mask);
        }
        f.paint(Point::new(0, 0), px(0xF00), Transparency::Mask);
        f.paint(Point::new(1, 0), px(0xF0A), Transparency::Mask);
        f.paint(Point::new(3, 0), px(0x0F0), Transparency::Mask);
        f.paint(Point::new(4, 0), px(0x050), Transparency::Mask);
        let v = ham6_values(&f, &base, Transparency::Mask).unwrap();
        assert_eq!(
            &v[..5],
            &[Some(0x01), Some(0x1A), None, Some(0x02), Some(0x35)]
        );
        let b = encode_frame_ham6(&f, &base, Transparency::Mask).unwrap();
        // Valeurs 01, 1A (011010), —, 02, 35 (110101) aux pixels 0, 1, 3, 4.
        // Plan 0 : pixels 0, 4 → 8800 ; plan 1 : 1, 3 → 5000 ; plan 2 : 4 →
        // 0800 ; plan 3 : 1 → 4000 ; plan 4 : 1, 4 → 4800 ; plan 5 : 4 →
        // 0800 ; masque : 0, 1, 3, 4 → D800.
        assert_eq!(
            b,
            vec![
                0x88, 0x00, 0x50, 0x00, 0x08, 0x00, 0x40, 0x00, 0x48, 0x00, 0x08, 0x00, 0xD8, 0x00
            ]
        );
        let back = decode_ham6(&decode_frame(&b, 16, 1, 6).unwrap(), 16, &base).unwrap();
        assert_eq!(
            &back[..5],
            &[Some(0xF00), Some(0xF0A), None, Some(0x0F0), Some(0x050)]
        );
        // Un pixel « modifier » après un transparent est refusé.
        f.paint(Point::new(6, 0), px(0x123), Transparency::Mask);
        assert!(matches!(
            encode_frame_ham6(&f, &base, Transparency::Mask),
            Err(FormatError::NotCompliant { count: 1, .. })
        ));
        assert!(decode_ham6(&[None, Some(0x21)], 2, &base).is_err());
    }

    #[test]
    fn ilbm_view_modes() {
        let f = Frame::new(Size::new(16, 1), 40).unwrap();
        let body = encode_frame(&f, 6, Transparency::Mask).unwrap();
        let rgb: Vec<u32> = (0..64).collect();
        for (view, camg, cmap) in [
            (ViewMode::ExtraHalfBrite, 0x0080u32, 64u32),
            (ViewMode::Ham6, 0x0800, 16),
            (ViewMode::Hires, 0x8000, 64),
        ] {
            let iff = ilbm(f.size(), 6, &body, &rgb, view);
            assert_eq!(&iff[40..44], b"CMAP");
            assert_eq!(
                u32::from_be_bytes(iff[44..48].try_into().unwrap()),
                cmap * 3
            );
            let c = 48 + cmap as usize * 3;
            assert_eq!(&iff[c..c + 4], b"CAMG");
            assert_eq!(
                u32::from_be_bytes(iff[c + 8..c + 12].try_into().unwrap()),
                camg
            );
        }
        // EHB : index 40 (demi-teinte du registre 8) sur 6 plans.
        assert_eq!(decode_frame(&body, 16, 1, 6).unwrap()[0], Some(40));
    }
}
