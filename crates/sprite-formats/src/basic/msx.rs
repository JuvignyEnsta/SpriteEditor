//! MSX : programmes MSX-BASIC à **sprites matériels** (famille D).
//!
//! Le BASIC du MSX sait définir et placer les sprites du VDP :
//!
//! - `SCREEN m,t` choisit le mode d'écran et la taille des sprites (`t` :
//!   0 = 8×8, 1 = 8×8 agrandis, 2 = 16×16, 3 = 16×16 agrandis) ;
//! - `SPRITE$(n)=s$` copie le motif `s$` (8 ou 32 octets, mêmes octets que
//!   l'export `msx1-patterns`) dans la table des générateurs ;
//! - `PUT SPRITE plan,(x,y),couleur,motif` place un plan (0–31) ;
//! - MSX2 et suivants, modes 4 et plus (sprites en mode 2) : `COLOR
//!   SPRITE$(plan)=c$` écrit les 16 octets de couleur du plan (un par
//!   ligne, comme l'export `msx2-sprites`), et `COLOR=(i,r,g,b)` règle
//!   l'entrée `i` de la palette (composantes 0–7).
//!
//! Références : *MSX-BASIC 2.0 Reference Manual* et *MSX2 Technical
//! Handbook* (chapitre 2, instructions graphiques) ; vérification en
//! émulateur (`sprite-verify msx-basic`).
//!
//! Le programme charge les frames depuis des lignes `DATA` à somme de
//! contrôle (hexadécimal ou décimal, le plus court en caractères : le
//! BASIC conserve le texte des `DATA` tel quel). Chaque frame devient un
//! numéro de motif ; en mode 2, ses 16 octets de couleur vont dans
//! `C$(motif)`. Animer un sprite revient à changer le motif (et, en mode 2,
//! les couleurs) de son plan.
//!
//! **Forme composée** (mode `hw-composite`, dès qu'un sprite a plusieurs
//! plans) : un plan du VDP par couche, motifs rangés frame après frame, plan
//! de devant d'abord (motif = premier + N·frame + rang). Le sous-programme
//! « composer » place les plans `H` à `H+N-1` aux mêmes coordonnées : en
//! mode 1, `PUT SPRITE H+R,(X,Y),K(..),motif` (une couleur par plan, le
//! plus petit numéro devant) ; en mode 2, `COLOR SPRITE$(H+R)=C$(motif)`
//! puis `PUT SPRITE H+R,(X,Y),,motif`, le bit 6 (CC) des octets de couleur
//! combinant le plan par OU avec le plan à CC = 0 de numéro inférieur le
//! plus proche (*MSX2 Technical Handbook*, chapitre 2, tableau 2.11) : les
//! plans d'un sprite restent donc consécutifs, plan de base en tête. Les
//! programmes sans sprite de plusieurs plans gardent la forme simple, octet
//! pour octet.
//!
//! **Forme grille** (mode 1, grille × couches du TMS9918A, ADR-074, dès
//! qu'un sprite matériel est décalé) : chaque tuile occupée d'un plan est un
//! sprite du VDP ; les tableaux `DX()` et `DY()` donnent son décalage dans
//! l'image (×2 avec l'agrandissement) et « composer » place le sprite `H+R`
//! en `U = X + DX`, `V = (Y + DY) AND 255` (l'octet Y du VDP). Deux pièges
//! du TMS9918A y sont traités sprite par sprite : un `V` de **208**
//! arrêterait la table d'attributs (MSX2 Technical Handbook, ch. 4,
//! § 5.2.2 ; MSX Red Book, ch. 2) et devient **209** (sprite caché ; la
//! ligne 209 est sous l'écran dans les deux cas) ; un `U` au-delà de 255 (X
//! sur 8 bits) cache le sprite de la même façon. Un `X` négatif n'est pas
//! traité (bit EC laissé au BASIC, non vérifié).
//!
//! **Forme grille du mode 2** (grille × couches du V9938/V9958, ADR-075) :
//! même principe, avec `COLOR SPRITE$(H+R)=C$(M)` avant chaque `PUT
//! SPRITE` (chaque tuile a sa propre table de 16 octets de couleur, bit CC
//! compris) ; les sprites d'une case sont consécutifs, plan de base en tête,
//! si bien que les tuiles en OU suivent leur plan de base. En sprite mode 2,
//! c'est un `V` de **216 (&D8)** qui arrêterait la table d'attributs (MSX2
//! Technical Handbook, ch. 4, § 5.3.2) : il devient **217** (ligne 218, sous
//! les 212 lignes), comme un `U` au-delà de 255.

