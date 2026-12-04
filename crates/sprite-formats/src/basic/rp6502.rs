//! Picocomputer 6502 (RP6502) : programmes Microsoft BASIC (famille D :
//! sprites matériels pilotés par `POKE`, sans code machine).
//!
//! Le BASIC officiel (`picocomputer/msbasic` v0.1) n'a ni `USR` ni `CALL`,
//! mais `POKE`, `PEEK` et `WAIT` atteignent les registres de la RIA. Le
//! programme (référence `[rp6502-basic]` de `docs/hardware/verification.md`,
//! établi dans RP6502-EMU v0.44) :
//!
//! 1. charge les `DATA` (somme de contrôle par ligne) dans la XRAM par le
//!    portail 0 : `ADDR0` = 65510/65511, `STEP0` = 65509, chaque `POKE
//!    65508,v` (`RW0`) range un octet et avance l'adresse ; le bloc contient
//!    les images, les palettes et le **tableau des sprites** ;
//! 2. appelle `xreg` deux fois (canevas 320×240, puis mode 4 ou 5) : octets
//!    empilés par `POKE 65516` (`XSTACK`), `POKE 65519,1` (`OP`), puis
//!    `WAIT 65522,128,128` attend que le bit 7 de `BUSY` retombe ;
//! 3. offre deux sous-programmes : *position* (`N`, `X`, `Y`) et *image*
//!    (`N`, `F`), qui réécrivent l'entrée du sprite `N` dans le tableau.
//!
//! Méta-sprites (ADR-060) : chaque tuile est une entrée du tableau ;
//! l'exemple déplace toutes les tuiles du premier objet (décalages lus
//! dans `U()` et `O()`), sans changer la forme des programmes de sprites
//! simples.
//!
//! Le programme est un texte ASCII (`LOAD`, ou `RUN "fichier"`).

use super::{DataFormat, Program};
use crate::error::FormatError;
use crate::native::rp6502::{RbSetup, RbSprite};
use sprite_i18n::{t, tr};

/// Mémoire libre du Microsoft BASIC au démarrage (« 48637 BYTES FREE »,
/// constaté dans RP6502-EMU v0.44).
pub const FREE_MEMORY: usize = 48_637;

/// Longueur maximale d'une ligne générée (ligne de 100 caractères chargée
/// sans erreur dans l'émulateur).
pub const MAX_LINE_LEN: usize = 100;

/// Plus grand numéro de ligne admis.
pub const MAX_LINE: u32 = 63_999;

/// Exemple : animation des frames et déplacement du premier sprite.
#[derive(Debug, Clone, Copy)]
pub struct Example {
    /// Images (VSYNC) entre deux étapes.
    pub delay: u8,
}

/// Paramètres de génération.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Réglages du mode (mode, OPTIONS, taille d'entrée, tableau).
    pub setup: RbSetup,
    /// Sprites (positions initiales, images, palettes).
    pub sprites: &'a [RbSprite],
    /// Largeur (pixels) de l'objet de chaque entrée — le sprite, ou le
    /// méta-sprite entier pour une tuile —, pour le déplacement de
    /// l'exemple.
    pub widths: &'a [u32],
    /// Méta-sprite : décalages (pixels) des tuiles du premier objet par
    /// rapport à son coin supérieur gauche, entrées 0 à `group.len() − 1` ;
    /// vide (ou un seul élément) pour un sprite simple, dont le programme
    /// est inchangé.
    pub group: &'a [(u16, u16)],
    /// Images et palettes (le tableau est ajouté par [`program`]).
    pub xram: &'a [u8],
    /// Premier numéro de ligne.
    pub start: u32,
    /// Pas de numérotation.
    pub step: u32,
    /// Forme imposée des `DATA` (`None` : la plus courte).
    pub data: Option<DataFormat>,
    /// Exemple éventuel.
    pub example: Option<Example>,
    /// Titre (commentaire).
    pub title: &'a str,
}

