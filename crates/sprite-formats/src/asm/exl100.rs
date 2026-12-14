//! Exelvision EXL 100 : routine `exl100_draw` et programme d'exemple
//! (TMS7020, code encodé par le mini-assembleur [`crate::tms7000`]).
//!
//! ## Routine `EXLDRW` ([`draw_routine`])
//!
//! - **CPU** : TMS7020 (jeu TMS7000 et instruction `LVDP` propre à
//!   l'EXL 100). **Assembleur** : aucun outil externe ; octets produits par
//!   [`crate::tms7000::Program::assemble`], source en syntaxe Texas
//!   Instruments / Exelmax non assemblée par un outil tiers, désassemblage
//!   de MAME comparé ligne à ligne par `sprite-verify exl100`.
//! - **Machine** : EXL 100, TMS3556 en mode graphique (page de 250 lignes de
//!   122 octets à l'adresse VRAM `S`).
//! - **Données** : une frame `exl100-bitmap`
//!   ([`crate::native::exl100`]) en RAM du TMS7020.
//! - **Entrée** : `A` = colonne de groupe (0 à 39, soit x / 8), `B` = ligne
//!   (0 à 249), `R3:R4` = adresse de la frame, `R5:R6` = adresse VRAM `S`
//!   de la page.
//! - **Sortie** : `A` = 0 si la frame est dessinée (ou vide), 1 si elle est
//!   refusée parce qu'elle dépasse la ligne (`colonne + G > 40`) ou l'écran
//!   (`ligne + h > 250`) : rien n'est alors écrit.
//! - **Effet** : pour chaque octet de plan du rectangle, `VRAM = (VRAM AND
//!   masque) OR plan`, par lecture-modification-écriture exactement comme la
//!   routine de tracé de point de la ROM interne (`>FB68`, appel de `>F932`) :
//!   pointeur = adresse − 1 (`COL` puis `ROW`, registres 1 et 2 par le port
//!   `P45`), lecture fictive (`MOVP P40,B` ; `MOVP P36,B`), écriture du
//!   registre `BAMP` (registre 9), puis pour chaque octet `LVDP` (lecture
//!   par le pointeur `ACMP`) et `MOVP A,P46` (écriture par `ACMPxy`), qui
//!   s'incrémentent chacun. Le pointeur est réinitialisé à chaque ligne.
//! - **Registres** : `A` (résultat) et `B` détruits ; `R3`, `R4`, `R7` à
//!   `R14` et le registre d'état (donc l'autorisation des interruptions)
//!   sont sauvegardés et restaurés. Pile : 11 octets (dans le fichier de
//!   registres, au-dessus de `SP` : `SP` = `>5C` à l'entrée d'un `CALL
//!   EXEC` sous ExelBASIC, mesuré dans MAME). Interruptions masquées pendant
//!   le tracé (`PUSH ST` ; `DINT`, comme la ROM).
//! - **Granularité** : 8 points en x (aucun décalage de bits), 1 ligne en
//!   y.
//!
//! ## Programme d'exemple ([`example_program`])
//!
//! Chargé en `>C500` (RAM du TMS7020 laissée libre par ExelBASIC) et lancé
//! par `CALL EXEC(50432)`. Il masque les interruptions (le BASIC ne
//! reprend jamais la main : la page graphique écrase son programme en
//! VRAM), coupe l'affichage (`CM3` = 0), place la page en `S` (registre
//! `BAPA` : `COL`/`ROW` = `S − 1` puis registre `>A`, convention de la
//! cartouche), fixe la marge (`CM4`), remplit les 250 lignes d'un motif de
//! bandes diagonales (groupe `g` de la ligne `y` : couleur `(g + y / 8 +
//! décalage) mod 8`) et des octets de fin de ligne, passe en mode graphique
//! (`CM3` = `>88`), dessine la frame à chaque position de la table et range
//! le résultat de chaque appel (0 ou 1) dans la table `RESULT`, puis boucle.

use crate::native::exl100::{END, ORG, PAGE};
use crate::tms7000::{Alu, AsmError, Cond, Ins, Opd, Program, Target, Unary};
use sprite_hardware::profiles::exl100::{GROUPS, LINE_BYTES, LINES};

/// Registre `A` (`R0`).
const A: Opd = Opd::A;
/// Registre `B` (`R1`).
const B: Opd = Opd::B;

fn r(n: u8) -> Opd {
    Opd::R(n)
}

fn imm(n: u8) -> Opd {
    Opd::Imm(n)
}