use super::{DataFormat, Program, data_payloads};
use crate::error::FormatError;
use sprite_i18n::{t, tr};

/// Sprite exporté : frames (motif de 8 ou 32 octets ; couleurs par ligne en
/// mode 2).
#[derive(Debug, Clone)]
pub struct SpriteData {
    /// Nom (ASCII) pour les commentaires.
    pub name: String,
    /// Motifs des frames.
    pub patterns: Vec<Vec<u8>>,
    /// Mode 2 : 16 octets de couleur par frame ; mode 1 : vide.
    pub colors: Vec<[u8; 16]>,
    /// Mode 1 : code couleur du sprite (1–15).
    pub color: u8,
    /// Plans d'un sprite **composé** (`hw-composite`), du plan de devant
    /// (plus petit numéro, prioritaire) à celui de derrière : en mode 1, la
    /// couleur de chaque plan (1–15) ; en mode 2, 0 (les couleurs et le bit
    /// CC sont dans les 16 octets de couleur de chaque motif). **Vide** pour
    /// un sprite simple. Dès qu'un sprite a des plans, tous doivent en avoir
    /// (un au moins) : `patterns` (et `colors` en mode 2) contient alors un
    /// motif par plan et par frame, frame après frame, plan de devant
    /// d'abord (motif du plan `r` de la frame `f` : premier motif +
    /// `f × plans + r`), et le programme fournit le sous-programme
    /// `composer`.
    pub planes: Vec<u8>,
    /// Grille × couches (mode 1, ADR-074 ; mode 2, ADR-075) : décalage `(dx, dy)` en pixels de
    /// l'image de chaque sprite matériel de `planes` (même ordre), sans
    /// l'agrandissement (le programme le double). **Vide** hors grille ; dès
    /// qu'un décalage est non nul, le programme prend la forme « grille ».
    pub offsets: Vec<(u16, u16)>,
}

impl SpriteData {
    /// Nombre de plans par frame (1 pour un sprite simple).
    pub fn plane_count(&self) -> usize {
        self.planes.len().max(1)
    }

    /// Nombre de frames.
    pub fn frame_count(&self) -> usize {
        self.patterns.len() / self.plane_count()
    }
}

/// Sprites du VDP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteMode {
    /// TMS9918 (MSX1) ou sprites mode 1 : une couleur par sprite.
    Mode1,
    /// V9938/V9958 (MSX2 et suivants), modes 4 et plus : une couleur par
    /// ligne, palette programmable.
    Mode2,
}

/// Exemple d'animation : premier sprite au centre de l'écran.
#[derive(Debug, Clone)]
pub struct Example {
    /// Images par seconde.
    pub fps: f32,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme des `DATA` (sinon la plus courte).
    pub data: Option<DataFormat>,
    /// Sprites des VDP.
    pub mode: SpriteMode,
    /// Mode d'écran (`SCREEN`).
    pub screen: u8,
    /// Côté des sprites (8 ou 16).
    pub size: u32,
    /// Sprites agrandis ×2.
    pub magnified: bool,
    /// Mode 2 : palette (r, g, b sur 0–7) des index 0 à 15.
    pub palette: Vec<(u8, u8, u8)>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Sprites.
    pub sprites: &'a [SpriteData],
    /// Titre (ASCII).
    pub title: &'a str,
}

/// Programme engendré.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte (une ligne BASIC par ligne, fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Premier motif de chaque sprite.
    pub first_patterns: Vec<u32>,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
    /// Ligne du sous-programme `composer` (programme à sprites composés).
    pub compose_line: Option<u32>,
}

/// Nombre de motifs disponibles pour un côté de sprite.
fn pattern_capacity(size: u32) -> usize {
    if size == 16 { 64 } else { 256 }
}

