//! Familles et modes mentionnés dans le cahier d'inception mais **pas encore
//! spécifiés** : ils apparaissent dans le catalogue et la matrice de support
//! avec le statut « prévue », sans aucune règle d'édition ni export.
//!
//! La formulation du cahier est conservée telle quelle (`inception_claim`) ;
//! `remark` signale les doutes ou corrections connues, détaillés dans
//! `docs/hardware/verification.md`.

use crate::model::PlannedMode;

const fn p(name: &'static str, inception_claim: &'static str, remark: &'static str) -> PlannedMode {
    PlannedMode {
        name,
        inception_claim,
        remark,
    }
}

/// C64 : sprites logiciels.
pub const C64: &[PlannedMode] = &[p(
    "Sprites logiciels (modes bitmap/caractères)",
    "Pas de limite de taille ; choisir le mode écran et sa palette ; masque possible.",
    "Modes hires/multicolores bitmap avec contraintes par bloc 8×8 / 4×8 à spécifier.",
)];

/// CPC : rien de prévu au-delà des modes standard.
pub const CPC: &[PlannedMode] = &[p(
    "Overscan (CRTC reprogrammé)",
    "Modes 160×256, 320×256, 640×256.",
    "256 lignes = écran étendu par reprogrammation du CRTC, non standard.",
)];

/// MSX1 : modes logiciels.
pub const MSX1: &[PlannedMode] = &[p(
    "Logiciel SCREEN 2 (256×192, 2 couleurs par 8×1)",
    "256×192, 16 couleurs avec deux couleurs par paquet de 8 pixels ou mêmes contraintes que Spectrum.",
    "Correction : pas de mode « contraintes Spectrum 8×8 » sur MSX1 ; SCREEN 2 = 2 couleurs par 8×1.",
)];

/// CPC Plus : les modes logiciels 0, 1, 2 sont éditables depuis le jalon 5 ;
/// l'overscan reste prévu comme sur le CPC.
pub const CPC_PLUS: &[PlannedMode] = &[p(
    "Overscan (CRTC reprogrammé)",
    "Idem CPC, palette 4096 couleurs.",
    "Les modes 0, 1, 2 à 200 lignes sont éditables ; 256 lignes = écran étendu par reprogrammation du CRTC, non standard.",
)];

/// MSX2 : les modes bitmap SCREEN 5 à 8 sont éditables depuis le jalon 5 ;
/// reste le mode SCREEN 2 hérité du MSX1 (voir [`MSX1`]).
pub const MSX2: &[PlannedMode] = &[p(
    "Logiciel SCREEN 2 à 4 (modes du MSX1)",
    "MSX1 + 256×212 16c, 512×212 4c, 512×212 16c, 256×212 256c ; palette 512.",
    "SCREEN 5–8 éditables ; les modes à motifs hérités du MSX1 restent prévus.",
)];

/// Amiga OCS/ECS : modes encore prévus (sprites simples et attachés,
/// bitplans 320×256 / 640×256, EHB et HAM6 éditables ; routines au 68000 et
/// au blitter).
pub const AMIGA_OCS: &[PlannedMode] = &[p(
    "Entrelacé, 2 et 8 couleurs, superhires",
    "Écrans entrelacés ; modes à 1–3 bitplans et superhires ECS.",
    "EHB, HAM6 et la routine blitter (cookie-cut) sont éditables et vérifiés.",
)];

/// ZX Spectrum Next : modes d'écran prévus (les sprites sont éditables).
pub const NEXT: &[PlannedMode] = &[
    p(
        "ULA amélioré",
        "Basse/haute résolution avec contrainte 8×8 ou 8×1.",
        "",
    ),
    p(
        "Layer 2",
        "256×192 / 320×256 en 256 couleurs, 640×256 en 16 couleurs.",
        "",
    ),
];

/// Thomson TO8 : modes non encore éditables.
pub const TO8: &[PlannedMode] = &[
    p(
        "640×200, 2 couleurs",
        "$E7DC = $2A.",
        "Disposition non vérifiée en émulateur.",
    ),
    p(
        "Pages superposées",
        "320×200 2 pages (3 couleurs), 160×200 4 pages (5 couleurs).",
        "$E7DC = $26 et $3F.",
    ),
];

/// Amiga AGA : modes encore prévus (les sprites sont éditables).
pub const AMIGA_AGA: &[PlannedMode] = &[
    p(
        "Logiciel : haute résolution 256 couleurs",
        "640×256 en 8 bitplans (FMODE requis).",
        "HAM8 (sw-ham8) est éditable et vérifié.",
    ),
    p(
        "Sprites haute résolution",
        "SPRES (BPLCON3) : pixels de sprite de 70 ou 35 ns ; doublement de ligne SSCAN2.",
        "",
    ),
];

/// PC VGA : modes encore prévus.
pub const VGA: &[PlannedMode] = &[
    p("VGA 12h", "640×480 en 16 couleurs (4 plans).", ""),
    p(
        "Mode X",
        "320×240 256 couleurs, mémoire non chaînée (4 plans).",
        "",
    ),
];

/// Thomson TO9 : modes bitmap non encore établis.
pub const TO9: &[PlannedMode] = &[p(
    "Bitmap 4 et bitmap 16",
    "320×200 4 couleurs, 160×200 16 couleurs.",
    "Avec $E7DC = $21 / $7B (valeurs du TO8), dcmoto affiche un autre mode sur TO9 : codes à établir.",
)];

