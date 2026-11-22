//! Lecteur d'animation indépendant de l'interface.
//!
//! [`Player`] calcule la frame à afficher à partir du temps écoulé, du mode de
//! répétition ([`LoopMode`]) et du sens ([`PlayDirection`]). Il ne lit ni ne
//! modifie jamais les données des frames : la lecture et la table lumineuse
//! sont des vues.
//!
//! Séquences produites pour 4 frames :
//!
//! | Mode | Avant | Arrière |
//! |---|---|---|
//! | Boucle | 0 1 2 3 0 1 … | 3 2 1 0 3 2 … |
//! | Ping-pong | 0 1 2 3 2 1 0 1 … | 3 2 1 0 1 2 3 2 … |
//! | Une fois | 0 1 2 3 (arrêt) | 3 2 1 0 (arrêt) |

use crate::animation::{LoopMode, PlayDirection};

/// État de lecture d'une animation.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// Frame courante.
    pub frame: usize,
    /// Lecture en cours.
    pub playing: bool,
    /// Mode de répétition.
    pub loop_mode: LoopMode,
    /// Sens de lecture demandé.
    pub direction: PlayDirection,
    /// Pas courant en ping-pong (+1 ou -1).
    step: i8,
    /// Temps accumulé depuis le dernier changement de frame (secondes).
    accumulator: f64,
}

impl Player {
    /// Nouveau lecteur à l'arrêt sur la frame 0.
    pub fn new(loop_mode: LoopMode, direction: PlayDirection) -> Self {
        Self {
            frame: 0,
            playing: false,
            loop_mode,
            direction,
            step: 1,
            accumulator: 0.0,
        }
    }

    /// Démarre la lecture. En mode « une fois », repart du début (selon le
    /// sens) si l'on était sur la dernière frame.
    pub fn play(&mut self, frame_count: usize) {
        if frame_count == 0 {
            return;
        }
        let last = self.end_frame(frame_count);
        if self.loop_mode == LoopMode::Once && self.frame == last {
            self.frame = self.start_frame(frame_count);
        }
        self.step = self.base_step();
        self.accumulator = 0.0;
        self.playing = true;
    }

    /// Met en pause (la frame courante est conservée).
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Arrête et revient à la première frame (selon le sens).
    pub fn stop(&mut self, frame_count: usize) {
        self.playing = false;
        self.accumulator = 0.0;
        self.frame = self.start_frame(frame_count);
        self.step = self.base_step();
    }

    /// Avance ou recule manuellement de `delta` frames (image par image),
    /// avec bouclage. Met la lecture en pause.
    pub fn step_by(&mut self, delta: isize, frame_count: usize) {
        if frame_count == 0 {
            return;
        }
        self.playing = false;
        let n = frame_count as isize;
        self.frame = (self.frame as isize + delta).rem_euclid(n) as usize;
    }

    /// Fait progresser le temps de `dt` secondes. `duration(i)` donne la durée
    /// d'affichage de la frame `i`. Retourne la frame courante.
    pub fn tick(&mut self, dt: f64, frame_count: usize, duration: impl Fn(usize) -> f64) -> usize {
        if frame_count == 0 {
            return 0;
        }
        self.frame = self.frame.min(frame_count - 1);
        if !self.playing {
            return self.frame;
        }
        self.accumulator += dt.max(0.0);
        // Borne le nombre de pas par tick pour rester réactif après un gel.
        for _ in 0..1000 {
            let d = duration(self.frame).max(1e-3);
            if self.accumulator < d {
                break;
            }
            self.accumulator -= d;
            self.advance(frame_count);
            if !self.playing {
                break;
            }
        }
        self.frame
    }