/// Port du TMS3556 : écriture d'un registre (`>012D`).
const P_REG: u8 = 45;
/// Port du TMS3556 : écriture d'un octet de VRAM (`>012E`).
const P_DATA: u8 = 46;

/// `INC lo` ; `ADC %>0,hi` : incrémente la paire `hi:lo`.
fn incd(p: &mut Program, hi: u8, lo: u8, comment: &str) {
    p.op(Ins::Unary(Unary::Inc, r(lo)), comment)
        .op(Ins::Alu(Alu::Adc, imm(0), r(hi)), "");
}

/// Écrit `value` dans le registre `reg` du TMS3556 (deux écritures en
/// `P45` : pointeur de registre puis valeur).
fn vdp_reg(p: &mut Program, reg: u8, value: u8, comment: &str) {
    p.op(Ins::MovpImm(reg, P_REG), comment)
        .op(Ins::MovpImm(value, P_REG), "");
}

/// En-tête de la source de la routine.
pub const ROUTINE_HEADER: &[&str] = &[
    "EXLDRW : affiche un sprite masqué au format exl100-bitmap.",
    "CPU TMS7020 (Exelvision EXL 100), syntaxe Texas Instruments (Exelmax).",
    "Octets produits par le mini-assembleur de l'éditeur ; LVDP écrit BYTE >D7,>28.",
    "Entrée : A = colonne de groupe (x / 8), B = ligne, R3:R4 = frame, R5:R6 = page VRAM.",
    "Sortie : A = 0 si dessinée, 1 si refusée (rien d'écrit).",
    "VRAM = (VRAM AND masque) OR plan, comme le tracé de point de la ROM (>FB68).",
    "Détruit : B. Conserve R3 à R14 et l'état (11 octets de pile). Relogeable.",
];

/// En-tête de la source du programme d'exemple.
pub const EXAMPLE_HEADER: &[&str] = &[
    "Programme d'exemple généré par l'éditeur de sprites rétro.",
    "Exelvision EXL 100, TMS3556 en mode graphique, page en VRAM >0100.",
    "Chargement en >C500 (50432), lancement : CALL EXEC(50432) sous ExelBASIC.",
    "Le BASIC ne reprend pas la main (interruptions masquées, boucle finale).",
];

