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

/// Planned-only machines : (id, nom, famille, modes prévus).
pub const MACHINES: &[(&str, &str, &str, &[PlannedMode])] = &[
    (
        "sam-coupe",
        "SAM Coupé",
        "MGT",
        &[
            p("MODE 4", "256×192 en 16 couleurs.", ""),
            p("MODE 3", "512×192 en 4 couleurs.", ""),
            p(
                "MODE 2",
                "256×192, blocs 8×1 encre/papier, palette de 16.",
                "",
            ),
            p(
                "MODE 1",
                "259×192 avec même contrainte que Spectrum sur palette de 16 couleurs.",
                "259 est très probablement une coquille pour 256.",
            ),
            p(
                "Palette",
                "128 couleurs : 2 bits par composante R, G, B + 1 bit half-bright.",
                "",
            ),
        ],
    ),
    (
        "spectrum-next",
        "ZX Spectrum Next",
        "Sinclair",
        &[
            p(
                "Sprites matériels",
                "16×16 en 16 ou 256 couleurs, 64 ou 128 sprites simultanés.",
                "Correction : 128 sprites ; 64/128 = nombre de motifs 8/4 bits ; ≥ 100 sprites par ligne.",
            ),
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
        ],
    ),
    (
        "oric",
        "Oric-1 / Atmos",
        "Tangerine",
        &[p(
            "HIRES logiciel",
            "Sprite avec masque, 8 couleurs, 2 couleurs par 6 pixels, 240×200.",
            "Attributs série occupant une cellule : à modéliser.",
        )],
    ),
    (
        "thomson-to7",
        "Thomson TO7",
        "Thomson",
        &[p(
            "Logiciel",
            "8 couleurs avec contrainte 8×1 encre/papier.",
            "",
        )],
    ),
    (
        "thomson-mo5",
        "Thomson MO5",
        "Thomson",
        &[p("Logiciel", "Idem TO7 mais 16 couleurs.", "")],
    ),
    (
        "thomson-to8",
        "Thomson TO8",
        "Thomson",
        &[p(
            "Logiciel",
            "160×200 16 couleurs libres, 320×200 16 couleurs contraintes 8×1, 640×200 2 couleurs ; palette 4096.",
            "",
        )],
    ),
    (
        "thomson-to9",
        "Thomson TO9",
        "Thomson",
        &[p(
            "Logiciel",
            "Idem TO8 + 320×200 en 4 couleurs.",
            "Correction : TO8 et TO9 ont les mêmes 8 modes (le 320×200 4 c. existe sur les deux).",
        )],
    ),
    (
        "enterprise",
        "Enterprise 64/128",
        "Enterprise / Elan",
        &[p(
            "Logiciel (Nick)",
            "80×256 en 256 couleurs, 640×256 ou 640×512 en 2 couleurs, 16 couleurs en réduisant la résolution, 320×256 16 couleurs contrainte Spectrum.",
            "Correction : le mode attributs 320×256 utilise des cellules 8×1, pas 8×8.",
        )],
    ),
    (
        "dai",
        "DAI Imagination Machine",
        "Indata",
        &[p(
            "Logiciel",
            "352×260 ou 528×240, palette 16 couleurs ; 4 couleurs par ligne (une change par ligne) ou 16 couleurs avec 2 couleurs par bloc de 8 pixels.",
            "352×260 confirmé (résolution choisie par ligne) ; 528×240 non confirmé (528 = mode texte).",
        )],
    ),
    (
        "ti99",
        "TI-99/4A",
        "Texas Instruments",
        &[p(
            "Sprites matériels",
            "8×8 ou 16×16, une couleur, combinaison pour multicolore.",
            "Même VDP que le MSX1 (TMS9918A) : profil réutilisable après vérification.",
        )],
    ),
    (
        "cpc-plus",
        "Amstrad CPC Plus / GX4000",
        "Amstrad",
        &[
            p(
                "Sprites matériels (ASIC)",
                "16×16 en 16 couleurs, 16 sprites max, choisir sprite mode 2, 1 ou 0.",
                "Correction : le « mode » est l'agrandissement horizontal ×1/×2/×4 de chaque sprite.",
            ),
            p("Logiciel", "Idem CPC, palette 4096 couleurs.", ""),
        ],
    ),
    (
        "msx2",
        "MSX2",
        "MSX",
        &[
            p(
                "Sprites matériels (mode 2)",
                "8 sprites par ligne, 8×8 ou 16×16, une couleur par ligne, superposition/fusion.",
                "",
            ),
            p(
                "Logiciel",
                "MSX1 + 256×212 16c, 512×212 4c, 512×212 16c, 256×212 256c ; palette 512.",
                "",
            ),
        ],
    ),
    (
        "msx2plus",
        "MSX2+",
        "MSX",
        &[p(
            "Logiciel YJK",
            "256×212 en 19268 couleurs ; « 16 millions de couleurs ? ».",
            "Correction : pas de 16 millions ; 19 268 (SCREEN 12) ou 12 499 + 16 (SCREEN 10/11). Groupes YJK 4×1.",
        )],
    ),
    (
        "msx-turbo-r",
        "MSX turbo R",
        "MSX",
        &[p(
            "Logiciel",
            "512×512 en 256 couleurs.",
            "Correction : pas de 512×512 256 c. ; même V9958 que le MSX2+ (max 512×212 16 c.).",
        )],
    ),
    (
        "amiga-ocs",
        "Amiga OCS/ECS",
        "Commodore",
        &[
            p(
                "Sprites matériels",
                "8 sprites de 16 pixels de large, hauteur libre, 3 couleurs + transparent, palette 4096.",
                "Paires attachées pour 15 couleurs.",
            ),
            p("Logiciel (blitter)", "Tous les modes Amiga + masque.", ""),
        ],
    ),
    (
        "amiga-aga",
        "Amiga AGA",
        "Commodore",
        &[p(
            "Sprites matériels",
            "Largeur 16, 32 ou 64 pixels, indépendant de la résolution écran.",
            "",
        )],
    ),
    (
        "atari-st",
        "Atari ST",
        "Atari",
        &[p(
            "Logiciel",
            "Palette 512, 320×200 16 couleurs, 640×200 4 couleurs.",
            "",
        )],
    ),
    (
        "atari-ste",
        "Atari STE",
        "Atari",
        &[p(
            "Logiciel + blitter",
            "Palette 4096, résolutions du ST.",
            "",
        )],
    ),
    (
        "atari-falcon",
        "Atari Falcon 030",
        "Atari",
        &[p(
            "Logiciel",
            "640×480 en 16, 256, 65536 couleurs ; palette 262 144.",
            "",
        )],
    ),
    (
        "archimedes",
        "Acorn Archimedes",
        "Acorn",
        &[p(
            "Logiciel",
            "Palette 4096, 640×512 16 couleurs ou 640×256 256 couleurs.",
            "Format natif Sprite RISC OS à étudier.",
        )],
    ),
    (
        "pc-vga",
        "PC MCGA / VGA",
        "IBM PC",
        &[
            p(
                "MCGA 13h",
                "320×200, 256 couleurs parmi 16 millions.",
                "DAC 18 bits : 262 144 couleurs, pas 16 millions.",
            ),
            p("VGA 12h", "MCGA + 640×480 en 16 couleurs.", ""),
        ],
    ),
];
