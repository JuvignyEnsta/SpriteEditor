//! SAM Coupé : tokenisation d'un programme SAM BASIC et disquette `.mgt`
//! (SAMDOS) qui le lance seule.
//!
//! Référence : `[sam-basic]` dans `docs/hardware/verification.md` (*SAM
//! Coupé Technical Manual* v3.0 : codes des mots-clés, format d'une ligne,
//! en-tête de fichier, répertoire SAMDOS ; vérifiés sur des fichiers
//! **enregistrés par la ROM 3.0** dans SimCoupe, repris comme vecteurs de
//! test).
//!
//! **Ligne** : numéro (16 bits, **poids fort d'abord**), longueur du texte
//! terminateur compris (16 bits, poids faible d'abord), texte, `0D` ; le
//! programme se termine par `FF`. **Mots-clés** : `85`–`FE` sur un octet
//! (instructions et qualificatifs), `FF` suivi de `3B`–`84` pour les
//! fonctions et les opérateurs `MOD`, `DIV`, `BOR`, `BAND`, `OR`, `AND`,
//! `<>`, `<=`, `>=`. Un mot-clé suivi d'une lettre n'en est pas un ; `IF`
//! s'écrit `D8` (forme courte : `THEN` suivi d'instructions sur la même
//! ligne, la seule produite ici). **Nombres** : le texte, puis `0E` et la
//! valeur sur 5 octets (entier `00 00 lo hi 00` jusqu'à 65 535, sinon
//! flottant exposant + mantisse comme sur le Spectrum). **Espaces** : la
//! ROM les retire, sauf après un nom (procédure) suivi d'un nom ou d'un
//! nombre. **Appel de procédure** : le nom est suivi de `0E FD FD` et d'un
//! pointeur sur la ligne `DEF PROC` (page `+$80`, adresse dans la section
//! C) ; la ROM ne le recalcule pas (« 29 Not understood » s'il est faux) :
//! il est calculé ici pour un programme chargé en `PROG = &5CD5`, adresse
//! de la ROM 3.0 avec SAMDOS.
//!
//! **Fichier BASIC** (type 16) : programme, zone des variables numériques
//! (les 92 octets qu'enregistre la ROM après le démarrage : 26 entrées
//! d'index et les variables cachées `XOS`, `YOS`, `XRG`, `YRG`), 512 octets
//! nuls (écart avant les chaînes). **Disquette** : 80 pistes × 2 faces × 10
//! secteurs de 512 octets, face 0 puis face 1 pour chaque piste ; le
//! répertoire occupe les pistes 0–3 (entrées de 256 octets) ; chaque
//! secteur de données porte 510 octets puis la piste et le secteur
//! suivants ; le fichier commence par un en-tête de 9 octets.

use crate::error::FormatError;

/// Fonctions et opérateurs, codés `FF` puis l'octet donné.
const FUNCTIONS: [(&str, u8); 62] = [
    ("PI", 0x3B),
    ("RND", 0x3C),
    ("POINT", 0x3D),
    ("FREE", 0x3E),
    ("LENGTH", 0x3F),
    ("ITEM", 0x40),
    ("ATTR", 0x41),
    ("FN", 0x42),
    ("BIN", 0x43),
    ("XMOUSE", 0x44),
    ("YMOUSE", 0x45),
    ("XPEN", 0x46),
    ("YPEN", 0x47),
    ("RAMTOP", 0x48),
    ("INSTR", 0x4A),
    ("INKEY$", 0x4B),
    ("SCREEN$", 0x4C),
    ("MEM$", 0x4D),
    ("PATH$", 0x4F),
    ("STRING$", 0x50),
    ("SIN", 0x53),
    ("COS", 0x54),
    ("TAN", 0x55),
    ("ASN", 0x56),
    ("ACS", 0x57),
    ("ATN", 0x58),
    ("LN", 0x59),
    ("EXP", 0x5A),
    ("ABS", 0x5B),
    ("SGN", 0x5C),
    ("SQR", 0x5D),
    ("INT", 0x5E),
    ("USR", 0x5F),
    ("IN", 0x60),
    ("PEEK", 0x61),
    ("DPEEK", 0x62),
    ("DVAR", 0x63),
    ("SVAR", 0x64),
    ("BUTTON", 0x65),
    ("EOF", 0x66),
    ("PTR", 0x67),
    ("UDG", 0x69),
    ("LEN", 0x6B),
    ("CODE", 0x6C),
    ("VAL$", 0x6D),
    ("VAL", 0x6E),
    ("TRUNC$", 0x6F),
    ("CHR$", 0x70),
    ("STR$", 0x71),
    ("BIN$", 0x72),
    ("HEX$", 0x73),
    ("USR$", 0x74),
    ("NOT", 0x76),
    ("MOD", 0x7A),
    ("DIV", 0x7B),
    ("BOR", 0x7C),
    ("BAND", 0x7E),
    ("OR", 0x7F),
    ("AND", 0x80),
    ("<>", 0x81),
    ("<=", 0x82),
    (">=", 0x83),
];

