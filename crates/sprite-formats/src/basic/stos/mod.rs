//! STOS Basic (Atari ST et STE) : programmes tokenisés `.BAS`, banque de
//! sprites et programme d'exemple de l'export `atari-stos` (ADR-067) :
//! famille D des exports BASIC, sprites affichés par les instructions du
//! langage (`sprite`), sans code machine.
//!
//! Références : manuel de STOS (`[stos-manual]`, chapitre 5 « Sprites »,
//! instructions `MODE`, `PALETTE`, `COLOUR`, `SPRITE`, `WAIT`, annexe F),
//! sources de STOS 2.06 publiées par Clickteam (`[stos-source]` : `BASIC.S`
//! pour le tokeniseur, le format des programmes et des banques ;
//! `SPRITES.S` pour les sprites) ; voir `docs/hardware/verification.md`.
//!
//! ## Programme produit
//!
//! Le texte est écrit tel que STOS le liste (mots-clés en minuscules,
//! variables en majuscules, ` : ` entre les instructions), puis tokenisé
//! par [`tokenize::tokenize_program`] ; chaque ligne est relue par
//! [`tokenize::list_line`] et doit redonner le texte à l'identique.
//!
//! 1. `rem` : titre, contenu de la banque, images de chaque sprite.
//! 2. `mode 0` (basse résolution, 16 couleurs) ou `mode 1` (moyenne
//!    résolution, 4 couleurs), puis `key off : curs off : click off :
//!    flash off : hide on : cls` : ni menu des touches de fonction, ni
//!    curseur, ni clic du clavier, ni clignotement de la couleur 2
//!    (`flash`, actif par défaut), ni pointeur de la souris ; écran effacé
//!    à la couleur 0.
//! 3. Couleurs **après** `mode` : sur ST, `palette` (valeurs `$000` à
//!    `$777`, que l'instruction tronque d'ailleurs à 3 bits par composante
//!    : `and.l #$777` de la routine `palette` de `BASIC.S`) ; sur STE,
//!    `colour index,$xyz` pour chaque registre, mot du registre de couleur
//!    du STE (bit 3 de chaque composante = bit de poids faible du niveau),
//!    que `colour` transmet tel quel à la fonction XBIOS `Setcolor`
//!    ([`Colours`]).
//! 4. Exemple facultatif : la première image du premier sprite au centre de
//!    l'écran, ses frames enchaînées (`for`, `sprite 1,X,Y,I`, `wait D` en
//!    50ᵉ de seconde) et `goto` en boucle.
//!
//! Les `rem` sont rédigés en français (sans accents) et traduits par
//! `sprite_i18n` ; les mots-clés et les variables ne changent jamais.
//!
//! ## Banque 1
//!
//! Toutes les frames des sprites exportés, dans la résolution du mode
//! ([`bank`]) ; STOS numérote les images de la résolution courante à partir
//! de 1. La banque est intégrée au programme (type `$81`).

pub mod bank;
pub mod tokenize;
pub mod tokens;

use crate::error::FormatError;
use bank::Resolution;
use sprite_i18n::{t, tr};

/// Plus longue ligne écrite par le générateur, en caractères (numéro
/// compris). L'éditeur de STOS refuse une ligne tokenisée de plus de
/// [`tokenize::MAX_TOKENIZED`] octets ; le générateur reste bien en deçà,
/// les lignes de `rem` traduites comprises (test `tests/i18n_exports.rs`).
pub const MAX_LINE: usize = 255;

/// Taille, en mots de 16 bits, du tampon de dessin des sprites de STOS
/// (`sizebuf` de `SPRITES.S`, `[stos-source]` ; même valeur, 2 500, après
/// la marque `SpBuff` de `SPRIT101.BIN` dans STOS 2.5 et 2.6).
///
/// Sous interruption, STOS recopie dans ce tampon le décor sous le sprite,
/// y dessine le sprite puis le recopie à l'écran (`getdecor`, `putsprite`,
/// `balance`) : la zone fait `(largeur / 16 + 1)` mots par plan et par
/// ligne (un mot de plus quand l'abscisse n'est pas multiple de 16), sur
/// la hauteur de l'image. Quand elle dépasse le tampon, STOS dessine quand
/// même (`absolu`) et **déborde** sur les tampons suivants (animations,
/// déplacements) et au-delà : un sprite de 192×128 s'affiche sous Hatari,
/// un de 256×150 ou 320×200 n'apparaît pas. L'export refuse donc toute
/// image dont la zone ne tient pas dans le tampon ([`fits_buffer`]).
pub const SPRITE_BUFFER_WORDS: u32 = 2500;

