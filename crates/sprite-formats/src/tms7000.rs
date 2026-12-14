//! Mini-assembleur TMS7000 (Texas Instruments) pour les programmes
//! générés pour l'Exelvision EXL 100.
//!
//! Aucun assembleur TMS7000 n'est disponible sur le poste de
//! développement (vasm n'a pas de module TMS7000 ; le *Macro Assembler AS*
//! d'Alfred Arnold en a un mais n'est pas installé) : les quelques
//! instructions employées par les routines générées sont donc encodées
//! ici, à partir d'**un seul programme symbolique** qui produit à la fois
//! les octets et la source.
//!
//! - **Encodage** : table des codes opération de la famille TMS7000
//!   (*TMS 7000 Family Data Manual*, Texas Instruments, 1986, tableau des
//!   instructions ; identique à la table du désassembleur de MAME 0.264,
//!   `src/devices/cpu/tms7000/7000dasm.cpp`). Codes regroupés par mode
//!   d'adressage : le quartet haut donne la forme (`B,A` = `>6x`, `Rn,A` =
//!   `>1x`, `Rn,B` = `>3x`, `Rn,Rd` = `>4x`, `%n,A` = `>2x`, `%n,B` = `>5x`,
//!   `%n,Rd` = `>7x` ; opérations à un opérande : `A` = `>Bx`, `B` = `>Cx`,
//!   `Rn` = `>Dx`), le quartet bas l'opération. Opérandes dans l'ordre de la
//!   source (source puis destination), adresses de 16 bits **poids fort
//!   d'abord**, sauts relatifs signés sur un octet comptés depuis
//!   l'instruction suivante.
//! - **Source** ([`Program::source`]) : syntaxe Texas Instruments, celle
//!   de la fiche et de l'assembleur Exelmax (`%` immédiat, `>` hexadécimal,
//!   `*` indirect, `@` direct, étiquettes de 6 caractères au plus,
//!   commentaires après `;`, `AORG`, `BYTE`, `END`). Elle n'a été assemblée
//!   par **aucun** assembleur : les octets de référence sont ceux de
//!   [`Program::assemble`].
//! - **Contrôle** ([`Program::mame_listing`]) : le même programme rendu
//!   comme le désassembleur de MAME ; `sprite-verify exl100` fait
//!   désassembler par MAME (`dasm`) le code chargé et compare ligne à ligne
//!   — décodeur indépendant de cet encodeur.
//!
//! Instruction propre à l'EXL 100 : `LVDP` (code `>D7 >28`, à la place de
//! `SWAP R40` du TMS7000 standard), lecture d'un octet de VRAM dans `A`
//! (équivaut à `MOVP P40,A` puis `MOVP P36,A` ; MAME 0.264,
//! `tms7020_exl_device::lvdp`). La source l'écrit `BYTE >D7,>28` pour ne
//! dépendre d'aucun mnémonique d'assembleur.

use std::collections::HashMap;
use std::fmt::Write as _;

/// Opérande d'une instruction à deux opérandes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opd {
    /// Accumulateur `A` (registre `R0`).
    A,
    /// Registre `B` (`R1`).
    B,
    /// Registre `Rn` du fichier de registres (2 à 127).
    R(u8),
    /// Valeur immédiate `%n`.
    Imm(u8),
}

/// Opération arithmétique ou logique à deux opérandes (quartet bas du
/// code).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alu {
    /// `MOV` (copie).
    Mov,
    /// `AND`.
    And,
    /// `OR`.
    Or,
    /// `XOR`.
    Xor,
    /// `ADD`.
    Add,
    /// `ADC` (avec retenue).
    Adc,
    /// `SUB`.
    Sub,
    /// `SBB` (avec emprunt).
    Sbb,
    /// `MPY` (produit de 16 bits dans `A:B`).
    Mpy,
    /// `CMP` (destination − source, drapeaux seulement).
    Cmp,
}