/// Instructions et qualificatifs sur un octet.
const WORDS: [(&str, u8); 111] = [
    ("USING", 0x85),
    ("WRITE", 0x86),
    ("AT", 0x87),
    ("TAB", 0x88),
    ("OFF", 0x89),
    ("WHILE", 0x8A),
    ("UNTIL", 0x8B),
    ("LINE", 0x8C),
    ("THEN", 0x8D),
    ("TO", 0x8E),
    ("STEP", 0x8F),
    ("DIR", 0x90),
    ("FORMAT", 0x91),
    ("ERASE", 0x92),
    ("MOVE", 0x93),
    ("SAVE", 0x94),
    ("LOAD", 0x95),
    ("MERGE", 0x96),
    ("VERIFY", 0x97),
    ("OPEN", 0x98),
    ("CLOSE", 0x99),
    ("CIRCLE", 0x9A),
    ("PLOT", 0x9B),
    ("LET", 0x9C),
    ("BLITZ", 0x9D),
    ("BORDER", 0x9E),
    ("CLS", 0x9F),
    ("PALETTE", 0xA0),
    ("PEN", 0xA1),
    ("PAPER", 0xA2),
    ("FLASH", 0xA3),
    ("BRIGHT", 0xA4),
    ("INVERSE", 0xA5),
    ("OVER", 0xA6),
    ("FATPIX", 0xA7),
    ("CSIZE", 0xA8),
    ("BLOCKS", 0xA9),
    ("MODE", 0xAA),
    ("GRAB", 0xAB),
    ("PUT", 0xAC),
    ("BEEP", 0xAD),
    ("SOUND", 0xAE),
    ("NEW", 0xAF),
    ("RUN", 0xB0),
    ("STOP", 0xB1),
    ("CONTINUE", 0xB2),
    ("CLEAR", 0xB3),
    ("GO TO", 0xB4),
    ("GO SUB", 0xB5),
    ("RETURN", 0xB6),
    ("REM", 0xB7),
    ("READ", 0xB8),
    ("DATA", 0xB9),
    ("RESTORE", 0xBA),
    ("PRINT", 0xBB),
    ("LPRINT", 0xBC),
    ("LIST", 0xBD),
    ("LLIST", 0xBE),
    ("DUMP", 0xBF),
    ("FOR", 0xC0),
    ("NEXT", 0xC1),
    ("PAUSE", 0xC2),
    ("DRAW", 0xC3),
    ("DEFAULT", 0xC4),
    ("DIM", 0xC5),
    ("INPUT", 0xC6),
    ("RANDOMIZE", 0xC7),
    ("DEF FN", 0xC8),
    ("DEF KEYCODE", 0xC9),
    ("DEF PROC", 0xCA),
    ("END PROC", 0xCB),
    ("RENUM", 0xCC),
    ("DELETE", 0xCD),
    ("REF", 0xCE),
    ("COPY", 0xCF),
    ("KEYIN", 0xD1),
    ("LOCAL", 0xD2),
    ("LOOP IF", 0xD3),
    ("DO", 0xD4),
    ("LOOP", 0xD5),
    ("EXIT IF", 0xD6),
    ("IF", 0xD8),
    ("ELSE", 0xDA),
    ("END IF", 0xDB),
    ("KEY", 0xDC),
    ("ON ERROR", 0xDD),
    ("ON", 0xDE),
    ("GET", 0xDF),
    ("OUT", 0xE0),
    ("POKE", 0xE1),
    ("DPOKE", 0xE2),
    ("RENAME", 0xE3),
    ("CALL", 0xE4),
    ("ROLL", 0xE5),
    ("SCROLL", 0xE6),
    ("SCREEN", 0xE7),
    ("DISPLAY", 0xE8),
    ("BOOT", 0xE9),
    ("LABEL", 0xEA),
    ("FILL", 0xEB),
    ("WINDOW", 0xEC),
    ("AUTO", 0xED),
    ("POP", 0xEE),
    ("RECORD", 0xEF),
    ("DEVICE", 0xF0),
    ("PROTECT", 0xF1),
    ("HIDE", 0xF2),
    ("ZAP", 0xF3),
    ("POW", 0xF4),
    ("BOOM", 0xF5),
    ("ZOOM", 0xF6),
];

