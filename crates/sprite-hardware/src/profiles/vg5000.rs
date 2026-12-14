//! Philips VG 5000 — sprites logiciels en **caractères redéfinis** du
//! processeur vidéo Thomson EF9345.
//!
//! Le VG 5000 (1984, aussi vendu sous les marques Radiola et Schneider) a un
//! Z80 à 4 MHz, 16 Ko de RAM pour le système et le BASIC (`$4000`–`$7FFF`),
//! 8 Ko de mémoire vidéo privée pour un **EF9345** et une ROM de 16 Ko
//! (BASIC 1.0 ou 1.1). Comme l'Alice ([`crate::profiles::alice`]), il n'a ni
//! mode bitmap ni sprite matériel : un sprite est fait de cellules de
//! caractères redéfinis ([`crate::ef9345`]). Références : section
//! `[vg5000]` de `docs/hardware/verification.md` (fiche technique de
//! l'EF9345 ; MAME 0.264, `src/mame/philips/vg5k.cpp`,
//! `src/devices/video/ef9345.cpp`, `src/lib/formats/vg5k_cas.cpp` ; ROM 1.0
//! et 1.1 désassemblées ; relevés faits dans MAME par `sprite-verify
//! vg5000`).
//!
//! ## Accès du Z80 à l'EF9345
//!
//! Par deux ports d'entrée-sortie : `OUT ($8F)` écrit l'**adresse** (bus
//! multiplexé du circuit : `$20 + r` pour le registre `r`, `$28 + r` pour
//! le registre `r` avec `XQR` = 1, qui lance la commande de R0), puis
//! `OUT ($CF)` / `IN ($CF)` écrit ou lit la **donnée** (MAME :
//! `map(0x8f, 0x8f).w(ef9345_offset_w)`, `map(0xcf, 0xcf).rw(...)` ; la ROM
//! emploie exactement ces valeurs). Une interruption entre les deux `OUT`
//! changerait l'adresse mémorisée : les routines masquent les
//! interruptions.
//!
//! ## État laissé par le BASIC et rafraîchissement de l'écran
//!
//! Relevé dans MAME (ROM 1.0 et 1.1) : `TGS` = `$00`, `MAT` = `$6E`
//! (curseur clignotant, marge cyan), `PAT` = `$F7` (**codes courts** de
//! 16 bits), `DOR` = `$13`, `ROR` = `$08` ; page en codes courts dans les
//! blocs 0 et 1 ; `SETET` range ses caractères dans le bloc 3 (G'0),
//! `SETEG` dans le bloc 2 (G'10) ; **blocs 4 à 7 libres**. En codes courts,
//! G'11 et les quadrichromes sont inaccessibles (fiche) : les modes de
//! sprites passent l'EF9345 en **codes longs** (`PAT` = `$77`), page en
//! blocs 0 à 2, jeux dans les blocs 4 à 7 (mêmes jeux que l'Alice :
//! [`crate::ef9345::BICHROME_UPPER`], [`crate::ef9345::QUADRICHROME_UPPER`]).
//! La page en codes longs occupe le bloc 2 : les caractères définis par
//! `SETEG` y sont perdus ; ceux de `SETET` (bloc 3) restent.
//!
//! La ROM garde une copie de l'écran en RAM (`$4000`–`$47CF`, 2 octets par
//! cellule) et, sous l'interruption périodique (`RST $38`, toutes les
//! 20 ms dans MAME), une fois sur 10 (compteur `IX + 0` rechargé de
//! `IX + 2` = 10), la **recopie entièrement** dans l'EF9345 (commandes
//! `KRG`, ROM 1.1 : `$0038`–`$0186`) si le bit 0 de `$47FB` est à 1 (toute
//! écriture du BASIC à l'écran le met à 1) et le remet à 0 ; elle réécrit
//! alors aussi `MAT`. Une page de sprites écrite directement dans l'EF9345
//! ne survit donc que si ce bit reste à 0 : le programme d'exemple le
//! remet à 0 et n'affiche plus rien par le BASIC (vérifié : la page
//! reste intacte, interruptions actives ; bit forcé à 1 : page détruite).
//!
//! ## Modes exclus
//!
//! Voir [`crate::ef9345`] : 80 colonnes, codes courts (jeux ET/EG du BASIC :
//! 96 caractères chacun, fond verrouillé pour ET), codes variables,
//! demi-résolution, double taille, jeux de la ROM (`charset.rom` de MAME
//! `BAD_DUMP`).

use crate::ef9345::{BICHROME_UPPER, QUADRICHROME_UPPER, Sets, sprite_mode};
use crate::model::*;
use sprite_i18n::ts;

/// Port d'adresse de l'EF9345 (`OUT ($8F)`).
pub const ADDRESS_PORT: u8 = 0x8F;
/// Port de donnée de l'EF9345 (`OUT ($CF)`, `IN ($CF)`).
pub const DATA_PORT: u8 = 0xCF;
/// Adresse du registre R0 (`$20 + r` : registre `r`, `XQR` = 0).
pub const REGISTER: u8 = 0x20;
/// Adresse du registre R0 avec `XQR` = 1 (`$28 + r` : l'accès lance la
/// commande de R0).
pub const EXECUTE: u8 = 0x28;