impl Alu {
    fn nibble(self) -> u8 {
        match self {
            Alu::Mov => 0x2,
            Alu::And => 0x3,
            Alu::Or => 0x4,
            Alu::Xor => 0x5,
            Alu::Add => 0x8,
            Alu::Adc => 0x9,
            Alu::Sub => 0xA,
            Alu::Sbb => 0xB,
            Alu::Mpy => 0xC,
            Alu::Cmp => 0xD,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Alu::Mov => "MOV",
            Alu::And => "AND",
            Alu::Or => "OR",
            Alu::Xor => "XOR",
            Alu::Add => "ADD",
            Alu::Adc => "ADC",
            Alu::Sub => "SUB",
            Alu::Sbb => "SBB",
            Alu::Mpy => "MPY",
            Alu::Cmp => "CMP",
        }
    }
}

/// Opération à un opérande (`A`, `B` ou `Rn`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unary {
    /// `DEC`.
    Dec,
    /// `INC`.
    Inc,
    /// `CLR`.
    Clr,
    /// `RR` (rotation à droite, bit 0 dans le bit 7 et dans `C`).
    Rr,
    /// `PUSH` (empile ; la pile est dans le fichier de registres).
    Push,
    /// `POP` (dépile).
    Pop,
}

impl Unary {
    fn nibble(self) -> u8 {
        match self {
            Unary::Dec => 0x2,
            Unary::Inc => 0x3,
            Unary::Clr => 0x5,
            Unary::Rr => 0xC,
            Unary::Push => 0x8,
            Unary::Pop => 0x9,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Unary::Dec => "DEC",
            Unary::Inc => "INC",
            Unary::Clr => "CLR",
            Unary::Rr => "RR",
            Unary::Push => "PUSH",
            Unary::Pop => "POP",
        }
    }
}

/// Condition d'un saut relatif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    /// `JMP` (toujours).
    Always,
    /// `JEQ` (`Z` = 1).
    Eq,
    /// `JNZ` (`Z` = 0).
    Nz,
    /// `JHS` (`C` = 1 : supérieur ou égal, sans signe).
    Hs,
    /// `JL` (`C` = 0 : inférieur, sans signe).
    L,
}

impl Cond {
    fn opcode(self) -> u8 {
        match self {
            Cond::Always => 0xE0,
            Cond::Eq => 0xE2,
            Cond::Nz => 0xE6,
            Cond::Hs => 0xE3,
            Cond::L => 0xE7,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Cond::Always => "JMP",
            Cond::Eq => "JEQ",
            Cond::Nz => "JNZ",
            Cond::Hs => "JHS",
            Cond::L => "JL",
        }
    }
}

