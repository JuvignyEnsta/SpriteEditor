//! Grille 2D générique et sa sérialisation compacte.
//!
//! [`Raster<T>`] stocke `width × height` éléments ligne par ligne
//! (`index = y × width + x`). Invariant : `data.len() == width × height` et la
//! taille est valide ([`Size::is_valid`]).
//!
//! Choix de structure : le masque de transparence est un `Raster<bool>`
//! (1 octet par pixel) plutôt qu'un bitset. Ce choix simplifie les
//! algorithmes génériques (remplissage, transformations) partagés avec les
//! pixels ; il coûte 1 octet/pixel, négligeable pour des sprites rétro. Il
//! pourra être révisé après profilage pour les très grandes planches.
//!
//! La sérialisation (serde) encode les données en base64 :
//! - `Raster<u32>` : `"u8"` si toutes les valeurs tiennent sur un octet,
//!   sinon `"u32le"` (petit-boutiste) ;
//! - `Raster<bool>` : `"bits"`, 8 pixels par octet, bit de poids fort en
//!   premier, lignes non alignées (flux continu).

use crate::error::CoreError;
use crate::geom::{Point, Rect, Size};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sprite_i18n::tr;

/// Grille 2D d'éléments copiables. Voir la documentation du module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster<T> {
    size: Size,
    data: Vec<T>,
}

impl<T: Copy> Raster<T> {
    /// Crée une grille remplie de `fill`.
    ///
    /// # Erreurs
    /// [`CoreError::EmptySize`] ou [`CoreError::TooLarge`] si la taille est
    /// invalide.
    pub fn new(size: Size, fill: T) -> Result<Self, CoreError> {
        check_size(size)?;
        Ok(Self {
            size,
            data: vec![fill; size.area()],
        })
    }

    /// Crée une grille à partir d'un vecteur ligne par ligne.
    ///
    /// # Erreurs
    /// [`CoreError::SizeMismatch`] si `data.len() != width × height`.
    pub fn from_vec(size: Size, data: Vec<T>) -> Result<Self, CoreError> {
        check_size(size)?;
        if data.len() != size.area() {
            return Err(CoreError::SizeMismatch {
                expected: size,
                actual: data.len(),
            });
        }
        Ok(Self { size, data })
    }

    /// Taille de la grille.
    pub fn size(&self) -> Size {
        self.size
    }

    /// Largeur.
    pub fn width(&self) -> u32 {
        self.size.width
    }

    /// Hauteur.
    pub fn height(&self) -> u32 {
        self.size.height
    }

    /// Index linéaire du point, `None` hors limites.
    pub fn index_of(&self, p: Point) -> Option<usize> {
        self.size
            .contains(p)
            .then(|| p.y as usize * self.size.width as usize + p.x as usize)
    }

    /// Valeur au point `p`, `None` hors limites.
    pub fn get(&self, p: Point) -> Option<T> {
        self.index_of(p).map(|i| self.data[i])
    }

    /// Écrit `v` en `p`. Retourne l'ancienne valeur, ou `None` (sans effet)
    /// hors limites.
    pub fn set(&mut self, p: Point, v: T) -> Option<T> {
        let i = self.index_of(p)?;
        Some(std::mem::replace(&mut self.data[i], v))
    }

    /// Données brutes ligne par ligne.
    pub fn data(&self) -> &[T] {
        &self.data
    }

    /// Données brutes modifiables (la taille ne peut pas changer).
    pub fn data_mut(&mut self) -> &mut [T] {
        &mut self.data
    }

    /// Une ligne de la grille (`y < height`).
    pub fn row(&self, y: u32) -> &[T] {
        let w = self.size.width as usize;
        let start = y as usize * w;
        &self.data[start..start + w]
    }

    /// Remplit toute la grille.
    pub fn fill(&mut self, v: T) {
        self.data.fill(v);
    }