/// Engendre le programme.
///
/// # Erreurs
/// Taille de sprite autre que 8 ou 16, tailles de motif incohérentes, trop
/// de frames pour la table des motifs, mode d'écran incompatible, numéros
/// de ligne au-delà de 65 529.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.size != 8 && p.size != 16 {
        return Err(FormatError::Unsupported(tr!(
            "sprites de {0}×{0} (8×8 ou 16×16 attendus)",
            p.size
        )));
    }
    let pattern_len = if p.size == 16 { 32 } else { 8 };
    let frames: usize = p.sprites.iter().map(|s| s.patterns.len()).sum();
    if frames == 0 {
        return Err(FormatError::Unsupported(tr!("aucune frame à exporter")));
    }
    if frames > pattern_capacity(p.size) {
        return Err(FormatError::Unsupported(tr!(
            "{frames} frames : la table des motifs en contient {} en {1}×{1}",
            pattern_capacity(p.size),
            p.size
        )));
    }
    for s in p.sprites {
        if s.patterns.iter().any(|q| q.len() != pattern_len)
            || (p.mode == SpriteMode::Mode2 && s.colors.len() != s.patterns.len())
        {
            return Err(FormatError::Unsupported(tr!(
                "sprite « {} » : toutes les frames doivent mesurer {1}×{1}",
                s.name,
                p.size
            )));
        }
    }
    let composite = p.sprites.iter().any(|s| !s.planes.is_empty());
    let grid = p
        .sprites
        .iter()
        .any(|s| s.offsets.iter().any(|&o| o != (0, 0)));
    if grid {
        for s in p.sprites {
            if s.offsets.len() != s.planes.len() {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : {} décalage(s) pour {} sprite(s) matériel(s)",
                    s.name,
                    s.offsets.len(),
                    s.planes.len()
                )));
            }
        }
    }
    if composite {
        for s in p.sprites {
            if s.planes.is_empty() || s.planes.len() > 32 || s.patterns.len() % s.planes.len() != 0
            {
                return Err(FormatError::Unsupported(tr!(
                    "sprite « {} » : {} motif(s) pour {} plan(s) (un motif par plan et par frame, 1 à 32 plans)",
                    s.name,
                    s.patterns.len(),
                    s.planes.len()
                )));
            }
        }
    }
    let valid_screen = match p.mode {
        SpriteMode::Mode1 => matches!(p.screen, 1..=3),
        SpriteMode::Mode2 => matches!(p.screen, 4 | 5 | 7),
    };
    if !valid_screen {
        return Err(FormatError::Unsupported(tr!(
            "SCREEN {} : {} attendu",
            p.screen,
            match p.mode {
                SpriteMode::Mode1 => t("1, 2 ou 3 (sprites du MSX1)"),
                SpriteMode::Mode2 => t("4, 5 ou 7 (sprites mode 2)"),
            }
        )));
    }
    let mut bytes = Vec::new();
    let mut first_patterns = Vec::new();
    for s in p.sprites {
        first_patterns.push((bytes.len() / (pattern_len + colors_len(p.mode))) as u32);
        for (i, pat) in s.patterns.iter().enumerate() {
            bytes.extend_from_slice(pat);
            if p.mode == SpriteMode::Mode2 {
                bytes.extend_from_slice(&s.colors[i]);
            }
        }
    }
    let build = |format| {
        if composite {
            composite_text(p, &bytes, &first_patterns, format)
        } else {
            text(p, &bytes, &first_patterns, format).map(|(t, e)| (t, (e, None)))
        }
    };
    let hex = build(DataFormat::Hex)?;
    let dec = build(DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, (example_line, compose_line)), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        first_patterns,
        example_line,
        compose_line,
    })
}

/// Octets de couleur par frame.
fn colors_len(mode: SpriteMode) -> usize {
    match mode {
        SpriteMode::Mode1 => 0,
        SpriteMode::Mode2 => 16,
    }
}