/// Atari Falcon : autres résolutions prévues.
pub const ATARI_FALCON: &[PlannedMode] = &[p(
    "Autres résolutions",
    "640×480 (VGA), modes RGB/TV, 2/4/16 couleurs, overscan.",
    "Mêmes formats de pixels ; seuls 320×240 en 256 couleurs et en couleur vraie sont éditables.",
)];

/// Apple //e : modes encore prévus (haute résolution éditable).
pub const APPLE2: &[PlannedMode] = &[
    p(
        "Basse résolution et double basse résolution",
        "40×48 ou 80×48, 16 couleurs, blocs de 2 lignes de texte.",
        "",
    ),
    p(
        "Double haute résolution",
        "140×192 en 16 couleurs (mémoire auxiliaire, carte 80 colonnes étendue).",
        "Couleurs NTSC dépendant des voisins, comme la haute résolution.",
    ),
];

/// Apple IIGS : modes encore prévus (super haute résolution 320 éditable).
pub const APPLE2GS: &[PlannedMode] = &[
    p(
        "Super haute résolution 640×200",
        "640×200, 4 couleurs par point selon sa colonne (sous-palettes de 4).",
        "MAME et la documentation d'Apple ne répartissent pas les sous-palettes de la même façon : à vérifier.",
    ),
    p(
        "Palettes par ligne, mode remplissage",
        "16 palettes choisies par les SCB (3200 couleurs), couleur 0 répétée (fill mode).",
        "",
    ),
];

/// Sinclair QL : modes encore prévus (MODE 4 et MODE 8 sont éditables).
pub const QL: &[PlannedMode] = &[p(
    "Second écran et clignotement",
    "Écran 2 en $28000 (bit 7 de MC_STAT) ; bit de clignotement du MODE 8.",
    "Le second écran recouvre les variables système de QDOS ; le clignotement change la suite de la ligne.",
)];

/// Archimedes : modes encore prévus.
pub const ARCHIMEDES: &[PlannedMode] = &[
    p(
        "Mode 15 et 256 couleurs à palette modifiée",
        "640×256 en 256 couleurs ; registres « teinte » reprogrammés.",
        "Mode 15 refusé par l'A310 émulé (mémoire écran) ; format natif Sprite RISC OS à étudier.",
    ),
    p("Modes 640×512", "Moniteur multisync (modes 18 à 21).", ""),
];

/// MSX2+ : modes encore prévus.
pub const MSX2PLUS: &[PlannedMode] = &[
    p(
        "SCREEN 10 / 11",
        "YJK + palette (bit A) : 12 499 couleurs + 16.",
        "Correction du cahier : pas de 16 millions de couleurs.",
    ),
    p(
        "Sprites matériels",
        "Identiques au MSX2 (V9958 = V9938 pour les sprites).",
        "À exposer avec une vérification sur machine MSX2+.",
    ),
];

/// MSX turbo R : modes prévus (mêmes que le MSX2+, V9958).
pub const MSX_TURBO_R: &[PlannedMode] = &[
    p(
        "SCREEN 10 / 11",
        "YJK + palette (bit A) : 12 499 couleurs + 16.",
        "Comme le MSX2+ (même V9958).",
    ),
    p(
        "Sprites matériels",
        "Identiques au MSX2 (V9958 = V9938 pour les sprites).",
        "À exposer avec une vérification sur machine turbo R.",
    ),
];

/// Atari ST : mode haute résolution prévu.
pub const ATARI_ST: &[PlannedMode] = &[p(
    "Logiciel, haute résolution",
    "640×400 monochrome (moniteur SM124).",
    "1 bitplan, 80 octets par ligne.",
)];

/// Atari STE : haute résolution et blitter prévus.
pub const ATARI_STE: &[PlannedMode] = &[
    p(
        "Logiciel, haute résolution",
        "640×400 monochrome.",
        "1 bitplan, 80 octets par ligne.",
    ),
    p(
        "Blitter",
        "Copie masquée par le blitter du STE.",
        "Registres $FF8A00–$FF8A3C.",
    ),
];

/// Enterprise : modes de Nick encore prévus (PIXEL, LPIXEL et ATTRIBUTE sont éditables).
pub const ENTERPRISE: &[PlannedMode] = &[
    p(
        "Entrelacé 640×512",
        "640×512 en 2 couleurs.",
        "L'entrelacé n'est pas émulé par MAME. ATTRIBUTE (cellules 8×1, correction du cahier) et LPIXEL sont éditables.",
    ),
    p(
        "Palettes par bande de lignes",
        "",
        "Chaque entrée de LPT porte ses 8 couleurs : palette changeable par bande, voire par ligne.",
    ),
];

/// DAI : modes encore prévus (les modes graphiques 88, 176, 352 et 528
/// points sont éditables).
pub const DAI: &[PlannedMode] = &[
    p(
        "Modes caractères",
        "66 caractères par ligne (528 points), 4 ou 16 couleurs.",
        "Les modes graphiques 528 points (528×240, pixels 2:3) sont éditables.",
    ),
    p(
        "4 couleurs avec changement de registre par ligne",
        "4 couleurs par ligne (une change par ligne).",
        "Un seul des 4 registres peut changer au début de chaque ligne : palette variable par ligne.",
    ),
];

/// Planned-only machines : (id, nom, famille, modes prévus).
pub const MACHINES: &[(&str, &str, &str, &[PlannedMode])] = &[];