/// Valeurs relevées dans MAME après le démarrage du BASIC 1.0 et 1.1.
pub mod basic {
    /// `TGS` : 312 lignes (50 Hz), synchronisations séparées.
    pub const TGS: u8 = 0x00;
    /// `MAT` : curseur clignotant (bits 6–4 = `110`), marge cyan (6).
    pub const MAT: u8 = 0x6E;
    /// `PAT` : codes courts (bit 7), rangée de service et bulk affichés.
    pub const PAT: u8 = 0xF7;
    /// `DOR` : G'0 en bloc 3, G'10/G'11 en blocs 2 et 3.
    pub const DOR: u8 = crate::ef9345::BASIC_DOR;
    /// `ROR` : page en bloc 0, `YOR` = 8.
    pub const ROR: u8 = 0x08;
    /// Copie de l'écran gardée par la ROM : 25 rangées de 40 cellules de
    /// 2 octets, de `$4000` à `$47CF`.
    pub const SCREEN_RAM: u16 = 0x4000;
    /// Octet dont le bit 0 demande à l'interruption de recopier l'écran
    /// dans l'EF9345 (`IX + 1`, `IX` = `$47FA`).
    pub const REFRESH_FLAG: u16 = 0x47FB;
}

/// `PAT` des modes de sprites : celui du BASIC en **codes longs** (bit 7 à
/// 0).
pub const SPRITE_PAT: u8 = basic::PAT & 0x7F;
/// `MAT` des modes de sprites : celui du BASIC, **curseur éteint** (bit 6
/// à 0 ; sinon l'EF9345 complémente la cellule du pointeur principal) ;
/// marge cyan conservée.
pub const SPRITE_MAT: u8 = basic::MAT & 0xBF;

/// Jeux du mode `mode_id` (`sw-bichrome`, `sw-quadrichrome`) ; `None` pour
/// un mode d'une autre machine.
///
/// ```
/// use sprite_hardware::profiles::vg5000::sets_of;
/// assert_eq!(sets_of("sw-quadrichrome").unwrap().capacity(), 400);
/// assert_eq!(sets_of("sw-bichrome").unwrap().dor, 0x34);
/// ```
pub fn sets_of(mode_id: &str) -> Option<Sets> {
    match mode_id {
        "sw-bichrome" => Some(BICHROME_UPPER),
        "sw-quadrichrome" => Some(QUADRICHROME_UPPER),
        _ => None,
    }
}

const NOTES_BICHROME: &str = ts!(
    "EF9345 passé en codes longs (PAT = $77 ; le BASIC emploie les codes courts) : cellules de 8×10 \
    points, caractères redéfinis (jeux G'0, G'10, G'11 en mémoire vidéo, blocs 4, 6 et 7, DOR = $34), \
    2 couleurs par cellule parmi 8. Cellule entièrement opaque ou transparente ; 300 caractères pour \
    toutes les frames du sprite. Positionnement à la cellule près. La recopie de l'écran par la ROM \
    (bit 0 de $47FB) doit rester coupée. Ratio des pixels calculé (point de 125 ns), non mesuré."
);

const NOTES_QUADRICHROME: &str = ts!(
    "EF9345 passé en codes longs (PAT = $77), caractères quadrichromes (jeux Q4 à Q7 en mémoire vidéo, \
    blocs 4 à 7) : cellules de 4×10 points doubles, 4 couleurs par cellule parmi 8. Cellule entièrement \
    opaque ou transparente ; 400 caractères pour toutes les frames du sprite. Positionnement à la cellule \
    près. La recopie de l'écran par la ROM (bit 0 de $47FB) doit rester coupée. Ratio des pixels \
    calculé, non mesuré."
);

const REFERENCES: &[&str] = &["vg5000", "ef9345"];

/// Modes du VG 5000 retenus : ceux de l'Alice (même circuit, mêmes blocs
/// libres). Point de 125 ns (8 MHz en 40 colonnes, fiche) sur un téléviseur
/// 625 lignes : environ 0,92 fois sa hauteur, retenu carré ; points doubles
/// en quadrichrome.
pub const MODES: &[ModeProfile] = &[
    sprite_mode(
        "sw-bichrome",
        ts!("Bichrome : logiciel, 320×240, cellules 8×10 de 2 couleurs parmi 8"),
        BICHROME_UPPER,
        PixelAspect::SQUARE,
        NOTES_BICHROME,
        REFERENCES,
    ),
    sprite_mode(
        "sw-quadrichrome",
        ts!("Quadrichrome : logiciel, 160×240, cellules 4×10 de 4 couleurs parmi 8"),
        QUADRICHROME_UPPER,
        PixelAspect::WIDE,
        NOTES_QUADRICHROME,
        REFERENCES,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_registers() {
        assert_eq!(MODES.len(), 2);
        for m in MODES {
            let s = sets_of(m.id).unwrap();
            let budget = m.constraints.iter().find_map(|c| match c {
                Constraint::Ef9345Characters { kind, max } => Some((*kind, *max)),
                _ => None,
            });
            assert_eq!(budget, Some((s.kind, s.capacity() as u16)), "{}", m.id);
            // Mêmes règles que l'Alice : même circuit, mêmes blocs libres.
            let alice = crate::profiles::alice::MODES
                .iter()
                .find(|a| a.id == m.id)
                .unwrap();
            assert_eq!(alice.constraints, m.constraints);
            assert_eq!(alice.size_rule, m.size_rule);
        }
        // Codes longs : PAT7 = 0 ; curseur éteint : MAT6 = 0, marge cyan.
        assert_eq!((SPRITE_PAT, SPRITE_MAT), (0x77, 0x2E));
        assert_eq!(SPRITE_MAT & 7, 6);
        assert_eq!(sets_of("sw-mode1"), None);
    }
}
