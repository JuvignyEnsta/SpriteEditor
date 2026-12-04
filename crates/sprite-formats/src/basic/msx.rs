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
    let hex = text(p, &bytes, &first_patterns, DataFormat::Hex)?;
    let dec = text(p, &bytes, &first_patterns, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, example_line), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        first_patterns,
        example_line,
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
            };
            1
        ];
        assert!(program(&params(SpriteMode::Mode1, &many)).is_err());
    }
}
