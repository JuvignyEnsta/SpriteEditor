//! Familles et modes mentionnés dans le cahier d'inception mais **pas encore
//! spécifiés** : ils apparaissent dans le catalogue et la matrice de support
//! avec le statut « prévue », sans aucune règle d'édition ni export.
//!
//! La formulation du cahier est conservée telle quelle (`inception_claim`) ;
//! `remark` signale les doutes ou corrections connues, détaillés dans
//! `docs/hardware/verification.md`.

use crate::model::PlannedMode;
use sprite_i18n::ts;

const fn p(name: &'static str, inception_claim: &'static str, remark: &'static str) -> PlannedMode {
    PlannedMode {
        name,
        inception_claim,
        remark,
    }
}

/// C64 : sprites logiciels.
pub const C64: &[PlannedMode] = &[p(
    ts!("Sprites logiciels (modes bitmap/caractères)"),
    ts!("Pas de limite de taille ; choisir le mode écran et sa palette ; masque possible."),
    ts!("Modes hires/multicolores bitmap avec contraintes par bloc 8×8 / 4×8 à spécifier."),
)];

/// CPC : rien de prévu au-delà des modes standard.
pub const CPC: &[PlannedMode] = &[p(
    ts!("Overscan (CRTC reprogrammé)"),
    ts!("Modes 160×256, 320×256, 640×256."),
    ts!("256 lignes = écran étendu par reprogrammation du CRTC, non standard."),
)];

/// MSX1 : modes logiciels.
pub const MSX1: &[PlannedMode] = &[p(
    ts!("Logiciel SCREEN 2 (256×192, 2 couleurs par 8×1)"),
    ts!(
        "256×192, 16 couleurs avec deux couleurs par paquet de 8 pixels ou mêmes contraintes que Spectrum."
    ),
    ts!(
        "Correction : pas de mode « contraintes Spectrum 8×8 » sur MSX1 ; SCREEN 2 = 2 couleurs par 8×1."
    ),
)];

/// CPC Plus : les modes logiciels 0, 1, 2 sont éditables depuis le jalon 5 ;
/// l'overscan reste prévu comme sur le CPC.
pub const CPC_PLUS: &[PlannedMode] = &[p(
    ts!("Overscan (CRTC reprogrammé)"),
    ts!("Idem CPC, palette 4096 couleurs."),
    ts!(
        "Les modes 0, 1, 2 à 200 lignes sont éditables ; 256 lignes = écran étendu par reprogrammation du CRTC, non standard."
    ),
)];

/// MSX2 : les modes bitmap SCREEN 5 à 8 sont éditables depuis le jalon 5 ;
/// reste le mode SCREEN 2 hérité du MSX1 (voir [`MSX1`]).
pub const MSX2: &[PlannedMode] = &[p(
    ts!("Logiciel SCREEN 2 à 4 (modes du MSX1)"),
    ts!("MSX1 + 256×212 16c, 512×212 4c, 512×212 16c, 256×212 256c ; palette 512."),
    ts!("SCREEN 5–8 éditables ; les modes à motifs hérités du MSX1 restent prévus."),
)];

/// Amiga OCS/ECS : modes encore prévus (sprites simples et attachés,
/// bitplans 320×256 / 640×256, EHB et HAM6 éditables ; routines au 68000 et
/// au blitter).
pub const AMIGA_OCS: &[PlannedMode] = &[p(
    ts!("Entrelacé, 2 et 8 couleurs, superhires"),
    ts!("Écrans entrelacés ; modes à 1–3 bitplans et superhires ECS."),
    ts!("EHB, HAM6 et la routine blitter (cookie-cut) sont éditables et vérifiés."),
)];

/// ZX Spectrum Next : modes d'écran prévus (les sprites sont éditables).
pub const NEXT: &[PlannedMode] = &[
    p(
        ts!("ULA amélioré"),
        ts!("Basse/haute résolution avec contrainte 8×8 ou 8×1."),
        "",
    ),
    p(
        ts!("Layer 2"),
        ts!("256×192 / 320×256 en 256 couleurs, 640×256 en 16 couleurs."),
        "",
    ),
];

/// Thomson TO8 : modes non encore éditables.
pub const TO8: &[PlannedMode] = &[
    p(
        ts!("640×200, 2 couleurs"),
        ts!("$E7DC = $2A."),
        ts!("Disposition non vérifiée en émulateur."),
    ),
    p(
        ts!("Pages superposées"),
        ts!("320×200 2 pages (3 couleurs), 160×200 4 pages (5 couleurs)."),
        ts!("$E7DC = $26 et $3F."),
    ),
];