const REM: u8 = 0xB7;
const THEN: u8 = 0x8D;
const ELSE: u8 = 0xDA;

/// Adresse linéaire du programme après le chargement (`PROG`, ROM 3.0 avec
/// SAMDOS ; relevée sur un fichier enregistré par la ROM).
pub const PROG: u32 = 0x5CD5;

/// Dernier numéro de ligne accepté (`FF` marque la fin du programme).
pub const MAX_LINE: u32 = 0xFEFF;

/// Zone des variables numériques enregistrée par la ROM 3.0 après le
/// démarrage (index des 26 lettres, variables cachées `XOS`, `YOS`, `XRG`,
/// `YRG` : origine 0, 0 et étendue 256 × 192).
pub const DEFAULT_NVARS: [u8; 92] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x19, 0x00,
    0x03, 0x00, 0xFF, 0xFF, 0x02, 0x08, 0x00, 0x6F, 0x73, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0xFF,
    0xFF, 0x72, 0x67, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x02, 0x08, 0x00, 0x6F, 0x73, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x02, 0xFF, 0xFF, 0x72, 0x67, 0x00, 0x00, 0x00, 0x01, 0x00,
];

/// Forme invisible d'un entier positif : `0E` puis 5 octets (forme
/// entière jusqu'à 65 535, flottant au-delà, exact sous 2³²).
fn number(n: u32) -> [u8; 6] {
    if n <= 0xFFFF {
        [0x0E, 0, 0, n as u8, (n >> 8) as u8, 0]
    } else {
        let e = 32 - n.leading_zeros();
        let m = (n << (32 - e)) & 0x7FFF_FFFF;
        let b = m.to_be_bytes();
        [0x0E, 0x80 + e as u8, b[0], b[1], b[2], b[3]]
    }
}

/// Mot-clé en tête de `up` (texte en majuscules) : le plus long, et pas un
/// mot-clé alphabétique suivi d'une lettre.
fn keyword(up: &[u8]) -> Option<(usize, Vec<u8>)> {
    let mut best: Option<(usize, Vec<u8>)> = None;
    let candidates = FUNCTIONS
        .iter()
        .map(|&(k, c)| (k, vec![0xFF, c]))
        .chain(WORDS.iter().map(|&(k, c)| (k, vec![c])));
    for (k, code) in candidates {
        let kb = k.as_bytes();
        if !up.starts_with(kb) {
            continue;
        }
        let alpha_end = kb.last().is_some_and(u8::is_ascii_alphabetic);
        if alpha_end && up.get(kb.len()).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        if best.as_ref().is_none_or(|(l, _)| kb.len() > *l) {
            best = Some((kb.len(), code));
        }
    }
    best
}