    /// Applique `f` à chaque élément et retourne une nouvelle grille.
    pub fn map<U: Copy>(&self, f: impl FnMut(T) -> U) -> Raster<U> {
        Raster {
            size: self.size,
            data: self.data.iter().copied().map(f).collect(),
        }
    }

    /// Extrait la sous-grille `rect` (rognée aux limites). `None` si
    /// l'intersection est vide.
    pub fn crop(&self, rect: Rect) -> Option<Raster<T>> {
        let r = rect.intersect(self.size.rect())?;
        let data = r.points().filter_map(|p| self.get(p)).collect::<Vec<_>>();
        Some(Raster {
            size: r.size(),
            data,
        })
    }

    /// Copie `src` avec son coin supérieur gauche en `at` (parties hors
    /// limites ignorées).
    pub fn blit(&mut self, src: &Raster<T>, at: Point) {
        for p in src.size.rect().points() {
            if let Some(v) = src.get(p) {
                self.set(p.offset(at.x, at.y), v);
            }
        }
    }

    /// Construit une nouvelle grille de taille `size` en évaluant `f` en
    /// chaque point.
    ///
    /// # Erreurs
    /// Taille invalide.
    pub fn from_fn(size: Size, mut f: impl FnMut(Point) -> T) -> Result<Self, CoreError> {
        check_size(size)?;
        let data = size.rect().points().map(&mut f).collect();
        Ok(Self { size, data })
    }
}

fn check_size(size: Size) -> Result<(), CoreError> {
    if size.width == 0 || size.height == 0 {
        Err(CoreError::EmptySize(size))
    } else if !size.is_valid() {
        Err(CoreError::TooLarge(size))
    } else {
        Ok(())
    }
}

/// Codage binaire d'un type d'élément pour la sérialisation compacte.
pub trait RasterCodec: Copy + Sized {
    /// Encode les données ; retourne `(nom_d_encodage, octets)`.
    fn encode(data: &[Self]) -> (&'static str, Vec<u8>);
    /// Décode `count` éléments.
    ///
    /// # Erreurs
    /// Message décrivant l'incohérence (encodage inconnu, longueur fausse).
    fn decode(encoding: &str, bytes: &[u8], count: usize) -> Result<Vec<Self>, String>;
}

impl RasterCodec for u32 {
    fn encode(data: &[u32]) -> (&'static str, Vec<u8>) {
        if data.iter().all(|&v| v <= 0xFF) {
            ("u8", data.iter().map(|&v| v as u8).collect())
        } else {
            ("u32le", data.iter().flat_map(|v| v.to_le_bytes()).collect())
        }
    }

    fn decode(encoding: &str, bytes: &[u8], count: usize) -> Result<Vec<u32>, String> {
        match encoding {
            "u8" if bytes.len() == count => Ok(bytes.iter().map(|&b| b as u32).collect()),
            "u32le" if bytes.len() == count * 4 => Ok(bytes
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect()),
            "u8" | "u32le" => Err(tr!(
                "longueur {} incompatible avec {count} pixels ({encoding})",
                bytes.len()
            )),
            other => Err(tr!("encodage de pixels inconnu « {other} »")),
        }
    }
}

impl RasterCodec for bool {
    fn encode(data: &[bool]) -> (&'static str, Vec<u8>) {
        let mut out = vec![0u8; data.len().div_ceil(8)];
        for (i, &b) in data.iter().enumerate() {
            if b {
                out[i / 8] |= 0x80 >> (i % 8);
            }
        }
        ("bits", out)
    }

