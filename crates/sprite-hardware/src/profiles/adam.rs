//! Coleco ADAM (et ColecoVision) — VDP Texas Instruments **TMS9928A**.
//!
//! Références `[tms9918]`, `[tms9918-graphic2]` et `[adam]` (voir
//! `docs/hardware/verification.md`, ADR-078).
//!
//! - **Même VDP que le MSX1 et le TI-99/4A** pour la mémoire vidéo, les
//!   registres et les sprites : le TMS9928A ne diffère du TMS9918A que par
//!   sa sortie vidéo (signaux Y, R−Y, B−Y au lieu du composite NTSC). La
//!   palette de l'éditeur (table de MAME, `tms9928a.cpp`) est justement
//!   calculée à partir des tensions de sortie du TMS9928A
//!   ([`crate::profiles::msx1::PALETTE`]). Le pilote `adam` de MAME 0.264
//!   instancie un `TMS9928A` avec 16 Ko de VRAM.
//! - Les modes de sprites matériels sont donc **ceux du MSX1**, partagés
//!   tels quels ([`crate::profiles::msx1::HW_SPRITE`] et
//!   [`crate::profiles::msx1::HW_COMPOSITE`]) : 32 sprites, 4 par ligne,
//!   8×8 ou 16×16, une couleur par sprite, grille × couches (ADR-056,
//!   ADR-074).
//! - Le mode logiciel est le **Graphic II** ([`crate::profiles::tms9918`]) :
//!   256×192, 2 couleurs par segment de 8×1.
//! - Ce qui change pour les programmes exportés : ports du VDP **`$BE`**
//!   (données) et **`$BF`** (registres et adresse) sur l'ADAM comme sur le
//!   ColecoVision (MAME `adam.cpp` : groupe de ports `$A0`–`$BF`, bit 0 =
//!   registre ; *ColecoVision Coding Guide*, « Z80 I/O ports assignments »),
//!   au lieu de `$98`/`$99` sur MSX ; adresses des tables en VRAM fixées par
//!   le programme (aucun BIOS ne les impose).
//! - Cartouche : l'ADAM démarre OS7 et la cartouche quand une cartouche est
//!   présente (MAME `adam.cpp`, remise à zéro). OS7 saute directement à
//!   l'adresse de `$800A` si les octets `$8000`–`$8001` valent **`$55, $AA`**
//!   (sans l'écran titre, *ColecoVision Coding Guide*, en-tête de
//!   cartouche) ; `$AA, $55` affiche d'abord l'écran titre (OS7, `POWER_UP` en `$006E`, vérifié dans la ROM
//!   `os7.u2` de l'utilisateur).

use crate::model::ModeProfile;
use crate::profiles::{msx1, tms9918};

/// Modes du Coleco ADAM : sprites matériels du MSX1 (même VDP) et Graphic II
/// logiciel.
pub const MODES: &[ModeProfile] = &[msx1::HW_SPRITE, msx1::HW_COMPOSITE, tms9918::GRAPHIC2];

/// Port de données du VDP (lecture et écriture de la VRAM) sur l'ADAM et le
/// ColecoVision.
pub const VDP_DATA_PORT: u8 = 0xBE;

/// Port de contrôle du VDP (registres, adresse VRAM, état) sur l'ADAM et le
/// ColecoVision.
pub const VDP_CONTROL_PORT: u8 = 0xBF;

/// Octets d'en-tête de cartouche qui font sauter l'écran titre d'OS7
/// (`$8000` = `$55`, `$8001` = `$AA`).
pub const CARTRIDGE_DIRECT_HEADER: [u8; 2] = [0x55, 0xAA];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_modes_are_those_of_the_msx1() {
        assert_eq!(&MODES[..2], msx1::HW_MODES);
        // Mêmes modes que le MSX1 et le TI-99/4A depuis ADR-079.
        assert_eq!(MODES, msx1::MODES);
        assert_eq!(MODES[2], tms9918::GRAPHIC2);
        let ids: Vec<&str> = MODES.iter().map(|m| m.id).collect();
        assert_eq!(ids, ["hw-sprite", "hw-composite", "sw-graphic2"]);
    }
}