/// Tokenise le texte d'une ligne ; `procs` : noms de procédure et adresse
/// linéaire de leur ligne `DEF PROC` (ou `None` lors d'un premier passage).
fn crunch(text: &str, procs: &[(String, Option<u32>)]) -> Result<Vec<u8>, FormatError> {
    if !text.is_ascii() {
        return Err(FormatError::Unsupported(format!(
            "caractère hors du jeu ASCII du SAM : « {text} »"
        )));
    }
    let b = text.as_bytes();
    let up = text.to_ascii_uppercase().into_bytes();
    let mut out = Vec::with_capacity(b.len());
    let (mut i, mut ident, mut stmt) = (0, false, true);
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            let end = b[i + 1..]
                .iter()
                .position(|&x| x == b'"')
                .map_or(b.len(), |p| i + 2 + p);
            out.extend_from_slice(&b[i..end]);
            (i, ident, stmt) = (end, false, false);
            continue;
        }
        if c == b' ' {
            let j = i + b[i..].iter().take_while(|&&x| x == b' ').count();
            let next = b.get(j).copied();
            if ident
                && next.is_some_and(|n| n.is_ascii_alphanumeric())
                && keyword(&up[j..]).is_none()
            {
                out.push(b' ');
            }
            (i, ident) = (j, false);
            continue;
        }
        if c.is_ascii_digit() {
            let j = i + b[i..].iter().take_while(|x| x.is_ascii_digit()).count();
            if matches!(b.get(j), Some(b'.' | b'e' | b'E')) && !ident {
                return Err(FormatError::Unsupported(format!(
                    "nombre décimal non pris en charge : « {text} »"
                )));
            }
            let digits = &text[i..j];
            let n: u32 = digits
                .parse()
                .map_err(|_| FormatError::Unsupported(format!("nombre trop grand : {digits}")))?;
            out.extend_from_slice(digits.as_bytes());
            out.extend_from_slice(&number(n));
            (i, ident, stmt) = (j, false, false);
            continue;
        }
        if let Some((len, code)) = keyword(&up[i..]) {
            out.extend_from_slice(&code);
            i += len;
            ident = false;
            stmt = code == [THEN] || code == [ELSE];
            if code == [REM] {
                let rest = text[i..].strip_prefix(' ').unwrap_or(&text[i..]);
                out.extend_from_slice(rest.as_bytes());
                return Ok(out);
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let mut j = i + b[i..]
                .iter()
                .take_while(|x| x.is_ascii_alphanumeric() || **x == b'_')
                .count();
            if b.get(j) == Some(&b'$') {
                j += 1;
            }
            let name = &text[i..j];
            out.extend_from_slice(name.as_bytes());
            if let Some((_, at)) = procs.iter().find(|(p, _)| stmt && p == name) {
                // Pointeur sur la ligne DEF PROC : page + $80, adresse dans
                // la section C (&8000-&BFFF) ; provisoire au premier passage.
                let a = at.unwrap_or(0x4000 + 0x8000);
                let page = (a / 16384).saturating_sub(1) as u8;
                let off = 0x8000 + (a % 16384) as u16;
                out.extend_from_slice(&[0x0E, 0xFD, 0xFD, 0x80 | page]);
                out.extend_from_slice(&off.to_le_bytes());
            }
            (i, ident, stmt) = (j, true, false);
            continue;
        }
        out.push(c);
        i += 1;
        ident = false;
        stmt = c == b':';
    }
    Ok(out)
}