/// Amiga AGA : modes encore prévus (les sprites sont éditables).
pub const AMIGA_AGA: &[PlannedMode] = &[
    p(
        ts!("Logiciel : haute résolution 256 couleurs"),
        ts!("640×256 en 8 bitplans (FMODE requis)."),
        ts!("HAM8 (sw-ham8) est éditable et vérifié."),
    ),
    p(
        ts!("Sprites haute résolution"),
        ts!("SPRES (BPLCON3) : pixels de sprite de 70 ou 35 ns ; doublement de ligne SSCAN2."),
        "",
    ),
];

/// PC VGA : modes encore prévus.
pub const VGA: &[PlannedMode] = &[
    p(ts!("VGA 12h"), ts!("640×480 en 16 couleurs (4 plans)."), ""),
    p(
        ts!("Mode X"),
        ts!("320×240 256 couleurs, mémoire non chaînée (4 plans)."),
        "",
    ),
];

/// Thomson TO9 : modes bitmap non encore établis.
pub const TO9: &[PlannedMode] = &[p(
    ts!("Bitmap 4 et bitmap 16"),
    ts!("320×200 4 couleurs, 160×200 16 couleurs."),
    ts!(
        "Avec $E7DC = $21 / $7B (valeurs du TO8), dcmoto affiche un autre mode sur TO9 : codes à établir."
    ),
)];

/// Atari Falcon : autres résolutions prévues.
pub const ATARI_FALCON: &[PlannedMode] = &[p(
    ts!("Autres résolutions"),
    ts!("640×480 (VGA), modes RGB/TV, 2/4/16 couleurs, overscan."),
    ts!(
        "Mêmes formats de pixels ; seuls 320×240 en 256 couleurs et en couleur vraie sont éditables."
    ),
)];

/// Sinclair QL : modes encore prévus (MODE 4 et MODE 8 sont éditables).
pub const QL: &[PlannedMode] = &[p(
    ts!("Second écran et clignotement"),
    ts!("Écran 2 en $28000 (bit 7 de MC_STAT) ; bit de clignotement du MODE 8."),
    ts!(
        "Le second écran recouvre les variables système de QDOS ; le clignotement change la suite de la ligne."
    ),
)];

/// Archimedes : modes encore prévus.
pub const ARCHIMEDES: &[PlannedMode] = &[
    p(
        ts!("Mode 15 et 256 couleurs à palette modifiée"),
        ts!("640×256 en 256 couleurs ; registres « teinte » reprogrammés."),
        ts!(
            "Mode 15 refusé par l'A310 émulé (mémoire écran) ; format natif Sprite RISC OS à étudier."
        ),
    ),
    p(
        ts!("Modes 640×512"),
        ts!("Moniteur multisync (modes 18 à 21)."),
        "",
    ),
];

/// Atari ST : mode haute résolution prévu.
pub const ATARI_ST: &[PlannedMode] = &[p(
    ts!("Logiciel, haute résolution"),
    ts!("640×400 monochrome (moniteur SM124)."),
    ts!("1 bitplan, 80 octets par ligne."),
)];

/// Atari STE : haute résolution et blitter prévus.
pub const ATARI_STE: &[PlannedMode] = &[
    p(
        ts!("Logiciel, haute résolution"),
        ts!("640×400 monochrome."),
        ts!("1 bitplan, 80 octets par ligne."),
    ),
    p(
        ts!("Blitter"),
        ts!("Copie masquée par le blitter du STE."),
        ts!("Registres $FF8A00–$FF8A3C."),
    ),
];

/// Enterprise : modes de Nick encore prévus (PIXEL, LPIXEL et ATTRIBUTE sont éditables).
pub const ENTERPRISE: &[PlannedMode] = &[
    p(
        ts!("Entrelacé 640×512"),
        ts!("640×512 en 2 couleurs."),
        ts!(
            "L'entrelacé n'est pas émulé par MAME. ATTRIBUTE (cellules 8×1, correction du cahier) et LPIXEL sont éditables."
        ),
    ),
    p(
        ts!("Palettes par bande de lignes"),
        "",
        ts!(
            "Chaque entrée de LPT porte ses 8 couleurs : palette changeable par bande, voire par ligne."
        ),
    ),
];

/// DAI : modes encore prévus (les modes graphiques 88, 176, 352 et 528
/// points sont éditables).
pub const DAI: &[PlannedMode] = &[
    p(
        ts!("Modes caractères"),
        ts!("66 caractères par ligne (528 points), 4 ou 16 couleurs."),
        ts!("Les modes graphiques 528 points (528×240, pixels 2:3) sont éditables."),
    ),
    p(
        ts!("4 couleurs avec changement de registre par ligne"),
        ts!("4 couleurs par ligne (une change par ligne)."),
        ts!(
            "Un seul des 4 registres peut changer au début de chaque ligne : palette variable par ligne."
        ),
    ),
];

/// Planned-only machines : (id, nom, famille, modes prévus).
pub const MACHINES: &[(&str, &str, &str, &[PlannedMode])] = &[];
