//! Atari 600XL et 800XL : programme **Atari BASIC** qui charge un bloc de
//! code machine sous `RAMTOP` et affiche les sprites par `USR`
//! (`atari-basic`, ADR-087).
//!
//! ## Ce que la machine offre
//!
//! Faits mesurés dans MAME 0.264 (pilotes `a800xl` et `a600xl`, BASIC
//! révision B intégré, ROM de l'utilisateur) par les sondes de
//! `sprite-verify atari-basic` (section `[atari-basic]` de
//! `docs/hardware/verification.md`) :
//!
//! - sans DOS, `MEMLO` = `LOMEM` = `$0700` ; le BASIC garde 256 octets de
//!   tampon de tokenisation, son programme commence en `VNTP` = `$0800` ;
//! - `RAMSIZ` (740, `$2E4`) vaut `$A0` sur le 800XL (BASIC en `$A000`),
//!   `$40` sur le 600XL de base (16 Ko) ; `RAMTOP` (106, `$6A`) en est la
//!   copie que le programme abaisse ;
//! - `GRAPHICS n+16` place la liste d'affichage en `RAMTOP × 256 −
//!   $1068` (GRAPHICS 7) ou `− $1FCA` (GRAPHICS 8 et 15) et l'écran juste
//!   au-dessus, 40 octets par ligne, lignes **consécutives** (adresse dans
//!   `SAVMSC`) ; en GRAPHICS 8 et 15, la liste recharge l'adresse
//!   (`LMS`) à la ligne 94 en supposant `RAMTOP` multiple de 16 pages : avec
//!   `RAMTOP` = `$98` ou `$9C`, des lignes d'écran franchissent une
//!   frontière de 4 Ko (lignes 42 et 145, 17 et 119) ; en GRAPHICS 7 aussi
//!   (ligne 48 avec `$98`). Le programme abaisse donc `RAMTOP` d'un
//!   **multiple de 4 Ko** ;
//! - sous l'OS XL, ni `GRAPHICS` ni le défilement du texte n'écrivent
//!   au-dessus de `RAMTOP` (zone de 2 Ko remplie puis relue après
//!   `GRAPHICS 7`, `8+16`, `15`, `0` et 70 lignes affichées) ;
//! - `USR(adresse, a1, …, an)` empile pour la routine, sur la pile du
//!   6502, chaque argument converti en entier de 16 bits (**octet fort
//!   d'abord**, `a1` en premier), puis le **nombre d'arguments** (au sommet)
//!   ; la routine doit tout dépiler (`PLA`) et rend sa valeur dans
//!   `$D4`/`$D5` ;
//! - programme en mémoire (et fichier de `SAVE`) : table des noms de
//!   variables (dernière lettre + `$80`, fin `$00`), table des valeurs (8
//!   octets par variable), lignes `[numéro sur 2 octets][longueur][longueur
//!   de l'instruction][jeton]…`, voir [`tokenize`]. `SAVE` écrit 14 octets
//!   (`LOMEM`, `VNTP`, `VNTD`, `VVTP`, `STMTAB`, `STMCUR`, `STARP`, moins
//!   `LOMEM`) puis la mémoire de `VNTP` à `STARP` (capture des appels CIO
//!   d'un `SAVE "C:"`).
//!
//! ## Technique retenue
//!
//! `POKE 106,T` (valeur **absolue** : un deuxième `RUN` donne la même
//! mémoire), `GRAPHICS`, puis lecture du bloc par `READ` et `POKE` depuis des
//! lignes `DATA` avec somme de contrôle. Le bloc commence en `T × 256`
//! (sprites logiciels) ou au-dessus de la mémoire des joueurs (`PMBASE` =
//! `T`, 2 Ko en simple ligne, 1 Ko en double ligne) :
//!
//! | Décalage | Contenu |
//! |---|---|
//! | 0 | `JMP` vers le point d'entrée : `R=USR(B,…)` avec `B` = début du bloc |
//! | 3 | page de `PMBASE` (joueurs) |
//! | 4 | bit 0 = double ligne, bit 1 = paire multicolore |
//! | ensuite | préambule, routine `atari_draw` ou `atari_pm_put` (celle des exports `atari-*-asm`), table, frames |
//!
//! Binaire du préambule et de la routine **pré-assemblé** par
//! vasm6502_oldstyle en `$2000` et relogé par une table ([`code`]) : le test
//! `blob_matches_vasm` le recompare à vasm à une autre adresse.
//!
//! ## Défaut de la révision B
//!
//! Défaut de l'Atari BASIC révision B (mesuré dans MAME 0.264 avec la ROM
//! `co60302a.rom`) : quand l'ajout d'une ligne ou la création d'une
//! variable déplace en mémoire un bloc d'une taille **multiple de 256
//! octets**, le programme est corrompu (lignes déplacées en fin de table,
//! table des variables décalée d'un octet). Cas observé : création de la
//! variable `R` alors que la table des variables (32 octets), la table des
//! instructions (476 octets), la ligne directe (3 octets) et la fin de la
//! table des noms (1 octet) faisaient 512 octets (avec 521 octets, dans un
//! autre programme : aucun défaut). Les déplacements passent par les routines
//! `EXPAND` et `CONTRACT` (Wilkinson, O'Brien et Laughton, *The Atari
//! BASIC Source Book*, 1983, source de la révision A) ; la révision C,
//! réputée corriger ce défaut, n'est pas vérifiée ici.
//!
//! Parade du programme produit : toutes ses variables sont créées par sa
//! deuxième ligne, quand la mémoire déplacée (fin de la table des noms,
//! table des variables, ligne de titre d'au plus `MAX_TEXT_LINE`
//! caractères, ligne directe) fait moins de 256 octets ; chaque ligne tapée
//! ensuite s'ajoute en fin de table et ne déplace que la ligne directe (3
//! octets). Une ligne insérée **au milieu** d'un programme tapé (correction,
//! ajout) déplace toute la suite et peut encore déclencher le défaut :
//! `LOAD` du fichier `.BAS` ne déplace rien.

use crate::error::FormatError;
use crate::native::atari8::{Bitmap, Memory};
use sprite_i18n::tr;

/// Plus grand numéro de ligne d'Atari BASIC.
pub const MAX_LINE: u32 = 32_767;

/// Longueur maximale (numéro compris) d'une ligne produite : une ligne
/// logique de l'éditeur d'écran fait 3 lignes physiques de 38 colonnes
/// (marges 2 et 39), soit 114 caractères, et l'éditeur sonne la cloche
/// dans ses 8 dernières positions ; mesuré dans MAME : à la frappe d'une
/// ligne de 109 ou 110 caractères, le 108ᵉ est perdu (ligne de 108 : rien
/// de perdu). Les lignes produites restent avant la cloche.
pub const MAX_TEXT_LINE: usize = 104;

/// `LOMEM` sans DOS (mesuré sur le 600XL et le 800XL).
pub const LOMEM: u16 = 0x0700;

/// Début du programme en mémoire (`VNTP`) : `LOMEM` + 256 octets du
/// tampon de tokenisation.
pub const VNTP: u16 = LOMEM + 0x100;

/// Marge laissée sous la liste d'affichage pour la pile du BASIC (une
/// boucle `FOR` y range 16 octets).
pub const STACK_MARGIN: usize = 64;

/// Fin de ligne ATASCII (`EOL`), qui termine chaque ligne du fichier
/// `.lst` lu par `ENTER`.
pub const EOL: u8 = 0x9B;

// ---------------------------------------------------------------------------
// Nombres et jetons
// ---------------------------------------------------------------------------

/// Nombre d'Atari BASIC sur 6 octets (virgule flottante en décimal codé
/// binaire, base 100) : zéro = six `$00` ; sinon exposant `$40 + e`
/// (valeur = mantisse × 100^e) puis 5 octets de mantisse, deux chiffres
/// décimaux par octet, le premier non nul. Valeurs relevées dans la mémoire
/// du programme : 16 → `40 16 00 00 00 00`, 160 → `41 01 60 00 00 00`,
/// 1536 → `41 15 36 00 00 00`.
///
/// ```
/// use sprite_formats::basic::atari8::number;
/// assert_eq!(number(0), [0; 6]);
/// assert_eq!(number(7), [0x40, 0x07, 0, 0, 0, 0]);
/// assert_eq!(number(53277), [0x42, 0x05, 0x32, 0x77, 0, 0]);
/// ```
pub fn number(v: u32) -> [u8; 6] {
    if v == 0 {
        return [0; 6];
    }
    let mut digits = Vec::new();
    let mut n = v;
    while n > 0 {
        digits.push((n % 100) as u8);
        n /= 100;
    }
    digits.reverse();
    let mut out = [0u8; 6];
    out[0] = 0x40 + (digits.len() as u8 - 1);
    for (slot, d) in out[1..].iter_mut().zip(&digits) {
        *slot = (d / 10) << 4 | (d % 10);
    }
    out
}

/// Fonction d'Atari BASIC (jeton, parenthèse de fonction `$3A` comprise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    /// `PEEK(` (`$46`).
    Peek,
    /// `USR(` (`$3F`).
    Usr,
    /// `INT(` (`$50`).
    Int,
}

/// Élément d'une expression (forme infixe, telle qu'elle est tapée et
/// rangée).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    /// Constante entière positive (`$0E` + [`number`]).
    Num(u32),
    /// Variable numérique d'une lettre (`$80` + rang).
    Var(char),
    /// `+` (`$25`).
    Plus,
    /// `-` (`$26`).
    Minus,
    /// `*` (`$24`).
    Times,
    /// `/` (`$27`).
    Div,
    /// `<` (`$20`).
    Lt,
    /// `<>` (`$1E`).
    Ne,
    /// Appel de fonction : nom et `(` (`$3A`).
    Call(Func),
    /// `,` entre les arguments d'une fonction (`$3C`).
    ArgComma,
    /// `)` (`$2C`).
    Close,
}

impl Tok {
    fn text(&self) -> String {
        match self {
            Tok::Num(n) => n.to_string(),
            Tok::Var(c) => c.to_string(),
            Tok::Plus => "+".into(),
            Tok::Minus => "-".into(),
            Tok::Times => "*".into(),
            Tok::Div => "/".into(),
            Tok::Lt => "<".into(),
            Tok::Ne => "<>".into(),
            Tok::Call(Func::Peek) => "PEEK(".into(),
            Tok::Call(Func::Usr) => "USR(".into(),
            Tok::Call(Func::Int) => "INT(".into(),
            Tok::ArgComma => ",".into(),
            Tok::Close => ")".into(),
        }
    }
}

/// Expression : suite d'éléments.
pub type Expr = Vec<Tok>;

/// Constante seule.
pub fn num(n: u32) -> Expr {
    vec![Tok::Num(n)]
}

/// Variable seule.
pub fn var(c: char) -> Expr {
    vec![Tok::Var(c)]
}

/// `USR(a1, …, an)`.
pub fn usr(args: &[Expr]) -> Expr {
    let mut e = vec![Tok::Call(Func::Usr)];
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            e.push(Tok::ArgComma);
        }
        e.extend(a.iter().cloned());
    }
    e.push(Tok::Close);
    e
}

/// Instruction du sous-ensemble produit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// `REM texte` (`$00`, texte puis `$9B`) : seule ou dernière de sa ligne.
    Rem(String),
    /// `DATA texte` (`$01`, texte puis `$9B`) : seule de sa ligne.
    Data(String),
    /// `IF condition THEN` (`$07` … `$1B`), suivie des instructions
    /// exécutées si la condition est vraie.
    If(Expr),
    /// `PRINT "texte"` (`$20`, chaîne `$0F` + longueur + texte).
    Print(String),
    /// `END` (`$15`).
    End,
    /// `POKE adresse,valeur` (`$1F`).
    Poke(Expr, Expr),
    /// `GRAPHICS n` (`$2B`).
    Graphics(Expr),
    /// `V=expression` (`LET` implicite, `$36`, `=` `$2D`).
    Let(char, Expr),
    /// `FOR V=a TO b` (`$08`, `TO` `$19`).
    For(char, Expr, Expr),
    /// `NEXT V` (`$09`).
    Next(char),
    /// `READ V` (`$22`).
    Read(char),
    /// `COLOR c` (`$03`).
    Color(Expr),
    /// `PLOT x,y` (`$2C`).
    Plot(Expr, Expr),
    /// `DRAWTO x,y` (`$2F`).
    Drawto(Expr, Expr),
    /// `GOTO ligne` (`$0A`).
    Goto(u32),
}

fn expr_text(e: &Expr) -> String {
    e.iter().map(Tok::text).collect()
}