    fn decode(encoding: &str, bytes: &[u8], count: usize) -> Result<Vec<bool>, String> {
        if encoding != "bits" {
            return Err(tr!("encodage de masque inconnu « {encoding} »"));
        }
        if bytes.len() != count.div_ceil(8) {
            return Err(tr!(
                "longueur de masque {} incompatible avec {count} pixels",
                bytes.len()
            ));
        }
        Ok((0..count)
            .map(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0)
            .collect())
    }
}

#[derive(Serialize, Deserialize)]
struct RasterRepr {
    width: u32,
    height: u32,
    encoding: String,
    data: String,
}

impl<T: RasterCodec> Serialize for Raster<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let (encoding, bytes) = T::encode(&self.data);
        RasterRepr {
            width: self.size.width,
            height: self.size.height,
            encoding: encoding.to_owned(),
            data: B64.encode(bytes),
        }
        .serialize(s)
    }
}

impl<'de, T: RasterCodec> Deserialize<'de> for Raster<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let repr = RasterRepr::deserialize(d)?;
        let size = Size::new(repr.width, repr.height);
        check_size(size).map_err(D::Error::custom)?;
        let bytes = B64
            .decode(repr.data.as_bytes())
            .map_err(|e| D::Error::custom(tr!("base64 invalide : {e}")))?;
        let data = T::decode(&repr.encoding, &bytes, size.area()).map_err(D::Error::custom)?;
        Raster::from_vec(size, data).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn set_get_and_bounds() {
        let mut r = Raster::new(Size::new(3, 2), 0u32).unwrap();
        assert_eq!(r.set(Point::new(2, 1), 7), Some(0));
        assert_eq!(r.get(Point::new(2, 1)), Some(7));
        assert_eq!(r.set(Point::new(3, 0), 1), None);
        assert_eq!(r.row(1), &[0, 0, 7]);
    }

    #[test]
    fn empty_and_mismatched_sizes_are_rejected() {
        assert!(Raster::new(Size::new(0, 4), 0u32).is_err());
        assert!(Raster::from_vec(Size::new(2, 2), vec![0u32; 3]).is_err());
        assert!(Raster::new(Size::new(100_000, 1), false).is_err());
    }

    #[test]
    fn crop_and_blit() {
        let r = Raster::from_fn(Size::new(4, 4), |p| (p.y * 4 + p.x) as u32).unwrap();
        let c = r.crop(Rect::new(2, 2, 5, 5)).unwrap();
        assert_eq!(c.size(), Size::new(2, 2));
        assert_eq!(c.data(), &[10, 11, 14, 15]);
        let mut dst = Raster::new(Size::new(4, 4), 0u32).unwrap();
        dst.blit(&c, Point::new(-1, 0));
        assert_eq!(dst.row(0), &[11, 0, 0, 0]);
    }

    #[test]
    fn corrupted_json_is_rejected() {
        let bad = r#"{"width":2,"height":2,"encoding":"u8","data":"AAA="}"#;
        assert!(serde_json::from_str::<Raster<u32>>(bad).is_err());
        let unknown = r#"{"width":1,"height":1,"encoding":"zz","data":"AA=="}"#;
        assert!(serde_json::from_str::<Raster<u32>>(unknown).is_err());
    }

    proptest! {
        #[test]
        fn roundtrip_u32(w in 1u32..20, h in 1u32..20, seed in any::<u64>(), wide in any::<bool>()) {
            let mut s = seed;
            let r = Raster::from_fn(Size::new(w, h), |_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                let v = (s >> 33) as u32;
                if wide { v } else { v & 0xFF }
            }).unwrap();
            let json = serde_json::to_string(&r).unwrap();
            let back: Raster<u32> = serde_json::from_str(&json).unwrap();
            prop_assert_eq!(back, r);
        }

        #[test]
        fn roundtrip_bool(w in 1u32..30, h in 1u32..30, seed in any::<u64>()) {
            let r = Raster::from_fn(Size::new(w, h), |p| (seed >> ((p.x + p.y) % 64)) & 1 == 1).unwrap();
            let json = serde_json::to_string(&r).unwrap();
            let back: Raster<bool> = serde_json::from_str(&json).unwrap();
            prop_assert_eq!(back, r);
        }
    }
}