/// Texte du programme pour une forme de `DATA`.
fn text(
    p: &Params<'_>,
    bytes: &[u8],
    first_patterns: &[u32],
    format: DataFormat,
) -> Result<(String, Option<u32>), FormatError> {
    let pattern_len = if p.size == 16 { 32 } else { 8 };
    let record = pattern_len + colors_len(p.mode);
    let frames = bytes.len() / record;
    let mut prog = Program::new(p.start, p.step);
    prog.line(tr!(
        "' {} (famille D, sprites materiels {})",
        p.title,
        match p.mode {
            SpriteMode::Mode1 => "MSX1",
            SpriteMode::Mode2 => t("MSX2 mode 2"),
        }
    ));
    match p.mode {
        SpriteMode::Mode1 => prog.line(tr!(
            "' Afficher : PUT SPRITE plan,(x,y),couleur,motif (plan 0-31, haut du sprite en y+1)"
        )),
        SpriteMode::Mode2 => prog.line(tr!(
            "' Afficher : COLOR SPRITE$(plan)=C$(motif):PUT SPRITE plan,(x,y),,motif (haut en y+1)"
        )),
    };
    for (n, s) in p.sprites.iter().enumerate() {
        let a = first_patterns[n];
        let colour = match p.mode {
            SpriteMode::Mode1 => tr!(", couleur {}", s.color),
            SpriteMode::Mode2 => String::new(),
        };
        prog.line(tr!(
            "' sprite {n} {} : motifs {a} a {}{colour}",
            s.name,
            a + s.patterns.len() as u32 - 1
        ));
    }
    let size_code = u8::from(p.size == 16) * 2 + u8::from(p.magnified);
    match p.mode {
        SpriteMode::Mode1 => {
            prog.line(format!(
                "SCREEN {},{size_code}:COLOR 15,1,1:CLS:DEFINT A-Z",
                p.screen
            ));
        }
        SpriteMode::Mode2 => {
            // Chaînes : 16 octets de couleur par frame, plus le motif en cours.
            prog.line(format!(
                "CLEAR {}:SCREEN {},{size_code}:COLOR 15,0,0:CLS:DEFINT A-Z:DIM C$({})",
                (frames * 20 + 200).max(200),
                p.screen,
                frames - 1
            ));
            let entries: Vec<String> = p
                .palette
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, (r, g, b))| format!("COLOR=({i},{r},{g},{b})"))
                .collect();
            for chunk in entries.chunks(6) {
                prog.line(chunk.join(":"));
            }
        }
    }
    let payloads = data_payloads(bytes, format);
    // Les DATA suivent le chargeur et l'exemple : leur premier numéro n'est
    // connu qu'à la fin ; on réserve la ligne du RESTORE.
    let restore_at = prog.line(String::new());
    let store = match p.mode {
        SpriteMode::Mode1 => format!("IF LEN(S$)={record} THEN SPRITE$(P)=S$:S$=\"\":P=P+1"),
        SpriteMode::Mode2 => format!(
            "IF LEN(S$)={record} THEN SPRITE$(P)=LEFT$(S$,{pattern_len}):C$(P)=RIGHT$(S$,16):S$=\"\":P=P+1"
        ),
    };
    match format {
        DataFormat::Hex => {
            prog.line(format!(
                "FOR L=1 TO N:READ D$,C:S=0:FOR I=1 TO LEN(D$) STEP 2:V=VAL(\"&H\"+MID$(D$,I,2)):S=S+V:S$=S$+CHR$(V):{store}"
            ));
            prog.line("NEXT I");
        }
        DataFormat::Decimal => {
            prog.line(format!(
                "FOR L=1 TO N:READ K:S=0:FOR I=1 TO K:READ V:S=S+V:S$=S$+CHR$(V):{store}"
            ));
            prog.line("NEXT I:READ C");
        }
    }
    let check_at = prog.line(String::new());
    prog.line("NEXT L");
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let shown = p.size * if p.magnified { 2 } else { 1 };
        // Le VDP affiche le sprite une ligne sous y : y - 1 pour centrer.
        let (x, y) = ((256 - shown) / 2, (192 - shown) / 2 - 1);
        let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let last = first_patterns[0] + p.sprites[0].patterns.len() as u32 - 1;
        let loop_at = prog.next_number();
        example_line = Some(loop_at);
        let show = match p.mode {
            SpriteMode::Mode1 => format!("PUT SPRITE 0,({x},{y}),{},F", p.sprites[0].color),
            SpriteMode::Mode2 => format!("COLOR SPRITE$(0)=C$(F):PUT SPRITE 0,({x},{y}),,F"),
        };
        prog.line(format!(
            "FOR F={} TO {last}:{show}:TIME=0",
            first_patterns[0]
        ));
        let wait = prog.next_number();
        prog.line(format!("IF TIME<{delay} THEN {wait}"));
        prog.line(format!("NEXT F:GOTO {loop_at}"));
    }
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 65529 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 65 529 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} RESTORE {data_first}:READ N:P=0:S$=\"\"\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF S<>C THEN PRINT \"{}\";{data_first}+L*{}:END\n",
            super::basic_ascii(t("Erreur dans la ligne DATA")),
            p.step
        ),
        1,
    );
    Ok((text, example_line))
}

/// Lignes `a:b:c` d'au plus `max` caractères.
fn pack(items: &[String], max: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for it in items {
        match lines.last_mut() {
            Some(l) if l.len() + 1 + it.len() <= max => {
                l.push(':');
                l.push_str(it);
            }
            _ => lines.push(it.clone()),
        }
    }
    lines
}

/// Lignes notables d'un programme : (exemple, sous-programme `composer`).
type Lines = (Option<u32>, Option<u32>);