impl Stmt {
    /// Texte tapé au clavier (forme de `LIST`).
    pub fn text(&self) -> String {
        match self {
            Stmt::Rem(t) => format!("REM {t}"),
            Stmt::Data(t) => format!("DATA {t}"),
            Stmt::If(c) => format!("IF {} THEN", expr_text(c)),
            Stmt::Print(t) => format!("PRINT \"{t}\""),
            Stmt::End => "END".into(),
            Stmt::Poke(a, v) => format!("POKE {},{}", expr_text(a), expr_text(v)),
            Stmt::Graphics(e) => format!("GRAPHICS {}", expr_text(e)),
            Stmt::Let(v, e) => format!("{v}={}", expr_text(e)),
            Stmt::For(v, a, b) => format!("FOR {v}={} TO {}", expr_text(a), expr_text(b)),
            Stmt::Next(v) => format!("NEXT {v}"),
            Stmt::Read(v) => format!("READ {v}"),
            Stmt::Color(e) => format!("COLOR {}", expr_text(e)),
            Stmt::Plot(x, y) => format!("PLOT {},{}", expr_text(x), expr_text(y)),
            Stmt::Drawto(x, y) => format!("DRAWTO {},{}", expr_text(x), expr_text(y)),
            Stmt::Goto(n) => format!("GOTO {n}"),
        }
    }

    /// Instruction qui consomme la fin de la ligne (`REM`, `DATA`).
    fn takes_rest(&self) -> bool {
        matches!(self, Stmt::Rem(_) | Stmt::Data(_))
    }
}

/// Ligne numérotée : une ou plusieurs instructions séparées par `:` (rien
/// après `THEN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Numéro (0 à [`MAX_LINE`]).
    pub number: u32,
    /// Instructions.
    pub stmts: Vec<Stmt>,
}

impl Line {
    /// Texte de la ligne.
    pub fn text(&self) -> String {
        let mut t = format!("{} ", self.number);
        for (i, s) in self.stmts.iter().enumerate() {
            if i > 0 {
                t.push_str(if matches!(self.stmts[i - 1], Stmt::If(_)) {
                    " "
                } else {
                    ":"
                });
            }
            t.push_str(&s.text());
        }
        t
    }
}

/// Texte du programme, fins de ligne `\n` (lecture, saisie).
pub fn listing(lines: &[Line]) -> String {
    lines.iter().map(|l| format!("{}\n", l.text())).collect()
}

/// Fichier `.lst` lu par `ENTER` : texte ASCII (identique en ATASCII pour
/// les caractères produits), chaque ligne terminée par `$9B`.
pub fn lst_file(lines: &[Line]) -> Vec<u8> {
    let mut out = Vec::new();
    for l in lines {
        out.extend_from_slice(l.text().as_bytes());
        out.push(EOL);
    }
    out
}

/// Texte admis dans un `REM`, un `DATA` ou une chaîne : ASCII imprimable
/// sans `"` ni les caractères que l'éditeur d'écran interprète à la frappe
/// (`` ` `` `{` `}` `~` `|` `\`).
fn check_plain(t: &str) -> Result<(), FormatError> {
    if t.bytes()
        .all(|b| (0x20..0x7B).contains(&b) && !matches!(b, b'"' | b'`' | b'\\'))
    {
        Ok(())
    } else {
        Err(FormatError::Unsupported(tr!(
            "texte « {t} » : ASCII imprimable sans guillemet attendu"
        )))
    }
}

/// Table des variables : rang (0 à 127) dans l'ordre de première
/// apparition, comme la frappe ligne après ligne.
#[derive(Debug, Default, Clone)]
struct Vars {
    names: Vec<char>,
}

impl Vars {
    fn index(&mut self, c: char) -> Result<u8, FormatError> {
        if !c.is_ascii_uppercase() {
            return Err(FormatError::Unsupported(tr!(
                "variable « {c} » : une lettre de A à Z"
            )));
        }
        let i = match self.names.iter().position(|&n| n == c) {
            Some(i) => i,
            None => {
                self.names.push(c);
                self.names.len() - 1
            }
        };
        Ok(0x80 + i as u8)
    }
}

fn expr_tokens(e: &Expr, vars: &mut Vars, out: &mut Vec<u8>) -> Result<(), FormatError> {
    for t in e {
        match t {
            Tok::Num(n) => {
                out.push(0x0E);
                out.extend_from_slice(&number(*n));
            }
            Tok::Var(c) => out.push(vars.index(*c)?),
            Tok::Plus => out.push(0x25),
            Tok::Minus => out.push(0x26),
            Tok::Times => out.push(0x24),
            Tok::Div => out.push(0x27),
            Tok::Lt => out.push(0x20),
            Tok::Ne => out.push(0x1E),
            Tok::Call(f) => out.extend_from_slice(&[
                match f {
                    Func::Peek => 0x46,
                    Func::Usr => 0x3F,
                    Func::Int => 0x50,
                },
                0x3A,
            ]),
            Tok::ArgComma => out.push(0x3C),
            Tok::Close => out.push(0x2C),
        }
    }
    Ok(())
}

/// Corps d'une instruction (jeton et opérandes, sans l'octet de longueur
/// ni la fin `$14`/`$16`).
fn stmt_tokens(s: &Stmt, vars: &mut Vars, out: &mut Vec<u8>) -> Result<(), FormatError> {
    let pair = |tok: u8, a: &Expr, b: &Expr, vars: &mut Vars, out: &mut Vec<u8>| {
        out.push(tok);
        expr_tokens(a, vars, out)?;
        out.push(0x12);
        expr_tokens(b, vars, out)
    };
    match s {
        Stmt::Rem(t) | Stmt::Data(t) => {
            check_plain(t)?;
            out.push(if matches!(s, Stmt::Rem(_)) {
                0x00
            } else {
                0x01
            });
            out.extend_from_slice(t.as_bytes());
            out.push(EOL);
        }
        Stmt::If(c) => {
            out.push(0x07);
            expr_tokens(c, vars, out)?;
            out.push(0x1B);
        }
        Stmt::Print(t) => {
            check_plain(t)?;
            let len = u8::try_from(t.len())
                .map_err(|_| FormatError::Unsupported(tr!("chaîne de plus de 255 caractères")))?;
            out.extend_from_slice(&[0x20, 0x0F, len]);
            out.extend_from_slice(t.as_bytes());
        }
        Stmt::End => out.push(0x15),
        Stmt::Poke(a, v) => pair(0x1F, a, v, vars, out)?,
        Stmt::Graphics(e) => {
            out.push(0x2B);
            expr_tokens(e, vars, out)?;
        }
        Stmt::Let(v, e) => {
            out.push(0x36);
            out.push(vars.index(*v)?);
            out.push(0x2D);
            expr_tokens(e, vars, out)?;
        }
        Stmt::For(v, a, b) => {
            out.push(0x08);
            out.push(vars.index(*v)?);
            out.push(0x2D);
            expr_tokens(a, vars, out)?;
            out.push(0x19);
            expr_tokens(b, vars, out)?;
        }
        Stmt::Next(v) => {
            out.push(0x09);
            out.push(vars.index(*v)?);
        }
        Stmt::Read(v) => {
            out.push(0x22);
            out.push(vars.index(*v)?);
        }
        Stmt::Color(e) => {
            out.push(0x03);
            expr_tokens(e, vars, out)?;
        }
        Stmt::Plot(x, y) => pair(0x2C, x, y, vars, out)?,
        Stmt::Drawto(x, y) => pair(0x2F, x, y, vars, out)?,
        Stmt::Goto(n) => {
            out.push(0x0A);
            out.push(0x0E);
            out.extend_from_slice(&number(*n));
        }
    }
    Ok(())
}

/// Programme tokenisé, tel que le BASIC le range après la frappe de
/// [`listing`] (relevé dans la mémoire de MAME).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokenized {
    /// Table des noms de variables (`VNTP` à `VNTD` inclus : noms, dernier
    /// caractère + `$80`, puis `$00`).
    pub names: Vec<u8>,
    /// Table des valeurs (`VVTP` : 8 octets par variable, type `$00`,
    /// rang, valeur nulle).
    pub values: Vec<u8>,
    /// Lignes du programme (`STMTAB`), sans la ligne directe.
    pub statements: Vec<u8>,
}

/// Ligne directe vide (numéro 32 768, longueur 3) qui suit le programme
/// en mémoire après la frappe des lignes.
pub const DIRECT_LINE: [u8; 3] = [0x00, 0x80, 0x03];

impl Tokenized {
    /// Octets de `VNTP` à `STARP` : tables, lignes, ligne directe vide.
    pub fn memory(&self) -> Vec<u8> {
        let mut m = self.names.clone();
        m.extend_from_slice(&self.values);
        m.extend_from_slice(&self.statements);
        m.extend_from_slice(&DIRECT_LINE);
        m
    }

    /// Pointeurs `VNTD`, `VVTP`, `STMTAB`, `STMCUR`, `STARP` pour un
    /// programme commençant en `vntp`.
    pub fn pointers(&self, vntp: u16) -> [u16; 5] {
        let vntd = vntp + self.names.len() as u16 - 1;
        let vvtp = vntd + 1;
        let stmtab = vvtp + self.values.len() as u16;
        let stmcur = stmtab + self.statements.len() as u16;
        [
            vntd,
            vvtp,
            stmtab,
            stmcur,
            stmcur + DIRECT_LINE.len() as u16,
        ]
    }

    /// Fichier de `SAVE` (`.BAS`, relu par `LOAD`) : 7 mots `LOMEM`,
    /// `VNTP`, `VNTD`, `VVTP`, `STMTAB`, `STMCUR`, `STARP` diminués de
    /// `LOMEM` (soit 0, `$0100`, …), puis [`Tokenized::memory`].
    ///
    /// ```
    /// use sprite_formats::basic::atari8::{Line, Stmt, tokenize};
    /// let t = tokenize(&[Line { number: 10, stmts: vec![Stmt::End] }]).unwrap();
    /// let f = t.save_file();
    /// assert_eq!(&f[..4], &[0, 0, 0, 1]); // LOMEM 0, VNTP $0100
    /// assert_eq!(f.len(), 14 + t.memory().len());
    /// ```
    pub fn save_file(&self) -> Vec<u8> {
        let rel = |a: u16| (a - LOMEM).to_le_bytes();
        let mut out = vec![0, 0];
        out.extend_from_slice(&rel(VNTP));
        for p in self.pointers(VNTP) {
            out.extend_from_slice(&rel(p));
        }
        out.extend(self.memory());
        out
    }
}

/// Tokenise des lignes (ordre croissant) comme le BASIC à la frappe :
/// `[numéro, 2 octets][longueur de la ligne][longueur jusqu'à la fin de
/// l'instruction][jeton]…`, chaque instruction terminée par `:` (`$14`)
/// ou par la fin de ligne (`$16`) — sauf `IF … THEN` (rien après `$1B`),
/// `REM` et `DATA` (texte puis `$9B`).
///
/// # Erreurs
/// Numéros non croissants ou au-delà de [`MAX_LINE`], ligne vide ou de plus
/// de 255 octets, `REM`/`DATA` qui n'est pas la dernière instruction,
/// `IF` en dernière position, texte refusé, plus de 128 variables.
pub fn tokenize(lines: &[Line]) -> Result<Tokenized, FormatError> {
    let mut vars = Vars::default();
    let mut statements = Vec::new();
    let mut last: Option<u32> = None;
    for l in lines {
        if last.is_some_and(|n| l.number <= n) || l.number > MAX_LINE || l.stmts.is_empty() {
            return Err(FormatError::Unsupported(tr!(
                "ligne {} : numéros croissants de 0 à {MAX_LINE} et au moins une instruction attendus",
                l.number
            )));
        }
        last = Some(l.number);
        let mut line = vec![l.number as u8, (l.number >> 8) as u8, 0];
        for (i, s) in l.stmts.iter().enumerate() {
            let is_last = i + 1 == l.stmts.len();
            if (s.takes_rest() && !is_last) || (matches!(s, Stmt::If(_)) && is_last) {
                return Err(FormatError::Unsupported(tr!(
                    "ligne {} : REM et DATA en dernier, IF suivi d'une instruction",
                    l.number
                )));
            }
            let at = line.len();
            line.push(0);
            stmt_tokens(s, &mut vars, &mut line)?;
            if !s.takes_rest() && !matches!(s, Stmt::If(_)) {
                line.push(if is_last { 0x16 } else { 0x14 });
            }
            line[at] = u8::try_from(line.len()).map_err(|_| too_long(l.number))?;
        }
        line[2] = u8::try_from(line.len()).map_err(|_| too_long(l.number))?;
        statements.extend(line);
    }
    if vars.names.len() > 128 {
        return Err(FormatError::Unsupported(tr!(
            "{} variables : 128 au plus",
            vars.names.len()
        )));
    }
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (i, c) in vars.names.iter().enumerate() {
        names.push(*c as u8 | 0x80);
        values.extend_from_slice(&[0x00, i as u8, 0, 0, 0, 0, 0, 0]);
    }
    names.push(0);
    Ok(Tokenized {
        names,
        values,
        statements,
    })
}

fn too_long(n: u32) -> FormatError {
    FormatError::Unsupported(tr!("ligne {n} : plus de 255 octets une fois tokenisée"))
}