/// Programme produit.
#[derive(Debug, Clone)]
pub struct Generated {
    /// Texte du programme (majuscules, fins de ligne `\n`).
    pub text: String,
    /// Forme des `DATA` retenue.
    pub data: DataFormat,
    /// Taille du texte avec l'autre forme.
    pub other_len: usize,
    /// Octets chargés en XRAM (tableau compris).
    pub xram_len: usize,
    /// Ligne du sous-programme *position*.
    pub pos_line: u32,
    /// Ligne du sous-programme *image*.
    pub img_line: u32,
    /// Première ligne de l'exemple.
    pub example_line: Option<u32>,
}

/// Octets du tableau des sprites (entrées de 8 ou 10 octets).
pub fn table_bytes(setup: &RbSetup, sprites: &[RbSprite]) -> Vec<u8> {
    let mut out = Vec::new();
    for s in sprites {
        out.extend(s.x.to_le_bytes());
        out.extend(s.y.to_le_bytes());
        out.extend(s.frame0.to_le_bytes());
        out.extend(s.palette_or_log.to_le_bytes());
        if setup.entry_size == 10 {
            out.extend([s.width_height, s.attributes]);
        }
    }
    out
}

/// Programme complet.
///
/// # Erreurs
/// Aucun sprite, tableau qui ne suit pas les données, programme trop gros
/// pour la mémoire du BASIC, ligne trop longue, numéros au-delà de
/// [`MAX_LINE`].
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.sprites.is_empty() || p.widths.len() != p.sprites.len() {
        return Err(FormatError::Unsupported(tr!("aucun sprite")));
    }
    if usize::from(p.setup.table) != p.xram.len() {
        return Err(FormatError::Unsupported(tr!(
            "le tableau des sprites doit suivre les images et les palettes"
        )));
    }
    let mut bytes = p.xram.to_vec();
    bytes.extend(table_bytes(&p.setup, p.sprites));
    let hex = text(p, &bytes, DataFormat::Hex)?;
    let dec = text(p, &bytes, DataFormat::Decimal)?;
    let chosen = p.data.unwrap_or(if hex.0.len() <= dec.0.len() {
        DataFormat::Hex
    } else {
        DataFormat::Decimal
    });
    let ((text, lines), other_len) = match chosen {
        DataFormat::Hex => (hex, dec.0.len()),
        DataFormat::Decimal => (dec, hex.0.len()),
    };
    // Le programme rangé est plus court que son texte ; marge de 2 Kio
    // pour les variables et les tableaux.
    if text.len() + 2048 > FREE_MEMORY {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} caractères : trop gros pour les {FREE_MEMORY} octets libres du BASIC ; réduire le nombre de frames ou de sprites du projet, ou leur taille",
            text.len()
        )));
    }
    Ok(Generated {
        text,
        data: chosen,
        other_len,
        xram_len: bytes.len(),
        pos_line: lines.0,
        img_line: lines.1,
        example_line: lines.2,
    })
}

/// Texte, lignes des sous-programmes *position* et *image*, et de
/// l'exemple.
type Text = (String, (u32, u32, Option<u32>));

fn text(p: &Params<'_>, bytes: &[u8], format: DataFormat) -> Result<Text, FormatError> {
    let n = p.sprites.len();
    let setup = &p.setup;
    // Numéros des sous-programmes : placés après le corps, calculés en
    // deux passes (le corps ne dépend que de leur nombre de chiffres).
    let mut lines = (0u32, 0u32, None);
    for _ in 0..2 {
        let (t, l) = body(p, bytes, format, lines)?;
        if l == lines {
            return Ok((t, l));
        }
        lines = l;
    }
    let (t, l) = body(p, bytes, format, lines)?;
    debug_assert_eq!(l, lines, "{n} sprites, entrée {}", setup.entry_size);
    Ok((t, l))
}