/// Texte d'un programme à **sprites composés** (au moins un sprite a des
/// plans) pour une forme de `DATA` ; renvoie aussi les lignes de l'exemple et
/// du sous-programme `composer`.
///
/// Tableaux : `Q(s)` premier motif, `N(s)` nombre de plans ; mode 1 : `O(s)`
/// position du premier plan dans `K`, `K(i)` couleur du plan. `composer`
/// place les plans `H` à `H + N(S) − 1` (plan de devant d'abord) à la même
/// position. En mode 2, `COLOR SPRITE$(plan)=C$(motif)` écrit les 16 octets
/// de couleur, bit 6 (CC) compris : un plan à CC = 1 se combine par OU avec
/// le plan à CC = 0 de numéro inférieur le plus proche (*MSX2 Technical
/// Handbook*, ch. 2, tableau 2.11), d'où des plans consécutifs.
fn composite_text(
    p: &Params<'_>,
    bytes: &[u8],
    first_patterns: &[u32],
    format: DataFormat,
) -> Result<(String, Lines), FormatError> {
    let pattern_len = if p.size == 16 { 32 } else { 8 };
    let record = pattern_len + colors_len(p.mode);
    let frames = bytes.len() / record;
    let mut prog = Program::new(p.start, p.step);
    prog.line(tr!(
        "' {} (famille D, sprites materiels {})",
        p.title,
        match p.mode {
            SpriteMode::Mode1 => "MSX1",
            SpriteMode::Mode2 => t("MSX2 mode 2"),
        }
    ));
    match p.mode {
        SpriteMode::Mode1 => prog.line(tr!(
            "' Afficher : PUT SPRITE plan,(x,y),couleur,motif (plan 0-31, haut du sprite en y+1)"
        )),
        SpriteMode::Mode2 => prog.line(tr!(
            "' Afficher : COLOR SPRITE$(plan)=C$(motif):PUT SPRITE plan,(x,y),,motif (haut en y+1)"
        )),
    };
    // Grille × couches (ADR-074) : un sprite matériel décalé au moins.
    let grid = p
        .sprites
        .iter()
        .any(|s| s.offsets.iter().any(|&o| o != (0, 0)));
    // Repère lu par `sprite-verify` (sortie française) : `' Composer`.
    if grid && p.mode == SpriteMode::Mode2 {
        prog.line(tr!(
            "' Composer : H=premier sprite, S=sprite, F=frame, X, Y : GOSUB {} (sprites H a H+N(S)-1 en X+DX, Y+DY ; Y=216 devient 217)",
            "{comp}"
        ));
    } else if grid {
        prog.line(tr!(
            "' Composer : H=premier sprite, S=sprite, F=frame, X, Y : GOSUB {} (sprites H a H+N(S)-1 en X+DX, Y+DY ; Y=208 devient 209)",
            "{comp}"
        ));
    } else {
        prog.line(tr!(
            "' Composer : H=premier plan, S=sprite, F=frame, X, Y : GOSUB {} (plans H a H+N(S)-1, devant d'abord)",
            "{comp}"
        ));
    }
    if p.mode == SpriteMode::Mode2 {
        prog.line(tr!(
            "' Plans en OU : bit 6 (CC) des couleurs de C$ ; ils suivent leur plan de base (CC=0)"
        ));
    }
    for (n, s) in p.sprites.iter().enumerate() {
        let a = first_patterns[n];
        let colour = match p.mode {
            SpriteMode::Mode1 => tr!(
                ", couleurs {}",
                s.planes
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            SpriteMode::Mode2 => String::new(),
        };
        prog.line(tr!(
            "' sprite {n} {} : motifs {a} a {}, {} plan(s) (motif {a}+{}*F+R){colour}",
            s.name,
            a + s.patterns.len() as u32 - 1,
            s.planes.len(),
            s.planes.len()
        ));
        if grid {
            let tiles: Vec<String> = s
                .offsets
                .iter()
                .map(|&(dx, dy)| format!("{}.{}", u32::from(dx) / p.size, u32::from(dy) / p.size))
                .collect();
            prog.line(tr!(
                "'   tuiles {} (colonne.ligne, {}x{})",
                tiles.join(","),
                p.size,
                p.size
            ));
        }
    }
    let size_code = u8::from(p.size == 16) * 2 + u8::from(p.magnified);
    match p.mode {
        SpriteMode::Mode1 => {
            prog.line(format!(
                "SCREEN {},{size_code}:COLOR 15,1,1:CLS:DEFINT A-Z",
                p.screen
            ));
        }
        SpriteMode::Mode2 => {
            prog.line(format!(
                "CLEAR {}:SCREEN {},{size_code}:COLOR 15,0,0:CLS:DEFINT A-Z:DIM C$({})",
                (frames * 20 + 200).max(200),
                p.screen,
                frames - 1
            ));
            let entries: Vec<String> = p
                .palette
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, (r, g, b))| format!("COLOR=({i},{r},{g},{b})"))
                .collect();
            for chunk in entries.chunks(6) {
                prog.line(chunk.join(":"));
            }
        }
    }
    let last = p.sprites.len() - 1;
    let planes: usize = p.sprites.iter().map(|s| s.planes.len()).sum();
    let mut items = Vec::new();
    let mut at = 0;
    for (n, s) in p.sprites.iter().enumerate() {
        items.push(format!("Q({n})={}", first_patterns[n]));
        items.push(format!("N({n})={}", s.planes.len()));
        if p.mode == SpriteMode::Mode1 || grid {
            items.push(format!("O({n})={at}"));
        }
        at += s.planes.len();
    }
    if p.mode == SpriteMode::Mode1 && grid {
        // Forme grille : couleur et décalage de chaque sprite matériel.
        let mag = if p.magnified { 2 } else { 1 };
        let all = p
            .sprites
            .iter()
            .flat_map(|s| s.planes.iter().zip(&s.offsets));
        for (i, (c, &(dx, dy))) in all.enumerate() {
            items.push(format!(
                "K({i})={c}:DX({i})={}:DY({i})={}",
                u32::from(dx) * mag,
                u32::from(dy) * mag
            ));
        }
        let n = planes - 1;
        prog.line(format!(
            "DIM Q({last}),N({last}),O({last}),K({n}),DX({n}),DY({n})"
        ));
    } else if p.mode == SpriteMode::Mode1 {
        let colours = p.sprites.iter().flat_map(|s| s.planes.iter());
        for (i, c) in colours.enumerate() {
            items.push(format!("K({i})={c}"));
        }
        prog.line(format!(
            "DIM Q({last}),N({last}),O({last}),K({})",
            planes - 1
        ));
    } else if grid {
        // Forme grille du mode 2 (ADR-075) : décalage de chaque sprite
        // matériel ; les couleurs (et le bit CC) sont dans C$().
        let mag = if p.magnified { 2 } else { 1 };
        let all = p.sprites.iter().flat_map(|s| s.offsets.iter());
        for (i, &(dx, dy)) in all.enumerate() {
            items.push(format!(
                "DX({i})={}:DY({i})={}",
                u32::from(dx) * mag,
                u32::from(dy) * mag
            ));
        }
        let n = planes - 1;
        prog.line(format!("DIM Q({last}),N({last}),O({last}),DX({n}),DY({n})"));
    } else {
        prog.line(format!("DIM Q({last}),N({last})"));
    }
    for l in pack(&items, 240) {
        prog.line(l);
    }
    let payloads = data_payloads(bytes, format);
    let restore_at = prog.line(String::new());
    let store = match p.mode {
        SpriteMode::Mode1 => format!("IF LEN(S$)={record} THEN SPRITE$(P)=S$:S$=\"\":P=P+1"),
        SpriteMode::Mode2 => format!(
            "IF LEN(S$)={record} THEN SPRITE$(P)=LEFT$(S$,{pattern_len}):C$(P)=RIGHT$(S$,16):S$=\"\":P=P+1"
        ),
    };
    match format {
        DataFormat::Hex => {
            prog.line(format!(
                "FOR L=1 TO N:READ D$,C:S=0:FOR I=1 TO LEN(D$) STEP 2:V=VAL(\"&H\"+MID$(D$,I,2)):S=S+V:S$=S$+CHR$(V):{store}"
            ));
            prog.line("NEXT I");
        }
        DataFormat::Decimal => {
            prog.line(format!(
                "FOR L=1 TO N:READ K:S=0:FOR I=1 TO K:READ V:S=S+V:S$=S$+CHR$(V):{store}"
            ));
            prog.line("NEXT I:READ C");
        }
    }
    let check_at = prog.line(String::new());
    prog.line("NEXT L");
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let mag = if p.magnified { 2 } else { 1 };
        // Grille : tout l'objet centré (décalage maximal + un sprite).
        let extent = |f: fn(&(u16, u16)) -> u16| {
            p.sprites[0]
                .offsets
                .iter()
                .map(f)
                .max()
                .map_or(0, u32::from)
                + p.size
        };
        let (w, h) = if grid {
            (extent(|o| o.0) * mag, extent(|o| o.1) * mag)
        } else {
            (p.size * mag, p.size * mag)
        };
        let (x, y) = (
            256u32.saturating_sub(w) / 2,
            (192u32.saturating_sub(h) / 2).saturating_sub(1),
        );
        let delay = (60.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        let loop_at = prog.next_number();
        example_line = Some(loop_at);
        prog.line(format!(
            "FOR F=0 TO {}:H=0:S=0:X={x}:Y={y}:GOSUB {{comp}}:TIME=0",
            p.sprites[0].frame_count() - 1
        ));
        let wait = prog.next_number();
        prog.line(format!("IF TIME<{delay} THEN {wait}"));
        prog.line(format!("NEXT F:GOTO {loop_at}"));
    }
    prog.line("END");
    let compose_line = if grid && p.mode == SpriteMode::Mode2 {
        // Mode 2 (ADR-075) : c'est 216 qui arrête la table d'attributs
        // (MSX2 Technical Handbook, ch. 4, § 5.3.2) ; 217 cache le sprite
        // (ligne 218, sous les 212 lignes).
        let at = prog.line(
            "FOR R=0 TO N(S)-1:I=O(S)+R:M=Q(S)+F*N(S)+R:U=X+DX(I):V=(Y+DY(I)) AND 255:IF U>255 THEN U=0:V=217",
        );
        prog.line("IF V=216 THEN V=217");
        prog.line("COLOR SPRITE$(H+R)=C$(M):PUT SPRITE H+R,(U,V),,M:NEXT R:RETURN");
        at
    } else if grid {
        // U = X + décalage (8 bits : au-delà de 255, sprite caché) ; V =
        // octet Y ; 208 arrêterait la table d'attributs : 209 le cache.
        let at = prog.line(
            "FOR R=0 TO N(S)-1:I=O(S)+R:U=X+DX(I):V=(Y+DY(I)) AND 255:IF U>255 THEN U=0:V=209",
        );
        prog.line("IF V=208 THEN V=209");
        prog.line("PUT SPRITE H+R,(U,V),K(I),Q(S)+F*N(S)+R:NEXT R:RETURN");
        at
    } else {
        prog.line(match p.mode {
        SpriteMode::Mode1 => {
            "FOR R=0 TO N(S)-1:PUT SPRITE H+R,(X,Y),K(O(S)+R),Q(S)+F*N(S)+R:NEXT R:RETURN"
                .to_owned()
        }
        SpriteMode::Mode2 => {
            "FOR R=0 TO N(S)-1:M=Q(S)+F*N(S)+R:COLOR SPRITE$(H+R)=C$(M):PUT SPRITE H+R,(X,Y),,M:NEXT R:RETURN"
                .to_owned()
        }
        })
    };
    let data_first = prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    if prog.last_number().unwrap_or(0) > 65529 {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de 65 529 : réduire --opt pas ou --opt ligne"
        )));
    }
    let mut text = prog.text();
    text = text.replacen(
        &format!("{restore_at} \n"),
        &format!("{restore_at} RESTORE {data_first}:READ N:P=0:S$=\"\"\n"),
        1,
    );
    text = text.replacen(
        &format!("{check_at} \n"),
        &format!(
            "{check_at} IF S<>C THEN PRINT \"{}\";{data_first}+L*{}:END\n",
            super::basic_ascii(t("Erreur dans la ligne DATA")),
            p.step
        ),
        1,
    );
    text = text.replace("{comp}", &compose_line.to_string());
    Ok((text, (example_line, Some(compose_line))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites(mode: SpriteMode) -> Vec<SpriteData> {
        vec![
            SpriteData {
                name: "a".into(),
                patterns: vec![vec![0xFF; 32], vec![0x0F; 32]],
                colors: if mode == SpriteMode::Mode2 {
                    vec![[2; 16], [3; 16]]
                } else {
                    vec![]
                },
                color: 8,
                planes: Vec::new(),
                offsets: Vec::new(),
            },
            SpriteData {
                name: "b".into(),
                patterns: vec![vec![0x81; 32]],
                colors: if mode == SpriteMode::Mode2 {
                    vec![[5; 16]]
                } else {
                    vec![]
                },
                color: 3,
                planes: Vec::new(),
                offsets: Vec::new(),
            },
        ]
    }

    fn params(mode: SpriteMode, sprites: &[SpriteData]) -> Params<'_> {
        Params {
            start: 10,
            step: 10,
            data: None,
            mode,
            screen: if mode == SpriteMode::Mode1 { 2 } else { 5 },
            size: 16,
            magnified: false,
            palette: (0..16).map(|i| (i % 8, (i / 2) % 8, 7 - i % 8)).collect(),
            example: Some(Example { fps: 10.0 }),
            sprites,
            title: "essai",
        }
    }

    #[test]
    fn mode1_program() {
        let s = sprites(SpriteMode::Mode1);
        let g = program(&params(SpriteMode::Mode1, &s)).unwrap();
        assert_eq!(g.first_patterns, vec![0, 2]);
        assert_eq!(g.data, DataFormat::Hex);
        assert!(g.text.len() < g.other_len);
        assert!(g.text.contains("SCREEN 2,2:COLOR 15,1,1"));
        assert!(g.text.contains("THEN SPRITE$(P)=S$"));
        assert!(g.text.contains("PUT SPRITE 0,(120,87),8,F"));
        assert!(g.text.contains("' sprite 1 b : motifs 2 a 2, couleur 3"));
        // 3 frames de 32 octets : 3 lignes DATA de 32 octets.
        assert!(g.text.contains("DATA 3\n"));
        assert!(
            g.text
                .contains(&format!("DATA \"{}\",{}", "FF".repeat(32), 32 * 255))
        );
        assert!(g.text.contains("Erreur dans la ligne DATA"));
    }

    #[test]
    fn composite_programs() {
        // Mode 1 : un objet de deux plans (2 frames) et un sprite d'un plan.
        let s = vec![
            SpriteData {
                name: "a".into(),
                patterns: vec![vec![1; 32], vec![2; 32], vec![3; 32], vec![4; 32]],
                colors: vec![],
                color: 8,
                planes: vec![8, 3],
                offsets: Vec::new(),
            },
            SpriteData {
                name: "b".into(),
                patterns: vec![vec![5; 32]],
                colors: vec![],
                color: 10,
                planes: vec![10],
                offsets: Vec::new(),
            },
        ];
        assert_eq!((s[0].plane_count(), s[0].frame_count()), (2, 2));
        let g = program(&params(SpriteMode::Mode1, &s)).unwrap();
        assert_eq!(g.first_patterns, vec![0, 4]);
        let c = g.compose_line.unwrap();
        for want in [
            format!("GOSUB {c} (plans H a H+N(S)-1, devant d'abord)"),
            "' sprite 0 a : motifs 0 a 3, 2 plan(s) (motif 0+2*F+R), couleurs 8,3".to_owned(),
            "DIM Q(1),N(1),O(1),K(2)".to_owned(),
            "Q(0)=0:N(0)=2:O(0)=0:Q(1)=4:N(1)=1:O(1)=2:K(0)=8:K(1)=3:K(2)=10".to_owned(),
            format!("FOR F=0 TO 1:H=0:S=0:X=120:Y=87:GOSUB {c}:TIME=0"),
            format!("{c} FOR R=0 TO N(S)-1:PUT SPRITE H+R,(X,Y),K(O(S)+R),Q(S)+F*N(S)+R"),
        ] {
            assert!(g.text.contains(&want), "{want}\n{}", g.text);
        }
        // `END` avant le sous-programme.
        assert!(g.text.contains(&format!("{} END\n", c - 10)), "{}", g.text);
        // Mode 2 : couleurs par motif.
        let mut m2 = s.clone();
        m2[0].colors = vec![[2; 16], [0x43; 16], [4; 16], [0x45; 16]];
        m2[1].colors = vec![[6; 16]];
        let g = program(&params(SpriteMode::Mode2, &m2)).unwrap();
        assert!(g.text.contains("DIM Q(1),N(1)\n"), "{}", g.text);
        assert!(g.text.contains("DIM C$(4)"), "{}", g.text);
        assert!(g.text.contains("COLOR SPRITE$(H+R)=C$(M)"), "{}", g.text);
        assert!(g.text.contains("' Plans en OU : bit 6 (CC)"), "{}", g.text);
        // Un sprite sans plans dans un programme composé : refusé.
        let mut bad = s.clone();
        bad[1].planes.clear();
        assert!(program(&params(SpriteMode::Mode1, &bad)).is_err());
    }

    #[test]
    fn mode2_program_and_errors() {
        let s = sprites(SpriteMode::Mode2);
        let g = program(&params(SpriteMode::Mode2, &s)).unwrap();
        assert!(g.text.contains("SCREEN 5,2"));
        assert!(g.text.contains("DIM C$(2)"));
        assert!(g.text.contains("COLOR=(1,1,0,6)"));
        assert!(g.text.contains("C$(P)=RIGHT$(S$,16)"));
        assert!(
            g.text
                .contains("COLOR SPRITE$(0)=C$(F):PUT SPRITE 0,(120,87),,F")
        );
        // Frame 0 : motif puis 16 octets de couleur.
        assert!(g.text.contains(&format!("\"{}\"", "FF".repeat(32))));
        let mut bad = params(SpriteMode::Mode2, &s);
        bad.screen = 2;
        assert!(program(&bad).is_err());
        let mut bad = params(SpriteMode::Mode1, &s);
        bad.size = 12;
        assert!(program(&bad).is_err());
        let many = vec![
            SpriteData {
                name: "x".into(),
                patterns: vec![vec![0; 32]; 65],
                colors: vec![],
                color: 1,
                planes: Vec::new(),
                offsets: Vec::new(),
            };
            1
        ];
        assert!(program(&params(SpriteMode::Mode1, &many)).is_err());
    }
}