/// Lignes « numéro texte » de `program`, triées par numéro.
fn lines(program: &str) -> Result<Vec<(u32, &str)>, FormatError> {
    let mut out = Vec::new();
    for line in program.lines().filter(|l| !l.trim().is_empty()) {
        let line = line.trim_start();
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        let number: u32 = line[..digits]
            .parse()
            .map_err(|_| FormatError::Unsupported(format!("ligne sans numéro : « {line} »")))?;
        if number > MAX_LINE {
            return Err(FormatError::Unsupported(format!(
                "ligne {number} : le SAM BASIC s'arrête à {MAX_LINE}"
            )));
        }
        out.push((number, line[digits..].trim_start()));
    }
    out.sort_by_key(|(n, _)| *n);
    if out.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(FormatError::Unsupported("numéro de ligne en double".into()));
    }
    Ok(out)
}

/// Programme tokenisé, `FF` final compris. `procs` : noms des procédures
/// définies par `DEF PROC` dans le programme, dont les appels reçoivent le
/// pointeur caché sur leur définition (programme chargé en [`PROG`]).
///
/// # Erreurs
/// Numéro de ligne absent, en double ou au-delà de [`MAX_LINE`], caractère
/// non ASCII, nombre décimal, procédure appelée sans `DEF PROC`.
pub fn tokenize(program: &str, procs: &[&str]) -> Result<Vec<u8>, FormatError> {
    let lines = lines(program)?;
    let mut table: Vec<(String, Option<u32>)> =
        procs.iter().map(|p| ((*p).to_owned(), None)).collect();
    // Premier passage : positions des lignes (les pointeurs ont une taille
    // fixe), puis adresses des DEF PROC.
    let mut at = PROG;
    for (_, text) in &lines {
        let body = crunch(text, &table)?;
        let upper = text.to_ascii_uppercase();
        if let Some(rest) = upper.strip_prefix("DEF PROC") {
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if let Some(e) = table
                .iter_mut()
                .find(|(p, _)| p.eq_ignore_ascii_case(&name))
            {
                e.1 = Some(at);
            }
        }
        at += 4 + body.len() as u32 + 1;
    }
    if let Some((p, _)) = table.iter().find(|(_, a)| a.is_none()) {
        return Err(FormatError::Unsupported(format!(
            "procédure « {p} » appelée sans DEF PROC"
        )));
    }
    let mut out = Vec::new();
    for (n, text) in &lines {
        let mut body = crunch(text, &table)?;
        body.push(0x0D);
        out.extend_from_slice(&(*n as u16).to_be_bytes());
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend(body);
    }
    out.push(0xFF);
    Ok(out)
}

/// Longueur au format « page » de la ROM : nombre de pages de 16 Kio, puis
/// reste (poids faible, poids fort + `$80`).
fn page_form(n: usize) -> [u8; 3] {
    let rest = n % 16384;
    [(n / 16384) as u8, rest as u8, (rest >> 8) as u8 | 0x80]
}

/// Taille d'une image MGT (80 pistes, 2 faces, 10 secteurs de 512 octets).
pub const MGT_SIZE: usize = 819_200;

/// Position d'un secteur dans l'image (`track` : bit 7 = face 1 ; secteurs
/// numérotés à partir de 1).
fn sector_at(track: u8, sector: u8) -> usize {
    ((usize::from(track & 0x7F) * 2 + usize::from(track >> 7)) * 10 + usize::from(sector) - 1) * 512
}

