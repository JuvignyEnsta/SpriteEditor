//! AMOS Basic (Amiga) : programmes tokenisés `.AMOS`, banques de sprites
//! `AmSp` et programme d'exemple des exports `amiga-amos` (AMOS The
//! Creator 1.2, ADR-064) et `amiga-amospro` (AMOS Professional 2.00,
//! ADR-065) : famille D des exports BASIC, sprites et bobs pilotés par les
//! instructions du langage, sans code machine. Les deux versions reçoivent
//! le même programme et la même banque ; voir [`Version`].
//!
//! Références : manuel d'AMOS The Creator (`[amos-manual]`, chapitres 11
//! « Hardware sprites » et 12 « Blitter objects »), formats de fichiers
//! (`[amos-formats]`), table des jetons relue dans l'exécutable `AMOS1.2`
//! et dans `AMOSPro.Lib` ([`tokens`]), sources d'AMOS Professional
//! (`[amospro-source]`) ; voir `docs/hardware/verification.md`.
//!
//! ## Programme produit
//!
//! Le texte est écrit tel qu'AMOS le liste (casse des mots-clés, espaces,
//! indentation), puis tokenisé par [`tokenize::tokenize_program`] ; il est
//! enregistré **non testé** (en-tête `AMOS Basic v1.00`, ou `AMOS Pro101v`
//! pour AMOS Professional), AMOS calculant lui-même les champs de la phase
//! de test au lancement.
//!
//! 1. `Screen Open 0,largeur,256,couleurs,Lowres|Hires` : écran PAL de
//!    256 lignes ; 64 couleurs = Extra Half-Brite, 4096 = HAM (manuel,
//!    `SCREEN OPEN`). `Curs Off : Flash Off : Hide : Cls 0 : Wait Vbl` : ni
//!    curseur, ni clignotement de la couleur 3 (`Flash`), ni pointeur de la
//!    souris (`Hide` libère aussi le sprite matériel 0) ; `Wait Vbl` est
//!    indispensable avant `X Hard`/`Y Hard` : AMOS ne calcule la position
//!    matérielle d'un nouvel écran qu'au balayage vertical suivant
//!    (`Y Hard(20)` vaut −4076 juste après `Screen Open`, 62 après
//!    `Wait Vbl`, constaté sous FS-UAE).
//! 2. Sprites matériels ([`Display::Sprites`]) : `Get Sprite Palette
//!    masque` : les seules couleurs 17–31 lues dans la banque (`$EEEE0000` en 3 couleurs,
//!    les quatre groupes 17–19, 21–23, 25–27 et 29–31 recevant les mêmes
//!    couleurs comme le recommande le manuel pour les sprites calculés ;
//!    `$FFFE0000` en 15 couleurs). Les couleurs 0–15 de l'écran restent
//!    celles d'AMOS. Pas de `Set Sprite Buffer` : le tampon garde sa
//!    hauteur d'origine, [`SPRITE_BUFFER_LINES`], et un sprite ne dépasse
//!    pas [`MAX_SPRITE_HEIGHT`] lignes. (Placée après `Screen Open` et
//!    `Hide`, cette instruction fait disparaître tous les sprites dans AMOS
//!    1.2 sous FS-UAE ; placée en **première** instruction, elle agrandit
//!    le tampon dans AMOS 1.2 comme dans AMOS Professional : avec
//!    `Set Sprite Buffer 200`, 198 lignes s'affichent, 199 non ; constaté le
//!    2026-12-06, ADR-065, non exploité par l'export.)
//! 3. Bobs ([`Display::Bobs`]) : `Get Sprite Palette` (les 32 registres de la
//!    banque), `Double Buffer`, et `No Mask n` pour chaque image entièrement
//!    opaque : AMOS calcule sinon un masque qui rend l'index 0 transparent.
//! 4. Exemple facultatif : la première image du premier sprite au centre de
//!    l'écran, ses frames enchaînées (`For`, `Sprite 0,X Hard(X),Y Hard(Y),I`
//!    ou `Bob 1,X,Y,I`, `Wait D` en 50ᵉ de seconde) dans une boucle
//!    `Do … Loop`.
//!
//! Les `Rem` sont rédigés en français (sans accents) et traduits par
//! `sprite_i18n` ; les mots-clés et variables ne changent jamais.