/// Ajoute la routine `EXLDRW` (voir le module) au programme.
pub fn draw_routine(p: &mut Program) {
    p.at(
        "EXLDRW",
        Ins::Implied("PUSH ST", 0x0E),
        "état (I) sauvegardé",
    )
    .op(
        Ins::Implied("DINT", 0x06),
        "pas d'interruption pendant l'accès VDP",
    );
    for n in [3, 4, 7, 8, 9, 10, 11, 12, 13, 14] {
        p.op(Ins::Unary(Unary::Push, r(n)), "");
    }
    p.op(Ins::Alu(Alu::Mov, A, r(13)), "R13 = colonne de groupe")
        .op(Ins::Alu(Alu::Mov, B, r(14)), "R14 = ligne")
        .op(Ins::LdaInd(4), "G = largeur en groupes")
        .op(Ins::Alu(Alu::Mov, A, r(7)), "");
    incd(p, 3, 4, "");
    p.op(Ins::LdaInd(4), "h = hauteur")
        .op(Ins::Alu(Alu::Mov, A, r(8)), "")
        .op(
            Ins::Alu(Alu::Add, imm(3), r(4)),
            "R3:R4 = données (en-tête de 4 octets)",
        )
        .op(Ins::Alu(Alu::Adc, imm(0), r(3)), "")
        .op(Ins::Alu(Alu::Mov, r(7), A), "G = 0 : rien à dessiner")
        .op(Ins::Jump(Cond::Eq, "VIDE"), "")
        .op(Ins::Alu(Alu::Mov, r(8), A), "h = 0 : rien à dessiner")
        .op(Ins::Jump(Cond::Eq, "VIDE"), "")
        .op(Ins::Alu(Alu::Mov, r(13), A), "colonne + G > 40 : refus")
        .op(Ins::Alu(Alu::Add, r(7), A), "")
        .op(Ins::Jump(Cond::Hs, "REFUS"), "")
        .op(Ins::Alu(Alu::Cmp, imm(GROUPS as u8 + 1), A), "")
        .op(Ins::Jump(Cond::Hs, "REFUS"), "")
        .op(Ins::Alu(Alu::Mov, r(14), A), "ligne + h > 250 : refus")
        .op(Ins::Alu(Alu::Add, r(8), A), "")
        .op(Ins::Jump(Cond::Hs, "REFUS"), "")
        .op(Ins::Alu(Alu::Cmp, imm(LINES as u8 + 1), A), "")
        .op(Ins::Jump(Cond::Hs, "REFUS"), "")
        .op(Ins::Alu(Alu::Mov, r(14), B), "A:B = 122 × ligne")
        .op(Ins::Alu(Alu::Mpy, imm(LINE_BYTES as u8), B), "")
        .op(Ins::Alu(Alu::Add, r(6), B), "+ S")
        .op(Ins::Alu(Alu::Adc, r(5), A), "")
        .op(Ins::Alu(Alu::Mov, A, r(9)), "R9:R10 = adresse de la ligne")
        .op(Ins::Alu(Alu::Mov, B, r(10)), "")
        .op(Ins::Alu(Alu::Mov, r(13), B), "A:B = 3 × colonne")
        .op(Ins::Alu(Alu::Mpy, imm(3), B), "")
        .op(Ins::Alu(Alu::Add, r(1), r(10)), "R9:R10 += 3 × colonne")
        .op(Ins::Alu(Alu::Adc, r(0), r(9)), "")
        .at(
            "LIGNE",
            Ins::MovdReg(10, 1),
            "A:B = adresse du premier octet",
        )
        .op(
            Ins::Implied("DECD B", 0xCB),
            "pointeur = adresse − 1 (comme la ROM)",
        )
        .op(Ins::MovpImm(0x01, P_REG), "registre 1 (COL)")
        .op(Ins::MovpB(P_REG), "")
        .op(Ins::MovpImm(0x02, P_REG), "registre 2 (ROW)")
        .op(Ins::MovpA(P_REG), "")
        .op(Ins::MovpToB(40), "lecture fictive (P40 puis P36)")
        .op(Ins::MovpToB(36), "")
        .op(
            Ins::MovpImm(0x09, P_REG),
            "registre 9 (BAMP) = pointeur + 1",
        )
        .op(Ins::MovpImm(0x09, P_REG), "")
        .op(Ins::Alu(Alu::Mov, r(7), r(13)), "R13 = G groupes")
        .at("GROUPE", Ins::LdaInd(4), "masque du groupe")
        .op(Ins::Alu(Alu::Mov, A, r(14)), "");
    incd(p, 3, 4, "");
    p.op(
        Ins::Alu(Alu::Mov, imm(3), r(11)),
        "3 plans : bleu, vert, rouge",
    )
    .at("PLAN", Ins::Lvdp, "LVDP : A = octet de VRAM")
    .op(Ins::Alu(Alu::And, r(14), A), "AND masque")
    .op(Ins::Alu(Alu::Mov, A, r(12)), "")
    .op(Ins::LdaInd(4), "octet du plan")
    .op(Ins::Alu(Alu::Or, r(12), A), "OR plan")
    .op(Ins::MovpA(P_DATA), "écriture en VRAM");
    incd(p, 3, 4, "");
    p.op(Ins::Djnz(11, "PLAN"), "")
        .op(Ins::Djnz(13, "GROUPE"), "")
        .op(
            Ins::Alu(Alu::Add, imm(LINE_BYTES as u8), r(10)),
            "ligne suivante : + 122",
        )
        .op(Ins::Alu(Alu::Adc, imm(0), r(9)), "")
        .op(Ins::Djnz(8, "LIGNE"), "")
        .at("VIDE", Ins::Unary(Unary::Clr, A), "A = 0 : dessinée")
        .op(Ins::Jump(Cond::Always, "SORTIE"), "")
        .at("REFUS", Ins::Alu(Alu::Mov, imm(1), A), "A = 1 : refusée");
    p.at("SORTIE", Ins::Unary(Unary::Pop, r(14)), "");
    for n in [13, 12, 11, 10, 9, 8, 7, 4, 3] {
        p.op(Ins::Unary(Unary::Pop, r(n)), "");
    }
    p.op(Ins::Implied("POP ST", 0x08), "état (I) restauré")
        .op(Ins::Implied("RETS", 0x0A), "");
}

/// Paramètres du programme d'exemple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example<'a> {
    /// Couleur de la marge (0 à 7) : registre CM4 et octets de fin de
    /// ligne.
    pub border: u8,
    /// Décalage du motif de fond (bandes diagonales).
    pub pattern: u8,
    /// Positions (colonne de groupe, ligne) de la frame ; 1 à 255.
    pub positions: &'a [(u8, u8)],
}