/// Mots du tampon de dessin qu'occupe une image de `width` × `height`
/// pixels (largeur multiple de 16) dans la résolution `res`, dans le pire
/// cas (abscisse non multiple de 16) : `(width / 16 + 1) × height ×
/// plans`.
///
/// ```
/// use sprite_formats::basic::stos::bank::Resolution;
/// use sprite_formats::basic::stos::{buffer_words, fits_buffer};
/// assert_eq!(buffer_words(48, 156, Resolution::Low), 2496);
/// assert!(fits_buffer(48, 156, Resolution::Low));
/// assert!(!fits_buffer(48, 157, Resolution::Low));
/// assert!(fits_buffer(112, 156, Resolution::Medium));
/// ```
pub fn buffer_words(width: u32, height: u32, res: Resolution) -> u32 {
    (width.div_ceil(16) + 1) * height * res.planes() as u32
}

/// Vrai si l'image tient dans le tampon de dessin des sprites
/// ([`SPRITE_BUFFER_WORDS`]).
pub fn fits_buffer(width: u32, height: u32, res: Resolution) -> bool {
    buffer_words(width, height, res) <= SPRITE_BUFFER_WORDS
}

/// Plus grande hauteur d'une image de `width` pixels qui tient dans le
/// tampon de dessin des sprites, dans la résolution `res`.
pub fn max_height(width: u32, res: Resolution) -> u32 {
    SPRITE_BUFFER_WORDS / ((width.div_ceil(16) + 1) * res.planes() as u32)
}

/// Instruction des couleurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colours {
    /// Atari ST : `palette c0,c1,…` (niveaux de 0 à 7, `$RGB`).
    Palette,
    /// Atari STE : `colour index,$xyz` par registre, mot du registre de
    /// couleur du STE (4 bits par composante, bit 3 = bit de poids faible du
    /// niveau).
    Colour,
}

/// Sprite du projet dans la banque : images `first` à `first + count - 1`
/// (numérotées à partir de 1, comme dans STOS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Nom du sprite (ASCII).
    pub name: String,
    /// Première image (1 = première image de la banque).
    pub first: usize,
    /// Nombre d'images (frames retenues).
    pub count: usize,
}

/// Programme d'exemple : frames du premier sprite enchaînées.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Example {
    /// Abscisse de l'image (pixels de l'écran, point chaud en haut à
    /// gauche).
    pub x: i32,
    /// Ordonnée de l'image.
    pub y: i32,
    /// Attente entre deux frames, en 50ᵉ de seconde (`wait`, au moins 1).
    pub wait: u32,
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Titre (premier `rem`, ASCII).
    pub title: &'a str,
    /// Résolution (`mode 0` ou `mode 1`).
    pub resolution: Resolution,
    /// Instruction des couleurs.
    pub colours: Colours,
    /// Mots des registres de couleur (16 en basse résolution, 4 en
    /// moyenne résolution).
    pub palette: &'a [u16],
    /// Nombre d'images de la banque.
    pub images: usize,
    /// Sprites du projet et leurs images.
    pub objects: &'a [Object],
    /// Exemple, ou `None`.
    pub example: Option<Example>,
}

/// Programme produit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    /// Texte du programme tel que STOS le liste (lignes numérotées, fins
    /// `\n`).
    pub text: String,
    /// Lignes tokenisées.
    pub lines: Vec<Vec<u8>>,
    /// Numéro de la ligne `for` de l'exemple.
    pub example_line: Option<u16>,
}

/// Registres de couleur écrits par ligne de `colour`.
const COLOURS_PER_LINE: usize = 4;