// ---------------------------------------------------------------------------
// Bloc de code machine
// ---------------------------------------------------------------------------

/// Contenu du bloc : sprites logiciels d'un écran bitmap, ou joueurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Sprites logiciels (`atari_draw`) sur l'écran `Bitmap`.
    Bitmap(Bitmap),
    /// Joueurs (`atari_pm_put`) : double ligne, paire multicolore.
    Players {
        /// Résolution double ligne.
        double_line: bool,
        /// Paires multicolores (`hw-multicolor`).
        multicolor: bool,
    },
}

impl Kind {
    /// Octets de la mémoire des joueurs sous le bloc (2 Ko en simple ligne,
    /// 1 Ko en double ligne, 0 pour les sprites logiciels).
    pub fn pm_size(self) -> u16 {
        match self {
            Kind::Bitmap(_) => 0,
            Kind::Players {
                double_line: true, ..
            } => 0x400,
            Kind::Players { .. } => 0x800,
        }
    }

    /// Écran ouvert par le programme (`GRAPHICS n+16`) : celui du mode, ou
    /// GRAPHICS 7 (fond des joueurs).
    pub fn screen(self) -> Bitmap {
        match self {
            Kind::Bitmap(b) => b,
            Kind::Players { .. } => Bitmap {
                ppb: 4,
                width: 160,
                lines: 96,
                antic: 0x0D,
            },
        }
    }
}

/// Numéro de `GRAPHICS` d'un écran bitmap (7, 15 ou 8).
pub fn graphics_number(b: Bitmap) -> u32 {
    match b.antic {
        0x0D => 7,
        0x0E => 15,
        _ => 8,
    }
}

/// Octets entre la liste d'affichage et `RAMTOP × 256` après `GRAPHICS
/// n+16` (mesurés : `$1068` en GRAPHICS 7, `$1FCA` en 8 et 15).
pub fn screen_size(b: Bitmap) -> u16 {
    if b.antic == 0x0D { 0x1068 } else { 0x1FCA }
}

/// `RAMSIZ` (page) de la mémoire visée : `$40` (16 Ko) ou `$A0` (64 Ko,
/// BASIC en `$A000`).
pub fn ram_top(memory: Memory) -> u8 {
    match memory {
        Memory::K16 => 0x40,
        Memory::K64 => 0xA0,
    }
}

/// Préambule commun : saut d'entrée, paramètres, recherche de la frame,
/// codes de retour. Suivi du point d'entrée ([`BITMAP_ENTRY`] ou
/// [`PM_ENTRY`]), de la routine, puis de l'étiquette `abu_table`.
pub const COMMON_SOURCE: &str = r#"; atari_bas : point d'entrée USR des sprites (Atari BASIC), en tête du bloc.
;   Pile à l'entrée : arguments (octet fort puis faible, le premier en premier),
;   nombre d'arguments au sommet ; valeur de USR rendue dans $D4/$D5.
abu_call:
        jmp abu_entry           ; +0 : R=USR(B,...)
abu_pmb:
        byte 0                  ; +3 : page de PMBASE (joueurs)
abu_flags:
        byte 0                  ; +4 : bit 0 = double ligne, bit 1 = paire multicolore
; abu_find : $CB/$CC = frame F du sprite S ; C = 1 si elle n'existe pas.
;   Table : N, T, N nombres de frames, N rangs de première frame,
;   T octets faibles puis T octets forts des adresses des frames.
abu_find:
        lda abu_sh
        ora abu_fh
        bne abu_nf
        ldy abu_s
        cpy abu_table
        bcs abu_nf              ; S >= N
        lda abu_f
        cmp abu_table+2,y
        bcs abu_nf              ; F >= nombre de frames du sprite
        lda abu_tp
        clc
        adc abu_table
        sta $D4                 ; $D4/$D5 = rangs de première frame
        lda abu_tp+1
        adc #0
        sta $D5
        lda abu_f
        clc
        adc ($D4),y
        tay                     ; Y = rang de la frame
        lda $D4
        clc
        adc abu_table
        sta $D4                 ; octets faibles
        bcc abu_f1
        inc $D5
abu_f1:
        lda ($D4),y
        sta $CB
        lda $D4
        clc
        adc abu_table+1
        sta $D4                 ; octets forts
        bcc abu_f2
        inc $D5
abu_f2:
        lda ($D4),y
        sta $CC
        clc
        rts
abu_nf:
        sec
        rts
abu_tp: word abu_table+2
abu_s:  byte 0
abu_sh: byte 0
abu_f:  byte 0
abu_fh: byte 0
abu_n:  byte 0
abu_nh: byte 0
abu_x:  byte 0
abu_xh: byte 0
abu_yh: byte 0
abu_pl: byte 0
abu_ph: byte 0
abu_r1:
        lda #1                  ; R = 1 : hors de l'écran ou de la zone, rien d'écrit
        bne abu_ret
abu_r2:
        lda #2                  ; R = 2 : sprite ou frame inexistant
        bne abu_ret
abu_args:
        tax                     ; mauvais nombre d'arguments : tous dépilés
        beq abu_r3
abu_pop:
        pla
        pla
        dex
        bne abu_pop
abu_r3:
        lda #3                  ; R = 3 : arguments refusés
abu_ret:
        sta $D4                 ; valeur de USR
        lda #0
        sta $D5
        rts
"#;

/// Point d'entrée des sprites logiciels : `R=USR(B,S,F,X,Y)`.
pub const BITMAP_ENTRY: &str = r#"; R=USR(B,S,F,X,Y) : frame F du sprite S en (X, Y) par atari_draw.
abu_entry:
        pla
        cmp #4
        bne abu_args
        pla
        sta abu_sh              ; S
        pla
        sta abu_s
        pla
        sta abu_fh              ; F
        pla
        sta abu_f
        pla
        sta $CE                 ; X
        pla
        sta $CD
        pla
        sta abu_yh              ; Y
        pla
        sta $CF
        jsr abu_find
        bcs abu_r2
        lda abu_yh
        bne abu_r1
        jsr atari_draw
        bcs abu_r1
        lda #0                  ; R = 0 : dessiné
        jmp abu_ret
"#;

/// Point d'entrée des joueurs : `R=USR(B)` (mémoire des joueurs effacée)
/// et `R=USR(B,S,F,N,X,Y)`.
pub const PM_ENTRY: &str = r#"; R=USR(B) : mémoire des joueurs effacée.
; R=USR(B,S,F,N,X,Y) : zone de l'objet N (joueur 0-3, 4 = missiles) effacée,
;   frame copiée à l'octet Y, position horizontale X ; paire : N = 0 ou 2.
abu_entry:
        pla
        bne apu_args
        jmp apu_clear
apu_args:
        cmp #5
        bne abu_args
        pla
        sta abu_sh              ; S
        pla
        sta abu_s
        pla
        sta abu_fh              ; F
        pla
        sta abu_f
        pla
        sta abu_nh              ; N
        pla
        sta abu_n
        pla
        sta abu_xh              ; X
        pla
        sta abu_x
        pla
        sta abu_yh              ; Y
        pla
        sta $CF
        jsr abu_find
        bcc apu_found
        jmp abu_r2
apu_found:
        lda abu_nh
        ora abu_xh
        bne apu_r3
        lda abu_flags
        and #2
        beq apu_single
        lda abu_n               ; paire : N = 0 ou 2
        and #$FD
        bne apu_r3
        beq apu_size
apu_single:
        lda abu_n
        cmp #5
        bcs apu_r3              ; N = 0 à 4
apu_size:
        lda abu_yh
        bne apu_r1
        ldy #0
        lda ($CB),y             ; hauteur h
        sec
        sbc #1
        clc
        adc $CF                 ; y + h - 1
        bcs apu_r1
        tay
        lda abu_flags
        lsr
        bcc apu_fits
        cpy #128
        bcs apu_r1              ; double ligne : zones de 128 octets
apu_fits:
        lda $CB
        sta abu_pl
        lda $CC
        sta abu_ph
        ldx abu_n
        jsr apu_object
        lda abu_flags
        and #2
        beq apu_ok
        lda abu_pl              ; joueur impair : frame + 1 + h
        sta $CB
        lda abu_ph
        sta $CC
        ldy #0
        lda ($CB),y
        sec
        adc $CB
        sta $CB
        bcc apu_p2
        inc $CC
apu_p2:
        ldx abu_n
        inx
        jsr apu_object
apu_ok:
        lda #0                  ; R = 0 : copié
        jmp abu_ret
apu_r1:
        jmp abu_r1
apu_r3:
        jmp abu_r3
apu_clear:
        sta $CD                 ; A = 0
        lda abu_pmb
        sta $CE
        ldx #8                  ; 2 Ko en simple ligne
        lda abu_flags
        lsr
        bcc apu_c0
        ldx #4                  ; 1 Ko en double ligne
apu_c0:
        lda #0
        tay
apu_c1:
        sta ($CD),y
        iny
        bne apu_c1
        inc $CE
        dex
        bne apu_c1
        jmp abu_ret
; apu_object : X = objet n, $CB/$CC = frame, $CF = y : zone effacée,
;   position horizontale écrite, frame copiée par atari_pm_put.
apu_object:
        inx                     ; m = n + 1 ; missiles (n = 4) : m = 0
        cpx #5
        bcc apu_m
        ldx #0
apu_m:
        lda abu_flags
        lsr
        bcs apu_z2
        lda #0
        sta $CD
        lda apu_hi1,x
        bcc apu_z
apu_z2:
        lda apu_lo2,x
        sta $CD
        lda apu_hi2,x
apu_z:
        clc
        adc abu_pmb
        sta $CE                 ; $CD/$CE = zone de l'objet
        lda abu_flags
        lsr
        lda #0
        tay
        bcs apu_e2
apu_e1:
        sta ($CD),y
        iny
        bne apu_e1
        beq apu_h
apu_e2:
        sta ($CD),y
        iny
        bpl apu_e2
apu_h:
        txa
        beq apu_hm
        dex
        lda abu_x
        sta $D000,x             ; HPOSP0-3
        jmp atari_pm_put
apu_hm:
        lda abu_x               ; HPOSM3 = x, M2 = x + 2, M1 = x + 4, M0 = x + 6
        sta $D007
        clc
        adc #2
        sta $D006
        clc
        adc #2
        sta $D005
        clc
        adc #2
        sta $D004
        jmp atari_pm_put
apu_hi1:
        byte 3,4,5,6,7          ; simple ligne : +$300 (missiles), +$400 + $100 n
apu_lo2:
        byte $80,0,$80,0,$80    ; double ligne : +$180, +$200 + $80 n
apu_hi2:
        byte 1,2,2,3,3
"#;

/// Source complet du préambule et de la routine du bloc `kind` (sans
/// `org`), jusqu'à l'étiquette `abu_table`.
pub fn code_source(kind: Kind) -> String {
    let (entry, routine) = match kind {
        Kind::Bitmap(b) => (BITMAP_ENTRY, crate::asm::atari_draw_routine(b)),
        Kind::Players { .. } => (PM_ENTRY, crate::asm::atari_pm_routine(false)),
    };
    format!("{COMMON_SOURCE}{entry}{routine}abu_table:\n")
}