fn body(
    p: &Params<'_>,
    bytes: &[u8],
    format: DataFormat,
    lines: (u32, u32, Option<u32>),
) -> Result<Text, FormatError> {
    let (pos, img, _) = lines;
    let n = p.sprites.len();
    let setup = &p.setup;
    let mut prog = Program::new(p.start, p.step);
    let title: String = super::ascii_text(p.title)
        .to_uppercase()
        .chars()
        .take(60)
        .collect();
    prog.line(format!("REM {title}"));
    prog.line(
        tr!(
            "REM SPRITES MATERIELS DU MODE {} DU VGA, TABLEAU EN XRAM {}",
            setup.mode,
            setup.table
        )
        .to_uppercase(),
    );
    prog.line(format!("REM N=SPRITE:X=..:Y=..:GOSUB {pos} -> POSITION"));
    prog.line(format!("REM N=SPRITE:F=FRAME:GOSUB {img} -> IMAGE"));
    prog.line(
        tr!(
            "REM {} OCTETS EN XRAM (IMAGES, PALETTES, TABLEAU), {n} SPRITE(S)",
            bytes.len()
        )
        .to_uppercase(),
    );
    prog.line(format!(
        "T={}:E={}:DIM B({}),Z({}),K({})",
        setup.table,
        setup.entry_size,
        n - 1,
        n - 1,
        n - 1
    ));
    prog.line(format!("FOR I=0 TO {}:READ B(I),Z(I),K(I):NEXT", n - 1));
    // Méta-sprite : décalages des tuiles du premier objet (exemple seul).
    let group = if p.example.is_some() && p.group.len() > 1 {
        p.group
    } else {
        &[]
    };
    if !group.is_empty() {
        let g = group.len() - 1;
        prog.line(format!(
            "DIM U({g}),O({g}):FOR I=0 TO {g}:READ U(I),O(I):NEXT"
        ));
    }
    prog.line("POKE 65510,0:POKE 65511,0:POKE 65509,1:READ N");
    prog.line("FOR L=1 TO N");
    match format {
        // MID$ compte à partir de 1 ; H-7*INT(H/16) ramène A-F à 10-15.
        DataFormat::Hex => {
            prog.line("READ D$,C:S=0");
            prog.line("FOR I=1 TO LEN(D$) STEP 2");
            prog.line("H=ASC(MID$(D$,I,1))-48:G=ASC(MID$(D$,I+1,1))-48");
            prog.line("H=H-7*INT(H/16):G=G-7*INT(G/16):V=16*H+G");
            prog.line("POKE 65508,V:S=S+V:NEXT I");
        }
        DataFormat::Decimal => {
            prog.line("READ M:S=0:FOR I=1 TO M:READ V:POKE 65508,V:S=S+V:NEXT I:READ C");
        }
    }
    prog.line(format!(
        "IF S<>C THEN PRINT \"{}\";L:STOP",
        super::basic_ascii(t("ERREUR DATA")).to_uppercase()
    ));
    prog.line("NEXT L");
    prog.line(t("REM CANEVAS 320X240, PUIS MODE DES SPRITES").to_uppercase());
    prog.line("FOR I=1 TO 5:READ V:POKE 65516,V:NEXT:GOSUB 1");
    prog.line("FOR I=1 TO 17:READ V:POKE 65516,V:NEXT:GOSUB 1");
    let mut example_line = None;
    if let Some(ex) = &p.example {
        let s0 = &p.sprites[0];
        // Coin supérieur gauche du premier objet (entrée 0 moins son décalage).
        let (dx0, dy0) = group.first().map_or((0, 0), |&(x, y)| (x as i16, y as i16));
        let (x0, y0) = (s0.x - dx0, s0.y - dy0);
        let xmax = 320i32 - p.widths[0] as i32;
        prog.line(format!("Q=0:X={x0}:DX=2:XM={}", xmax.max(0)));
        let first = prog.line(format!(
            "FOR N=0 TO {}:F=Q-K(N)*INT(Q/K(N)):GOSUB {img}:NEXT N",
            n - 1
        ));
        example_line = Some(first);
        prog.line("X=X+DX:IF X<0 OR X>XM THEN DX=-DX:X=X+2*DX");
        if group.is_empty() {
            prog.line(format!("N=0:Y={y0}:GOSUB {pos}"));
        } else {
            prog.line(format!(
                "R=X:FOR N=0 TO {}:X=R+U(N):Y={y0}+O(N):GOSUB {pos}:NEXT N:X=R",
                group.len() - 1
            ));
        }
        prog.line(format!(
            "FOR W=1 TO {}:V=PEEK(65507):WAIT 65507,255,V:NEXT W",
            ex.delay.max(1)
        ));
        prog.line(format!("Q=Q+1:GOTO {first}"));
    }
    prog.line("END");
    // Sous-programmes.
    let xreg = prog.line("POKE 65519,1:WAIT 65522,128,128:RETURN");
    let addr = prog.next_number() + 4 * prog.step();
    let w16 = addr + prog.step();
    let pos_at = prog.line(format!(
        "A=T+N*E:GOSUB {addr}:P=X:GOSUB {w16}:P=Y:GOSUB {w16}:RETURN"
    ));
    let img_at = prog.line(format!(
        "A=T+N*E+4:GOSUB {addr}:P=B(N)+F*Z(N):GOSUB {w16}:RETURN"
    ));
    prog.line(t("REM ADRESSE XRAM A (PORTAIL 0), MOT P EN PETIT-BOUTISTE").to_uppercase());
    prog.line("REM");
    let a = prog.line("POKE 65510,A-256*INT(A/256):POKE 65511,INT(A/256):POKE 65509,1:RETURN");
    debug_assert_eq!(a, addr);
    let w = prog.line("IF P<0 THEN P=P+65536");
    debug_assert_eq!(w, w16);
    prog.line("POKE 65508,P-256*INT(P/256):POKE 65508,INT(P/256):RETURN");
    // DATA : sprites (image de la frame 0, taille d'une frame, frames),
    // blocs XRAM, xreg du canevas, xreg du mode.
    let triples: Vec<String> = p
        .sprites
        .iter()
        .map(|s| format!("{},{},{}", s.frame0, s.frame_size, s.frames))
        .collect();
    for chunk in triples.chunks(6) {
        prog.line(format!("DATA {}", chunk.join(",")));
    }
    let offsets: Vec<String> = group.iter().map(|(x, y)| format!("{x},{y}")).collect();
    for chunk in offsets.chunks(10) {
        prog.line(format!("DATA {}", chunk.join(",")));
    }
    let payloads = super::data_payloads(bytes, format);
    prog.line(format!("DATA {}", payloads.len()));
    for payload in &payloads {
        prog.line(format!("DATA {payload}"));
    }
    prog.line("DATA 1,0,0,0,1");
    prog.line(format!(
        "DATA 1,0,1,0,{},0,{},{},{},0,{n},0,0,0,0,0,0",
        setup.mode,
        setup.options,
        setup.table >> 8,
        setup.table & 0xFF
    ));
    if prog.last_number().unwrap_or(0) > MAX_LINE {
        return Err(FormatError::Unsupported(tr!(
            "numéros de ligne au-delà de {MAX_LINE} (réduire --opt ligne= ou --opt pas=)"
        )));
    }
    let text = prog.text().replace("GOSUB 1\n", &format!("GOSUB {xreg}\n"));
    if let Some(l) = text.lines().find(|l| l.len() > MAX_LINE_LEN) {
        return Err(FormatError::Unsupported(tr!(
            "ligne de {} caractères (au plus {MAX_LINE_LEN}) : {l}",
            l.len()
        )));
    }
    Ok((text, (pos_at, img_at, example_line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprites() -> Vec<RbSprite> {
        vec![RbSprite {
            x: 8,
            y: -3,
            frame0: 0,
            palette_or_log: 16,
            width_height: 0,
            attributes: 0,
            frame_size: 8,
            frames: 2,
        }]
    }

    fn setup() -> RbSetup {
        RbSetup {
            mode: 5,
            options: 0,
            entry_size: 8,
            table: 20,
            delay: 8,
        }
    }

    #[test]
    fn table_layout() {
        let t = table_bytes(&setup(), &sprites());
        assert_eq!(t, vec![8, 0, 0xFD, 0xFF, 0, 0, 16, 0]);
        let mut s = setup();
        s.entry_size = 10;
        let mut sp = sprites();
        sp[0].width_height = 0x34;
        sp[0].attributes = 2;
        assert_eq!(table_bytes(&s, &sp).len(), 10);
        assert_eq!(&table_bytes(&s, &sp)[8..], &[0x34, 2]);
    }

    #[test]
    fn programs() {
        let sp = sprites();
        let xram = vec![0xAAu8; 20];
        let mut p = Params {
            setup: setup(),
            sprites: &sp,
            widths: &[8],
            group: &[],
            xram: &xram,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example { delay: 8 }),
            title: "Essai é",
        };
        let g = program(&p).unwrap();
        assert!(g.text.starts_with("10 REM ESSAI E\n"));
        assert_eq!(g.xram_len, 28);
        assert!(
            g.text
                .contains(&format!("GOSUB {} -> POSITION", g.pos_line))
        );
        assert!(g.text.contains(&format!("GOSUB {} -> IMAGE", g.img_line)));
        assert!(g.text.contains(&format!("\n{} A=T+N*E:GOSUB", g.pos_line)));
        assert!(
            g.text
                .contains(&format!("\n{} A=T+N*E+4:GOSUB", g.img_line))
        );
        assert!(g.text.contains(" POKE 65519,1:WAIT 65522,128,128:RETURN\n"));
        assert!(g.text.contains(" DATA 1,0,0,0,1\n"));
        assert!(
            g.text
                .contains(" DATA 1,0,1,0,5,0,0,0,20,0,1,0,0,0,0,0,0\n")
        );
        assert!(g.text.contains(" DATA 0,8,2\n"));
        assert!(!g.text.contains("GOSUB 1\n"));
        assert!(g.text.contains("WAIT 65507,255,V"));
        assert_eq!(g.text, g.text.to_uppercase());
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE_LEN));
        // Les sous-programmes adresse et mot existent aux lignes appelées.
        let addr: u32 = g
            .text
            .lines()
            .find(|l| l.contains("A=T+N*E:GOSUB"))
            .and_then(|l| l.split("GOSUB ").nth(1))
            .and_then(|r| r.split(':').next())
            .and_then(|v| v.parse().ok())
            .unwrap();
        assert!(
            g.text
                .contains(&format!("\n{addr} POKE 65510,A-256*INT(A/256)"))
        );
        p.data = Some(DataFormat::Decimal);
        p.example = None;
        let g = program(&p).unwrap();
        assert!(g.text.contains("READ M:S=0"));
        assert!(g.example_line.is_none());
        p.start = 63_990;
        assert!(program(&p).is_err());
        let bad = Params {
            xram: &xram[..10],
            ..p.clone()
        };
        assert!(program(&bad).is_err());
    }

    /// Méta-sprite : l'exemple déplace toutes les tuiles du premier objet ;
    /// un groupe d'un seul élément laisse le programme inchangé.
    #[test]
    fn meta_sprite_example_moves_every_tile() {
        let mut sp = sprites();
        sp[0].x = 72; // tuile (1, 0) : objet en (8, -3), décalage (64, 0)
        sp.push(RbSprite {
            x: 8,
            y: 61,
            ..sp[0]
        });
        let xram = vec![0xAAu8; 20];
        let p = Params {
            setup: setup(),
            sprites: &sp,
            widths: &[128, 128],
            group: &[(64, 0), (0, 64)],
            xram: &xram,
            start: 10,
            step: 10,
            data: None,
            example: Some(Example { delay: 8 }),
            title: "Meta",
        };
        let g = program(&p).unwrap();
        assert!(g.text.contains(
            " DIM U(1),O(1):FOR I=0 TO 1:READ U(I),O(I):NEXT
"
        ));
        assert!(g.text.contains(
            " Q=0:X=8:DX=2:XM=192
"
        ));
        assert!(g.text.contains(&format!(
            " R=X:FOR N=0 TO 1:X=R+U(N):Y=-3+O(N):GOSUB {}:NEXT N:X=R
",
            g.pos_line
        )));
        assert!(g.text.contains(
            " DATA 64,0,0,64
"
        ));
        assert!(g.text.lines().all(|l| l.len() <= MAX_LINE_LEN));
        // Sans exemple, pas de décalages.
        let none = program(&Params {
            example: None,
            ..p.clone()
        })
        .unwrap();
        assert!(!none.text.contains("U("));
        // Groupe d'une tuile : forme des sprites simples.
        let one = sprites();
        let simple = Params {
            sprites: &one,
            widths: &[8],
            group: &[],
            ..p.clone()
        };
        let single = Params {
            group: &[(0, 0)],
            ..simple.clone()
        };
        assert_eq!(
            program(&simple).unwrap().text,
            program(&single).unwrap().text
        );
    }
}