pub mod bank;
pub mod tokenize;
pub mod tokens;

/// Version d'AMOS visée par un programme (ADR-065).
///
/// Les deux versions partagent le format des lignes, les jetons des 664
/// mots-clés d'AMOS 1.2 (mêmes valeurs dans `AMOSPro.Lib` 2.00), le format
/// des flottants (FFP) et celui des banques (`AmBs`, `AmSp`, `AmBk`) ;
/// elles diffèrent par l'en-tête du fichier et par les 117 mots-clés
/// ajoutés par AMOS Professional ([`tokens::PRO_KEYWORDS`]). AMOS
/// Professional charge aussi les programmes d'en-tête « AMOS Basic »
/// (routine `Prg_Load` de ses sources, `[amospro-source]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Version {
    /// AMOS The Creator 1.2 (lu aussi par AMOS 1.3x et AMOS
    /// Professional) : mots-clés d'AMOS 1.2, en-tête `AMOS Basic v1.00`.
    #[default]
    Creator,
    /// AMOS Professional 2.00 : mots-clés d'AMOS 1.2 et d'AMOS
    /// Professional, en-tête `AMOS Pro101v` suivi de quatre octets (le
    /// dernier : drapeaux de précision des flottants, nul ici).
    Professional,
}

use crate::error::FormatError;
use bank::SpriteImage;
use sprite_i18n::{t, tr};

/// Hauteur, en lignes, du tampon des sprites matériels d'AMOS 1.2 : valeur
/// « Number of hardware sprite lines » (mot long à l'octet 16 des données)
/// de `AMOS_System/AMOS1_2.Env` sur la disquette programme, lue par
/// `Config1_2.AMOS`. AMOS Professional 2.00 a la même valeur (mot long à
/// l'octet 24 de `s/AMOSPro_Interpreter_Config`, 8 + 16 : champ
/// « Nombre lignes sprites » de `+interpreter_config.s`).
pub const SPRITE_BUFFER_LINES: u16 = 128;

/// Hauteur maximale d'un sprite matériel affiché par le programme : le
/// tampon moins deux lignes (mots de contrôle et fin de liste DMA, selon
/// toute vraisemblance). Mesuré sous FS-UAE avec AMOS 1.2 : 16×126
/// s'affiche, 16×127, 16×128, 16×129 et 16×256 **n'apparaissent pas du
/// tout** ; avec AMOS Professional 2.00 : 16×126 s'affiche, 16×127 non.
/// La même règle vaut pour un tampon agrandi par `Set Sprite Buffer 200`
/// en première instruction (198 lignes affichées, 199 non), que l'export
/// n'emploie pas (voir la documentation du module).
pub const MAX_SPRITE_HEIGHT: u16 = SPRITE_BUFFER_LINES - 2;

/// Affichage choisi par le programme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// Sprites matériels (`Sprite 0,…`). `colours15` : images de 4 plans,
    /// affichées par AMOS sur des paires attachées (0/1, 2/3…) ; sinon
    /// images de 2 plans (3 couleurs). Une image de plus de 16 pixels
    /// occupe des sprites consécutifs, choisis par AMOS.
    Sprites {
        /// Images 15 couleurs (paires attachées).
        colours15: bool,
    },
    /// Bobs (`Bob 1,…`) dans l'écran ouvert par le programme.
    Bobs {
        /// Largeur de l'écran en pixels (320 en basse résolution, 640 en
        /// haute résolution).
        width: u32,
        /// Nombre de couleurs de `Screen Open` : 2 à 32, 64 (Extra
        /// Half-Brite) ou 4096 (HAM).
        colours: u32,
    },
}

/// Sprite du projet dans la banque : images `first` à `first + count - 1`
/// (numérotées à partir de 1, comme dans AMOS).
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
    /// Abscisse de l'image (coordonnées de l'écran, point chaud en haut à
    /// gauche).
    pub x: i32,
    /// Ordonnée de l'image.
    pub y: i32,
    /// Attente entre deux frames, en 50ᵉ de seconde (`Wait`, au moins 1).
    pub wait: u32,
}