/// Binaire de [`code_source`] (GRAPHICS 7), assemblé par
/// vasm6502_oldstyle en `$2000` puis ramené à l'adresse 0 aux positions de
/// [`RELOC_GR7`].
pub const CODE_GR7: [u8; 430] = [
    0x4C, 0x7E, 0x00, 0x00, 0x00, 0xAD, 0x5B, 0x00, 0x0D, 0x5D, 0x00, 0xD0, 0x49, 0xAC, 0x5A, 0x00,
    0xCC, 0xAE, 0x01, 0xB0, 0x41, 0xAD, 0x5C, 0x00, 0xD9, 0xB0, 0x01, 0xB0, 0x39, 0xAD, 0x58, 0x00,
    0x18, 0x6D, 0xAE, 0x01, 0x85, 0xD4, 0xAD, 0x59, 0x00, 0x69, 0x00, 0x85, 0xD5, 0xAD, 0x5C, 0x00,
    0x18, 0x71, 0xD4, 0xA8, 0xA5, 0xD4, 0x18, 0x6D, 0xAE, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCB, 0xA5, 0xD4, 0x18, 0x6D, 0xAF, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCC, 0x18, 0x60, 0x38, 0x60, 0xB0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xA9, 0x01, 0xD0, 0x0E, 0xA9, 0x02, 0xD0, 0x0A, 0xAA, 0xF0, 0x05,
    0x68, 0x68, 0xCA, 0xD0, 0xFB, 0xA9, 0x03, 0x85, 0xD4, 0xA9, 0x00, 0x85, 0xD5, 0x60, 0x68, 0xC9,
    0x04, 0xD0, 0xEA, 0x68, 0x8D, 0x5B, 0x00, 0x68, 0x8D, 0x5A, 0x00, 0x68, 0x8D, 0x5D, 0x00, 0x68,
    0x8D, 0x5C, 0x00, 0x68, 0x85, 0xCE, 0x68, 0x85, 0xCD, 0x68, 0x8D, 0x62, 0x00, 0x68, 0x85, 0xCF,
    0x20, 0x05, 0x00, 0xB0, 0xC4, 0xAD, 0x62, 0x00, 0xD0, 0xBB, 0x20, 0xB8, 0x00, 0xB0, 0xB6, 0xA9,
    0x00, 0x4C, 0x77, 0x00, 0x18, 0x60, 0x38, 0x60, 0xA0, 0x00, 0xB1, 0xCB, 0xF0, 0xF6, 0x8D, 0xA8,
    0x01, 0x18, 0x65, 0xCF, 0xB0, 0xF0, 0xC9, 0x61, 0xB0, 0xEC, 0xA5, 0xCE, 0xC9, 0x02, 0xB0, 0xE6,
    0xA5, 0xCD, 0x29, 0x03, 0x8D, 0xA9, 0x01, 0x46, 0xCE, 0x66, 0xCD, 0xA5, 0xCD, 0x4A, 0x8D, 0xAA,
    0x01, 0xAD, 0xA9, 0x01, 0x0A, 0x6D, 0xA9, 0x01, 0xA8, 0xC8, 0xB1, 0xCB, 0x8D, 0xAB, 0x01, 0x18,
    0x6D, 0xAA, 0x01, 0xC9, 0x29, 0xB0, 0xBF, 0xC8, 0xB1, 0xCB, 0x8D, 0xAC, 0x01, 0xC8, 0xB1, 0xCB,
    0xAA, 0x18, 0xA5, 0xCB, 0x6D, 0xAC, 0x01, 0x85, 0xCB, 0x8A, 0x65, 0xCC, 0x85, 0xCC, 0x18, 0xA5,
    0xCB, 0x6D, 0xAB, 0x01, 0x85, 0xCD, 0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCE, 0xA9, 0x00, 0x85, 0xD1,
    0xA5, 0xCF, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x8D, 0xAC, 0x01, 0xA6, 0xD1,
    0x8E, 0xAD, 0x01, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x18, 0x6D, 0xAC, 0x01, 0x85, 0xD0, 0xA5,
    0xD1, 0x6D, 0xAD, 0x01, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x65, 0x58, 0x85, 0xD0, 0xA5, 0xD1, 0x65,
    0x59, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x6D, 0xAA, 0x01, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00, 0x85,
    0xD1, 0xAD, 0xAB, 0x01, 0x0A, 0x8D, 0xAC, 0x01, 0xA0, 0x00, 0xB1, 0xD0, 0x31, 0xCB, 0x11, 0xCD,
    0x91, 0xD0, 0xC8, 0xCC, 0xAB, 0x01, 0xD0, 0xF2, 0x18, 0xA5, 0xCB, 0x6D, 0xAC, 0x01, 0x85, 0xCB,
    0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCC, 0x18, 0xA5, 0xCD, 0x6D, 0xAC, 0x01, 0x85, 0xCD, 0xA5, 0xCE,
    0x69, 0x00, 0x85, 0xCE, 0x18, 0xA5, 0xD0, 0x69, 0x28, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00, 0x85,
    0xD1, 0xCE, 0xA8, 0x01, 0xD0, 0xC2, 0x18, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Positions des mots absolus de [`CODE_GR7`] (petit-boutistes) auxquels
/// ajouter l'adresse du bloc (assemblages en `$2000` et `$3234` comparés).
pub const RELOC_GR7: [usize; 44] = [
    1, 6, 9, 14, 17, 22, 25, 30, 34, 39, 46, 56, 72, 88, 133, 137, 141, 145, 155, 161, 166, 171,
    178, 191, 213, 223, 226, 230, 237, 241, 251, 261, 274, 300, 305, 315, 322, 343, 354, 358, 372,
    380, 394, 418,
];
/// Binaire de [`code_source`] (GRAPHICS 15), voir [`CODE_GR7`].
pub const CODE_GR15: [u8; 430] = [
    0x4C, 0x7E, 0x00, 0x00, 0x00, 0xAD, 0x5B, 0x00, 0x0D, 0x5D, 0x00, 0xD0, 0x49, 0xAC, 0x5A, 0x00,
    0xCC, 0xAE, 0x01, 0xB0, 0x41, 0xAD, 0x5C, 0x00, 0xD9, 0xB0, 0x01, 0xB0, 0x39, 0xAD, 0x58, 0x00,
    0x18, 0x6D, 0xAE, 0x01, 0x85, 0xD4, 0xAD, 0x59, 0x00, 0x69, 0x00, 0x85, 0xD5, 0xAD, 0x5C, 0x00,
    0x18, 0x71, 0xD4, 0xA8, 0xA5, 0xD4, 0x18, 0x6D, 0xAE, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCB, 0xA5, 0xD4, 0x18, 0x6D, 0xAF, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCC, 0x18, 0x60, 0x38, 0x60, 0xB0, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xA9, 0x01, 0xD0, 0x0E, 0xA9, 0x02, 0xD0, 0x0A, 0xAA, 0xF0, 0x05,
    0x68, 0x68, 0xCA, 0xD0, 0xFB, 0xA9, 0x03, 0x85, 0xD4, 0xA9, 0x00, 0x85, 0xD5, 0x60, 0x68, 0xC9,
    0x04, 0xD0, 0xEA, 0x68, 0x8D, 0x5B, 0x00, 0x68, 0x8D, 0x5A, 0x00, 0x68, 0x8D, 0x5D, 0x00, 0x68,
    0x8D, 0x5C, 0x00, 0x68, 0x85, 0xCE, 0x68, 0x85, 0xCD, 0x68, 0x8D, 0x62, 0x00, 0x68, 0x85, 0xCF,
    0x20, 0x05, 0x00, 0xB0, 0xC4, 0xAD, 0x62, 0x00, 0xD0, 0xBB, 0x20, 0xB8, 0x00, 0xB0, 0xB6, 0xA9,
    0x00, 0x4C, 0x77, 0x00, 0x18, 0x60, 0x38, 0x60, 0xA0, 0x00, 0xB1, 0xCB, 0xF0, 0xF6, 0x8D, 0xA8,
    0x01, 0x18, 0x65, 0xCF, 0xB0, 0xF0, 0xC9, 0xC1, 0xB0, 0xEC, 0xA5, 0xCE, 0xC9, 0x02, 0xB0, 0xE6,
    0xA5, 0xCD, 0x29, 0x03, 0x8D, 0xA9, 0x01, 0x46, 0xCE, 0x66, 0xCD, 0xA5, 0xCD, 0x4A, 0x8D, 0xAA,
    0x01, 0xAD, 0xA9, 0x01, 0x0A, 0x6D, 0xA9, 0x01, 0xA8, 0xC8, 0xB1, 0xCB, 0x8D, 0xAB, 0x01, 0x18,
    0x6D, 0xAA, 0x01, 0xC9, 0x29, 0xB0, 0xBF, 0xC8, 0xB1, 0xCB, 0x8D, 0xAC, 0x01, 0xC8, 0xB1, 0xCB,
    0xAA, 0x18, 0xA5, 0xCB, 0x6D, 0xAC, 0x01, 0x85, 0xCB, 0x8A, 0x65, 0xCC, 0x85, 0xCC, 0x18, 0xA5,
    0xCB, 0x6D, 0xAB, 0x01, 0x85, 0xCD, 0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCE, 0xA9, 0x00, 0x85, 0xD1,
    0xA5, 0xCF, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x8D, 0xAC, 0x01, 0xA6, 0xD1,
    0x8E, 0xAD, 0x01, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x18, 0x6D, 0xAC, 0x01, 0x85, 0xD0, 0xA5,
    0xD1, 0x6D, 0xAD, 0x01, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x65, 0x58, 0x85, 0xD0, 0xA5, 0xD1, 0x65,
    0x59, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x6D, 0xAA, 0x01, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00, 0x85,
    0xD1, 0xAD, 0xAB, 0x01, 0x0A, 0x8D, 0xAC, 0x01, 0xA0, 0x00, 0xB1, 0xD0, 0x31, 0xCB, 0x11, 0xCD,
    0x91, 0xD0, 0xC8, 0xCC, 0xAB, 0x01, 0xD0, 0xF2, 0x18, 0xA5, 0xCB, 0x6D, 0xAC, 0x01, 0x85, 0xCB,
    0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCC, 0x18, 0xA5, 0xCD, 0x6D, 0xAC, 0x01, 0x85, 0xCD, 0xA5, 0xCE,
    0x69, 0x00, 0x85, 0xCE, 0x18, 0xA5, 0xD0, 0x69, 0x28, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00, 0x85,
    0xD1, 0xCE, 0xA8, 0x01, 0xD0, 0xC2, 0x18, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Positions à reloger de [`CODE_GR15`].
pub const RELOC_GR15: [usize; 44] = [
    1, 6, 9, 14, 17, 22, 25, 30, 34, 39, 46, 56, 72, 88, 133, 137, 141, 145, 155, 161, 166, 171,
    178, 191, 213, 223, 226, 230, 237, 241, 251, 261, 274, 300, 305, 315, 322, 343, 354, 358, 372,
    380, 394, 418,
];
/// Binaire de [`code_source`] (GRAPHICS 8), voir [`CODE_GR7`].
pub const CODE_GR8: [u8; 431] = [
    0x4C, 0x7E, 0x00, 0x00, 0x00, 0xAD, 0x5B, 0x00, 0x0D, 0x5D, 0x00, 0xD0, 0x49, 0xAC, 0x5A, 0x00,
    0xCC, 0xAF, 0x01, 0xB0, 0x41, 0xAD, 0x5C, 0x00, 0xD9, 0xB1, 0x01, 0xB0, 0x39, 0xAD, 0x58, 0x00,
    0x18, 0x6D, 0xAF, 0x01, 0x85, 0xD4, 0xAD, 0x59, 0x00, 0x69, 0x00, 0x85, 0xD5, 0xAD, 0x5C, 0x00,
    0x18, 0x71, 0xD4, 0xA8, 0xA5, 0xD4, 0x18, 0x6D, 0xAF, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCB, 0xA5, 0xD4, 0x18, 0x6D, 0xB0, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCC, 0x18, 0x60, 0x38, 0x60, 0xB1, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xA9, 0x01, 0xD0, 0x0E, 0xA9, 0x02, 0xD0, 0x0A, 0xAA, 0xF0, 0x05,
    0x68, 0x68, 0xCA, 0xD0, 0xFB, 0xA9, 0x03, 0x85, 0xD4, 0xA9, 0x00, 0x85, 0xD5, 0x60, 0x68, 0xC9,
    0x04, 0xD0, 0xEA, 0x68, 0x8D, 0x5B, 0x00, 0x68, 0x8D, 0x5A, 0x00, 0x68, 0x8D, 0x5D, 0x00, 0x68,
    0x8D, 0x5C, 0x00, 0x68, 0x85, 0xCE, 0x68, 0x85, 0xCD, 0x68, 0x8D, 0x62, 0x00, 0x68, 0x85, 0xCF,
    0x20, 0x05, 0x00, 0xB0, 0xC4, 0xAD, 0x62, 0x00, 0xD0, 0xBB, 0x20, 0xB8, 0x00, 0xB0, 0xB6, 0xA9,
    0x00, 0x4C, 0x77, 0x00, 0x18, 0x60, 0x38, 0x60, 0xA0, 0x00, 0xB1, 0xCB, 0xF0, 0xF6, 0x8D, 0xA9,
    0x01, 0x18, 0x65, 0xCF, 0xB0, 0xF0, 0xC9, 0xC1, 0xB0, 0xEC, 0xA5, 0xCE, 0xC9, 0x02, 0xB0, 0xE6,
    0xA5, 0xCD, 0x29, 0x07, 0x8D, 0xAA, 0x01, 0x46, 0xCE, 0x66, 0xCD, 0xA5, 0xCD, 0x4A, 0x4A, 0x8D,
    0xAB, 0x01, 0xAD, 0xAA, 0x01, 0x0A, 0x6D, 0xAA, 0x01, 0xA8, 0xC8, 0xB1, 0xCB, 0x8D, 0xAC, 0x01,
    0x18, 0x6D, 0xAB, 0x01, 0xC9, 0x29, 0xB0, 0xBE, 0xC8, 0xB1, 0xCB, 0x8D, 0xAD, 0x01, 0xC8, 0xB1,
    0xCB, 0xAA, 0x18, 0xA5, 0xCB, 0x6D, 0xAD, 0x01, 0x85, 0xCB, 0x8A, 0x65, 0xCC, 0x85, 0xCC, 0x18,
    0xA5, 0xCB, 0x6D, 0xAC, 0x01, 0x85, 0xCD, 0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCE, 0xA9, 0x00, 0x85,
    0xD1, 0xA5, 0xCF, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x8D, 0xAD, 0x01, 0xA6,
    0xD1, 0x8E, 0xAE, 0x01, 0x0A, 0x26, 0xD1, 0x0A, 0x26, 0xD1, 0x18, 0x6D, 0xAD, 0x01, 0x85, 0xD0,
    0xA5, 0xD1, 0x6D, 0xAE, 0x01, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x65, 0x58, 0x85, 0xD0, 0xA5, 0xD1,
    0x65, 0x59, 0x85, 0xD1, 0x18, 0xA5, 0xD0, 0x6D, 0xAB, 0x01, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00,
    0x85, 0xD1, 0xAD, 0xAC, 0x01, 0x0A, 0x8D, 0xAD, 0x01, 0xA0, 0x00, 0xB1, 0xD0, 0x31, 0xCB, 0x11,
    0xCD, 0x91, 0xD0, 0xC8, 0xCC, 0xAC, 0x01, 0xD0, 0xF2, 0x18, 0xA5, 0xCB, 0x6D, 0xAD, 0x01, 0x85,
    0xCB, 0xA5, 0xCC, 0x69, 0x00, 0x85, 0xCC, 0x18, 0xA5, 0xCD, 0x6D, 0xAD, 0x01, 0x85, 0xCD, 0xA5,
    0xCE, 0x69, 0x00, 0x85, 0xCE, 0x18, 0xA5, 0xD0, 0x69, 0x28, 0x85, 0xD0, 0xA5, 0xD1, 0x69, 0x00,
    0x85, 0xD1, 0xCE, 0xA9, 0x01, 0xD0, 0xC2, 0x18, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Positions à reloger de [`CODE_GR8`].
pub const RELOC_GR8: [usize; 44] = [
    1, 6, 9, 14, 17, 22, 25, 30, 34, 39, 46, 56, 72, 88, 133, 137, 141, 145, 155, 161, 166, 171,
    178, 191, 213, 224, 227, 231, 238, 242, 252, 262, 275, 301, 306, 316, 323, 344, 355, 359, 373,
    381, 395, 419,
];
/// Binaire de [`code_source`] (joueurs), voir [`CODE_GR7`].
pub const CODE_PM: [u8; 504] = [
    0x4C, 0x7E, 0x00, 0x00, 0x00, 0xAD, 0x5B, 0x00, 0x0D, 0x5D, 0x00, 0xD0, 0x49, 0xAC, 0x5A, 0x00,
    0xCC, 0xF8, 0x01, 0xB0, 0x41, 0xAD, 0x5C, 0x00, 0xD9, 0xFA, 0x01, 0xB0, 0x39, 0xAD, 0x58, 0x00,
    0x18, 0x6D, 0xF8, 0x01, 0x85, 0xD4, 0xAD, 0x59, 0x00, 0x69, 0x00, 0x85, 0xD5, 0xAD, 0x5C, 0x00,
    0x18, 0x71, 0xD4, 0xA8, 0xA5, 0xD4, 0x18, 0x6D, 0xF8, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCB, 0xA5, 0xD4, 0x18, 0x6D, 0xF9, 0x01, 0x85, 0xD4, 0x90, 0x02, 0xE6, 0xD5,
    0xB1, 0xD4, 0x85, 0xCC, 0x18, 0x60, 0x38, 0x60, 0xFA, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0xA9, 0x01, 0xD0, 0x0E, 0xA9, 0x02, 0xD0, 0x0A, 0xAA, 0xF0, 0x05,
    0x68, 0x68, 0xCA, 0xD0, 0xFB, 0xA9, 0x03, 0x85, 0xD4, 0xA9, 0x00, 0x85, 0xD5, 0x60, 0x68, 0xD0,
    0x03, 0x4C, 0x32, 0x01, 0xC9, 0x05, 0xD0, 0xE5, 0x68, 0x8D, 0x5B, 0x00, 0x68, 0x8D, 0x5A, 0x00,
    0x68, 0x8D, 0x5D, 0x00, 0x68, 0x8D, 0x5C, 0x00, 0x68, 0x8D, 0x5F, 0x00, 0x68, 0x8D, 0x5E, 0x00,
    0x68, 0x8D, 0x61, 0x00, 0x68, 0x8D, 0x60, 0x00, 0x68, 0x8D, 0x62, 0x00, 0x68, 0x85, 0xCF, 0x20,
    0x05, 0x00, 0x90, 0x03, 0x4C, 0x69, 0x00, 0xAD, 0x5F, 0x00, 0x0D, 0x61, 0x00, 0xD0, 0x70, 0xAD,
    0x04, 0x00, 0x29, 0x02, 0xF0, 0x09, 0xAD, 0x5E, 0x00, 0x29, 0xFD, 0xD0, 0x62, 0xF0, 0x07, 0xAD,
    0x5E, 0x00, 0xC9, 0x05, 0xB0, 0x59, 0xAD, 0x62, 0x00, 0xD0, 0x51, 0xA0, 0x00, 0xB1, 0xCB, 0x38,
    0xE9, 0x01, 0x18, 0x65, 0xCF, 0xB0, 0x45, 0xA8, 0xAD, 0x04, 0x00, 0x4A, 0x90, 0x04, 0xC0, 0x80,
    0xB0, 0x3A, 0xA5, 0xCB, 0x8D, 0x63, 0x00, 0xA5, 0xCC, 0x8D, 0x64, 0x00, 0xAE, 0x5E, 0x00, 0x20,
    0x53, 0x01, 0xAD, 0x04, 0x00, 0x29, 0x02, 0xF0, 0x1E, 0xAD, 0x63, 0x00, 0x85, 0xCB, 0xAD, 0x64,
    0x00, 0x85, 0xCC, 0xA0, 0x00, 0xB1, 0xCB, 0x38, 0x65, 0xCB, 0x85, 0xCB, 0x90, 0x02, 0xE6, 0xCC,
    0xAE, 0x5E, 0x00, 0xE8, 0x20, 0x53, 0x01, 0xA9, 0x00, 0x4C, 0x77, 0x00, 0x4C, 0x65, 0x00, 0x4C,
    0x75, 0x00, 0x85, 0xCD, 0xAD, 0x03, 0x00, 0x85, 0xCE, 0xA2, 0x08, 0xAD, 0x04, 0x00, 0x4A, 0x90,
    0x02, 0xA2, 0x04, 0xA9, 0x00, 0xA8, 0x91, 0xCD, 0xC8, 0xD0, 0xFB, 0xE6, 0xCE, 0xCA, 0xD0, 0xF6,
    0x4C, 0x77, 0x00, 0xE8, 0xE0, 0x05, 0x90, 0x02, 0xA2, 0x00, 0xAD, 0x04, 0x00, 0x4A, 0xB0, 0x09,
    0xA9, 0x00, 0x85, 0xCD, 0xBD, 0xB4, 0x01, 0x90, 0x08, 0xBD, 0xB9, 0x01, 0x85, 0xCD, 0xBD, 0xBE,
    0x01, 0x18, 0x6D, 0x03, 0x00, 0x85, 0xCE, 0xAD, 0x04, 0x00, 0x4A, 0xA9, 0x00, 0xA8, 0xB0, 0x07,
    0x91, 0xCD, 0xC8, 0xD0, 0xFB, 0xF0, 0x05, 0x91, 0xCD, 0xC8, 0x10, 0xFB, 0x8A, 0xF0, 0x0A, 0xCA,
    0xAD, 0x60, 0x00, 0x9D, 0x00, 0xD0, 0x4C, 0xC3, 0x01, 0xAD, 0x60, 0x00, 0x8D, 0x07, 0xD0, 0x18,
    0x69, 0x02, 0x8D, 0x06, 0xD0, 0x18, 0x69, 0x02, 0x8D, 0x05, 0xD0, 0x18, 0x69, 0x02, 0x8D, 0x04,
    0xD0, 0x4C, 0xC3, 0x01, 0x03, 0x04, 0x05, 0x06, 0x07, 0x80, 0x00, 0x80, 0x00, 0x80, 0x01, 0x02,
    0x02, 0x03, 0x03, 0xA0, 0x00, 0xB1, 0xCB, 0xF0, 0x2A, 0x8D, 0xF7, 0x01, 0x38, 0xE9, 0x01, 0x18,
    0x65, 0xCF, 0xB0, 0x21, 0x18, 0xA5, 0xCD, 0x65, 0xCF, 0x85, 0xCD, 0xA5, 0xCE, 0x69, 0x00, 0x85,
    0xCE, 0xE6, 0xCB, 0xD0, 0x02, 0xE6, 0xCC, 0xA0, 0x00, 0xB1, 0xCB, 0x91, 0xCD, 0xC8, 0xCC, 0xF7,
    0x01, 0xD0, 0xF6, 0x18, 0x60, 0x38, 0x60, 0x00,
];
/// Positions à reloger de [`CODE_PM`].
pub const RELOC_PM: [usize; 60] = [
    1, 6, 9, 14, 17, 22, 25, 30, 34, 39, 46, 56, 72, 88, 130, 138, 142, 146, 150, 154, 158, 162,
    166, 170, 176, 181, 184, 187, 192, 199, 208, 215, 233, 245, 250, 253, 256, 259, 266, 271, 289,
    293, 298, 301, 304, 309, 316, 337, 347, 357, 362, 367, 371, 376, 401, 407, 410, 434, 458, 495,
];

/// Binaire (en `ORG 0`) et positions à reloger du bloc `kind`.
pub fn code(kind: Kind) -> (&'static [u8], &'static [usize]) {
    match kind {
        Kind::Bitmap(b) => match b.antic {
            0x0D => (&CODE_GR7, &RELOC_GR7),
            0x0E => (&CODE_GR15, &RELOC_GR15),
            _ => (&CODE_GR8, &RELOC_GR8),
        },
        Kind::Players { .. } => (&CODE_PM, &RELOC_PM),
    }
}

/// Frames encodées d'un sprite (`atari-bitmap`, ou `atari-player` : une
/// paire multicolore = frame du joueur pair puis du joueur impair).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrames {
    /// Nom (ASCII, manifeste).
    pub name: String,
    /// Frames encodées.
    pub frames: Vec<Vec<u8>>,
}

/// Taille de la table : N, T, 2 octets par sprite, 2 par frame.
fn table_len(sprites: &[SpriteFrames]) -> usize {
    2 + 2 * sprites.len() + 2 * sprites.iter().map(|s| s.frames.len()).sum::<usize>()
}

/// Taille du bloc : code, table et frames.
pub fn block_len(kind: Kind, sprites: &[SpriteFrames]) -> usize {
    code(kind).0.len()
        + table_len(sprites)
        + sprites
            .iter()
            .flat_map(|s| s.frames.iter().map(Vec::len))
            .sum::<usize>()
}

/// Bloc de code machine relogé en `base`, `pmb` = page de `PMBASE` (voir le
/// module) : code, table (N, T, nombres de frames, rangs des premières
/// frames, octets faibles puis forts des adresses), frames.
///
/// # Erreurs
/// Aucun sprite, sprite sans frame, plus de 255 sprites ou de 255 frames
/// en tout, bloc qui dépasse 64 Kio.
///
/// # Exemple
/// ```
/// use sprite_formats::basic::atari8::{Kind, SpriteFrames, block, block_len, code};
/// let kind = Kind::Players { double_line: false, multicolor: false };
/// let s = [SpriteFrames { name: "A".into(), frames: vec![vec![1, 0x81]] }];
/// let b = block(kind, 0x9800, 0x90, &s).unwrap();
/// assert_eq!(b.len(), block_len(kind, &s));
/// assert_eq!(&b[..5], &[0x4C, b[1], 0x98, 0x90, 0]); // JMP, PMBASE, drapeaux
/// let t = code(kind).0.len();
/// assert_eq!(&b[t..t + 4], &[1, 1, 1, 0]); // N, T, frames du sprite 0, rang 0
/// ```
pub fn block(
    kind: Kind,
    base: u16,
    pmb: u8,
    sprites: &[SpriteFrames],
) -> Result<Vec<u8>, FormatError> {
    let total: usize = sprites.iter().map(|s| s.frames.len()).sum();
    if sprites.is_empty() || sprites.len() > 255 || total > 255 {
        return Err(FormatError::Unsupported(tr!(
            "{} sprite(s) et {total} frame(s) : 1 à 255 de chaque attendus",
            sprites.len()
        )));
    }
    if let Some(s) = sprites.iter().find(|s| s.frames.is_empty()) {
        return Err(FormatError::Unsupported(tr!(
            "sprite « {} » : aucune frame",
            s.name
        )));
    }
    let len = block_len(kind, sprites);
    if usize::from(base) + len > 0x1_0000 {
        return Err(FormatError::Unsupported(tr!(
            "bloc de {len} octets en {base} : dépasse 64 Kio"
        )));
    }
    let (bin, reloc) = code(kind);
    let mut out = bin.to_vec();
    for &at in reloc {
        let v = u16::from_le_bytes([out[at], out[at + 1]]).wrapping_add(base);
        out[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    if let (
        Some(p),
        Kind::Players {
            double_line,
            multicolor,
        },
    ) = (out.get_mut(3..5), kind)
    {
        p[0] = pmb;
        p[1] = u8::from(double_line) | u8::from(multicolor) << 1;
    }
    out.push(sprites.len() as u8);
    out.push(total as u8);
    out.extend(sprites.iter().map(|s| s.frames.len() as u8));
    let mut first = 0usize;
    for s in sprites {
        out.push(first as u8);
        first += s.frames.len();
    }
    let mut at = usize::from(base) + out.len() + 2 * total;
    let mut addrs = Vec::with_capacity(total);
    for f in sprites.iter().flat_map(|s| &s.frames) {
        addrs.push(at as u16);
        at += f.len();
    }
    out.extend(addrs.iter().map(|a| *a as u8));
    out.extend(addrs.iter().map(|a| (*a >> 8) as u8));
    for f in sprites.iter().flat_map(|s| &s.frames) {
        out.extend_from_slice(f);
    }
    debug_assert_eq!(out.len(), len);
    Ok(out)
}

/// Source vasm6502_oldstyle du bloc en `base` (préambule, routine, puis
/// l'étiquette de la table, écrite par l'éditeur), fourni avec le
/// programme pour référence.
pub fn block_source(kind: Kind, base: u16) -> String {
    format!(
        "; Bloc de code machine du programme Atari BASIC, lu par READ/POKE en {base}.\n; CPU 6502C (SALLY), assembleur vasm6502_oldstyle ; Atari 600XL et 800XL.\n        org {base}\n{}        ; table des sprites et frames (voir le manifeste)\n",
        code_source(kind)
    )
}

// ---------------------------------------------------------------------------
// Programme
// ---------------------------------------------------------------------------

/// Affichage d'une frame par le programme d'exemple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Sprite logiciel : `R=USR(B,S,F,X,Y)`.
    Bitmap {
        /// N° de sprite.
        sprite: u8,
        /// N° de frame.
        frame: u8,
        /// Colonne en pixels.
        x: u16,
        /// Ligne.
        y: u8,
    },
    /// Joueur (`object` 0 à 3), cinquième joueur (4) ou paire (0 ou 2) :
    /// couleurs, largeur (`SIZEP`), puis `R=USR(B,S,F,N,X,Y)`.
    Player {
        /// N° de sprite.
        sprite: u8,
        /// N° de frame.
        frame: u8,
        /// Objet `N`.
        object: u8,
        /// Position horizontale (`HPOS`, horloges couleur).
        x: u8,
        /// Premier octet dans la zone de l'objet.
        y: u8,
        /// `SIZEP` : 0 (×1), 1 (×2) ou 3 (×4) ; ignoré pour le cinquième
        /// joueur (×1).
        size: u8,
        /// Couleurs : joueur (ou joueur pair), joueur impair d'une paire.
        colours: [u8; 2],
    },
}

/// Positions des sprites logiciels de l'exemple (`sizes` = largeur,
/// hauteur, nombre de frames) : chaque frame de chaque sprite, de gauche à
/// droite à partir de (8, 3) en GRAPHICS 7 ou (8, 6), espacées de 4 pixels,
/// la copie `k` au décalage `[0, 1, 2, 3][k mod 4]` (4 pixels par octet) ou
/// `[0, 3, 5, 7][k mod 4]` (GRAPHICS 8) dans l'octet, rangée suivante
/// quand la ligne est pleine ; arrêt à la première copie qui ne tient plus.
pub fn bitmap_placements(bitmap: Bitmap, sizes: &[(u32, u32, usize)]) -> Vec<Show> {
    let shifts: [u32; 4] = if bitmap.ppb == 4 {
        [0, 1, 2, 3]
    } else {
        [0, 3, 5, 7]
    };
    let (top, gap) = if bitmap.lines == 96 { (3, 2) } else { (6, 4) };
    let mut out = Vec::new();
    let (mut cx, mut y, mut row_h) = (8u32, top, 0u32);
    let mut k = 0usize;
    for (s, &(w, h, n)) in sizes.iter().enumerate() {
        for f in 0..n {
            let shift = shifts[k % 4];
            let mut x = cx.next_multiple_of(bitmap.ppb) + shift;
            if x + w > bitmap.width {
                y += row_h + gap;
                row_h = 0;
                x = 8 + shift;
            }
            if x + w > bitmap.width || y + h > bitmap.lines {
                return out;
            }
            out.push(Show::Bitmap {
                sprite: s as u8,
                frame: f as u8,
                x: x as u16,
                y: y as u8,
            });
            row_h = row_h.max(h);
            cx = x + w + 4;
            k += 1;
        }
    }
    out
}

/// Joueurs de l'exemple pour les frames `frames` (sprite, frame, hauteur,
/// couleurs), dans l'ordre : joueurs 0 à 3 (×1, ×2, ×4, ×1) puis cinquième
/// joueur (`hw-player`), ou paires 0 et 2 (×1, ×2) (`hw-multicolor`) ;
/// premier octet `40 + 12 i` (simple ligne) ou `20 + 6 i` (double ligne),
/// ramené pour que la frame finisse avant la ligne de balayage 248.
pub fn pm_placements(
    multicolor: bool,
    double_line: bool,
    frames: &[(u8, u8, u32, [u8; 2])],
) -> Vec<Show> {
    let slots: &[(u8, u8, u8)] = if multicolor {
        &[(0, 64, 0), (2, 112, 1)]
    } else {
        &[
            (0, 56, 0),
            (1, 80, 1),
            (2, 112, 3),
            (3, 152, 0),
            (4, 176, 0),
        ]
    };
    let (first, step, last, min) = if double_line {
        (20, 6, 124, 4)
    } else {
        (40, 12, 248, 8)
    };
    slots
        .iter()
        .zip(frames)
        .enumerate()
        .map(
            |(i, (&(object, x, size), &(sprite, frame, h, colours)))| Show::Player {
                sprite,
                frame,
                object,
                x,
                y: (first + step * i as u32).min(last.max(h) - h).max(min) as u8,
                size,
                colours,
            },
        )
        .collect()
}

/// Lignes de l'écran (première, dernière) couvertes par les bandes du fond
/// de l'exemple : celles des sprites logiciels, ou celles (GRAPHICS 7, 2
/// lignes de balayage chacune, à partir de la ligne 32) que croisent les
/// joueurs ; `None` sans affichage. `heights` = hauteur de chaque frame
/// affichée, dans l'ordre de `shows`.
pub fn stripe_rows(kind: Kind, shows: &[Show], heights: &[u32]) -> Option<(u32, u32)> {
    let mut range: Option<(u32, u32)> = None;
    let lines = kind.screen().lines;
    for (show, &h) in shows.iter().zip(heights) {
        let (a, b) = match (*show, kind) {
            (Show::Bitmap { y, .. }, _) => (u32::from(y), u32::from(y) + h - 1),
            (Show::Player { y, .. }, Kind::Players { double_line, .. }) => {
                let f = if double_line { 2 } else { 1 };
                let (s0, s1) = (f * u32::from(y), f * (u32::from(y) + h) - 1);
                if s1 < 32 || s0 >= 32 + 2 * lines {
                    continue;
                }
                ((s0.max(32) - 32) / 2, ((s1 - 32) / 2).min(lines - 1))
            }
            _ => continue,
        };
        range = Some(range.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
    }
    range
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Sprites logiciels ou joueurs.
    pub kind: Kind,
    /// Mémoire visée (`RAMSIZ` vérifié par le programme).
    pub memory: Memory,
    /// Sprites (frames encodées).
    pub sprites: &'a [SpriteFrames],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// `COLBK`, `COLPF0`, `COLPF1`, `COLPF2` (ombres 712, 708, 709, 710).
    pub colours: [u8; 4],
    /// Affichages de l'exemple (`None` : pas d'exemple, `END` après la
    /// préparation).
    pub example: Option<&'a [Show]>,
    /// Titre (premier `REM`, ASCII).
    pub title: &'a str,
    /// Lignes `REM` d'aide (ASCII), après le titre.
    pub help: &'a [String],
    /// Message affiché si `RAMSIZ` est trop petit.
    pub memory_message: &'a str,
    /// Message affiché si la somme des `DATA` est fausse.
    pub data_message: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Lignes du programme.
    pub lines: Vec<Line>,
    /// Texte, fins de ligne `\n`.
    pub text: String,
    /// Fichier `.lst` (`ENTER`), fins de ligne `$9B`.
    pub lst: Vec<u8>,
    /// Programme tokenisé.
    pub tokenized: Tokenized,
    /// Fichier `.BAS` (`LOAD`).
    pub bas: Vec<u8>,
    /// Nouvelle valeur de `RAMTOP` (`POKE 106`), page multiple de 16.
    pub ram_top: u8,
    /// Adresse du bloc (`B`).
    pub base: u16,
    /// Bloc de code machine.
    pub block: Vec<u8>,
    /// Somme des octets du bloc (`C`).
    pub checksum: u32,
    /// Lignes de l'écran des bandes du fond de l'exemple.
    pub stripes: Option<(u32, u32)>,
    /// Ligne de la boucle finale (exemple) ou de `END`.
    pub end_line: u32,
    /// Première ligne `DATA`.
    pub data_line: u32,
    /// Début de la liste d'affichage après `GRAPHICS`.
    pub display_list: u16,
    /// Octets libres entre la fin du programme + [`STACK_MARGIN`] et la
    /// liste d'affichage.
    pub spare: usize,
}

/// Lignes `DATA` des octets `bytes`, numérotées à partir de `first` de
/// `step` en `step`, chacune d'au plus [`MAX_TEXT_LINE`] caractères.
fn data_lines(bytes: &[u8], first: u32, step: u32) -> Vec<Line> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<Line>| {
        if !cur.is_empty() {
            out.push(Line {
                number: first + step * out.len() as u32,
                stmts: vec![Stmt::Data(std::mem::take(cur))],
            });
        }
    };
    for b in bytes {
        let v = b.to_string();
        let number = first + step * out.len() as u32;
        let head = format!("{number} DATA ").len();
        if !cur.is_empty() && head + cur.len() + 1 + v.len() > MAX_TEXT_LINE {
            flush(&mut cur, &mut out);
        }
        if !cur.is_empty() {
            cur.push(',');
        }
        cur.push_str(&v);
    }
    flush(&mut cur, &mut out);
    out
}

/// Construit le programme, le bloc de code et les fichiers (voir le
/// module).
///
/// # Erreurs
/// Bloc invalide ([`block`]), numérotation au-delà de [`MAX_LINE`], ligne
/// trop longue, ou programme et bloc qui ne tiennent pas dans la mémoire
/// visée (programme de `$0800` + [`STACK_MARGIN`] octets au-delà de la
/// liste d'affichage de l'écran).
///
/// # Exemple
/// ```
/// use sprite_formats::basic::atari8::{Kind, Params, SpriteFrames, program};
/// use sprite_formats::native::atari8::Memory;
/// let kind = Kind::Players { double_line: false, multicolor: false };
/// let sprites = [SpriteFrames { name: "A".into(), frames: vec![vec![2, 0x18, 0x3C]] }];
/// let g = program(&Params {
///     kind,
///     memory: Memory::K64,
///     sprites: &sprites,
///     start: 10,
///     step: 10,
///     colours: [0, 0x28, 0xCA, 0x94],
///     example: None,
///     title: "DEMO",
///     help: &[],
///     memory_message: "64K",
///     data_message: "DATA",
/// })?;
/// assert_eq!(g.ram_top, 0x90); // RAMTOP abaissé de 4 Ko
/// assert_eq!(g.base, 0x9800); // au-dessus des 2 Ko des joueurs
/// assert!(g.text.contains("POKE 106,144:GRAPHICS 7+16"));
/// assert_eq!(*g.lst.last().unwrap(), 0x9B);
/// # Ok::<(), sprite_formats::FormatError>(())
/// ```
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    let top = ram_top(p.memory);
    let len = block_len(p.kind, p.sprites);
    let pm = usize::from(p.kind.pm_size());
    let blocks = (pm + len).div_ceil(0x1000).max(1);
    let screen = p.kind.screen();
    let room = usize::from(top) * 256;
    let t = (room / 256)
        .checked_sub(16 * blocks)
        .filter(|&t| t * 256 > usize::from(screen_size(screen)) + usize::from(VNTP))
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "bloc de code de {len} octets (et {pm} octets de joueurs) : ne tient pas sous {room} avec l'écran ; réduire les frames (option frames) ou viser 64 Ko (option memoire=64)"
            ))
        })?;
    let ram_top_page = t as u8;
    let base = (t * 256 + pm) as u16;
    let block = block(p.kind, base, ram_top_page, p.sprites)?;
    let checksum: u32 = block.iter().map(|&b| u32::from(b)).sum();
    let display_list = (t * 256) as u16 - screen_size(screen);
    let n = |v: u32| num(v);
    let poke = |a: u32, v: u32| Stmt::Poke(n(a), n(v));
    // Lignes (instructions) avant numérotation ; `None` = boucle finale.
    let mut items: Vec<Option<Vec<Stmt>>> = Vec::new();
    items.push(Some(vec![Stmt::Rem(p.title.to_owned())]));
    // Toutes les variables créées dès la deuxième ligne : voir la
    // documentation du module (défaut de la révision B).
    let mut vars = vec![
        Stmt::Let('B', n(u32::from(base))),
        Stmt::Let('C', n(0)),
        Stmt::Let('I', n(0)),
        Stmt::Let('A', n(0)),
    ];
    if p.example.is_some() || matches!(p.kind, Kind::Players { .. }) {
        vars.push(Stmt::Let('R', n(0)));
    }
    items.push(Some(vars));
    items.extend(p.help.iter().map(|h| Some(vec![Stmt::Rem(h.clone())])));
    items.push(Some(vec![
        Stmt::If(vec![
            Tok::Call(Func::Peek),
            Tok::Num(740),
            Tok::Close,
            Tok::Lt,
            Tok::Num(u32::from(top)),
        ]),
        Stmt::Print(p.memory_message.to_owned()),
        Stmt::End,
    ]));
    items.push(Some(vec![
        poke(106, t as u32),
        Stmt::Graphics(vec![
            Tok::Num(graphics_number(screen)),
            Tok::Plus,
            Tok::Num(16),
        ]),
    ]));
    items.push(Some(vec![
        Stmt::For('I', n(0), n(block.len() as u32 - 1)),
        Stmt::Read('A'),
        Stmt::Poke(vec![Tok::Var('B'), Tok::Plus, Tok::Var('I')], var('A')),
        Stmt::Let('C', vec![Tok::Var('C'), Tok::Plus, Tok::Var('A')]),
        Stmt::Next('I'),
    ]));
    items.push(Some(vec![
        Stmt::If(vec![Tok::Var('C'), Tok::Ne, Tok::Num(checksum)]),
        Stmt::Print(p.data_message.to_owned()),
        Stmt::End,
    ]));
    items.push(Some(
        [712, 708, 709, 710]
            .iter()
            .zip(p.colours)
            .map(|(&a, c)| poke(a, u32::from(c)))
            .collect(),
    ));
    if let Kind::Players {
        double_line,
        multicolor,
    } = p.kind
    {
        let prior = if multicolor { 0x21 } else { 0x11 };
        items.push(Some(vec![
            poke(54279, t as u32),
            Stmt::Let('R', usr(&[var('B')])),
            poke(623, prior),
            poke(53277, 3),
            poke(559, if double_line { 46 } else { 62 }),
        ]));
    }
    let mut stripes = None;
    match p.example {
        Some(shows) => {
            let heights: Vec<u32> = shows
                .iter()
                .map(|s| {
                    let (sprite, frame) = match *s {
                        Show::Bitmap { sprite, frame, .. } | Show::Player { sprite, frame, .. } => {
                            (sprite, frame)
                        }
                    };
                    p.sprites
                        .get(usize::from(sprite))
                        .and_then(|s| s.frames.get(usize::from(frame)))
                        .and_then(|f| f.first())
                        .map_or(0, |&h| u32::from(h))
                })
                .collect();
            stripes = stripe_rows(p.kind, shows, &heights);
            if let Some((a, b)) = stripes {
                let colours = if screen.ppb == 8 { 2 } else { 4 };
                items.push(Some(vec![
                    Stmt::For('I', n(a), n(b)),
                    Stmt::Color(vec![
                        Tok::Var('I'),
                        Tok::Minus,
                        Tok::Call(Func::Int),
                        Tok::Var('I'),
                        Tok::Div,
                        Tok::Num(colours),
                        Tok::Close,
                        Tok::Times,
                        Tok::Num(colours),
                    ]),
                    Stmt::Plot(n(0), var('I')),
                    Stmt::Drawto(n(screen.width - 1), var('I')),
                    Stmt::Next('I'),
                ]));
            }
            for s in shows {
                items.push(Some(match *s {
                    Show::Bitmap {
                        sprite,
                        frame,
                        x,
                        y,
                    } => vec![Stmt::Let(
                        'R',
                        usr(&[
                            var('B'),
                            n(sprite.into()),
                            n(frame.into()),
                            n(x.into()),
                            n(y.into()),
                        ]),
                    )],
                    Show::Player {
                        sprite,
                        frame,
                        object,
                        x,
                        y,
                        size,
                        colours,
                    } => {
                        let mut v = Vec::new();
                        let o = u32::from(object);
                        if object == 4 {
                            v.push(poke(711, colours[0].into()));
                            v.push(poke(53260, 0));
                        } else {
                            v.push(poke(704 + o, colours[0].into()));
                            v.push(poke(53256 + o, size.into()));
                            if matches!(
                                p.kind,
                                Kind::Players {
                                    multicolor: true,
                                    ..
                                }
                            ) {
                                v.push(poke(705 + o, colours[1].into()));
                                v.push(poke(53257 + o, size.into()));
                            }
                        }
                        v.push(Stmt::Let(
                            'R',
                            usr(&[
                                var('B'),
                                n(sprite.into()),
                                n(frame.into()),
                                n(o),
                                n(x.into()),
                                n(y.into()),
                            ]),
                        ));
                        v
                    }
                }));
            }
            items.push(None);
        }
        None => items.push(Some(vec![Stmt::End])),
    }
    let number_of = |i: usize| p.start + p.step * i as u32;
    let end_index = items.len() - 1;
    let data_line = number_of(items.len());
    let mut lines: Vec<Line> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| Line {
            number: number_of(i),
            stmts: item.unwrap_or_else(|| vec![poke(77, 0), Stmt::Goto(number_of(i))]),
        })
        .collect();
    lines.extend(data_lines(&block, data_line, p.step));
    let last = lines.last().map_or(0, |l| l.number);
    if p.start > MAX_LINE || last > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numérotation : {} lignes de {} en {} dépassent {MAX_LINE}",
            lines.len(),
            p.start,
            p.step
        )));
    }
    let text = listing(&lines);
    if let Some(long) = text.lines().find(|l| l.len() > MAX_TEXT_LINE) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de plus de {MAX_TEXT_LINE} caractères : {long}"
        )));
    }
    let tokenized = tokenize(&lines)?;
    let need = usize::from(VNTP) + tokenized.memory().len() + STACK_MARGIN;
    if need > usize::from(display_list) {
        return Err(FormatError::Unsupported(tr!(
            "mémoire insuffisante : programme BASIC de {} octets en {} (et {STACK_MARGIN} octets de pile) au-delà de l'écran GRAPHICS {} en {} ({} octets de trop, bloc de {len} octets en {base}) ; réduire les frames (option frames) ou viser 64 Ko (option memoire=64)",
            tokenized.memory().len(),
            VNTP,
            graphics_number(screen),
            display_list,
            need - usize::from(display_list)
        )));
    }
    Ok(Generated {
        lst: lst_file(&lines),
        bas: tokenized.save_file(),
        end_line: number_of(end_index),
        lines,
        text,
        tokenized,
        ram_top: ram_top_page,
        base,
        block,
        checksum,
        stripes,
        data_line,
        display_list,
        spare: usize::from(display_list) - need,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// vasm6502_oldstyle (`VASM6502`, `PATH`, puis `~/Logiciels/vbcc/bin`).
    fn vasm() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("VASM6502") {
            return Some(p.into());
        }
        if std::process::Command::new("vasm6502_oldstyle")
            .arg("-v")
            .output()
            .is_ok()
        {
            return Some("vasm6502_oldstyle".into());
        }
        let p = std::path::Path::new(&std::env::var("HOME").ok()?)
            .join("Logiciels/vbcc/bin/vasm6502_oldstyle");
        p.exists().then_some(p)
    }

    /// Assemble [`code_source`] en `org` ; binaire jusqu'à `abu_table`.
    fn assemble(vasm: &std::path::Path, kind: Kind, org: u16, tag: &str) -> Vec<u8> {
        let dir =
            std::env::temp_dir().join(format!("atari-bas-{tag}-{org}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("b.s"),
            format!("        org ${org:04X}\n{}", code_source(kind)),
        )
        .unwrap();
        let r = std::process::Command::new(vasm)
            .args(["-quiet", "-Fbin", "-o", "b.bin", "b.s"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let bin = std::fs::read(dir.join("b.bin")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        bin
    }

    /// Binaire en `ORG 0` et positions à reloger, déduits de deux
    /// assemblages (`$2000` et `$3234`) ; panique sur tout autre écart.
    fn relocatable(vasm: &std::path::Path, kind: Kind, tag: &str) -> (Vec<u8>, Vec<usize>) {
        let a = assemble(vasm, kind, 0x2000, tag);
        let b = assemble(vasm, kind, 0x3234, tag);
        assert_eq!(a.len(), b.len());
        let mut out = a.clone();
        let mut reloc = Vec::new();
        let mut i = 0;
        while i < a.len() {
            if a[i] == b[i] {
                i += 1;
                continue;
            }
            let wa = u16::from_le_bytes([a[i], a[i + 1]]);
            let wb = u16::from_le_bytes([b[i], b[i + 1]]);
            assert_eq!(wb.wrapping_sub(wa), 0x1234, "{tag} : écart en {i}");
            out[i..i + 2].copy_from_slice(&(wa - 0x2000).to_le_bytes());
            reloc.push(i);
            i += 2;
        }
        (out, reloc)
    }

    fn kinds() -> Vec<(&'static str, Kind)> {
        let b = |m| Kind::Bitmap(Bitmap::of_mode(m).unwrap());
        vec![
            ("GR7", b("sw-gr7")),
            ("GR15", b("sw-gr15")),
            ("GR8", b("sw-gr8")),
            (
                "PM",
                Kind::Players {
                    double_line: false,
                    multicolor: false,
                },
            ),
        ]
    }

    /// Affiche les constantes `CODE_*` et `RELOC_*` (après une modification
    /// des sources) : `cargo test -p sprite-formats print_code_constants --
    /// --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_code_constants() {
        let vasm = vasm().expect("vasm6502_oldstyle");
        for (tag, kind) in kinds() {
            let (bin, reloc) = relocatable(&vasm, kind, tag);
            println!("pub const CODE_{tag}: [u8; {}] = [", bin.len());
            for chunk in bin.chunks(16) {
                let v: Vec<String> = chunk.iter().map(|x| format!("0x{x:02X}")).collect();
                println!("    {},", v.join(", "));
            }
            println!("];");
            println!("pub const RELOC_{tag}: [usize; {}] = [", reloc.len());
            for chunk in reloc.chunks(20) {
                let v: Vec<String> = chunk.iter().map(usize::to_string).collect();
                println!("    {},", v.join(", "));
            }
            println!("];");
        }
    }

    /// Les binaires embarqués sont ceux de vasm (si vasm est installé),
    /// relogés à une autre adresse.
    #[test]
    fn blob_matches_vasm() {
        let Some(vasm) = vasm() else {
            eprintln!("vasm6502_oldstyle absent : binaires non comparés");
            return;
        };
        for (tag, kind) in kinds() {
            let (bin, reloc) = relocatable(&vasm, kind, tag);
            let (ours, our_reloc) = code(kind);
            assert_eq!(ours, &bin[..], "{tag}");
            assert_eq!(our_reloc, &reloc[..], "{tag}");
            let at = assemble(&vasm, kind, 0x9123, tag);
            let s = [SpriteFrames {
                name: "A".into(),
                frames: vec![vec![1, 2]],
            }];
            let b = block(kind, 0x9123, 0x88, &s).unwrap();
            let mut want = at.clone();
            if matches!(kind, Kind::Players { .. }) {
                want[3] = 0x88;
            }
            assert_eq!(&b[..at.len()], &want[..], "{tag}");
        }
    }
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn numbers_as_measured() {
        // Valeurs relevées dans la mémoire du programme tapé (MAME).
        assert_eq!(number(16), [0x40, 0x16, 0, 0, 0, 0]);
        assert_eq!(number(160), [0x41, 0x01, 0x60, 0, 0, 0]);
        assert_eq!(number(1536), [0x41, 0x15, 0x36, 0, 0, 0]);
        assert_eq!(number(36864), [0x42, 0x03, 0x68, 0x64, 0, 0]);
        assert_eq!(number(177_987), [0x42, 0x17, 0x79, 0x87, 0, 0]);
        assert_eq!(number(5), [0x40, 0x05, 0, 0, 0, 0]);
    }

    /// Lignes du cas `gr15` de `sprite-verify atari-basic`, et leurs octets
    /// relus dans la mémoire de MAME après la frappe (BASIC révision B).
    #[test]
    fn tokens_match_typed_memory() {
        let n = num;
        let lines = vec![
            Line {
                number: 20,
                stmts: vec![
                    Stmt::Let('B', n(36864)),
                    Stmt::Let('C', n(0)),
                    Stmt::Let('I', n(0)),
                    Stmt::Let('A', n(0)),
                    Stmt::Let('R', n(0)),
                ],
            },
            Line {
                number: 40,
                stmts: vec![Stmt::Rem(
                    "R : 0 AFFICHE, 1 HORS ECRAN, 2 INCONNU, 3 ARGUMENTS".into(),
                )],
            },
            Line {
                number: 50,
                stmts: vec![
                    Stmt::If(vec![
                        Tok::Call(Func::Peek),
                        Tok::Num(740),
                        Tok::Close,
                        Tok::Lt,
                        Tok::Num(160),
                    ]),
                    Stmt::Print("64 KO DE MEMOIRE REQUIS".into()),
                    Stmt::End,
                ],
            },
            Line {
                number: 60,
                stmts: vec![
                    Stmt::Poke(n(106), n(144)),
                    Stmt::Graphics(vec![Tok::Num(15), Tok::Plus, Tok::Num(16)]),
                ],
            },
            Line {
                number: 70,
                stmts: vec![
                    Stmt::For('I', n(0), n(1984)),
                    Stmt::Read('A'),
                    Stmt::Poke(vec![Tok::Var('B'), Tok::Plus, Tok::Var('I')], var('A')),
                    Stmt::Let('C', vec![Tok::Var('C'), Tok::Plus, Tok::Var('A')]),
                    Stmt::Next('I'),
                ],
            },
            Line {
                number: 80,
                stmts: vec![
                    Stmt::If(vec![Tok::Var('C'), Tok::Ne, Tok::Num(177_987)]),
                    Stmt::Print("ERREUR DANS LES DATA".into()),
                    Stmt::End,
                ],
            },
            Line {
                number: 100,
                stmts: vec![
                    Stmt::For('I', n(6), n(21)),
                    Stmt::Color(vec![
                        Tok::Var('I'),
                        Tok::Minus,
                        Tok::Call(Func::Int),
                        Tok::Var('I'),
                        Tok::Div,
                        Tok::Num(4),
                        Tok::Close,
                        Tok::Times,
                        Tok::Num(4),
                    ]),
                    Stmt::Plot(n(0), var('I')),
                    Stmt::Drawto(n(159), var('I')),
                    Stmt::Next('I'),
                ],
            },
            Line {
                number: 110,
                stmts: vec![Stmt::Let('R', usr(&[var('B'), n(0), n(0), n(8), n(6)]))],
            },
            Line {
                number: 140,
                stmts: vec![Stmt::Poke(n(77), n(0)), Stmt::Goto(140)],
            },
        ];
        let text = listing(&lines);
        assert!(text.starts_with("20 B=36864:C=0:I=0:A=0:R=0\n40 REM R : 0"));
        assert!(text.contains("\n70 FOR I=0 TO 1984:READ A:POKE B+I,A:C=C+A:NEXT I\n"));
        assert!(
            text.contains("\n100 FOR I=6 TO 21:COLOR I-INT(I/4)*4:PLOT 0,I:DRAWTO 159,I:NEXT I\n")
        );
        assert!(text.ends_with("\n110 R=USR(B,0,0,8,6)\n140 POKE 77,0:GOTO 140\n"));
        let t = tokenize(&lines).unwrap();
        assert_eq!(t.names, hex("c2c3c9c1d200"));
        assert_eq!(
            t.values,
            hex("00000000000000000001000000000000000200000000000000030000000000000004000000000000")
        );
        let measured = [
            "14003f0f36802d0e420368640000141b36812d0e000000000000142736822d0e000000000000143336832d0e000000000000143f36842d0e00000000000016",
            "280039390052203a203020414646494348452c203120484f525320454352414e2c203220494e434f4e4e552c203320415247554d454e54539b",
            "3200371807463a0e4107400000002c200e4101600000001b34200f173634204b4f204445204d454d4f4952452052455155495314371516",
            "3c0027151f0e410106000000120e41014400000014272b0e401500000000250e40160000000016",
            "46002f1708822d0e000000000000190e411984000000141b228314231f8025821283142b36812d812583142f098216",
            "50002b0f07811e0e4217798700001b28200f144552524555522044414e53204c45532044415441142b1516",
            "64004c1708822d0e400600000000190e4021000000001430038226503a82270e4004000000002c240e400400000000143c2c0e000000000000128214482f0e4101590000001282144c098216",
            // Même ligne relue sous le numéro 100 (premier essai).
            "6e002c2c36842d3f3a803c0e0000000000003c0e0000000000003c0e4008000000003c0e4006000000002c16",
            "8c001f151f0e407700000000120e000000000000141f0a0e41014000000016",
        ];
        assert_eq!(t.statements, hex(&measured.concat()));
        // Pointeurs et en-tête du fichier de SAVE (relatifs à LOMEM).
        let m = t.memory();
        assert_eq!(m.len(), 6 + 40 + t.statements.len() + 3);
        let bas = t.save_file();
        let words: Vec<usize> = (0..7)
            .map(|i| usize::from(u16::from_le_bytes([bas[2 * i], bas[2 * i + 1]])))
            .collect();
        let stmcur = 0x12E + t.statements.len();
        assert_eq!(
            words,
            vec![0, 0x100, 0x105, 0x106, 0x12E, stmcur, stmcur + 3]
        );
        assert_eq!(&bas[14..], &m[..]);
        assert!(bas.ends_with(&DIRECT_LINE));
    }

    #[test]
    fn tokenize_refuses_bad_lines() {
        let rem = |n| Line {
            number: n,
            stmts: vec![Stmt::Rem("X".into())],
        };
        assert!(tokenize(&[rem(20), rem(10)]).is_err());
        assert!(tokenize(&[rem(MAX_LINE + 1)]).is_err());
        let if_last = Line {
            number: 10,
            stmts: vec![Stmt::If(num(1))],
        };
        assert!(tokenize(&[if_last]).is_err());
        let rem_first = Line {
            number: 10,
            stmts: vec![Stmt::Rem("X".into()), Stmt::End],
        };
        assert!(tokenize(&[rem_first]).is_err());
    }

    fn bitmap_sprites() -> Vec<SpriteFrames> {
        // Frame atari-bitmap minimale : hauteur 1, quatre entrées de
        // décalage (largeur 1, données en 13), masque et données.
        let mut f = vec![1u8];
        for _ in 0..4 {
            f.extend_from_slice(&[1, 13, 0]);
        }
        f.extend_from_slice(&[0x00, 0xFF]);
        vec![SpriteFrames {
            name: "S".into(),
            frames: vec![f.clone(), f],
        }]
    }

    fn params<'a>(
        kind: Kind,
        memory: Memory,
        sprites: &'a [SpriteFrames],
        example: Option<&'a [Show]>,
        help: &'a [String],
    ) -> Params<'a> {
        Params {
            kind,
            memory,
            sprites,
            start: 10,
            step: 10,
            colours: [0, 0x28, 0xCA, 0x94],
            example,
            title: "TITRE",
            help,
            memory_message: "MEMOIRE",
            data_message: "DATA",
        }
    }

    /// Défaut de la révision B (documentation du module) : toutes les
    /// variables naissent à la deuxième ligne, et aucun déplacement de
    /// mémoire pendant la frappe dans l'ordre n'est un multiple de 256.
    #[test]
    fn variables_created_early() {
        let gr15 = Bitmap::of_mode("sw-gr15").unwrap();
        let sprites = bitmap_sprites();
        let shows = bitmap_placements(gr15, &[(4, 1, 2)]);
        let players = vec![SpriteFrames {
            name: "J".into(),
            frames: vec![vec![2, 0x81, 0x42]],
        }];
        let pshows = pm_placements(false, false, &[(0, 0, 2, [0x1A, 0])]);
        let help = vec!["AIDE".to_owned(); 3];
        for (kind, sp, ex) in [
            (Kind::Bitmap(gr15), &sprites, Some(&shows[..])),
            (Kind::Bitmap(gr15), &sprites, None),
            (
                Kind::Players {
                    double_line: false,
                    multicolor: false,
                },
                &players,
                Some(&pshows[..]),
            ),
        ] {
            let g = program(&params(kind, Memory::K64, sp, ex, &help)).unwrap();
            let early = tokenize(&g.lines[..2]).unwrap();
            assert_eq!(early.names, g.tokenized.names);
            // Frappe dans l'ordre : création des variables à la ligne 2
            // (nom puis valeur), puis ajouts en fin de table (ligne
            // directe seule déplacée).
            let first = tokenize(&g.lines[..1]).unwrap().statements.len();
            let vars = early.values.len() / 8;
            for k in 0..vars {
                let name_move = 1 + 8 * k + first + DIRECT_LINE.len();
                let value_move = first + DIRECT_LINE.len();
                assert!(name_move < 256 && value_move < 256, "{kind:?}");
            }
            assert_eq!(
                g.text.lines().nth(1).map(|l| l.starts_with("20 B=")),
                Some(true)
            );
        }
    }

    #[test]
    fn program_layout_and_limits() {
        let gr15 = Bitmap::of_mode("sw-gr15").unwrap();
        let sprites = bitmap_sprites();
        let shows = bitmap_placements(gr15, &[(4, 1, 2)]);
        let g = program(&params(
            Kind::Bitmap(gr15),
            Memory::K64,
            &sprites,
            Some(&shows),
            &[],
        ))
        .unwrap();
        // RAMTOP abaissé de 4 Ko, bloc en RAMTOP × 256, écran en dessous.
        assert_eq!(g.ram_top, 0x90);
        assert_eq!(g.base, 0x9000);
        assert_eq!(g.display_list, 0x9000 - 0x1FCA);
        assert!(g.text.contains("POKE 106,144:GRAPHICS 15+16"));
        assert!(g.text.lines().all(|l| l.len() <= MAX_TEXT_LINE));
        assert_eq!(
            g.lst,
            g.text
                .replace('\n', "\u{9B}")
                .chars()
                .map(|c| c as u8)
                .collect::<Vec<_>>()
        );
        let sum: u32 = g.block.iter().map(|&b| u32::from(b)).sum();
        assert_eq!(sum, g.checksum);
        // Boucle finale, puis DATA.
        let end = format!("{} POKE 77,0:GOTO {}", g.end_line, g.end_line);
        assert!(g.text.contains(&end));
        assert!(g.data_line > g.end_line);
        // 16 Ko : RAMTOP $40 abaissé à $30 ; GRAPHICS 7 (GRAPHICS 15 ne
        // laisse qu'environ 2 Ko au programme, voir le test suivant).
        let gr7 = Bitmap::of_mode("sw-gr7").unwrap();
        let g16 = program(&params(Kind::Bitmap(gr7), Memory::K16, &sprites, None, &[])).unwrap();
        assert_eq!(g16.ram_top, 0x30);
        assert!(g16.text.contains("IF PEEK(740)<64 THEN"));
        assert!(g16.text.contains("POKE 106,48:GRAPHICS 7+16"));
        assert!(g16.text.lines().any(|l| l.ends_with(" END")));
        // Joueurs : PMBASE = RAMTOP, bloc au-dessus des 2 Ko (1 Ko en
        // double ligne).
        let players = vec![SpriteFrames {
            name: "J".into(),
            frames: vec![vec![2, 0x81, 0x42]],
        }];
        for (double_line, offset) in [(false, 0x800), (true, 0x400)] {
            let kind = Kind::Players {
                double_line,
                multicolor: false,
            };
            let g = program(&params(kind, Memory::K16, &players, None, &[])).unwrap();
            assert_eq!(usize::from(g.base), usize::from(g.ram_top) * 256 + offset);
            assert!(
                g.text
                    .contains(&format!("POKE 54279,{}:R=USR(B)", g.ram_top))
            );
        }
    }

    #[test]
    fn program_refuses_what_does_not_fit() {
        let gr8 = Bitmap::of_mode("sw-gr8").unwrap();
        // Grande frame : 40 octets × 100 lignes × 2 (masque, données).
        let mut big = vec![100u8];
        for _ in 0..4 {
            big.extend_from_slice(&[40, 13, 0]);
        }
        big.resize(13 + 8000, 0x55);
        let sprites = vec![SpriteFrames {
            name: "G".into(),
            frames: vec![big; 2],
        }];
        let e = program(&params(Kind::Bitmap(gr8), Memory::K16, &sprites, None, &[]));
        assert!(e.is_err());
        // GRAPHICS 15 en 16 Ko : même une petite frame laisse le programme
        // déborder sur la liste d'affichage.
        let small = bitmap_sprites();
        let gr15 = Bitmap::of_mode("sw-gr15").unwrap();
        let shows = bitmap_placements(gr15, &[(4, 1, 2)]);
        let e = program(&params(
            Kind::Bitmap(gr15),
            Memory::K16,
            &small,
            Some(&shows),
            &[],
        ));
        assert!(e.is_err());
        // Numérotation au-delà de 32 767.
        let mut p = params(Kind::Bitmap(gr8), Memory::K64, &small, None, &[]);
        p.start = 32_000;
        p.step = 100;
        assert!(program(&p).is_err());
    }
}
