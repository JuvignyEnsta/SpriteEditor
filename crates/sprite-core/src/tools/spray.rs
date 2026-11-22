//! Aérographe (« bombe de peinture ») reproductible.
//!
//! Le générateur pseudo-aléatoire est un **SplitMix64** interne : la même
//! graine produit toujours la même suite de points, ce qui rend l'outil
//! testable et un tracé rejouable. Le débit est exprimé en **points par
//! seconde** ; l'application accumule le temps et appelle [`Spray::emit`].

use crate::geom::Point;

/// Générateur SplitMix64 (domaine public, S. Vigna). Non cryptographique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Initialise avec une graine.
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Prochain entier 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Réel uniforme dans `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Aérographe : rayon, débit et générateur.
#[derive(Debug, Clone, PartialEq)]
pub struct Spray {
    /// Rayon du disque de projection en pixels.
    pub radius: u32,
    /// Débit en points par seconde.
    pub rate_per_second: f64,
    rng: SplitMix64,
    pending: f64,
}

impl Spray {
    /// Crée un aérographe.
    pub fn new(radius: u32, rate_per_second: f64, seed: u64) -> Self {
        Self {
            radius,
            rate_per_second: rate_per_second.max(0.0),
            rng: SplitMix64::new(seed),
            pending: 0.0,
        }
    }

    /// Émet les points correspondant à `dt` secondes de pulvérisation autour
    /// de `center` (distribution uniforme dans le disque).
    pub fn emit(&mut self, center: Point, dt: f64) -> Vec<Point> {
        self.pending += self.rate_per_second * dt.max(0.0);
        let count = self.pending.floor() as usize;
        self.pending -= count as f64;
        let r = self.radius as f64;
        (0..count)
            .map(|_| {
                // Racine carrée : densité uniforme en surface.
                let d = r * self.rng.next_f64().sqrt();
                let a = self.rng.next_f64() * std::f64::consts::TAU;
                Point::new(
                    center.x + (d * a.cos()).round() as i32,
                    center.y + (d * a.sin()).round() as i32,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_with_seed() {
        let mut a = Spray::new(5, 100.0, 42);
        let mut b = Spray::new(5, 100.0, 42);
        assert_eq!(a.emit(Point::new(0, 0), 0.5), b.emit(Point::new(0, 0), 0.5));
        let mut c = Spray::new(5, 100.0, 43);
        assert_ne!(
            Spray::new(5, 100.0, 42).emit(Point::new(0, 0), 0.5),
            c.emit(Point::new(0, 0), 0.5)
        );
    }

    #[test]
    fn rate_and_radius() {
        let mut s = Spray::new(4, 30.0, 1);
        let mut total = 0;
        for _ in 0..10 {
            let pts = s.emit(Point::new(10, 10), 0.1);
            assert!(
                pts.iter()
                    .all(|p| (p.x - 10).pow(2) + (p.y - 10).pow(2) <= 25)
            );
            total += pts.len();
        }
        assert_eq!(total, 30);
    }
}
