//! TI-99/4A — VDP TMS9918A (même circuit que le MSX1 ; TMS9929A sur les
//! versions PAL).
//!
//! Références : `[tms9918]` et `[tms9918-graphic2]` (voir
//! `docs/hardware/verification.md`). Les règles et la palette sont celles du
//! profil MSX1 ; seule la machine diffère. Le mode composé `hw-composite`
//! (plans monochromes superposés, ADR-056) et le Graphic II logiciel
//! `sw-graphic2` (ADR-079 : le « bitmap mode » des documents de TI) sont
//! donc aussi ceux du TI-99/4A. Les programmes exportés diffèrent seuls :
//! sur le TI-99/4A, le VDP est vu en mémoire (`>8800` lecture, `>8C00`
//! écriture des données, `>8C02` adresse et registres) et non par des ports
//! d'entrée-sortie ; aucun programme d'exemple n'est fourni (données seules).

use crate::model::*;

/// Modes du TI-99/4A : identiques au MSX1 (TMS9918A).
pub const MODES: &[ModeProfile] = crate::profiles::msx1::MODES;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_are_those_of_the_msx1_graphic_ii_included() {
        let ids: Vec<&str> = MODES.iter().map(|m| m.id).collect();
        assert_eq!(ids, ["hw-sprite", "hw-composite", "sw-graphic2"]);
        assert_eq!(MODES[2], crate::profiles::tms9918::GRAPHIC2);
    }
}