/// Adresse de 16 bits : étiquette du programme ou valeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Étiquette définie dans le programme.
    Label(&'static str),
    /// Étiquette plus un décalage (source : `ÉTIQ+n`).
    LabelPlus(&'static str, u16),
    /// Adresse absolue.
    Addr(u16),
}

/// Instruction (ou donnée) du mini-assembleur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ins {
    /// Instruction sans opérande (`DINT`, `EINT`, `PUSH ST`, `POP ST`,
    /// `RETS`, `CLRC`, `SETC`, `DECD B`…) : mnémonique et code.
    Implied(&'static str, u8),
    /// `MOVP %n,Pp`.
    MovpImm(u8, u8),
    /// `MOVP A,Pp`.
    MovpA(u8),
    /// `MOVP B,Pp`.
    MovpB(u8),
    /// `MOVP Pp,B`.
    MovpToB(u8),
    /// `LVDP` de l'EXL 100 (`>D7 >28`) : `A` = octet de VRAM.
    Lvdp,
    /// Opération à deux opérandes : opération, source, destination.
    Alu(Alu, Opd, Opd),
    /// Opération à un opérande.
    Unary(Unary, Opd),
    /// `MOVD %nnnn,Rd` (valeur de 16 bits dans `Rd−1:Rd`).
    MovdImm(Target, u8),
    /// `MOVD Rs,Rd` (paire `Rs−1:Rs` dans `Rd−1:Rd`).
    MovdReg(u8, u8),
    /// `LDA *Rn` : `A` = octet à l'adresse `Rn−1:Rn`.
    LdaInd(u8),
    /// `LDA @adresse`.
    LdaDir(Target),
    /// `STA *Rn` : octet à l'adresse `Rn−1:Rn` = `A`.
    StaInd(u8),
    /// `STA @adresse` : octet à l'adresse = `A`.
    StaDir(Target),
    /// Saut relatif conditionnel vers une étiquette.
    Jump(Cond, &'static str),
    /// `DJNZ Rn,étiquette` (décrémente et saute si non nul).
    Djnz(u8, &'static str),
    /// `BTJZ %masque,Rn,étiquette` (saute si un bit du masque est à 0).
    Btjz(u8, u8, &'static str),
    /// `CALL @adresse`.
    Call(Target),
    /// Octets de données (`BYTE`).
    Bytes(Vec<u8>),
}

/// Ligne d'un programme : étiquette éventuelle, instruction, commentaire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Étiquette (6 caractères au plus, majuscules).
    pub label: Option<&'static str>,
    /// Instruction ou données.
    pub ins: Ins,
    /// Commentaire (sans le `;`), éventuellement vide.
    pub comment: String,
}

/// Erreur d'assemblage : étiquette inconnue ou en double, saut hors de
/// portée (−128 à +127), registre hors de 2 à 127.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsmError(pub String);

impl std::fmt::Display for AsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AsmError {}

/// Programme TMS7000 placé à l'adresse `org`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// Adresse de chargement.
    pub org: u16,
    /// Commentaires d'en-tête de la source (sans le `;`).
    pub header: Vec<String>,
    /// Lignes, dans l'ordre.
    pub lines: Vec<Line>,
}

fn reg(o: Opd) -> Option<u8> {
    match o {
        Opd::R(n) => Some(n),
        _ => None,
    }
}

impl Ins {
    /// Longueur de l'instruction en octets.
    pub fn len(&self) -> usize {
        match self {
            Ins::Implied(..) | Ins::Unary(_, Opd::A | Opd::B) => 1,
            Ins::Alu(_, Opd::B, Opd::A) | Ins::Alu(Alu::Mov, Opd::A, Opd::B) => 1,
            Ins::MovpA(_) | Ins::MovpB(_) | Ins::MovpToB(_) | Ins::Lvdp => 2,
            Ins::LdaInd(_) | Ins::StaInd(_) => 2,
            Ins::Unary(..) | Ins::Jump(..) => 2,
            Ins::Alu(_, s, d) => {
                1 + usize::from(matches!(s, Opd::R(_) | Opd::Imm(_)))
                    + usize::from(matches!(d, Opd::R(_)))
            }
            Ins::MovpImm(..)
            | Ins::MovdReg(..)
            | Ins::LdaDir(_)
            | Ins::StaDir(_)
            | Ins::Call(_) => 3,
            Ins::Djnz(..) => 3,
            Ins::MovdImm(..) | Ins::Btjz(..) => 4,
            Ins::Bytes(b) => b.len(),
        }
    }

    /// Vrai pour une ligne de données vide.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Code et octets d'opérande (sans les sauts ni les adresses).
    fn encode(
        &self,
        pc: u16,
        labels: &HashMap<&'static str, u16>,
        out: &mut Vec<u8>,
    ) -> Result<(), AsmError> {
        let addr = |t: &Target| -> Result<u16, AsmError> {
            match t {
                Target::Addr(a) => Ok(*a),
                Target::Label(l) => labels
                    .get(l)
                    .copied()
                    .ok_or_else(|| AsmError(format!("étiquette inconnue : {l}"))),
                Target::LabelPlus(l, n) => labels
                    .get(l)
                    .map(|a| a.wrapping_add(*n))
                    .ok_or_else(|| AsmError(format!("étiquette inconnue : {l}"))),
            }
        };
        let rel = |l: &str, next: u16| -> Result<u8, AsmError> {
            let to = *labels
                .get(l)
                .ok_or_else(|| AsmError(format!("étiquette inconnue : {l}")))?;
            let d = i32::from(to) - i32::from(next);
            i8::try_from(d)
                .map(|d| d as u8)
                .map_err(|_| AsmError(format!("saut vers {l} hors de portée ({d} octets)")))
        };
        let next = pc.wrapping_add(self.len() as u16);
        match self {
            Ins::Implied(_, op) => out.push(*op),
            Ins::MovpImm(n, p) => out.extend([0xA2, *n, *p]),
            Ins::MovpA(p) => out.extend([0x82, *p]),
            Ins::MovpB(p) => out.extend([0x92, *p]),
            Ins::MovpToB(p) => out.extend([0x91, *p]),
            Ins::Lvdp => out.extend([0xD7, 0x28]),
            Ins::Alu(op, s, d) => {
                let n = op.nibble();
                match (op, s, d) {
                    (Alu::Mov, Opd::A, Opd::B) => out.push(0xC0),
                    (Alu::Mov, Opd::A, Opd::R(r)) => out.extend([0xD0, *r]),
                    (Alu::Mov, Opd::B, Opd::R(r)) => out.extend([0xD1, *r]),
                    (_, Opd::B, Opd::A) => out.push(0x60 | n),
                    (_, Opd::R(r), Opd::A) => out.extend([0x10 | n, *r]),
                    (_, Opd::R(r), Opd::B) => out.extend([0x30 | n, *r]),
                    (_, Opd::R(r), Opd::R(q)) => out.extend([0x40 | n, *r, *q]),
                    (_, Opd::Imm(v), Opd::A) => out.extend([0x20 | n, *v]),
                    (_, Opd::Imm(v), Opd::B) => out.extend([0x50 | n, *v]),
                    (_, Opd::Imm(v), Opd::R(q)) => out.extend([0x70 | n, *v, *q]),
                    _ => {
                        return Err(AsmError(format!(
                            "forme impossible : {} {s:?},{d:?}",
                            op.name()
                        )));
                    }
                }
            }
            Ins::Unary(op, o) => match o {
                Opd::A => out.push(0xB0 | op.nibble()),
                Opd::B => out.push(0xC0 | op.nibble()),
                Opd::R(r) => out.extend([0xD0 | op.nibble(), *r]),
                Opd::Imm(_) => {
                    return Err(AsmError(format!("{} sur une valeur immédiate", op.name())));
                }
            },
            Ins::MovdImm(t, r) => {
                let [h, l] = addr(t)?.to_be_bytes();
                out.extend([0x88, h, l, *r]);
            }
            Ins::MovdReg(s, d) => out.extend([0x98, *s, *d]),
            Ins::LdaInd(r) => out.extend([0x9A, *r]),
            Ins::StaInd(r) => out.extend([0x9B, *r]),
            Ins::LdaDir(t) => {
                let [h, l] = addr(t)?.to_be_bytes();
                out.extend([0x8A, h, l]);
            }
            Ins::StaDir(t) => {
                let [h, l] = addr(t)?.to_be_bytes();
                out.extend([0x8B, h, l]);
            }
            Ins::Jump(c, l) => out.extend([c.opcode(), rel(l, next)?]),
            Ins::Djnz(r, l) => out.extend([0xDA, *r, rel(l, next)?]),
            Ins::Btjz(m, r, l) => out.extend([0x77, *m, *r, rel(l, next)?]),
            Ins::Call(t) => {
                let [h, l] = addr(t)?.to_be_bytes();
                out.extend([0x8E, h, l]);
            }
            Ins::Bytes(b) => out.extend_from_slice(b),
        }
        Ok(())
    }

    fn check_regs(&self) -> Result<(), AsmError> {
        // Registres : R0 (= A) à R127 (fichier interne de 128 octets) ;
        // une paire `Rn−1:Rn` (MOVD, LDA *Rn) exige n ≥ 1.
        let (single, pairs): (Vec<u8>, Vec<u8>) = match self {
            Ins::Alu(_, s, d) => ([reg(*s), reg(*d)].into_iter().flatten().collect(), vec![]),
            Ins::Unary(_, o) => (reg(*o).into_iter().collect(), vec![]),
            Ins::Djnz(r, _) | Ins::Btjz(_, r, _) => (vec![*r], vec![]),
            Ins::MovdImm(_, r) | Ins::LdaInd(r) | Ins::StaInd(r) => (vec![], vec![*r]),
            Ins::MovdReg(s, d) => (vec![], vec![*s, *d]),
            _ => (vec![], vec![]),
        };
        if let Some(r) = single.iter().find(|&&r| r > 127) {
            return Err(AsmError(format!("registre R{r} : R0 à R127")));
        }
        match pairs.iter().find(|&&r| !(1..=127).contains(&r)) {
            Some(r) => Err(AsmError(format!(
                "paire de registres R{r} : R1 à R127 (la paire est Rn−1:Rn)"
            ))),
            None => Ok(()),
        }
    }
}

fn opd_text(o: Opd, mame: bool) -> String {
    match o {
        Opd::A => "A".into(),
        Opd::B => "B".into(),
        Opd::R(n) => format!("R{n}"),
        Opd::Imm(v) if mame => format!("%>{v:X}"),
        Opd::Imm(v) => format!("%>{v:02X}"),
    }
}

impl Program {
    /// Programme vide à l'adresse `org`.
    pub fn new(org: u16) -> Self {
        Self {
            org,
            header: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// Ajoute une instruction sans étiquette.
    pub fn op(&mut self, ins: Ins, comment: &str) -> &mut Self {
        self.lines.push(Line {
            label: None,
            ins,
            comment: comment.into(),
        });
        self
    }

    /// Ajoute une instruction étiquetée.
    pub fn at(&mut self, label: &'static str, ins: Ins, comment: &str) -> &mut Self {
        self.lines.push(Line {
            label: Some(label),
            ins,
            comment: comment.into(),
        });
        self
    }

    /// Adresse de chaque étiquette.
    ///
    /// # Erreurs
    /// Étiquette en double, de plus de 6 caractères ou programme au-delà de
    /// `>FFFF`.
    pub fn labels(&self) -> Result<HashMap<&'static str, u16>, AsmError> {
        let mut out = HashMap::new();
        let mut pc = u32::from(self.org);
        for l in &self.lines {
            if let Some(name) = l.label {
                if name.len() > 6 {
                    return Err(AsmError(format!("étiquette {name} : 6 caractères au plus")));
                }
                if out.insert(name, pc as u16).is_some() {
                    return Err(AsmError(format!("étiquette {name} définie deux fois")));
                }
            }
            pc += l.ins.len() as u32;
            if pc > 0x1_0000 {
                return Err(AsmError("programme au-delà de >FFFF".into()));
            }
        }
        Ok(out)
    }

    /// Octets du programme, chargés en [`Program::org`].
    ///
    /// # Erreurs
    /// Voir [`AsmError`].
    ///
    /// ```
    /// use sprite_formats::tms7000::{Alu, Cond, Ins, Opd, Program};
    /// let mut p = Program::new(0xC500);
    /// p.at("BOUCLE", Ins::Alu(Alu::Add, Opd::Imm(3), Opd::R(5)), "")
    ///     .op(Ins::Alu(Alu::Adc, Opd::Imm(0), Opd::R(4)), "")
    ///     .op(Ins::Jump(Cond::Always, "BOUCLE"), "");
    /// assert_eq!(p.assemble().unwrap(), [0x78, 0x03, 0x05, 0x79, 0x00, 0x04, 0xE0, 0xF8]);
    /// ```
    pub fn assemble(&self) -> Result<Vec<u8>, AsmError> {
        let labels = self.labels()?;
        let mut out = Vec::new();
        let mut pc = self.org;
        for l in &self.lines {
            l.ins.check_regs()?;
            let before = out.len();
            l.ins.encode(pc, &labels, &mut out)?;
            debug_assert_eq!(out.len() - before, l.ins.len());
            pc = pc.wrapping_add(l.ins.len() as u16);
        }
        Ok(out)
    }

    fn text(&self, ins: &Ins, mame: bool, pc: u16, labels: &HashMap<&'static str, u16>) -> String {
        let target = |t: &Target| match t {
            Target::Label(l) if mame => format!("${:04X}", labels.get(l).copied().unwrap_or(0)),
            Target::Label(l) => (*l).to_owned(),
            Target::LabelPlus(l, n) if mame => format!(
                "${:04X}",
                labels.get(l).copied().unwrap_or(0).wrapping_add(*n)
            ),
            Target::LabelPlus(l, n) => format!("{l}+{n}"),
            Target::Addr(a) if mame => format!("${a:04X}"),
            Target::Addr(a) => format!(">{a:04X}"),
        };
        let jump = |l: &'static str| {
            if mame {
                format!("${:04X}", labels.get(l).copied().unwrap_or(0))
            } else {
                l.to_owned()
            }
        };
        let _ = pc;
        match ins {
            Ins::Implied(m, _) => (*m).to_owned(),
            Ins::MovpImm(n, p) => format!("MOVP %>{n:02X},P{p}"),
            Ins::MovpA(p) => format!("MOVP A,P{p}"),
            Ins::MovpB(p) => format!("MOVP B,P{p}"),
            Ins::MovpToB(p) => format!("MOVP P{p},B"),
            Ins::Lvdp if mame => "SWAP R40".into(),
            Ins::Lvdp => "BYTE >D7,>28".into(),
            Ins::Alu(op, s, d) => format!(
                "{} {},{}",
                op.name(),
                opd_text(*s, mame),
                opd_text(*d, mame)
            ),
            Ins::Unary(op, o) => format!("{} {}", op.name(), opd_text(*o, mame)),
            Ins::MovdImm(t, r) if mame => format!("MOVD %>{},R{r}", &target(t)[1..]),
            Ins::MovdImm(t, r) => format!("MOVD %{},R{r}", target(t)),
            Ins::MovdReg(s, d) => format!("MOVD R{s},R{d}"),
            Ins::LdaInd(r) => format!("LDA *R{r}"),
            Ins::StaInd(r) => format!("STA *R{r}"),
            Ins::LdaDir(t) if mame => format!("LDA @>{}", &target(t)[1..]),
            Ins::LdaDir(t) => format!("LDA @{}", target(t)),
            Ins::StaDir(t) if mame => format!("STA @>{}", &target(t)[1..]),
            Ins::StaDir(t) => format!("STA @{}", target(t)),
            Ins::Jump(c, l) => format!("{} {}", c.name(), jump(l)),
            Ins::Djnz(r, l) => format!("DJNZ R{r},{}", jump(l)),
            Ins::Btjz(m, r, l) if mame => format!("BTJZ %>{m:X},R{r},{}", jump(l)),
            Ins::Btjz(m, r, l) => format!("BTJZ %>{m:02X},R{r},{}", jump(l)),
            Ins::Call(t) => format!(
                "CALL {}",
                if mame {
                    target(t)
                } else {
                    format!("@{}", target(t))
                }
            ),
            Ins::Bytes(b) => {
                let v: Vec<String> = b.iter().map(|x| format!(">{x:02X}")).collect();
                format!("BYTE {}", v.join(","))
            }
        }
    }

    /// Source en syntaxe Texas Instruments / Exelmax (voir le module) :
    /// en-tête en commentaires, `AORG`, une instruction par ligne (étiquette
    /// en colonne 1), `END`.
    ///
    /// # Erreurs
    /// Voir [`Program::labels`].
    pub fn source(&self) -> Result<String, AsmError> {
        let labels = self.labels()?;
        let mut out = String::new();
        // Écriture dans une String : ne peut pas échouer.
        for h in &self.header {
            let _ = writeln!(out, "; {h}");
        }
        let _ = writeln!(out, "       AORG >{:04X}", self.org);
        let mut pc = self.org;
        for l in &self.lines {
            let body = self.text(&l.ins, false, pc, &labels);
            let head = format!("{:<6} {body}", l.label.unwrap_or(""));
            if l.comment.is_empty() {
                let _ = writeln!(out, "{}", head.trim_end());
            } else {
                let _ = writeln!(out, "{head:<30} ; {}", l.comment);
            }
            pc = pc.wrapping_add(l.ins.len() as u16);
        }
        out.push_str("       END\n");
        Ok(out)
    }

    /// Listage « adresse, texte » tel que l'écrit le désassembleur de MAME
    /// 0.264 (`dasm`), pour les seules instructions (les lignes `BYTE`
    /// sont omises).
    ///
    /// # Erreurs
    /// Voir [`Program::labels`].
    pub fn mame_listing(&self) -> Result<Vec<(u16, String)>, AsmError> {
        let labels = self.labels()?;
        let mut out = Vec::new();
        let mut pc = self.org;
        for l in &self.lines {
            if !matches!(l.ins, Ins::Bytes(_)) {
                out.push((pc, self.text(&l.ins, true, pc, &labels)));
            }
            pc = pc.wrapping_add(l.ins.len() as u16);
        }
        Ok(out)
    }

    /// Adresse d'une étiquette.
    pub fn address_of(&self, label: &str) -> Option<u16> {
        self.labels().ok()?.get(label).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes de référence : table du *TMS 7000 Family Data Manual* (1986),
    /// identique à celle de `7000dasm.cpp` (MAME 0.264), et octets relevés
    /// dans la ROM interne de l'EXL 100 désassemblée par MAME.
    #[test]
    fn encodings_match_the_reference_table() {
        let cases: Vec<(Ins, Vec<u8>, &str)> = vec![
            (Ins::Implied("DINT", 0x06), vec![0x06], "DINT"),
            (Ins::Implied("PUSH ST", 0x0E), vec![0x0E], "PUSH ST"),
            (Ins::Implied("POP ST", 0x08), vec![0x08], "POP ST"),
            (Ins::Implied("RETS", 0x0A), vec![0x0A], "RETS"),
            (Ins::Implied("DECD B", 0xCB), vec![0xCB], "DECD B"),
            (
                Ins::MovpImm(0x01, 45),
                vec![0xA2, 0x01, 0x2D],
                "MOVP %>01,P45",
            ),
            (Ins::MovpB(45), vec![0x92, 0x2D], "MOVP B,P45"),
            (Ins::MovpA(46), vec![0x82, 0x2E], "MOVP A,P46"),
            (Ins::MovpToB(40), vec![0x91, 0x28], "MOVP P40,B"),
            (Ins::Lvdp, vec![0xD7, 0x28], "SWAP R40"),
            (
                Ins::Alu(Alu::Cmp, Opd::Imm(0), Opd::R(14)),
                vec![0x7D, 0x00, 0x0E],
                "CMP %>0,R14",
            ),
            (
                Ins::Alu(Alu::Add, Opd::R(1), Opd::R(14)),
                vec![0x48, 0x01, 0x0E],
                "ADD R1,R14",
            ),
            (
                Ins::Alu(Alu::Adc, Opd::Imm(0), Opd::R(25)),
                vec![0x79, 0x00, 0x19],
                "ADC %>0,R25",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::R(20), Opd::R(19)),
                vec![0x42, 0x14, 0x13],
                "MOV R20,R19",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::A, Opd::R(28)),
                vec![0xD0, 0x1C],
                "MOV A,R28",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::B, Opd::R(28)),
                vec![0xD1, 0x1C],
                "MOV B,R28",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::R(24), Opd::A),
                vec![0x12, 0x18],
                "MOV R24,A",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::R(20), Opd::B),
                vec![0x32, 0x14],
                "MOV R20,B",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::Imm(4), Opd::B),
                vec![0x52, 0x04],
                "MOV %>4,B",
            ),
            (
                Ins::Alu(Alu::Mov, Opd::Imm(2), Opd::R(14)),
                vec![0x72, 0x02, 0x0E],
                "MOV %>2,R14",
            ),
            (
                Ins::Alu(Alu::Mpy, Opd::Imm(0x7A), Opd::B),
                vec![0x5C, 0x7A],
                "MPY %>7A,B",
            ),
            (
                Ins::Alu(Alu::Or, Opd::R(27), Opd::A),
                vec![0x14, 0x1B],
                "OR R27,A",
            ),
            (
                Ins::Alu(Alu::And, Opd::Imm(7), Opd::B),
                vec![0x53, 0x07],
                "AND %>7,B",
            ),
            (
                Ins::Alu(Alu::Or, Opd::R(0), Opd::B),
                vec![0x34, 0x00],
                "OR R0,B",
            ),
            (
                Ins::Unary(Unary::Inc, Opd::R(26)),
                vec![0xD3, 0x1A],
                "INC R26",
            ),
            (
                Ins::Unary(Unary::Clr, Opd::R(2)),
                vec![0xD5, 0x02],
                "CLR R2",
            ),
            (Ins::Unary(Unary::Rr, Opd::A), vec![0xBC], "RR A"),
            (
                Ins::MovdImm(Target::Addr(0x0F00), 14),
                vec![0x88, 0x0F, 0x00, 0x0E],
                "MOVD %>0F00,R14",
            ),
            (Ins::MovdReg(14, 1), vec![0x98, 0x0E, 0x01], "MOVD R14,R1"),
            (Ins::LdaInd(26), vec![0x9A, 0x1A], "LDA *R26"),
            (Ins::StaInd(26), vec![0x9B, 0x1A], "STA *R26"),
            (
                Ins::Unary(Unary::Push, Opd::R(3)),
                vec![0xD8, 0x03],
                "PUSH R3",
            ),
            (
                Ins::Unary(Unary::Pop, Opd::R(3)),
                vec![0xD9, 0x03],
                "POP R3",
            ),
            (Ins::Unary(Unary::Clr, Opd::A), vec![0xB5], "CLR A"),
            (Ins::Alu(Alu::Mov, Opd::B, Opd::A), vec![0x62], "MOV B,A"),
            (Ins::Alu(Alu::Mov, Opd::A, Opd::B), vec![0xC0], "MOV A,B"),
            (
                Ins::Alu(Alu::Mov, Opd::Imm(1), Opd::A),
                vec![0x22, 0x01],
                "MOV %>1,A",
            ),
            (
                Ins::Alu(Alu::Cmp, Opd::Imm(0x29), Opd::A),
                vec![0x2D, 0x29],
                "CMP %>29,A",
            ),
            (
                Ins::LdaDir(Target::Addr(0xC002)),
                vec![0x8A, 0xC0, 0x02],
                "LDA @>C002",
            ),
            (
                Ins::StaDir(Target::Addr(0xC5F3)),
                vec![0x8B, 0xC5, 0xF3],
                "STA @>C5F3",
            ),
            (
                Ins::Call(Target::Addr(0xF932)),
                vec![0x8E, 0xF9, 0x32],
                "CALL $F932",
            ),
        ];
        for (ins, bytes, mame) in cases {
            let mut p = Program::new(0xC500);
            p.op(ins.clone(), "");
            assert_eq!(p.assemble().unwrap(), bytes, "{ins:?}");
            assert_eq!(p.mame_listing().unwrap()[0].1, mame, "{ins:?}");
        }
    }

    #[test]
    fn relative_jumps_count_from_the_next_instruction() {
        // ROM interne : F94F: E2 1C  JEQ $F96D ; F955: 77 02 0E 0E  BTJZ.
        let mut p = Program::new(0xF94F);
        p.op(Ins::Jump(Cond::Eq, "FIN"), "")
            .op(Ins::Bytes(vec![0; 0x1C]), "")
            .at("FIN", Ins::Implied("RETS", 0x0A), "");
        assert_eq!(&p.assemble().unwrap()[..2], [0xE2, 0x1C]);
        let mut q = Program::new(0xF955);
        q.op(Ins::Btjz(2, 14, "SUITE"), "")
            .op(Ins::Bytes(vec![0; 0x0E]), "")
            .at("SUITE", Ins::Implied("RETS", 0x0A), "");
        assert_eq!(&q.assemble().unwrap()[..4], [0x77, 0x02, 0x0E, 0x0E]);
        assert_eq!(q.mame_listing().unwrap()[0].1, "BTJZ %>2,R14,$F967");
        let mut d = Program::new(0x1000);
        d.at("B", Ins::Djnz(14, "B"), "");
        assert_eq!(d.assemble().unwrap(), [0xDA, 0x0E, 0xFD]);
    }

    #[test]
    fn errors_are_reported() {
        let mut p = Program::new(0);
        p.op(Ins::Jump(Cond::Always, "NULLE"), "");
        assert!(p.assemble().is_err());
        let mut q = Program::new(0);
        q.at("LOIN", Ins::Implied("NOP", 0), "")
            .op(Ins::Bytes(vec![0; 200]), "")
            .op(Ins::Jump(Cond::Always, "LOIN"), "");
        assert!(q.assemble().is_err());
        let mut r = Program::new(0);
        r.op(Ins::LdaInd(0), "");
        assert!(r.assemble().is_err());
        let mut s = Program::new(0);
        s.at("TROPLONG", Ins::Implied("NOP", 0), "");
        assert!(s.assemble().is_err());
    }

    #[test]
    fn source_uses_ti_syntax() {
        let mut p = Program::new(0xC500);
        p.at(
            "DEBUT",
            Ins::Implied("DINT", 0x06),
            "interruptions masquées",
        )
        .op(Ins::Lvdp, "LVDP")
        .op(Ins::Jump(Cond::Always, "DEBUT"), "");
        let s = p.source().unwrap();
        assert!(s.starts_with("       AORG >C500\n"));
        assert!(s.contains("DEBUT  DINT"));
        assert!(s.contains("BYTE >D7,>28"));
        assert!(s.contains("       JMP DEBUT\n"));
        assert!(s.ends_with("       END\n"));
    }
}