/// Disquette `.mgt` contenant un seul fichier SAM BASIC `name` (10
/// caractères au plus) : le programme tokenisé, la zone des variables
/// numériques par défaut et l'écart de 512 octets ; `autorun` : numéro de
/// la ligne lancée après le chargement (un nom commençant par « auto » est
/// chargé au démarrage du DOS).
///
/// # Erreurs
/// Nom vide ou trop long, fichier plus grand que la disquette.
pub fn mgt(name: &str, program: &[u8], autorun: Option<u16>) -> Result<Vec<u8>, FormatError> {
    if name.is_empty() || name.len() > 10 || !name.is_ascii() {
        return Err(FormatError::Unsupported(format!(
            "nom de fichier SAMDOS « {name} » : 1 à 10 caractères ASCII"
        )));
    }
    let mut data = program.to_vec();
    data.extend_from_slice(&DEFAULT_NVARS);
    data.extend_from_slice(&[0; 512]);
    let (plen, nlen, glen) = (
        program.len(),
        program.len() + DEFAULT_NVARS.len(),
        data.len(),
    );
    // En-tête : type, longueur MOD 16 Kio, adresse (section C, page 0 :
    // PROG), 2 octets inutilisés, pages, page de départ.
    let header = [
        0x10,
        glen as u8,
        ((glen % 16384) >> 8) as u8,
        0xD5,
        0x9C,
        0xFF,
        0xFF,
        (glen / 16384) as u8,
        0,
    ];
    let mut file = header.to_vec();
    file.extend(data);
    let sectors = file.len().div_ceil(510);
    if sectors > 1560 {
        return Err(FormatError::Unsupported(format!(
            "fichier de {} octets : trop gros pour une disquette SAMDOS",
            file.len()
        )));
    }
    let mut img = vec![0u8; MGT_SIZE];
    let mut e = [0u8; 256];
    e[0] = 0x10;
    e[1..11].copy_from_slice(format!("{name:<10}").as_bytes());
    e[11..13].copy_from_slice(&(sectors as u16).to_be_bytes());
    e[13] = 4;
    e[14] = 1;
    for k in 0..sectors {
        e[15 + k / 8] |= 1 << (k % 8);
    }
    e[211..220].copy_from_slice(&header);
    e[220] = 0x20;
    e[221..224].copy_from_slice(&page_form(plen));
    e[224..227].copy_from_slice(&page_form(nlen));
    e[227..230].copy_from_slice(&page_form(glen));
    e[230..236].copy_from_slice(&[0x20, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    e[237] = 0xD5;
    e[238] = 0x9C;
    e[239] = (glen / 16384) as u8;
    e[240] = glen as u8;
    e[241] = ((glen % 16384) >> 8) as u8;
    match autorun {
        Some(line) => {
            e[242] = 0;
            e[243..245].copy_from_slice(&line.to_le_bytes());
        }
        None => e[242..245].copy_from_slice(&[0xFF; 3]),
    }
    img[..256].copy_from_slice(&e);
    let (mut track, mut sector) = (4u8, 1u8);
    for (k, chunk) in file.chunks(510).enumerate() {
        let at = sector_at(track, sector);
        img[at..at + chunk.len()].copy_from_slice(chunk);
        sector += 1;
        if sector > 10 {
            sector = 1;
            track += 1;
            if track & 0x7F == 80 {
                track = 0x80;
            }
        }
        if k + 1 < sectors {
            img[at + 510] = track;
            img[at + 511] = sector;
        }
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Lignes saisies dans SimCoupe et enregistrées par la ROM 3.0
    /// (`SAVE "auto" LINE 10`) : octets relus sur la disquette.
    #[test]
    fn matches_rom_saved_lines() {
        let cases = [
            ("10 rem essai", "000a0700b765737361690d"),
            (
                "20 let a=32768: let b=-5: poke a+6,255",
                "001430009c613d33323736380e00000080003a9c623d2d350e00000500003ae1612b360e00000600002c3235350e0000ff00000d",
            ),
            (
                "40 for i=0 to 3: next i",
                "00281600c0693d300e00000000008e330e00000300003ac1690d",
            ),
            (
                "50 read d$,c: data \"3E01\",12",
                "00321700b864242c633ab92233453031222c31320e00000c00000d",
            ),
            ("60 call a: go to 10", "003c0d00e4613ab431300e00000a00000d"),
            ("70 def proc sprite n,x", "00460c00ca737072697465206e2c780d"),
            (
                "80 dpoke 32768,x: end proc",
                "00501100e233323736380e00000080002c783acb0d",
            ),
            (
                "100 clear 32767: mode 4: palette 0,0",
                "00642700b333323736370e0000ff7f003aaa340e00000400003aa0300e00000000002c300e00000000000d",
            ),
            (
                "120 for f=0 to 1: if f>9 then let f=0",
                "00782900c0663d300e00000000008e310e00000100003ad8663e390e00000900008d9c663d300e00000000000d",
            ),
            (
                "130 print \"erreur\";l: pause 13: next f",
                "00821900bb22657272657572223b6c3ac231330e00000d00003ac1660d",
            ),
        ];
        for (text, want) in cases {
            let got = tokenize(text, &[]).unwrap();
            assert_eq!(got[..got.len() - 1], hex(want)[..], "{text}");
        }
        // `<>` et THEN après un nom ; 65 536 en flottant.
        let got = tokenize("30 if a<>b then print \"ok\": stop", &[]).unwrap();
        assert_eq!(&got[4..10], &hex("d861ff81628d"));
        assert_eq!(number(65536), [0x0E, 0x91, 0, 0, 0, 0]);
        assert_eq!(number(65535), [0x0E, 0, 0, 0xFF, 0xFF, 0]);
    }

    /// Appel de procédure : pointeur caché sur la ligne DEF PROC, comme dans
    /// le programme enregistré par la ROM (ligne 70 en &5D76 → 80 76 9D).
    #[test]
    fn procedure_pointer() {
        let prog = "10 rem essai\n20 let a=32768: let b=-5: poke a+6,255\n30 if a<>b then print \"ok\";15: stop\n40 for i=0 to 3: next i\n50 read d$,c: data \"3E01\",12\n60 call a: go to 10\n70 def proc sprite n,x\n80 dpoke 32768,x: end proc\n90 sprite 1,2\n";
        let got = tokenize(prog, &["sprite"]).unwrap();
        let line90 = hex("005a1d007370726974650efdfd80");
        let at = got.windows(line90.len()).position(|w| w == line90).unwrap();
        // Ligne 30 plus courte d'un octet que celle de la ROM (15 au lieu de
        // 1.5) : la ligne 70 est en &5D75.
        assert_eq!(
            &got[at + line90.len()..at + line90.len() + 2],
            &[0x75, 0x9D]
        );
        assert!(tokenize("10 sprite 1", &["sprite"]).is_err());
        assert!(tokenize("10 print 1.5", &[]).is_err());
        assert!(tokenize("10 print \"é\"", &[]).is_err());
        assert!(tokenize("65280 rem", &[]).is_err());
        assert!(tokenize("10 rem\n10 rem", &[]).is_err());
        // Lignes triées.
        assert_eq!(&tokenize("20 cls\n10 cls", &[]).unwrap()[..2], &[0, 10]);
    }

    /// Entrée de répertoire et en-tête d'un fichier enregistré par la ROM
    /// (programme de 438 octets, lancé à la ligne 10).
    #[test]
    fn directory_entry_matches_rom() {
        let mut prog = vec![0u8; 437];
        prog.push(0xFF);
        let img = mgt("auto", &prog, Some(10)).unwrap();
        let want = hex("006175746f20202020202000030401");
        assert_eq!(&img[1..15], &want[1..]);
        assert_eq!(img[0], 0x10);
        let tail = hex("00101204d59cffff00002000b68100128200128420ffffffffff00d59c001204000a00");
        assert_eq!(&img[210..210 + tail.len()], &tail[..]);
        // Données : en-tête puis programme, chaînage des secteurs.
        let first = sector_at(4, 1);
        assert_eq!(&img[first..first + 9], &tail[1..10]);
        assert_eq!(&img[first + 510..first + 512], &[4, 2]);
        let last = sector_at(4, 3);
        assert_eq!(&img[last + 510..last + 512], &[0, 0]);
        assert_eq!(img.len(), MGT_SIZE);
        assert!(mgt("", &prog, None).is_err());
        assert!(mgt("nom_trop_long", &prog, None).is_err());
        assert_eq!(&mgt("x", &prog, None).unwrap()[242..245], &[0xFF; 3]);
    }
}