/// Programme STOS Basic des sprites (voir la documentation du module).
///
/// ```
/// use sprite_formats::basic::stos::bank::Resolution;
/// use sprite_formats::basic::stos::{Colours, Example, Object, Params, program};
/// let g = program(&Params {
///     title: "demo",
///     resolution: Resolution::Low,
///     colours: Colours::Palette,
///     palette: &[0, 0x700, 0x070, 0x007, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x777],
///     images: 2,
///     objects: &[Object { name: "spr".into(), first: 1, count: 2 }],
///     example: Some(Example { x: 152, y: 92, wait: 10 }),
/// })
/// .unwrap();
/// assert!(g.text.contains("\n100 sprite 1,X,Y,I : wait D\n"));
/// ```
///
/// # Erreurs
/// Aucune image ou aucun sprite, nombre de registres autre que celui de la
/// résolution (16 ou 4), valeur hors de `$777` pour `palette`, ligne plus
/// longue que [`MAX_LINE`] ou refusée par le tokeniseur.
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.images == 0 || p.objects.is_empty() {
        return Err(FormatError::Unsupported(tr!("aucun sprite")));
    }
    let (mode, registers) = match p.resolution {
        Resolution::Low => (0, 16),
        Resolution::Medium => (1, 4),
        Resolution::High => {
            return Err(FormatError::Unsupported(tr!(
                "haute résolution : non prise en charge par l'export STOS"
            )));
        }
    };
    if p.palette.len() != registers {
        return Err(FormatError::Unsupported(tr!(
            "{} couleurs pour {registers} registres",
            p.palette.len()
        )));
    }
    let mut body: Vec<String> = Vec::new();
    let rem = |body: &mut Vec<String>, text: String| {
        body.push(format!("rem {}", super::basic_ascii(&text)));
    };
    rem(
        &mut body,
        format!(
            "{} : {}",
            p.title,
            t("programme STOS Basic genere par l'editeur de sprites")
        ),
    );
    rem(
        &mut body,
        match p.resolution {
            Resolution::Low => tr!(
                "Banque 1 (sprites) integree : {} image(s) en basse resolution",
                p.images
            ),
            _ => tr!(
                "Banque 1 (sprites) integree : {} image(s) en moyenne resolution",
                p.images
            ),
        },
    );
    for o in p.objects {
        rem(
            &mut body,
            tr!(
                "Sprite '{}' : images {} a {}",
                o.name,
                o.first,
                o.first + o.count - 1
            ),
        );
    }
    body.push(format!(
        "mode {mode} : key off : curs off : click off : flash off : hide on : cls"
    ));
    match p.colours {
        Colours::Palette => {
            rem(
                &mut body,
                t("Couleurs du sprite (palette, niveaux de 0 a 7)").into(),
            );
            if let Some((i, c)) = p
                .palette
                .iter()
                .enumerate()
                .find(|(_, c)| **c & !0x777 != 0)
            {
                return Err(FormatError::Unsupported(tr!(
                    "couleur {i} = ${c:03X} : palette n'admet que des niveaux de 0 à 7 ($777)"
                )));
            }
            let list: Vec<String> = p.palette.iter().map(|c| format!("${c:X}")).collect();
            body.push(format!("palette {}", list.join(",")));
        }
        Colours::Colour => {
            rem(
                &mut body,
                t("Couleurs du sprite (colour, registres du STE, 16 niveaux)").into(),
            );
            let all: Vec<String> = p
                .palette
                .iter()
                .enumerate()
                .map(|(i, c)| format!("colour {i},${c:X}"))
                .collect();
            for chunk in all.chunks(COLOURS_PER_LINE) {
                body.push(chunk.join(" : "));
            }
        }
    }
    let mut example_at = None;
    if let Some(e) = p.example {
        let o = &p.objects[0];
        rem(
            &mut body,
            tr!(
                "Exemple : images {} a {} du sprite '{}' enchainees",
                o.first,
                o.first + o.count - 1,
                o.name
            ),
        );
        body.push(format!("X={} : Y={} : D={}", e.x, e.y, e.wait.max(1)));
        example_at = Some(body.len());
        body.push(format!("for I={} to {}", o.first, o.first + o.count - 1));
        body.push("sprite 1,X,Y,I : wait D".into());
        body.push("next I".into());
        body.push(String::new()); // goto, numéro connu ci-dessous
    } else {
        rem(
            &mut body,
            t("Affichage : sprite n,x,y,image (n de 1 a 15 ; x, y : pixels de l'ecran)").into(),
        );
    }
    let number = |k: usize| 10 * (k + 1);
    if let Some(at) = example_at {
        let last = body.len() - 1;
        body[last] = format!("goto {}", number(at));
    }
    let mut text = String::new();
    for (k, l) in body.iter().enumerate() {
        let line = format!("{} {l}", number(k));
        if line.len() > MAX_LINE {
            return Err(FormatError::Unsupported(tr!(
                "ligne {} du programme STOS : {} caractères ({} au plus)",
                number(k),
                line.len(),
                MAX_LINE
            )));
        }
        text.push_str(&line);
        text.push('\n');
    }
    let lines = tokenize::tokenize_program(&text)?;
    // Le texte est celui que STOS listerait : sinon le listing `.ASC` ne
    // correspondrait pas au programme.
    for (l, src) in lines.iter().zip(text.lines()) {
        let back = tokenize::list_line(l, &tokenize::Extensions::default())
            .map_err(|e| FormatError::Unsupported(e.message()))?;
        if back != src.as_bytes() {
            return Err(FormatError::Unsupported(format!(
                "STOS : « {src} » listé « {} »",
                String::from_utf8_lossy(&back)
            )));
        }
    }
    Ok(Generated {
        text,
        lines,
        example_line: example_at.map(|k| number(k) as u16),
    })
}

