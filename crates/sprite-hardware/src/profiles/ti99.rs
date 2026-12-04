//! TI-99/4A — sprites matériels du VDP TMS9918A (même circuit que le MSX1).
//!
//! Référence : `[tms9918]` (voir `docs/hardware/verification.md`). Les règles
//! et la palette sont celles du profil MSX1 ; seule la machine diffère. Le
//! mode composé `hw-composite` (plans monochromes superposés, ADR-056) est
//! donc aussi celui du TI-99/4A.

use crate::model::*;

/// Modes du TI-99/4A : identiques au MSX1 (TMS9918A).
pub const MODES: &[ModeProfile] = crate::profiles::msx1::MODES;