/// Programme d'exemple complet (voir le module) : code, routine, table des
/// positions, table `RESULT` (initialisée à `>FF`), puis la frame.
///
/// # Erreurs
/// Aucune position ou plus de 255 positions ; erreur d'assemblage.
pub fn example_program(e: &Example<'_>, frame: &[u8]) -> Result<Program, AsmError> {
    let n = u8::try_from(e.positions.len())
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| AsmError("1 à 255 positions".into()))?;
    let [s_hi, s_lo] = PAGE.to_be_bytes();
    let [b_hi, b_lo] = PAGE.wrapping_sub(1).to_be_bytes();
    let trailer = (e.border & 7) << 5;
    let mut p = Program::new(ORG);
    p.header = EXAMPLE_HEADER.iter().map(|&h| h.to_owned()).collect();
    p.at(
        "DEBUT",
        Ins::Implied("DINT", 0x06),
        "le BASIC ne reprend pas la main",
    );
    vdp_reg(&mut p, 0x06, 0x00, "CM3 = 0 : affichage coupé");
    vdp_reg(&mut p, 0x01, b_lo, "COL, ROW = S − 1");
    vdp_reg(&mut p, 0x02, b_hi, "");
    vdp_reg(&mut p, 0x0A, 0x00, "registre >A : BAPA = S");
    vdp_reg(&mut p, 0x07, trailer, "CM4 : couleur de marge");
    vdp_reg(&mut p, 0x01, s_lo, "pointeur d'écriture = S");
    vdp_reg(&mut p, 0x02, s_hi, "");
    p.op(Ins::Unary(Unary::Clr, r(20)), "R20 = ligne y")
        .at(
            "REMPL",
            Ins::Alu(Alu::Mov, r(20), A),
            "R22 = y / 8 + décalage",
        )
        .op(Ins::Unary(Unary::Rr, A), "")
        .op(Ins::Unary(Unary::Rr, A), "")
        .op(Ins::Unary(Unary::Rr, A), "")
        .op(Ins::Alu(Alu::And, imm(0x1F), A), "")
        .op(Ins::Alu(Alu::Add, imm(e.pattern), A), "")
        .op(Ins::Alu(Alu::Mov, A, r(22)), "")
        .op(Ins::Alu(Alu::Mov, imm(GROUPS as u8), r(21)), "40 groupes")
        .at(
            "RGRP",
            Ins::Alu(Alu::Mov, r(22), B),
            "B = couleur du groupe",
        )
        .op(Ins::Alu(Alu::And, imm(7), B), "");
    for (bit, label) in [(4u8, "RPB"), (2, "RPV"), (1, "RPR")] {
        p.op(Ins::Alu(Alu::Mov, B, A), "")
            .op(Ins::Alu(Alu::And, imm(bit), A), "")
            .op(Ins::Jump(Cond::Eq, label), "")
            .op(Ins::Alu(Alu::Mov, imm(0xFF), A), "")
            .at(label, Ins::MovpA(P_DATA), "");
    }
    p.op(Ins::Unary(Unary::Inc, r(22)), "")
        .op(Ins::Djnz(21, "RGRP"), "")
        .op(Ins::MovpImm(trailer, P_DATA), "fin de ligne : marge")
        .op(Ins::MovpImm(0, P_DATA), "")
        .op(Ins::Unary(Unary::Inc, r(20)), "")
        .op(Ins::Alu(Alu::Cmp, imm(LINES as u8), r(20)), "")
        .op(Ins::Jump(Cond::Nz, "REMPL"), "");
    vdp_reg(&mut p, 0x06, 0x88, "CM3 = >88 : mode graphique");
    p.op(
        Ins::MovdImm(Target::Label("POS"), 16),
        "R15:R16 = positions",
    )
    .op(
        Ins::MovdImm(Target::Label("RESULT"), 18),
        "R17:R18 = résultats",
    )
    .op(Ins::Alu(Alu::Mov, imm(n), r(19)), "nombre de positions")
    .at("DESS", Ins::LdaInd(16), "colonne")
    .op(Ins::Alu(Alu::Mov, A, r(23)), "");
    incd(&mut p, 15, 16, "");
    p.op(Ins::LdaInd(16), "ligne")
        .op(Ins::Alu(Alu::Mov, A, B), "");
    incd(&mut p, 15, 16, "");
    p.op(Ins::Alu(Alu::Mov, r(23), A), "")
        .op(Ins::MovdImm(Target::Label("FRAME"), 4), "R3:R4 = frame")
        .op(Ins::MovdImm(Target::Addr(PAGE), 6), "R5:R6 = S")
        .op(Ins::Call(Target::Label("EXLDRW")), "")
        .op(Ins::StaInd(18), "résultat (0 ou 1)");
    incd(&mut p, 17, 18, "");
    p.op(Ins::Djnz(19, "DESS"), "").at(
        "ARRET",
        Ins::Jump(Cond::Always, "ARRET"),
        "fin : boucle sans fin",
    );
    draw_routine(&mut p);
    let pos: Vec<u8> = e.positions.iter().flat_map(|&(c, y)| [c, y]).collect();
    p.at("POS", Ins::Bytes(pos), "(colonne, ligne)")
        .at(
            "RESULT",
            Ins::Bytes(vec![0xFF; usize::from(n)]),
            "résultats",
        )
        .at("FRAME", Ins::Bytes(frame.to_vec()), "frame exl100-bitmap");
    Ok(p)
}