/// Paramètres du programme.
#[derive(Debug, Clone)]
pub struct Params<'a> {
    /// Version d'AMOS visée (mots-clés reconnus, texte du premier `Rem`).
    pub version: Version,
    /// Titre (premier `Rem`, ASCII).
    pub title: &'a str,
    /// Affichage.
    pub display: Display,
    /// Images de la banque (toutes les frames de tous les sprites).
    pub images: &'a [SpriteImage],
    /// Sprites du projet et leurs images.
    pub objects: &'a [Object],
    /// Images (numérotées à partir de 1) affichées sans masque
    /// (`No Mask`) ; bobs seulement.
    pub no_mask: &'a [usize],
    /// Exemple, ou `None`.
    pub example: Option<Example>,
}

/// Programme produit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    /// Texte du programme tel qu'AMOS le liste (fins de ligne `\n`).
    pub text: String,
    /// Code tokenisé (section des lignes d'un fichier `.AMOS`).
    pub source: Vec<u8>,
    /// Numéro (à partir de 1) de la ligne `Do` de l'exemple.
    pub example_line: Option<usize>,
}

/// Masque de `Get Sprite Palette` des sprites 3 couleurs : registres 17–19,
/// 21–23, 25–27 et 29–31 (bit `n` = registre `n`).
pub const MASK_SPRITES_3: u32 = 0xEEEE_0000;
/// Masque de `Get Sprite Palette` des sprites 15 couleurs : registres
/// 17–31.
pub const MASK_SPRITES_15: u32 = 0xFFFE_0000;

/// Plus grand nombre d'instructions `No Mask` par ligne.
const NO_MASK_PER_LINE: usize = 8;