    /// Passe à la frame suivante selon le mode et le sens.
    pub fn advance(&mut self, frame_count: usize) {
        if frame_count <= 1 {
            if self.loop_mode == LoopMode::Once {
                self.playing = false;
            }
            return;
        }
        let n = frame_count as isize;
        let cur = self.frame as isize;
        match self.loop_mode {
            LoopMode::Loop => {
                self.frame = (cur + self.base_step() as isize).rem_euclid(n) as usize;
            }
            LoopMode::Once => {
                let next = cur + self.base_step() as isize;
                if (0..n).contains(&next) {
                    self.frame = next as usize;
                }
                if self.frame == self.end_frame(frame_count) {
                    self.playing = false;
                }
            }
            LoopMode::PingPong => {
                let mut next = cur + self.step as isize;
                if !(0..n).contains(&next) {
                    self.step = -self.step;
                    next = cur + self.step as isize;
                }
                self.frame = next as usize;
            }
        }
    }

    /// Séquence des `count` premières frames affichées en partant de
    /// l'arrêt (utile aux tests et aux exports de métadonnées).
    pub fn sequence(
        loop_mode: LoopMode,
        direction: PlayDirection,
        frame_count: usize,
        count: usize,
    ) -> Vec<usize> {
        let mut p = Player::new(loop_mode, direction);
        p.stop(frame_count);
        p.play(frame_count);
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(p.frame);
            if !p.playing {
                break;
            }
            p.advance(frame_count);
        }
        out
    }

    fn base_step(&self) -> i8 {
        match self.direction {
            PlayDirection::Forward => 1,
            PlayDirection::Reverse => -1,
        }
    }

    fn start_frame(&self, frame_count: usize) -> usize {
        match self.direction {
            PlayDirection::Forward => 0,
            PlayDirection::Reverse => frame_count.saturating_sub(1),
        }
    }

    fn end_frame(&self, frame_count: usize) -> usize {
        match self.direction {
            PlayDirection::Forward => frame_count.saturating_sub(1),
            PlayDirection::Reverse => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LoopMode::*;
    use PlayDirection::*;

    #[test]
    fn sequences() {
        assert_eq!(Player::sequence(Loop, Forward, 4, 6), [0, 1, 2, 3, 0, 1]);
        assert_eq!(Player::sequence(Loop, Reverse, 4, 6), [3, 2, 1, 0, 3, 2]);
        assert_eq!(
            Player::sequence(PingPong, Forward, 4, 9),
            [0, 1, 2, 3, 2, 1, 0, 1, 2]
        );
        assert_eq!(
            Player::sequence(PingPong, Reverse, 4, 8),
            [3, 2, 1, 0, 1, 2, 3, 2]
        );
        assert_eq!(Player::sequence(Once, Forward, 4, 10), [0, 1, 2, 3]);
        assert_eq!(Player::sequence(Once, Reverse, 4, 10), [3, 2, 1, 0]);
        assert_eq!(Player::sequence(PingPong, Forward, 1, 3), [0, 0, 0]);
    }

    #[test]
    fn tick_respects_fps() {
        let mut p = Player::new(Loop, Forward);
        p.play(4);
        // 10 fps → 0,1 s par frame ; 0,25 s → 2 frames écoulées.
        assert_eq!(p.tick(0.25, 4, |_| 0.1), 2);
        assert_eq!(p.tick(0.06, 4, |_| 0.1), 3);
        p.pause();
        assert_eq!(p.tick(10.0, 4, |_| 0.1), 3);
    }

    #[test]
    fn once_stops_and_replays() {
        let mut p = Player::new(Once, Forward);
        p.play(3);
        p.tick(1.0, 3, |_| 0.1);
        assert_eq!(p.frame, 2);
        assert!(!p.playing);
        p.play(3);
        assert_eq!(p.frame, 0);
    }

    #[test]
    fn manual_stepping_wraps() {
        let mut p = Player::new(Loop, Forward);
        p.step_by(-1, 5);
        assert_eq!(p.frame, 4);
        p.step_by(2, 5);
        assert_eq!(p.frame, 1);
    }

    #[test]
    fn frame_count_shrink_is_safe() {
        let mut p = Player::new(Loop, Forward);
        p.frame = 7;
        assert_eq!(p.tick(0.0, 3, |_| 0.1), 2);
    }
}