/// Octets du programme d'exemple, chargés en [`ORG`].
///
/// # Erreurs
/// Voir [`example_program`] ; programme qui dépasse la RAM libre (`>C500`
/// à `>C7FF`, 768 octets).
///
/// ```
/// use sprite_formats::asm::exl100::{example_binary, Example};
/// let frame = [1, 1, 0, 8, 0x00, 0xFF, 0x00, 0x00]; // 8 points bleus
/// let e = Example { border: 0, pattern: 0, positions: &[(3, 10)] };
/// let bin = example_binary(&e, &frame).unwrap();
/// assert_eq!(bin[0], 0x06); // DINT
/// assert!(bin.ends_with(&frame));
/// ```
pub fn example_binary(e: &Example<'_>, frame: &[u8]) -> Result<Vec<u8>, AsmError> {
    let bin = example_program(e, frame)?.assemble()?;
    let room = usize::from(END - ORG);
    if bin.len() > room {
        return Err(AsmError(format!(
            "programme de {} octets : {room} au plus de >C500 à >C7FF",
            bin.len()
        )));
    }
    Ok(bin)
}

/// Taille maximale d'une frame `exl100-bitmap` pour que le programme
/// d'exemple à `positions` positions tienne en RAM.
pub fn example_room(positions: usize) -> usize {
    let probe = Example {
        border: 0,
        pattern: 0,
        positions: &[(0, 0)],
    };
    let code = example_program(&probe, &[])
        .and_then(|p| p.assemble())
        .map_or(usize::from(END - ORG), |b| b.len() - 3);
    usize::from(END - ORG).saturating_sub(code + 3 * positions)
}

/// Adresse de la table `RESULT` du programme d'exemple.
///
/// # Erreurs
/// Voir [`example_program`].
pub fn example_result_address(e: &Example<'_>, frame: &[u8]) -> Result<u16, AsmError> {
    example_program(e, frame)?
        .address_of("RESULT")
        .ok_or_else(|| AsmError("étiquette RESULT absente".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routine_fits_and_assembles() {
        let mut p = Program::new(ORG);
        draw_routine(&mut p);
        let code = p.assemble().unwrap();
        assert!(code.len() < 200, "{} octets", code.len());
        assert_eq!(code[0], 0x0E);
        assert_eq!(*code.last().unwrap(), 0x0A);
        // La séquence de lecture-modification-écriture de la ROM.
        let lvdp = code.windows(2).position(|w| w == [0xD7, 0x28]).unwrap();
        assert_eq!(&code[lvdp + 2..lvdp + 4], [0x13, 0x0E]); // AND R14,A
    }

    #[test]
    fn example_room_and_limits() {
        let room = example_room(4);
        assert!(room > 300 && room < 600, "{room}");
        let e = Example {
            border: 1,
            pattern: 2,
            positions: &[(0, 0), (1, 1), (2, 2), (3, 3)],
        };
        let fits = vec![0u8; room];
        assert_eq!(example_binary(&e, &fits).unwrap().len(), 768);
        assert!(example_binary(&e, &vec![0u8; room + 1]).is_err());
        assert!(
            example_program(
                &Example {
                    positions: &[],
                    ..e.clone()
                },
                &[]
            )
            .is_err()
        );
        let res = example_result_address(&e, &fits).unwrap();
        assert_eq!(usize::from(res - ORG) + 4 + room, 768);
    }

    #[test]
    fn source_and_listing_cover_every_instruction() {
        let e = Example {
            border: 0,
            pattern: 0,
            positions: &[(3, 10)],
        };
        let p = example_program(&e, &[1, 1, 0, 8, 0, 0, 0, 0]).unwrap();
        let src = p.source().unwrap();
        assert!(src.contains("EXLDRW PUSH ST"));
        assert!(src.contains("BYTE >D7,>28"));
        let listing = p.mame_listing().unwrap();
        assert!(listing.iter().any(|(_, t)| t == "SWAP R40"));
        assert_eq!(listing[0], (0xC500, "DINT".to_owned()));
    }
}