/// Listing `.ASC` : le texte avec des fins de ligne CR LF, que STOS relit
/// par `load "NOM.ASC"` (format des listings sauvés par `save "NOM.ASC"`).
pub fn ascii_listing(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + text.lines().count());
    for l in text.lines() {
        out.extend_from_slice(l.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params<'a>(objects: &'a [Object], palette: &'a [u16]) -> Params<'a> {
        Params {
            title: "test",
            resolution: Resolution::Low,
            colours: Colours::Palette,
            palette,
            images: 3,
            objects,
            example: Some(Example {
                x: 37,
                y: 21,
                wait: 5,
            }),
        }
    }

    #[test]
    fn low_resolution_st() {
        let objects = [
            Object {
                name: "a".into(),
                first: 1,
                count: 2,
            },
            Object {
                name: "b".into(),
                first: 3,
                count: 1,
            },
        ];
        let pal: Vec<u16> = (0..16).map(|i| (i * 0x111) & 0x777).collect();
        let g = program(&params(&objects, &pal)).unwrap();
        let want = "10 rem test : programme STOS Basic genere par l'editeur de sprites\n\
            20 rem Banque 1 (sprites) integree : 3 image(s) en basse resolution\n\
            30 rem Sprite 'a' : images 1 a 2\n\
            40 rem Sprite 'b' : images 3 a 3\n\
            50 mode 0 : key off : curs off : click off : flash off : hide on : cls\n\
            60 rem Couleurs du sprite (palette, niveaux de 0 a 7)\n\
            70 palette $0,$111,$222,$333,$444,$555,$666,$777,$0,$111,$222,$333,$444,$555,$666,$777\n\
            80 rem Exemple : images 1 a 2 du sprite 'a' enchainees\n\
            90 X=37 : Y=21 : D=5\n\
            100 for I=1 to 2\n\
            110 sprite 1,X,Y,I : wait D\n\
            120 next I\n\
            130 goto 100\n";
        assert_eq!(g.text, want);
        assert_eq!(g.example_line, Some(100));
        assert_eq!(g.lines.len(), 13);
        assert!(ascii_listing(&g.text).starts_with(b"10 rem test"));
        assert!(ascii_listing(&g.text).ends_with(b"130 goto 100\r\n"));
    }

    #[test]
    fn medium_resolution_ste() {
        let objects = [Object {
            name: "a".into(),
            first: 1,
            count: 1,
        }];
        let pal = [0x000, 0xF00, 0x8F8, 0xFFF];
        let mut p = params(&objects, &pal);
        p.resolution = Resolution::Medium;
        p.colours = Colours::Colour;
        p.example = None;
        let g = program(&p).unwrap();
        assert!(g.text.contains(" mode 1 : key off"));
        assert!(
            g.text
                .contains(" colour 0,$0 : colour 1,$F00 : colour 2,$8F8 : colour 3,$FFF\n")
        );
        assert_eq!(g.example_line, None);
        // Valeur STE refusée par palette ; nombre de registres.
        p.colours = Colours::Palette;
        assert!(program(&p).is_err());
        p.palette = &pal[..3];
        assert!(program(&p).is_err());
        p.palette = &pal;
        p.objects = &[];
        assert!(program(&p).is_err());
    }
}