/// Programme AMOS Basic des sprites (voir la documentation du module).
///
/// ```
/// use sprite_formats::basic::amos::bank::SpriteImage;
/// use sprite_formats::basic::amos::{Display, Example, Object, Params, program};
/// let img = SpriteImage::from_indices(16, 2, 2, &[1; 32]).unwrap();
/// let g = program(&Params {
///     version: Default::default(),
///     title: "demo",
///     display: Display::Sprites { colours15: false },
///     images: &[img],
///     objects: &[Object { name: "spr".into(), first: 1, count: 1 }],
///     no_mask: &[],
///     example: Some(Example { x: 152, y: 127, wait: 10 }),
/// })
/// .unwrap();
/// assert!(g.text.contains("\nGet Sprite Palette $EEEE0000\n"));
/// assert!(g.text.contains("\n      Sprite 0,X Hard(X),Y Hard(Y),I\n"));
/// ```
///
/// # Erreurs
/// Aucune image, image d'une profondeur que l'affichage ne permet pas
/// (2 ou 4 plans pour les sprites), sprite plus haut que
/// [`MAX_SPRITE_HEIGHT`], ligne
/// trop longue pour l'éditeur d'AMOS (255 caractères).
pub fn program(p: &Params<'_>) -> Result<Generated, FormatError> {
    if p.images.is_empty() || p.objects.is_empty() {
        return Err(FormatError::Unsupported(tr!("aucun sprite")));
    }
    let mut lines: Vec<String> = Vec::new();
    let rem = |lines: &mut Vec<String>, text: String| {
        lines.push(format!("Rem {}", super::basic_ascii(&text)));
    };
    rem(
        &mut lines,
        format!(
            "{} : {}",
            p.title,
            // Une phrase entière par version, et non le nom du produit en
            // paramètre : la traduction allemande compose « AMOS-Basic-Programm »,
            // et le texte d'`amiga-amos` reste celui d'avant AMOS Professional.
            match p.version {
                Version::Creator => tr!("programme AMOS Basic genere par l'editeur de sprites"),
                Version::Professional => {
                    tr!("programme AMOS Professional genere par l'editeur de sprites")
                }
            }
        ),
    );
    rem(
        &mut lines,
        tr!(
            "Banque 1 (sprites) integree : {} image(s) et leur palette",
            p.images.len()
        ),
    );
    for o in p.objects {
        rem(
            &mut lines,
            tr!(
                "Sprite '{}' : images {} a {}",
                o.name,
                o.first,
                o.first + o.count - 1
            ),
        );
    }
    match p.display {
        Display::Sprites { colours15 } => {
            let depth = if colours15 { 4 } else { 2 };
            if let Some((i, img)) = p
                .images
                .iter()
                .enumerate()
                .find(|(_, img)| img.depth != depth)
            {
                return Err(FormatError::Unsupported(tr!(
                    "image {} : {} plans, {depth} attendus pour des sprites matériels",
                    i + 1,
                    img.depth
                )));
            }
            let height = p.images.iter().map(|i| i.height).max().unwrap_or(16);
            if height > MAX_SPRITE_HEIGHT {
                let config = match p.version {
                    Version::Creator => "AMOS1_2.Env",
                    Version::Professional => "s/AMOSPro_Interpreter_Config",
                };
                return Err(FormatError::Unsupported(tr!(
                    "sprite de {height} lignes : AMOS n'affiche pas un sprite matériel de plus de {MAX_SPRITE_HEIGHT} lignes (tampon de {SPRITE_BUFFER_LINES} lignes, {config}) ; réduire la hauteur ou afficher des bobs"
                )));
            }
            lines.push("Screen Open 0,320,256,16,Lowres".into());
            lines.push("Curs Off : Flash Off : Hide : Cls 0 : Wait Vbl".into());
            rem(
                &mut lines,
                if colours15 {
                    t("Couleurs 17 a 31 des sprites, lues dans la banque").into()
                } else {
                    t("Couleurs 17-19, 21-23, 25-27 et 29-31 des sprites, lues dans la banque")
                        .into()
                },
            );
            let mask = if colours15 {
                MASK_SPRITES_15
            } else {
                MASK_SPRITES_3
            };
            lines.push(format!("Get Sprite Palette ${mask:X}"));
        }
        Display::Bobs { width, colours } => {
            let res = if width > 320 { "Hires" } else { "Lowres" };
            lines.push(format!("Screen Open 0,{width},256,{colours},{res}"));
            lines.push("Curs Off : Flash Off : Hide : Cls 0 : Wait Vbl".into());
            rem(
                &mut lines,
                t("Couleurs de l'ecran (registres 0 a 31), lues dans la banque").into(),
            );
            lines.push("Get Sprite Palette".into());
            lines.push("Double Buffer".into());
            if !p.no_mask.is_empty() {
                rem(
                    &mut lines,
                    t("Images sans pixel transparent : l'index 0 est dessine").into(),
                );
                for chunk in p.no_mask.chunks(NO_MASK_PER_LINE) {
                    let list: Vec<String> = chunk.iter().map(|n| format!("No Mask {n}")).collect();
                    lines.push(list.join(" : "));
                }
            }
        }
    }
    let mut example_line = None;
    if let Some(e) = p.example {
        let o = &p.objects[0];
        rem(
            &mut lines,
            tr!(
                "Exemple : images {} a {} du sprite '{}' enchainees",
                o.first,
                o.first + o.count - 1,
                o.name
            ),
        );
        lines.push(format!("X={} : Y={} : D={}", e.x, e.y, e.wait.max(1)));
        lines.push("Do".into());
        example_line = Some(lines.len());
        lines.push(format!("   For I={} To {}", o.first, o.first + o.count - 1));
        lines.push(match p.display {
            Display::Sprites { .. } => "      Sprite 0,X Hard(X),Y Hard(Y),I".into(),
            Display::Bobs { .. } => "      Bob 1,X,Y,I".into(),
        });
        lines.push("      Wait D".into());
        lines.push("   Next I".into());
        lines.push("Loop".into());
    } else {
        rem(
            &mut lines,
            match p.display {
                Display::Sprites { .. } => {
                    t("Affichage : Sprite 0,X Hard(x),Y Hard(y),image (x, y : coordonnees de l'ecran)")
                }
                Display::Bobs { .. } => t("Affichage : Bob 1,x,y,image (x, y : coordonnees de l'ecran)"),
            }
            .into(),
        );
    }
    let mut text = String::new();
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    let source = tokenize::tokenize_program(&text, p.version)?;
    Ok(Generated {
        text,
        source,
        example_line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params<'a>(
        display: Display,
        images: &'a [SpriteImage],
        objects: &'a [Object],
        no_mask: &'a [usize],
    ) -> Params<'a> {
        Params {
            version: Version::Creator,
            title: "demo - Amiga OCS",
            display,
            images,
            objects,
            no_mask,
            example: Some(Example {
                x: 152,
                y: 120,
                wait: 6,
            }),
        }
    }

    /// Tampon des sprites matériels : 126 lignes admises, 127 refusées
    /// (AMOS n'afficherait rien) ; les bobs n'ont pas cette limite.
    #[test]
    fn sprite_buffer_height() {
        let objects = vec![Object {
            name: "grand".into(),
            first: 1,
            count: 1,
        }];
        let sprites = Display::Sprites { colours15: false };
        let ok = vec![SpriteImage::from_indices(16, 126, 2, &[1; 16 * 126]).unwrap()];
        assert!(program(&params(sprites, &ok, &objects, &[])).is_ok());
        let tall = vec![SpriteImage::from_indices(16, 127, 2, &[1; 16 * 127]).unwrap()];
        let err = program(&params(sprites, &tall, &objects, &[]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("127") && err.contains("126"), "{err}");
        let bobs = Display::Bobs {
            width: 320,
            colours: 4,
        };
        assert!(program(&params(bobs, &tall, &objects, &[])).is_ok());
    }

    /// Le texte produit est exactement le listing d'AMOS du code tokenisé
    /// (casse, espaces, indentation) : le fichier `.txt` est donc ce que
    /// l'utilisateur voit dans l'éditeur.
    #[test]
    fn text_is_the_amos_listing() {
        let img = SpriteImage::from_indices(16, 4, 4, &[3; 64]).unwrap();
        let images = vec![img.clone(), img];
        let objects = vec![Object {
            name: "heros".into(),
            first: 1,
            count: 2,
        }];
        for display in [
            Display::Sprites { colours15: true },
            Display::Bobs {
                width: 640,
                colours: 16,
            },
        ] {
            let g = program(&params(display, &images, &objects, &[2])).unwrap();
            let listed = tokenize::list_source(&g.source).unwrap();
            let trimmed: String = listed
                .lines()
                .map(|l| format!("{}\n", l.trim_end()))
                .collect();
            assert_eq!(trimmed, g.text, "{display:?}");
            assert_eq!(g.text.lines().nth(g.example_line.unwrap() - 1), Some("Do"));
            assert!(g.text.lines().all(|l| l.len() <= tokenize::MAX_LINE_CHARS));
        }
    }

    /// Vrai si une ligne du code tokenisé contient le jeton `code` à une
    /// position de jeton (les octets d'une valeur ne comptent pas).
    fn has_token(source: &[u8], code: u16) -> bool {
        tokenize::split_lines(source).unwrap().iter().any(|line| {
            let mut p = 2;
            while p + 1 < line.len() {
                let c = u16::from_be_bytes([line[p], line[p + 1]]);
                if c == code {
                    return true;
                }
                p += 2 + match c {
                    0 => return false,
                    tokenize::TK_VAR
                    | tokenize::TK_LABEL
                    | tokenize::TK_PROC_CALL
                    | tokenize::TK_LABEL_REF => 4 + usize::from(line[p + 4]).div_ceil(2) * 2,
                    tokenize::TK_INT | tokenize::TK_HEX | tokenize::TK_BIN | tokenize::TK_FLOAT => {
                        4
                    }
                    tokenize::TK_STRING | tokenize::TK_STRING_QUOTE => {
                        2 + usize::from(u16::from_be_bytes([line[p + 2], line[p + 3]])).div_ceil(2)
                            * 2
                    }
                    tokenize::TK_REM | tokenize::TK_QUOTE_REM => {
                        2 + usize::from(line[p + 3]).div_ceil(2) * 2
                    }
                    _ => tokenize::extra_len(c),
                };
            }
            false
        })
    }

    #[test]
    fn sprite_and_bob_programs() {
        let img = SpriteImage::from_indices(32, 3, 4, &[5; 96]).unwrap();
        let objects = vec![Object {
            name: "a".into(),
            first: 1,
            count: 1,
        }];
        let images = vec![img];
        let g = program(&params(
            Display::Sprites { colours15: true },
            &images,
            &objects,
            &[],
        ))
        .unwrap();
        for want in [
            "Screen Open 0,320,256,16,Lowres",
            "Curs Off : Flash Off : Hide : Cls 0 : Wait Vbl",
            "Get Sprite Palette $FFFE0000",
            "X=152 : Y=120 : D=6",
            "   For I=1 To 1",
            "      Sprite 0,X Hard(X),Y Hard(Y),I",
            "      Wait D",
            "Loop",
        ] {
            assert!(g.text.lines().any(|l| l == want), "{want}\n{}", g.text);
        }
        // Jetons de la table d'AMOS 1.2 : X Hard, Y Hard, Sprite, Get Sprite
        // Palette (variante à masque), Hide, Wait Vbl.
        for code in [0x0BEEu16, 0x0C06, 0x1A94, 0x1BC8, 0x1DE0, 0x0CCA] {
            assert!(has_token(&g.source, code), "{code:04X}");
        }
        // 2 plans attendus en 3 couleurs.
        assert!(
            program(&params(
                Display::Sprites { colours15: false },
                &images,
                &objects,
                &[]
            ))
            .is_err()
        );
        let many: Vec<usize> = (1..=10).collect();
        let g = program(&params(
            Display::Bobs {
                width: 320,
                colours: 4096,
            },
            &images,
            &objects,
            &many,
        ))
        .unwrap();
        for want in [
            "Screen Open 0,320,256,4096,Lowres",
            "Get Sprite Palette",
            "Double Buffer",
            "No Mask 1 : No Mask 2 : No Mask 3 : No Mask 4 : No Mask 5 : No Mask 6 : No Mask 7 : No Mask 8",
            "No Mask 9 : No Mask 10",
            "      Bob 1,X,Y,I",
        ] {
            assert!(g.text.lines().any(|l| l == want), "{want}\n{}", g.text);
        }
        // Bob, Get Sprite Palette sans masque, Double Buffer, No Mask n.
        for code in [0x1B9Eu16, 0x1BAE, 0x012C, 0x1D4E] {
            assert!(has_token(&g.source, code), "{code:04X}");
        }
        let mut p = params(
            Display::Bobs {
                width: 320,
                colours: 32,
            },
            &images,
            &objects,
            &[],
        );
        p.example = None;
        let g = program(&p).unwrap();
        assert_eq!(g.example_line, None);
        assert!(!g.text.contains("Do\n"));
        assert!(
            program(&params(
                Display::Bobs {
                    width: 320,
                    colours: 32
                },
                &[],
                &objects,
                &[]
            ))
            .is_err()
        );
    }

    /// AMOS Professional : même programme, mêmes jetons, seul le premier
    /// `Rem` nomme l'autre logiciel ; le message de refus d'un sprite trop
    /// haut cite le fichier de configuration d'AMOS Professional.
    #[test]
    fn professional_program() {
        let img = SpriteImage::from_indices(16, 4, 4, &[3; 64]).unwrap();
        let images = vec![img];
        let objects = vec![Object {
            name: "a".into(),
            first: 1,
            count: 1,
        }];
        for display in [
            Display::Sprites { colours15: true },
            Display::Bobs {
                width: 320,
                colours: 64,
            },
        ] {
            let creator = program(&params(display, &images, &objects, &[])).unwrap();
            let mut p = params(display, &images, &objects, &[]);
            p.version = Version::Professional;
            let pro = program(&p).unwrap();
            assert!(
                pro.text
                    .lines()
                    .next()
                    .unwrap()
                    .ends_with("programme AMOS Professional genere par l'editeur de sprites")
            );
            assert_eq!(
                pro.text.lines().skip(1).collect::<Vec<_>>(),
                creator.text.lines().skip(1).collect::<Vec<_>>()
            );
            let (a, b) = (
                tokenize::split_lines(&creator.source).unwrap(),
                tokenize::split_lines(&pro.source).unwrap(),
            );
            assert_eq!(a[1..], b[1..]);
            assert_eq!(
                tokenize::list_source(&pro.source).unwrap().lines().count(),
                b.len()
            );
        }
        let tall = vec![SpriteImage::from_indices(16, 127, 2, &[1; 16 * 127]).unwrap()];
        let mut p = params(Display::Sprites { colours15: false }, &tall, &objects, &[]);
        p.version = Version::Professional;
        let err = program(&p).unwrap_err().to_string();
        assert!(err.contains("AMOSPro_Interpreter_Config"), "{err}");
    }
}
