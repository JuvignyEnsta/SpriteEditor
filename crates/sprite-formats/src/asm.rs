//! Routines assembleur générées.
//!
//! ## ZX Spectrum — affichage d'un sprite masqué (`zx-linear`)
//!
//! - **CPU** : Zilog Z80. **Assembleur** : sjasmplus (syntaxe testée avec la
//!   version 1.21). **Machine** : ZX Spectrum 48K/128K (écran ULA en
//!   `$4000`).
//! - **Format des données** : export `zx-linear` *masqué* d'une frame (pour
//!   chaque ligne, pour chaque colonne d'octets : masque puis graphique ;
//!   puis un octet d'attribut par bloc 8×8).
//! - **Convention d'appel** : `IX` = adresse des données, `B` = hauteur en
//!   lignes, `C` = largeur en octets (largeur / 8), `D` = ligne écran
//!   0–191 (au **pixel** près), `E` = colonne 0–31 (au **caractère** près,
//!   soit 8 pixels).
//! - **Effet** : `écran = (écran AND masque) OR graphique` pour chaque
//!   octet, puis écriture des attributs des blocs couverts (ligne d'attributs
//!   `D / 8`, colonne `E`). Si `D` n'est pas multiple de 8, les attributs ne
//!   coïncident pas avec les blocs du sprite (color clash du Spectrum).
//! - **Registres détruits** : `AF`, `BC`, `DE`, `HL`, `IX` (en fin de
//!   données). Pile : 10 octets au plus (sauvegardes et appel de `zx_scr_addr`). Pas d'interruption désactivée par la
//!   routine.
//! - **Hypothèses** : le sprite tient entièrement à l'écran (aucun
//!   découpage) ; aucune protection contre le débordement de colonne.
//!
//! Cette routine est vérifiée dans l'émulateur Fuse par l'outil
//! `sprite-verify` (comparaison pixel par pixel de l'écran émulé avec le
//! rendu attendu).
//!
//! ## Autres routines et programmes d'exemple
//!
//! Chaque élément documente son CPU, son assembleur, sa convention d'appel
//! et les registres détruits dans son commentaire de tête :
//!
//! - Z80 (sjasmplus) : [`CPC_DRAW_MASKED`] et [`cpc_example_program`] (CPC),
//!   [`cpcplus_example_cpr`] (CPC Plus), [`msx1_example_rom`],
//!   [`msx2_example_rom`], [`TMS_G2_DRAW`] et [`coleco_example_rom`]
//!   (Coleco ADAM et ColecoVision, sprites matériels et Graphic II),
//!   [`msx1_g2_example_rom`] (MSX1, Graphic II),
//!   [`MSX2_BMP_DRAW`] et [`msx2_bmp_example_rom`]
//!   (MSX2, SCREEN 5 à 8), [`YJK_DRAW`] et [`yjk_example_rom`] (MSX2+ et
//!   turbo R, SCREEN 12), [`SAM_DRAW_MASKED`] et [`sam_example_sbt`] (SAM
//!   MODE 4), [`SAM_MODE2_DRAW`] et [`sam_mode_example_sbt`] (SAM MODE 1 à
//!   3), [`cpcplus_sw_example_cpr`] (CPC Plus, modes logiciels),
//!   [`next_example_nex`] (Spectrum Next, `--zxnext`) ;
//! - 6502 (vasm `vasm6502_oldstyle`), Apple //e : [`a2_draw_routine`] et
//!   [`a2_example`] (haute résolution), [`a2_lores_routine`] et
//!   [`a2_lores_example`] (basse et double basse résolution),
//!   [`a2_dhgr_routine`] et [`a2_dhgr_example`] (double haute résolution) ;
//! - 65816 (cc65 : `ca65` + `ld65`), Apple IIGS : [`GS_DRAW_MASKED`] et
//!   [`gs_example`] ;
//! - 68008 (vasm `vasmm68k_mot -m68008`), Sinclair QL : [`QL_DRAW_MASKED`] et
//!   [`ql_example`] ;
//! - 68000 (vasm `vasmm68k_mot`) : [`ST_DRAW_MASKED`] et [`st_example_prg`]
//!   (Atari ST/STE), [`falcon_planar_routine`], [`FALCON_TC_DRAW`] et
//!   [`falcon_example_prg`] (Falcon 030, code 68000), [`AMIGA_DRAW_MASKED`]
//!   (68000), [`AMIGA_BLIT_MASKED`] (blitter) et [`amiga_example`] (Amiga
//!   OCS/AGA, bitplans, EHB, HAM6) ;
//! - 6809 (vasm `vasm6809_oldstyle`) : [`thomson_draw_routine`] et
//!   [`thomson_example_rom`] (MO5, TO7, TO8, TO9) ; [`DRAGON_DRAW`] et
//!   [`dragon_example_source`] / [`dragon_example_binary`] (Dragon 32 et 64,
//!   code relogeable, cassette `.cas` écrite par l'export) ;
//! - 6502 (vasm `vasm6502_oldstyle`) : [`ORIC_DRAW_MASKED`] et
//!   [`oric_example_tap`] (Oric) ; [`PLUS4_DRAW_MASKED`] et
//!   [`plus4_example_prg`] (Commodore Plus/4, C16 et C116, TED) ;
//!   [`ELECTRON_DRAW`] et [`electron_example_source`] /
//!   [`electron_example_binary`] (Acorn Electron, routine relogeable,
//!   programme relogé à la page de chargement, cassette `.uef` écrite par
//!   l'export) ;
//!   [`atari_draw_routine`], [`atari_pm_routine`] et
//!   [`atari_example_xex`] (Atari 600XL et 800XL : sprite masqué sur un
//!   écran bitmap d'ANTIC, joueurs ; binaire `.xex` de l'Atari DOS 2
//!   produit par l'assembleur) ;
//! - Intel 8080 (sjasmplus `--i8080`), DAI : [`dai_draw_routine`] et
//!   [`dai_example_bin`] (liste d'affichage du générateur graphique) ;
//! - Z80 (sjasmplus), Enterprise : [`EP_DRAW_MASKED`] et [`ep_example_com`]
//!   (application EXOS de type 5, mode PIXEL de Nick) ;
//! - Z80 (sjasmplus), Micronique Hector : [`HECTOR_DRAW`] et
//!   [`hector_example_k7`] (cassette `.k7` produite par l'assembleur) ;
//! - Z80 (sjasmplus), Camputers Lynx 48K, 96K et 128K :
//!   [`lynx_draw_routine`] et [`lynx_example_tap`] (cassette `.tap`
//!   produite par l'assembleur, routines d'accès à la vidéo de la ROM) ;
//! - 8086 (vasm `vasmx86_std`) : [`VGA_DRAW_MASKED`] et [`vga_example_com`]
//!   (PC MCGA/VGA, mode 13h) ; [`CGA_DRAW_MASKED`], [`CGA_TEXT_DRAW_MASKED`]
//!   et [`cga_example_com`] (PC CGA, 320×200 et 160×100) ;
//!   [`EGA_DRAW_MASKED`] et [`ega_example_com`] (PC EGA, modes 0Dh et 10h) ;
//!   [`TANDY_DRAW_MASKED`] et [`tandy_example_com`] (Tandy 1000 SL/TL/RL,
//!   Video II 640×200 en 16 couleurs) ;
//! - ARM2 (vasm `vasmarm_std -m2`) : [`ARC_DRAW_MASKED`] et [`arc_example`]
//!   (Archimedes, RISC OS) ;
//! - TMS7020 (mini-assembleur interne [`crate::tms7000`], aucun assembleur
//!   externe) : [`exl100::draw_routine`] et [`exl100::example_binary`]
//!   (Exelvision EXL 100, mode graphique du TMS3556) ;
//! - Z80 (sjasmplus), Mattel Aquarius et Aquarius II : [`aquarius::SPRITE`]
//!   et [`aquarius::example_binary`] (blocs semi-graphiques, code
//!   relogeable lancé par `USR`).
//!
//! Tous sont assemblés par les tests de `export.rs` quand l'assembleur est
//! présent, et exécutés dans un émulateur par `sprite-verify`.

pub mod aquarius;
pub mod exl100;

/// Traduit les commentaires d'un source assembleur dans la langue courante
/// (sans effet en français, langue des sources).
///
/// `delim` est le délimiteur de commentaire de l'assembleur (`;` en
/// général, `#` pour vasm `vasmx86_std`). Pour chaque ligne, le texte qui
/// suit le premier délimiteur hors d'une chaîne `"…"` est cherché dans les
/// catalogues ; à défaut, dans les **modèles** de la table interne
/// `asm_comments::COMMENTS` (commentaires à champs `{…}` dont les valeurs
/// sont reprises dans la traduction). Le code, les étiquettes, les
/// blancs et l'alignement des commentaires ne changent pas ; un commentaire
/// inconnu reste tel quel.
///
/// ```
/// use sprite_formats::asm::localize_comments;
/// let src = "        ld a, 1     ; valeur\n";
/// assert_eq!(localize_comments(src, ';'), src); // langue non fixée : français
/// ```
pub fn localize_comments(src: &str, delim: char) -> String {
    let lang = sprite_i18n::lang();
    if lang == sprite_i18n::Lang::Fr {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len() + src.len() / 4);
    for line in src.split_inclusive('\n') {
        let (body, eol) = match line.strip_suffix('\n') {
            Some(b) => (b, "\n"),
            None => (line, ""),
        };
        match comment_start(body, delim) {
            Some(i) => {
                let (code, comment) = body.split_at(i + delim.len_utf8());
                let text = comment.trim();
                let lead = comment.len() - comment.trim_start().len();
                out.push_str(code);
                out.push_str(&comment[..lead]);
                out.push_str(&translate_comment(lang, text));
                out.push_str(&comment[lead + text.len()..]);
            }
            None => out.push_str(body),
        }
        out.push_str(eol);
    }
    out
}

/// Position du délimiteur de commentaire d'une ligne, hors d'une chaîne
/// `"…"` et d'un caractère `';'`.
fn comment_start(line: &str, delim: char) -> Option<usize> {
    let mut quoted = false;
    let bytes = line.as_bytes();
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == delim && !quoted {
            let quote_around = i > 0 && bytes[i - 1] == b'\'' && bytes.get(i + 1) == Some(&b'\'');
            if !quote_around {
                return Some(i);
            }
        }
    }
    None
}

/// Segment d'un texte à champs : littéral ou champ `{…}` (texte du champ).
#[derive(Debug, PartialEq, Eq)]
enum Segment<'a> {
    Text(String),
    Field(&'a str),
}

/// Découpe un modèle en segments (`{{` et `}}` donnent `{` et `}`).
fn segments(template: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("{{") || rest.starts_with("}}") {
            text.push(c);
            rest = &rest[2..];
        } else if c == '{'
            && let Some(end) = rest.find('}')
        {
            if !text.is_empty() {
                out.push(Segment::Text(std::mem::take(&mut text)));
            }
            out.push(Segment::Field(&rest[..=end]));
            rest = &rest[end + 1..];
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !text.is_empty() {
        out.push(Segment::Text(text));
    }
    out
}

/// Valeurs des champs si `text` suit le modèle (chaque champ capture au
/// moins un caractère, jusqu'à la première occurrence du littéral suivant).
fn match_template<'t>(template: &'t str, text: &str) -> Option<Vec<(&'t str, String)>> {
    let mut values = Vec::new();
    let mut pos = 0;
    let mut pending: Option<&str> = None;
    for seg in segments(template) {
        match seg {
            Segment::Field(f) => {
                if pending.is_some() {
                    return None; // deux champs contigus : ambigu
                }
                pending = Some(f);
            }
            Segment::Text(lit) => {
                let rest = &text[pos..];
                match pending.take() {
                    Some(f) => {
                        let at = rest.find(&lit)?;
                        if at == 0 {
                            return None;
                        }
                        values.push((f, rest[..at].to_owned()));
                        pos += at + lit.len();
                    }
                    None => {
                        if !rest.starts_with(&lit) {
                            return None;
                        }
                        pos += lit.len();
                    }
                }
            }
        }
    }
    match pending {
        Some(f) if pos < text.len() => values.push((f, text[pos..].to_owned())),
        Some(_) => return None,
        None if pos != text.len() => return None,
        None => {}
    }
    Some(values)
}

/// Remplit une traduction de modèle avec les valeurs relevées : champ
/// nommé par son nom, champs `{}` dans l'ordre.
fn fill(translation: &str, values: &[(&str, String)]) -> Option<String> {
    let mut positional = values.iter().filter(|(f, _)| *f == "{}").map(|(_, v)| v);
    let mut out = String::new();
    for seg in segments(translation) {
        match seg {
            Segment::Text(t) => out.push_str(&t),
            Segment::Field("{}") => out.push_str(positional.next()?),
            Segment::Field(f) => out.push_str(&values.iter().find(|(g, _)| *g == f)?.1),
        }
    }
    Some(out)
}

/// Traduction d'un commentaire : catalogue, puis modèles à champs.
fn translate_comment(lang: sprite_i18n::Lang, text: &str) -> String {
    let direct = sprite_i18n::t_in(lang, text);
    if direct != text || text.is_empty() {
        return direct.to_owned();
    }
    static TEMPLATES: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    let templates = TEMPLATES.get_or_init(|| {
        let mut v: Vec<&'static str> = crate::asm_comments::COMMENTS
            .iter()
            .copied()
            .filter(|c| c.contains('{'))
            .collect();
        // Les modèles les plus longs (les plus précis) d'abord.
        v.sort_by_key(|c| std::cmp::Reverse(c.len()));
        v
    });
    templates
        .iter()
        .find_map(|tpl| {
            let values = match_template(tpl, text)?;
            fill(sprite_i18n::t_in(lang, tpl), &values)
        })
        .unwrap_or_else(|| text.to_owned())
}

/// Source sjasmplus de la routine `zx_draw_masked` et de son sous-programme
/// `zx_scr_addr`.
pub const ZX_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; zx_draw_masked : affiche un sprite masqué au format zx-linear.
;   CPU Z80, assembleur sjasmplus, ZX Spectrum 48K/128K.
;   Entrée : IX = données (masque, graphique, ..., attributs)
;            B  = hauteur (lignes)     C = largeur (octets)
;            D  = ligne écran 0-191    E = colonne 0-31
;   Écran : (écran AND masque) OR graphique, puis attributs.
;   Détruit : AF, BC, DE, HL, IX.
; ---------------------------------------------------------------------------
zx_draw_masked:
        push de                 ; position d'origine (pour les attributs)
        push bc                 ; dimensions d'origine
.ligne:
        push bc
        push de
        call zx_scr_addr        ; HL = adresse de l'octet (D, E)
        ld b, c
.octet:
        ld a, (hl)
        and (ix+0)              ; masque : 1 = conserver l'écran
        or (ix+1)               ; graphique : 1 = encre
        ld (hl), a
        inc ix
        inc ix
        inc l                   ; colonne suivante (même ligne)
        djnz .octet
        pop de
        pop bc
        inc d                   ; ligne écran suivante
        djnz .ligne
        pop bc                  ; B = hauteur, C = largeur
        pop de                  ; D = ligne, E = colonne
        ld a, b
        add a, 7
        rrca
        rrca
        rrca
        and 0x1F
        ld b, a                 ; nombre de lignes d'attributs
        ld a, d
        rrca
        rrca
        rrca
        and 0x1F                ; ligne d'attributs = D / 8
        ld l, a
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl              ; HL = (D / 8) * 32
        ld a, l
        or e
        ld l, a                 ; + colonne
        ld de, 0x5800
        add hl, de              ; adresse de l'attribut
.attr_ligne:
        push bc
        push hl
        ld b, c
.attr_col:
        ld a, (ix+0)
        ld (hl), a
        inc ix
        inc hl
        djnz .attr_col
        pop hl
        ld de, 32
        add hl, de
        pop bc
        djnz .attr_ligne
        ret

; ---------------------------------------------------------------------------
; zx_scr_addr : HL = adresse écran de la ligne D (0-191), colonne E (0-31).
;   HL = 0x4000 | (D & 0xC0) << 5 | (D & 7) << 8 | (D & 0x38) << 2 | E
;   Détruit : AF.
; ---------------------------------------------------------------------------
zx_scr_addr:
        ld a, d
        and 0x07
        or 0x40
        ld h, a
        ld a, d
        rra
        rra
        rra
        and 0x18
        or h
        ld h, a
        ld a, d
        rla
        rla
        and 0xE0
        or e
        ld l, a
        ret
"#;

/// Programme d'exemple : fond rayé, puis affichage du sprite aux positions
/// données. `data` est le nom du fichier binaire `zx-linear` (une frame
/// masquée), `size` = (largeur en octets, hauteur en lignes). Le programme
/// produit un instantané `.sna` avec sjasmplus (`SAVESNA`).
pub fn zx_example_program(
    data: &str,
    sna: &str,
    width_bytes: u8,
    height: u8,
    positions: &[(u8, u8)],
) -> String {
    let mut calls = String::new();
    for &(y, col) in positions {
        calls.push_str(&format!(
            "        ld ix, sprite\n        ld b, {height}\n        ld c, {width_bytes}\n        ld d, {y}\n        ld e, {col}\n        call zx_draw_masked\n"
        ));
    }
    format!(
        r#"; Programme d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus <ce fichier>.asm  -> {sna}
        DEVICE ZXSPECTRUM48
        ORG 0x8000
start:
        di
        ld sp, 0xFF00
        ; Fond : lignes alternées 0xAA / 0x55, papier blanc, encre noire.
        ld b, 192
        ld de, 0                ; D = ligne 0, E = colonne 0
.fond:
        push bc
        push de
        call zx_scr_addr
        ld a, d
        and 1
        ld a, 0xAA
        jr z, .pair
        ld a, 0x55
.pair:
        ld b, 32
.fond_octet:
        ld (hl), a
        inc l
        djnz .fond_octet
        pop de
        pop bc
        inc d
        djnz .fond
        ld hl, 0x5800
        ld de, 0x5801
        ld bc, 767
        ld (hl), 0x38
        ldir
        ld a, 5                 ; bordure cyan
        out (0xFE), a
{calls}.boucle:
        jr .boucle

{routine}
sprite:
        INCBIN "{data}"

        SAVESNA "{sna}", start
"#,
        routine = ZX_DRAW_MASKED
    )
}

/// Source sjasmplus de la routine CPC `cpc_draw_masked` et de son
/// sous-programme `cpc_scr_addr`.
///
/// - **CPU** : Z80. **Assembleur** : sjasmplus 1.21. **Machine** : Amstrad
///   CPC 464/664/6128 (et Plus), écran standard en `&C000` (80 octets par
///   ligne, lignes d'une rangée de caractères espacées de `&800`).
/// - **Format** : export `cpc-linear` *masqué* d'une frame (masque puis
///   donnée pour chaque octet, lignes consécutives), identique dans les modes
///   0, 1 et 2.
/// - **`cpc_scr_addr`** : `D` = ligne 0–199, `E` = colonne d'octet 0–79 →
///   `HL` = adresse écran ; détruit `AF`, `BC`.
/// - **`cpc_draw_masked`** : `IX` = données, `B` = hauteur, `C` = largeur en
///   octets, `HL` = adresse écran du coin supérieur gauche ; effet `écran =
///   (écran AND masque) OR donnée` ; passage à la ligne suivante par `+&800`
///   (et `+&C050` en fin de rangée de caractères). Détruit `AF`, `BC`, `DE`,
///   `HL`, `IX`. Pile : 6 octets au plus.
/// - **Positionnement** : à l'octet près horizontalement (2, 4 ou 8 pixels
///   selon le mode), à la ligne près verticalement. Aucun découpage.
pub const CPC_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; cpc_draw_masked : affiche un sprite masqué au format cpc-linear.
;   CPU Z80, assembleur sjasmplus, Amstrad CPC (écran en &C000).
;   Entrée : IX = données (masque, donnée, ...)
;            B  = hauteur (lignes)     C = largeur (octets)
;            HL = adresse écran du coin supérieur gauche (voir cpc_scr_addr)
;   Écran : (écran AND masque) OR donnée.
;   Détruit : AF, BC, DE, HL, IX.
; ---------------------------------------------------------------------------
cpc_draw_masked:
.ligne:
        push bc
        push hl
        ld b, c
.octet:
        ld a, (hl)
        and (ix+0)              ; masque : 1 = conserver l'écran
        or (ix+1)               ; donnée codée comme la mémoire écran
        ld (hl), a
        inc ix
        inc ix
        inc hl
        djnz .octet
        pop hl
        ld a, h                 ; ligne suivante : +&800
        add a, 8
        ld h, a
        jr nc, .suite
        ld de, 0xC050           ; fin de rangée : -&4000 + &50 + &C000
        add hl, de
.suite:
        pop bc
        djnz .ligne
        ret

; ---------------------------------------------------------------------------
; cpc_scr_addr : HL = &C000 + (D / 8) * 80 + (D % 8) * &800 + E
;   D = ligne 0-199, E = colonne d'octet 0-79. Détruit : AF, BC.
; ---------------------------------------------------------------------------
cpc_scr_addr:
        ld a, d
        and 0xF8                ; (D / 8) * 8
        ld l, a
        ld h, 0
        add hl, hl              ; (D / 8) * 16
        ld b, h
        ld c, l
        add hl, hl
        add hl, hl              ; (D / 8) * 64
        add hl, bc              ; (D / 8) * 80
        ld a, d
        and 7
        add a, a
        add a, a
        add a, a                ; (D % 8) * 8
        or 0xC0
        add a, h
        ld h, a
        ld a, l
        add a, e
        ld l, a
        ret nc
        inc h
        ret
"#;

/// Paramètres du programme d'exemple CPC.
#[derive(Debug, Clone)]
pub struct CpcExample<'a> {
    /// Fichier binaire `cpc-linear` masqué (une frame).
    pub data: &'a str,
    /// Instantané produit.
    pub sna: &'a str,
    /// Mode écran 0, 1 ou 2.
    pub mode: u8,
    /// Codes Gate Array (`&40 + n`) des encres 0, 1, …
    pub inks: &'a [u8],
    /// Octet de remplissage du fond.
    pub fill: u8,
    /// Largeur du sprite en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet).
    pub positions: &'a [(u8, u8)],
}

/// Programme d'exemple CPC : mode et encres, fond uniforme, puis affichage
/// du sprite aux positions demandées ; produit un instantané `.sna`
/// (sjasmplus `SAVECPCSNA`).
pub fn cpc_example_program(e: &CpcExample<'_>) -> String {
    let CpcExample {
        data,
        sna,
        mode,
        inks,
        fill,
        width_bytes,
        height,
        positions,
    } = e.clone();
    let mut palette = String::new();
    for (pen, code) in inks.iter().enumerate() {
        palette.push_str(&format!(
            "        ld bc, 0x7F{pen:02X}\n        out (c), c\n        ld a, 0x{code:02X}\n        out (c), a\n"
        ));
    }
    let mut calls = String::new();
    for &(y, col) in positions {
        calls.push_str(&format!(
            "        ld d, {y}\n        ld e, {col}\n        call cpc_scr_addr\n        ld ix, sprite\n        ld b, {height}\n        ld c, {width_bytes}\n        call cpc_draw_masked\n"
        ));
    }
    let ga_mode = 0x8C | (mode & 3);
    format!(
        r#"; Programme d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus <ce fichier>.asm  -> {sna}
        DEVICE AMSTRADCPC6128
        ORG 0x4000
start:
        di
        ld sp, 0x3FF0
        ld bc, 0x7F{ga_mode:02X}         ; mode {mode}, ROM désactivées
        out (c), c
        ld bc, 0x7F10           ; bordure noire
        out (c), c
        ld a, 0x54
        out (c), a
{palette}        ld hl, 0xC000           ; fond uniforme
        ld de, 0xC001
        ld bc, 0x3FFF
        ld (hl), 0x{fill:02X}
        ldir
{calls}.boucle:
        jr .boucle

{routine}
sprite:
        INCBIN "{data}"

        SAVECPCSNA "{sna}", start
"#,
        routine = CPC_DRAW_MASKED
    )
}

/// Sprite placé par le programme d'exemple MSX : (x, y écran, numéro de
/// motif, couleur 1–15).
pub type MsxSprite = (u8, u8, u8, u8);

/// Cartouche MSX1 d'exemple (16 Ko en `&4000`, en-tête « AB ») : programme
/// le VDP TMS9918 en mode Graphic 1 (registres R0–R7), efface la VRAM,
/// copie les motifs de sprites en `&3800` puis la table d'attributs en
/// `&1B00` (Y écrit = ligne − 1, terminée par `&D0`). Taille 16×16 si
/// `size16`. Produit `rom` (sjasmplus `OUTPUT`).
pub fn msx1_example_rom(
    data: &str,
    rom: &str,
    size16: bool,
    backdrop: u8,
    sprites: &[MsxSprite],
) -> String {
    let r1 = if size16 { 0xC2 } else { 0xC0 };
    let mut attrs = String::new();
    for &(x, y, pat, col) in sprites {
        attrs.push_str(&format!(
            "        db {}, {x}, {pat}, {}\n",
            y.wrapping_sub(1),
            col & 0x0F
        ));
    }
    format!(
        r#"; Cartouche MSX1 d'exemple générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; VDP TMS9918 (ports &98 données, &99 contrôle).
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
        OUTPUT "{rom}"
        ORG 0x4000
        db "AB"
        dw init
        ds 12, 0
init:
        di
        ld hl, registres
        ld b, 8
        ld c, 0x80
.reg:   ld a, (hl)              ; valeur, puis &80 + numéro de registre
        out (0x99), a
        ld a, c
        out (0x99), a
        inc hl
        inc c
        djnz .reg
        ld de, 0x0000           ; VRAM entièrement à 0 (fond = couleur R7)
        call vram_ecriture
        ld bc, 0x4000
.efface:
        xor a
        out (0x98), a
        dec bc
        ld a, b
        or c
        jr nz, .efface
        ld de, 0x3800           ; générateur de motifs de sprites
        call vram_ecriture
        ld hl, motifs
        ld bc, motifs_fin - motifs
        call vram_copie
        ld de, 0x1B00           ; table d'attributs des sprites
        call vram_ecriture
        ld hl, attributs
        ld bc, attributs_fin - attributs
        call vram_copie
.boucle:
        jr .boucle

; vram_ecriture : adresse d'écriture VRAM = DE (14 bits). Détruit AF.
vram_ecriture:
        ld a, e
        out (0x99), a
        ld a, d
        and 0x3F
        or 0x40
        out (0x99), a
        ret

; vram_copie : copie BC octets depuis HL vers le port de données. Détruit AF, BC, HL.
vram_copie:
        ld a, (hl)
        out (0x98), a
        inc hl
        dec bc
        ld a, b
        or c
        jr nz, vram_copie
        ret

registres:
        db 0x00, 0x{r1:02X}, 0x06, 0x80, 0x00, 0x36, 0x07, 0x{backdrop:02X}
attributs:
{attrs}        db 0xD0
attributs_fin:
motifs:
        INCBIN "{data}"
motifs_fin:
        BLOCK 0x8000-$, 0
"#
    )
}

/// Routine Z80 d'affichage masqué en **Graphic II** (TMS9918A/9928A,
/// format `tms-graphic2`, sjasmplus).
///
/// Les ports et les adresses des tables sont des constantes que le programme
/// appelant définit (`VDP_DATA`, `VDP_CTRL`, `G2_PATTERNS`, `G2_COLOURS`) :
/// `$BE`/`$BF` sur le Coleco ADAM et le ColecoVision, `$98`/`$99` sur MSX.
/// Voir l'en-tête de la routine pour la convention d'appel.
pub const TMS_G2_DRAW: &str = r#"; ---------------------------------------------------------------------------
; tms_g2_draw : sprite masqué dans l'écran Graphic II (format tms-graphic2).
;   CPU Z80, assembleur sjasmplus. VDP TMS9918A/TMS9928A/TMS9929A.
;   Constantes à définir par l'appelant : VDP_DATA, VDP_CTRL (ports du VDP :
;   $BE/$BF sur Coleco ADAM et ColecoVision, $98/$99 sur MSX), G2_PATTERNS et
;   G2_COLOURS (adresses VRAM des tables des motifs et des couleurs, multiples
;   de 256). Table des noms : 0 à 255 dans chacun des trois tiers de l'écran.
;   Entrée : HL = données d'une frame, B = hauteur en lignes, C = largeur en
;            segments (largeur / 8), D = ligne écran 0-191 (au pixel près),
;            E = colonne 0-31 (au segment près, soit 8 pixels).
;   Effet : pour chaque segment de 8×1, motif = (motif AND masque) OR données,
;           couleur = (couleur AND couleur_and) OR couleur_or, à l'adresse
;           table + 256 × (ligne / 8) + 8 × colonne + (ligne AND 7).
;   Détruit : AF, AF', BC, DE, HL (en fin de données). Pile : 6 octets.
;   Hypothèses : le sprite tient entièrement à l'écran ; le VDP ne doit pas
;   être touché par une interruption pendant l'appel (bit 5 du registre 1 à 0,
;   ou interruption masquée) ; écran éteint (registre 1, bit 6 à 0) ou appel
;   dans les 4,3 ms qui suivent l'interruption de trame : 2 µs suffisent alors
;   entre deux accès à la VRAM, contre 8 µs écran allumé en Graphic II.
; ---------------------------------------------------------------------------
tms_g2_draw:
g2d_ligne:
        push bc
        push de
        ld b, c                 ; segments de la ligne
g2d_segment:
        ld a, d
        and 7
        ld c, a
        ld a, e
        add a, a
        add a, a
        add a, a
        or c
        ld c, a                 ; C = 8 × colonne + (ligne AND 7)
        ld a, d
        rrca
        rrca
        rrca
        and 0x1F                ; A = ligne / 8
        push af
        add a, G2_PATTERNS >> 8
        call g2d_rmw            ; motif : masque, données
        pop af
        add a, G2_COLOURS >> 8
        call g2d_rmw            ; couleur : AND, OR
        inc e
        djnz g2d_segment
        pop de
        pop bc
        inc d                   ; ligne suivante
        djnz g2d_ligne
        ret

; g2d_rmw : octet VRAM d'adresse A (poids fort, < $40) et C (poids faible)
; remplacé par (octet AND (HL)) OR (HL + 1) ; HL += 2. Détruit AF, AF'.
g2d_rmw:
        push af
        ld a, c
        out (VDP_CTRL), a       ; adresse, poids faible
        pop af
        push af
        out (VDP_CTRL), a       ; poids fort, bits 7-6 = 00 : lecture
        in a, (VDP_DATA)
        and (hl)
        inc hl
        or (hl)
        inc hl
        ex af, af'              ; octet modifié dans A'
        ld a, c
        out (VDP_CTRL), a
        pop af
        or 0x40                 ; bit 6 : écriture
        out (VDP_CTRL), a
        ex af, af'
        out (VDP_DATA), a
        ret
"#;

/// Paramètres de la cartouche MSX1 d'exemple en Graphic II
/// ([`msx1_g2_example_rom`], export `msx1-g2-rom`).
pub struct Msx1G2Example<'a> {
    /// Nom de la cartouche produite par sjasmplus (`OUTPUT`).
    pub rom: &'a str,
    /// Couleur de fond et de bordure (quartet bas du registre 7, 1–15).
    pub backdrop: u8,
    /// Fichier de données (une frame `tms-graphic2`).
    pub data: &'a str,
    /// Motifs du fond : octets des lignes paires et impaires.
    pub background: [u8; 2],
    /// Octet de couleur du fond (quartet haut : bits à 1).
    pub colour: u8,
    /// Largeur de la frame en segments.
    pub columns: u8,
    /// Hauteur de la frame en lignes.
    pub height: u8,
    /// Positions (colonne 0–31, ligne 0–191).
    pub positions: &'a [(u8, u8)],
}

/// Remplissage du fond Graphic II (motifs rayés, couleur unique) et appels
/// de [`TMS_G2_DRAW`] aux positions demandées : partie commune des
/// cartouches d'exemple ColecoVision/ADAM et MSX1. Les constantes
/// `VDP_DATA`, `G2_PATTERNS`, `G2_COLOURS` et la routine `vram_ecriture`
/// sont celles du programme appelant.
fn g2_background_and_calls(
    background: [u8; 2],
    colour: u8,
    columns: u8,
    height: u8,
    positions: &[(u8, u8)],
) -> String {
    let mut calls = format!(
        "        ld de, G2_PATTERNS      ; fond : motifs rayés (lignes paires, impaires)
        call vram_ecriture
        ld bc, 3072
.fond:  ld a, 0x{p0:02X}
        out (VDP_DATA), a
        ld a, 0x{p1:02X}
        out (VDP_DATA), a
        dec bc
        ld a, b
        or c
        jr nz, .fond
        ld de, G2_COLOURS       ; fond : une paire de couleurs
        call vram_ecriture
        ld bc, 6144
.couleur:
        ld a, 0x{colour:02X}
        out (VDP_DATA), a
        dec bc
        ld a, b
        or c
        jr nz, .couleur
",
        p0 = background[0],
        p1 = background[1],
    );
    for &(col, line) in positions {
        calls.push_str(&format!(
            "        ld hl, sprite           ; colonne {col}, ligne {line}\n        ld bc, 0x{height:02X}{columns:02X}\n        ld de, 0x{line:02X}{col:02X}\n        call tms_g2_draw\n"
        ));
    }
    calls
}

/// Cartouche MSX1 d'exemple en **Graphic II** (SCREEN 2 ; sjasmplus, Z80),
/// sur le modèle de [`msx1_example_rom`] : 16 Ko en `&4000`, en-tête « AB »
/// (le BIOS appelle `INIT` au démarrage), interruptions masquées, état du
/// VDP lu (bascule d'écriture remise à zéro), registres écran éteint
/// (R0 = `&02` : M3, R1 = `&80` : 16 Ko, écran et interruption coupés,
/// R2 = `&06` : noms en `&1800`, R3 = `&FF` : couleurs en `&2000`, R4 =
/// `&03` : motifs en `&0000`, R5 = `&36`, R6 = `&07`, R7 = fond), VRAM
/// effacée, table des noms remplie de 0 à 255 par tiers (comme `SCREEN 2`
/// du MSX-BASIC), table des sprites terminée par `&D0` (aucun sprite
/// matériel), fond rayé, appels de [`TMS_G2_DRAW`] (ports `&98`/`&99` en
/// constantes), écran allumé (R1 = `&C0`) et boucle infinie. Le fichier fait
/// exactement 16 Ko (`ASSERT` si les données débordent).
pub fn msx1_g2_example_rom(e: &Msx1G2Example<'_>) -> String {
    let calls = g2_background_and_calls(e.background, e.colour, e.columns, e.height, e.positions);
    format!(
        r#"; Cartouche MSX1 d'exemple (Graphic II, SCREEN 2) générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; VDP TMS9918A/9928A/9929A (ports &98 données, &99 contrôle).
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
VDP_DATA    EQU 0x98
VDP_CTRL    EQU 0x99
G2_PATTERNS EQU 0x0000
G2_COLOURS  EQU 0x2000
        OUTPUT "{rom}"
        ORG 0x4000
        db "AB"
        dw init
        ds 12, 0
init:
        di
        in a, (VDP_CTRL)        ; lecture de l'état : bascule d'écriture remise à zéro
        ld hl, registres
        ld b, 8
        ld c, 0x80
.reg:   ld a, (hl)              ; valeur, puis &80 + numéro de registre
        out (VDP_CTRL), a
        ld a, c
        out (VDP_CTRL), a
        inc hl
        inc c
        djnz .reg
        ld de, 0x0000           ; VRAM entièrement à 0 (motifs et couleurs : fond R7)
        call vram_ecriture
        ld bc, 0x4000
.efface:
        xor a
        out (VDP_DATA), a
        dec bc
        ld a, b
        or c
        jr nz, .efface
        ld de, 0x1800           ; table des noms : 0 à 255 dans chaque tiers
        call vram_ecriture
        ld b, 3
.tiers: xor a
.nom:   out (VDP_DATA), a
        inc a
        jr nz, .nom
        djnz .tiers
        ld de, 0x1B00           ; table des sprites : &D0 arrête la lecture (aucun sprite)
        call vram_ecriture
        ld a, 0xD0
        out (VDP_DATA), a
{calls}        ld a, 0xC0              ; écran allumé (R1 bit 6), interruption coupée
        out (VDP_CTRL), a
        ld a, 0x81
        out (VDP_CTRL), a
.boucle:
        jr .boucle

; vram_ecriture : adresse d'écriture VRAM = DE (14 bits). Détruit AF.
vram_ecriture:
        ld a, e
        out (VDP_CTRL), a
        ld a, d
        and 0x3F
        or 0x40
        out (VDP_CTRL), a
        ret

registres:
        db 0x02, 0x80, 0x06, 0xFF, 0x03, 0x36, 0x07, 0x{backdrop:02X}
{routine}sprite:
        INCBIN "{data}"
fin:
        ASSERT fin <= 0x8000, "cartouche de plus de 16 Ko"
        BLOCK 0x8000 - fin, 0xFF
"#,
        rom = e.rom,
        backdrop = e.backdrop & 0x0F,
        routine = TMS_G2_DRAW,
        data = e.data,
    )
}

/// Contenu affiché par la cartouche d'exemple ColecoVision / Coleco ADAM.
pub enum ColecoContent<'a> {
    /// Sprites matériels (modes `hw-sprite` et `hw-composite`) : motifs
    /// `msx1-patterns` copiés en `$3800`, table d'attributs en `$1B00`.
    Sprites {
        /// Fichier des motifs.
        patterns: &'a str,
        /// Sprites de 16×16 (bit SI du registre 1).
        size16: bool,
        /// Sprites placés (x, y écran, numéro de motif, couleur 1–15).
        sprites: &'a [MsxSprite],
    },
    /// Sprite logiciel Graphic II (`sw-graphic2`) : une frame `tms-graphic2`
    /// affichée par [`TMS_G2_DRAW`] sur un fond rayé.
    Graphic2 {
        /// Fichier de données (une frame `tms-graphic2`).
        data: &'a str,
        /// Motifs du fond : octets des lignes paires et impaires.
        background: [u8; 2],
        /// Octet de couleur du fond (quartet haut : bits à 1).
        colour: u8,
        /// Largeur de la frame en segments.
        columns: u8,
        /// Hauteur de la frame en lignes.
        height: u8,
        /// Positions (colonne 0–31, ligne 0–191).
        positions: &'a [(u8, u8)],
    },
}

/// Paramètres de la cartouche d'exemple ColecoVision / Coleco ADAM.
pub struct ColecoExample<'a> {
    /// Nom de la cartouche produite par sjasmplus (`OUTPUT`).
    pub rom: &'a str,
    /// Couleur de fond et de bordure (quartet bas du registre 7, 1–15).
    pub backdrop: u8,
    /// Contenu affiché.
    pub content: ColecoContent<'a>,
}

/// Taille maximale d'une cartouche ColecoVision (`$8000`–`$FFFF`).
pub const COLECO_ROM_MAX: usize = 0x8000;

/// Cartouche d'exemple ColecoVision / Coleco ADAM (sjasmplus, Z80) : en-tête
/// `$55, $AA` en `$8000` (OS7 saute à `START_GAME`, `$800A`, sans écran
/// titre), vecteurs RST/IRQ/NMI de `$800C` à `$8023` réduits à des retours,
/// puis : interruptions masquées, pile en `$7400` (1 Ko de RAM du
/// ColecoVision, `$7000`–`$73FF`, RAM interne de l'ADAM), son coupé
/// (SN76489, port `$FF`), VDP en **Graphic II** écran éteint (R0 = `$02`,
/// R1 = `$80` + bit SI, R2 = `$06` : noms en `$1800`, R3 = `$FF` : couleurs
/// en `$2000`, R4 = `$03` : motifs en `$0000`, R5 = `$36` : attributs des
/// sprites en `$1B00`, R6 = `$07` : motifs des sprites en `$3800`, R7 =
/// fond), VRAM effacée, table des noms remplie de 0 à 255 par tiers, puis le
/// contenu ([`ColecoContent`]), écran allumé (R1 bit 6) et boucle infinie.
/// L'interruption du VDP (NMI) reste coupée (R1 bit 5 = 0). Ports du VDP
/// `$BE` (données) et `$BF` (contrôle). Le fichier est complété à un
/// multiple de 8 Ko par `$FF`.
pub fn coleco_example_rom(e: &ColecoExample<'_>) -> String {
    let (size_bit, content, tail) = match &e.content {
        ColecoContent::Sprites {
            patterns,
            size16,
            sprites,
        } => {
            let mut attrs = String::new();
            for &(x, y, pat, col) in *sprites {
                attrs.push_str(&format!(
                    "        db {}, {x}, {pat}, {}\n",
                    y.wrapping_sub(1),
                    col & 0x0F
                ));
            }
            (
                if *size16 { 0x02 } else { 0x00 },
                "        ld de, 0x3800           ; générateur de motifs de sprites
        call vram_ecriture
        ld hl, motifs
        ld bc, motifs_fin - motifs
        call vram_copie
        ld de, 0x1B00           ; table d'attributs des sprites (Y écrit = ligne - 1)
        call vram_ecriture
        ld hl, attributs
        ld bc, attributs_fin - attributs
        call vram_copie
"
                .to_owned(),
                format!(
                    "attributs:\n{attrs}        db 0xD0                 ; fin de la table\nattributs_fin:\nmotifs:\n        INCBIN \"{patterns}\"\nmotifs_fin:\n"
                ),
            )
        }
        ColecoContent::Graphic2 {
            data,
            background,
            colour,
            columns,
            height,
            positions,
        } => {
            let calls = g2_background_and_calls(*background, *colour, *columns, *height, positions);
            (
                0x00,
                calls,
                format!("{TMS_G2_DRAW}sprite:\n        INCBIN \"{data}\"\n"),
            )
        }
    };
    let r1 = 0x80 | size_bit;
    format!(
        r#"; Cartouche ColecoVision / Coleco ADAM d'exemple générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; VDP TMS9928A (ports $BE données, $BF contrôle).
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
; Sur l'ADAM, une cartouche présente au démarrage est lancée par OS7 comme
; sur le ColecoVision ; l'en-tête $55 $AA saute l'écran titre d'OS7.
VDP_DATA    EQU 0xBE
VDP_CTRL    EQU 0xBF
G2_PATTERNS EQU 0x0000
G2_COLOURS  EQU 0x2000
        OUTPUT "{rom}"
        ORG 0x8000
        db 0x55, 0xAA           ; cartouche sans écran titre (OS7 : START_GAME)
        dw 0, 0, 0, 0           ; tables d'OS7 inutilisées
        dw debut                ; $800A : START_GAME
        REPT 7                  ; $800C-$8020 : RST 08h à 30h et IRQ
        ret
        nop
        nop
        ENDR
        retn                    ; $8021 : NMI (interruption du VDP, coupée)
        nop
debut:
        di
        ld sp, 0x7400
        ld a, 0x9F              ; SN76489 : les quatre voix muettes
        out (0xFF), a
        ld a, 0xBF
        out (0xFF), a
        ld a, 0xDF
        out (0xFF), a
        ld a, 0xFF
        out (0xFF), a
        in a, (VDP_CTRL)        ; lecture de l'état : bascule d'écriture remise à zéro
        ld hl, registres
        ld b, 8
        ld c, 0x80
.reg:   ld a, (hl)              ; valeur, puis &80 + numéro de registre
        out (VDP_CTRL), a
        ld a, c
        out (VDP_CTRL), a
        inc hl
        inc c
        djnz .reg
        ld de, 0x0000           ; VRAM entièrement à 0 (motifs et couleurs : fond R7)
        call vram_ecriture
        ld bc, 0x4000
.efface:
        xor a
        out (VDP_DATA), a
        dec bc
        ld a, b
        or c
        jr nz, .efface
        ld de, 0x1800           ; table des noms : 0 à 255 dans chaque tiers
        call vram_ecriture
        ld b, 3
.tiers: xor a
.nom:   out (VDP_DATA), a
        inc a
        jr nz, .nom
        djnz .tiers
{content}        ld a, 0x{r1_on:02X}              ; écran allumé (R1 bit 6), NMI coupée
        out (VDP_CTRL), a
        ld a, 0x81
        out (VDP_CTRL), a
.boucle:
        jr .boucle

; vram_ecriture : adresse d'écriture VRAM = DE (14 bits). Détruit AF.
vram_ecriture:
        ld a, e
        out (VDP_CTRL), a
        ld a, d
        and 0x3F
        or 0x40
        out (VDP_CTRL), a
        ret

; vram_copie : copie BC octets depuis HL vers le port de données. Détruit AF, BC, HL.
vram_copie:
        ld a, (hl)
        out (VDP_DATA), a
        inc hl
        dec bc
        ld a, b
        or c
        jr nz, vram_copie
        ret

registres:
        db 0x02, 0x{r1:02X}, 0x06, 0xFF, 0x03, 0x36, 0x07, 0x{backdrop:02X}
{tail}fin:
        ASSERT fin <= 0x10000, "cartouche de plus de 32 Ko"
        IF (fin & 0x1FFF) != 0
        BLOCK 0x2000 - (fin & 0x1FFF), 0xFF
        ENDIF
"#,
        rom = e.rom,
        r1_on = r1 | 0x40,
        backdrop = e.backdrop & 0x0F,
    )
}

/// Cartouche CPC Plus / GX4000 d'exemple (`.cpr`, sjasmplus `SAVECPR`) :
/// initialise le CRTC (valeurs standard 50 Hz), le mode 1, déverrouille
/// l'ASIC (séquence de 17 octets sur `&BCxx`), connecte ses registres en
/// `&4000` (RMR2 = `&B8`), copie les données du sprite 0 (export
/// `cpcplus-asic`, 256 octets) et la palette des sprites (30 octets en
/// `&6422`), fixe l'encre 0 et la bordure (`background`, code `0xRGB`), puis
/// la position (`x`, `y`) et le registre d'agrandissement `mag` (écrit en
/// dernier).
pub fn cpcplus_example_cpr(
    data: &str,
    palette: &str,
    cpr: &str,
    background: u16,
    x: u16,
    y: u16,
    mag: u8,
) -> String {
    let (rb, g) = (
        ((background >> 8) & 0xF) << 4 | (background & 0xF),
        (background >> 4) & 0xF,
    );
    format!(
        r#"; Cartouche CPC Plus d'exemple générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; ASIC du CPC Plus / GX4000.
; Assemblage : sjasmplus <ce fichier>.asm  -> {cpr}
        DEVICE AMSTRADCPCPLUS
        ORG 0x0000
start:
        di
        im 1
        ld sp, 0xBFF0
        ld hl, crtc             ; registres 0 à 13 du CRTC
        ld bc, 0xBC00
        ld e, 0
.crtc:  out (c), e              ; &BCxx : sélection du registre
        inc b
        ld a, (hl)
        out (c), a              ; &BDxx : valeur
        dec b
        inc hl
        inc e
        ld a, e
        cp 14
        jr nz, .crtc
        ld bc, 0x7F00
        ld a, 0x89              ; mode 1, ROM haute coupée, ROM basse (cartouche) active
        out (c), a
        ld hl, deverrouillage   ; séquence de déverrouillage de l'ASIC
        ld b, 0xBC
        ld e, 17
.dev:   ld a, (hl)
        out (c), a
        inc hl
        dec e
        jr nz, .dev
        ld bc, 0x7F00
        ld a, 0xB8              ; RMR2 : registres de l'ASIC en &4000-&7FFF
        out (c), a
        ld hl, 0xC000           ; écran à l'encre 0
        ld de, 0xC001
        ld bc, 0x3FFF
        ld (hl), 0
        ldir
        ld hl, donnees          ; données du sprite 0
        ld de, 0x4000
        ld bc, 256
        ldir
        ld hl, palette          ; couleurs 1 à 15 des sprites
        ld de, 0x6422
        ld bc, 30
        ldir
        ld a, 0x{rb:02X}               ; encre 0 et bordure : RRRRBBBB, 0000GGGG
        ld (0x6400), a
        ld (0x6420), a
        ld a, 0x{g:02X}
        ld (0x6401), a
        ld (0x6421), a
        ld hl, {x}
        ld (0x6000), hl         ; X du sprite 0
        ld hl, {y}
        ld (0x6002), hl         ; Y du sprite 0
        ld a, 0x{mag:02X}
        ld (0x6004), a          ; agrandissement, écrit en dernier
.boucle:
        jr .boucle
crtc:
        db 63, 40, 46, 0x8E, 38, 0, 25, 30, 0, 7, 0, 0, 0x30, 0x00
deverrouillage:
        db 0xFF, 0x00, 0xFF, 0x77, 0xB3, 0x51, 0xA8, 0xD4, 0x62, 0x39, 0x9C, 0x46, 0x2B, 0x15, 0x8A, 0xCD, 0xEE
donnees:
        INCBIN "{data}", 0, 256
palette:
        INCBIN "{palette}", 0, 30

        SAVECPR "{cpr}", 1
"#
    )
}

/// Cartouche CPC Plus / GX4000 d'exemple pour un **méta-sprite** (ADR-060,
/// `.cpr`, sjasmplus `SAVECPR`) : même initialisation que
/// [`cpcplus_example_cpr`] (CRTC 50 Hz, mode 1, ASIC déverrouillé, RMR2 =
/// `&B8`, palette des sprites en `&6422`, encre 0 et bordure
/// `background`), copie des `positions.len()` tuiles de la première frame
/// (256 octets chacune, consécutives au début du fichier `data` de
/// `cpcplus-asic`) en `&4000`, `&4100`…, puis, pour chaque sprite `k`, X
/// (pixels du mode 2) et Y (lignes) en `&6000 + 8k` / `&6002 + 8k` et le
/// registre d'agrandissement `mag` en `&6004 + 8k`, écrit en dernier.
/// 16 tuiles au plus (16 sprites de l'ASIC), au moins une.
pub fn cpcplus_meta_example_cpr(
    data: &str,
    palette: &str,
    cpr: &str,
    background: u16,
    positions: &[(u16, u16)],
    mag: u8,
) -> String {
    let (rb, g) = (
        ((background >> 8) & 0xF) << 4 | (background & 0xF),
        (background >> 4) & 0xF,
    );
    let n = positions.len().clamp(1, 16);
    let bytes = 256 * n;
    let mut regs = String::new();
    for (k, &(x, y)) in positions.iter().take(16).enumerate() {
        let at = 0x6000 + 8 * k;
        regs.push_str(&format!(
            "        ld hl, {x}\n        ld (0x{at:04X}), hl         ; X du sprite {k}\n        ld hl, {y}\n        ld (0x{:04X}), hl         ; Y du sprite {k}\n        ld a, 0x{mag:02X}\n        ld (0x{:04X}), a          ; agrandissement, écrit en dernier\n",
            at + 2,
            at + 4
        ));
    }
    format!(
        r#"; Cartouche CPC Plus d'exemple (méta-sprite) générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; ASIC du CPC Plus / GX4000.
; {n} tuile(s) 16x16 = sprites 0 à {last} de l'ASIC.
; Assemblage : sjasmplus <ce fichier>.asm  -> {cpr}
        DEVICE AMSTRADCPCPLUS
        ORG 0x0000
start:
        di
        im 1
        ld sp, 0xBFF0
        ld hl, crtc             ; registres 0 à 13 du CRTC
        ld bc, 0xBC00
        ld e, 0
.crtc:  out (c), e              ; &BCxx : sélection du registre
        inc b
        ld a, (hl)
        out (c), a              ; &BDxx : valeur
        dec b
        inc hl
        inc e
        ld a, e
        cp 14
        jr nz, .crtc
        ld bc, 0x7F00
        ld a, 0x89              ; mode 1, ROM haute coupée, ROM basse (cartouche) active
        out (c), a
        ld hl, deverrouillage   ; séquence de déverrouillage de l'ASIC
        ld b, 0xBC
        ld e, 17
.dev:   ld a, (hl)
        out (c), a
        inc hl
        dec e
        jr nz, .dev
        ld bc, 0x7F00
        ld a, 0xB8              ; RMR2 : registres de l'ASIC en &4000-&7FFF
        out (c), a
        ld hl, 0xC000           ; écran à l'encre 0
        ld de, 0xC001
        ld bc, 0x3FFF
        ld (hl), 0
        ldir
        ld hl, donnees          ; tuiles : sprites 0 à {last}
        ld de, 0x4000
        ld bc, {bytes}
        ldir
        ld hl, palette          ; couleurs 1 à 15 des sprites
        ld de, 0x6422
        ld bc, 30
        ldir
        ld a, 0x{rb:02X}               ; encre 0 et bordure : RRRRBBBB, 0000GGGG
        ld (0x6400), a
        ld (0x6420), a
        ld a, 0x{g:02X}
        ld (0x6401), a
        ld (0x6421), a
{regs}.boucle:
        jr .boucle
crtc:
        db 63, 40, 46, 0x8E, 38, 0, 25, 30, 0, 7, 0, 0, 0x30, 0x00
deverrouillage:
        db 0xFF, 0x00, 0xFF, 0x77, 0xB3, 0x51, 0xA8, 0xD4, 0x62, 0x39, 0x9C, 0x46, 0x2B, 0x15, 0x8A, 0xCD, 0xEE
donnees:
        INCBIN "{data}", 0, {bytes}
palette:
        INCBIN "{palette}", 0, 30

        SAVECPR "{cpr}", 1
"#,
        last = n - 1
    )
}

/// Taille maximale (octets, masque compris) de la première frame qu'accepte
/// [`cpcplus_sw_example_cpr`] avec 16 encres et une position : 16 384 octets
/// de la banque moins le code, les tables et les encres, arrondis vers le bas
/// (le code mesuré occupe 202 octets avec une position ; marge pour d'autres
/// positions).
pub const CPCPLUS_SW_CPR_FRAME_MAX: usize = 16_000;

/// Paramètres de la cartouche d'exemple des modes logiciels du CPC Plus.
#[derive(Debug, Clone)]
pub struct CpcPlusSwExample<'a> {
    /// Fichier binaire `cpc-linear` masqué (seule la première frame, de
    /// `width_bytes × height × 2` octets, est incluse et affichée).
    pub data: &'a str,
    /// Fichier `.pal` de `cpc-linear` (2 octets par encre, encre 0 d'abord).
    pub palette: &'a str,
    /// Nombre d'encres du fichier `.pal` (16, 4 ou 2).
    pub inks: u8,
    /// Cartouche produite.
    pub cpr: &'a str,
    /// Mode écran 0, 1 ou 2.
    pub mode: u8,
    /// Octet de remplissage du fond.
    pub fill: u8,
    /// Largeur du sprite en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet).
    pub positions: &'a [(u8, u8)],
}

/// Cartouche CPC Plus / GX4000 d'exemple pour les modes logiciels (`.cpr`,
/// sjasmplus `SAVECPR`) : CRTC standard 50 Hz, mode écran `mode` (Gate Array
/// `&88 | mode` : ROM basse = cartouche, ROM haute coupée), déverrouillage
/// de l'ASIC, registres connectés en `&4000` (RMR2 = `&B8`), encres copiées
/// en `&6400` depuis le fichier `.pal` et encre 0 recopiée dans la bordure
/// (`&6420` ; les registres de couleur ne sont pas relus), fond rempli de
/// `fill`, puis [`CPC_DRAW_MASKED`] aux positions demandées (à l'octet près
/// horizontalement, à la ligne près verticalement). CPU Z80, interruptions
/// coupées. Seule la première frame est incluse ; la cartouche est une
/// unique banque de 16 Ko (`SAVECPR …, 1`) et un `ASSERT` fait échouer
/// l'assemblage si le programme et la frame la dépassent (environ
/// 16 150 octets de frame au plus en mode 0 : voir
/// [`CPCPLUS_SW_CPR_FRAME_MAX`]).
pub fn cpcplus_sw_example_cpr(e: &CpcPlusSwExample<'_>) -> String {
    let CpcPlusSwExample {
        data,
        palette,
        inks,
        cpr,
        mode,
        fill,
        width_bytes,
        height,
        positions,
    } = e.clone();
    let mut calls = String::new();
    for &(y, col) in positions {
        calls.push_str(&format!(
            "        ld d, {y}\n        ld e, {col}\n        call cpc_scr_addr\n        ld ix, sprite\n        ld b, {height}\n        ld c, {width_bytes}\n        call cpc_draw_masked\n"
        ));
    }
    let ga_mode = 0x88 | (mode & 3);
    let pal_len = 2 * inks as u16;
    let frame_len = 2 * width_bytes as u32 * height as u32;
    format!(
        r#"; Cartouche CPC Plus d'exemple (mode logiciel) générée par l'éditeur de
; sprites rétro. CPU Z80, assembleur sjasmplus ; encres de l'ASIC.
; Assemblage : sjasmplus <ce fichier>.asm  -> {cpr}
        DEVICE AMSTRADCPCPLUS
        ORG 0x0000
start:
        di
        im 1
        ld sp, 0xBFF0
        ld hl, crtc             ; registres 0 à 13 du CRTC
        ld bc, 0xBC00
        ld e, 0
.crtc:  out (c), e              ; &BCxx : sélection du registre
        inc b
        ld a, (hl)
        out (c), a              ; &BDxx : valeur
        dec b
        inc hl
        inc e
        ld a, e
        cp 14
        jr nz, .crtc
        ld bc, 0x7F00
        ld a, 0x{ga_mode:02X}              ; mode {mode}, ROM haute coupée, ROM basse (cartouche) active
        out (c), a
        ld hl, deverrouillage   ; séquence de déverrouillage de l'ASIC
        ld b, 0xBC
        ld e, 17
.dev:   ld a, (hl)
        out (c), a
        inc hl
        dec e
        jr nz, .dev
        ld bc, 0x7F00
        ld a, 0xB8              ; RMR2 : registres de l'ASIC en &4000-&7FFF
        out (c), a
        ld hl, encres           ; encres 0 à {last} : RRRRBBBB, 0000GGGG
        ld de, 0x6400
        ld bc, {pal_len}
        ldir
        ld hl, encres           ; bordure = encre 0
        ld de, 0x6420
        ldi
        ldi
        ld hl, 0xC000           ; fond uniforme
        ld de, 0xC001
        ld bc, 0x3FFF
        ld (hl), 0x{fill:02X}
        ldir
{calls}.boucle:
        jr .boucle
crtc:
        db 63, 40, 46, 0x8E, 38, 0, 25, 30, 0, 7, 0, 0, 0x30, 0x00
deverrouillage:
        db 0xFF, 0x00, 0xFF, 0x77, 0xB3, 0x51, 0xA8, 0xD4, 0x62, 0x39, 0x9C, 0x46, 0x2B, 0x15, 0x8A, 0xCD, 0xEE

{routine}
encres:
        INCBIN "{palette}", 0, {pal_len}
sprite:
        INCBIN "{data}", 0, {frame_len}
        ASSERT $ <= 0x4000      ; la cartouche est une seule banque de 16 Ko

        SAVECPR "{cpr}", 1
"#,
        last = inks.saturating_sub(1),
        routine = CPC_DRAW_MASKED
    )
}

/// Cartouche MSX2 d'exemple (V9938, sprites en mode 2) : programme le VDP
/// en Graphic 4 (SCREEN 5, 192 lignes ; R0 = `&06`, R1 = `&42` pour des
/// sprites 16×16, R5 = `&EF` et R11 = 0 → attributs en `&7600` et table de
/// couleurs en `&7400`, R6 = `&0F` → motifs en `&7800`, R8 = `&08`), efface
/// la page 0, charge la palette (R16 = 0 puis 32 octets sur le port `&9A`),
/// les motifs (`.pat`), les couleurs par ligne (`.col`, 16 octets par
/// sprite) et les attributs (Y écrit = ligne − 1, motif, fin `&D8`). Les
/// adresses VRAM au-delà de 16 Ko utilisent R14.
pub fn msx2_example_rom(
    pat: &str,
    col: &str,
    pal: &str,
    rom: &str,
    backdrop: u8,
    sprites: &[(u8, u8, u8)],
) -> String {
    msx2_example_rom_sized(pat, col, pal, rom, backdrop, true, sprites)
}

/// [`msx2_example_rom`] avec la taille des sprites : `large` vrai pour des
/// sprites 16×16 (R1 = `&42`, bit SI), faux pour des sprites 8×8 (R1 =
/// `&40`), comme la grille × couches en tuiles de 8×8 (ADR-075). Les
/// numéros de motif de `sprites` comptent en blocs de 8 octets dans les deux
/// cas (multiples de 4 en 16×16).
pub fn msx2_example_rom_sized(
    pat: &str,
    col: &str,
    pal: &str,
    rom: &str,
    backdrop: u8,
    large: bool,
    sprites: &[(u8, u8, u8)],
) -> String {
    let r1: u8 = if large { 0x42 } else { 0x40 };
    let mut attrs = String::new();
    for &(x, y, patn) in sprites {
        attrs.push_str(&format!(
            "        db {}, {x}, {patn}, 0\n",
            y.wrapping_sub(1)
        ));
    }
    format!(
        r#"; Cartouche MSX2 d'exemple générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; VDP V9938 (ports &98, &99, &9A).
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
        OUTPUT "{rom}"
        ORG 0x4000
        db "AB"
        dw init
        ds 12, 0
init:
        di
        ld hl, registres        ; paires (valeur, registre)
.reg:   ld a, (hl)
        cp 0xFF
        jr z, .regfin
        out (0x99), a
        inc hl
        ld a, (hl)
        or 0x80
        out (0x99), a
        inc hl
        jr .reg
.regfin:
        ld a, 0                 ; R16 = 0 : palette à partir de l'entrée 0
        out (0x99), a
        ld a, 0x90
        out (0x99), a
        ld hl, palette
        ld b, palette_fin - palette
.pal:   ld a, (hl)
        out (0x9A), a
        inc hl
        djnz .pal
        ld de, 0x0000           ; page 0 effacée (code 0 = transparent : fond R7)
        call vram_ecriture
        ld bc, 0x7400
.efface:
        xor a
        out (0x98), a
        dec bc
        ld a, b
        or c
        jr nz, .efface
        ld de, 0x7800           ; motifs des sprites
        call vram_ecriture
        ld hl, motifs
        ld bc, motifs_fin - motifs
        call vram_copie
        ld de, 0x7400           ; couleurs par ligne (16 octets par sprite)
        call vram_ecriture
        ld hl, couleurs
        ld bc, couleurs_fin - couleurs
        call vram_copie
        ld de, 0x7600           ; attributs
        call vram_ecriture
        ld hl, attributs
        ld bc, attributs_fin - attributs
        call vram_copie
.boucle:
        jr .boucle

; vram_ecriture : adresse VRAM DE (16 bits ; R14 = bits 16-14). Détruit AF.
vram_ecriture:
        ld a, d
        rlca
        rlca
        and 0x03
        out (0x99), a
        ld a, 0x8E              ; R14
        out (0x99), a
        ld a, e
        out (0x99), a
        ld a, d
        and 0x3F
        or 0x40
        out (0x99), a
        ret

; vram_copie : BC octets depuis HL vers le port de données. Détruit AF, BC, HL.
vram_copie:
        ld a, (hl)
        out (0x98), a
        inc hl
        dec bc
        ld a, b
        or c
        jr nz, vram_copie
        ret

registres:
        db 0x06, 0, 0x{r1:02X}, 1, 0x1F, 2, 0xEF, 5, 0x0F, 6, 0x{backdrop:02X}, 7, 0x08, 8, 0x00, 9, 0x00, 11, 0xFF
attributs:
{attrs}        db 0xD8
attributs_fin:
palette:
        INCBIN "{pal}"
palette_fin:
motifs:
        INCBIN "{pat}"
motifs_fin:
couleurs:
        INCBIN "{col}"
couleurs_fin:
        BLOCK 0x8000-$, 0
"#
    )
}

/// Source sjasmplus des routines SAM Coupé MODE 4 `sam_draw_masked` et
/// `sam_scr_addr`.
///
/// - **CPU** : Z80. **Assembleur** : sjasmplus 1.21. **Machine** : SAM
///   Coupé, écran MODE 4 (128 octets par ligne) dont la page est mappée en
///   `&0000` par LMPR (port 250) pendant le dessin.
/// - **`sam_scr_addr`** : `D` = ligne 0–191, `E` = colonne d'octet 0–127
///   (2 pixels) → `HL = D × 128 + E` ; détruit `AF`.
/// - **`sam_draw_masked`** : `IX` = données `sam-linear` masquées d'une
///   frame, `B` = hauteur, `C` = largeur en octets, `HL` = adresse écran ;
///   `écran = (écran AND masque) OR donnée`, ligne suivante `+128`. Détruit
///   `AF`, `BC`, `DE`, `HL`, `IX`. Positionnement à 2 pixels près.
pub const SAM_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; sam_draw_masked : sprite masqué MODE 4 (format sam-linear masqué).
;   CPU Z80, sjasmplus, SAM Coupé (écran MODE 4 mappé en &0000 par LMPR).
;   Entrée : IX = données (masque, donnée, ...), B = hauteur, C = largeur
;            (octets), HL = adresse écran (voir sam_scr_addr).
;   Détruit : AF, BC, DE, HL, IX.
; ---------------------------------------------------------------------------
sam_draw_masked:
        ld de, 128
.ligne:
        push bc
        push hl
        ld b, c
.octet:
        ld a, (hl)
        and (ix+0)              ; masque : quartet F = conserver l'écran
        or (ix+1)               ; données : quartet fort = pixel de gauche
        ld (hl), a
        inc ix
        inc ix
        inc hl
        djnz .octet
        pop hl
        add hl, de              ; ligne suivante
        pop bc
        djnz .ligne
        ret

; sam_scr_addr : HL = D * 128 + E (D = ligne 0-191, E = octet 0-127). Détruit AF.
sam_scr_addr:
        ld h, d
        ld l, 0
        srl h
        rr l
        ld a, l
        or e
        ld l, a
        ret
"#;

/// Routine Z80 SAM Coupé MODE 2 (sjasmplus) : bitmap linéaire et
/// attributs 8×1 (format `sam-linear` MODE 2, 4 octets par octet d'écran).
pub const SAM_MODE2_DRAW: &str = r#"; ---------------------------------------------------------------------------
; sam_mode2_draw : sprite masqué MODE 2 (bitmap 32 octets par ligne en &0000,
;   attributs 8×1 en &2000 ; écran MODE 2 projeté en &0000 par LMPR).
;   CPU Z80, sjasmplus. Entrée : IX = données (masque, forme, attribut,
;   conserver par octet), B = hauteur, C = largeur en octets, HL = adresse
;   du bitmap (32 × ligne + colonne). Détruit AF, BC, DE, HL, IX.
;   Bitmap : (écran AND masque) OR forme ; attribut, si masque ≠ &FF :
;   (attribut AND conserver) OR attribut du sprite.
; ---------------------------------------------------------------------------
sam_mode2_draw:
        ld de, 32
.ligne:
        push bc
        push hl
        ld b, c
.octet:
        ld a, (hl)
        and (ix+0)
        or (ix+1)
        ld (hl), a
        ld a, (ix+0)
        cp 0xFF
        jr z, .suite            ; groupe entièrement transparent
        set 5, h                ; attribut : adresse + &2000
        ld a, (hl)
        and (ix+3)
        or (ix+2)
        ld (hl), a
        res 5, h
.suite:
        inc ix
        inc ix
        inc ix
        inc ix
        inc hl
        djnz .octet
        pop hl
        add hl, de              ; ligne suivante
        pop bc
        djnz .ligne
        ret
"#;

/// Paramètres du programme d'exemple SAM Coupé MODE 1 à 3.
pub struct SamModeExample<'a> {
    /// Mode (1, 2 ou 3).
    pub mode: u8,
    /// Fichier de données (une frame).
    pub data: &'a str,
    /// Fichier CLUT (16 octets).
    pub palette: &'a str,
    /// Fichier produit (`.sbt`).
    pub sbt: &'a str,
    /// Octet de fond du bitmap.
    pub fill: u8,
    /// Octet de fond des attributs (MODE 1 et 2).
    pub fill_attr: u8,
    /// Largeur en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet) ; MODE 1 : ligne multiple de 8
    /// pour que les attributs coïncident avec les blocs.
    pub positions: &'a [(u8, u8)],
}

/// Programme d'exemple SAM Coupé MODE 1, 2 ou 3 (`.sbt` en `&8000`) :
/// CLUT, écran en page 4 (MODE 1 : projeté en `&4000`, disposition du
/// Spectrum, routine `zx_draw_masked` ; MODE 2 : en `&0000`, routine
/// `sam_mode2_draw` ; MODE 3 : en `&0000`, routine `sam_draw_masked`),
/// fond, sprite aux positions, puis `VMPR` (mode − 1 en bits 6–5) et arrêt.
pub fn sam_mode_example_sbt(e: &SamModeExample<'_>) -> String {
    let mut calls = String::new();
    for &(y, xb) in e.positions {
        match e.mode {
            1 => calls.push_str(&format!(
                "        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        ld d, {y}\n        ld e, {xb}\n        call zx_draw_masked\n",
                e.height, e.width_bytes
            )),
            2 => calls.push_str(&format!(
                "        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        ld hl, {}\n        call sam_mode2_draw\n",
                e.height,
                e.width_bytes,
                32 * y as u32 + xb as u32
            )),
            _ => calls.push_str(&format!(
                "        ld d, {y}\n        ld e, {xb}\n        call sam_scr_addr\n        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        call sam_draw_masked\n",
                e.height, e.width_bytes
            )),
        }
    }
    // (adresse du bitmap, longueur, adresse des attributs, longueur)
    let (lmpr, fill_code, routine) = match e.mode {
        1 => (
            "0x20 | 3                ; page 3 en &0000, page 4 (écran) en &4000",
            format!(
                "        ld hl, 0x4000           ; bitmap (disposition Spectrum)\n        ld de, 0x4001\n        ld bc, 6143\n        ld (hl), 0x{:02X}\n        ldir\n        ld hl, 0x5800           ; attributs 8×8\n        ld de, 0x5801\n        ld bc, 767\n        ld (hl), 0x{:02X}\n        ldir\n",
                e.fill, e.fill_attr
            ),
            ZX_DRAW_MASKED.to_owned(),
        ),
        2 => (
            "0x20 | 4                ; page 4 (écran) en &0000",
            format!(
                "        ld hl, 0x0000           ; bitmap linéaire\n        ld de, 0x0001\n        ld bc, 6143\n        ld (hl), 0x{:02X}\n        ldir\n        ld hl, 0x2000           ; attributs 8×1\n        ld de, 0x2001\n        ld bc, 6143\n        ld (hl), 0x{:02X}\n        ldir\n",
                e.fill, e.fill_attr
            ),
            SAM_MODE2_DRAW.to_owned(),
        ),
        _ => (
            "0x20 | 4                ; page 4 (écran) en &0000",
            format!(
                "        ld hl, 0x0000           ; écran MODE 3 (128 octets par ligne)\n        ld de, 0x0001\n        ld bc, 24575\n        ld (hl), 0x{:02X}\n        ldir\n",
                e.fill
            ),
            SAM_DRAW_MASKED.to_owned(),
        ),
    };
    let vmpr = (u32::from(e.mode.clamp(1, 4)) - 1) << 5 | 4;
    format!(
        r#"; Programme SAM Coupé MODE {mode} d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus <ce fichier>.asm  -> {sbt}  (chargé en &8000)
        OUTPUT "{sbt}"
        ORG 0x8000
start:
        di
        ld sp, 0xFFF0
        ld hl, clut + 15        ; CLUT 15 à 0
        ld bc, 0x10F8
        otdr
        ld a, {lmpr}
        out (250), a
{fill_code}{calls}        ld a, 0x1F              ; mémoire normale
        out (250), a
        ld a, 0x{vmpr:02X}               ; MODE {mode}, écran en page 4
        out (252), a
        xor a                   ; bordure = CLUT 0
        out (254), a
        di
        halt
{routine}clut:
        INCBIN "{palette}"
sprite:
        INCBIN "{data}"
"#,
        mode = e.mode,
        sbt = e.sbt,
        palette = e.palette,
        data = e.data,
    )
}

/// Programme d'exemple SAM Coupé (fichier `.sbt` chargé en `&8000` et
/// exécuté par SimCoupe / SAMDOS) : CLUT, écran MODE 4 en page 4 rempli de
/// `fill`, sprite aux positions (ligne, octet), puis affichage (VMPR =
/// `&64`) et arrêt (`DI : HALT`). `palette` = fichier de 16 octets CLUT.
pub fn sam_example_sbt(
    data: &str,
    palette: &str,
    sbt: &str,
    fill: u8,
    width_bytes: u8,
    height: u8,
    positions: &[(u8, u8)],
) -> String {
    let mut calls = String::new();
    for &(y, xb) in positions {
        calls.push_str(&format!(
            "        ld d, {y}\n        ld e, {xb}\n        call sam_scr_addr\n        ld ix, sprite\n        ld b, {height}\n        ld c, {width_bytes}\n        call sam_draw_masked\n"
        ));
    }
    format!(
        r#"; Programme SAM Coupé d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus <ce fichier>.asm  -> {sbt}  (chargé en &8000)
        OUTPUT "{sbt}"
        ORG 0x8000
start:
        di
        ld sp, 0xFFF0
        ld hl, clut + 15        ; CLUT 15 à 0 (OTDR décrémente B avant l'OUT)
        ld bc, 0x10F8
        otdr
        ld a, 0x20 | 4          ; page 4 (écran) en &0000, page 5 en &4000
        out (250), a
        ld hl, 0x0000           ; fond
        ld de, 0x0001
        ld bc, 24575
        ld (hl), 0x{fill:02X}
        ldir
{calls}        ld a, 0x1F              ; mémoire normale
        out (250), a
        ld a, 0x60 | 4          ; MODE 4, écran en page 4
        out (252), a
        xor a                   ; bordure = CLUT 0
        out (254), a
        di
        halt

{routine}
clut:
        INCBIN "{palette}"
sprite:
        INCBIN "{data}"
"#,
        routine = SAM_DRAW_MASKED
    )
}

/// Routine 68000 d'affichage masqué Atari ST (syntaxe Motorola, vasm
/// `vasmm68k_mot`), au pixel près en X.
pub const ST_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; st_draw_masked : sprite masqué en bitplans entrelacés (format atari-planar).
;   CPU 68000, vasm (vasmm68k_mot), Atari ST/STE basse ou moyenne résolution
;   (160 octets par ligne).
;   Entrée : a0 = données d'une frame (par groupe de 16 pixels : masque,
;            puis un mot par plan), a1 = base de l'écran (Physbase),
;            d0 = x (0-319 ou 0-639), d1 = y, d2 = largeur en groupes de 16,
;            d3 = hauteur, d4 = nombre de plans (4 en basse, 2 en moyenne).
;   Tous les registres sont préservés. Le sprite doit tenir dans l'écran
;   avec 16 pixels de marge à droite si x n'est pas multiple de 16.
;   Méthode : chaque mot est décalé de (x mod 16) bits vers la droite sur
;   32 bits ; le mot haut va dans la colonne courante, le mot bas dans la
;   suivante ; écran = (écran AND NOT masque) OR plan.
; ---------------------------------------------------------------------------
st_draw_masked:
        movem.l d0-d7/a0-a3,-(sp)
        mulu    #160,d1
        add.l   d1,a1
        move.w  d0,d1
        lsr.w   #4,d1           ; colonne de 16 pixels
        mulu    d4,d1
        add.l   d1,d1           ; colonne * plans * 2
        add.l   d1,a1
        and.w   #15,d0          ; décalage
        move.w  d4,d7
        add.w   d7,d7
        movea.w d7,a3           ; pas entre deux colonnes (plans * 2)
        subq.w  #1,d4
        subq.w  #1,d3
        subq.w  #1,d2
.ligne: move.l  a1,a2
        move.w  d2,d5
.groupe:
        moveq   #0,d1
        move.w  (a0)+,d1        ; masque (1 = opaque)
        swap    d1
        lsr.l   d0,d1
        not.l   d1              ; bits à conserver
        move.w  d4,d7
.plan:  moveq   #0,d6
        move.w  (a0)+,d6
        swap    d6
        lsr.l   d0,d6           ; d6 = [haut][bas]
        swap    d1
        and.w   d1,(a2)
        swap    d6
        or.w    d6,(a2)
        swap    d1
        and.w   d1,0(a2,a3.w)
        swap    d6
        or.w    d6,0(a2,a3.w)
        addq.l  #2,a2
        dbf     d7,.plan
        dbf     d5,.groupe
        lea     160(a1),a1
        dbf     d3,.ligne
        movem.l (sp)+,d0-d7/a0-a3
        rts
"#;

/// Routine 68000 bitplans du Falcon (256 couleurs, 8 plans, 320 octets par
/// ligne) : même algorithme que [`ST_DRAW_MASKED`], pas de ligne 320.
pub fn falcon_planar_routine() -> String {
    ST_DRAW_MASKED
        .replace("st_draw_masked", "falcon_draw_masked")
        .replace(
            "Atari ST/STE basse ou moyenne résolution\n;   (160 octets par ligne)",
            "Atari Falcon, 256 couleurs en 320×240\n;   (8 bitplans, 320 octets par ligne)",
        )
        .replace(
            "d4 = nombre de plans (4 en basse, 2 en moyenne)",
            "d4 = nombre de plans (8)",
        )
        .replace("mulu    #160,d1", "mulu    #320,d1")
        .replace("lea     160(a1),a1", "lea     320(a1),a1")
        .replace("d0 = x (0-319 ou 0-639)", "d0 = x (0-319)")
}

/// Routine 68000 Falcon en couleur vraie (vasm `vasmm68k_mot`).
pub const FALCON_TC_DRAW: &str = r#"; ---------------------------------------------------------------------------
; falcon_tc_draw : sprite masqué en couleur vraie 16 bits (format falcon-tc).
;   CPU 68030 (code 68000), vasm (vasmm68k_mot), Atari Falcon 320×240
;   couleur vraie (640 octets par ligne).
;   Entrée : a0 = données d'une frame (masque.w, couleur.w par pixel),
;            a1 = base de l'écran, d0 = x, d1 = y, d2 = largeur, d3 = hauteur.
;   Registres préservés. écran = (écran AND masque) OR couleur.
; ---------------------------------------------------------------------------
falcon_tc_draw:
        movem.l d0-d7/a0-a2,-(sp)
        mulu    #640,d1
        add.l   d1,a1
        andi.l  #$FFFF,d0
        add.l   d0,d0
        add.l   d0,a1
        subq.w  #1,d3
        subq.w  #1,d2
.ligne: move.l  a1,a2
        move.w  d2,d5
.pixel: move.w  (a2),d6
        and.w   (a0)+,d6
        or.w    (a0)+,d6
        move.w  d6,(a2)+
        dbf     d5,.pixel
        lea     640(a1),a1
        dbf     d3,.ligne
        movem.l (sp)+,d0-d7/a0-a2
        rts
"#;

/// Paramètres du programme d'exemple Falcon.
pub struct FalconExample<'a> {
    /// Fichier de données (une frame).
    pub data: &'a str,
    /// Palette `VsetRGB` (256 longs) en 256 couleurs, `None` en couleur vraie.
    pub palette: Option<&'a str>,
    /// Couleur vraie (sinon 256 couleurs, 8 plans).
    pub true_colour: bool,
    /// Largeur en groupes de 16 pixels (256 couleurs) ou en pixels (couleur vraie).
    pub width: u16,
    /// Hauteur.
    pub height: u16,
    /// Long de fond répété sur tout l'écran.
    pub fill: u32,
    /// Positions (x, y).
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis restaurer le mode (sinon boucle).
    pub wait_key: bool,
}

/// Programme d'exemple Falcon (`.prg`, `vasmm68k_mot -Ftos`) : lit le mode
/// courant (`VsetMode(-1)`), passe en 320×240 VGA (`VsetScreen` mode `$113`
/// en 256 couleurs, `$114` en couleur vraie), écrit la palette (`VsetRGB`),
/// remplit l'écran, affiche le sprite, puis attend une touche et restaure
/// le mode (ou boucle).
pub fn falcon_example_prg(e: &FalconExample<'_>) -> String {
    let (mode, bytes) = if e.true_colour {
        (0x114, 320 * 240 * 2)
    } else {
        (0x113, 320 * 240)
    };
    let mut calls = String::new();
    for &(x, y) in e.positions {
        if e.true_colour {
            calls.push_str(&format!(
                "        lea     sprite,a0\n        move.l  a4,a1\n        move.w  #{x},d0\n        move.w  #{y},d1\n        move.w  #{},d2\n        move.w  #{},d3\n        bsr     falcon_tc_draw\n",
                e.width, e.height
            ));
        } else {
            calls.push_str(&format!(
                "        lea     sprite,a0\n        move.l  a4,a1\n        move.w  #{x},d0\n        move.w  #{y},d1\n        move.w  #{},d2\n        move.w  #{},d3\n        move.w  #8,d4\n        bsr     falcon_draw_masked\n",
                e.width, e.height
            ));
        }
    }
    let palette_call = if e.palette.is_some() {
        "        pea     palette         ; VsetRGB(0, 256, palette)\n        move.w  #256,-(sp)\n        move.w  #0,-(sp)\n        move.w  #93,-(sp)\n        trap    #14\n        lea     10(sp),sp\n"
    } else {
        ""
    };
    let end = if e.wait_key {
        "        move.w  #1,-(sp)        ; Cnecin\n        trap    #1\n        addq.l  #2,sp\n        move.w  oldmode,-(sp)   ; mode d'origine\n        move.w  #3,-(sp)\n        move.l  #-1,-(sp)\n        move.l  #-1,-(sp)\n        move.w  #5,-(sp)\n        trap    #14\n        lea     14(sp),sp\n        clr.w   -(sp)\n        trap    #1\n"
    } else {
        "fin:    bra.s   fin\n"
    };
    let routine = if e.true_colour {
        FALCON_TC_DRAW.to_owned()
    } else {
        falcon_planar_routine()
    };
    let palette_data = e
        .palette
        .map(|p| format!("        even\npalette:\n        incbin  \"{p}\"\n"))
        .unwrap_or_default();
    format!(
        r#"; Programme Atari Falcon d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasmm68k_mot -Ftos -o exemple.prg <ce fichier>.s
        section text
start:  move.w  #-1,-(sp)       ; VsetMode(-1) : mode courant
        move.w  #88,-(sp)
        trap    #14
        addq.l  #4,sp
        move.w  d0,oldmode
        move.w  #${mode:03X},-(sp)       ; VsetScreen(-1, -1, 3, mode)
        move.w  #3,-(sp)
        move.l  #-1,-(sp)
        move.l  #-1,-(sp)
        move.w  #5,-(sp)
        trap    #14
        lea     14(sp),sp
{palette_call}        move.w  #2,-(sp)        ; Physbase
        trap    #14
        addq.l  #2,sp
        move.l  d0,a4
        move.l  a4,a1           ; fond
        move.l  #{longs}-1,d7
.fond:  move.l  #${fill:08X},(a1)+
        subq.l  #1,d7
        bpl.s   .fond
{calls}{end}
{routine}
        section data
{palette_data}        even
sprite: incbin  "{data}"
        section bss
oldmode: ds.w   1
"#,
        longs = bytes / 4,
        fill = e.fill,
        data = e.data,
    )
}

/// Paramètres du programme d'exemple Atari ST.
pub struct StExample<'a> {
    /// Fichier de données (une frame `atari-planar`).
    pub data: &'a str,
    /// Fichier de palette (16 mots).
    pub palette: &'a str,
    /// Programme produit (`.prg`).
    pub prg: &'a str,
    /// Résolution TOS : 0 basse, 1 moyenne.
    pub rez: u8,
    /// Nombre de bitplans (4 ou 2).
    pub planes: u8,
    /// Largeur en groupes de 16 pixels.
    pub groups: u16,
    /// Hauteur.
    pub height: u16,
    /// Motif de fond (deux mots longs répétés sur tout l'écran).
    pub fill: [u32; 2],
    /// Positions (x, y) en pixels.
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis rendre la main à TOS (sinon boucle sans fin).
    pub wait_key: bool,
}

/// Programme d'exemple Atari ST (`.prg` GEMDOS, `vasmm68k_mot -Ftos`) :
/// sauvegarde la palette et la résolution, passe dans la résolution voulue
/// (XBIOS `Setscreen`), écrit la palette (XBIOS `Setpalette`), remplit
/// l'écran d'un motif, affiche le sprite aux positions demandées, puis
/// attend une touche et restaure l'état initial (ou boucle sans fin).
pub fn st_example_prg(e: &StExample<'_>) -> String {
    let mut calls = String::new();
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        lea     sprite,a0\n        move.l  a4,a1\n        move.w  #{x},d0\n        move.w  #{y},d1\n        move.w  #{},d2\n        move.w  #{},d3\n        move.w  #{},d4\n        bsr     st_draw_masked\n",
            e.groups, e.height, e.planes
        ));
    }
    let end = if e.wait_key {
        r#"        move.w  #1,-(sp)        ; Cnecin : attendre une touche
        trap    #1
        addq.l  #2,sp
        pea     oldpal          ; restaurer palette et résolution
        move.w  #6,-(sp)
        trap    #14
        addq.l  #6,sp
        move.w  oldrez,-(sp)
        move.l  #-1,-(sp)
        move.l  #-1,-(sp)
        move.w  #5,-(sp)
        trap    #14
        lea     12(sp),sp
        clr.w   -(sp)           ; Pterm0
        trap    #1
"#
    } else {
        "fin:    bra.s   fin\n"
    };
    format!(
        r#"; Programme Atari ST d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasmm68k_mot -Ftos -o {prg} <ce fichier>.s
        section text
start:  move.w  #4,-(sp)        ; Getrez
        trap    #14
        addq.l  #2,sp
        move.w  d0,oldrez
        lea     oldpal,a3       ; sauvegarde de la palette (Setcolor n, -1)
        moveq   #0,d3
.sauve: move.w  #-1,-(sp)
        move.w  d3,-(sp)
        move.w  #7,-(sp)
        trap    #14
        addq.l  #6,sp
        move.w  d0,(a3)+
        addq.w  #1,d3
        cmp.w   #16,d3
        bne.s   .sauve
        move.w  #{rez},-(sp)          ; Setscreen(-1, -1, résolution)
        move.l  #-1,-(sp)
        move.l  #-1,-(sp)
        move.w  #5,-(sp)
        trap    #14
        lea     12(sp),sp
        pea     palette         ; Setpalette (prise en compte à la VBL)
        move.w  #6,-(sp)
        trap    #14
        addq.l  #6,sp
        move.w  #2,-(sp)        ; Physbase
        trap    #14
        addq.l  #2,sp
        move.l  d0,a4
        move.l  a4,a1           ; fond
        move.w  #32000/8-1,d7
.fond:  move.l  #${f0:08X},(a1)+
        move.l  #${f1:08X},(a1)+
        dbf     d7,.fond
{calls}{end}
{routine}
        section data
        even
palette:
        incbin  "{palette}"
        even
sprite: incbin  "{data}"
        section bss
oldrez: ds.w    1
oldpal: ds.w    16
"#,
        prg = e.prg,
        rez = e.rez,
        f0 = e.fill[0],
        f1 = e.fill[1],
        palette = e.palette,
        data = e.data,
        routine = ST_DRAW_MASKED
    )
}

/// Sprite placé par le programme d'exemple Spectrum Next.
#[derive(Debug, Clone, Copy)]
pub struct NextSprite {
    /// X dans la surface 320×256 (32 = bord gauche de l'écran ULA).
    pub x: u16,
    /// Y dans la surface 320×256 (32 = haut de l'écran ULA).
    pub y: u16,
    /// Numéro de motif (0–63 en 8 bits, 0–127 en 4 bits).
    pub pattern: u8,
}

/// Paramètres du programme d'exemple Spectrum Next.
pub struct NextExample<'a> {
    /// Fichier des motifs (concaténés à partir du motif 0).
    pub patterns: &'a str,
    /// Taille de ce fichier en octets.
    pub pattern_bytes: usize,
    /// Fichier de palette (2 octets par entrée).
    pub palette: &'a str,
    /// Nombre d'entrées de palette (1–256).
    pub palette_entries: usize,
    /// Motifs 4 bits.
    pub four_bit: bool,
    /// Offset de palette (4 bits : première entrée = offset × 16).
    pub palette_offset: u8,
    /// Fichier `.nex` produit.
    pub nex: &'a str,
    /// Sprites à afficher (le dernier est devant).
    pub sprites: &'a [NextSprite],
    /// Couleur de bordure (0–7) ; l'écran ULA est rempli de cette couleur.
    pub border: u8,
}

/// Octets d'attributs (5 par sprite) d'un sprite visible non agrandi.
pub fn next_attributes(s: NextSprite, four_bit: bool, palette_offset: u8) -> [u8; 5] {
    let x8 = (s.x >> 8) as u8 & 1;
    let y8 = (s.y >> 8) as u8 & 1;
    let (n, n6, h) = if four_bit {
        (s.pattern >> 1 & 0x3F, s.pattern & 1, 0x80)
    } else {
        (s.pattern & 0x3F, 0, 0)
    };
    [
        s.x as u8,
        s.y as u8,
        (palette_offset & 15) << 4 | x8,
        0x80 | 0x40 | n, // visible, 5ᵉ octet présent, motif N5–N0
        h | n6 << 6 | y8,
    ]
}

/// Programme d'exemple Spectrum Next (`.nex`, sjasmplus `--zxnext`,
/// `SAVENEX`) : bordure et écran ULA unis, palette des sprites (NextReg
/// `$43`, `$40`, `$44`), transparence `$4B = $E3`, motifs (ports `$303B`
/// et `$5B`), attributs (port `$57`), sprites visibles (NextReg `$15`),
/// puis boucle sans fin.
pub fn next_example_nex(e: &NextExample<'_>) -> String {
    let attrs: Vec<([u8; 5], String)> = e
        .sprites
        .iter()
        .map(|s| {
            (
                next_attributes(*s, e.four_bit, e.palette_offset),
                format!("({}, {}) motif {}", s.x, s.y, s.pattern),
            )
        })
        .collect();
    next_example_nex_attrs(e, &attrs)
}

/// Comme [`next_example_nex`], mais avec des attributs à 5 octets déjà
/// encodés (un commentaire par sprite), écrits tels quels sur le port `$57`
/// à partir du sprite 0 : sert aux groupes **ancre + relatifs** (ADR-058).
/// `e.sprites` est ignoré ; au plus 51 sprites (255 octets, `otir`).
pub fn next_example_nex_attrs(e: &NextExample<'_>, attributes: &[([u8; 5], String)]) -> String {
    let mut attrs = String::new();
    for (a, comment) in attributes {
        attrs.push_str(&format!(
            "        db ${:02X}, ${:02X}, ${:02X}, ${:02X}, ${:02X}   ; {comment}\n",
            a[0], a[1], a[2], a[3], a[4]
        ));
    }
    let attr_len = attributes.len() * 5;
    let first = if e.four_bit {
        e.palette_offset as usize * 16
    } else {
        0
    };
    let ula_attr = (e.border & 7) << 3 | (e.border & 7);
    format!(
        r#"; Programme ZX Spectrum Next d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus --zxnext <ce fichier>.asm  -> {nex}
        DEVICE ZXSPECTRUMNEXT
        ORG $8000
start:
        di
        ld sp, $BFF0
        ld a, {border}
        out ($FE), a            ; bordure
        ld hl, $4000            ; écran ULA : pixels à 0, attributs unis
        ld de, $4001
        ld bc, 6143
        ld (hl), 0
        ldir
        ld hl, $5800
        ld de, $5801
        ld bc, 767
        ld (hl), ${ula_attr:02X}
        ldir
        nextreg $43, %00100000  ; édition et affichage : 1re palette des sprites
        nextreg $40, {first}         ; première entrée écrite
        ld hl, palette
        ld b, {count}             ; (0 = 256)
.pal:   ld a, (hl)
        inc hl
        nextreg $44, a          ; RRRGGGBB
        ld a, (hl)
        inc hl
        nextreg $44, a          ; 0000000B
        djnz .pal
        nextreg $4B, $E3        ; index transparent (valeur par défaut)
        xor a                   ; motifs à partir du motif 0
        ld bc, $303B
        out (c), a
        ld hl, patterns
        ld de, {pattern_bytes}
.pat:   ld a, (hl)
        out ($5B), a
        inc hl
        dec de
        ld a, d
        or e
        jr nz, .pat
        xor a                   ; attributs à partir du sprite 0
        ld bc, $303B
        out (c), a
        ld hl, attrs
        ld b, {attr_len}
        ld c, $57
        otir
        nextreg $15, %00000001  ; sprites visibles (ordre SLU, sans la bordure)
fin:    jr fin
attrs:
{attrs}palette:
        INCBIN "{palette}"
patterns:
        INCBIN "{patterns}"
        SAVENEX OPEN "{nex}", start, $BFF0
        SAVENEX CORE 3, 0, 0
        SAVENEX CFG {border}, 0, 0, 0
        SAVENEX BANK 5, 2, 0
        SAVENEX CLOSE
"#,
        nex = e.nex,
        border = e.border & 7,
        count = e.palette_entries & 0xFF,
        pattern_bytes = e.pattern_bytes,
        palette = e.palette,
        patterns = e.patterns,
    )
}

/// Machine cible d'un programme Thomson.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThomsonTarget {
    /// MO5 : écran en `$0000`, banque par `$A7C0`, cartouche en `$B000`.
    Mo5,
    /// TO7, TO7/70, TO8 : écran en `$4000`, banque par `$E7C3`, cartouche
    /// MEMO7 en `$0000`.
    To,
}

impl ThomsonTarget {
    fn bank(self) -> &'static str {
        match self {
            ThomsonTarget::Mo5 => "$A7C0",
            ThomsonTarget::To => "$E7C3",
        }
    }
    fn screen(self) -> u16 {
        match self {
            ThomsonTarget::Mo5 => 0x0000,
            ThomsonTarget::To => 0x4000,
        }
    }
}

/// Routine 6809 d'affichage masqué Thomson (vasm `vasm6809_oldstyle`),
/// en deux passes (banque forme puis banque couleur), pour les formats
/// de [`crate::native::thomson`] : `attr` (4 octets par
/// unité, couleur écrite seulement si le masque n'est pas `$FF`),
/// `bitmap4` (3 octets) ou `bitmap16` (4 octets).
pub fn thomson_draw_routine(
    target: ThomsonTarget,
    format: crate::native::thomson::Format,
) -> String {
    use crate::native::thomson::Format;
    let (name, stride, m2, d2, skip) = match format {
        Format::Attr(_) => ("th_draw_attr", 4, 3, 2, true),
        Format::Bitmap4 => ("th_draw_bm4", 3, 0, 2, false),
        Format::Bitmap16 => ("th_draw_bm16", 4, 2, 3, false),
    };
    let bank = target.bank();
    let skip_test = if skip {
        format!(
            "        lda     ,x\n        cmpa    #$FF            ; groupe entièrement transparent\n        beq     {name}_s2\n"
        )
    } else {
        String::new()
    };
    format!(
        r#"; ---------------------------------------------------------------------------
; {name} : sprite masqué Thomson (CPU 6809, vasm6809_oldstyle).
;   Entrée : X = données d'une frame, Y = adresse écran du coin supérieur
;            gauche (base + 40 × ligne + colonne), A = largeur en unités
;            (octets d'écran ; groupes de 4 pixels en bitmap 16), B = hauteur.
;   Registres préservés. Passe 1 (banque forme, {bank} bit 0 = 1) :
;   écran = (écran AND masque) OR forme ; passe 2 (banque couleur) :
;   écran = (écran AND masque2) OR donnée2. Laisse la banque forme active.
; ---------------------------------------------------------------------------
{name}:
        pshs    d,x,y
        lda     {bank}
        ora     #$01
        sta     {bank}          ; banque forme
        ldx     2,s
        ldy     4,s
        ldb     1,s
        pshs    b               ; compteur de lignes
{name}_l1:
        pshs    y
        ldb     3,s             ; largeur
{name}_o1:
        lda     ,y
        anda    ,x
        ora     1,x
        sta     ,y+
        leax    {stride},x
        decb
        bne     {name}_o1
        puls    y
        leay    40,y
        dec     ,s
        bne     {name}_l1
        leas    1,s
        lda     {bank}
        anda    #$FE
        sta     {bank}          ; banque couleur
        ldx     2,s
        ldy     4,s
        ldb     1,s
        pshs    b
{name}_l2:
        pshs    y
        ldb     3,s
{name}_o2:
{skip_test}        lda     ,y
        anda    {m2},x
        ora     {d2},x
        sta     ,y
{name}_s2:
        leay    1,y
        leax    {stride},x
        decb
        bne     {name}_o2
        puls    y
        leay    40,y
        dec     ,s
        bne     {name}_l2
        leas    1,s
        lda     {bank}
        ora     #$01
        sta     {bank}          ; retour à la banque forme
        puls    d,x,y,pc
"#
    )
}

/// Paramètres du programme d'exemple Thomson.
pub struct ThomsonExample<'a> {
    /// Machine.
    pub target: ThomsonTarget,
    /// Format des données.
    pub format: crate::native::thomson::Format,
    /// Fichier de données (une frame).
    pub data: &'a str,
    /// Largeur en unités, hauteur en lignes.
    pub units: u8,
    /// Hauteur.
    pub height: u8,
    /// TO8 : (valeur de `$E7DC`, fichier de palette EF9369, nombre d'octets).
    pub to8: Option<(u8, &'a str, usize)>,
    /// Octets de fond des banques forme et couleur.
    pub fill: (u8, u8),
    /// Positions (ligne, colonne en unités).
    pub positions: &'a [(u8, u8)],
    /// Fichier produit (`.rom`).
    pub rom: &'a str,
}

/// Octet de contrôle MEMO7 (`$001A`) : `($55 + Σ octets $0000–$0019) & $FF`.
pub fn memo7_checksum(header: &[u8; 26]) -> u8 {
    header.iter().fold(0x55u8, |a, &b| a.wrapping_add(b))
}

/// Programme d'exemple Thomson : cartouche MEMO5 (MO5, `$B000`, vecteur en
/// `$EFFE`) ou MEMO7 (TO, `$0000`, en-tête à démarrage automatique
/// `$A5A5`) ; TO8 : palette (`$E7DB`, `$E7DA`) et mode (`$E7DC`) ; remplit
/// les deux banques, affiche la frame aux positions, puis boucle.
pub fn thomson_example_rom(e: &ThomsonExample<'_>) -> String {
    use crate::native::thomson::Format;
    let routine_name = match e.format {
        Format::Attr(_) => "th_draw_attr",
        Format::Bitmap4 => "th_draw_bm4",
        Format::Bitmap16 => "th_draw_bm16",
    };
    let base = e.target.screen();
    let bank = e.target.bank();
    let mut calls = String::new();
    for &(row, col) in e.positions {
        let addr = base as u32 + 40 * row as u32 + col as u32;
        calls.push_str(&format!(
            "        ldx     #sprite\n        ldy     #${addr:04X}\n        lda     #{}\n        ldb     #{}\n        jsr     >{routine_name}     ; adressage étendu forcé (DP non nul sur TO)\n",
            e.units, e.height
        ));
    }
    let header = match e.target {
        ThomsonTarget::Mo5 => "        org     $B000\n".to_owned(),
        ThomsonTarget::To => {
            let mut h = [0u8; 26];
            let name = b" SPRITES";
            h[..name.len()].copy_from_slice(name);
            h[name.len()] = 0x04;
            h[24] = 0xA5;
            h[25] = 0xA5;
            format!(
                "        org     $0000\n        fcc     \" SPRITES\"     ; nom (dcmoto exige un espace en tête)\n        fcb     $04\n        rmb     $18-*,0\n        fdb     $A5A5           ; démarrage automatique\n        fcb     ${:02X}             ; octet de contrôle ($55 + somme $0000-$0019)\n        fcb     0\n        fdb     start           ; entrée à chaud\n        fdb     start           ; entrée à froid\n",
                memo7_checksum(&h)
            )
        }
    };
    let to8 = match e.to8 {
        Some((mode, _, bytes)) => format!(
            "        clr     $E7DB           ; palette EF9369 : adresse 0\n        ldx     #palette\n        ldb     #{bytes}\npal:    lda     ,x+\n        sta     $E7DA           ; (V << 4) | R, puis B\n        decb\n        bne     pal\n        lda     #${mode:02X}\n        sta     $E7DC           ; mode vidéo\n"
        ),
        None => String::new(),
    };
    let palette_data = e
        .to8
        .map(|(_, p, _)| format!("palette:\n        incbin  \"{p}\"\n"))
        .unwrap_or_default();
    let tail = match e.target {
        ThomsonTarget::Mo5 => "        org     $EFFE\n        fdb     start\n".to_owned(),
        ThomsonTarget::To => "        rmb     $4000-*,$FF\n".to_owned(),
    };
    format!(
        r#"; Programme Thomson d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasm6809_oldstyle -Fbin -o {rom} <ce fichier>.s
{header}start:
        orcc    #$50            ; interruptions masquées
        lds     #$9F00
{to8}        lda     {bank}          ; fond : banque forme
        ora     #$01
        sta     {bank}
        ldx     #${base:04X}
        lda     #${ff:02X}
fill1:  sta     ,x+
        cmpx    #${end:04X}
        bne     fill1
        lda     {bank}          ; banque couleur
        anda    #$FE
        sta     {bank}
        ldx     #${base:04X}
        lda     #${fc:02X}
fill2:  sta     ,x+
        cmpx    #${end:04X}
        bne     fill2
        lda     {bank}
        ora     #$01
        sta     {bank}
{calls}loop:   bra     loop
{routine}sprite:
        incbin  "{data}"
{palette_data}{tail}"#,
        rom = e.rom,
        ff = e.fill.0,
        fc = e.fill.1,
        end = base as u32 + 8000,
        routine = thomson_draw_routine(e.target, e.format),
        data = e.data,
    )
}

/// Routine 6502 d'affichage masqué Oric HIRES (vasm `vasm6502_oldstyle`).
pub const ORIC_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; oric_draw_masked : sprite HIRES masqué (format oric-hires).
;   CPU 6502, vasm6502_oldstyle, Oric-1 / Atmos (écran HIRES en $A000).
;   Entrée (page zéro) : $F0/$F1 = données d'une frame, $F2/$F3 = adresse
;   écran ($A000 + 40 × ligne + cellule), $F4 = largeur en cellules de
;   6 pixels, $F5 = hauteur. Détruit A, Y, $F0–$F9 (X préservé).
;   Par ligne : écran = (écran AND masque) OR donnée ; le masque garde le
;   bit 7 (inversion) de l'écran, la donnée a toujours le bit 6 à 1.
; ---------------------------------------------------------------------------
oric_draw_masked:
        lda $F5
        sta $F6                 ; compteur de lignes
odm_row:
        clc                     ; $F8/$F9 = données de la ligne (après les masques)
        lda $F0
        adc $F4
        sta $F8
        lda $F1
        adc #0
        sta $F9
        ldy #0
odm_cell:
        lda ($F2),y
        and ($F0),y             ; masque
        ora ($F8),y             ; donnée
        sta ($F2),y
        iny
        cpy $F4
        bne odm_cell
        clc                     ; ligne suivante des données : + 2 × largeur
        lda $F8
        adc $F4
        sta $F0
        lda $F9
        adc #0
        sta $F1
        clc                     ; ligne suivante de l'écran : + 40
        lda $F2
        adc #40
        sta $F2
        lda $F3
        adc #0
        sta $F3
        dec $F6
        bne odm_row
        rts
"#;

/// Paramètres du programme d'exemple Oric.
pub struct OricExample<'a> {
    /// Fichier de données (une frame `oric-hires`).
    pub data: &'a str,
    /// Largeur en cellules, hauteur.
    pub cells: u8,
    /// Hauteur.
    pub height: u8,
    /// Octet de fond répété sur l'écran HIRES (données : bit 6 à 1).
    pub fill: u8,
    /// Attributs placés au début de chaque ligne : la cellule `k` de la
    /// ligne `y` reçoit `base_k + ((y × pas_k) mod 8)` (`base` 0 pour une
    /// encre, 16 pour un papier).
    pub line_attrs: &'a [(u8, u8)],
    /// Positions (ligne, cellule).
    pub positions: &'a [(u8, u8)],
    /// Nom dans l'en-tête de la cassette.
    pub name: &'a str,
}

/// Programme d'exemple Oric : fichier `.tap` produit directement par vasm
/// (en-tête de cassette : synchronisation, code machine `$80`, démarrage
/// automatique `$C7`, dernière adresse, adresse de départ `$0500`, nom),
/// puis programme : `SEI`, écran HIRES rempli, attributs d'encre et de
/// papier au début de chaque ligne (`line_attrs` : base, pas par ligne),
/// 3 lignes de texte en papier noir, passage en HIRES (`$1E` en `$BFDF`),
/// affichage du sprite aux positions, boucle.
pub fn oric_example_tap(e: &OricExample<'_>) -> String {
    let mut attrs = String::new();
    for (k, &(base, step)) in e.line_attrs.iter().enumerate() {
        // Pour chaque ligne y : attribut = base + ((y × step) mod 8).
        attrs.push_str(&format!(
            "        lda #$00               ; attributs de la cellule {k} (pointeur $A000)\n        sta $F2\n        lda #$A0\n        sta $F3\n        lda #0\n        sta $F7                 ; y × pas (mod 8)\n        ldx #200\noea{k}:  lda $F7\n        and #7\n        clc\n        adc #{base}\n        ldy #{k}\n        sta ($F2),y\n        lda $F7\n        clc\n        adc #{step}\n        sta $F7\n        clc\n        lda $F2\n        adc #40\n        sta $F2\n        lda $F3\n        adc #0\n        sta $F3\n        dex\n        bne oea{k}\n"
        ));
    }
    let mut calls = String::new();
    for &(row, cell) in e.positions {
        let addr = 0xA000u32 + 40 * row as u32 + cell as u32;
        calls.push_str(&format!(
            "        lda #<sprite\n        sta $F0\n        lda #>sprite\n        sta $F1\n        lda #${:02X}\n        sta $F2\n        lda #${:02X}\n        sta $F3\n        lda #{}\n        sta $F4\n        lda #{}\n        sta $F5\n        jsr oric_draw_masked\n",
            addr & 0xFF,
            addr >> 8,
            e.cells,
            e.height
        ));
    }
    format!(
        r#"; Programme Oric (Atmos) d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasm6502_oldstyle -Fbin -o exemple.tap <ce fichier>.s
; Le fichier produit est une cassette .tap complète (en-tête + code en $0500,
; démarrage automatique après CLOAD"").
        org $0000
        byte $16,$16,$16,$16,$24,0,0,$80,$C7
        byte >(fin-1),<(fin-1),>start,<start,0
        byte "{name}",0
        rorg $0500
start:  sei
        lda #$00                ; écran HIRES $A000-$BFFF rempli
        sta $F2
        lda #$A0
        sta $F3
        ldy #0
        ldx #$20
        lda #${fill:02X}
oe_fill:
        sta ($F2),y
        iny
        bne oe_fill
        inc $F3
        dex
        bne oe_fill
{attrs}        ldx #118                ; 3 lignes de texte : papier noir
        lda #$10
oe_txt: sta $BF68,x
        dex
        bpl oe_txt
        lda #$1E                ; HIRES 50 Hz (attribut lu en fin de trame)
        sta $BFDF
{calls}oe_hang:
        jmp oe_hang
{routine}sprite:
        incbin "{data}"
fin:
"#,
        name = e.name,
        fill = e.fill,
        routine = ORIC_DRAW_MASKED,
        data = e.data,
    )
}

/// Routine 6502 d'affichage masqué sur l'écran bitmap du TED (Commodore
/// Plus/4, C16, C116), format `plus4-bitmap` (`.p4s`, voir
/// `native::plus4`), haute résolution et multicolore.
///
/// - **CPU** : 6502 (7501/8501) ; **assembleur** : vasm
///   `vasm6502_oldstyle` ;
/// - **entrée** (page zéro) : `$D0/$D1` = données d'une frame, `$D2/$D3` =
///   adresse bitmap de la cellule en haut à gauche (`base + 320 × ligne + 8
///   × colonne`), `$D4/$D5` = adresse de luminance de cette cellule
///   (`base + 40 × ligne + colonne`, la couleur est `+ $400`), `$D6` =
///   largeur en cellules (1 à 40), `$D7` = hauteur en cellules (1 à 25) ;
/// - **effet** : `écran = (écran AND masque) OR données` pour chaque octet
///   du bitmap, puis `octet = (octet AND et) OR ou` pour la luminance et la
///   couleur de chaque cellule ;
/// - **détruit** : A, X, Y, `$D0`–`$DD` (pointeurs avancés) ; aucune
///   interruption masquée par la routine ; pile : 2 octets (`JSR`) ;
/// - **positionnement** : à la cellule près (8 pixels ou 4 pixels doubles,
///   8 lignes) ; aucun découpage aux bords de l'écran.
pub const PLUS4_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; plus4_draw_masked : sprite masqué sur l'écran bitmap du TED (format plus4-bitmap).
;   CPU 6502 (7501/8501), vasm6502_oldstyle ; Commodore Plus/4, C16, C116.
;   Entrée (page zéro) : $D0/$D1 = données d'une frame, $D2/$D3 = adresse
;   bitmap de la cellule en haut à gauche (base + 320 × ligne + 8 × colonne),
;   $D4/$D5 = adresse de luminance de cette cellule (base + 40 × ligne + colonne,
;   couleur = luminance + $400), $D6 = largeur, $D7 = hauteur (en cellules).
;   Bitmap : écran = (écran AND masque) OR données ; puis, par cellule,
;   luminance et couleur = (octet AND et) OR ou. Détruit A, X, Y, $D0-$DD.
; ---------------------------------------------------------------------------
plus4_draw_masked:
        lda $D7
        sta $D8                 ; lignes de cellules restantes
p4d_row:
        lda $D2                 ; $DA/$DB = cellule courante de l'écran
        sta $DA
        lda $D3
        sta $DB
        ldx $D6                 ; cellules de la ligne
p4d_cell:
        clc                     ; $DC/$DD = données de la cellule (masque + 8)
        lda $D0
        adc #8
        sta $DC
        lda $D1
        adc #0
        sta $DD
        ldy #7
p4d_byte:
        lda ($DA),y
        and ($D0),y             ; masque
        ora ($DC),y             ; données
        sta ($DA),y
        dey
        bpl p4d_byte
        clc                     ; cellule suivante des données : + 16
        lda $D0
        adc #16
        sta $D0
        lda $D1
        adc #0
        sta $D1
        clc                     ; cellule suivante de l'écran : + 8
        lda $DA
        adc #8
        sta $DA
        lda $DB
        adc #0
        sta $DB
        dex
        bne p4d_cell
        clc                     ; ligne de cellules suivante : + 320
        lda $D2
        adc #<320
        sta $D2
        lda $D3
        adc #>320
        sta $D3
        dec $D8
        bne p4d_row
        lda $D7                 ; attributs : 4 octets par cellule
        sta $D8
p4d_arow:
        lda $D4                 ; $DC/$DD = matrice de couleur (luminance + $400)
        sta $DC
        clc
        lda $D5
        adc #4
        sta $DD
        lda #0
        sta $D9                 ; cellule dans la ligne
p4d_acell:
        ldy #3
p4d_aload:
        lda ($D0),y
        sta p4d_attr,y
        dey
        bpl p4d_aload
        clc                     ; attributs suivants : + 4
        lda $D0
        adc #4
        sta $D0
        lda $D1
        adc #0
        sta $D1
        ldy $D9
        lda ($D4),y             ; luminance
        and p4d_attr
        ora p4d_attr+1
        sta ($D4),y
        lda ($DC),y             ; couleur
        and p4d_attr+2
        ora p4d_attr+3
        sta ($DC),y
        iny
        sty $D9
        cpy $D6
        bne p4d_acell
        clc                     ; ligne de cellules suivante : + 40
        lda $D4
        adc #40
        sta $D4
        lda $D5
        adc #0
        sta $D5
        dec $D8
        bne p4d_arow
        rts
p4d_attr:
        byte 0,0,0,0
"#;

/// Taille maximale d'une frame incluse dans le programme d'exemple Plus/4 :
/// le programme (chargé en `$1001`) et ses données doivent tenir sous le
/// bitmap (`$2000`) pour rester chargeables sur un C16 de 16 Ko ; le code
/// occupe moins de 700 octets.
pub const PLUS4_PRG_FRAME_MAX: usize = 3_300;

/// Paramètres du programme d'exemple Plus/4.
pub struct Plus4Example<'a> {
    /// Fichier de données (une frame `plus4-bitmap`).
    pub data: &'a str,
    /// Multicolore (`$FF07` bit 4) ; sinon haute résolution.
    pub multicolor: bool,
    /// Registres `$FF15`, `$FF16` et `$FF19` (bordure).
    pub ff15: u8,
    /// Registre `$FF16`.
    pub ff16: u8,
    /// Registre `$FF19`.
    pub border: u8,
    /// Motif du fond : octets des lignes paires et impaires du bitmap.
    pub pattern: [u8; 2],
    /// Octets de luminance et de couleur de toutes les cellules du fond.
    pub lum: u8,
    /// Octet de couleur du fond.
    pub col: u8,
    /// Largeur et hauteur de la frame en cellules.
    pub cells: (u8, u8),
    /// Positions (colonne, ligne) en cellules.
    pub positions: &'a [(u8, u8)],
}

/// Programme d'exemple Plus/4 / C16 / C116 : fichier `.prg` produit
/// directement par vasm (adresse de chargement `$1001`, ligne BASIC
/// `10 SYS4109`), puis : `SEI`, registres `$FF15`, `$FF16`, `$FF19`,
/// bitmap `$2000`–`$3FFF` rempli du motif, matrices de luminance
/// (`$0800`) et de couleur (`$0C00`) remplies, passage en mode bitmap
/// (`$FF12` : bitmap en `$2000` lu en RAM ; `$FF14` = `$08` ; `$FF07` bit 4
/// = multicolore ; `$FF06` bit 5 = bitmap), affichage de la frame aux
/// positions, boucle infinie (le programme ne rend pas la main). Tout tient
/// sous `$4000` : chargeable sur un C16 de 16 Ko.
pub fn plus4_example_prg(e: &Plus4Example<'_>) -> String {
    let mut calls = String::new();
    for &(col, row) in e.positions {
        let bmp = 0x2000u32 + 320 * u32::from(row) + 8 * u32::from(col);
        let lum = 0x0800u32 + 40 * u32::from(row) + u32::from(col);
        calls.push_str(&format!(
            "        lda #<sprite            ; cellule ({col}, {row})\n        sta $D0\n        lda #>sprite\n        sta $D1\n        lda #${:02X}\n        sta $D2\n        lda #${:02X}\n        sta $D3\n        lda #${:02X}\n        sta $D4\n        lda #${:02X}\n        sta $D5\n        lda #{}\n        sta $D6\n        lda #{}\n        sta $D7\n        jsr plus4_draw_masked\n",
            bmp & 0xFF,
            bmp >> 8,
            lum & 0xFF,
            lum >> 8,
            e.cells.0,
            e.cells.1
        ));
    }
    let mcm = if e.multicolor {
        "ora #$10                ; bit 4 à 1 : multicolore"
    } else {
        "and #$EF                ; bit 4 à 0 : haute résolution"
    };
    format!(
        r#"; Programme Plus/4, C16 et C116 d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasm6502_oldstyle -Fbin -o exemple.prg <ce fichier>.s
; Fichier .prg : adresse de chargement $1001, ligne BASIC 10 SYS4109 (RUN).
; Mémoire : programme sous $2000, bitmap $2000-$3F3F, luminance $0800,
; couleur $0C00 : tout tient dans les 16 Ko du C16.
        org $0FFF
        byte $01,$10            ; adresse de chargement $1001
        byte $0B,$10,$0A,$00,$9E,"4109",0,0,0
start:  sei                     ; interruptions masquées (pas de retour au BASIC)
        lda #${ff15:02X}
        sta $FF15               ; couleur 0 (paire 00 en multicolore)
        lda #${ff16:02X}
        sta $FF16               ; couleur 1 (paire 11 en multicolore)
        lda #${border:02X}
        sta $FF19               ; bordure
        lda #$00                ; bitmap $2000-$3FFF : motif de fond
        sta $D0
        lda #$20
        sta $D1
        lda #$20
        sta $D3                 ; 32 pages
        ldy #0
p4e_fill:
        tya
        and #1
        tax
        lda p4e_pat,x
        sta ($D0),y
        iny
        bne p4e_fill
        inc $D1
        dec $D3
        bne p4e_fill
        ldy #0                  ; matrices de luminance et de couleur du fond
p4e_attr:
        lda #${lum:02X}
        sta $0800,y
        sta $0900,y
        sta $0A00,y
        sta $0B00,y
        lda #${col:02X}
        sta $0C00,y
        sta $0D00,y
        sta $0E00,y
        sta $0F00,y
        iny
        bne p4e_attr
        lda $FF12
        and #$C3                ; bitmap en $2000 (bits 5-3 = 001), lu en RAM (bit 2 = 0)
        ora #$08
        sta $FF12
        lda #$08                ; luminance en $0800, couleur en $0C00
        sta $FF14
        lda $FF07
        {mcm}
        sta $FF07
        lda $FF06
        and #$9F
        ora #$20                ; bit 5 : mode bitmap (bit 6 à 0)
        sta $FF06
{calls}p4e_hang:
        jmp p4e_hang
p4e_pat:
        byte ${p0:02X},${p1:02X}
{routine}sprite:
        incbin "{data}"
fin:
"#,
        ff15 = e.ff15,
        ff16 = e.ff16,
        border = e.border,
        lum = e.lum,
        col = e.col,
        p0 = e.pattern[0],
        p1 = e.pattern[1],
        routine = PLUS4_DRAW_MASKED,
        data = e.data,
    )
}

/// Routine Z80 d'affichage masqué sur l'écran haute résolution de l'Hector
/// (HRX, MX40c, MX80c ; 2HR et 2HR+), format `hector-hr` (`.hhr`, voir
/// `native::hector`), au pixel près.
///
/// - **CPU** : Z80A ; **assembleur** : sjasmplus (testé en 1.21.0) ;
/// - **entrée** : `HL` = adresse d'une frame `hector-hr`, `B` = colonne `x`
///   en pixels (0 à 255), `C` = ligne `y` (0 à 227) ;
/// - **effet** : avec le bloc du décalage `x mod 4`, pour chaque octet
///   `écran = (écran AND masque) OR données`, à partir de
///   `$C000 + 64 × y + x / 4` ;
/// - **sortie** : `Cy` = 0 si la frame est dessinée ; `Cy` = 1 et **rien**
///   n'est écrit si elle dépasse la ligne en mémoire (`x / 4 + L > 64`,
///   soit `x + w > 256`) ou l'écran (`y + h > 228`) : aucun découpage ;
/// - **détruit** : AF, AF', BC, DE, HL ; pile : 4 octets en plus de
///   l'adresse de retour ; interruptions non modifiées ;
/// - **prérequis** : la mémoire vidéo est visible en `$C000` (HRX, MX :
///   écrire en `$0800` ; 2HR, 2HR+ : toujours) et la pile est hors de
///   `$C000`–`$FFFF` pendant l'appel (sur le HRX et le MX, la banque de
///   programme y est masquée) ; `HEC_VRAM` (`$C000`) et `HEC_LINES` (228)
///   sont définis par l'appelant.
pub const HECTOR_DRAW: &str = r#"; ---------------------------------------------------------------------------
; hector_draw : sprite masqué sur l'écran haute résolution de l'Hector (format hector-hr).
;   CPU Z80A, sjasmplus ; Hector HRX, MX40c, MX80c (2HR, 2HR+ : même écran).
;   Entrée : HL = frame hector-hr, B = colonne x (pixels, 0-255), C = ligne y (0-227).
;   Écran : (écran AND masque) OR données, bloc du décalage x mod 4.
;   Sortie : Cy = 0 si dessiné ; Cy = 1 et rien d'écrit si x + w > 256 ou y + h > 228.
;   Détruit : AF, AF', BC, DE, HL. Mémoire vidéo visible en HEC_VRAM, pile hors de $C000-$FFFF.
; ---------------------------------------------------------------------------
hector_draw:
        ld a, (hl)              ; hauteur h
        or a
        ret z                   ; h = 0 : rien à dessiner (Cy = 0)
        ld e, a
        add a, c                ; y + h
        jr c, .hors
        cp HEC_LINES + 1
        jr nc, .hors
        ld a, e
        ex af, af'              ; A' = lignes restantes
        ld a, b
        and 3                   ; décalage s = x mod 4
        ld e, a
        add a, a
        add a, e
        inc a                   ; entrée de l'en-tête : 1 + 3 × s
        ld e, a
        ld d, 0
        push hl                 ; début de la frame
        add hl, de
        ld e, (hl)              ; E = largeur du bloc en octets
        inc hl
        ld a, (hl)
        inc hl
        ld h, (hl)
        ld l, a                 ; HL = décalage du bloc dans la frame
        ld a, b
        srl a
        srl a
        ld d, a                 ; D = x / 4
        add a, e
        cp 65                   ; x / 4 + largeur <= 64
        jr nc, .hors_pile
        ex de, hl               ; DE = décalage, H = x / 4, L = largeur
        ex (sp), hl             ; HL = début de la frame
        add hl, de              ; HL = bloc
        pop de                  ; D = x / 4, E = largeur
        push hl
        ld a, c                 ; adresse écran = HEC_VRAM + 64 × y + x / 4
        rrca
        rrca
        ld l, a
        and 0x3F
        add a, HIGH HEC_VRAM
        ld h, a
        ld a, l
        and 0xC0
        add a, d
        ld l, a
        ld c, e                 ; C = largeur
        pop de
        ex de, hl               ; HL = bloc (masque, données), DE = écran
.ligne: push de
        ld b, c
.octet: ld a, (de)
        and (hl)                ; masque : 11 = conserver l'écran
        inc hl
        or (hl)                 ; données
        inc hl
        ld (de), a
        inc de
        djnz .octet
        pop de
        ld a, e                 ; ligne suivante : + 64
        add a, 64
        ld e, a
        jr nc, .suite
        inc d
.suite: ex af, af'
        dec a
        jr z, .fini
        ex af, af'
        jr .ligne
.fini:  or a                    ; Cy = 0 : dessiné
        ret
.hors_pile:
        pop hl
.hors:  scf                     ; Cy = 1 : hors de l'écran, rien d'écrit
        ret
"#;

/// Adresse de chargement du programme d'exemple Hector.
pub const HECTOR_ORG: u32 = 0x6000;

/// Taille maximale d'une frame incluse dans le programme d'exemple Hector :
/// programme et données de `$6000` à `$BEFF` (la pile descend de `$C000`),
/// le code occupant moins de 300 octets.
pub const HECTOR_K7_FRAME_MAX: usize = 24_000;

/// Paramètres du programme d'exemple Hector.
pub struct HectorExample<'a> {
    /// Fichier `.k7` produit par sjasmplus (`OUTPUT`).
    pub k7: &'a str,
    /// Fichier de données (une frame `hector-hr`).
    pub data: &'a str,
    /// Octets des registres de couleur `$1000` et `$1800`.
    pub registers: (u8, u8),
    /// Motif du fond : octets des lignes paires et impaires.
    pub pattern: [u8; 2],
    /// Positions (x, y) en pixels de la frame.
    pub positions: &'a [(u8, u8)],
}

/// Programme d'exemple Hector HRX / MX (sjasmplus, Z80) qui produit
/// **directement la cassette `.k7`** chargeable par l'option « CASSETTE »
/// du menu de la ROM : programme assemblé en `$6000`, puis, par `OUTPUT`,
/// le fichier `.k7` relu dans la mémoire de l'assembleur (`DEVICE
/// NOSLOT64K`, `{b adresse}`) : bloc d'en-tête de 5 octets (adresse, longueur
/// poids faible d'abord, type `$FF` = données), blocs de 256 octets (octet de
/// longueur 0), dernier bloc partiel, puis en-tête d'exécution (type `$FD`,
/// adresse `$6000`, « longueur » `$C000` = pile) : la ROM du HRX y place la
/// pile et saute au programme, interruptions masquées (chargeur relu dans la
/// ROM en `$021C` ; format des blocs : MAME `hect_tap.cpp`). Le programme
/// place la mémoire vidéo en `$C000` (écriture en `$0800`), écrit les
/// registres de couleur (`$1000` d'abord, puis `$1800` : MAME `color_a_w`
/// efface la demi-teinte), remplit les 228 lignes du motif, dessine la frame
/// aux positions et boucle (`JR $`). La ROM du 2HR+ charge ce fichier mais ne
/// l'exécute pas (le type `$FD` y rend la main au menu).
pub fn hector_example_k7(e: &HectorExample<'_>) -> String {
    let mut calls = String::new();
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        ld hl, sprite           ; position ({x}, {y})\n        ld b, {x}\n        ld c, {y}\n        call hector_draw\n"
        ));
    }
    format!(
        r#"; Programme Hector HRX / MX d'exemple généré par l'éditeur de sprites rétro.
; CPU Z80A, assembleur sjasmplus ; écran haute résolution (mémoire vidéo $C000).
; Assemblage : sjasmplus <ce fichier>.asm  -> {k7}
; Chargement : menu de la ROM, « 2 CASSETTE » (HRX, MX40c, MX80c), puis lecture
; de la cassette ; le programme démarre seul en $6000.
HEC_VRAM    EQU 0xC000
HEC_LINES   EQU 228
        DEVICE NOSLOT64K
        ORG 0x{org:04X}
debut:
        di
        ld sp, 0xC000
        ld (0x0800), a          ; HRX, MX : mémoire vidéo en $C000 (sans effet sur le 2HR+)
        ld a, 0x{r1000:02X}
        ld (0x1000), a          ; couleurs 0 (bits 2-0) et 2 (bits 5-3), cassette arrêtée
        ld a, 0x{r1800:02X}
        ld (0x1800), a          ; couleurs 1 et 3, bit 6 : demi-teinte de la couleur 2
        ld hl, HEC_VRAM         ; fond : lignes alternées
        ld c, HEC_LINES / 2
.fond:  ld b, 64
.paire: ld (hl), 0x{p0:02X}
        inc hl
        djnz .paire
        ld b, 64
.impaire:
        ld (hl), 0x{p1:02X}
        inc hl
        djnz .impaire
        dec c
        jr nz, .fond
{calls}fin_boucle:
        jr fin_boucle
{routine}sprite:
        INCBIN "{data}"
fin:
        ASSERT fin <= 0xBF00, "programme et données au-delà de $BEFF (pile en $C000)"
LONGUEUR = fin - debut

; Fichier .k7 : blocs [longueur][octets] (longueur 0 = 256) lus par la ROM.
        OUTPUT "{k7}"
        ORG 0x0000
        db 5, LOW debut, HIGH debut, LOW LONGUEUR, HIGH LONGUEUR, 0xFF  ; en-tête : données
pointeur = debut
        IF LONGUEUR / 256
        DUP LONGUEUR / 256
        db 0                    ; bloc de 256 octets
        DUP 256
        db {{b pointeur}}
pointeur = pointeur + 1
        EDUP
        EDUP
        ENDIF
        IF LONGUEUR % 256
        db LONGUEUR % 256       ; dernier bloc
        DUP LONGUEUR % 256
        db {{b pointeur}}
pointeur = pointeur + 1
        EDUP
        ENDIF
        db 5, LOW debut, HIGH debut, 0x00, 0xC0, 0xFD  ; exécution en $6000, pile en $C000
        OUTEND
"#,
        org = HECTOR_ORG,
        k7 = e.k7,
        r1000 = e.registers.0,
        r1800 = e.registers.1,
        p0 = e.pattern[0],
        p1 = e.pattern[1],
        routine = HECTOR_DRAW,
        data = e.data,
    )
}

/// Corps commun de la routine `lynx_draw` ; `@…@` = parties propres au
/// modèle (voir [`lynx_draw_routine`]).
const LYNX_DRAW_TEMPLATE: &str = r#"; ---------------------------------------------------------------------------
@TITLE@
;   Sortie : Cy = 0 si dessiné ; Cy = 1 et rien d'écrit si x + w > LYNX_WIDTH ou y + h > 252.
;   Détruit : AF, AF', BC, DE, HL. Pile en RAM ; appels de la ROM (adresses ci-dessous).
; ---------------------------------------------------------------------------
LYNX_LINES  EQU 252
LYNX_WIDTH  EQU @WIDTH@
LYNX_BPL    EQU @BPL@
LYD_STRIDE  EQU LYNX_BPL + 1
lynx_draw:
        ld a, (hl)              ; W = octets par ligne
        ld (lyd_w), a
        inc hl
        ld a, (hl)              ; hauteur h
        or a
        ret z                   ; h = 0 : rien à dessiner (Cy = 0)
        ld (lyd_h), a
        add a, c                ; y + h
        jp c, .hors
        cp LYNX_LINES + 1
        jp nc, .hors
        inc hl
        push hl
        ld a, (hl)              ; largeur w en pixels
        inc hl
        ld h, (hl)
        ld l, a
        add hl, de              ; x + w
        jp c, .hors_pile
        ld a, l
        sub LOW (LYNX_WIDTH + 1)
        ld a, h
        sbc a, HIGH (LYNX_WIDTH + 1)
        jp nc, .hors_pile       ; x + w > LYNX_WIDTH
        pop hl
        inc hl
        inc hl
        ld (lyd_src), hl        ; première ligne de la frame
        ld a, e
        and 7
        ld (lyd_s), a           ; décalage s = x mod 8
        srl d                   ; DE = x / 8
        rr e
        srl d
        rr e
        srl d
        rr e
@ADDRESS@        ld (lyd_off), hl
@IRQ_OFF@.ligne:
        ld hl, (lyd_src)        ; copie de la ligne : masque, bleu, rouge, vert
        ld de, lyd_buf
        ld a, 0xFF              ; octet de bourrage du masque : transparent
        call .copie
        xor a                   ; octet de bourrage des plans : 0
        call .copie
        xor a
        call .copie
        xor a
        call .copie
        ld (lyd_src), hl
        ld a, (lyd_s)
        or a
        jr z, .sortie
        ld c, a
.decale:
        ld hl, lyd_buf          ; masque : des 1 entrent à gauche
        scf
        call .rot
        ld hl, lyd_buf + LYD_STRIDE
        or a                    ; plans : des 0 entrent à gauche
        call .rot
        ld hl, lyd_buf + 2 * LYD_STRIDE
        or a
        call .rot
        ld hl, lyd_buf + 3 * LYD_STRIDE
        or a
        call .rot
        dec c
        jr nz, .decale
.sortie:
        ld a, (lyd_w)
        inc a
        ld (lyd_n), a           ; W + 1 octets à écrire
        ld hl, lyd_buf
        ld (lyd_p), hl
        ld hl, (lyd_off)
        ld (lyd_a), hl
.octet: ld hl, (lyd_p)
        ld a, (hl)              ; masque
        inc a
        jr z, .suivant          ; masque $FF : rien à dessiner
        dec a
@PLOT@.suivant:
        ld hl, (lyd_p)
        inc hl
        ld (lyd_p), hl
        ld hl, (lyd_a)
        inc hl
        ld (lyd_a), hl
        ld a, (lyd_n)
        dec a
        ld (lyd_n), a
        jr nz, .octet
        ld hl, (lyd_off)        ; ligne suivante
        ld bc, LYNX_BPL
        add hl, bc
        ld (lyd_off), hl
        ld a, (lyd_h)
        dec a
        ld (lyd_h), a
        jp nz, .ligne
@IRQ_ON@.fini:  or a                    ; Cy = 0 : dessiné
        ret
.hors_pile:
        pop hl
.hors:  scf                     ; Cy = 1 : hors de l'écran, rien d'écrit
        ret
.copie:                         ; W octets de HL vers DE, puis l'octet A ; DE : tampon suivant
        push de
        ex af, af'
        ld a, (lyd_w)
        ld c, a
        ld b, 0
        ex af, af'
        ldir
        ld (de), a
        pop de
        ex de, hl
        ld bc, LYD_STRIDE
        add hl, bc
        ex de, hl
        ret
.rot:                           ; W + 1 octets de HL décalés d'un bit à droite (Cy entrant)
        ld a, (lyd_w)
        inc a
        ld b, a
.rot1:  rr (hl)
        inc hl
        djnz .rot1
        ret
lyd_w:  db 0
lyd_h:  db 0
lyd_s:  db 0
lyd_n:  db 0
lyd_src: dw 0
lyd_off: dw 0
lyd_p:  dw 0
lyd_a:  dw 0
lyd_buf: ds 4 * LYD_STRIDE      ; masque, bleu, rouge, vert d'une ligne décalée
"#;

/// Modèle de Lynx d'un mode : 48K et 96K (`sw-48k`), ou 128K (`sw-128k`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LynxModel {
    /// Lynx 48K et 96K : 256 pixels par ligne, ports `$7F` et `$80`.
    Lynx48,
    /// Lynx 128K : 512 pixels par ligne, ports `$82` et `$80`.
    Lynx128,
}

impl LynxModel {
    /// Modèle d'un mode de la machine `lynx` (`None` pour un autre mode).
    pub fn of_mode(mode_id: &str) -> Option<Self> {
        match mode_id {
            "sw-48k" => Some(Self::Lynx48),
            "sw-128k" => Some(Self::Lynx128),
            _ => None,
        }
    }

    /// Octets par ligne de la mémoire vidéo (32 ou 64).
    pub fn bytes_per_line(self) -> u32 {
        match self {
            Self::Lynx48 => 32,
            Self::Lynx128 => 64,
        }
    }

    /// Largeur de l'écran en pixels (256 ou 512).
    pub fn width(self) -> u32 {
        8 * self.bytes_per_line()
    }

    /// Fin (exclue) du programme d'exemple : `$9E00` sur le 48K (la ROM
    /// place la pile en `$9FF8` quand la RAM s'arrête en `$9FFF`, test de
    /// `$0DCB`), `$DE00` sur le 128K (pile du BASIC en `$DFDA`).
    pub fn example_end(self) -> u32 {
        match self {
            Self::Lynx48 => 0x9E00,
            Self::Lynx128 => 0xDE00,
        }
    }

    /// Taille maximale d'une frame incluse dans le programme d'exemple
    /// (programme de moins de 1 000 octets chargé en `$7000`).
    pub fn example_frame_max(self) -> usize {
        self.example_end() as usize - LYNX_ORG as usize - 1_000
    }
}

/// Adresse de chargement et d'exécution du programme d'exemple Lynx.
pub const LYNX_ORG: u32 = 0x7000;

/// Routine Z80 `lynx_draw` d'affichage masqué au pixel près sur l'écran du
/// Lynx, format `lynx-planar` (`.lyp`, voir `native::lynx`).
///
/// - **CPU** : Z80A ; **assembleur** : sjasmplus (testé en 1.21.0) ;
/// - **entrée** : `HL` = adresse d'une frame `lynx-planar`, `DE` = colonne
///   `x` en pixels (0 à 255 ; 0 à 511 sur le 128K), `C` = ligne `y` (0 à
///   251) ;
/// - **effet** : chaque ligne est copiée et décalée de `x mod 8` bits dans
///   un tampon de `W + 1` octets par plan ; pour chaque octet dont le masque
///   n'est pas `$FF`, et pour les plans bleu, rouge et vert, `écran =
///   (écran AND masque) OR plan`, **par la routine de la ROM** que BASIC
///   utilise pour afficher les caractères (le processeur ne peut lire la
///   mémoire vidéo que depuis la ROM) : `$08B6` sur le 48K et le 96K (`A` =
///   port `$7F`, `A'` = port `$80`, `HL + BC` = adresse, `E` = masque, `D` =
///   plan ; ROM d'origine, jeux 1 et 2 du 48K, ROM du 96K : octets
///   identiques), `$0AF2` (bleu, rouge) et `$0AF7` (vert) sur le 128K (`HL`
///   = adresse, `E`, `D`) ;
/// - **sortie** : `Cy` = 0 si la frame est dessinée ; `Cy` = 1 et **rien**
///   n'est écrit si elle dépasse la ligne (`x + w` > 256 ou 512) ou l'écran
///   (`y + h > 252`) : aucun découpage ;
/// - **détruit** : AF, AF', BC, DE, HL ; variables et tampons à la suite
///   de la routine (`4 × (BPL + 1)` octets) ; pile : 4 octets en plus de
///   l'adresse de retour, en RAM de l'utilisateur ;
/// - **interruptions** : sur le 48K et le 96K, masquées pendant le dessin
///   et rétablies si elles l'étaient (`LD A, I`) ; sur le 128K, la ROM les
///   masque pendant chaque accès (puis `EI` seulement si `$61E3` = 0 ; 1
///   sous BASIC) ;
/// - **prérequis** : ROM d'origine en `$0000`–`$5FFF` (BASIC) ; ports `$7F`
///   (ou `$82`) et `$80` dans l'état du BASIC.
pub fn lynx_draw_routine(model: LynxModel) -> String {
    let (title, address, irq_off, irq_on, plot) = match model {
        LynxModel::Lynx48 => (
            LYNX48_TITLE,
            LYNX48_ADDRESS,
            LYNX48_IRQ_OFF,
            LYNX48_IRQ_ON,
            LYNX48_PLOT,
        ),
        LynxModel::Lynx128 => (LYNX128_TITLE, LYNX128_ADDRESS, "", "", LYNX128_PLOT),
    };
    LYNX_DRAW_TEMPLATE
        .replace("@TITLE@\n", title)
        .replace("@WIDTH@", &model.width().to_string())
        .replace("@BPL@", &model.bytes_per_line().to_string())
        .replace("@ADDRESS@", address)
        .replace("@IRQ_OFF@", irq_off)
        .replace("@IRQ_ON@", irq_on)
        .replace("@PLOT@", plot)
}

const LYNX48_TITLE: &str = r#"; lynx_draw : sprite masqué sur l'écran du Camputers Lynx 48K et 96K (format lynx-planar).
;   CPU Z80A, sjasmplus ; ROM d'origine du 48K (jeux 1 et 2) et du 96K.
;   Entrée : HL = frame lynx-planar, DE = colonne x (pixels, 0-255), C = ligne y (0-251).
;   Écran : (écran AND masque) OR plan (bleu, rouge, vert), ligne décalée de x mod 8 bits,
;   par la routine de la ROM en $08B6 (seule la ROM peut lire la mémoire vidéo).
;   Interruptions masquées pendant le dessin, rétablies si elles l'étaient.
"#;

const LYNX128_TITLE: &str = r#"; lynx_draw : sprite masqué sur l'écran du Camputers Lynx 128K (format lynx-planar).
;   CPU Z80A, sjasmplus ; ROM d'origine du 128K.
;   Entrée : HL = frame lynx-planar, DE = colonne x (pixels, 0-511), C = ligne y (0-251).
;   Écran : (écran AND masque) OR plan (bleu, rouge, vert), ligne décalée de x mod 8 bits,
;   par les routines de la ROM en $0AF2 et $0AF7 (seule la ROM peut lire la mémoire vidéo).
;   Interruptions : la ROM les masque pendant chaque accès.
"#;

const LYNX48_ADDRESS: &str = r#"        ld l, c                 ; adresse = 32 × y + x / 8
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, de
"#;

const LYNX128_ADDRESS: &str = r#"        ld l, c                 ; adresse = $100 + 64 × y + x / 8
        ld h, 0
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, de
        inc h
"#;

const LYNX48_IRQ_OFF: &str = r#"        ld a, i                 ; P/V = état des interruptions
        push af
        di
"#;

const LYNX48_IRQ_ON: &str = r#"        pop af
        jp po, .fini            ; interruptions rétablies si elles l'étaient
        ei
"#;

const LYNX48_PLOT: &str = r#"        ld e, a                 ; E = masque
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan bleu
        push hl
        ld hl, (lyd_a)
        ld bc, 0x8000           ; plan bleu en $8000 (banque 2)
        ld a, 0xE8              ; port $80 de la ROM : banque 3 protégée
        ex af, af'
        ld a, 0x63              ; port $7F de la ROM : ROM et vidéo lues, banque 2 écrite
        call 0x08B6             ; ROM : (écran AND E) OR D en HL + BC
        pop hl
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan rouge
        push hl
        ld hl, (lyd_a)
        ld bc, 0xC000           ; plan rouge en $C000 (banque 2)
        ld a, 0xE8
        ex af, af'
        ld a, 0x63
        call 0x08B6
        pop hl
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan vert
        ld hl, (lyd_a)
        ld bc, 0xC000           ; plan vert en $C000 (banque 3)
        ld a, 0xE4              ; port $80 de la ROM : banque 2 protégée
        ex af, af'
        ld a, 0x65              ; port $7F de la ROM : ROM et vidéo lues, banque 3 écrite
        call 0x08B6
"#;

const LYNX128_PLOT: &str = r#"        ld e, a                 ; E = masque
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan bleu
        push hl
        ld hl, (lyd_a)
        ld bc, 0x4000           ; plan bleu en $4000
        add hl, bc
        call 0x0AF2             ; ROM : (écran AND E) OR D en HL
        pop hl
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan rouge
        push hl
        ld hl, (lyd_a)          ; plan rouge en $0000
        call 0x0AF2
        pop hl
        ld bc, LYD_STRIDE
        add hl, bc
        ld d, (hl)              ; D = plan vert
        ld hl, (lyd_a)
        ld bc, 0x8000           ; plan vert en $8000
        add hl, bc
        call 0x0AF7             ; ROM : idem, port $82 du plan vert
"#;

/// Paramètres du programme d'exemple Lynx.
pub struct LynxExample<'a> {
    /// Modèle (48K et 96K, ou 128K).
    pub model: LynxModel,
    /// Fichier `.tap` produit par sjasmplus (`OUTPUT`).
    pub tap: &'a str,
    /// Nom de la cassette (`MLOAD "nom"`).
    pub name: &'a str,
    /// Fichier de données (une frame `lynx-planar`).
    pub data: &'a str,
    /// Motif du fond : octets (bleu, rouge, vert) des lignes paires et
    /// impaires.
    pub pattern: [[u8; 3]; 2],
    /// Positions (x, y) en pixels de la frame.
    pub positions: &'a [(u16, u8)],
}

/// Programme d'exemple Lynx (sjasmplus, Z80) qui produit **directement la
/// cassette `.tap`** chargeable par `MLOAD "nom"` (format : voir
/// `native::lynx_tap`) : programme assemblé en `$7000` puis relu dans la
/// mémoire de l'assembleur (`DEVICE NOSLOT64K`, `{b adresse}`) pour écrire
/// le nom, le type `M`, la longueur, l'adresse, les octets, leur somme, `E`
/// et l'adresse d'exécution `$7000`. Le programme masque les interruptions,
/// remplit les trois plans du motif en écrivant directement la mémoire
/// vidéo (comme le CLS de la ROM : port `$80` = `$20` ; 48K et 96K : port
/// `$7F` = `$03` pour le bleu en `$8000` et le rouge en `$C000`, `$05` pour
/// le vert en `$C000` ; 128K : port `$82` = `$E0` ou `$C0` avec les bits
/// bas de la variable `$61E5`, plans en `$0100`, `$4100` et `$8100`), sans
/// appel ni empilement pendant l'écriture (la RAM n'est alors pas écrite),
/// dessine la frame aux positions par `lynx_draw` et boucle (`JR $`).
pub fn lynx_example_tap(e: &LynxExample<'_>) -> String {
    let mut calls = String::new();
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        ld hl, sprite           ; position ({x}, {y})\n        ld de, {x}\n        ld c, {y}\n        call lynx_draw\n"
        ));
    }
    let word = |k: usize| format!("0x{:02X}{:02X}", e.pattern[0][k], e.pattern[1][k]);
    let (header, fills, fill_routine) = match e.model {
        LynxModel::Lynx48 => (
            LYNX48_EXAMPLE_HEADER,
            LYNX48_FILLS
                .replace("@B@", &word(0))
                .replace("@R@", &word(1))
                .replace("@G@", &word(2)),
            LYNX48_FILL_ROUTINE,
        ),
        LynxModel::Lynx128 => (
            LYNX128_EXAMPLE_HEADER,
            LYNX128_FILLS
                .replace("@B@", &word(0))
                .replace("@R@", &word(1))
                .replace("@G@", &word(2)),
            LYNX128_FILL_ROUTINE,
        ),
    };
    format!(
        r#"{header}; Assemblage : sjasmplus <ce fichier>.asm  -> {tap}
; Chargement : MLOAD "{name}" puis lecture de la cassette ; le programme démarre seul en $7000.
        DEVICE NOSLOT64K
        ORG 0x{org:04X}
debut:
        di
{fills}{calls}fin_boucle:
        jr fin_boucle
{fill_routine}{routine}sprite:
        INCBIN "{data}"
fin:
        ASSERT fin <= 0x{end:04X}, "programme et données trop grands pour la RAM du Lynx"
LONGUEUR = fin - debut

; Fichier .tap (MLOAD) : nom, type M, longueur, adresse, octets, somme, E, exécution.
somme = 0
pointeur = debut
        DUP LONGUEUR
somme = (somme + {{b pointeur}}) & 0xFF
pointeur = pointeur + 1
        EDUP
        OUTPUT "{tap}"
        ORG 0x0000
        db 0x22, "{name}", 0x22, "M"    ; nom, type M : code machine
        dw LONGUEUR, debut      ; longueur, adresse de chargement
pointeur = debut
        DUP LONGUEUR
        db {{b pointeur}}
pointeur = pointeur + 1
        EDUP
        db somme, "E"           ; somme des octets, fin (un seul bloc)
        dw debut                ; exécution en $7000
        db HIGH debut           ; octet final écrit par la ROM (sauvegarde)
        OUTEND
"#,
        tap = e.tap,
        name = e.name,
        org = LYNX_ORG,
        end = e.model.example_end(),
        routine = lynx_draw_routine(e.model),
        data = e.data,
    )
}

const LYNX48_EXAMPLE_HEADER: &str = r#"; Programme Lynx 48K / 96K d'exemple généré par l'éditeur de sprites rétro.
; CPU Z80A, assembleur sjasmplus ; écran 256×252, trois plans (ROM d'origine).
"#;

const LYNX128_EXAMPLE_HEADER: &str = r#"; Programme Lynx 128K d'exemple généré par l'éditeur de sprites rétro.
; CPU Z80A, assembleur sjasmplus ; écran 512×252, trois plans (ROM d'origine).
"#;

const LYNX48_FILLS: &str = r#"        ld a, 0x03              ; port $7F : banque 2 écrite (bleu, rouge), RAM lue
        ld hl, 0x8000           ; plan bleu
        ld de, @B@
        call remplir
        ld a, 0x03
        ld hl, 0xC000           ; plan rouge
        ld de, @R@
        call remplir
        ld a, 0x05              ; port $7F : banque 3 écrite (vert), RAM lue
        ld hl, 0xC000           ; plan vert
        ld de, @G@
        call remplir
"#;

const LYNX128_FILLS: &str = r#"        ld a, 0xE0              ; port $82, bits 7-4 : plans rouge et bleu écrits
        ld hl, 0x4100           ; plan bleu
        ld de, @B@
        call remplir
        ld a, 0xE0
        ld hl, 0x0100           ; plan rouge
        ld de, @R@
        call remplir
        ld a, 0xC0              ; port $82, bits 7-4 : plan vert écrit
        ld hl, 0x8100           ; plan vert
        ld de, @G@
        call remplir
"#;

const LYNX48_FILL_ROUTINE: &str = r#"; remplir : A = port $7F, HL = plan, D = octet des lignes paires, E = des impaires.
;   Ni appel ni empilement pendant l'écriture : la RAM n'est pas écrite.
remplir:
        ld bc, 0xFF7F
        out (c), a
        ld a, 0x20              ; port $80 : accès du processeur à la mémoire vidéo
        out (0x80), a
        ld c, LYNX_LINES / 2
.paire: ld b, LYNX_BPL
.p1:    ld (hl), d
        inc hl
        djnz .p1
        ld b, LYNX_BPL
.p2:    ld (hl), e
        inc hl
        djnz .p2
        dec c
        jr nz, .paire
        xor a
        out (0x80), a
        ld bc, 0xFF7F
        out (c), a              ; port $7F : RAM lue et écrite
        ret
"#;

const LYNX128_FILL_ROUTINE: &str = r#"; remplir : A = bits 7-4 du port $82, HL = plan, D = octet des lignes paires, E = des impaires.
;   Ni appel ni empilement pendant l'écriture : la RAM n'est pas écrite.
remplir:
        ld b, a
        ld a, (0x61E5)          ; port $82 du BASIC : lecture de la ROM et de la RAM
        and 0x0F
        or b
        out (0x82), a
        ld a, (0x61E4)
        or 0x20                 ; port $80 : accès du processeur à la mémoire vidéo
        out (0x80), a
        ld c, LYNX_LINES / 2
.paire: ld b, LYNX_BPL
.p1:    ld (hl), d
        inc hl
        djnz .p1
        ld b, LYNX_BPL
.p2:    ld (hl), e
        inc hl
        djnz .p2
        dec c
        jr nz, .paire
        ld a, (0x61E5)
        out (0x82), a           ; port $82 du BASIC rétabli
        ld a, (0x61E4)
        out (0x80), a
        ret
"#;

/// Routine x86 16 bits d'affichage masqué VGA mode 13h (vasm
/// `vasmx86_std`, syntaxe AT&T de GNU as).
pub const VGA_DRAW_MASKED: &str = r#"# ---------------------------------------------------------------------------
# vga_draw_masked : sprite masqué en mode 13h (format vga-linear).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque, couleur par pixel),
#            ES:DI = adresse écran (ES = A000h, DI = 320 × y + x),
#            CX = largeur en pixels, DX = hauteur.
#   Détruit : AX, CX, DX, SI, DI, BP. Direction : CLD supposé.
#   Effet : écran = (écran AND masque) OR couleur, pixel par pixel.
# ---------------------------------------------------------------------------
vga_draw_masked:
        movw %cx,%bp            # largeur
vdm_row:
        movw %bp,%cx
        pushw %di
vdm_px: lodsw                   # AL = masque, AH = couleur
        andb %al,%es:(%di)
        orb %ah,%es:(%di)
        incw %di
        loop vdm_px
        popw %di
        addw $320,%di           # ligne suivante
        decw %dx
        jnz vdm_row
        ret
"#;

/// Paramètres du programme d'exemple VGA.
pub struct VgaExample<'a> {
    /// Fichier de données (une frame `vga-linear`).
    pub data: &'a str,
    /// Fichier de palette (768 octets).
    pub palette: &'a str,
    /// Largeur, hauteur.
    pub width: u16,
    /// Hauteur.
    pub height: u16,
    /// Mot de fond répété sur l'écran (deux pixels).
    pub fill: u16,
    /// Positions (x, y).
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis revenir au mode texte (sinon boucle).
    pub wait_key: bool,
}

/// Programme d'exemple DOS `.COM` (vasm `vasmx86_std -Fbin`, origine
/// `100h`) : mode 13h, palette DAC (768 octets sur `3C9h`), fond, sprite aux
/// positions, puis attente d'une touche et retour au mode texte (ou boucle).
pub fn vga_example_com(e: &VgaExample<'_>) -> String {
    let mut calls = String::new();
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        movw $sprite,%si\n        movw ${},%di\n        movw ${},%cx\n        movw ${},%dx\n        call vga_draw_masked\n",
            320 * y as u32 + x as u32,
            e.width,
            e.height
        ));
    }
    let end = if e.wait_key {
        "        movb $0,%ah             # attente d'une touche (BIOS)\n        int $0x16\n        movw $0x0003,%ax        # retour au mode texte\n        int $0x10\n        int $0x20\n"
    } else {
        "fin:    jmp fin\n"
    };
    format!(
        r#"# Programme DOS d'exemple généré par l'éditeur de sprites rétro.
# Assemblage : vasmx86_std -Fbin -o exemple.com <ce fichier>.s
        .code16
        .org 0x100
start:  cld
        movw $0x0013,%ax        # mode 13h
        int $0x10
        movw $0x3c8,%dx         # palette DAC à partir de l'index 0
        xorb %al,%al
        outb %al,%dx
        incw %dx
        movw $palette,%si
        movw $768,%cx
pal:    lodsb
        outb %al,%dx
        loop pal
        movw $0xa000,%ax
        movw %ax,%es
        xorw %di,%di            # fond
        movw $32000,%cx
        movw ${fill},%ax
        rep
        stosw
{calls}{end}
{routine}palette:
        .incbin "{palette}"
sprite: .incbin "{data}"
"#,
        fill = e.fill,
        routine = VGA_DRAW_MASKED,
        palette = e.palette,
        data = e.data,
    )
}

/// Routine x86 16 bits d'affichage masqué CGA 320×200 (vasm
/// `vasmx86_std`, syntaxe AT&T), format `cga-linear` (`.cgs`).
///
/// - **CPU** : 8086/8088 en mode réel (DOS) ; **assembleur** : vasm
///   `vasmx86_std` ;
/// - **entrée** : `DS:SI` = données d'une frame (masque, donnée par octet
///   d'écran), `ES:DI` = octet du coin supérieur gauche (`ES = B800h`,
///   `DI = 2000h × (y AND 1) + 80 × (y >> 1) + x / 4`), `CX` = largeur en
///   octets (`⌈largeur / 4⌉`), `DX` = hauteur en lignes ;
/// - **détruit** : `AX`, `CX`, `DX`, `SI`, `DI`, `BP` ; `CLD` supposé ;
/// - **masque** : `écran = (écran AND masque) OR donnée` ;
/// - **positionnement** : à l'octet près (x multiple de 4), à la ligne près ;
///   aucun découpage aux bords de l'écran. Pas de neige en mode graphique :
///   aucune synchronisation.
pub const CGA_DRAW_MASKED: &str = r#"# ---------------------------------------------------------------------------
# cga_draw_masked : sprite masqué CGA 320×200 (format cga-linear .cgs).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque, donnée par octet d'écran),
#            ES:DI = octet écran (ES = B800h,
#                    DI = 2000h × (y AND 1) + 80 × (y >> 1) + x / 4),
#            CX = largeur en octets (4 pixels), DX = hauteur.
#   Détruit : AX, CX, DX, SI, DI, BP. Direction : CLD supposé.
#   Effet : écran = (écran AND masque) OR donnée, octet par octet.
# ---------------------------------------------------------------------------
cga_draw_masked:
        movw %cx,%bp            # largeur
cdm_row:
        movw %bp,%cx
        pushw %di
cdm_byte:
        lodsw                   # AL = masque, AH = donnée
        andb %al,%es:(%di)
        orb %ah,%es:(%di)
        incw %di
        loop cdm_byte
        popw %di
        xorw $0x2000,%di        # banque de la ligne suivante
        testw $0x2000,%di
        jnz cdm_next            # ligne paire -> impaire : même rangée
        addw $80,%di            # ligne impaire -> paire : rangée suivante
cdm_next:
        decw %dx
        jnz cdm_row
        ret
"#;

/// Routine x86 16 bits d'affichage masqué CGA 160×100 (vasm
/// `vasmx86_std`, syntaxe AT&T), format `cga-linear` (`.cgt`).
///
/// - **CPU** : 8086/8088 en mode réel (DOS) ; **assembleur** : vasm
///   `vasmx86_std` ;
/// - **entrée** : `DS:SI` = données d'une frame (masque, attribut par
///   cellule), `ES:DI` = attribut de la cellule du coin supérieur gauche
///   (`ES = B800h`, `DI = 160 × y + 2 × (x / 2) + 1`), `CX` = largeur en
///   cellules (`⌈largeur / 2⌉`), `DX` = hauteur en rangées (1 à 100) ;
/// - **détruit** : `AX`, `BX`, `CX`, `DX`, `SI`, `DI`, `BP` ; `CLD` supposé ;
/// - **masque** : `attribut = (attribut AND masque) OR donnée` ; une
///   cellule entièrement transparente n'est pas touchée, une cellule
///   entièrement opaque est écrite sans être lue ;
/// - **neige** : la carte IBM CGA d'origine affiche de la neige si le
///   processeur accède à sa mémoire pendant l'affichage d'un texte 80
///   colonnes ; chaque lecture et chaque écriture attend donc le **début**
///   d'une période où le bit 0 du registre d'état `3DAh` vaut 1 (retour de
///   balayage), interruptions masquées de cette détection jusqu'à la fin
///   de l'accès (au plus une ligne d'attente par accès : environ 64 µs) ;
/// - **positionnement** : à la cellule près (x pair), à la rangée près ;
///   aucun découpage aux bords de l'écran.
pub const CGA_TEXT_DRAW_MASKED: &str = r#"# ---------------------------------------------------------------------------
# cga_text_draw_masked : sprite masqué CGA 160×100 (format cga-linear .cgt).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque, attribut par cellule),
#            ES:DI = attribut de la première cellule (ES = B800h,
#                    DI = 160 × y + 2 × (x / 2) + 1),
#            CX = largeur en cellules (2 pixels), DX = hauteur (1 à 100).
#   Détruit : AX, BX, CX, DX, SI, DI, BP. Direction : CLD supposé.
#   Effet : attribut = (attribut AND masque) OR donnée, cellule par cellule.
#   Neige : chaque accès mémoire attend le début d'un retour (bit 0 de 3DAh).
# ---------------------------------------------------------------------------
cga_text_draw_masked:
        movw %cx,%bp            # largeur en cellules
        movb %dl,%ah            # AH = rangées restantes
        movw $0x3da,%dx         # registre d'état
ctd_row:
        movw %bp,%cx
        pushw %di
ctd_cell:
        movw (%si),%bx          # BL = masque, BH = attribut
        addw $2,%si
        cmpb $0xff,%bl
        je ctd_skip             # cellule transparente
        testb %bl,%bl
        jz ctd_write            # cellule opaque : écriture seule
        call ctd_wait
        andb %es:(%di),%bl      # BL = attribut à l'écran AND masque
        sti
        orb %bl,%bh
ctd_write:
        call ctd_wait
        movb %bh,%es:(%di)
        sti
ctd_skip:
        addw $2,%di             # cellule suivante
        loop ctd_cell
        popw %di
        addw $160,%di           # rangée suivante
        decb %ah
        jnz ctd_row
        ret
# Attend le début d'un retour de balayage (bit 0 de 3DAh : 0 puis 1) ;
# rend la main interruptions masquées (STI après l'accès).
ctd_wait:
        inb %dx,%al             # attendre l'affichage actif
        testb $1,%al
        jnz ctd_wait
        cli
ctd_w1: inb %dx,%al             # puis le début du retour
        testb $1,%al
        jz ctd_w1
        ret
"#;

/// Paramètres du programme d'exemple CGA.
pub struct CgaExample<'a> {
    /// Mode : `true` pour le 160×100, `false` pour le 320×200.
    pub text: bool,
    /// Fichier de données (une frame `cga-linear`).
    pub data: &'a str,
    /// Fichier `.pal` du 320×200 (mode BIOS, valeur de `3D9h`) ; ignoré en
    /// 160×100.
    pub palette: &'a str,
    /// Largeur en pixels.
    pub width: u16,
    /// Hauteur en lignes (rangées en 160×100).
    pub height: u16,
    /// Mot de fond répété sur l'écran : deux octets d'écran en 320×200,
    /// attribut (octet haut) en 160×100 (l'octet bas est forcé à `DEh`).
    pub fill: u16,
    /// Positions (x, y) en pixels : x multiple de 4 (320×200) ou pair
    /// (160×100).
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis revenir au mode texte (sinon boucle).
    pub wait_key: bool,
}

/// Programme d'exemple DOS `.COM` (vasm `vasmx86_std -Fbin`, origine
/// `100h`).
///
/// - 320×200 : mode BIOS et registre `3D9h` lus dans le fichier `.pal`,
///   fond, sprite aux positions ([`CGA_DRAW_MASKED`]) ;
/// - 160×100 : mode BIOS 3, vidéo coupée (`3D8h = 01h`), 6845 reprogrammé
///   (`CRTC_160X100` du profil), écran rempli de cellules `DEh` vidéo
///   coupée (donc sans neige), vidéo rétablie sans clignotement
///   (`3D8h = 09h`), bordure noire, sprite aux positions
///   ([`CGA_TEXT_DRAW_MASKED`]) ;
///
/// puis attente d'une touche et retour au mode texte 80×25 (ou boucle).
pub fn cga_example_com(e: &CgaExample<'_>) -> String {
    let mut calls = String::new();
    let routine = if e.text {
        "cga_text_draw_masked"
    } else {
        "cga_draw_masked"
    };
    for &(x, y) in e.positions {
        let (x, y) = (u32::from(x), u32::from(y));
        let (di, width) = if e.text {
            (160 * y + 2 * (x / 2) + 1, u32::from(e.width).div_ceil(2))
        } else {
            (
                0x2000 * (y & 1) + 80 * (y >> 1) + x / 4,
                u32::from(e.width).div_ceil(4),
            )
        };
        calls.push_str(&format!(
            "        movw $sprite,%si\n        movw ${di},%di\n        movw ${width},%cx\n        movw ${},%dx\n        call {routine}\n",
            e.height
        ));
    }
    let end = if e.wait_key {
        "        movb $0,%ah             # attente d'une touche (BIOS)\n        int $0x16\n        movw $0x0003,%ax        # retour au mode texte\n        int $0x10\n        int $0x20\n"
    } else {
        "fin:    jmp fin\n"
    };
    let crtc: String = sprite_hardware::profiles::cga::CRTC_160X100
        .iter()
        .map(|(r, v)| format!("{r},{v:#04x}"))
        .collect::<Vec<_>>()
        .join(", ");
    let setup = if e.text {
        format!(
            r#"        movw $0x0003,%ax        # texte 80×25 couleur
        int $0x10
        movw $0x3d8,%dx         # vidéo coupée pendant la reprogrammation
        movb $0x01,%al
        outb %al,%dx
        movw $0x3d4,%dx         # 6845 : rangées de 2 lignes, 100 rangées
        movw $crtc,%si
        movw ${n},%cx
crtc_l: lodsw                   # AL = registre, AH = valeur
        outw %ax,%dx
        loop crtc_l
        movw $0xb800,%ax
        movw %ax,%es
        xorw %di,%di            # fond : cellules DEh, vidéo coupée
        movw $8000,%cx
        movw ${fill:#06x},%ax
        rep
        stosw
        movw $0x3d8,%dx         # 80 colonnes, vidéo active, sans clignotement
        movb ${mc:#04x},%al
        outb %al,%dx
        incw %dx                # 3D9h : bordure noire
        xorb %al,%al
        outb %al,%dx
"#,
            n = sprite_hardware::profiles::cga::CRTC_160X100.len(),
            fill = (e.fill & 0xFF00) | u16::from(sprite_hardware::profiles::cga::CELL_CHAR),
            mc = sprite_hardware::profiles::cga::MODE_CONTROL_160X100,
        )
    } else {
        format!(
            r#"        movb palette,%al        # mode BIOS 4 ou 5 (fichier .pal)
        xorb %ah,%ah
        int $0x10
        movw $0x3d9,%dx         # fond, intensité, palette (fichier .pal)
        movb palette+1,%al
        outb %al,%dx
        movw $0xb800,%ax
        movw %ax,%es
        xorw %di,%di            # fond (16 Ko, deux banques)
        movw $8192,%cx
        movw ${fill:#06x},%ax
        rep
        stosw
"#,
            fill = e.fill
        )
    };
    let tail = if e.text {
        format!("crtc:   .byte {crtc}\nsprite: .incbin \"{}\"\n", e.data)
    } else {
        format!(
            "palette:\n        .incbin \"{}\"\nsprite: .incbin \"{}\"\n",
            e.palette, e.data
        )
    };
    format!(
        r#"# Programme DOS d'exemple généré par l'éditeur de sprites rétro.
# Assemblage : vasmx86_std -Fbin -o exemple.com <ce fichier>.s
        .code16
        .org 0x100
start:  cld
{setup}{calls}{end}
{routine_src}{tail}"#,
        routine_src = if e.text {
            CGA_TEXT_DRAW_MASKED
        } else {
            CGA_DRAW_MASKED
        },
    )
}

/// Routine x86 16 bits d'affichage masqué EGA, modes 0Dh et 10h (vasm
/// `vasmx86_std`, syntaxe AT&T), format `ega-planar` (`.egs`).
///
/// - **CPU** : 8086/8088 en mode réel (DOS) ; **assembleur** : vasm
///   `vasmx86_std` ;
/// - **entrée** : `DS:SI` = données d'une frame (par octet d'écran : masque
///   puis plans 0 à 3), `ES:DI` = octet du coin supérieur gauche
///   (`ES = A000h`, `DI = L × y + x / 8`), `CX` = largeur en octets
///   (`⌈largeur / 8⌉`), `DX` = hauteur en lignes, `BP` = `L`, octets par
///   ligne et par plan (40 en 0Dh, 80 en 10h) ;
/// - **détruit** : `AX`, `BX`, `CX`, `DX`, `SI`, `DI` ; `BP` conservé ;
///   `CLD` supposé ;
/// - **registres EGA** : pour chaque plan `p`, *Map Mask* (port `3C4h`,
///   index 2) = `1 << p` et *Read Map Select* (`3CEh`, index 4) = `p` ;
///   mode d'écriture 0, *Bit Mask* = FFh et *Set/Reset* inactif supposés
///   (état laissé par le BIOS après un changement de mode) ; en sortie,
///   *Map Mask* = 0Fh et *Read Map Select* = 0 ;
/// - **masque** : `plan = (plan AND masque) OR donnée`, plan par plan ; un
///   octet entièrement transparent n'est ni lu ni écrit ;
/// - **positionnement** : à l'octet près (x multiple de 8), à la ligne
///   près ; aucun découpage aux bords de l'écran.
pub const EGA_DRAW_MASKED: &str = r#"# ---------------------------------------------------------------------------
# ega_draw_masked : sprite masqué EGA 0Dh / 10h (format ega-planar .egs).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque puis plans 0 à 3 par octet),
#            ES:DI = octet écran (ES = A000h, DI = L × y + x / 8),
#            CX = largeur en octets (8 pixels), DX = hauteur,
#            BP = L, octets par ligne et par plan (40 en 0Dh, 80 en 10h).
#   Détruit : AX, BX, CX, DX, SI, DI. Direction : CLD supposé.
#   Registres EGA : Map Mask (3C4h, index 2) et Read Map Select (3CEh,
#   index 4) plan par plan ; mode d'écriture 0 et Bit Mask = FFh supposés.
#   En sortie : Map Mask = 0Fh, Read Map Select = 0.
#   Effet : plan = (plan AND masque) OR donnée, plan par plan.
# ---------------------------------------------------------------------------
ega_draw_masked:
edm_row:
        pushw %dx               # lignes restantes
        pushw %cx               # largeur
        pushw %di
edm_byte:
        lodsb                   # AL = masque (1 = transparent)
        cmpb $0xff,%al
        je edm_skip             # octet transparent
        movb %al,%bl            # BL = masque
        pushw %cx
        movw $0x0100,%cx        # CH = bit du plan, CL = numéro du plan
edm_plane:
        movw $0x3c4,%dx         # Map Mask = plan CL seul
        movb $2,%al
        movb %ch,%ah
        outw %ax,%dx
        movb $0xce,%dl          # Read Map Select = plan CL
        movb $4,%al
        movb %cl,%ah
        outw %ax,%dx
        movb %es:(%di),%al      # plan AND masque OR donnée
        andb %bl,%al
        orb (%si),%al
        incw %si
        movb %al,%es:(%di)
        shlb $1,%ch
        incb %cl
        cmpb $4,%cl
        jne edm_plane
        popw %cx
        jmp edm_next
edm_skip:
        addw $4,%si             # quatre plans ignorés
edm_next:
        incw %di
        loop edm_byte
        popw %di
        popw %cx
        popw %dx
        addw %bp,%di            # ligne suivante
        decw %dx
        jnz edm_row
        movw $0x3c4,%dx         # Map Mask = 0Fh (quatre plans)
        movw $0x0f02,%ax
        outw %ax,%dx
        movb $0xce,%dl          # Read Map Select = 0
        movw $0x0004,%ax
        outw %ax,%dx
        ret
"#;

/// Paramètres du programme d'exemple EGA.
pub struct EgaExample<'a> {
    /// Mode : `true` pour le 10h (640×350), `false` pour le 0Dh (320×200).
    pub mode10h: bool,
    /// Fichier de données (une frame `ega-planar`).
    pub data: &'a str,
    /// Fichier `.pal` (16 registres de palette) chargé par `INT 10h`,
    /// `AX = 1002h` ; `None` : palette du BIOS.
    pub palette: Option<&'a str>,
    /// Largeur en pixels.
    pub width: u16,
    /// Hauteur en lignes.
    pub height: u16,
    /// Octet de fond de chacun des plans 0 à 3.
    pub fill: [u8; 4],
    /// Positions (x, y) en pixels, x multiple de 8.
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis revenir au mode texte (sinon boucle).
    pub wait_key: bool,
}

/// Programme d'exemple DOS `.COM` (vasm `vasmx86_std -Fbin`, origine
/// `100h`) : mode BIOS 0Dh ou 10h, palette éventuelle (`INT 10h`,
/// `AX = 1002h`, seize registres suivis d'une bordure noire), fond plan par
/// plan (*Map Mask*), sprite aux positions ([`EGA_DRAW_MASKED`]), puis
/// attente d'une touche et retour au mode texte 80×25 (ou boucle).
///
/// Le programme et la frame doivent tenir dans le segment du `.COM`
/// (64 Ko) : à l'appelant de ne pas dépasser environ 60 000 octets de
/// données.
pub fn ega_example_com(e: &EgaExample<'_>) -> String {
    let (mode, row_bytes, lines) = if e.mode10h {
        (0x10, 80u32, 350u32)
    } else {
        (0x0D, 40, 200)
    };
    let mut calls = String::new();
    for &(x, y) in e.positions {
        let di = row_bytes * u32::from(y) + u32::from(x) / 8;
        calls.push_str(&format!(
            "        movw $sprite,%si\n        movw ${di},%di\n        movw ${},%cx\n        movw ${},%dx\n        call ega_draw_masked\n",
            u32::from(e.width).div_ceil(8),
            e.height
        ));
    }
    let palette_call = if e.palette.is_some() {
        "        movw $0x1002,%ax        # 16 registres de palette + bordure (ES = CS)\n        movw $palette,%dx\n        int $0x10\n"
    } else {
        ""
    };
    let mut fill = String::new();
    for (p, byte) in e.fill.iter().enumerate() {
        fill.push_str(&format!(
            "        movw ${:#06x},%ax        # Map Mask : plan {p}\n        outw %ax,%dx\n        xorw %di,%di\n        movw ${},%cx\n        movb ${byte:#04x},%al\n        rep\n        stosb\n",
            (1u16 << (8 + p)) | 2,
            row_bytes * lines
        ));
    }
    let end = if e.wait_key {
        "        movb $0,%ah             # attente d'une touche (BIOS)\n        int $0x16\n        movw $0x0003,%ax        # retour au mode texte\n        int $0x10\n        int $0x20\n"
    } else {
        "fin:    jmp fin\n"
    };
    let palette_data = match e.palette {
        Some(file) => format!(
            "palette:\n        .incbin \"{file}\"\n        .byte 0                 # bordure\n"
        ),
        None => String::new(),
    };
    format!(
        r#"# Programme DOS d'exemple généré par l'éditeur de sprites rétro.
# Assemblage : vasmx86_std -Fbin -o exemple.com <ce fichier>.s
        .code16
        .org 0x100
start:  cld
        movw ${mode:#06x},%ax        # mode EGA {mode:02X}h
        int $0x10
{palette_call}        movw $0xa000,%ax
        movw %ax,%es
        movw $0x3c4,%dx         # fond, plan par plan
{fill}        movw $0x0f02,%ax        # Map Mask = 0Fh
        outw %ax,%dx
        movw ${row_bytes},%bp            # octets par ligne et par plan
{calls}{end}
{routine}{palette_data}sprite: .incbin "{data}"
"#,
        routine = EGA_DRAW_MASKED,
        data = e.data,
    )
}

/// Routine x86 16 bits d'affichage masqué Tandy 1000 SL/TL/RL, Video II
/// 640×200 en 16 couleurs (vasm `vasmx86_std`, syntaxe AT&T), format
/// `tandy-linear` (`.tdy`).
///
/// - **CPU** : 8086/8088 en mode réel (DOS) ; **assembleur** : vasm
///   `vasmx86_std` ;
/// - **entrée** : `DS:SI` = données d'une frame (masque, donnée par octet
///   d'écran), `ES:DI` = octet du coin supérieur gauche (`ES = A000h`,
///   `DI = 320 × y + x / 2`), `CX` = largeur en octets (`⌈largeur / 2⌉`),
///   `DX` = hauteur en lignes ;
/// - **détruit** : `AX`, `CX`, `DX`, `SI`, `DI`, `BP` ; `CLD` supposé ;
/// - **masque** : `écran = (écran AND masque) OR donnée`, pixel de gauche
///   dans le quartet haut ;
/// - **positionnement** : à l'octet près (x pair), à la ligne près ; aucun
///   découpage aux bords de l'écran. Le mode doit avoir été mis en route
///   (registre 5 du Video Array à 1 : fenêtre linéaire en `A000h`).
pub const TANDY_DRAW_MASKED: &str = r#"# ---------------------------------------------------------------------------
# tandy_draw_masked : sprite masqué Tandy 1000 640×200×16 (format tandy-linear .tdy).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque, donnée par octet d'écran),
#            ES:DI = octet écran (ES = A000h, DI = 320 × y + x / 2),
#            CX = largeur en octets (2 pixels), DX = hauteur.
#   Détruit : AX, CX, DX, SI, DI, BP. Direction : CLD supposé.
#   Effet : écran = (écran AND masque) OR donnée, octet par octet.
# ---------------------------------------------------------------------------
tandy_draw_masked:
        movw %cx,%bp            # largeur
tdm_row:
        movw %bp,%cx
        pushw %di
tdm_byte:
        lodsw                   # AL = masque, AH = donnée
        andb %al,%es:(%di)
        orb %ah,%es:(%di)
        incw %di
        loop tdm_byte
        popw %di
        addw $320,%di           # ligne suivante
        decw %dx
        jnz tdm_row
        ret
"#;

/// Routine `tandy_draw_masked` du mode décrit par `layout` : celle du
/// 640×200 ([`TANDY_DRAW_MASKED`], mémoire linéaire) ou celle des modes
/// entrelacés 160×200 et 320×200 (même format `.tdy`, même contrat ; la
/// ligne suivante est dans la banque suivante, `DI += 2000h`, et après la
/// dernière banque on revient à la banque 0 une rangée plus bas).
pub fn tandy_routine(layout: &crate::native::tandy::Layout) -> String {
    if layout.banks == 1 {
        return TANDY_DRAW_MASKED.to_string();
    }
    let end = 0x2000 * layout.banks;
    format!(
        r#"# ---------------------------------------------------------------------------
# tandy_draw_masked : sprite masqué Tandy 1000 {w}×200×16, mode BIOS {m:02X}h (format tandy-linear .tdy).
#   CPU 8086 (mode réel), vasm vasmx86_std (syntaxe AT&T), DOS.
#   Entrée : DS:SI = données d'une frame (masque, donnée par octet d'écran),
#            ES:DI = octet écran (ES = B800h,
#            DI = 2000h × (y mod {b}) + {l} × (y div {b}) + x / 2),
#            CX = largeur en octets (2 pixels), DX = hauteur.
#   Détruit : AX, CX, DX, SI, DI, BP. Direction : CLD supposé.
#   Effet : écran = (écran AND masque) OR donnée, octet par octet.
# ---------------------------------------------------------------------------
tandy_draw_masked:
        movw %cx,%bp            # largeur
tdm_row:
        movw %bp,%cx
        pushw %di
tdm_byte:
        lodsw                   # AL = masque, AH = donnée
        andb %al,%es:(%di)
        orb %ah,%es:(%di)
        incw %di
        loop tdm_byte
        popw %di
        addw $0x2000,%di        # ligne suivante : banque suivante
        cmpw ${end:#06x},%di
        jb tdm_next
        subw ${back:#06x},%di   # après la dernière banque : banque 0, rangée suivante
tdm_next:
        decw %dx
        jnz tdm_row
        ret
"#,
        w = layout.width,
        m = layout.bios_mode,
        b = layout.banks,
        l = layout.row_bytes,
        back = end - layout.row_bytes,
    )
}

/// Paramètres du programme d'exemple Tandy 1000.
pub struct TandyExample<'a> {
    /// Disposition du mode ([`crate::native::tandy::LAYOUT_160`],
    /// [`LAYOUT_320`](crate::native::tandy::LAYOUT_320) ou
    /// [`LAYOUT_640`](crate::native::tandy::LAYOUT_640)).
    pub layout: &'a crate::native::tandy::Layout,
    /// Fichier de données (une frame `tandy-linear`).
    pub data: &'a str,
    /// Fichier `.pal` : codes RGBI des registres de palette `10h` à `1Fh`.
    pub palette: &'a str,
    /// Largeur en pixels.
    pub width: u16,
    /// Hauteur en lignes.
    pub height: u16,
    /// Mot de fond répété sur l'écran (deux octets, quatre pixels).
    pub fill: u16,
    /// Positions (x, y) en pixels, x pair.
    pub positions: &'a [(u16, u16)],
    /// Attendre une touche puis revenir au mode texte (sinon boucle).
    pub wait_key: bool,
}

/// Programme d'exemple DOS `.COM` (vasm `vasmx86_std -Fbin`, origine
/// `100h`) du mode Video II, sans pilote résident (`TANDY11` inutile) :
///
/// 1. **contrôles**, avant toute écriture dans un registre vidéo : octet
///    `FFFF:000E` = FFh et `FC00:0000` = 21h (signature des Tandy 1000 ;
///    elle ne distingue pas un SL/TL/RL d'un EX/HX, qui n'a pas de Video
///    II), mémoire du BIOS (`0040:0013`) = 624 Ko, fin du bloc du programme
///    (`PSP:0002`) au moins `9C00h` et segment du programme au plus
///    `8000h` (programme et pile sous `90000h`) : la page Video II
///    (`90000h`–`9FFFFh`, dont 48 Ko de mémoire DOS) appartient alors au
///    programme ; sinon message et retour à DOS sans rien toucher ;
/// 2. **mode** : `INT 10h`, `AX = 000Ah`, registres de palette `10h`–`1Fh`
///    (fichier `.pal`), bordure à 0, registre 3 = [`MODE_CONTROL_2`]
///    (16 couleurs), 6845 ([`CRTC_640X200`]), registre 5 = 1 (index en
///    `3DAh`, valeur en `3DEh`) ;
/// 3. fond (64 000 octets en `A000h`), sprite aux positions
///    ([`TANDY_DRAW_MASKED`]) ;
/// 4. attente d'une touche, registre 5 = 0 puis mode texte 80×25 (ou
///    boucle).
///
/// Le programme et la frame doivent tenir dans le segment du `.COM`
/// (64 Ko, pile comprise) : à l'appelant de ne pas dépasser environ
/// 60 000 octets de données.
///
/// [`MODE_CONTROL_2`]: sprite_hardware::profiles::tandy::MODE_CONTROL_2
/// [`CRTC_640X200`]: sprite_hardware::profiles::tandy::CRTC_640X200
pub fn tandy_example_com(e: &TandyExample<'_>) -> String {
    if e.layout.banks > 1 {
        return tandy_banked_example_com(e);
    }
    use sprite_hardware::profiles::tandy::{
        BIOS_MEMORY_KB, CRTC_640X200, EXTENDED_RAM, MODE_CONTROL_2,
    };
    let mut calls = String::new();
    for &(x, y) in e.positions {
        let di = 320 * u32::from(y) + u32::from(x) / 2;
        calls.push_str(&format!(
            "        movw $sprite,%si\n        movw ${di},%di\n        movw ${},%cx\n        movw ${},%dx\n        call tandy_draw_masked\n",
            u32::from(e.width).div_ceil(2),
            e.height
        ));
    }
    let end = if e.wait_key {
        "        movb $0,%ah             # attente d'une touche (BIOS)\n        int $0x16\n        movw $0x3da,%dx         # registre 5 = 0 : fin de la fenêtre linéaire\n        movb $5,%al\n        outb %al,%dx\n        movb $0xde,%dl\n        xorb %al,%al\n        outb %al,%dx\n        movw $0x0003,%ax        # retour au mode texte\n        int $0x10\n        int $0x20\n"
    } else {
        "fin:    jmp fin\n"
    };
    let crtc: String = CRTC_640X200
        .iter()
        .map(|(r, v)| format!("{r},{v:#04x}"))
        .collect::<Vec<_>>()
        .join(", ");
    // Messages DOS (INT 21h, AH = 09h) : ASCII seul, terminés par `$`.
    let not_tandy = sprite_i18n::tr!("Tandy 1000 SL, TL ou RL requis.");
    let no_memory = sprite_i18n::tr!("640 Ko requis (BIOS a 624 Ko) et memoire 9000h-9BFFh libre.");
    format!(
        r#"# Programme DOS d'exemple généré par l'éditeur de sprites rétro.
# Assemblage : vasmx86_std -Fbin -o exemple.com <ce fichier>.s
# Tandy 1000 SL/TL/RL, Video II 640×200 en 16 couleurs, sans pilote résident.
        .code16
        .org 0x100
start:  cld
        movw $0xffff,%ax        # identification PC : octet FFFF:000E = FFh
        movw %ax,%es
        cmpb $0xff,%es:0x0e
        jne non_tandy
        movw $0xfc00,%ax        # signature des Tandy 1000 : FC00:0000 = 21h
        movw %ax,%es
        cmpb $0x21,%es:0
        jne non_tandy
        movw $0x0040,%ax        # mémoire annoncée par le BIOS
        movw %ax,%es
        cmpw ${BIOS_MEMORY_KB},%es:0x13
        jne sans_memoire
        cmpw $0x9c00,0x02       # fin du bloc du programme (PSP:0002)
        jb sans_memoire
        movw %cs,%ax            # programme et pile sous 90000h
        cmpw $0x8000,%ax
        ja sans_memoire
        movw $0x000a,%ax        # mode BIOS 0Ah (640×200, 4 couleurs)
        int $0x10
        movw $0x3da,%dx         # Video Array : index en 3DAh, valeur en 3DEh
        movw $palette,%si
        movb $0x10,%ah          # registres de palette 10h à 1Fh
pal_l:  movb %ah,%al
        outb %al,%dx
        movb $0xde,%dl
        lodsb
        outb %al,%dx
        movb $0xda,%dl
        incb %ah
        cmpb $0x20,%ah
        jne pal_l
        movw $va_regs,%si       # bordure, 16 couleurs
        movw $2,%cx
va_l:   lodsw                   # AL = registre, AH = valeur
        outb %al,%dx
        movb $0xde,%dl
        movb %ah,%al
        outb %al,%dx
        movb $0xda,%dl
        loop va_l
        movb $0xd4,%dl          # 6845 : une ligne par rangée, 200 rangées
        movw $crtc,%si
        movw ${n},%cx
crtc_l: lodsw                   # AL = registre, AH = valeur
        outw %ax,%dx
        loop crtc_l
        movb $0xda,%dl          # registre 5 : mémoire linéaire en A000h
        movb $5,%al
        outb %al,%dx
        movb $0xde,%dl
        movb ${ext:#04x},%al
        outb %al,%dx
        movw $0xa000,%ax
        movw %ax,%es
        xorw %di,%di            # fond (64 000 octets)
        movw $32000,%cx
        movw ${fill:#06x},%ax
        rep
        stosw
{calls}{end}
non_tandy:
        movw $msg_tandy,%dx
        jmp refus
sans_memoire:
        movw $msg_memoire,%dx
refus:  movb $9,%ah             # message, retour à DOS sans changer de mode
        int $0x21
        int $0x20
msg_tandy:
        .ascii "{not_tandy}\r\n$"
msg_memoire:
        .ascii "{no_memory}\r\n$"
va_regs:
        .byte 2,0, 3,{mc2:#04x}
crtc:   .byte {crtc}
{routine}palette:
        .incbin "{palette}"
sprite: .incbin "{data}"
"#,
        n = CRTC_640X200.len(),
        ext = EXTENDED_RAM,
        fill = e.fill,
        mc2 = MODE_CONTROL_2,
        routine = TANDY_DRAW_MASKED,
        palette = e.palette,
        data = e.data,
    )
}

/// Programme d'exemple des modes 08h et 09h (160×200 et 320×200, toute
/// la famille) : contrôle de la signature Tandy et, en 09h, de la mémoire
/// (les 16 Ko sous le sommet annoncé par le BIOS doivent appartenir au
/// programme et ne contenir ni son code ni sa pile), mode BIOS, palette
/// `10h`–`1Fh` par le Video Array, fond, frame, attente d'une touche et
/// mode texte.
fn tandy_banked_example_com(e: &TandyExample<'_>) -> String {
    let l = e.layout;
    let mut calls = String::new();
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        movw $sprite,%si\n        movw ${},%di\n        movw ${},%cx\n        movw ${},%dx\n        call tandy_draw_masked\n",
            l.offset(u32::from(x), u32::from(y)),
            u32::from(e.width).div_ceil(2),
            e.height
        ));
    }
    let end = if e.wait_key {
        "        movb $0,%ah             # attente d'une touche (BIOS)\n        int $0x16\n        movw $0x0003,%ax        # retour au mode texte\n        int $0x10\n        int $0x20\n"
    } else {
        "fin:    jmp fin\n"
    };
    // Le 320×200 occupe 32 Ko : 16 Ko de plus que la réserve du BIOS.
    let memory = if l.banks == 4 {
        "        movw $0x0040,%ax        # mémoire annoncée par le BIOS (Ko)\n        movw %ax,%es\n        movw %es:0x13,%ax\n        movb $6,%cl             # Ko -> paragraphes : sommet annoncé\n        shlw %cl,%ax\n        cmpw %ax,0x02           # bloc du programme (PSP:0002) jusqu'au sommet\n        jb sans_memoire\n        subw $0x1400,%ax        # 16 Ko vidéo de plus sous le sommet, puis 64 Ko\n        movw %cs,%bx            # programme et pile en dessous\n        cmpw %ax,%bx\n        ja sans_memoire\n"
    } else {
        ""
    };
    let not_tandy = sprite_i18n::tr!("Tandy 1000 requis.");
    let no_memory =
        sprite_i18n::tr!("Mode 09h : 16 Ko libres requis sous le sommet de la memoire.");
    let refusal_memory = if l.banks == 4 {
        format!(
            "sans_memoire:\n        movw $msg_memoire,%dx\n        jmp refus\nmsg_memoire:\n        .ascii \"{no_memory}\\r\\n$\"\n"
        )
    } else {
        String::new()
    };
    format!(
        r#"# Programme DOS d'exemple généré par l'éditeur de sprites rétro.
# Assemblage : vasmx86_std -Fbin -o exemple.com <ce fichier>.s
# Tandy 1000 (toute la famille), {w}×200 en 16 couleurs, mode BIOS {m:02X}h.
        .code16
        .org 0x100
start:  cld
        movw $0xffff,%ax        # identification PC : octet FFFF:000E = FFh
        movw %ax,%es
        cmpb $0xff,%es:0x0e
        jne non_tandy
        movw $0xfc00,%ax        # signature des Tandy 1000 : FC00:0000 = 21h
        movw %ax,%es
        cmpb $0x21,%es:0
        jne non_tandy
{memory}        movw ${m:#06x},%ax        # mode BIOS {m:02X}h ({w}×200, 16 couleurs)
        int $0x10
        movw $0x3da,%dx         # Video Array : index en 3DAh, valeur en 3DEh
        movw $palette,%si
        movb $0x10,%ah          # registres de palette 10h à 1Fh
pal_l:  movb %ah,%al
        outb %al,%dx
        movb $0xde,%dl
        lodsb
        outb %al,%dx
        movb $0xda,%dl
        incb %ah
        cmpb $0x20,%ah
        jne pal_l
        movw $0xb800,%ax        # fenêtre de 32 Ko en B800h (page du BIOS)
        movw %ax,%es
        xorw %di,%di            # fond : {kb} Ko (banques entières)
        movw ${words},%cx
        movw ${fill:#06x},%ax
        rep
        stosw
{calls}{end}
non_tandy:
        movw $msg_tandy,%dx
refus:  movb $9,%ah             # message, retour à DOS sans changer de mode
        int $0x21
        int $0x20
msg_tandy:
        .ascii "{not_tandy}\r\n$"
{refusal_memory}{routine}palette:
        .incbin "{palette}"
sprite: .incbin "{data}"
"#,
        w = l.width,
        m = l.bios_mode,
        kb = l.screen_bytes() / 1024,
        words = l.screen_bytes() / 2,
        fill = e.fill,
        routine = tandy_routine(l),
        palette = e.palette,
        data = e.data,
    )
}

/// Routine ARM2 d'affichage masqué Archimedes (vasm `vasmarm_std -m2`).
pub const ARC_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; arc_draw_masked : sprite masqué Archimedes (format archimedes-sprite).
;   CPU ARM2 (ARMv2), vasm vasmarm_std -m2, RISC OS (mémoire écran linéaire).
;   Entrée : r0 = données d'une frame (masque, donnée par octet d'écran),
;            r1 = adresse écran du coin supérieur gauche
;                 (ScreenStart + y × LineLength + octet), r2 = largeur en
;            octets, r3 = hauteur, r4 = LineLength (octets par ligne).
;   Registres préservés. écran = (écran AND masque) OR donnée.
; ---------------------------------------------------------------------------
arc_draw_masked:
        stmfd   sp!, {r0-r9, lr}
arc_dm_ligne:
        mov     r5, r1
        mov     r6, r2
arc_dm_octet:
        ldrb    r7, [r0], #1            ; masque
        ldrb    r8, [r0], #1            ; donnée
        ldrb    r9, [r5]
        and     r9, r9, r7
        orr     r9, r9, r8
        strb    r9, [r5], #1
        subs    r6, r6, #1
        bne     arc_dm_octet
        add     r1, r1, r4              ; ligne suivante
        subs    r3, r3, #1
        bne     arc_dm_ligne
        ldmfd   sp!, {r0-r9, pc}
"#;

/// Paramètres du programme d'exemple Archimedes.
pub struct ArcExample<'a> {
    /// Mode d'écran RISC OS (9, 12 ou 13).
    pub mode: u8,
    /// Fichier de données (une frame).
    pub data: &'a str,
    /// Palette VDU 19 (16 × R, V, B) pour les modes 16 couleurs.
    pub palette: Option<&'a [u8]>,
    /// Largeur en octets, hauteur.
    pub width_bytes: u16,
    /// Hauteur.
    pub height: u16,
    /// Octets par ligne du mode (160 en mode 9, 320 en modes 12 et 13).
    pub line_length: u32,
    /// Mot de fond répété sur l'écran.
    pub fill: u32,
    /// Positions (ligne, octet).
    pub positions: &'a [(u32, u32)],
}

/// Programme d'exemple Archimedes (binaire assemblé pour `&8000` : fichier
/// *Absolute*, type `&FF8`, ou `*Load` puis `*Go 8000`) : `VDU 22,mode`,
/// curseur et pointeur invisibles, palette (`VDU 19,l,16,r,g,b`), adresse de
/// l'écran (`OS_ReadVduVariables` 148), fond, sprite aux positions, boucle.
pub fn arc_example(e: &ArcExample<'_>) -> String {
    let palette = match e.palette {
        Some(p) => {
            let bytes: Vec<String> = p.iter().map(|b| format!("0x{b:02X}")).collect();
            (
                "        ldr     r4, p_pal               ; VDU 19,l,16,r,g,b (l = 0..15)\n        mov     r5, #0\npalp:   swi     OS_WriteI+19\n        mov     r0, r5\n        swi     OS_WriteC\n        swi     OS_WriteI+16\n        ldrb    r0, [r4], #1\n        swi     OS_WriteC\n        ldrb    r0, [r4], #1\n        swi     OS_WriteC\n        ldrb    r0, [r4], #1\n        swi     OS_WriteC\n        add     r5, r5, #1\n        cmp     r5, #16\n        bne     palp\n".to_owned(),
                format!("pal:    .byte   {}\n        .balign 4\n", bytes.join(", ")),
            )
        }
        None => (String::new(), String::new()),
    };
    let offsets: Vec<String> = e
        .positions
        .iter()
        .map(|&(y, xb)| (y * e.line_length + xb).to_string())
        .collect();
    format!(
        r#"; Programme Archimedes d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasmarm_std -m2 -Fbin -o exemple <ce fichier>.s
; Lancement : fichier de type Absolute (&FF8) ou *Load exemple 8000 puis *Go 8000.
        .equ    OS_WriteC, 0x00
        .equ    OS_Byte, 0x06
        .equ    OS_ReadVduVariables, 0x31
        .equ    OS_WriteI, 0x100
        .org    0x8000
start:
        ldr     sp, p_pile              ; pile propre au programme
        swi     OS_WriteI+22            ; VDU 22,{mode}
        swi     OS_WriteI+{mode}
        swi     OS_WriteI+23            ; VDU 23,1,0;0;0;0; : curseur invisible
        swi     OS_WriteI+1
        mov     r1, #8
curs:   swi     OS_WriteI+0
        subs    r1, r1, #1
        bne     curs
        mov     r0, #106                ; OS_Byte 106,0 : pointeur invisible
        mov     r1, #0
        swi     OS_Byte
{pal_code}        adr     r0, vars                ; ScreenStart (148), LineLength (6)
        adr     r1, result
        swi     OS_ReadVduVariables
        ldr     r10, result
        ldr     r11, result+4
        mov     r2, r10                 ; fond : LineLength × 256 octets
        ldr     r3, fond
        mov     r4, r11, lsl #8
fill:   str     r3, [r2], #4
        subs    r4, r4, #4
        bne     fill
        ldr     r8, p_positions
        mov     r9, #{count}
dessin: ldr     r1, [r8], #4
        add     r1, r1, r10
        ldr     r0, p_sprite
        mov     r2, #{w}
        mov     r3, #{h}
        mov     r4, r11
        bl      arc_draw_masked
        subs    r9, r9, #1
        bne     dessin
fin:    b       fin
p_pile: .long   pile_haut               ; adresses lointaines (ADR limité)
p_sprite:
        .long   sprite
p_positions:
        .long   positions
p_pal:  .long   {pal_label}
{routine}
vars:   .long   148, 6, -1
result: .long   0, 0
fond:   .long   0x{fill:08X}
positions:
        .long   {offsets}
{pal_data}sprite: .incbin  "{data}"
        .balign 4
        .space  1024
pile_haut:
"#,
        mode = e.mode,
        pal_code = palette.0,
        pal_label = if e.palette.is_some() { "pal" } else { "0" },
        pal_data = palette.1,
        count = e.positions.len(),
        w = e.width_bytes,
        h = e.height,
        routine = ARC_DRAW_MASKED,
        fill = e.fill,
        offsets = offsets.join(", "),
        data = e.data,
    )
}

/// Routine Z80 MSX2+ SCREEN 12 (sjasmplus) : écriture des groupes YJK.
pub const YJK_DRAW: &str = r#"; ---------------------------------------------------------------------------
; yjk_draw : sprite SCREEN 12 (format msx2plus-yjk), MSX2+ (V9958).
;   CPU Z80, sjasmplus. Entrée : IX = données d'une frame (masque, octet VRAM
;   par pixel), B = hauteur, C = largeur en groupes de 4 pixels, D = ligne
;   (0-211), E = colonne de groupe (0-63). Détruit AF, BC, DE, IX.
;   Interruptions masquées (accès aux ports du VDP). Groupe transparent
;   (masque &FF) : sauté ; groupe opaque : adresse VRAM D×256 + 4E fixée
;   (R#14, port &99), puis 4 octets sur le port &98.
; ---------------------------------------------------------------------------
yjk_draw:
.ligne:
        push bc
        push de
        ld b, c
.groupe:
        ld a, (ix+0)
        cp 0xFF
        jr z, .suivant          ; groupe transparent : écran conservé
        ld a, d                 ; R#14 = A16-A14 = D >> 6
        rlca
        rlca
        and 3
        out (0x99), a
        ld a, 0x8E
        out (0x99), a
        ld a, e                 ; A7-A0 = 4 × E
        add a, a
        add a, a
        out (0x99), a
        ld a, d                 ; A13-A8 + écriture
        and 0x3F
        or 0x40
        out (0x99), a
        ld a, (ix+1)
        out (0x98), a
        ld a, (ix+3)
        out (0x98), a
        ld a, (ix+5)
        out (0x98), a
        ld a, (ix+7)
        out (0x98), a
.suivant:
        ld a, 8
.saut:  inc ix
        dec a
        jr nz, .saut
        inc e
        djnz .groupe
        pop de
        pop bc
        inc d
        djnz .ligne
        ret
"#;

/// Paramètres du programme d'exemple MSX2+.
pub struct YjkExample<'a> {
    /// Fichier de données (une frame).
    pub data: &'a str,
    /// Fichier produit (`.rom`).
    pub rom: &'a str,
    /// Largeur en groupes, hauteur.
    pub groups: u8,
    /// Hauteur.
    pub height: u8,
    /// Groupe de fond (4 octets VRAM) répété sur l'écran.
    pub fill: [u8; 4],
    /// Ligne 0 d'étalonnage (Y = 0…31, J = K = 0) pour la vérification.
    pub calibration: bool,
    /// Sur MSX turbo R (version du BIOS `&002D` ≥ 3), passer en mode R800
    /// ROM par `CHGCPU` (`&0180`, A = `&81`) avant d'accéder au VDP : le
    /// BIOS lance les cartouches en mode Z80. Sans effet sur MSX2+.
    pub r800: bool,
    /// Positions (ligne, colonne de groupe).
    pub positions: &'a [(u8, u8)],
}

/// Cartouche d'exemple MSX2+ (`.rom` de 16 Ko en `&4000`) : SCREEN 12 par
/// les registres du VDP (R#0 = `&0E` G7, R#1 = `&40`, R#2 = `&1F`, R#8 =
/// `&08`, R#9 = `&80` 212 lignes, R#25 = `&08` YJK), fond, sprite aux
/// positions, boucle. Avec [`YjkExample::r800`], la cartouche passe d'abord
/// le turbo R en mode R800 ROM (les accès au VDP sont alors ralentis par
/// le S1990, sans code d'attente dans la routine).
pub fn yjk_example_rom(e: &YjkExample<'_>) -> String {
    let cpu = if e.r800 {
        "start:  ld a, (0x002D)          ; version du BIOS : 3 = turbo R\n        cp 3\n        jr c, .z80\n        ld a, 0x81              ; CHGCPU : R800 ROM, voyant inchangé\n        call 0x0180\n.z80:   di\n"
    } else {
        "start:  di\n"
    };
    let mut calls = String::new();
    for &(y, g) in e.positions {
        calls.push_str(&format!(
            "        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        ld d, {y}\n        ld e, {g}\n        call yjk_draw\n",
            e.height, e.groups
        ));
    }
    let calib = if e.calibration {
        // Ligne 0 : 8 groupes Y = 4g … 4g + 3, J = K = 0.
        let bytes: Vec<String> = (0..32u8).map(|y| format!("0x{:02X}", y << 3)).collect();
        "        xor a                   ; ligne 0 : étalonnage des niveaux\n        out (0x99), a\n        ld a, 0x8E\n        out (0x99), a\n        xor a\n        out (0x99), a\n        ld a, 0x40\n        out (0x99), a\n        ld hl, etalon\n        ld b, 32\n.etal:  ld a, (hl)\n        out (0x98), a\n        inc hl\n        djnz .etal\n".to_string()
            + &format!(
            "        jr apres_etal\netalon: db {}\napres_etal:\n",
            bytes.join(", ")
        )
    } else {
        String::new()
    };
    format!(
        r#"; Programme MSX2+ (SCREEN 12, YJK) d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
        OUTPUT "{rom}"
        ORG 0x4000
        db "AB"
        dw start
        dw 0, 0, 0, 0, 0, 0
{cpu}        ld hl, regs             ; registres du VDP (valeur, &80 + numéro)
.reg:   ld a, (hl)
        cp 0xFF
        jr z, .fond
        out (0x99), a
        inc hl
        ld a, (hl)
        out (0x99), a
        inc hl
        jr .reg
.fond:  xor a                   ; VRAM 0 en écriture
        out (0x99), a
        ld a, 0x8E
        out (0x99), a
        xor a
        out (0x99), a
        ld a, 0x40
        out (0x99), a
        ld d, 212
.f_ligne:
        ld e, 64
.f_grp: ld a, 0x{f0:02X}
        out (0x98), a
        ld a, 0x{f1:02X}
        out (0x98), a
        ld a, 0x{f2:02X}
        out (0x98), a
        ld a, 0x{f3:02X}
        out (0x98), a
        dec e
        jr nz, .f_grp
        dec d
        jr nz, .f_ligne
{calib}{calls}fin:    jr fin
regs:   db 0x0E, 0x80, 0x40, 0x81, 0x1F, 0x82, 0x08, 0x88, 0x80, 0x89, 0x08, 0x99, 0x00, 0x87, 0xFF
{routine}sprite:
        INCBIN "{data}"
        ds 0x8000 - $, 0xFF
"#,
        rom = e.rom,
        f0 = e.fill[0],
        f1 = e.fill[1],
        f2 = e.fill[2],
        f3 = e.fill[3],
        routine = YJK_DRAW,
        data = e.data,
    )
}

/// Routines Z80 MSX2 (sjasmplus) pour les modes bitmap SCREEN 5 à 8 du
/// V9938 (format `msx2-bitmap`) :
///
/// - **`msx2_vram_addr`** : `HL` = adresse VRAM (page 0, `< &10000`), `A` =
///   `&00` (lecture) ou `&40` (écriture) ; écrit R#14 (`A16–A14`, A16 = 0 en page 0), puis les
///   deux octets d'adresse sur le port `&99`. Détruit `AF`.
/// - **`msx2_bmp_draw`** : `IX` = données d'une frame (masque, donnée, …),
///   `B` = hauteur, `C` = largeur en octets (0 = 256), `HL` = adresse VRAM du
///   coin supérieur gauche (`y × octets_par_ligne + x / pixels_par_octet`),
///   `DE` = octets par ligne (128 en SCREEN 5 et 6, 256 en SCREEN 7 et 8).
///   Pour chaque ligne : lecture de `C` octets de VRAM dans le tampon
///   `msx2_bmp_buffer` (`C` octets de RAM que l'appelant définit par `EQU`),
///   puis réécriture de `(tampon AND masque) OR donnée`. Détruit `AF`, `BC`,
///   `HL`, `IX` ; conserve `DE`. Pile : 8 octets au plus.
/// - **Prérequis** : interruptions masquées (accès aux ports du VDP), mode
///   écran déjà programmé, page 0 affichée.
/// - **Positionnement** : à l'octet près horizontalement (2 pixels en
///   SCREEN 5 et 7, 4 en SCREEN 6, 1 en SCREEN 8), à la ligne près
///   verticalement. Aucun découpage aux bords de l'écran.
pub const MSX2_BMP_DRAW: &str = r#"; ---------------------------------------------------------------------------
; msx2_bmp_draw : sprite masqué au format msx2-bitmap, MSX2 (V9938), SCREEN 5-8.
;   CPU Z80, assembleur sjasmplus.
;   Entrée : IX = données (masque, donnée, ...)   B = hauteur (lignes)
;            C  = largeur en octets (0 = 256)      DE = octets par ligne
;            HL = adresse VRAM du coin supérieur gauche (page 0)
;   Tampon : msx2_bmp_buffer, C octets de RAM (EQU défini par l'appelant).
;   VRAM : (VRAM AND masque) OR donnée.  Interruptions masquées.
;   Détruit : AF, BC, HL, IX ; conserve DE.
; ---------------------------------------------------------------------------
msx2_bmp_draw:
.ligne:
        push bc
        push hl
        xor a                   ; adresse de lecture
        call msx2_vram_addr
        push de
        ld de, msx2_bmp_buffer
        ld b, c
.lire:  in a, (0x98)            ; octet de VRAM (auto-incrément)
        ld (de), a
        inc de
        djnz .lire
        pop de
        pop hl
        push hl
        ld a, 0x40              ; même adresse, en écriture
        call msx2_vram_addr
        push de
        ld de, msx2_bmp_buffer
        ld b, c
.ecrire:
        ld a, (de)
        and (ix+0)              ; masque : 1 = conserver la VRAM
        or (ix+1)               ; donnée codée comme la VRAM du mode
        out (0x98), a
        inc de
        inc ix
        inc ix
        djnz .ecrire
        pop de
        pop hl
        add hl, de              ; ligne suivante
        pop bc
        djnz .ligne
        ret

; msx2_vram_addr : HL = adresse VRAM (page 0), A = &00 lecture / &40 écriture.
;   R#14 = A16-A14, puis A7-A0 et A13-A8 (+ bit d'écriture) sur le port &99.
;   Détruit AF.
msx2_vram_addr:
        push bc
        ld b, a
        ld a, h                 ; R#14 = H >> 6
        rlca
        rlca
        and 3
        out (0x99), a
        ld a, 0x8E
        out (0x99), a
        ld a, l
        out (0x99), a
        ld a, h
        and 0x3F
        or b
        out (0x99), a
        pop bc
        ret
"#;

/// Taille maximale (octets, masque compris) de la frame qu'accepte
/// [`msx2_bmp_example_rom`] : la cartouche est une ROM de 16 Ko en `&4000`
/// ; le code, les registres et la palette occupent moins de 400 octets.
pub const MSX2_BMP_ROM_FRAME_MAX: usize = 15_900;

/// Paramètres de la cartouche d'exemple des modes bitmap du MSX2.
#[derive(Debug, Clone)]
pub struct Msx2BmpExample<'a> {
    /// Fichier `msx2-bitmap` masqué ; seule la première frame
    /// (`width_bytes × height × 2` octets) est incluse et affichée.
    pub data: &'a str,
    /// Fichier palette (`.pal`, 2 octets par entrée) et nombre d'entrées ;
    /// `None` en SCREEN 8.
    pub palette: Option<(&'a str, u8)>,
    /// Cartouche produite (`.rom`).
    pub rom: &'a str,
    /// Valeur de R#0 (mode : `&06`, `&08`, `&0A`, `&0E`).
    pub r0: u8,
    /// Octets par ligne de VRAM (128 ou 256).
    pub bytes_per_line: u16,
    /// Octet de remplissage du fond.
    pub fill: u8,
    /// Largeur du sprite en octets (1–255 ; 0 = 256).
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet).
    pub positions: &'a [(u8, u8)],
    /// Valeur de R#25 du V9958 à écrire (`Some(&18)` : SCREEN 10/11, YJK +
    /// YAE) ; `None` : registre non écrit (modes du MSX2).
    pub r25: Option<u8>,
}

/// Cartouche d'exemple MSX2 pour les modes bitmap (`.rom` de 16 Ko en
/// `&4000`, en-tête « AB », sjasmplus) : registres du VDP (R#0 = mode, R#1 =
/// `&40` affichage actif sans interruption, R#2 = `&1F` page 0, R#7 = `&00`,
/// R#8 = `&2A` : couleur 0 opaque (TP), sprites désactivés (SPD), VRAM 64 K
/// et plus ; R#9 = `&80` : 212 lignes ; R#25 du V9958 si
/// [`Msx2BmpExample::r25`] le demande), palette par le port `&9A` (R#16 =
/// 0), fond rempli de `fill`, puis [`MSX2_BMP_DRAW`] aux positions
/// demandées, et boucle. Interruptions masquées ; tampon de ligne en
/// `&E000` (RAM de la page 3). Un `ASSERT` refuse une cartouche de plus de
/// 16 Ko.
pub fn msx2_bmp_example_rom(e: &Msx2BmpExample<'_>) -> String {
    let frame_len =
        2 * (if e.width_bytes == 0 {
            256
        } else {
            e.width_bytes as u32
        }) * e.height as u32;
    let mut calls = String::new();
    for &(y, xb) in e.positions {
        let addr = y as u32 * e.bytes_per_line as u32 + xb as u32;
        calls.push_str(&format!(
            "        ld hl, 0x{addr:04X}             ; ligne {y}, octet {xb}\n        ld de, {}\n        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        call msx2_bmp_draw\n",
            e.bytes_per_line, e.height, e.width_bytes
        ));
    }
    let (palette_code, palette_data) = match e.palette {
        Some((file, n)) => (
            format!(
                "        xor a                   ; R#16 = 0 : palette à partir de l'entrée 0\n        out (0x99), a\n        ld a, 0x90\n        out (0x99), a\n        ld hl, palette\n        ld b, {}\n.pal:   ld a, (hl)\n        out (0x9A), a\n        inc hl\n        djnz .pal\n",
                2 * n as u16
            ),
            format!("palette:\n        INCBIN \"{file}\", 0, {}\n", 2 * n as u16),
        ),
        None => (String::new(), String::new()),
    };
    let fill_count = 212 * e.bytes_per_line as u32;
    let r25 = e
        .r25
        .map_or(String::new(), |v| format!("0x{v:02X}, 0x99, "));
    format!(
        r#"; Cartouche MSX2 (mode bitmap) d'exemple générée par l'éditeur de sprites rétro.
; CPU Z80, assembleur sjasmplus ; VDP V9938.
; Assemblage : sjasmplus <ce fichier>.asm  -> {rom}
        OUTPUT "{rom}"
msx2_bmp_buffer EQU 0xE000      ; tampon d'une ligne (RAM de la page 3)
        ORG 0x4000
        db "AB"
        dw start
        dw 0, 0, 0, 0, 0, 0
start:  di
        ld hl, regs             ; registres du VDP (valeur, &80 + numéro)
.reg:   ld a, (hl)
        cp 0xFF
        jr z, .regs_ok
        out (0x99), a
        inc hl
        ld a, (hl)
        out (0x99), a
        inc hl
        jr .reg
.regs_ok:
{palette_code}        ld hl, 0                ; fond : VRAM 0 en écriture
        ld a, 0x40
        call msx2_vram_addr
        ld bc, {fill_count}
.fond:  ld a, 0x{fill:02X}
        out (0x98), a
        dec bc
        ld a, b
        or c
        jr nz, .fond
{calls}fin:    jr fin
regs:   db 0x{r0:02X}, 0x80, 0x40, 0x81, 0x1F, 0x82, 0x00, 0x87, 0x2A, 0x88, 0x80, 0x89, {r25}0xFF
{routine}{palette_data}sprite:
        INCBIN "{data}", 0, {frame_len}
        ASSERT $ <= 0x8000      ; cartouche de 16 Ko
        ds 0x8000 - $, 0xFF
"#,
        rom = e.rom,
        r0 = e.r0,
        fill = e.fill,
        routine = MSX2_BMP_DRAW,
        data = e.data,
    )
}

/// Routines Z80 Enterprise (sjasmplus), modes PIXEL et LPIXEL de Nick
/// (format `ep-linear`) :
///
/// - **`ep_scr_addr`** : `D` = ligne (0–255), `E` = colonne d'octet
///   (0–79) → `HL` = `&4000 + 80 × D + E`, adresse Z80 de l'octet quand les
///   segments vidéo `&FC` et `&FD` sont en pages 1 et 2 (ports `&B1`,
///   `&B2`) et que l'image commence à l'adresse Nick 0. Détruit `AF`.
/// - **`ep_scr_addr40`** : de même pour une ligne de 40 octets (LPIXEL,
///   motifs d'ATTRIBUTE) : `HL = &4000 + 40 × D + E`. Détruit `AF`.
/// - **`ep_draw_masked`** : `IX` = données d'une frame (masque, donnée, …),
///   `B` = hauteur, `C` = largeur en octets, `HL` = adresse du coin
///   supérieur gauche, `DE` = octets par ligne (80) ; `écran = (écran AND
///   masque) OR donnée`. Détruit `AF`, `BC`, `HL`, `IX` ; conserve `DE`.
///   Pile : 4 octets.
/// - **Positionnement** : à l'octet près horizontalement (8, 4, 2 ou
///   1 pixel selon le mode), à la ligne près verticalement. Aucun découpage.
///   En LPIXEL, `DE` = 40.
pub const EP_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; ep_draw_masked : sprite masqué au format ep-linear, Enterprise (Nick, PIXEL et LPIXEL).
;   CPU Z80, assembleur sjasmplus.
;   Entrée : IX = données (masque, donnée, ...)   B = hauteur (lignes)
;            C  = largeur en octets                DE = octets par ligne (80 PIXEL, 40 LPIXEL)
;            HL = adresse Z80 du coin supérieur gauche (voir ep_scr_addr)
;   Écran : (écran AND masque) OR donnée.
;   Détruit : AF, BC, HL, IX ; conserve DE.
; ---------------------------------------------------------------------------
ep_draw_masked:
.ligne:
        push bc
        push hl
        ld b, c
.octet: ld a, (hl)
        and (ix+0)              ; masque : 1 = conserver l'écran
        or (ix+1)               ; donnée codée comme la RAM vidéo du mode
        ld (hl), a
        inc hl
        inc ix
        inc ix
        djnz .octet
        pop hl
        add hl, de              ; ligne suivante
        pop bc
        djnz .ligne
        ret

; ep_scr_addr : D = ligne 0-255, E = colonne d'octet 0-79 -> HL = &4000 + 80D + E
;   (segments &FC, &FD en pages 1 et 2). Détruit AF.
ep_scr_addr:
        push bc
        ld h, 0
        ld l, d
        add hl, hl
        add hl, hl
        add hl, hl
        add hl, hl              ; 16 D
        ld b, h
        ld c, l
        add hl, hl
        add hl, hl              ; 64 D
        add hl, bc              ; 80 D
        ld a, l
        add a, e
        ld l, a
        jr nc, .sans_retenue
        inc h
.sans_retenue:
        ld a, h
        add a, 0x40
        ld h, a
        pop bc
        ret

; ep_scr_addr40 : D = ligne 0-255, E = colonne d'octet 0-39 -> HL = &4000 + 40D + E
;   (lignes de 40 octets : LPIXEL, motifs d'ATTRIBUTE). Détruit AF.
ep_scr_addr40:
        push bc
        ld h, 0
        ld l, d
        add hl, hl
        add hl, hl
        add hl, hl              ; 8 D
        ld b, h
        ld c, l
        add hl, hl
        add hl, hl              ; 32 D
        add hl, bc              ; 40 D
        ld a, l
        add a, e
        ld l, a
        jr nc, .sans_retenue
        inc h
.sans_retenue:
        ld a, h
        add a, 0x40
        ld h, a
        pop bc
        ret
"#;

/// Routine Z80 Enterprise (sjasmplus), mode **ATTRIBUTE** de Nick (format
/// `ep-linear` en cellules : masque, attribut, motif ; voir
/// `native::enterprise::encode_frame_attr`). À assembler avec
/// [`EP_DRAW_MASKED`] (qui fournit `ep_scr_addr40`).
///
/// - **`ep_draw_attr`** : `IX` = données d'une frame, `B` = hauteur, `C` =
///   largeur en cellules, `HL` = adresse Z80 du **motif** de la cellule en
///   haut à gauche (`ep_scr_addr40`) ; l'attribut correspondant est à
///   `HL + EP_ATTR_OFS` (`&2800` : 256 lignes de 40 octets de motifs, puis
///   les attributs dans le même ordre). Pour chaque cellule : `motif =
///   (motif AND masque) OR motif_donnée`, de même pour l'attribut ; une
///   cellule transparente (masque `&FF`, données nulles) laisse l'écran
///   intact. Détruit `AF`, `BC`, `DE`, `HL`, `IX`. Pile : 4 octets.
/// - **Positionnement** : à la cellule près (8 points), à la ligne près.
pub const EP_DRAW_ATTR: &str = r#"; ---------------------------------------------------------------------------
; ep_draw_attr : sprite au format ep-linear ATTRIBUTE (masque, attribut, motif
;   par cellule de 8 points), Enterprise (Nick, mode ATTRIBUTE).
;   CPU Z80, assembleur sjasmplus. Nécessite ep_scr_addr40 (ep_draw_masked).
;   Entrée : IX = données   B = hauteur (lignes)   C = largeur en cellules
;            HL = adresse Z80 du motif du coin supérieur gauche
;   Motifs : 40 octets par ligne ; attributs à HL + EP_ATTR_OFS.
;   Détruit : AF, BC, DE, HL, IX.
; ---------------------------------------------------------------------------
EP_ATTR_OFS EQU 0x2800
ep_draw_attr:
.ligne:
        push bc
        push hl
        ld b, c
.cellule:
        ld a, (hl)
        and (ix+0)              ; masque : &FF = cellule transparente
        or (ix+2)               ; motif
        ld (hl), a
        ld de, EP_ATTR_OFS
        add hl, de
        ld a, (hl)
        and (ix+0)
        or (ix+1)               ; attribut : fond (7-4), avant-plan (3-0)
        ld (hl), a
        ld de, -EP_ATTR_OFS + 1
        add hl, de              ; motif de la cellule suivante
        inc ix
        inc ix
        inc ix
        djnz .cellule
        pop hl
        ld de, 40
        add hl, de              ; ligne suivante
        pop bc
        djnz .ligne
        ret
"#;

/// Taille maximale (octets, masque compris) de la frame qu'accepte
/// [`ep_example_com`] en modes PIXEL et LPIXEL : le programme, chargé en
/// `&0100`, doit tenir dans la page 0 (jusqu'à `&3F00`, sous la pile, soit
/// 15 872 octets) ; le code, la LPT et la palette occupent 286 octets
/// (assemblés par sjasmplus, les deux variantes `memoire`).
pub const EP_COM_FRAME_MAX: usize = 15_500;

/// Taille maximale de la frame en mode ATTRIBUTE : le programme y occupe
/// 406 octets (deux routines, construction des 256 entrées de LPT), la
/// frame au plus 15 466 ; marge comprise, 15 400. (Jusqu'au 2026-12-13, la
/// limite de 15 500 des autres modes s'appliquait aussi à ATTRIBUTE, et une
/// frame de 15 467 à 15 500 octets donnait un programme refusé par
/// l'`ASSERT` de l'assembleur.)
pub const EP_COM_ATTR_FRAME_MAX: usize = 15_400;

/// Taille maximale de la frame du programme d'exemple pour un mode
/// d'affichage : [`EP_COM_ATTR_FRAME_MAX`] en ATTRIBUTE,
/// [`EP_COM_FRAME_MAX`] sinon. La même pour l'Enterprise 64 et 128 : le
/// programme est toujours dans la page 0 (seul l'emplacement de l'image
/// change).
pub fn ep_com_frame_max(display: sprite_hardware::profiles::enterprise::NickDisplay) -> usize {
    match display {
        sprite_hardware::profiles::enterprise::NickDisplay::Attribute => EP_COM_ATTR_FRAME_MAX,
        _ => EP_COM_FRAME_MAX,
    }
}

/// Paramètres du programme d'exemple Enterprise.
#[derive(Debug, Clone)]
pub struct EpExample<'a> {
    /// Fichier `ep-linear` masqué ; seule la première frame
    /// (`width_bytes × height × 2` octets) est incluse et affichée.
    pub data: &'a str,
    /// Fichier `.pal` (8 octets COL0–COL7 de la LPT).
    pub palette: &'a str,
    /// Programme produit (application EXOS de type 5).
    pub com: &'a str,
    /// Géométrie du mode (mode d'affichage, octets par ligne, bits de
    /// couleur de l'octet de mode).
    pub layout: sprite_hardware::profiles::enterprise::NickLayout,
    /// Valeur de FIXBIAS (port `&80`, 0–31).
    pub fixbias: u8,
    /// Octet de remplissage de toute l'image (motifs et attributs).
    pub fill: u8,
    /// Largeur du sprite en octets (en cellules en ATTRIBUTE).
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet ou de cellule).
    pub positions: &'a [(u8, u8)],
    /// Modèle visé : [`EpModel::Ep128`] garde l'image en `&0000` (segments
    /// `&FC`, `&FD`) ; [`EpModel::Ep64`] la place en `&4000` (segments
    /// `&FD`, `&FE`), hors du segment `&FC` qui est la page 0 de
    /// l'Enterprise 64 ; ce programme tourne aussi sur l'Enterprise 128.
    ///
    /// [`EpModel::Ep128`]: sprite_hardware::profiles::enterprise::EpModel::Ep128
    /// [`EpModel::Ep64`]: sprite_hardware::profiles::enterprise::EpModel::Ep64
    pub model: sprite_hardware::profiles::enterprise::EpModel,
}

impl EpExample<'_> {
    /// Octets d'une frame dans le fichier de données (2 par octet en PIXEL
    /// et LPIXEL, 3 par cellule en ATTRIBUTE).
    pub fn frame_len(&self) -> u32 {
        use sprite_hardware::profiles::enterprise::NickDisplay;
        let per = if self.layout.display == NickDisplay::Attribute {
            3
        } else {
            2
        };
        per * u32::from(self.width_bytes) * u32::from(self.height)
    }
}

/// Programme d'exemple Enterprise : application EXOS de **type 5** (en-tête
/// de 16 octets `00 05 longueur…`, code chargé et lancé en `&0100`, au plus
/// la page 0), sjasmplus. Il coupe les interruptions (Z80 et Dave, port
/// `&B4`), met les segments vidéo `&FC` et `&FD` en pages 1 et 2, remplit
/// l'image (adresses Nick `&0000–&4FFF`, 80 octets × 256 lignes) de `fill`,
/// copie sa LPT en `&5000` (synchronisation verticale du Nick Chip
/// Programmers Guide, 256 lignes en mode PIXEL avec marges 11 et 51, 312
/// lignes au total), écrit FIXBIAS (`&80`) et la bordure (`&81`, noire),
/// recharge la LPT (ports `&82`, `&83`), affiche le sprite aux positions
/// demandées puis s'arrête (`DI`, `HALT`) : Nick continue d'afficher. Il ne
/// rend pas la main à EXOS.
///
/// EXOS charge une application de type 5 dans le segment de la page zéro,
/// le segment de RAM de plus petit numéro : `&F8` sur l'Enterprise 128,
/// mais `&FC` sur l'Enterprise 64, c'est-à-dire l'adresse Nick `&0000` où
/// la variante Enterprise 128 écrit l'image (le programme s'écraserait).
/// Avec `model` = [`EpModel::Ep64`], les segments vidéo `&FD` et `&FE` vont
/// en pages 1 et 2 (adresse Z80 = adresse Nick), l'image est en `&4000–&8FFF`
/// (attributs en `&6800`) et la LPT en `&9000` ; les routines et la taille
/// admise sont les mêmes, et le programme tourne sur les deux modèles.
///
/// [`EpModel::Ep64`]: sprite_hardware::profiles::enterprise::EpModel::Ep64
pub fn ep_example_com(e: &EpExample<'_>) -> String {
    use sprite_hardware::profiles::enterprise::{EpModel, NickDisplay};
    let ep64 = e.model == EpModel::Ep64;
    let frame_len = e.frame_len();
    let attr = e.layout.display == NickDisplay::Attribute;
    let bpl = e.layout.bytes_per_line;
    let (addr, draw) = match (e.layout.display, bpl) {
        (NickDisplay::Attribute, _) => ("ep_scr_addr40", "ep_draw_attr"),
        (_, 40) => ("ep_scr_addr40", "ep_draw_masked"),
        _ => ("ep_scr_addr", "ep_draw_masked"),
    };
    let mut calls = String::new();
    for &(y, xb) in e.positions {
        calls.push_str(&format!(
            "        ld d, {y}\n        ld e, {xb}\n        call {addr}\n{}        ld ix, sprite\n        ld b, {}\n        ld c, {}\n        call {draw}\n",
            if attr { String::new() } else { format!("        ld de, {bpl}\n") },
            e.height, e.width_bytes
        ));
    }
    let mb = e.layout.mode_byte();
    // Adresses Nick de l'image (motifs), des attributs et de la LPT, et
    // segments mis en pages 1 et 2 (EP64 : hors de la page 0, voir plus haut).
    let (image_at, seg1, lpt_at) = if ep64 {
        (0x4000u16, 0xFDu8, 0x9000u16)
    } else {
        (0x0000, 0xFC, 0x5000)
    };
    let attr_at = image_at + 0x2800;
    // Port &83 : bits 11-8 de (LPT >> 4) ; le port &82 (bits 7-0) reste à 0.
    // LD1 de l'entrée de l'image : texte d'origine (« 0, 0 ») pour
    // l'Enterprise 128, afin que sa sortie reste identique octet pour octet.
    let ld1 = if ep64 {
        format!("0x{:02X}, 0x{:02X}", image_at & 0xFF, image_at >> 8)
    } else {
        "0, 0".to_string()
    };
    let lpt_hi = (lpt_at >> 12) as u8;
    let (model_note, page_note) = if ep64 {
        (
            "; Enterprise 64 et 128 : image et LPT dans les segments &FD et &FE, hors de la\n; page 0 (segment &FC sur l'Enterprise 64).\n",
            "adresse Nick N -> N",
        )
    } else {
        ("", "adresse Nick N -> &4000 + N")
    };
    // Entrée(s) de LPT de l'image : une seule de 256 lignes (PIXEL, LPIXEL),
    // ou 256 entrées d'une ligne construites par le programme (ATTRIBUTE :
    // LD1 = attributs en &2800 + 40 y, LD2 = motifs en 40 y).
    let (image_lpt, build_lpt) = if attr {
        (
            "        ; (256 entrées de l'image construites au démarrage, entre les blocs)\nlpt_bas:                ; blocs du bas, recopiés après les entrées de l'image\n".to_string(),
            format!(
                r#"        ld ix, 0x9000 + 5 * 16  ; entrées de l'image (après les 5 du haut)
        ld hl, 0x{attr_at:04X}           ; LD1 : attributs (adresse Nick)
        ld de, 0x{image_at:04X}           ; LD2 : motifs
        ld b, 0                 ; 256 lignes
.lpt_attr:
        ld (ix+0), 0xFF         ; SC : 1 ligne
        ld (ix+1), 0x{mb:02X}           ; MB : ATTRIBUTE
        ld (ix+2), 0x0B         ; LM
        ld (ix+3), 0x33         ; RM
        ld (ix+4), l
        ld (ix+5), h
        ld (ix+6), e
        ld (ix+7), d
        push bc
        push de
        push hl
        push ix
        pop hl
        ld de, 8
        add hl, de
        ex de, hl               ; DE = COL0 de l'entrée
        ld hl, palette
        ld bc, 8
        ldir
        pop hl
        ld bc, 40
        add hl, bc              ; attributs de la ligne suivante
        pop de
        ex de, hl
        add hl, bc              ; motifs de la ligne suivante
        ex de, hl
        ld bc, 16
        add ix, bc
        pop bc
        djnz .lpt_attr
        ld hl, lpt_bas          ; entrées du bas, après celles de l'image
        ld de, 0x9000 + 5 * 16 + 256 * 16
        ld bc, lpt_fin - lpt_bas
        ldir
"#
            ),
        )
    } else {
        (
            format!(
                "        db 0x00, 0x{mb:02X}, 0x0B, 0x33, {ld1}, 0, 0 ; 256 lignes, image en &{image_at:04X}\n        INCBIN \"{}\", 0, 8\n",
                e.palette
            ),
            String::new(),
        )
    };
    let routines = if attr {
        format!("{EP_DRAW_MASKED}\n{EP_DRAW_ATTR}")
    } else {
        EP_DRAW_MASKED.to_string()
    };
    let palette_data = if attr {
        format!("palette:\n        INCBIN \"{}\", 0, 8\n", e.palette)
    } else {
        String::new()
    };
    format!(
        r#"; Programme Enterprise (Nick, mode {display}) d'exemple généré par l'éditeur de
; sprites rétro. CPU Z80, assembleur sjasmplus.
; Application EXOS de type 5 : chargée et lancée en &0100.
{model_note}; Assemblage : sjasmplus <ce fichier>.asm  -> {com}
        OUTPUT "{com}"
        ORG 0x00F0
        db 0x00, 0x05           ; en-tête EXOS : type 5 (programme machine)
        dw fin_programme - start
        ds 12, 0
start:  di
        ld sp, 0x3FF0
        xor a
        out (0xB4), a           ; interruptions de Dave coupées
        ld a, 0x{seg1:02X}              ; segments vidéo en pages 1 et 2 :
        out (0xB1), a           ;   {page_note}
        ld a, 0x{seg2:02X}
        out (0xB2), a
        ld hl, 0x4000           ; fond : adresses Nick &{image_at:04X}-&{image_end:04X} (image, attributs)
        ld de, 0x4001
        ld bc, 20479
        ld (hl), 0x{fill:02X}
        ldir
        ld hl, lpt              ; LPT en &{lpt_at:04X} (adresse Nick)
        ld de, 0x9000
        ld bc, lpt_fin - lpt
        ldir
{build_lpt}        ld a, 0x{fixbias:02X}
        out (0x80), a           ; FIXBIAS
        xor a
        out (0x81), a           ; bordure noire
        out (0x82), a           ; LPL = (&{lpt_at:04X} >> 4) & &FF
        ld a, 0x{lpt_hi:02X}
        out (0x83), a           ; LPH : rechargement forcé de la LPT
        ld a, 0x{lpt_hi_40:02X}
        out (0x83), a
        ld a, 0x{lpt_hi_c0:02X}
        out (0x83), a
{calls}.fin:   di
        halt
        jr .fin
lpt:    ; SC (256 - lignes), MB, LM, RM, LD1 (2), LD2 (2), COL0-COL7
        db 0xFD, 0x80, 0x3F, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        db 0xFE, 0x00, 0x06, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        db 0xFF, 0x00, 0x3F, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        db 0xED, 0x02, 0x06, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        db 0xFD, 0x02, 0x3F, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
{image_lpt}        db 0xED, 0x02, 0x3F, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        db 0xF7, 0x03, 0x3F, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
lpt_fin:
{palette_data}{routine}
sprite:
        INCBIN "{data}", 0, {frame_len}
fin_programme:
        ASSERT $ <= 0x3F00      ; tout tient dans la page 0, sous la pile
"#,
        com = e.com,
        seg2 = seg1 + 1,
        image_end = image_at + 0x4FFF,
        lpt_hi_40 = lpt_hi | 0x40,
        lpt_hi_c0 = lpt_hi | 0xC0,
        fill = e.fill,
        fixbias = e.fixbias & 0x1F,
        routine = routines,
        data = e.data,
        display = match e.layout.display {
            NickDisplay::Pixel => "PIXEL",
            NickDisplay::LPixel => "LPIXEL",
            NickDisplay::Attribute => "ATTRIBUTE",
        },
    )
}

/// Routines **Intel 8080** DAI (sjasmplus `--i8080` : syntaxe Z80, jeu
/// d'instructions du 8080 seulement), format `dai-linear`. Le fichier
/// définit deux constantes propres au mode : `DAI_OCTETS_LIGNE` (octets
/// d'une ligne de la liste d'affichage : 134, 90, 46 ou 24) et `DAI_HAUT`
/// (adresse de l'octet de mode de la première ligne de l'image).
///
/// - **`dai_scr_addr`** : `DE` = ligne de l'image (0–239 en 528 points,
///   0–259 en 352, 0–129 en 176, 0–64 en 88), `C` = champ (0–65, 0–43,
///   0–21, 0–10)
///   → `HL` = adresse de l'octet haut du champ (`DAI_HAUT − 2 − 2C −
///   DE × DAI_OCTETS_LIGNE`). Détruit `AF`.
/// - **`dai_draw_masked`** : `DE` = données d'une frame (masque, haut, bas
///   par champ), `HL` = adresse de l'octet haut du premier champ (coin
///   supérieur gauche), `B` = hauteur, `C` = largeur en champs ; pour chaque
///   champ, `haut = (haut AND masque) OR donnée` puis de même pour l'octet bas
///   (adresse − 1) ; champ suivant à −2, ligne suivante à
///   `−DAI_OCTETS_LIGNE`. Détruit `AF`, `BC`, `DE`, `HL`. Pile : 6 octets.
/// - **Positionnement** : au champ près horizontalement (8 points), à la
///   ligne près verticalement. Aucun découpage.
pub fn dai_draw_routine(bytes_per_line: u32, top: u32) -> String {
    format!(
        r#"; ---------------------------------------------------------------------------
; dai_draw_masked : sprite masqué au format dai-linear, DAI (générateur graphique).
;   CPU Intel 8080, assembleur sjasmplus --i8080 (syntaxe Z80, instructions 8080).
;   Entrée : DE = données (masque, haut, bas par champ)   B = hauteur (lignes)
;            HL = octet haut du premier champ (dai_scr_addr) C = largeur en champs
;   Champ : haut = (haut AND masque) OR donnée ; bas (adresse - 1) de même.
;   Détruit : AF, BC, DE, HL.
; ---------------------------------------------------------------------------
DAI_OCTETS_LIGNE EQU {bytes_per_line}
DAI_HAUT        EQU 0x{top:04X}
dai_draw_masked:
.ligne: push bc
        push hl
.champ: ld a, (de)              ; masque : 1 = conserver l'écran
        ld b, a
        inc de
        ld a, (hl)              ; octet haut
        and b
        ex de, hl
        or (hl)
        inc hl
        ex de, hl
        ld (hl), a
        dec hl
        ld a, (hl)              ; octet bas
        and b
        ex de, hl
        or (hl)
        inc hl
        ex de, hl
        ld (hl), a
        dec hl                  ; champ suivant
        dec c
        jp nz, .champ
        pop hl
        push de                 ; ligne suivante : HL - DAI_OCTETS_LIGNE
        ld de, -DAI_OCTETS_LIGNE
        add hl, de
        pop de
        pop bc
        dec b
        jp nz, .ligne
        ret

; dai_scr_addr : DE = ligne de l'image, C = champ -> HL = octet haut du champ.
;   Détruit AF.
dai_scr_addr:
        push bc
        push de
        ld hl, DAI_HAUT - 2
        ld a, c                 ; HL -= 2C
        add a, a
        ld c, a
        ld a, l
        sub c
        ld l, a
        ld a, h
        sbc a, 0
        ld h, a
        ld bc, -DAI_OCTETS_LIGNE
.boucle:
        ld a, d
        or e
        jp z, .fin
        add hl, bc
        dec de
        jp .boucle
.fin:   pop de
        pop bc
        ret
"#
    )
}

/// Taille maximale (octets) de la frame qu'accepte [`dai_example_bin`] : le
/// programme, chargé en `&1000`, doit rester dans la banque A (sous `&4000`),
/// que le générateur graphique ne lit jamais.
pub const DAI_BIN_FRAME_MAX: usize = 11_500;

/// Paramètres du programme d'exemple DAI.
#[derive(Debug, Clone)]
pub struct DaiExample<'a> {
    /// Fichier `dai-linear` ; seule la première frame
    /// (`fields × height × 3` octets) est incluse et affichée.
    pub data: &'a str,
    /// Binaire produit (code pour `&1000`).
    pub bin: &'a str,
    /// Champs par ligne de la liste d'affichage (44, 22, 11).
    pub line_fields: u32,
    /// Lignes de l'image (260, 130, 65).
    pub lines: u32,
    /// Octet de mode des lignes de l'image.
    pub mode_byte: u8,
    /// Numéros de couleur des 4 registres (mode 4 couleurs).
    pub registers: [u8; 4],
    /// Champ de fond (octet haut, octet bas).
    pub fill: (u8, u8),
    /// Largeur du sprite en champs, hauteur en lignes.
    pub fields: u8,
    /// Hauteur.
    pub height: u8,
    /// Positions (ligne, champ).
    pub positions: &'a [(u16, u8)],
}

/// Octets d'une ligne de service (chargement d'un registre, bourrage) de
/// [`dai_example_bin`] : résolution 88 points (11 champs), quelle que soit
/// celle de l'image, pour économiser la mémoire.
pub const DAI_SERVICE_LINE: u32 = 2 + 2 * 11;

/// Adresse de l'octet de mode de la première ligne de l'image construite par
/// [`dai_example_bin`] (sous 4 lignes de chargement des registres).
pub fn dai_image_top() -> u32 {
    0xBFFF - 4 * DAI_SERVICE_LINE
}

/// Lignes de bourrage (32 balayages chacune) qui complètent les 4 lignes de
/// chargement (8 balayages) et l'image (`lines` lignes de répétition
/// `repeat`) jusqu'aux 604 balayages qu'attend le générateur graphique.
pub fn dai_padding_lines(lines: u32, repeat: u8) -> u32 {
    let used = 8 + lines * 2 * (u32::from(repeat) + 1);
    604u32.saturating_sub(used).div_ceil(32)
}

/// Octets de la liste d'affichage de [`dai_example_bin`] (lignes de service
/// comprises) ; elle occupe `&BFFF` vers le bas et doit rester au-dessus de
/// `&4000` (au plus `&8000` octets), où se trouve le programme.
pub fn dai_list_bytes(line_fields: u32, lines: u32, repeat: u8) -> u32 {
    (4 + dai_padding_lines(lines, repeat)) * DAI_SERVICE_LINE + lines * (2 + 2 * line_fields)
}

/// Programme d'exemple DAI : binaire brut à charger et lancer en `&1000`
/// (sjasmplus `--i8080`). Il masque les interruptions, place la pile en
/// `&F900`, construit sa **liste d'affichage** à adresses décroissantes
/// depuis `&BFFF` : 4 lignes de service en 88 points qui chargent chacune un
/// registre de couleur (octet de contrôle `&C0 | n << 4 | couleur`), `lines`
/// lignes d'image (octet de mode `mode_byte`, contrôle `&40`, champs remplis
/// de `fill`), puis des lignes de bourrage en 88 points (répétition 15,
/// [`dai_padding_lines`]) pour atteindre au moins 604 balayages ; puis
/// affiche le sprite ([`dai_draw_routine`]) aux positions demandées et
/// boucle. Il ne rend pas la main au BASIC. La liste
/// ([`dai_list_bytes`]) doit tenir au-dessus de `&4000`.
pub fn dai_example_bin(e: &DaiExample<'_>) -> String {
    let bpl = 2 + 2 * e.line_fields;
    let top = dai_image_top();
    let repeat = e.mode_byte & 0x0F;
    let padding: String = (0..dai_padding_lines(e.lines, repeat))
        .map(|_| "        ld a, 0x40\n        call ligne_vide\n")
        .collect();
    let frame_len = 3 * e.fields as u32 * e.height as u32;
    let mut regs = String::new();
    for (n, &c) in e.registers.iter().enumerate() {
        regs.push_str(&format!(
            "        ld a, 0x{:02X}              ; ligne : registre {n} = couleur {c}\n        call ligne_vide\n",
            0xC0 | (n as u8) << 4 | (c & 0x0F)
        ));
    }
    let mut calls = String::new();
    for &(y, f) in e.positions {
        calls.push_str(&format!(
            "        ld de, {y}\n        ld c, {f}\n        call dai_scr_addr\n        ld de, sprite\n        ld b, {}\n        ld c, {}\n        call dai_draw_masked\n",
            e.height, e.fields
        ));
    }
    format!(
        r#"; Programme DAI (générateur graphique) d'exemple généré par l'éditeur de
; sprites rétro. CPU Intel 8080, assembleur sjasmplus --i8080.
; Binaire brut à charger et lancer en &1000.
; Assemblage : sjasmplus --i8080 <ce fichier>.asm  -> {bin}
        OUTPUT "{bin}"
        ORG 0x1000
start:  di
        ld sp, 0xF900
        ld hl, 0xBFFF           ; liste d'affichage : adresses décroissantes
        ld a, 0x00              ; lignes de service : 88 points, 4 couleurs
        ld (mode_vide), a
{regs}        ld de, {lines}            ; lignes de l'image
.image: ld (hl), 0x{mode:02X}            ; octet de mode
        dec hl
        ld (hl), 0x40           ; contrôle de couleur : aucun changement
        dec hl
        ld b, {line_fields}
.fond:  ld (hl), 0x{fh:02X}            ; champ de fond : octet haut, octet bas
        dec hl
        ld (hl), 0x{fl:02X}
        dec hl
        dec b
        jp nz, .fond
        dec de
        ld a, d
        or e
        jp nz, .image
        ld a, 0x0F              ; bourrage : lignes de 32 balayages (88 points)
        ld (mode_vide), a
{padding}{calls}fin:    jp fin

; ligne_vide : octet de mode (mode_vide), A = octet de contrôle, 11 champs nuls.
ligne_vide:
        ld b, a
        ld a, (mode_vide)
        ld (hl), a
        dec hl
        ld (hl), b
        dec hl
        ld b, {line_bytes}
.zero:  ld (hl), 0
        dec hl
        dec b
        jp nz, .zero
        ret
mode_vide:
        db 0

{routine}
sprite:
        INCBIN "{data}", 0, {frame_len}
        ASSERT $ <= 0x4000      ; banque A : jamais lue par le générateur graphique
"#,
        bin = e.bin,
        lines = e.lines,
        mode = e.mode_byte,
        line_fields = e.line_fields,
        fh = e.fill.0,
        fl = e.fill.1,
        line_bytes = DAI_SERVICE_LINE - 2,
        routine = dai_draw_routine(bpl, top),
        data = e.data,
    )
}

/// Routine 68000 Amiga (vasm `vasmm68k_mot`) : sprite logiciel masqué en
/// bitplans, au pixel près.
pub const AMIGA_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; amiga_draw_masked : sprite logiciel masqué (format amiga-planar), Amiga
;   OCS/ECS/AGA, CPU 68000, vasm vasmm68k_mot (syntaxe Motorola).
; Entrée : a0 = données d'une frame (par ligne : plans puis masque),
;   a1 = adresse du plan 0 de l'écran, d0.w = x (pixels), d1.w = y,
;   d2.w = largeur en mots (16 pixels), d3.w = hauteur, d4.w = plans,
;   d5.w = octets par ligne d'un plan de l'écran, d6.l = distance entre
;   deux plans de l'écran (octets). Tous les registres sont préservés.
; Pour chaque mot : écran = (écran AND NOT masque) OR plan, après décalage
; de x mod 16 bits (accès longs : le mot qui suit le sprite est relu et
; réécrit inchangé ; le sprite doit tenir dans l'écran). Code relogeable,
; sans blitter (le blitter peut rester en service pour d'autres tâches).
; ---------------------------------------------------------------------------
amiga_draw_masked:
        movem.l d0-d7/a0-a6,-(sp)
        mulu    d5,d1
        adda.l  d1,a1           ; ligne y
        move.w  d0,d7
        lsr.w   #4,d7
        add.w   d7,d7
        adda.w  d7,a1           ; mot contenant x
        and.w   #15,d0          ; décalage
        move.w  d2,d1
        add.w   d1,d1           ; d1 = octets d'une rangée du sprite
        subq.w  #1,d3
.ligne: move.l  a0,a2           ; rangée du plan courant
        move.w  d1,d7
        mulu    d4,d7
        lea     0(a0,d7.l),a3   ; rangée du masque
        move.l  a1,a4           ; destination du plan courant
        move.w  d4,-(sp)
.plan:  move.l  a3,a5
        move.l  a4,a6
        move.w  d2,-(sp)
.mot:   moveq   #0,d7
        move.w  (a5)+,d7
        swap    d7
        lsr.l   d0,d7
        not.l   d7
        and.l   d7,(a6)         ; efface sous le masque
        moveq   #0,d7
        move.w  (a2)+,d7
        swap    d7
        lsr.l   d0,d7
        or.l    d7,(a6)         ; pose le plan
        addq.l  #2,a6
        subq.w  #1,(sp)
        bne.s   .mot
        addq.l  #2,sp
        adda.l  d6,a4           ; plan suivant de l'écran
        subq.w  #1,(sp)
        bne.s   .plan
        addq.l  #2,sp
        lea     0(a3,d1.w),a0   ; ligne suivante (après le masque)
        adda.w  d5,a1
        dbf     d3,.ligne
        movem.l (sp)+,d0-d7/a0-a6
        rts
"#;

/// Routine 68000 Amiga (vasm `vasmm68k_mot`) : même sprite logiciel masqué
/// que [`AMIGA_DRAW_MASKED`], dessiné par le **blitter** (« cookie-cut »).
///
/// Un blit par bitplan : A = masque, B = plan du sprite, C = décor, D =
/// écran, minterme `$CA` (`D = AB + ¬AC`), décalage `x mod 16` sur A et B
/// (`ASH`, `BSH`), largeur d'un mot de plus que le sprite avec
/// `BLTALWM = 0` : le dernier mot de chaque rangée ne prend que le décor,
/// et les bits que le décalage fait entrer dans le premier mot d'une rangée
/// viennent de ce mot masqué de la rangée précédente (nuls) ; au premier
/// mot du blit, l'ancienne donnée est remise à zéro par le blitter
/// (WinUAE, `blitter.cpp`, démarrage d'un blit : `bltaold = bltbold = 0`).
/// Modulo de A et B : `plans × rangée − 2` (la rangée suivante du même plan
/// est après les autres plans et le masque) ; modulo de C et D : `octets
/// par ligne de l'écran − rangée − 2`.
pub const AMIGA_BLIT_MASKED: &str = r#"; ---------------------------------------------------------------------------
; amiga_blit_masked : sprite logiciel masqué (format amiga-planar) dessiné par
;   le blitter, Amiga OCS/ECS/AGA, CPU 68000, vasm vasmm68k_mot.
; Entrée : identique à amiga_draw_masked : a0 = données d'une frame (par
;   ligne : plans puis masque) EN MÉMOIRE CHIP, a1 = plan 0 de l'écran
;   (Chip), d0.w = x (pixels), d1.w = y, d2.w = largeur en mots (1 à 63),
;   d3.w = hauteur (1 à 1024), d4.w = plans, d5.w = octets par ligne d'un
;   plan de l'écran, d6.l = distance entre deux plans de l'écran.
; Prérequis : DMA du blitter actif (DMACON : DMAEN | BLTEN) et blitter
;   réservé à l'appelant (système coupé ou OwnBlitter). Tous les registres
;   sont préservés ; la routine attend la fin du dernier blit.
; Un blit par plan, minterme $CA : D = A.B + /A.C (A = masque, B = plan,
;   C = D = écran), décalage x mod 16 sur A et B, largeur + 1 mot avec
;   BLTALWM = 0 (le mot qui suit le sprite est réécrit inchangé ; A lit
;   2 octets après la fin des données ; le sprite doit tenir dans l'écran).
; ---------------------------------------------------------------------------
amiga_blit_masked:
        movem.l d0-d7/a0-a2/a5,-(sp)
        lea     $dff000,a5
        mulu    d5,d1
        adda.l  d1,a1           ; ligne y
        move.w  d0,d7
        lsr.w   #4,d7
        add.w   d7,d7
        adda.w  d7,a1           ; mot contenant x
        and.w   #15,d0
        ror.w   #4,d0           ; décalage dans les bits 15-12 (ASH, BSH)
        move.w  d2,d7
        add.w   d7,d7           ; d7 = octets d'une rangée du sprite
        move.w  d7,d1
        mulu    d4,d1           ; d1 = plans x rangée
        lea     0(a0,d1.l),a2   ; a2 = rangée de masque de la ligne 0
        subq.w  #2,d1           ; modulo de A et B
        sub.w   d7,d5
        subq.w  #2,d5           ; modulo de C et D
        addq.w  #1,d2
        and.w   #$3f,d2         ; largeur du blit (64 mots codés 0)
        lsl.w   #6,d3
        or.w    d2,d3           ; d3 = BLTSIZE (hauteur 1024 codée 0)
        move.w  d0,d2
        or.w    #$0fca,d2       ; BLTCON0 : A, B, C, D, minterme $CA
        swap    d2
        move.w  d0,d2           ; BLTCON1 : BSH
        subq.w  #1,d4
.plan:  tst.b   2(a5)           ; lecture préalable (Agnus de l'A1000)
.att:   btst    #6,2(a5)        ; DMACONR, bit 14 BBUSY
        bne.s   .att
        move.l  d2,$40(a5)      ; BLTCON0, BLTCON1
        move.l  #$ffff0000,$44(a5) ; BLTAFWM = $FFFF, BLTALWM = 0
        move.l  a1,$48(a5)      ; BLTCPT : décor
        move.l  a0,$4c(a5)      ; BLTBPT : plan du sprite
        move.l  a2,$50(a5)      ; BLTAPT : masque
        move.l  a1,$54(a5)      ; BLTDPT : écran
        move.w  d5,$60(a5)      ; BLTCMOD
        move.w  d1,$62(a5)      ; BLTBMOD
        move.w  d1,$64(a5)      ; BLTAMOD
        move.w  d5,$66(a5)      ; BLTDMOD
        move.w  d3,$58(a5)      ; BLTSIZE : départ du blit
        adda.w  d7,a0           ; plan suivant du sprite
        adda.l  d6,a1           ; plan suivant de l'écran
        dbf     d4,.plan
        tst.b   2(a5)
.fin:   btst    #6,2(a5)
        bne.s   .fin
        movem.l (sp)+,d0-d7/a0-a2/a5
        rts
"#;

/// Paramètres du programme d'exemple Amiga.
pub struct AmigaExample<'a> {
    /// Fichier de données (une frame `amiga-planar`).
    pub data: &'a str,
    /// Fichier de palette (`.pal` de l'exporteur).
    pub palette: &'a str,
    /// Nombre de bitplans (4, 5, 6 ou 8).
    pub planes: u8,
    /// Registres `COLORxx` chargés depuis le fichier de palette (OCS/ECS :
    /// 2^plans, 32 en EHB, 16 en HAM6 ; ignoré en AGA).
    pub registers: u16,
    /// Hold-And-Modify (`BPLCON0` bit 11, `HOMOD`) : HAM6 avec 6 plans, HAM8
    /// avec 8 (AGA). Le fond et les repères sont alors des **valeurs** de
    /// pixel : registre `n` = `n` en HAM6, `n << 2` en HAM8.
    pub ham: bool,
    /// Dessin par le blitter ([`AMIGA_BLIT_MASKED`], données recopiées en
    /// mémoire Chip) plutôt que par le 68000 ([`AMIGA_DRAW_MASKED`]).
    pub blitter: bool,
    /// Largeur du sprite en mots, hauteur.
    pub words: u16,
    /// Hauteur du sprite.
    pub height: u16,
    /// Haute résolution (640 pixels).
    pub hires: bool,
    /// AGA (8 bitplans, palette 24 bits par banques).
    pub aga: bool,
    /// Index de couleur du fond.
    pub fill: u8,
    /// Pixels repères (x, y) et leur index (vérification).
    pub marks: &'a [(u16, u16)],
    /// Index des repères.
    pub mark_index: u8,
    /// Positions (x, y) du sprite, dans l'ordre de dessin.
    pub positions: &'a [(u16, u16)],
    /// Attendre le bouton gauche de la souris puis rendre la main au système.
    pub wait_mouse: bool,
}

impl AmigaExample<'_> {
    /// Octets par ligne d'un plan de l'écran.
    pub fn bytes_per_row(&self) -> u32 {
        if self.hires { 80 } else { 40 }
    }

    /// Taille d'un plan de l'écran (256 lignes).
    pub fn plane_size(&self) -> u32 {
        self.bytes_per_row() * 256
    }

    /// Taille de la liste Copper (multiple de 8).
    pub fn copper_size(&self) -> u32 {
        let regs = if self.aga { 11 } else { 9 };
        let palette = if self.aga {
            2 * 8 * 33 + 1
        } else {
            u32::from(self.registers)
        };
        ((regs + 2 * u32::from(self.planes) + palette + 1) * 4 + 7) & !7
    }
}

/// Programme d'exemple Amiga en code **relogeable** (adressage relatif au
/// PC) : `vasmm68k_mot -Fhunkexe -o exemple exemple.s` donne un exécutable
/// AmigaDOS ; le même source assemblé avec `-Fbin` peut être chargé
/// n'importe où (vérification par bloc d'amorçage). Le programme ouvre la
/// `graphics.library`, alloue l'écran et la liste Copper en mémoire Chip,
/// coupe le système (`Forbid`, DMA et interruptions), construit la liste
/// Copper (affichage PAL 320 ou 640 × 256, bitplans non entrelacés,
/// palette), remplit le fond, dessine le sprite puis, si demandé, attend le
/// bouton gauche de la souris et restaure le système (`gb_copinit`).
pub fn amiga_example(e: &AmigaExample<'_>) -> String {
    let planes = u32::from(e.planes);
    let (bpr, psize, cop) = (e.bytes_per_row(), e.plane_size(), e.copper_size());
    // Mémoire Chip : liste Copper, plans de l'écran, copie des données du
    // sprite pour le blitter (+ 8 octets : le canal A lit 2 octets au-delà).
    let data_len = u32::from(e.words) * 2 * (planes + 1) * u32::from(e.height);
    let copy_at = cop + planes * psize;
    let chip = copy_at + if e.blitter { data_len + 8 } else { 8 };
    let bplcon0 = (if e.hires { 0x8000u32 } else { 0 })
        | 0x0200
        | if e.ham { 0x0800 } else { 0 }
        | if planes == 8 { 0x0010 } else { planes << 12 };
    let (ddfstrt, ddfstop) = if e.hires { (0x3C, 0xD4) } else { (0x38, 0xD0) };
    let mut regs = vec![
        (0x8E, 0x2C81),
        (0x90, 0x2CC1),
        (0x92, ddfstrt),
        (0x94, ddfstop),
        (0x100, bplcon0),
        (0x102, 0),
        (0x104, 0x24),
        (0x108, 0),
        (0x10A, 0),
    ];
    if e.aga {
        regs.extend([(0x1FC, 0), (0x10C, 0x11)]);
    }
    let regs_src: String = regs
        .iter()
        .map(|(r, v)| format!("        dc.w ${r:03X},${v:04X}\n"))
        .collect();
    let palette_code = if e.aga {
        r#"        lea     palette(pc),a0  ; 256 quartets forts puis 256 faibles
        move.w  #$0C00,d5       ; BPLCON3 (LOCT = 0)
.loct:  moveq   #0,d4           ; banque << 13
        moveq   #7,d6
.banq:  move.w  #$106,(a1)+
        move.w  d4,d0
        or.w    d5,d0
        move.w  d0,(a1)+
        move.w  #$180,d2
        moveq   #31,d3
.coul:  move.w  d2,(a1)+
        move.w  (a0)+,(a1)+
        addq.w  #2,d2
        dbf     d3,.coul
        add.w   #$2000,d4
        dbf     d6,.banq
        cmp.w   #$0C00,d5
        bne.s   .palf
        move.w  #$0E00,d5       ; LOCT = 1 : quartets faibles
        bra.s   .loct
.palf:  move.w  #$106,(a1)+
        move.w  #$0C00,(a1)+
"#
        .to_string()
    } else {
        format!(
            r#"        lea     palette(pc),a0
        move.w  #$180,d2
        move.w  #{}-1,d3
.coul:  move.w  d2,(a1)+
        move.w  (a0)+,(a1)+
        addq.w  #2,d2
        dbf     d3,.coul
"#,
            e.registers
        )
    };
    let marks_code = if e.marks.is_empty() {
        String::new()
    } else {
        format!(
            r#"        lea     marks(pc),a0    ; repères : (décalage, bit) dans chaque plan
        move.w  #{n}-1,d7
.mk:    move.w  (a0)+,d0
        move.w  (a0)+,d1
        move.l  12(a4),a1
        adda.w  d0,a1
        moveq   #{mi},d4
        moveq   #{p}-1,d3
.mkp:   lsr.b   #1,d4
        bcc.s   .mk0
        or.b    d1,(a1)
        bra.s   .mkn
.mk0:   move.b  d1,d2
        not.b   d2
        and.b   d2,(a1)
.mkn:   adda.l  #{psize},a1
        dbf     d3,.mkp
        dbf     d7,.mk
"#,
            n = e.marks.len(),
            mi = e.mark_index as i8,
            p = planes,
        )
    };
    let marks_data = if e.marks.is_empty() {
        String::new()
    } else {
        let items: Vec<String> = e
            .marks
            .iter()
            .map(|&(x, y)| {
                format!(
                    "{},${:02X}",
                    u32::from(y) * bpr + u32::from(x) / 8,
                    0x80 >> (x % 8)
                )
            })
            .collect();
        format!("marks:  dc.w {}\n", items.join(","))
    };
    let mut calls = if e.blitter {
        format!(
            r#"        lea     sprite(pc),a0  ; données recopiées en mémoire Chip (blitter)
        move.l  4(a4),a1
        add.l   #{copy_at},a1
        move.l  a1,16(a4)
        move.w  #{}-1,d0
.copie: move.w  (a0)+,(a1)+
        dbf     d0,.copie
        move.w  #$8240,$96(a5)  ; DMAEN | BLTEN
"#,
            data_len / 2
        )
    } else {
        String::new()
    };
    let (source, routine_name) = if e.blitter {
        ("move.l  16(a4),a0", "amiga_blit_masked")
    } else {
        ("lea     sprite(pc),a0", "amiga_draw_masked")
    };
    for &(x, y) in e.positions {
        calls.push_str(&format!(
            "        {source}\n        move.l  12(a4),a1\n        move.w  #{x},d0\n        move.w  #{y},d1\n        move.w  #{},d2\n        move.w  #{},d3\n        move.w  #{planes},d4\n        move.w  #{bpr},d5\n        move.l  #{psize},d6\n        bsr     {routine_name}\n",
            e.words, e.height
        ));
    }
    let wait = if e.wait_mouse {
        r#".attend:
        btst    #6,$bfe001      ; bouton gauche de la souris (CIA-A)
        bne.s   .attend
        move.l  0(a4),a0
        move.l  38(a0),$80(a5)  ; gb_copinit : liste Copper du système
        move.w  d0,$88(a5)
        move.w  #$7fff,$96(a5)
        move.w  8(a4),d0
        or.w    #$8000,d0
        move.w  d0,$96(a5)      ; DMA d'origine
        move.w  10(a4),d0
        or.w    #$8000,d0
        move.w  d0,$9a(a5)      ; interruptions d'origine
        jsr     -138(a6)        ; Permit
        move.l  4(a4),a1
        move.l  #CHIP,d0
        jsr     -210(a6)        ; FreeMem
"#
    } else {
        ".boucle:\n        bra.s   .boucle\n"
    };
    format!(
        r#"; Programme Amiga d'exemple généré par l'éditeur de sprites rétro.
; Assemblage : vasmm68k_mot -Fhunkexe -nosym -o exemple exemple.s
; (exécutable AmigaDOS à lancer depuis le Shell ; code relogeable, aussi
; utilisable avec -Fbin). {mode}, {planes} bitplans, écran PAL 256 lignes,
; dessin par {routine_name}.
CHIP    equ     {chip}
COPSIZE equ     {cop}
        section code,code
start:  movem.l d1-d7/a0-a6,-(sp)
        lea     vars(pc),a4
        move.l  4.w,a6          ; ExecBase
        lea     gfxname(pc),a1
        moveq   #0,d0
        jsr     -552(a6)        ; OpenLibrary
        move.l  d0,0(a4)
        beq     .fin
        move.l  #CHIP,d0
        move.l  #$10002,d1      ; MEMF_CHIP | MEMF_CLEAR
        jsr     -198(a6)        ; AllocMem
        move.l  d0,4(a4)
        beq     .ferme
        jsr     -132(a6)        ; Forbid
        lea     $dff000,a5
        move.w  $02(a5),8(a4)   ; DMACONR
        move.w  $1c(a5),10(a4)  ; INTENAR
        move.w  #$7fff,$9a(a5)  ; interruptions coupées
        move.w  #$7fff,$96(a5)  ; DMA coupé
        move.l  4(a4),a1        ; liste Copper
        lea     regs(pc),a0
.reg:   move.l  (a0)+,d0
        beq.s   .plans
        move.l  d0,(a1)+
        bra.s   .reg
.plans: move.l  4(a4),d1
        add.l   #COPSIZE,d1
        move.l  d1,12(a4)       ; plan 0 de l'écran
        move.w  #$e0,d2         ; BPL1PTH
        moveq   #{planes}-1,d3
.bp:    move.w  d2,(a1)+
        swap    d1
        move.w  d1,(a1)+
        addq.w  #2,d2
        move.w  d2,(a1)+
        swap    d1
        move.w  d1,(a1)+
        addq.w  #2,d2
        add.l   #{psize},d1
        dbf     d3,.bp
{palette_code}        move.l  #$fffffffe,(a1)+
        move.l  12(a4),a1       ; fond : index {fill}
        moveq   #{planes}-1,d3
        move.w  #{fill},d4
.fp:    moveq   #0,d0
        lsr.w   #1,d4
        bcc.s   .f0
        moveq   #-1,d0
.f0:    move.w  #{psize}/4-1,d2
.fl:    move.l  d0,(a1)+
        dbf     d2,.fl
        dbf     d3,.fp
{marks_code}{calls}        move.l  4(a4),$80(a5)   ; COP1LC
        move.w  d0,$88(a5)      ; COPJMP1
        move.w  #$8380,$96(a5)  ; DMAEN | BPLEN | COPEN (+ BLTEN s'il est actif)
{wait}.ferme: move.l  0(a4),a1
        jsr     -414(a6)        ; CloseLibrary
.fin:   movem.l (sp)+,d1-d7/a0-a6
        moveq   #0,d0
        rts

{routine}
        even
vars:   dc.l    0,0             ; GfxBase, mémoire Chip
        dc.w    0,0             ; DMACON, INTENA d'origine
        dc.l    0               ; plan 0 de l'écran
        dc.l    0               ; données du sprite en mémoire Chip (blitter)
regs:
{regs_src}        dc.l    0
gfxname:
        dc.b    "graphics.library",0
        even
{marks_data}palette:
        incbin  "{pal}"
        even
sprite:
        incbin  "{data}"
"#,
        mode = if e.aga && e.ham {
            "AGA basse résolution HAM8"
        } else if e.aga {
            "AGA basse résolution"
        } else if e.hires {
            "OCS haute résolution"
        } else if e.ham {
            "OCS basse résolution HAM6"
        } else if planes == 6 {
            "OCS basse résolution Extra Half-Brite"
        } else {
            "OCS basse résolution"
        },
        fill = e.fill,
        routine = if e.blitter {
            AMIGA_BLIT_MASKED
        } else {
            AMIGA_DRAW_MASKED
        },
        pal = e.palette,
        data = e.data,
    )
}

/// Routines 68008 du Sinclair QL (vasm `vasmm68k_mot -m68008`), format
/// `ql-linear` (MODE 4 et MODE 8) :
///
/// - **`ql_scr_addr`** : `D0.W` = ligne (0–255), `D1.W` = colonne de mot
///   (0–63) → `A1` = `$20000 + 128 × D0 + 2 × D1`. Préserve `D0`, `D1`.
/// - **`ql_draw_masked`** : `A0` = données d'une frame (mot de masque, mot
///   de données, …), `A1` = adresse du mot en haut à gauche, `D2.W` =
///   largeur en mots, `D3.W` = hauteur ; pour chaque mot : `écran = (écran
///   AND masque) OR données`. Tous les registres sont préservés. Pile :
///   28 octets.
/// - **Positionnement** : au mot près (8 points en MODE 4, 4 en MODE 8), à
///   la ligne près. Aucun découpage : le sprite doit tenir dans l'écran.
pub const QL_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; ql_draw_masked : sprite masqué au format ql-linear, Sinclair QL (MODE 4 et 8).
;   CPU 68008, assembleur vasm (vasmm68k_mot -m68008, syntaxe Motorola).
;   Entrée : A0 = données (mot de masque, mot de données, ...)
;            A1 = adresse du mot en haut à gauche (voir ql_scr_addr)
;            D2.W = largeur en mots   D3.W = hauteur (lignes)
;   Écran : (écran AND masque) OR données, mot par mot ; 128 octets par ligne.
;   Registres préservés.
; ---------------------------------------------------------------------------
ql_draw_masked:
        movem.l d0/d3-d4/a0-a2,-(sp)
        subq.w  #1,d3
.ligne: movea.l a1,a2
        move.w  d2,d4
        subq.w  #1,d4
.mot:   move.w  (a1),d0
        and.w   (a0)+,d0        ; masque : 1 = conserver l'écran
        or.w    (a0)+,d0        ; données codées comme l'écran du mode
        move.w  d0,(a1)+
        dbf     d4,.mot
        lea     128(a2),a1      ; ligne suivante
        dbf     d3,.ligne
        movem.l (sp)+,d0/d3-d4/a0-a2
        rts

; ql_scr_addr : D0.W = ligne 0-255, D1.W = colonne de mot 0-63
;   -> A1 = $20000 + 128 D0 + 2 D1. Préserve D0, D1.
ql_scr_addr:
        movem.l d0-d1,-(sp)
        and.l   #$FF,d0
        lsl.l   #7,d0
        and.l   #$3F,d1
        add.l   d1,d1
        add.l   d1,d0
        lea     $20000,a1
        adda.l  d0,a1
        movem.l (sp)+,d0-d1
        rts
"#;

/// Paramètres du programme d'exemple du Sinclair QL.
#[derive(Debug, Clone)]
pub struct QlExample<'a> {
    /// Fichier `ql-linear` ; seule la première frame (`words × height × 4`
    /// octets) est incluse.
    pub data: &'a str,
    /// Valeur de `MC_STAT` (`$18063`) : `$00` = MODE 4, `$08` = MODE 8.
    pub mc_stat: u8,
    /// Mot de remplissage de tout l'écran.
    pub fill: u16,
    /// Largeur du sprite en mots.
    pub words: u16,
    /// Hauteur en lignes.
    pub height: u16,
    /// Positions (ligne, colonne de mot).
    pub positions: &'a [(u16, u16)],
}

impl QlExample<'_> {
    /// Octets de la première frame dans le fichier de données.
    pub fn frame_len(&self) -> u32 {
        4 * u32::from(self.words) * u32::from(self.height)
    }
}

/// Programme d'exemple du Sinclair QL : code **relogeable** (adressage relatif
/// au PC), à assembler par `vasmm68k_mot -m68008 -Fbin`, à charger par le
/// BASIC dans une zone réservée et à appeler : `a=RESPR(taille) : LBYTES
/// mdv1_exemple_bin,a : CALL a`. Il passe en mode superviseur (`TRAP #0` de
/// QDOS), masque les interruptions (QDOS ne redessine plus rien), écrit
/// `MC_STAT`, remplit l'écran (`$20000`–`$27FFF`) de `fill`, affiche le
/// sprite aux positions demandées et boucle sans fin.
pub fn ql_example(e: &QlExample<'_>) -> String {
    let mut calls = String::new();
    for &(y, col) in e.positions {
        calls.push_str(&format!(
            "        lea     sprite(pc),a0\n        move.w  #{y},d0\n        move.w  #{col},d1\n        bsr     ql_scr_addr\n        move.w  #{},d2\n        move.w  #{},d3\n        bsr     ql_draw_masked\n",
            e.words, e.height
        ));
    }
    format!(
        r#"; Programme Sinclair QL d'exemple généré par l'éditeur de sprites rétro.
; CPU 68008, vasm : vasmm68k_mot -m68008 -Fbin -o exemple_bin exemple.s
; Code relogeable ; il écrit lui-même MC_STAT (un MODE préalable garde QDOS
; dans le même mode). Depuis le BASIC :
;   a=RESPR({size}) : LBYTES mdv1_exemple_bin,a : CALL a
start:  trap    #0              ; QDOS : mode superviseur
        ori.w   #$0700,sr       ; interruptions masquées
        move.b  #${mc:02X},$18063     ; MC_STAT : mode d'affichage
        lea     $20000,a1       ; fond : 32 Ko
        move.w  #16383,d0
        move.w  #${fill:04X},d1
.fond:  move.w  d1,(a1)+
        dbf     d0,.fond
{calls}.fin:   bra.s   .fin

{routine}
        even
sprite: incbin  "{data}",0,{frame_len}
"#,
        size = 1024 + e.frame_len(),
        mc = e.mc_stat,
        fill = e.fill,
        routine = QL_DRAW_MASKED,
        data = e.data,
        frame_len = e.frame_len(),
    )
}

/// Routines 65816 de l'Apple IIGS (cc65 : `ca65`, syntaxe 65816 avec
/// `.p816`), format `gs-shr` (super haute résolution 320×200). Variables en
/// **page directe** (le programme met `D = 0`) : `GS_ECRAN` (3 octets,
/// adresse longue), `GS_LARGEUR`, `GS_HAUTEUR`, `GS_COMPTE` (2 octets).
///
/// - **`gs_scr_addr`** : mode natif, `A` sur 16 bits = ligne (0–199), `Y` sur
///   16 bits = colonne d'octet (0–159) → `GS_ECRAN` = `$E1:2000 + 160 ×
///   ligne + colonne`. Détruit `A`, `GS_COMPTE`.
/// - **`gs_draw_masked`** : mode natif, `X` = adresse des données dans la
///   banque de données (`DB`), `GS_ECRAN` = adresse longue de l'octet en haut
///   à gauche, `GS_LARGEUR` = largeur en octets, `GS_HAUTEUR` = hauteur ;
///   pour chaque octet : `écran = (écran AND masque) OR données`. Préserve
///   les largeurs de registres (`PHP`/`PLP`) ; détruit `A`, `X`, `Y`,
///   `GS_ECRAN`, `GS_COMPTE`. Pile : 3 octets.
/// - **Positionnement** : à l'octet près (2 points), à la ligne près. Aucun
///   découpage. NEWVIDEO (`$C029`) doit déjà valoir `$C1`.
pub const GS_DRAW_MASKED: &str = r#"; ---------------------------------------------------------------------------
; gs_draw_masked : sprite masqué au format gs-shr, Apple IIGS (super haute
;   résolution 320x200). CPU 65816, assembleur ca65 (cc65).
;   Variables en page directe : GS_ECRAN (3 octets, adresse longue $E1xxxx),
;   GS_LARGEUR, GS_HAUTEUR, GS_COMPTE (2 octets).
;   Entrée (mode natif) : X = adresse des données (masque, données par octet)
;   dans la banque de données ; GS_ECRAN = octet en haut à gauche.
;   Écran : (écran AND masque) OR données ; 160 octets par ligne.
;   Détruit : A, X, Y, GS_ECRAN, GS_COMPTE. Largeurs M/X restaurées.
; ---------------------------------------------------------------------------
GS_ECRAN   = $F0
GS_LARGEUR = $F3
GS_HAUTEUR = $F5
GS_COMPTE  = $F7

gs_draw_masked:
        php
        sep #$20                ; A sur 8 bits
        rep #$10                ; X, Y sur 16 bits
        .a8
        .i16
        ldy GS_HAUTEUR
        sty GS_COMPTE
@ligne: ldy #0
@octet: lda [GS_ECRAN],y
        and a:$0000,x           ; masque : $F = point transparent
        ora a:$0001,x           ; données
        sta [GS_ECRAN],y
        inx
        inx
        iny
        cpy GS_LARGEUR
        bne @octet
        rep #$20
        .a16
        lda GS_ECRAN
        clc
        adc #160                ; ligne suivante (même banque)
        sta GS_ECRAN
        sep #$20
        .a8
        ldy GS_COMPTE
        dey
        sty GS_COMPTE
        bne @ligne
        plp
        rts

; gs_scr_addr : mode natif, A (16 bits) = ligne 0-199, Y (16 bits) = colonne
;   d'octet 0-159 -> GS_ECRAN = $E1:2000 + 160 ligne + colonne.
gs_scr_addr:
        php
        rep #$30
        .a16
        .i16
        asl a
        asl a
        asl a
        asl a
        asl a                   ; 32 ligne
        sta GS_COMPTE
        asl a
        asl a                   ; 128 ligne
        clc
        adc GS_COMPTE
        adc #$2000
        sta GS_ECRAN
        tya
        clc
        adc GS_ECRAN
        sta GS_ECRAN
        sep #$20
        .a8
        lda #$E1
        sta GS_ECRAN+2
        plp
        rts
"#;

/// Routines 65816 de l'Apple IIGS pour le mode à **palette par ligne**
/// (format `gs-shr` de `sw-shr320-scb`, cc65 `ca65`), à assembler **après**
/// [`GS_DRAW_MASKED`] (mêmes variables en page directe, plus `GS_SCB`,
/// 3 octets en `$F9`).
///
/// - **`gs_scb_addr`** : mode natif, `A` sur 16 bits = ligne (0–199) →
///   `GS_SCB` = `$E1:9D00 + ligne`. Préserve les largeurs de registres.
/// - **`gs_draw_scb`** : comme `gs_draw_masked` (`X` = données, `GS_ECRAN`,
///   `GS_LARGEUR`, `GS_HAUTEUR`), avec en plus `GS_SCB` = SCB de la première
///   ligne ; pour chaque ligne, l'octet de ligne est écrit tel quel dans le
///   SCB (numéro de palette en mode 320 ; `$20` = remplissage, palette 0 ;
///   `$80` = mode 640, palette 0)
///   sauf s'il vaut `$FF`,
///   puis les points sont affichés. Détruit `A`, `X`, `Y`, `GS_ECRAN`,
///   `GS_SCB`, `GS_COMPTE`. Pile : 3 octets.
pub const GS_DRAW_SCB: &str = r#"; ---------------------------------------------------------------------------
; gs_draw_scb : sprite masqué à palette par ligne (format gs-shr, mode
;   sw-shr320-scb), Apple IIGS. CPU 65816, ca65. À assembler après
;   gs_draw_masked (variables GS_ECRAN, GS_LARGEUR, GS_HAUTEUR, GS_COMPTE).
;   GS_SCB (3 octets, $F9) = adresse longue du SCB de la première ligne.
;   Par ligne : octet de SCB (palette ; $20 = remplissage ; $80 = mode 640 ; $FF = ligne
;   vide, SCB non touché), puis
;   (masque, données) par octet ; écran = (écran AND masque) OR données.
;   Détruit : A, X, Y, GS_ECRAN, GS_SCB, GS_COMPTE. Largeurs M/X restaurées.
; ---------------------------------------------------------------------------
GS_SCB     = $F9

gs_draw_scb:
        php
        sep #$20                ; A sur 8 bits
        rep #$10                ; X, Y sur 16 bits
        .a8
        .i16
        ldy GS_HAUTEUR
        sty GS_COMPTE
@ligne: lda a:$0000,x           ; palette de la ligne
        inx
        cmp #$FF
        beq @points             ; ligne vide : SCB conservé
        sta [GS_SCB]            ; SCB = octet de ligne : palette, $20 remplissage, $80 mode 640
@points:
        ldy #0
@octet: lda [GS_ECRAN],y
        and a:$0000,x           ; masque : $F = point transparent
        ora a:$0001,x           ; données
        sta [GS_ECRAN],y
        inx
        inx
        iny
        cpy GS_LARGEUR
        bne @octet
        rep #$20
        .a16
        lda GS_ECRAN
        clc
        adc #160                ; ligne suivante (même banque)
        sta GS_ECRAN
        inc GS_SCB              ; SCB suivant (mot de page directe)
        sep #$20
        .a8
        ldy GS_COMPTE
        dey
        sty GS_COMPTE
        bne @ligne
        plp
        rts

; gs_scb_addr : mode natif, A (16 bits) = ligne 0-199 -> GS_SCB = $E1:9D00 + ligne.
gs_scb_addr:
        php
        rep #$30
        .a16
        .i16
        clc
        adc #$9D00
        sta GS_SCB
        sep #$20
        .a8
        lda #$E1
        sta GS_SCB+2
        plp
        rts
"#;

/// Configuration `ld65` du programme d'exemple de l'Apple IIGS : binaire
/// brut chargé en `$00:2000` (`ld65 -C exemple.cfg -o exemple.bin
/// exemple.o`).
pub const GS_LD65_CFG: &str = "MEMORY { RAM: start = $2000, size = $9000, file = %O; }\nSEGMENTS { CODE: load = RAM, type = rw; }\n";

/// Taille maximale (octets) de la frame que contient le programme d'exemple
/// : programme et données restent dans `$00:2000`–`$00:AFFF`, sous les
/// entrées-sorties de `$C000` (le code occupe moins de 400 octets).
pub const GS_BIN_FRAME_MAX: usize = 36_000;

/// Paramètres du programme d'exemple de l'Apple IIGS.
#[derive(Debug, Clone)]
pub struct GsExample<'a> {
    /// Fichier `gs-shr` ; seule la première frame est incluse.
    pub data: &'a str,
    /// Fichier de palette (32 octets, palette 0).
    pub palette: &'a str,
    /// Mot de remplissage de l'écran (deux octets répétés).
    pub fill: u16,
    /// Largeur du sprite en octets.
    pub width_bytes: u16,
    /// Hauteur en lignes.
    pub height: u16,
    /// Positions (ligne, colonne d'octet).
    pub positions: &'a [(u16, u16)],
    /// Palette par ligne (`sw-shr320-scb`) : données avec un octet de
    /// palette par ligne, 16 palettes (512 octets) copiées, routine
    /// [`GS_DRAW_SCB`] ; sinon palette 0 seule et `gs_draw_masked`.
    pub scb: bool,
}

impl GsExample<'_> {
    /// Octets de la première frame dans le fichier de données.
    pub fn frame_len(&self) -> u32 {
        let line = 2 * u32::from(self.width_bytes) + u32::from(self.scb);
        line * u32::from(self.height)
    }
}

/// Programme d'exemple de l'Apple IIGS : binaire brut pour `$00:2000`
/// (`ca65 exemple.s && ld65 -C exemple.cfg -o exemple.bin exemple.o`). Il
/// masque les interruptions, passe en mode natif, met la banque de données
/// à 0 et `D = 0`, écrit NEWVIDEO (`$C1` : super haute résolution, mémoire
/// linéaire) **avant** toute écriture en `$E1:2000`, remplit l'image de
/// `fill`, met les 200 SCB à 0 (palette 0, mode 320), copie la palette 0
/// (les 16 palettes avec [`GsExample::scb`]), affiche le sprite aux
/// positions demandées et boucle sans fin. À lancer en `$00:2000` (par
/// exemple depuis le moniteur : `2000G`, après chargement).
pub fn gs_example(e: &GsExample<'_>) -> String {
    let mut calls = String::new();
    for &(y, col) in e.positions {
        let scb = if e.scb {
            format!("        lda #{y}\n        jsr gs_scb_addr\n")
        } else {
            String::new()
        };
        calls.push_str(&format!(
            "        lda #{y}\n        ldy #{col}\n        jsr gs_scr_addr\n{scb}        lda #{}\n        sta z:GS_LARGEUR\n        lda #{}\n        sta z:GS_HAUTEUR\n        ldx #sprite\n        jsr {}\n",
            e.width_bytes,
            e.height,
            if e.scb { "gs_draw_scb" } else { "gs_draw_masked" }
        ));
    }
    let pal_len = if e.scb { 512 } else { 32 };
    let routine = if e.scb {
        format!("{GS_DRAW_MASKED}\n{GS_DRAW_SCB}")
    } else {
        GS_DRAW_MASKED.to_owned()
    };
    format!(
        r#"; Programme Apple IIGS d'exemple généré par l'éditeur de sprites rétro.
; CPU 65816, cc65 : ca65 exemple.s && ld65 -C exemple.cfg -o exemple.bin exemple.o
; Binaire brut à charger et lancer en $00:2000.
        .p816
        .smart -
start:  sei
        clc
        xce                     ; mode natif
        phk
        plb                     ; banque de données = banque du programme
        pea $0000
        pld                     ; page directe en $0000
        sep #$30
        .a8
        .i8
        lda #$C1                ; NEWVIDEO : SHR + mémoire linéaire, AVANT l'image
        sta $E0C029
        rep #$30
        .a16
        .i16
        ldx #0                  ; image : 32 000 octets en $E1:2000
        lda #${fill:04X}
fond:   sta $E12000,x
        inx
        inx
        cpx #32000
        bne fond
        ldx #0                  ; SCB : palette 0, mode 320, sans remplissage
        lda #0
scb:    sta $E19D00,x
        inx
        inx
        cpx #200
        bne scb
        ldx #0                  ; palettes
pal:    lda palette,x
        sta $E19E00,x
        inx
        inx
        cpx #{pal_len}
        bne pal
{calls}fin:    bra fin

{routine}
palette:
        .incbin "{palette}", 0, {pal_len}
sprite:
        .incbin "{data}", 0, {frame_len}
"#,
        fill = e.fill,
        palette = e.palette,
        data = e.data,
        frame_len = e.frame_len(),
    )
}

/// Routine 6502 de l'Apple //e (vasm `vasm6502_oldstyle`), format `a2-hgr`
/// (haute résolution, page 1). Le texte comprend la table des adresses des
/// 192 lignes (`a2_lo`, `a2_hi`, voir
/// `sprite_hardware::profiles::apple2::hgr_line_address`).
///
/// - **`a2_draw_masked`** : page zéro `$F0/$F1` = données d'une frame,
///   `$F2` = ligne (0–191), `$F3` = colonne d'octet (0–39, **paire** pour
///   garder les couleurs), `$F4` = largeur en octets, `$F5` = hauteur ; par
///   ligne : `écran = (écran AND masque) OR données` (masques puis données de
///   la ligne). Détruit `A`, `X`, `Y`, `$F0`–`$FB`.
/// - **Positionnement** : à 2 octets près (7 points logiques, 14 points de
///   l'écran), à la ligne près. Aucun découpage.
pub fn a2_draw_routine() -> String {
    let table = |hi: bool| -> String {
        (0..192u32)
            .map(|y| {
                let a = sprite_hardware::profiles::apple2::hgr_line_address(y);
                format!("${:02X}", if hi { a >> 8 } else { a & 0xFF })
            })
            .collect::<Vec<_>>()
            .chunks(16)
            .map(|c| format!("        byte {}\n", c.join(",")))
            .collect()
    };
    format!(
        r#"; ---------------------------------------------------------------------------
; a2_draw_masked : sprite haute résolution masqué (format a2-hgr), Apple //e.
;   CPU 6502, vasm6502_oldstyle. Page 1 de la haute résolution ($2000).
;   Entrée (page zéro) : $F0/$F1 = données d'une frame (par ligne : masques
;   puis données), $F2 = ligne 0-191, $F3 = colonne d'octet (paire),
;   $F4 = largeur en octets, $F5 = hauteur.
;   Écran : (écran AND masque) OR données. Détruit A, X, Y, $F0-$FB.
; ---------------------------------------------------------------------------
a2_draw_masked:
        lda $F5
        sta $F6                 ; compteur de lignes
a2dm_ligne:
        ldx $F2                 ; adresse de la ligne + colonne -> $FA/$FB
        clc
        lda a2_lo,x
        adc $F3
        sta $FA
        lda a2_hi,x
        adc #0
        sta $FB
        clc                     ; $F8/$F9 = données (après les masques)
        lda $F0
        adc $F4
        sta $F8
        lda $F1
        adc #0
        sta $F9
        ldy #0
a2dm_octet:
        lda ($FA),y
        and ($F0),y             ; masque
        ora ($F8),y             ; données
        sta ($FA),y
        iny
        cpy $F4
        bne a2dm_octet
        clc                     ; ligne suivante des données
        lda $F8
        adc $F4
        sta $F0
        lda $F9
        adc #0
        sta $F1
        inc $F2
        dec $F6
        bne a2dm_ligne
        rts

; Adresses des 192 lignes de la page 1 (octets bas, puis hauts).
a2_lo:
{lo}a2_hi:
{hi}"#,
        lo = table(false),
        hi = table(true),
    )
}

/// Taille maximale (octets) de la frame que contient le programme d'exemple
/// de l'Apple //e : programme et données dans `$6000`–`$BEFF` (le code et
/// les tables occupent moins de 700 octets).
pub const A2_BIN_FRAME_MAX: usize = 23_000;

/// Paramètres du programme d'exemple de l'Apple //e.
#[derive(Debug, Clone)]
pub struct A2Example<'a> {
    /// Fichier `a2-hgr` ; seule la première frame est incluse.
    pub data: &'a str,
    /// Octets de fond des colonnes paires et impaires.
    pub fill: (u8, u8),
    /// Largeur du sprite en octets.
    pub width_bytes: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne d'octet paire).
    pub positions: &'a [(u8, u8)],
}

impl A2Example<'_> {
    /// Octets de la première frame dans le fichier de données.
    pub fn frame_len(&self) -> u32 {
        2 * u32::from(self.width_bytes) * u32::from(self.height)
    }
}

/// Programme d'exemple de l'Apple //e : binaire brut pour `$6000` (vasm
/// `vasm6502_oldstyle -Fbin`, à lancer par `6000G` depuis le moniteur ou
/// `CALL 24576` depuis le BASIC). Il masque les interruptions, remplit la
/// page 1 de la haute résolution (`$2000`–`$3FFF`) des octets de fond,
/// coupe 80STORE, 80 colonnes et la double haute résolution, passe en
/// graphique plein écran haute résolution page 1, affiche le sprite aux
/// positions demandées et boucle sans fin.
pub fn a2_example(e: &A2Example<'_>) -> String {
    let mut calls = String::new();
    for &(y, col) in e.positions {
        calls.push_str(&format!(
            "        lda #<sprite\n        sta $F0\n        lda #>sprite\n        sta $F1\n        lda #{y}\n        sta $F2\n        lda #{col}\n        sta $F3\n        lda #{}\n        sta $F4\n        lda #{}\n        sta $F5\n        jsr a2_draw_masked\n",
            e.width_bytes, e.height
        ));
    }
    format!(
        r#"; Programme Apple //e d'exemple généré par l'éditeur de sprites rétro.
; CPU 6502, vasm : vasm6502_oldstyle -Fbin -o exemple.bin exemple.s
; Binaire brut à charger et lancer en $6000 (6000G, ou CALL 24576).
        org $6000
start:  sei
        lda #$00                ; fond : page 1 ($2000-$3FFF)
        sta $FA
        lda #$20
        sta $FB
        ldy #0
fond:   lda #${f0:02X}
        sta ($FA),y
        iny
        lda #${f1:02X}
        sta ($FA),y
        iny
        bne fond
        inc $FB
        lda $FB
        cmp #$40
        bne fond
        sta $C000               ; 80STORE coupé
        sta $C00C               ; 80 colonnes coupé
        sta $C05F               ; AN3 : double haute résolution coupée
        lda $C050               ; graphique
        lda $C052               ; plein écran
        lda $C054               ; page 1
        lda $C057               ; haute résolution
{calls}fin:    jmp fin

{routine}
sprite:
        incbin "{data}",0,{frame_len}
"#,
        f0 = e.fill.0,
        f1 = e.fill.1,
        routine = a2_draw_routine(),
        data = e.data,
        frame_len = e.frame_len(),
    )
}

/// Routine 6502 de l'Apple //e pour la basse et la double basse résolution
/// (vasm `vasm6502_oldstyle`), format `a2-lores`, page texte 1. Le texte
/// comprend la table des 24 adresses de rangée (`a2_txt_lo`, `a2_txt_hi`).
///
/// - **`a2_lores_draw`** : page zéro `$F0/$F1` = données d'une frame, `$F2` =
///   rangée de texte (0–23), `$F3` = colonne d'octet (0–39), `$F4` = largeur
///   en octets (colonnes), `$F5` = hauteur en rangées, `$F6` = 0 (LGR) ou 1
///   (DLGR). Par rangée : `écran = (écran AND masque) OR données` ; en DLGR,
///   d'abord le plan de la mémoire auxiliaire, atteint par **`80STORE` +
///   `PAGE2`** (`$C001`, `$C055` : seule la page texte bascule, en lecture et
///   en écriture, les données restant lues en mémoire principale), puis
///   `PAGE1` (`$C054`) et le plan principal. Laisse `80STORE` actif en DLGR.
///   Détruit `A`, `X`, `Y`, `$F0`–`$FB`.
/// - **Positionnement** : à l'octet près (1 bloc en LGR, 2 en DLGR), à la
///   rangée près (2 blocs). Aucun découpage.
pub fn a2_lores_routine() -> String {
    let table = |hi: bool| -> String {
        let v: Vec<String> = (0..24u32)
            .map(|r| {
                let a = sprite_hardware::profiles::apple2::text_row_address(r);
                format!("${:02X}", if hi { a >> 8 } else { a & 0xFF })
            })
            .collect();
        v.chunks(12)
            .map(|c| format!("        byte {}\n", c.join(",")))
            .collect()
    };
    format!(
        r#"; ---------------------------------------------------------------------------
; a2_lores_draw : sprite basse résolution masqué (format a2-lores), Apple //e.
;   CPU 6502, vasm6502_oldstyle. Page texte 1 ($0400), LGR ou DLGR.
;   Entrée (page zéro) : $F0/$F1 = données d'une frame, $F2 = rangée 0-23,
;   $F3 = colonne d'octet, $F4 = largeur en octets, $F5 = hauteur en
;   rangées, $F6 = 0 (LGR) ou 1 (DLGR : plan auxiliaire puis principal).
;   Écran : (écran AND masque) OR données. Détruit A, X, Y, $F0-$FB.
; ---------------------------------------------------------------------------
a2_lores_draw:
        lda $F5
        sta $F7                 ; compteur de rangées
a2l_rangee:
        ldx $F2                 ; adresse de la rangée + colonne -> $FA/$FB
        clc
        lda a2_txt_lo,x
        adc $F3
        sta $FA
        lda a2_txt_hi,x
        adc #0
        sta $FB
        lda $F6
        beq a2l_principal
        sta $C001               ; 80STORE : PAGE2 choisit la page texte
        sta $C055               ; PAGE2 : page texte en mémoire auxiliaire
        jsr a2l_plan
        sta $C054               ; PAGE1 : page texte en mémoire principale
a2l_principal:
        jsr a2l_plan
        inc $F2
        dec $F7
        bne a2l_rangee
        rts

; a2l_plan : masques en ($F0), données en ($F0) + largeur ; écran en ($FA) ;
;   avance $F0/$F1 de 2 x largeur.
a2l_plan:
        clc
        lda $F0
        adc $F4
        sta $F8
        lda $F1
        adc #0
        sta $F9
        ldy #0
a2l_octet:
        lda ($FA),y
        and ($F0),y             ; masque
        ora ($F8),y             ; données
        sta ($FA),y
        iny
        cpy $F4
        bne a2l_octet
        clc
        lda $F8
        adc $F4
        sta $F0
        lda $F9
        adc #0
        sta $F1
        rts

; Adresses des 24 rangées de la page texte 1 (octets bas, puis hauts).
a2_txt_lo:
{lo}a2_txt_hi:
{hi}"#,
        lo = table(false),
        hi = table(true),
    )
}

/// Paramètres du programme d'exemple basse résolution de l'Apple //e.
#[derive(Debug, Clone)]
pub struct A2LoresExample<'a> {
    /// Fichier `a2-lores` ; seule la première frame est incluse.
    pub data: &'a str,
    /// Double basse résolution (sinon LGR).
    pub double: bool,
    /// Octet de fond (deux blocs) des mémoires principale et auxiliaire.
    pub fill: (u8, u8),
    /// Largeur en octets (colonnes).
    pub width_bytes: u8,
    /// Hauteur en rangées de texte.
    pub rows: u8,
    /// Positions (rangée, colonne d'octet).
    pub positions: &'a [(u8, u8)],
}

impl A2LoresExample<'_> {
    /// Octets de la première frame dans le fichier de données.
    pub fn frame_len(&self) -> u32 {
        2 * u32::from(self.width_bytes) * u32::from(self.rows) * if self.double { 2 } else { 1 }
    }
}

/// Programme d'exemple basse résolution de l'Apple //e : binaire brut pour
/// `$6000` (vasm `vasm6502_oldstyle -Fbin`, `6000G` ou `CALL 24576`). Il
/// masque les interruptions, remplit la page texte 1 (et sa copie en
/// mémoire auxiliaire en DLGR, par `80STORE` + `PAGE2`), passe en graphique
/// plein écran basse résolution page 1 (DLGR : 80 colonnes et double
/// résolution, `$C00D`, `$C05E`), affiche le sprite aux positions demandées
/// et boucle sans fin.
pub fn a2_lores_example(e: &A2LoresExample<'_>) -> String {
    let mut calls = String::new();
    for &(r, col) in e.positions {
        calls.push_str(&format!(
            "        lda #<sprite\n        sta $F0\n        lda #>sprite\n        sta $F1\n        lda #{r}\n        sta $F2\n        lda #{col}\n        sta $F3\n        lda #{}\n        sta $F4\n        lda #{}\n        sta $F5\n        lda #{}\n        sta $F6\n        jsr a2_lores_draw\n",
            e.width_bytes,
            e.rows,
            u8::from(e.double)
        ));
    }
    let fill_aux = if e.double {
        format!(
            "        sta $C001               ; 80STORE\n        sta $C055               ; PAGE2 : page texte auxiliaire\n        lda #${:02X}\n        jsr remplit\n        sta $C054               ; PAGE1\n",
            e.fill.1
        )
    } else {
        String::new()
    };
    let mode = if e.double {
        "        sta $C00D               ; 80 colonnes\n        sta $C05E               ; AN3 : double résolution\n"
    } else {
        "        sta $C000               ; 80STORE coupé\n        sta $C00C               ; 80 colonnes coupé\n        sta $C05F               ; AN3 : double résolution coupée\n"
    };
    format!(
        r#"; Programme Apple //e d'exemple (basse résolution) généré par l'éditeur de
; sprites rétro. CPU 6502, vasm : vasm6502_oldstyle -Fbin -o exemple.bin exemple.s
; Binaire brut à charger et lancer en $6000 (6000G, ou CALL 24576).
        org $6000
start:  sei
        lda #${f0:02X}                ; fond de la page texte principale
        jsr remplit
{fill_aux}{mode}        lda $C050               ; graphique
        lda $C052               ; plein écran
        lda $C054               ; page 1
        lda $C056               ; basse résolution
{calls}fin:    jmp fin

; remplit : A = octet de fond -> $0400-$07FF (page texte visible).
remplit:
        ldx #$04
        stx $FB
        ldy #0
        sty $FA
rmp:    sta ($FA),y
        iny
        bne rmp
        inc $FB
        ldx $FB
        cpx #$08
        bne rmp
        rts

{routine}
sprite:
        incbin "{data}",0,{frame_len}
"#,
        f0 = e.fill.0,
        routine = a2_lores_routine(),
        data = e.data,
        frame_len = e.frame_len(),
    )
}

/// Routine 6502 de l'Apple //e pour la double haute résolution (vasm
/// `vasm6502_oldstyle`), format `a2-dhgr`, page 1. Le texte comprend la table
/// des 192 adresses de ligne (`a2d_lo`, `a2d_hi`).
///
/// - **`a2_dhgr_draw`** : page zéro `$F0/$F1` = données d'une frame, `$F2` =
///   ligne (0–191), `$F3` = colonne (0–39, **paire** pour garder les
///   couleurs), `$F4` = largeur en colonnes, `$F5` = hauteur ; par ligne,
///   plan de la mémoire auxiliaire (atteint par `80STORE` + `HIRES` +
///   `PAGE2`, `$C001`, `$C055` : seule la page haute résolution bascule)
///   puis `PAGE1` (`$C054`) et plan principal ; `écran = (écran AND masque)
///   OR données`. Suppose `HIRES` actif ; laisse `80STORE` actif. Détruit
///   `A`, `X`, `Y`, `$F0`–`$FB`.
/// - **Positionnement** : à 2 colonnes près (7 points logiques), à la ligne
///   près. Aucun découpage.
pub fn a2_dhgr_routine() -> String {
    let table = |hi: bool| -> String {
        let v: Vec<String> = (0..192u32)
            .map(|y| {
                let a = sprite_hardware::profiles::apple2::hgr_line_address(y);
                format!("${:02X}", if hi { a >> 8 } else { a & 0xFF })
            })
            .collect();
        v.chunks(16)
            .map(|c| format!("        byte {}\n", c.join(",")))
            .collect()
    };
    format!(
        r#"; ---------------------------------------------------------------------------
; a2_dhgr_draw : sprite double haute résolution masqué (format a2-dhgr),
;   Apple //e avec carte 80 colonnes étendue. CPU 6502, vasm6502_oldstyle.
;   Entrée (page zéro) : $F0/$F1 = données d'une frame, $F2 = ligne 0-191,
;   $F3 = colonne paire, $F4 = largeur en colonnes, $F5 = hauteur.
;   Par ligne : plan auxiliaire (80STORE + PAGE2) puis principal.
;   Écran : (écran AND masque) OR données. Détruit A, X, Y, $F0-$FB.
; ---------------------------------------------------------------------------
a2_dhgr_draw:
        lda $F5
        sta $F7                 ; compteur de lignes
a2d_ligne:
        ldx $F2                 ; adresse de la ligne + colonne -> $FA/$FB
        clc
        lda a2d_lo,x
        adc $F3
        sta $FA
        lda a2d_hi,x
        adc #0
        sta $FB
        sta $C001               ; 80STORE : PAGE2 choisit la page haute résolution
        sta $C055               ; PAGE2 : mémoire auxiliaire
        jsr a2d_plan
        sta $C054               ; PAGE1 : mémoire principale
        jsr a2d_plan
        inc $F2
        dec $F7
        bne a2d_ligne
        rts

; a2d_plan : masques en ($F0), données en ($F0) + largeur ; écran en ($FA) ;
;   avance $F0/$F1 de 2 x largeur.
a2d_plan:
        clc
        lda $F0
        adc $F4
        sta $F8
        lda $F1
        adc #0
        sta $F9
        ldy #0
a2d_octet:
        lda ($FA),y
        and ($F0),y             ; masque
        ora ($F8),y             ; données
        sta ($FA),y
        iny
        cpy $F4
        bne a2d_octet
        clc
        lda $F8
        adc $F4
        sta $F0
        lda $F9
        adc #0
        sta $F1
        rts

; Adresses des 192 lignes de la page 1 (octets bas, puis hauts).
a2d_lo:
{lo}a2d_hi:
{hi}"#,
        lo = table(false),
        hi = table(true),
    )
}

/// Paramètres du programme d'exemple double haute résolution de l'Apple //e.
#[derive(Debug, Clone)]
pub struct A2DhgrExample<'a> {
    /// Fichier `a2-dhgr` ; seule la première frame est incluse.
    pub data: &'a str,
    /// Octets de fond des mémoires principale et auxiliaire.
    pub fill: (u8, u8),
    /// Largeur en colonnes.
    pub columns: u8,
    /// Hauteur en lignes.
    pub height: u8,
    /// Positions (ligne, colonne paire).
    pub positions: &'a [(u8, u8)],
}

impl A2DhgrExample<'_> {
    /// Octets de la première frame dans le fichier de données.
    pub fn frame_len(&self) -> u32 {
        4 * u32::from(self.columns) * u32::from(self.height)
    }
}

/// Programme d'exemple double haute résolution de l'Apple //e : binaire brut
/// pour `$6000` (vasm `vasm6502_oldstyle -Fbin`). Il masque les
/// interruptions, active `80STORE` et `HIRES`, remplit la page 1 des
/// mémoires auxiliaire (par `PAGE2`) et principale, passe en double haute
/// résolution plein écran (80 colonnes `$C00D`, `AN3` coupé `$C05E`,
/// graphique, page 1), affiche le sprite aux positions demandées et boucle.
pub fn a2_dhgr_example(e: &A2DhgrExample<'_>) -> String {
    let mut calls = String::new();
    for &(y, col) in e.positions {
        calls.push_str(&format!(
            "        lda #<sprite\n        sta $F0\n        lda #>sprite\n        sta $F1\n        lda #{y}\n        sta $F2\n        lda #{col}\n        sta $F3\n        lda #{}\n        sta $F4\n        lda #{}\n        sta $F5\n        jsr a2_dhgr_draw\n",
            e.columns, e.height
        ));
    }
    format!(
        r#"; Programme Apple //e d'exemple (double haute résolution) généré par
; l'éditeur de sprites rétro. CPU 6502, carte 80 colonnes étendue.
; vasm : vasm6502_oldstyle -Fbin -o exemple.bin exemple.s
; Binaire brut à charger et lancer en $6000 (6000G, ou CALL 24576).
        org $6000
start:  sei
        sta $C001               ; 80STORE
        lda $C057               ; HIRES (80STORE + PAGE2 vise la page HGR)
        sta $C055               ; PAGE2 : page 1 de la mémoire auxiliaire
        lda #${fa:02X}
        jsr remplit
        sta $C054               ; PAGE1 : mémoire principale
        lda #${fm:02X}
        jsr remplit
        sta $C00D               ; 80 colonnes
        sta $C05E               ; AN3 coupé : double haute résolution
        lda $C050               ; graphique
        lda $C052               ; plein écran
{calls}fin:    jmp fin

; remplit : A = octet de fond -> $2000-$3FFF (mémoire choisie par PAGE2).
remplit:
        ldx #$20
        stx $FB
        ldy #0
        sty $FA
rmp:    sta ($FA),y
        iny
        bne rmp
        inc $FB
        ldx $FB
        cpx #$40
        bne rmp
        rts

{routine}
sprite:
        incbin "{data}",0,{frame_len}
"#,
        fa = e.fill.1,
        fm = e.fill.0,
        routine = a2_dhgr_routine(),
        data = e.data,
        frame_len = e.frame_len(),
    )
}

// ---------------------------------------------------------------------------
// Matra Alice 32 et Alice 90 (MC6803, vasm6800_oldstyle -m6803)
// ---------------------------------------------------------------------------

/// Routines 6803 de l'Alice (`vasm6800_oldstyle -m6803`) pour les formats
/// de [`crate::native::alice`] : `alice_chars` charge une table des
/// caractères `.alc` dans la mémoire vidéo de l'EF9345, `alice_draw`
/// écrit une frame `.alf` dans la page.
///
/// - Registres de l'EF9345 : `$BF20`–`$BF27` (R0 à R7), `$BF28` (R0 avec
///   `XQR` : lance la commande) ; avant toute écriture, attente de la fin
///   de la commande précédente (bit 7 de R0, *busy* : « register access
///   is then restricted ») ;
/// - `alice_chars` : entrée `X` = table (nombre de caractères sur
///   2 octets, puis 12 octets par caractère : R6, R7, 10 tranches) ; une
///   commande `OCT` (`$30`) par tranche ;
/// - `alice_draw` : entrée `X` = frame (`W`, `H` en cellules, puis 3 octets
///   C, B, A par cellule, B = 0 transparente), `A` = colonne (0 à 39), `B`
///   = rangée du bulk (0 à 23) ; une commande `KRF` (`$00`) par cellule
///   opaque, page en bloc 0 avec `YOR` = 8 (`ROR` = `$08`, valeur du
///   BASIC) : tampon `Y = 8 + rangée` ; sortie `C` = 0 dessiné (ou frame
///   vide), `C` = 1 et rien d'écrit si `colonne + W > 40` ou `rangée + H >
///   24` ; positionnement **à la cellule** (8 points, 10 lignes) ; pas de
///   masque au point près (cellules entières) ;
/// - détruisent `A`, `B`, `X` ; préservent le reste ; `CC` rendu tel qu'à
///   l'entrée (sauf `C` de `alice_draw`) ; interruptions masquées pendant
///   l'appel ; 3 octets de pile avec l'adresse de retour ; variables
///   (10 octets) à la suite du code : **non relogeable**, assemblé à
///   l'adresse de l'`org` du fichier qui l'inclut.
pub const ALICE_SPRITE: &str = r#"; ---------------------------------------------------------------------------
; alice_chars, alice_draw : sprites en caractères redéfinis de l'EF9345 (formats alice-chars).
;   CPU MC6803, vasm6800_oldstyle -m6803 ; Matra Alice 32 et Alice 90.
;   alice_chars : X = table des caractères (N sur 2 octets, puis R6, R7, 10 tranches).
;   alice_draw : X = frame (W, H, puis C, B, A par cellule ; B = 0 : transparente),
;   A = colonne (0-39), B = rangée (0-23) ; page en bloc 0, ROR = $08.
;   Sortie : C = 0 dessiné ; C = 1 et rien d'écrit si colonne + W > 40 ou rangée + H > 24.
;   Détruisent A, B, X ; interruptions masquées pendant l'appel ; variables à la suite du code.
; ---------------------------------------------------------------------------
EF_R0   equ     $BF20           ; R0 : état (bit 7 = occupé)
EF_R1   equ     $BF21
EF_R2   equ     $BF22
EF_R3   equ     $BF23
EF_R6   equ     $BF26
EF_R7   equ     $BF27
EF_EXEC equ     $BF28           ; R0 avec XQR : commande lancée
ef_wait:
        tst     EF_R0           ; attente de la fin de la commande en cours
        bmi     ef_wait
        rts
alice_chars:
        tpa
        psha
        sei
        ldd     0,x             ; nombre de caractères
        std     >ac_n
        beq     ac_end
        inx
        inx
ac_char:
        ldaa    0,x             ; R6 du caractère
        staa    >ac_r6
        ldaa    1,x             ; R7 de la tranche 0
        staa    >ac_r7
        inx
        inx
        ldab    #10             ; 10 tranches
ac_slice:
        bsr     ef_wait
        ldaa    0,x
        staa    EF_R1
        ldaa    >ac_r6
        staa    EF_R6
        ldaa    >ac_r7
        staa    EF_R7
        adda    #4              ; tranche suivante : X + 4
        staa    >ac_r7
        ldaa    #$30            ; OCT : R1 -> mémoire (pointeur principal)
        staa    EF_EXEC
        inx
        decb
        bne     ac_slice
        ldd     >ac_n
        subd    #1
        std     >ac_n
        bne     ac_char
ac_end:
        pula
        tap
        rts
alice_draw:
        staa    >ad_col
        stab    >ad_row
        tpa
        psha
        sei
        ldaa    1,x             ; H
        beq     ad_ok
        staa    >ad_h
        adda    >ad_row
        bcs     ad_out
        cmpa    #24
        bhi     ad_out          ; au-delà de la rangée 23
        ldab    0,x             ; W
        beq     ad_ok
        stab    >ad_w
        addb    >ad_col
        bcs     ad_out
        cmpb    #40
        bhi     ad_out          ; au-delà de la colonne 39
        ldaa    >ad_row
        adda    #8              ; Y = 8 + rangée (YOR = 8)
        staa    >ad_y
        inx
        inx
ad_line:
        ldaa    >ad_col
        staa    >ad_x
        ldab    >ad_w
ad_cell:
        ldaa    1,x             ; octet B ; 0 = cellule transparente
        beq     ad_skip
ad_wait:
        tst     EF_R0           ; attente de la fin de la commande en cours
        bmi     ad_wait
        staa    EF_R2
        ldaa    0,x
        staa    EF_R1
        ldaa    2,x
        staa    EF_R3
        ldaa    >ad_y
        staa    EF_R6
        ldaa    >ad_x
        staa    EF_R7
        clra                    ; KRF : R1, R2, R3 -> C, B, A
        staa    EF_EXEC
ad_skip:
        inx
        inx
        inx
        inc     >ad_x
        decb
        bne     ad_cell
        inc     >ad_y
        dec     >ad_h
        bne     ad_line
ad_ok:
        pula
        tap
        clc                     ; C = 0
        rts
ad_out:
        pula
        tap
        sec                     ; C = 1 : refusé
        rts
ac_n    fdb     0
ac_r6   fcb     0
ac_r7   fcb     0
ad_col  fcb     0
ad_row  fcb     0
ad_w    fcb     0
ad_h    fcb     0
ad_x    fcb     0
ad_y    fcb     0
"#;

/// Programme principal de l'exemple Alice (après [`ALICE_SPRITE`]) : lit
/// ses paramètres dans la table `params` qui le suit (voir
/// [`alice_example_params`]).
const ALICE_DRIVER: &str = r#"start:
        sei                     ; interruptions masquées
        jsr     ef_wait
        ldaa    >params         ; DOR : adresses des jeux redéfinis
        staa    EF_R1
        ldaa    #$84            ; IND : R1 -> DOR
        staa    EF_EXEC
        jsr     ef_wait
        ldaa    #$08            ; ROR : page en bloc 0, YOR = 8
        staa    EF_R1
        ldaa    #$87            ; IND : R1 -> ROR
        staa    EF_EXEC
        ldx     >params+10      ; table des caractères
        jsr     alice_chars
        clra
        staa    >ex_row         ; rangée de l'écran (0 = rangée de service)
        staa    >ex_y           ; Y du tampon : 0, puis 8 à 31
ex_line:
        clrb                    ; colonne
ex_cell:
        jsr     ef_wait
        clra
        staa    EF_R1           ; C = 0 : caractère vide
        ldaa    >params+1
        staa    EF_R2           ; B du premier jeu
        pshb
        addb    >ex_row
        andb    #7
        ldx     #params+2       ; A : couleur (colonne + rangée) mod 8
        abx
        ldaa    0,x
        staa    EF_R3
        pulb
        ldaa    >ex_y
        staa    EF_R6
        stab    EF_R7
        clra                    ; KRF : R1, R2, R3 -> C, B, A
        staa    EF_EXEC
        incb
        cmpb    #40
        bne     ex_cell
        ldaa    >ex_y
        bne     ex_next
        ldaa    #7              ; après la rangée de service : Y = 8
ex_next:
        inca
        staa    >ex_y
        inc     >ex_row
        ldaa    >ex_row
        cmpa    #25
        bne     ex_line
        ldaa    >params+14      ; nombre de positions
        staa    >ex_n
        ldx     #params+15
        stx     >ex_p
ex_draw:
        ldaa    >ex_n
        beq     done
        ldx     >ex_p
        ldaa    0,x             ; colonne
        ldab    1,x             ; rangée
        inx
        inx
        stx     >ex_p
        ldx     >params+12      ; frame
        jsr     alice_draw
        dec     >ex_n
        bra     ex_draw
done:
        bra     done            ; boucle finale
ex_row  fcb     0
ex_y    fcb     0
ex_n    fcb     0
ex_p    fdb     0
"#;

/// Octets produits par `vasm6800_oldstyle -m6803` pour [`ALICE_SPRITE`]
/// suivi du programme principal de l'exemple, assemblés en
/// [`crate::native::alice::Memory::ORG`] (`$3400`) ; le test
/// `alice_example_matches_vasm` les compare à l'assemblage de `exemple.s`
/// quand vasm est présent.
#[rustfmt::skip]
pub const ALICE_EXAMPLE_CODE: &[u8] = &[
    0x7D, 0xBF, 0x20, 0x2B, 0xFB, 0x39, 0x07, 0x36, 0x0F, 0xEC, 0x00, 0xFD,
    0x34, 0xCA, 0x27, 0x3C, 0x08, 0x08, 0xA6, 0x00, 0xB7, 0x34, 0xCC, 0xA6,
    0x01, 0xB7, 0x34, 0xCD, 0x08, 0x08, 0xC6, 0x0A, 0x8D, 0xDE, 0xA6, 0x00,
    0xB7, 0xBF, 0x21, 0xB6, 0x34, 0xCC, 0xB7, 0xBF, 0x26, 0xB6, 0x34, 0xCD,
    0xB7, 0xBF, 0x27, 0x8B, 0x04, 0xB7, 0x34, 0xCD, 0x86, 0x30, 0xB7, 0xBF,
    0x28, 0x08, 0x5A, 0x26, 0xDF, 0xFC, 0x34, 0xCA, 0x83, 0x00, 0x01, 0xFD,
    0x34, 0xCA, 0x26, 0xC6, 0x32, 0x06, 0x39, 0xB7, 0x34, 0xCE, 0xF7, 0x34,
    0xCF, 0x07, 0x36, 0x0F, 0xA6, 0x01, 0x27, 0x66, 0xB7, 0x34, 0xD1, 0xBB,
    0x34, 0xCF, 0x25, 0x62, 0x81, 0x18, 0x22, 0x5E, 0xE6, 0x00, 0x27, 0x56,
    0xF7, 0x34, 0xD0, 0xFB, 0x34, 0xCE, 0x25, 0x52, 0xC1, 0x28, 0x22, 0x4E,
    0xB6, 0x34, 0xCF, 0x8B, 0x08, 0xB7, 0x34, 0xD3, 0x08, 0x08, 0xB6, 0x34,
    0xCE, 0xB7, 0x34, 0xD2, 0xF6, 0x34, 0xD0, 0xA6, 0x01, 0x27, 0x22, 0x7D,
    0xBF, 0x20, 0x2B, 0xFB, 0xB7, 0xBF, 0x22, 0xA6, 0x00, 0xB7, 0xBF, 0x21,
    0xA6, 0x02, 0xB7, 0xBF, 0x23, 0xB6, 0x34, 0xD3, 0xB7, 0xBF, 0x26, 0xB6,
    0x34, 0xD2, 0xB7, 0xBF, 0x27, 0x4F, 0xB7, 0xBF, 0x28, 0x08, 0x08, 0x08,
    0x7C, 0x34, 0xD2, 0x5A, 0x26, 0xD1, 0x7C, 0x34, 0xD3, 0x7A, 0x34, 0xD1,
    0x26, 0xC0, 0x32, 0x06, 0x0C, 0x39, 0x32, 0x06, 0x0D, 0x39, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0F, 0xBD, 0x34, 0x00,
    0xB6, 0x35, 0x71, 0xB7, 0xBF, 0x21, 0x86, 0x84, 0xB7, 0xBF, 0x28, 0xBD,
    0x34, 0x00, 0x86, 0x08, 0xB7, 0xBF, 0x21, 0x86, 0x87, 0xB7, 0xBF, 0x28,
    0xFE, 0x35, 0x7B, 0xBD, 0x34, 0x06, 0x4F, 0xB7, 0x35, 0x6C, 0xB7, 0x35,
    0x6D, 0x5F, 0xBD, 0x34, 0x00, 0x4F, 0xB7, 0xBF, 0x21, 0xB6, 0x35, 0x72,
    0xB7, 0xBF, 0x22, 0x37, 0xFB, 0x35, 0x6C, 0xC4, 0x07, 0xCE, 0x35, 0x73,
    0x3A, 0xA6, 0x00, 0xB7, 0xBF, 0x23, 0x33, 0xB6, 0x35, 0x6D, 0xB7, 0xBF,
    0x26, 0xF7, 0xBF, 0x27, 0x4F, 0xB7, 0xBF, 0x28, 0x5C, 0xC1, 0x28, 0x26,
    0xD1, 0xB6, 0x35, 0x6D, 0x26, 0x02, 0x86, 0x07, 0x4C, 0xB7, 0x35, 0x6D,
    0x7C, 0x35, 0x6C, 0xB6, 0x35, 0x6C, 0x81, 0x19, 0x26, 0xBB, 0xB6, 0x35,
    0x7F, 0xB7, 0x35, 0x6E, 0xCE, 0x35, 0x80, 0xFF, 0x35, 0x6F, 0xB6, 0x35,
    0x6E, 0x27, 0x17, 0xFE, 0x35, 0x6F, 0xA6, 0x00, 0xE6, 0x01, 0x08, 0x08,
    0xFF, 0x35, 0x6F, 0xFE, 0x35, 0x7D, 0xBD, 0x34, 0x4F, 0x7A, 0x35, 0x6E,
    0x20, 0xE4, 0x20, 0xFE, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// Positions, dans [`ALICE_EXAMPLE_CODE`], des octets de poids fort des
/// adresses absolues internes (variables, `params`, sous-programmes) :
/// assemblé en `org` (multiple de 256), chacun vaut `org >> 8` de plus que
/// pour `$3400` ; relevées en assemblant en `$3400` et en `$3500`.
pub const ALICE_RELOCATIONS: &[usize] = &[
    12, 21, 26, 40, 46, 54, 66, 72, 80, 83, 93, 96, 109, 112, 121, 126, 131, 134, 137, 162, 168,
    181, 187, 190, 214, 217, 228, 241, 244, 248, 251, 255, 262, 269, 274, 284, 302, 310, 313, 316,
    323, 326, 329, 332, 335, 340, 349, 352, 355, 358,
];

/// Position de l'étiquette `start` (point d'entrée) dans
/// [`ALICE_EXAMPLE_CODE`].
pub const ALICE_EXAMPLE_START: u16 = 0xD4;

/// Position de la boucle finale (`BRA *`) dans [`ALICE_EXAMPLE_CODE`].
pub const ALICE_EXAMPLE_LOOP: u16 = 0x16A;

/// Variables des routines (`ac_n` à `ad_y`) et du programme principal
/// (`ex_row` à `ex_p`) dans [`ALICE_EXAMPLE_CODE`] : octets que le
/// programme modifie en tournant (à exclure d'une comparaison de la mémoire
/// après exécution).
pub const ALICE_VARIABLES: &[std::ops::Range<usize>] = &[0xCA..0xD4, 0x16C..0x171];

/// Taille des routines [`ALICE_SPRITE`] seules (code et variables), au début
/// de [`ALICE_EXAMPLE_CODE`].
pub const ALICE_SPRITE_LEN: usize = 0xD4;

/// Code de l'exemple Alice assemblé en `org` (multiple de 256) :
/// [`ALICE_EXAMPLE_CODE`] relogé.
pub fn alice_example_code(org: u16) -> Vec<u8> {
    let mut code = ALICE_EXAMPLE_CODE.to_vec();
    let delta = ((org >> 8) as u8).wrapping_sub(0x34);
    for &at in ALICE_RELOCATIONS {
        code[at] = code[at].wrapping_add(delta);
    }
    code
}

/// Paramètres du programme d'exemple Alice.
#[derive(Debug, Clone, Copy)]
pub struct AliceExample<'a> {
    /// Organisation mémoire (option `memoire`).
    pub memory: crate::native::alice::Memory,
    /// Jeux redéfinis du mode.
    pub sets: sprite_hardware::profiles::alice::Sets,
    /// Fichier de la table des caractères inclus (`incbin`).
    pub chars: &'a str,
    /// Fichier de la frame inclus (`incbin`).
    pub frame: &'a str,
    /// Longueur de la table des caractères (octets).
    pub chars_len: usize,
    /// Positions (colonne, rangée du bulk) de la frame.
    pub positions: &'a [(u8, u8)],
}

/// Octets A du fond de l'exemple : couleur `(colonne + rangée) mod 8`
/// (rangée 0 = rangée de service), cellule unie.
pub fn alice_background(e: &AliceExample<'_>) -> [u8; 8] {
    std::array::from_fn(|c| crate::native::alice::plain_attribute(e.sets.kind, c as u8))
}

/// Adresses de la table des caractères et de la frame dans l'exemple
/// (après le code et la table `params` de `15 + 2n` octets).
pub fn alice_example_addresses(e: &AliceExample<'_>) -> (u16, u16) {
    let chars = crate::native::alice::Memory::ORG
        + (ALICE_EXAMPLE_CODE.len() + 15 + 2 * e.positions.len()) as u16;
    (chars, chars + e.chars_len as u16)
}

/// Table `params` du programme d'exemple : `DOR`, octet B du premier jeu,
/// 8 octets A du fond, adresses de la table des caractères et de la frame
/// (poids fort d'abord), nombre de positions, positions (colonne, rangée).
pub fn alice_example_params(e: &AliceExample<'_>) -> Vec<u8> {
    let (chars, frame) = alice_example_addresses(e);
    let mut out = vec![e.sets.dor, e.sets.b_bytes.first().copied().unwrap_or(0)];
    out.extend(alice_background(e));
    out.extend(chars.to_be_bytes());
    out.extend(frame.to_be_bytes());
    out.push(e.positions.len() as u8);
    for &(c, r) in e.positions {
        out.extend([c, r]);
    }
    out
}

/// Octets chargés en [`crate::native::alice::Memory::ORG`] par le
/// programme d'exemple : [`ALICE_EXAMPLE_CODE`], table
/// [`alice_example_params`], table des caractères `chars` (`.alc`), frame
/// `frame` (`.alf`).
pub fn alice_example_binary(e: &AliceExample<'_>, chars: &[u8], frame: &[u8]) -> Vec<u8> {
    let mut out = ALICE_EXAMPLE_CODE.to_vec();
    out.extend(alice_example_params(e));
    out.extend_from_slice(chars);
    out.extend_from_slice(frame);
    out
}

/// Source `vasm6800_oldstyle` du programme d'exemple Alice :
/// `vasm6800_oldstyle -m6803 -Fbin -o exemple.bin exemple.s` produit
/// exactement les octets de [`alice_example_binary`].
pub fn alice_example_source(e: &AliceExample<'_>) -> String {
    use std::fmt::Write as _;
    let org = crate::native::alice::Memory::ORG;
    let mut pos = String::new();
    for &(c, r) in e.positions {
        // Écriture dans une String : ne peut pas échouer.
        let _ = writeln!(pos, "        fcb     {c},{r}");
    }
    let bg = alice_background(e)
        .iter()
        .map(|v| format!("${v:02X}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"; Programme Alice 32 / Alice 90 d'exemple généré par l'éditeur de sprites rétro.
; CPU MC6803 ; assemblage : vasm6800_oldstyle -m6803 -Fbin -o exemple.bin exemple.s
; Binaire brut chargé en ${org:04X}, entrée en start ; exemple.c10 contient ces octets (CLOADM puis EXEC).
; Mémoire : {kib} Ko, programme et données de ${org:04X} à ${end:04X} au plus.
        org     ${org:04X}
{draw}{driver}params:
        fcb     ${dor:02X}             ; DOR : adresses des jeux redéfinis
        fcb     ${b:02X}             ; B du premier jeu
        fcb     {bg}  ; A du fond
        fdb     chars
        fdb     frame
        fcb     {n}               ; nombre de positions
{pos}chars:
        incbin  "{chars}"
frame:
        incbin  "{frame}"
"#,
        kib = e.memory.kib(),
        end = e.memory.end() - 1,
        draw = ALICE_SPRITE,
        driver = ALICE_DRIVER,
        dor = e.sets.dor,
        b = e.sets.b_bytes.first().copied().unwrap_or(0),
        n = e.positions.len(),
        chars = e.chars,
        frame = e.frame,
    )
}

/// Routines Z80 du Philips VG 5000 (sjasmplus) pour les formats de
/// [`crate::native::ef9345`] (export `vg5000-chars`) : `vg5000_chars`
/// charge une table des caractères `.vgc` dans la mémoire vidéo de
/// l'EF9345, `vg5000_draw` écrit une frame `.vgf` dans la page.
///
/// - EF9345 : `OUT ($8F)` = adresse (`$20 + r` : registre `r` ; `$28 + r` :
///   registre `r` avec `XQR`, qui lance la commande de R0), puis `OUT ($CF)`
///   ou `IN ($CF)` = donnée (MAME 0.264 `vg5k.cpp` ; mêmes valeurs que la
///   ROM) ; avant chaque commande, attente de la fin de la précédente
///   (bit 7 de R0, *busy*) ;
/// - `vg5000_chars` : entrée `HL` = table (nombre de caractères sur
///   2 octets, poids fort d'abord, puis 12 octets par caractère : R6, R7,
///   10 tranches) ; une commande `OCT` (`$30`) par tranche ;
/// - `vg5000_draw` : entrée `HL` = frame (`W`, `H` en cellules, puis C, B,
///   A par cellule, B = 0 transparente), `D` = colonne (0 à 39), `E` =
///   rangée du bulk (0 à 23) ; une commande `KRF` (`$00`) par cellule
///   opaque, EF9345 en codes longs, page en bloc 0, `ROR` = `$08` : tampon
///   `Y = 8 + rangée` ; sortie `C` = 0 dessiné (ou frame vide), `C` = 1 et
///   rien d'écrit si `colonne + W > 40` ou `rangée + H > 24` ;
///   positionnement **à la cellule** ;
/// - détruisent `AF`, `BC`, `DE`, `HL` ; préservent `IX` (la routine
///   d'interruption de la ROM l'exige égal à `$47FA`), `IY` et les registres
///   alternatifs ; interruptions masquées pendant l'appel (une interruption
///   entre `OUT ($8F)` et `OUT ($CF)` changerait le registre visé), rendues
///   telles qu'à l'entrée (`LD A,I` : `P/V` = `IFF2`) ; 8 octets de pile ;
///   **relogeables** (ni variable ni adresse absolue : `JR`, `DJNZ`).
///
/// Ne coupent pas la recopie de l'écran par la ROM : l'appelant remet à 0
/// le bit 0 de `$47FB` et n'écrit plus à l'écran par le BASIC (voir
/// [`sprite_hardware::profiles::vg5000`]).
pub const VG5000_SPRITE: &str = r#"; ---------------------------------------------------------------------------
; vg5000_chars, vg5000_draw : sprites en caractères redéfinis de l'EF9345 (format vg5000-chars).
;   CPU Z80, sjasmplus ; Philips VG 5000 (EF9345 en codes longs, page en bloc 0, ROR = $08).
;   EF9345 : OUT ($8F) = adresse ($20 + r, ou $28 + r pour lancer la commande de R0),
;   puis OUT/IN ($CF) = donnée ; attente de la fin de commande (bit 7 de R0) avant chaque commande.
;   vg5000_chars : HL = table des caractères (N sur 2 octets, poids fort d'abord, puis R6, R7, 10 tranches).
;   vg5000_draw : HL = frame (W, H, puis C, B, A par cellule ; B = 0 : transparente),
;   D = colonne (0-39), E = rangée (0-23).
;   Sortie de vg5000_draw : C = 0 dessiné ; C = 1 et rien d'écrit si colonne + W > 40 ou rangée + H > 24.
;   Détruisent AF, BC, DE, HL ; préservent IX (= $47FA, exigé par l'interruption de la ROM), IY et les
;   registres alternatifs ; interruptions masquées pendant l'appel, rétablies comme à l'entrée ;
;   8 octets de pile ; sans variable ni adresse absolue : relogeables.
; ---------------------------------------------------------------------------
vg5000_chars:
        ld a,i                  ; P/V = IFF2 : interruptions autorisées à l'entrée ?
        push af
        di
        ld b,(hl)               ; N, poids fort d'abord
        inc hl
        ld c,(hl)
        inc hl
vc_char:
        ld a,b
        or c
        jr z,vc_end
        push bc
        ld d,(hl)               ; R6 du caractère
        inc hl
        ld e,(hl)               ; R7 de la tranche 0
        inc hl
        ld b,10                 ; 10 tranches
vc_slice:
        ld a,$20                ; R0 : état
        out ($8F),a
vc_wait:
        in a,($CF)
        rla                     ; bit 7 (occupé) dans C
        jr c,vc_wait
        ld a,$21                ; R1 = tranche
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        inc hl
        ld a,$26                ; R6
        out ($8F),a
        ld a,d
        out ($CF),a
        ld a,$27                ; R7
        out ($8F),a
        ld a,e
        out ($CF),a
        add a,4                 ; tranche suivante : X + 4
        ld e,a
        ld a,$28                ; R0 avec XQR : la commande part
        out ($8F),a
        ld a,$30                ; OCT : R1 -> mémoire (pointeur principal)
        out ($CF),a
        djnz vc_slice
        pop bc
        dec bc
        jr vc_char
vc_end:
        pop af
        ret po                  ; interruptions masquées à l'entrée : le rester
        ei
        ret
vg5000_draw:
        ld a,i                  ; P/V = IFF2
        push af
        di
        ld c,(hl)               ; W
        inc hl
        ld b,(hl)               ; H
        inc hl
        ld a,b
        or a
        jr z,vd_ok              ; frame vide
        add a,e
        jr c,vd_out
        cp 25
        jr nc,vd_out            ; au-delà de la rangée 23
        ld a,c
        or a
        jr z,vd_ok
        add a,d
        jr c,vd_out
        cp 41
        jr nc,vd_out            ; au-delà de la colonne 39
        ld a,e
        add a,8                 ; Y = 8 + rangée (YOR = 8)
        ld e,a
vd_line:
        push bc                 ; B = rangées restantes, C = W
        push de                 ; D = colonne de gauche
        ld b,c
vd_cell:
        inc hl
        ld a,(hl)               ; octet B ; 0 = cellule transparente
        dec hl
        or a
        jr z,vd_skip
        ld c,a
        ld a,$20                ; R0 : état
        out ($8F),a
vd_wait:
        in a,($CF)
        rla
        jr c,vd_wait
        ld a,$21                ; R1 = C
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        ld a,$22                ; R2 = B
        out ($8F),a
        ld a,c
        out ($CF),a
        inc hl
        inc hl
        ld a,$23                ; R3 = A
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        dec hl
        dec hl
        ld a,$26                ; R6 = Y
        out ($8F),a
        ld a,e
        out ($CF),a
        ld a,$27                ; R7 = X
        out ($8F),a
        ld a,d
        out ($CF),a
        ld a,$28                ; R0 avec XQR
        out ($8F),a
        xor a                   ; KRF : R1, R2, R3 -> C, B, A
        out ($CF),a
vd_skip:
        inc hl
        inc hl
        inc hl
        inc d
        djnz vd_cell
        pop de
        pop bc
        inc e
        djnz vd_line
vd_ok:
        pop af
        scf
        ccf                     ; C = 0 : dessiné (P/V intact)
        ret po
        ei
        ret
vd_out:
        pop af
        scf                     ; C = 1 : refusé, rien d'écrit
        ret po
        ei
        ret
"#;

/// Programme principal de l'exemple VG 5000 (après [`VG5000_SPRITE`]) :
/// lit ses paramètres dans la table `params` qui le suit (voir
/// [`vg5000_example_params`]).
const VG5000_DRIVER: &str = r#"start:
        di                      ; interruptions masquées pendant la préparation
        ld hl,$47FB             ; bit 0 : demande de recopie de l'écran par la ROM
        res 0,(hl)              ; annulée (elle réécrirait la page en codes courts)
        ld hl,params
        ld e,$83                ; IND : R1 -> PAT (codes longs)
        call ef_ind
        ld e,$82                ; IND : R1 -> MAT (curseur éteint)
        call ef_ind
        ld e,$84                ; IND : R1 -> DOR (adresses des jeux redéfinis)
        call ef_ind
        ld e,$87                ; IND : R1 -> ROR (page en bloc 0, YOR = 8)
        call ef_ind
        ld hl,(params+13)       ; table des caractères
        call vg5000_chars
        ld e,0                  ; E = Y du tampon : 0, puis 8 à 31
        ld c,0                  ; C = rangée de l'écran (0 = rangée de service)
ex_line:
        ld d,0                  ; D = colonne
ex_cell:
        ld a,$20
        out ($8F),a
ex_wait:
        in a,($CF)
        rla
        jr c,ex_wait
        ld a,$21                ; R1 = 0 : caractère vide
        out ($8F),a
        xor a
        out ($CF),a
        ld a,$22                ; R2 = B du premier jeu
        out ($8F),a
        ld a,(params+4)
        out ($CF),a
        ld a,d                  ; A du fond : couleur (colonne + rangée) mod 8
        add a,c
        and 7
        ld hl,params+5
        add a,l
        ld l,a
        adc a,h
        sub l
        ld h,a
        ld b,(hl)
        ld a,$23                ; R3 = A
        out ($8F),a
        ld a,b
        out ($CF),a
        ld a,$26                ; R6 = Y
        out ($8F),a
        ld a,e
        out ($CF),a
        ld a,$27                ; R7 = colonne
        out ($8F),a
        ld a,d
        out ($CF),a
        ld a,$28                ; KRF : R1, R2, R3 -> C, B, A
        out ($8F),a
        xor a
        out ($CF),a
        inc d
        ld a,d
        cp 40
        jr nz,ex_cell
        ld a,e
        or a
        jr nz,ex_next
        ld e,7                  ; après la rangée de service : Y = 8
ex_next:
        inc e
        inc c
        ld a,c
        cp 25
        jr nz,ex_line
        ld a,(params+17)        ; nombre de positions
        ld b,a
        ld hl,params+18
ex_draw:
        ld a,b
        or a
        jr z,done
        ld d,(hl)               ; colonne
        inc hl
        ld e,(hl)               ; rangée
        inc hl
        push bc
        push hl
        ld hl,(params+15)       ; frame
        call vg5000_draw
        pop hl
        pop bc
        dec b
        jr ex_draw
done:
        ei                      ; interruptions de la ROM rétablies (sans recopie de l'écran)
loop:
        jr loop                 ; boucle finale
ef_ind:                         ; R1 <- (HL), puis commande E ; HL avancé
        ld a,$20
        out ($8F),a
ef_wait:
        in a,($CF)
        rla
        jr c,ef_wait
        ld a,$21
        out ($8F),a
        ld a,(hl)
        out ($CF),a
        inc hl
        ld a,$28
        out ($8F),a
        ld a,e
        out ($CF),a
        ret
"#;

/// Octets produits par sjasmplus pour [`VG5000_SPRITE`] suivi du programme
/// principal de l'exemple, assemblés en [`crate::native::vg5000::ORG`]
/// (`$5000`) ; le test `vg5000_example_matches_sjasmplus` les compare à
/// l'assemblage de `exemple.asm` quand sjasmplus est présent.
#[rustfmt::skip]
pub const VG5000_EXAMPLE_CODE: &[u8] = &[
    0xED, 0x57, 0xF5, 0xF3, 0x46, 0x23, 0x4E, 0x23, 0x78, 0xB1, 0x28, 0x37,
    0xC5, 0x56, 0x23, 0x5E, 0x23, 0x06, 0x0A, 0x3E, 0x20, 0xD3, 0x8F, 0xDB,
    0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F, 0x7E, 0xD3, 0xCF, 0x23,
    0x3E, 0x26, 0xD3, 0x8F, 0x7A, 0xD3, 0xCF, 0x3E, 0x27, 0xD3, 0x8F, 0x7B,
    0xD3, 0xCF, 0xC6, 0x04, 0x5F, 0x3E, 0x28, 0xD3, 0x8F, 0x3E, 0x30, 0xD3,
    0xCF, 0x10, 0xD4, 0xC1, 0x0B, 0x18, 0xC5, 0xF1, 0xE0, 0xFB, 0xC9, 0xED,
    0x57, 0xF5, 0xF3, 0x4E, 0x23, 0x46, 0x23, 0x78, 0xB7, 0x28, 0x62, 0x83,
    0x38, 0x65, 0xFE, 0x19, 0x30, 0x61, 0x79, 0xB7, 0x28, 0x57, 0x82, 0x38,
    0x5A, 0xFE, 0x29, 0x30, 0x56, 0x7B, 0xC6, 0x08, 0x5F, 0xC5, 0xD5, 0x41,
    0x23, 0x7E, 0x2B, 0xB7, 0x28, 0x38, 0x4F, 0x3E, 0x20, 0xD3, 0x8F, 0xDB,
    0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F, 0x7E, 0xD3, 0xCF, 0x3E,
    0x22, 0xD3, 0x8F, 0x79, 0xD3, 0xCF, 0x23, 0x23, 0x3E, 0x23, 0xD3, 0x8F,
    0x7E, 0xD3, 0xCF, 0x2B, 0x2B, 0x3E, 0x26, 0xD3, 0x8F, 0x7B, 0xD3, 0xCF,
    0x3E, 0x27, 0xD3, 0x8F, 0x7A, 0xD3, 0xCF, 0x3E, 0x28, 0xD3, 0x8F, 0xAF,
    0xD3, 0xCF, 0x23, 0x23, 0x23, 0x14, 0x10, 0xBC, 0xD1, 0xC1, 0x1C, 0x10,
    0xB4, 0xF1, 0x37, 0x3F, 0xE0, 0xFB, 0xC9, 0xF1, 0x37, 0xE0, 0xFB, 0xC9,
    0xF3, 0x21, 0xFB, 0x47, 0xCB, 0x86, 0x21, 0x76, 0x51, 0x1E, 0x83, 0xCD,
    0x5D, 0x51, 0x1E, 0x82, 0xCD, 0x5D, 0x51, 0x1E, 0x84, 0xCD, 0x5D, 0x51,
    0x1E, 0x87, 0xCD, 0x5D, 0x51, 0x2A, 0x83, 0x51, 0xCD, 0x00, 0x50, 0x1E,
    0x00, 0x0E, 0x00, 0x16, 0x00, 0x3E, 0x20, 0xD3, 0x8F, 0xDB, 0xCF, 0x17,
    0x38, 0xFB, 0x3E, 0x21, 0xD3, 0x8F, 0xAF, 0xD3, 0xCF, 0x3E, 0x22, 0xD3,
    0x8F, 0x3A, 0x7A, 0x51, 0xD3, 0xCF, 0x7A, 0x81, 0xE6, 0x07, 0x21, 0x7B,
    0x51, 0x85, 0x6F, 0x8C, 0x95, 0x67, 0x46, 0x3E, 0x23, 0xD3, 0x8F, 0x78,
    0xD3, 0xCF, 0x3E, 0x26, 0xD3, 0x8F, 0x7B, 0xD3, 0xCF, 0x3E, 0x27, 0xD3,
    0x8F, 0x7A, 0xD3, 0xCF, 0x3E, 0x28, 0xD3, 0x8F, 0xAF, 0xD3, 0xCF, 0x14,
    0x7A, 0xFE, 0x28, 0x20, 0xB8, 0x7B, 0xB7, 0x20, 0x02, 0x1E, 0x07, 0x1C,
    0x0C, 0x79, 0xFE, 0x19, 0x20, 0xA9, 0x3A, 0x87, 0x51, 0x47, 0x21, 0x88,
    0x51, 0x78, 0xB7, 0x28, 0x11, 0x56, 0x23, 0x5E, 0x23, 0xC5, 0xE5, 0x2A,
    0x85, 0x51, 0xCD, 0x47, 0x50, 0xE1, 0xC1, 0x05, 0x18, 0xEB, 0xFB, 0x18,
    0xFE, 0x3E, 0x20, 0xD3, 0x8F, 0xDB, 0xCF, 0x17, 0x38, 0xFB, 0x3E, 0x21,
    0xD3, 0x8F, 0x7E, 0xD3, 0xCF, 0x23, 0x3E, 0x28, 0xD3, 0x8F, 0x7B, 0xD3,
    0xCF, 0xC9,
];

/// Taille des routines [`VG5000_SPRITE`] seules, au début de
/// [`VG5000_EXAMPLE_CODE`].
pub const VG5000_SPRITE_LEN: usize = 0xC0;

/// Position de l'étiquette `start` (point d'entrée) dans
/// [`VG5000_EXAMPLE_CODE`].
pub const VG5000_EXAMPLE_START: u16 = 0xC0;

/// Position de la boucle finale (`loop: JR loop`, interruptions rétablies)
/// dans [`VG5000_EXAMPLE_CODE`].
pub const VG5000_EXAMPLE_LOOP: u16 = 0x15B;

/// Paramètres du programme d'exemple VG 5000.
#[derive(Debug, Clone, Copy)]
pub struct Vg5000Example<'a> {
    /// Jeux redéfinis du mode.
    pub sets: sprite_hardware::ef9345::Sets,
    /// Fichier de la table des caractères inclus (`incbin`).
    pub chars: &'a str,
    /// Fichier de la frame inclus (`incbin`).
    pub frame: &'a str,
    /// Longueur de la table des caractères (octets).
    pub chars_len: usize,
    /// Positions (colonne, rangée du bulk) de la frame.
    pub positions: &'a [(u8, u8)],
}

/// Octets A du fond de l'exemple VG 5000 : couleur `(colonne + rangée) mod
/// 8` (rangée 0 = rangée de service), cellule unie.
pub fn vg5000_background(e: &Vg5000Example<'_>) -> [u8; 8] {
    std::array::from_fn(|c| crate::native::ef9345::plain_attribute(e.sets.kind, c as u8))
}

/// Adresses de la table des caractères et de la frame dans l'exemple
/// (après le code et la table `params` de `18 + 2n` octets).
pub fn vg5000_example_addresses(e: &Vg5000Example<'_>) -> (u16, u16) {
    let chars = crate::native::vg5000::ORG
        + (VG5000_EXAMPLE_CODE.len() + 18 + 2 * e.positions.len()) as u16;
    (chars, chars + e.chars_len as u16)
}

/// Table `params` du programme d'exemple : `PAT` (codes longs), `MAT`
/// (curseur éteint), `DOR`, `ROR`, octet B du premier jeu, 8 octets A du
/// fond, adresses de la table des caractères et de la frame (poids faible
/// d'abord), nombre de positions, positions (colonne, rangée).
pub fn vg5000_example_params(e: &Vg5000Example<'_>) -> Vec<u8> {
    use sprite_hardware::profiles::vg5000::{SPRITE_MAT, SPRITE_PAT, basic};
    let (chars, frame) = vg5000_example_addresses(e);
    let mut out = vec![
        SPRITE_PAT,
        SPRITE_MAT,
        e.sets.dor,
        basic::ROR,
        e.sets.b_bytes.first().copied().unwrap_or(0),
    ];
    out.extend(vg5000_background(e));
    out.extend(chars.to_le_bytes());
    out.extend(frame.to_le_bytes());
    out.push(e.positions.len() as u8);
    for &(c, r) in e.positions {
        out.extend([c, r]);
    }
    out
}

/// Octets chargés en [`crate::native::vg5000::ORG`] par le programme
/// d'exemple : [`VG5000_EXAMPLE_CODE`], table [`vg5000_example_params`],
/// table des caractères `chars` (`.vgc`), frame `frame` (`.vgf`).
pub fn vg5000_example_binary(e: &Vg5000Example<'_>, chars: &[u8], frame: &[u8]) -> Vec<u8> {
    let mut out = VG5000_EXAMPLE_CODE.to_vec();
    out.extend(vg5000_example_params(e));
    out.extend_from_slice(chars);
    out.extend_from_slice(frame);
    out
}

/// Source sjasmplus du programme d'exemple VG 5000 : `sjasmplus
/// --raw=exemple.bin exemple.asm` produit exactement les octets de
/// [`vg5000_example_binary`].
pub fn vg5000_example_source(e: &Vg5000Example<'_>) -> String {
    use std::fmt::Write as _;
    let org = crate::native::vg5000::ORG;
    let params = vg5000_example_params(e);
    let mut pos = String::new();
    for &(c, r) in e.positions {
        // Écriture dans une String : ne peut pas échouer.
        let _ = writeln!(pos, "        db {c},{r}");
    }
    let bg = vg5000_background(e)
        .iter()
        .map(|v| format!("${v:02X}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"; Programme VG 5000 d'exemple généré par l'éditeur de sprites rétro.
; CPU Z80 ; assemblage : sjasmplus --raw=exemple.bin exemple.asm
; Binaire brut chargé en ${org:04X}, entrée en start (${start:04X}) ; exemple.k7 contient ces octets :
; CLOAD"{name}" puis CALL {start}.
; Mémoire : programme et données de ${org:04X} à ${end:04X} au plus (VG 5000 de base, 16 Ko).
        org ${org:04X}
{draw}{driver}params:
        db ${pat:02X}                 ; PAT : codes longs (bit 7 à 0)
        db ${mat:02X}                 ; MAT : curseur éteint, marge cyan
        db ${dor:02X}                 ; DOR : adresses des jeux redéfinis
        db ${ror:02X}                 ; ROR : page en bloc 0, YOR = 8
        db ${b:02X}                 ; B du premier jeu
        db {bg}  ; A du fond
        dw chars
        dw frame
        db {n}                   ; nombre de positions
{pos}chars:
        incbin "{chars}"
frame:
        incbin "{frame}"
"#,
        start = org + VG5000_EXAMPLE_START,
        name = crate::export::VG5000_TAPE_NAME,
        end = crate::native::vg5000::END - 1,
        draw = VG5000_SPRITE,
        driver = VG5000_DRIVER,
        pat = params[0],
        mat = params[1],
        dor = params[2],
        ror = params[3],
        b = params[4],
        n = e.positions.len(),
        chars = e.chars,
        frame = e.frame,
    )
}

#[cfg(test)]
mod tests {
    use super::{fill, match_template};

    #[test]
    fn comment_templates() {
        let v = match_template("mode {mode}, ROM désactivées", "mode 1, ROM désactivées").unwrap();
        assert_eq!(v, vec![("{mode}", "1".to_owned())]);
        assert_eq!(
            fill("mode {mode}, ROMs disabled", &v).as_deref(),
            Some("mode 1, ROMs disabled")
        );
        let v = match_template("({}, {}) motif {}", "(3, 4) motif 7").unwrap();
        assert_eq!(
            fill("({}, {}) pattern {}", &v).as_deref(),
            Some("(3, 4) pattern 7")
        );
        assert!(match_template("mode {mode}, ROM désactivées", "mode 1, ROM").is_none());
        assert!(match_template("{name} : sprite", "x : sprite en plus").is_none());
        assert!(fill("{autre}", &v).is_none());
    }

    use super::*;

    #[test]
    fn falcon_routine_uses_320_byte_lines() {
        let r = falcon_planar_routine();
        assert!(r.contains("mulu    #320,d1") && r.contains("lea     320(a1),a1"));
        assert!(!r.contains("#160") && !r.contains("160(a1)"));
        assert!(r.contains("falcon_draw_masked:"));
    }
    use std::process::Command;

    #[test]
    fn cpc_example_assembles_with_sjasmplus() {
        if Command::new("sjasmplus").arg("--version").output().is_err() {
            eprintln!("sjasmplus absent : syntaxe non vérifiée");
            return;
        }
        let dir = std::env::temp_dir().join(format!("cpc-asm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("s.cpcs"), vec![0u8; 2 * 4 * 8]).unwrap();
        let prog = cpc_example_program(&CpcExample {
            data: "s.cpcs",
            sna: "p.sna",
            mode: 1,
            inks: &[0x54, 0x4A],
            fill: 0x00,
            width_bytes: 4,
            height: 8,
            positions: &[(7, 3)],
        });
        std::fs::write(dir.join("p.asm"), prog).unwrap();
        let out = Command::new("sjasmplus")
            .args(["--nologo", "p.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(dir.join("p.sna").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn msx1_rom_assembles_with_sjasmplus() {
        if Command::new("sjasmplus").arg("--version").output().is_err() {
            eprintln!("sjasmplus absent : syntaxe non vérifiée");
            return;
        }
        let dir = std::env::temp_dir().join(format!("msx-asm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("s.pat"), vec![0xFFu8; 32]).unwrap();
        std::fs::write(
            dir.join("p.asm"),
            msx1_example_rom("s.pat", "p.rom", true, 4, &[(40, 30, 0, 15)]),
        )
        .unwrap();
        let out = Command::new("sjasmplus")
            .args(["--nologo", "p.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(std::fs::metadata(dir.join("p.rom")).unwrap().len(), 16384);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Vérifie la syntaxe avec sjasmplus s'il est installé.
    #[test]
    fn example_assembles_with_sjasmplus() {
        if Command::new("sjasmplus").arg("--version").output().is_err() {
            eprintln!("sjasmplus absent : syntaxe non vérifiée");
            return;
        }
        let dir = std::env::temp_dir().join(format!("zx-asm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("s.zxs"), vec![0u8; 2 * 2 * 8 + 2]).unwrap();
        std::fs::write(
            dir.join("p.asm"),
            zx_example_program("s.zxs", "p.sna", 2, 8, &[(8, 4)]),
        )
        .unwrap();
        let out = Command::new("sjasmplus")
            .args(["--nologo", "p.asm"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        let sna = std::fs::read(dir.join("p.sna")).unwrap();
        assert_eq!(sna.len(), 49179); // en-tête 27 octets + 48 Ko
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

// ---------------------------------------------------------------------------
// Atari 600XL et 800XL (ANTIC + GTIA)
// ---------------------------------------------------------------------------

/// Routine 6502 d'affichage masqué sur un écran bitmap d'ANTIC (modes D, E
/// et F : GRAPHICS 7, 15 et 8), format `atari-bitmap` (voir
/// `native::atari8`), au pixel près.
///
/// - **CPU** : 6502C (SALLY) ; **assembleur** : `vasm6502_oldstyle` ;
/// - **entrée** (page zéro, libre sous l'OS et l'Atari BASIC selon
///   *Mapping the Atari*) : `$CB`/`$CC` = adresse d'une frame,
///   `$CD`/`$CE` = colonne `x` en pixels, `$CF` = ligne `y` ; l'écran est à
///   l'adresse de `SAVMSC` (`$58`/`$59`), 40 octets par ligne, lignes
///   consécutives (la liste d'affichage recharge l'adresse au passage
///   d'une frontière de 4 Ko) ;
/// - **effet** : avec le bloc du décalage `x mod P`, pour chaque octet
///   `écran = (écran AND masque) OR données` ;
/// - **sortie** : `C` = 0 si la frame est dessinée ; `C` = 1 et **rien**
///   n'est écrit si elle dépasse la ligne (`x / P + L > 40`, soit `x + w`
///   au-delà de la largeur) ou l'écran (`y + h` au-delà des lignes) ;
/// - **détruit** : A, X, Y, `$CB`–`$D1` ; interruptions non modifiées ;
///   variables internes dans la routine (elle doit être en RAM).
pub fn atari_draw_routine(bitmap: crate::native::atari8::Bitmap) -> String {
    let shifts = bitmap.ppb.trailing_zeros();
    let lsr = "        lsr\n".repeat(shifts as usize - 1);
    format!(
        r#"; ---------------------------------------------------------------------------
; atari_draw : sprite masqué sur l'écran bitmap ANTIC {antic:X} (format atari-bitmap).
;   CPU 6502C (SALLY), vasm6502_oldstyle ; Atari 600XL et 800XL.
;   Entrée (page zéro) : $CB/$CC = frame, $CD/$CE = colonne x en pixels,
;   $CF = ligne y. Écran : SAVMSC ($58/$59), 40 octets par ligne.
;   Sortie : C = 0 dessiné ; C = 1 et rien d'écrit si x + w > {width} ou y + h > {lines}.
;   Effet : écran = (écran AND masque) OR données (bloc du décalage x mod {ppb}).
;   Détruit A, X, Y, $CB-$D1 ; interruptions non modifiées.
; ---------------------------------------------------------------------------
ad_done:
        clc                     ; (sorties placées avant l'entrée : branches courtes)
        rts
ad_out:
        sec
        rts
atari_draw:
        ldy #0
        lda ($CB),y             ; hauteur h
        beq ad_done
        sta ad_h
        clc
        adc $CF
        bcs ad_out
        cmp #{lines_plus}
        bcs ad_out              ; y + h au-delà de l'écran
        lda $CE
        cmp #2
        bcs ad_out              ; x >= 512
        lda $CD
        and #{ppb_mask}
        sta ad_s                ; décalage s = x mod P
        lsr $CE                 ; colonne en octets = x / P
        ror $CD
        lda $CD
{lsr}        sta ad_bx
        lda ad_s                ; Y = 1 + 3 s : entrée du décalage
        asl
        adc ad_s
        tay
        iny
        lda ($CB),y
        sta ad_w                ; L = octets par ligne du bloc
        clc
        adc ad_bx
        cmp #41
        bcs ad_out              ; au-delà des 40 octets de la ligne
        iny
        lda ($CB),y             ; décalage du bloc dans la frame
        sta ad_t
        iny
        lda ($CB),y
        tax
        clc                     ; $CB/$CC = masques du bloc
        lda $CB
        adc ad_t
        sta $CB
        txa
        adc $CC
        sta $CC
        clc                     ; $CD/$CE = données (masques + L)
        lda $CB
        adc ad_w
        sta $CD
        lda $CC
        adc #0
        sta $CE
        lda #0                  ; $D0/$D1 = SAVMSC + 40 y + x / P
        sta $D1
        lda $CF
        asl
        rol $D1
        asl
        rol $D1
        asl
        rol $D1
        sta ad_t                ; 8 y
        ldx $D1
        stx ad_t2
        asl
        rol $D1
        asl
        rol $D1                 ; 32 y
        clc
        adc ad_t
        sta $D0
        lda $D1
        adc ad_t2
        sta $D1                 ; 40 y
        clc
        lda $D0
        adc $58
        sta $D0
        lda $D1
        adc $59
        sta $D1
        clc
        lda $D0
        adc ad_bx
        sta $D0
        lda $D1
        adc #0
        sta $D1
        lda ad_w                ; pas d'une ligne du bloc : 2 L
        asl
        sta ad_t
ad_row:
        ldy #0
ad_byte:
        lda ($D0),y
        and ($CB),y             ; masque
        ora ($CD),y             ; données
        sta ($D0),y
        iny
        cpy ad_w
        bne ad_byte
        clc                     ; ligne suivante du bloc : + 2 L
        lda $CB
        adc ad_t
        sta $CB
        lda $CC
        adc #0
        sta $CC
        clc
        lda $CD
        adc ad_t
        sta $CD
        lda $CE
        adc #0
        sta $CE
        clc                     ; ligne suivante de l'écran : + 40
        lda $D0
        adc #40
        sta $D0
        lda $D1
        adc #0
        sta $D1
        dec ad_h
        bne ad_row
        clc
        rts
ad_h:   byte 0
ad_s:   byte 0
ad_bx:  byte 0
ad_w:   byte 0
ad_t:   byte 0
ad_t2:  byte 0
"#,
        antic = bitmap.antic,
        width = bitmap.width,
        lines = bitmap.lines,
        lines_plus = bitmap.lines + 1,
        ppb = bitmap.ppb,
        ppb_mask = bitmap.ppb - 1,
        lsr = lsr,
    )
}

/// Routine 6502 de copie d'une frame `atari-player` dans la mémoire d'un
/// joueur (ou des missiles réunis en cinquième joueur).
///
/// - **CPU** : 6502C (SALLY) ; **assembleur** : `vasm6502_oldstyle` ;
/// - **entrée** (page zéro) : `$CB`/`$CC` = frame (`h` puis `h` octets),
///   `$CD`/`$CE` = début de la zone de l'objet (`native::atari8::pm_area`),
///   `$CF` = premier octet `y` dans la zone (ligne de balayage `y` en
///   simple ligne, `2y` et `2y + 1` en double ligne) ;
/// - **effet** : copie des `h` octets en `zone + y` ; les autres octets de
///   la zone ne changent pas (pour déplacer verticalement, effacer
///   l'ancienne position ou prévoir des lignes vides autour du dessin) ;
/// - **sortie** : `C` = 0 si copié ; `C` = 1 et rien d'écrit si `y + h`
///   dépasse la zone (256 octets en simple ligne, 128 en double ligne) ;
/// - **détruit** : A, Y, `$CB`–`$CE` ; interruptions non modifiées.
pub fn atari_pm_routine(double_line: bool) -> String {
    let (bytes, check) = if double_line {
        (
            128,
            "        cmp #128\n        bcs apm_out             ; au-delà des 128 octets\n",
        )
    } else {
        (256, "")
    };
    format!(
        r#"; ---------------------------------------------------------------------------
; atari_pm_put : copie d'une frame atari-player dans la zone d'un joueur ({bytes} octets).
;   CPU 6502C (SALLY), vasm6502_oldstyle ; Atari 600XL et 800XL.
;   Entrée (page zéro) : $CB/$CC = frame (h puis h octets), $CD/$CE = zone
;   du joueur (PMBASE + ...), $CF = premier octet y dans la zone.
;   Sortie : C = 0 copié ; C = 1 et rien d'écrit si y + h > {bytes}.
;   Détruit A, Y, $CB-$CE ; interruptions non modifiées.
; ---------------------------------------------------------------------------
atari_pm_put:
        ldy #0
        lda ($CB),y             ; hauteur h
        beq apm_done
        sta apm_h
        sec
        sbc #1
        clc
        adc $CF                 ; y + h - 1
        bcs apm_out             ; au-delà de la zone
{check}        clc                     ; destination = zone + y
        lda $CD
        adc $CF
        sta $CD
        lda $CE
        adc #0
        sta $CE
        inc $CB                 ; octets du joueur : frame + 1
        bne apm_copy0
        inc $CC
apm_copy0:
        ldy #0
apm_copy:
        lda ($CB),y
        sta ($CD),y
        iny
        cpy apm_h
        bne apm_copy
apm_done:
        clc
        rts
apm_out:
        sec
        rts
apm_h:  byte 0
"#
    )
}

/// Objet placé par le programme d'exemple des joueurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtariPmPlacement {
    /// Joueur 0 à 3 ou cinquième joueur (missiles).
    pub object: crate::native::atari8::PmObject,
    /// Décalage de la frame `atari-player` dans le fichier de données.
    pub data_offset: u16,
    /// Position horizontale (`HPOSP`, horloges couleur ; 48 = bord gauche
    /// du champ de jeu normal).
    pub hpos: u8,
    /// Premier octet dans la zone de l'objet (ligne de balayage en simple
    /// ligne, moitié en double ligne).
    pub y: u8,
    /// Largeur `SIZEP` : 0 (×1), 1 (×2) ou 3 (×4) ; ignorée pour le
    /// cinquième joueur (×1).
    pub size: u8,
    /// Registre de couleur (`COLPMn`, ou `COLPF3` pour le cinquième joueur).
    pub colour: u8,
}

/// Contenu du programme d'exemple Atari.
#[derive(Debug, Clone, Copy)]
pub enum AtariContent<'a> {
    /// Sprite logiciel : frame `atari-bitmap` dessinée aux positions `(x, y)`.
    Bitmap {
        /// Positions en pixels.
        positions: &'a [(u16, u8)],
    },
    /// Joueurs : objets copiés et placés.
    Players {
        /// Résolution double ligne (bit 4 de `DMACTL` à 0).
        double_line: bool,
        /// Multicolore (bit 5 de `PRIOR`).
        multicolor: bool,
        /// Objets.
        objects: &'a [AtariPmPlacement],
    },
}

/// Paramètres du programme d'exemple Atari 600XL / 800XL.
#[derive(Debug, Clone, Copy)]
pub struct AtariExample<'a> {
    /// Organisation mémoire (option `memoire`).
    pub memory: crate::native::atari8::Memory,
    /// Écran bitmap affiché (fond des joueurs, ou écran du sprite).
    pub bitmap: crate::native::atari8::Bitmap,
    /// Fichier de données inclus (`incbin`).
    pub data: &'a str,
    /// Registres `COLBK`, `COLPF0`, `COLPF1`, `COLPF2`, `COLPF3`.
    pub colours: [u8; 5],
    /// Motif du fond : octets pairs et impairs de l'écran.
    pub pattern: [u8; 2],
    /// Contenu.
    pub content: AtariContent<'a>,
}

/// Programme d'exemple Atari 600XL / 800XL : source `vasm6502_oldstyle`
/// qui produit **directement** un fichier binaire `.xex` de l'Atari DOS 2
/// (`vasm6502_oldstyle -Fbin -o exemple.xex exemple.s` : en-tête `$FFFF`,
/// un segment pour le programme et ses données, un segment pour `RUNAD`).
///
/// Déroulement : DMA d'ANTIC coupé (`SDMCTL` et `DMACTL`), liste
/// d'affichage copiée, écran rempli du motif, couleurs écrites dans les
/// ombres de l'OS (`COLOR0`–`COLOR4`, `PCOLR0`–`PCOLR3`, `GPRIOR`, recopiées
/// par l'interruption de balayage vertical), puis sprite dessiné
/// (`atari_draw`) ou joueurs copiés (`atari_pm_put`) et placés (`HPOSP`,
/// `SIZEP`, `HPOSM`, `PMBASE`, `GRACTL`), liste d'affichage (`SDLSTL`) et
/// DMA (`SDMCTL`) en dernier ; boucle finale qui remet à zéro `ATRACT`
/// (`$4D`) pour empêcher le changement de couleurs de l'économiseur
/// d'écran. Le programme ne rend pas la main.
pub fn atari_example_xex(e: &AtariExample<'_>) -> String {
    use crate::native::atari8::{PmObject, display_list, pm_area};
    let m = e.memory;
    let b = e.bitmap;
    let dl = display_list(b.antic, b.lines, m.screen(), m.dlist());
    let mut dl_text = String::new();
    for chunk in dl.chunks(16) {
        let bytes: Vec<String> = chunk.iter().map(|v| format!("${v:02X}")).collect();
        dl_text.push_str(&format!("        byte {}\n", bytes.join(",")));
    }
    let pages = b.screen_bytes() / 256;
    let mut body = String::new();
    let routine;
    let (dmactl, prior) = match e.content {
        AtariContent::Bitmap { positions } => {
            routine = atari_draw_routine(b);
            body.push_str(
                "        lda #<ATR_SCREEN        ; SAVMSC : écran lu par atari_draw\n        sta $58\n        lda #>ATR_SCREEN\n        sta $59\n"
            );
            for &(x, y) in positions {
                body.push_str(&format!(
                    "        lda #<sprite            ; frame en ({x}, {y})\n        sta $CB\n        lda #>sprite\n        sta $CC\n        lda #<{x}\n        sta $CD\n        lda #>{x}\n        sta $CE\n        lda #{y}\n        sta $CF\n        jsr atari_draw\n"
                ));
            }
            (0x22u8, 0x01u8)
        }
        AtariContent::Players {
            double_line,
            multicolor,
            objects,
        } => {
            routine = atari_pm_routine(double_line);
            body.push_str(
                "        lda #<ATR_PM            ; mémoire des joueurs effacée (2 Ko)\n        sta $CB\n        lda #>ATR_PM\n        sta $CC\n        lda #8\n        sta $CD\n        lda #0\n        tay\nae_clr:\n        sta ($CB),y\n        iny\n        bne ae_clr\n        inc $CC\n        dec $CD\n        bne ae_clr\n"
            );
            let mut fifth = false;
            for o in objects {
                let area = pm_area(m.pm_base(), double_line, o.object);
                let label = match o.object {
                    PmObject::Player(n) => format!("joueur {n}"),
                    PmObject::Fifth => "missiles (cinquième joueur)".to_owned(),
                };
                body.push_str(&format!(
                    "        lda #<(sprite+{off})       ; {label} : zone ${area:04X}, octet {y}\n        sta $CB\n        lda #>(sprite+{off})\n        sta $CC\n        lda #${lo:02X}\n        sta $CD\n        lda #${hi:02X}\n        sta $CE\n        lda #{y}\n        sta $CF\n        jsr atari_pm_put\n",
                    off = o.data_offset,
                    y = o.y,
                    lo = area & 0xFF,
                    hi = area >> 8,
                ));
                match o.object {
                    PmObject::Player(n) => {
                        let n = n & 3;
                        body.push_str(&format!(
                            "        lda #{hpos}\n        sta ${hp:04X}               ; HPOSP{n}\n        lda #{size}\n        sta ${sp:04X}               ; SIZEP{n}\n        lda #${c:02X}\n        sta {pc}                 ; PCOLR{n}\n",
                            hpos = o.hpos,
                            hp = 0xD000 + u16::from(n),
                            size = o.size,
                            sp = 0xD008 + u16::from(n),
                            c = o.colour,
                            pc = 704 + u16::from(n),
                        ));
                    }
                    PmObject::Fifth => {
                        fifth = true;
                        for k in 0..4u16 {
                            body.push_str(&format!(
                                "        lda #{}\n        sta ${:04X}               ; HPOSM{}\n",
                                u16::from(o.hpos) + 2 * k,
                                0xD007 - k,
                                3 - k
                            ));
                        }
                        body.push_str(&format!(
                            "        lda #0\n        sta $D00C               ; SIZEM : missiles ×1\n        lda #${:02X}\n        sta 711                 ; COLOR3 : couleur du cinquième joueur\n",
                            o.colour
                        ));
                    }
                }
            }
            body.push_str(
                "        lda #>ATR_PM\n        sta $D407               ; PMBASE\n        lda #3\n        sta $D01D               ; GRACTL : joueurs et missiles reçus\n"
            );
            let dmactl = if double_line { 0x2E } else { 0x3E };
            let prior = 0x01 | if fifth { 0x10 } else { 0 } | if multicolor { 0x20 } else { 0 };
            (dmactl, prior)
        }
    };
    let what = match e.content {
        AtariContent::Bitmap { .. } => {
            "Programme Atari 600XL / 800XL d'exemple généré par l'éditeur de sprites rétro (sprite logiciel, atari_draw)."
        }
        AtariContent::Players { .. } => {
            "Programme Atari 600XL / 800XL d'exemple généré par l'éditeur de sprites rétro (joueurs, atari_pm_put)."
        }
    };
    let colour_lines: String = [
        (712, "COLOR4 (COLBK)"),
        (708, "COLOR0 (COLPF0)"),
        (709, "COLOR1 (COLPF1)"),
        (710, "COLOR2 (COLPF2)"),
        (711, "COLOR3 (COLPF3)"),
    ]
    .iter()
    .zip(e.colours)
    .map(|(&(addr, name), c)| {
        format!("        lda #${c:02X}\n        sta {addr}                 ; {name}\n")
    })
    .collect();
    format!(
        r#"; {what}
; Assemblage : vasm6502_oldstyle -Fbin -o exemple.xex exemple.s
; Fichier .xex (binaire de l'Atari DOS 2) : $FFFF, segment du programme, segment RUNAD ($02E0).
; Programme et données : ${code:04X}-${code_end:04X} ; joueurs : ${pm:04X} ; liste d'affichage : ${dlist:04X}.
; Écran : ${screen:04X}-${screen_end:04X} (ANTIC {antic:X}, {lines} lignes).
ATR_SCREEN = ${screen:04X}
ATR_DLIST = ${dlist:04X}
ATR_PM = ${pm:04X}
        org ${load:04X}
        word $FFFF,start,fin-1
start:  cld
        lda #0
        sta 559                 ; SDMCTL : DMA d'ANTIC coupé (ombre)
        sta $D400               ; DMACTL : coupé tout de suite
        sta $D01D               ; GRACTL : joueurs et missiles coupés
        ldx #0                  ; liste d'affichage copiée
ae_dl:  lda ae_dlist,x
        sta ATR_DLIST,x
        inx
        cpx #ae_dlend-ae_dlist
        bne ae_dl
        lda #<ATR_SCREEN        ; écran : motif de fond
        sta $CB
        lda #>ATR_SCREEN
        sta $CC
        lda #{pages}
        sta $CD
        ldy #0
ae_fill:
        lda ae_pat
        sta ($CB),y
        iny
        lda ae_pat+1
        sta ($CB),y
        iny
        bne ae_fill
        inc $CC
        dec $CD
        bne ae_fill
{colour_lines}{body}        lda #${prior:02X}
        sta 623                 ; GPRIOR (ombre de PRIOR)
        lda #<ATR_DLIST
        sta 560                 ; SDLSTL : liste d'affichage
        lda #>ATR_DLIST
        sta 561
        lda #${dmactl:02X}
        sta 559                 ; SDMCTL : DMA d'ANTIC
ae_hang:
        lda #0
        sta $4D                 ; ATRACT : pas d'économiseur d'écran
        jmp ae_hang
ae_pat: byte ${p0:02X},${p1:02X}
ae_dlist:
{dl_text}ae_dlend:
{routine}sprite:
        incbin "{data}"
fin:
        word $02E0,$02E1,start
"#,
        code = m.code(),
        code_end = m.code_end() - 1,
        pm = m.pm_base(),
        dlist = m.dlist(),
        screen = m.screen(),
        screen_end = u32::from(m.screen()) + b.screen_bytes() - 1,
        antic = b.antic,
        lines = b.lines,
        load = m.code() - 6,
        p0 = e.pattern[0],
        p1 = e.pattern[1],
        data = e.data,
    )
}

/// Taille maximale du programme d'exemple Atari (code et données) pour
/// l'organisation `memory` : de l'adresse de chargement à la mémoire des
/// joueurs.
pub fn atari_example_max(memory: crate::native::atari8::Memory) -> usize {
    usize::from(memory.code_end() - memory.code())
}

// ---------------------------------------------------------------------------
// Dragon 32 et Dragon 64 (6809E, vasm6809_oldstyle)
// ---------------------------------------------------------------------------

/// Routine 6809 d'affichage masqué Dragon (`vasm6809_oldstyle`), pour le
/// format `dragon-bitmap` de [`crate::native::dragon`] : **code
/// relogeable** (aucune adresse absolue), indépendant du mode (pixels par
/// octet lus dans l'en-tête de la frame, géométrie de l'écran lue dans un
/// descripteur).
///
/// - Entrée : `X` = frame, `A` = colonne `x` en pixels (0–255), `B` =
///   ligne `y`, `U` = descripteur de l'écran (adresse sur 2 octets, poids
///   fort d'abord, octets par ligne, lignes) ;
/// - sortie : `C` = 0 dessiné (ou hauteur nulle) ; `C` = 1 et rien d'écrit
///   si `x / P + L > octets par ligne` ou `y + h > lignes` ;
/// - effet : `écran = (écran AND masque) OR données` avec le bloc du
///   décalage `x mod P` ;
/// - détruit `X` et `CC` ; préserve `A`, `B`, `Y`, `U`, `DP` ; 12 octets de
///   pile avec l'adresse de retour ; interruptions non modifiées.
pub const DRAGON_DRAW: &str = r#"; ---------------------------------------------------------------------------
; dragon_draw : sprite masqué sur un écran graphique du VDG (format dragon-bitmap).
;   CPU 6809E, vasm6809_oldstyle ; Dragon 32 et Dragon 64 ; code relogeable.
;   Entrée : X = frame, A = colonne x en pixels, B = ligne y,
;   U = descripteur de l'écran : adresse (2 octets), octets par ligne, lignes.
;   Sortie : C = 0 dessiné ; C = 1 et rien d'écrit si x / P + L > octets par ligne ou y + h > lignes.
;   Effet : écran = (écran AND masque) OR données (bloc du décalage x mod P).
;   Détruit X et CC ; préserve A, B, Y, U ; pile : 12 octets ; interruptions non modifiées.
; ---------------------------------------------------------------------------
dragon_draw:
        pshs    u,y,d           ; x en 4,s et y en 5,s après les variables
        leas    -4,s            ; 0,s = h ; 1,s = L ; 2,s = pas ; 3,s = colonne
        ldb     ,x              ; hauteur h
        beq     dd_ok
        stb     ,s
        addb    5,s             ; y + h
        bcs     dd_out
        cmpb    3,u
        bhi     dd_out          ; au-delà des lignes de l'écran
        lda     1,x             ; P = pixels par octet
        deca
        anda    4,s             ; décalage s = x mod P
        ldb     #3
        mul
        addb    #2
        leay    b,x             ; Y = entrée du décalage : frame + 2 + 3 s
        lda     ,y
        sta     1,s             ; L = octets par ligne du bloc
        ldb     4,s             ; colonne en octets = x / P
        lsrb
        lsrb
        lda     1,x
        cmpa    #8
        bne     dd_p4
        lsrb
dd_p4:
        stb     3,s
        tfr     b,a
        adda    1,s
        cmpa    2,u
        bhi     dd_out          ; au-delà des octets de la ligne
        lda     2,u             ; pas = octets par ligne - L
        suba    1,s
        sta     2,s
        ldd     1,y             ; position du bloc dans la frame
        leax    d,x             ; X = masques du bloc
        lda     5,s             ; Y = écran + y × octets par ligne + colonne
        ldb     2,u
        mul
        addd    ,u
        addb    3,s
        adca    #0
        tfr     d,y
        ldb     1,s             ; U = données (masques + L)
        leau    b,x
dd_row:
        ldb     1,s
dd_byte:
        lda     ,y
        anda    ,x+             ; masque
        ora     ,u+             ; données
        sta     ,y+
        decb
        bne     dd_byte
        ldb     1,s             ; ligne suivante du bloc : + L
        abx
        leau    b,u
        ldb     2,s             ; ligne suivante de l'écran
        leay    b,y
        dec     ,s
        bne     dd_row
dd_ok:
        andcc   #$FE            ; C = 0
        bra     dd_end
dd_out:
        orcc    #$01            ; C = 1 : refusé
dd_end:
        leas    4,s
        puls    d,y,u,pc
"#;

/// Programme principal de l'exemple Dragon (après [`DRAGON_DRAW`]) : code
/// constant et relogeable qui lit ses paramètres dans la table `params`
/// placée juste après lui (voir [`dragon_example_params`]).
const DRAGON_DRIVER: &str = r#"start:
        orcc    #$50            ; IRQ et FIRQ masquées
        leau    params,pcr      ; U = paramètres (descripteur de l'écran en tête)
        lda     5,u             ; SAM : mode V2-V0 ($FFC0-$FFC5)
        ldb     #3
        ldx     #$FFC0
        bsr     sam_bits
        lda     ,u              ; SAM : F6-F0 = adresse de l'écran / 512 ($FFC6-$FFD3)
        lsra
        ldb     #7
        ldx     #$FFC6
        bsr     sam_bits
        lda     $FF22           ; PIA 1, port B : bits 0 à 2 conservés
        anda    #$07
        ora     4,u             ; A/G, GM2-GM0, CSS
        sta     $FF22
        ldx     ,u              ; écran : motif de fond
        lda     3,u
        pshs    a               ; lignes restantes
        ldd     6,u             ; motif : A puis B
fill_line:
        pshs    d
        ldb     2,u             ; mots par ligne = octets par ligne / 2
        lsrb
        clra
        tfr     d,y
        puls    d
fill_word:
        std     ,x++
        leay    -1,y
        bne     fill_word
        exg     a,b             ; motif décalé d'un octet à la ligne suivante
        dec     ,s
        bne     fill_line
        leas    1,s
        lda     8,u             ; nombre de positions
        pshs    a
        leay    9,u             ; Y = positions (x, y)
draw_next:
        leax    9,u             ; X = frame, après les positions
        ldb     8,u
        aslb
        abx
        lda     ,y+
        ldb     ,y+
        lbsr    dragon_draw
        dec     ,s
        bne     draw_next
        leas    1,s
done:
        bra     done            ; boucle finale
sam_bits:
        lsra                    ; A = valeur, B = nombre de bits, X = adresse du bit 0
        bcc     sam_clear
        sta     1,x             ; adresse impaire : bit à 1
        bra     sam_next
sam_clear:
        sta     ,x              ; adresse paire : bit à 0
sam_next:
        leax    2,x
        decb
        bne     sam_bits
        rts
"#;

/// Octets produits par `vasm6809_oldstyle` pour [`DRAGON_DRAW`] suivi du
/// programme principal de l'exemple (code relogeable, identique pour tous
/// les modes et organisations mémoire) ; le test
/// `dragon_example_matches_vasm` les compare à l'assemblage de
/// `exemple.s` quand vasm est présent.
#[rustfmt::skip]
pub const DRAGON_EXAMPLE_CODE: &[u8] = &[
    0x34, 0x66, 0x32, 0x7C, 0xE6, 0x84, 0x27, 0x64, 0xE7, 0xE4, 0xEB, 0x65,
    0x25, 0x62, 0xE1, 0x43, 0x22, 0x5E, 0xA6, 0x01, 0x4A, 0xA4, 0x64, 0xC6,
    0x03, 0x3D, 0xCB, 0x02, 0x31, 0x85, 0xA6, 0xA4, 0xA7, 0x61, 0xE6, 0x64,
    0x54, 0x54, 0xA6, 0x01, 0x81, 0x08, 0x26, 0x01, 0x54, 0xE7, 0x63, 0x1F,
    0x98, 0xAB, 0x61, 0xA1, 0x42, 0x22, 0x39, 0xA6, 0x42, 0xA0, 0x61, 0xA7,
    0x62, 0xEC, 0x21, 0x30, 0x8B, 0xA6, 0x65, 0xE6, 0x42, 0x3D, 0xE3, 0xC4,
    0xEB, 0x63, 0x89, 0x00, 0x1F, 0x02, 0xE6, 0x61, 0x33, 0x85, 0xE6, 0x61,
    0xA6, 0xA4, 0xA4, 0x80, 0xAA, 0xC0, 0xA7, 0xA0, 0x5A, 0x26, 0xF5, 0xE6,
    0x61, 0x3A, 0x33, 0xC5, 0xE6, 0x62, 0x31, 0xA5, 0x6A, 0xE4, 0x26, 0xE6,
    0x1C, 0xFE, 0x20, 0x02, 0x1A, 0x01, 0x32, 0x64, 0x35, 0xE6, 0x1A, 0x50,
    0x33, 0x8C, 0x67, 0xA6, 0x45, 0xC6, 0x03, 0x8E, 0xFF, 0xC0, 0x8D, 0x4F,
    0xA6, 0xC4, 0x44, 0xC6, 0x07, 0x8E, 0xFF, 0xC6, 0x8D, 0x45, 0xB6, 0xFF,
    0x22, 0x84, 0x07, 0xAA, 0x44, 0xB7, 0xFF, 0x22, 0xAE, 0xC4, 0xA6, 0x43,
    0x34, 0x02, 0xEC, 0x46, 0x34, 0x06, 0xE6, 0x42, 0x54, 0x4F, 0x1F, 0x02,
    0x35, 0x06, 0xED, 0x81, 0x31, 0x3F, 0x26, 0xFA, 0x1E, 0x89, 0x6A, 0xE4,
    0x26, 0xEA, 0x32, 0x61, 0xA6, 0x48, 0x34, 0x02, 0x31, 0x49, 0x30, 0x49,
    0xE6, 0x48, 0x58, 0x3A, 0xA6, 0xA0, 0xE6, 0xA0, 0x17, 0xFF, 0x35, 0x6A,
    0xE4, 0x26, 0xEF, 0x32, 0x61, 0x20, 0xFE, 0x44, 0x24, 0x04, 0xA7, 0x01,
    0x20, 0x02, 0xA7, 0x84, 0x30, 0x02, 0x5A, 0x26, 0xF2, 0x39,
];

/// Position de l'étiquette `start` (point d'entrée) dans
/// [`DRAGON_EXAMPLE_CODE`].
pub const DRAGON_EXAMPLE_START: u16 = 0x76;

/// Paramètres du programme d'exemple Dragon.
#[derive(Debug, Clone, Copy)]
pub struct DragonExample<'a> {
    /// Organisation mémoire (option `memoire`).
    pub memory: crate::native::dragon::Memory,
    /// Écran graphique.
    pub graphics: sprite_hardware::profiles::dragon::Graphics,
    /// Fichier de la frame inclus (`incbin`).
    pub data: &'a str,
    /// Motif du fond : octets pairs et impairs de la première ligne
    /// (inversés d'une ligne à l'autre).
    pub pattern: [u8; 2],
    /// Positions (x, y) en pixels de la frame (1 à 255).
    pub positions: &'a [(u8, u8)],
}

/// Table `params` du programme d'exemple : descripteur de l'écran de
/// [`DRAGON_DRAW`] (adresse [`crate::native::dragon::SCREEN`], octets par
/// ligne, lignes), bits du PIA (`$FF22`), mode `V` du SAM, motif (2
/// octets), nombre de positions, positions (x, y).
pub fn dragon_example_params(e: &DragonExample<'_>) -> Vec<u8> {
    let g = e.graphics;
    let mut out = crate::native::dragon::SCREEN.to_be_bytes().to_vec();
    out.extend([
        g.bytes_per_line() as u8,
        g.lines as u8,
        g.pia_bits(),
        g.sam_v,
        e.pattern[0],
        e.pattern[1],
        e.positions.len() as u8,
    ]);
    for &(x, y) in e.positions {
        out.extend([x, y]);
    }
    out
}

/// Octets chargés en [`crate::native::dragon::Memory::ORG`] par le
/// programme d'exemple : [`DRAGON_EXAMPLE_CODE`], table
/// [`dragon_example_params`], frame `frame` (format `dragon-bitmap`).
pub fn dragon_example_binary(e: &DragonExample<'_>, frame: &[u8]) -> Vec<u8> {
    let mut out = DRAGON_EXAMPLE_CODE.to_vec();
    out.extend(dragon_example_params(e));
    out.extend_from_slice(frame);
    out
}

/// Source `vasm6809_oldstyle` du programme d'exemple Dragon :
/// `vasm6809_oldstyle -Fbin -o exemple.bin exemple.s` produit exactement
/// les octets de [`dragon_example_binary`] (binaire brut à charger en
/// [`crate::native::dragon::Memory::ORG`], entrée en `start`).
pub fn dragon_example_source(e: &DragonExample<'_>) -> String {
    use std::fmt::Write as _;
    let g = e.graphics;
    let org = crate::native::dragon::Memory::ORG;
    let mut pos = String::new();
    for &(x, y) in e.positions {
        // Écriture dans une String : ne peut pas échouer.
        let _ = writeln!(pos, "        fcb     {x},{y}");
    }
    format!(
        r#"; Programme Dragon 32 / Dragon 64 d'exemple généré par l'éditeur de sprites rétro.
; CPU 6809E ; assemblage : vasm6809_oldstyle -Fbin -o exemple.bin exemple.s
; Binaire brut chargé en ${org:04X}, entrée en start ; exemple.cas contient ces octets (CLOADM puis EXEC).
; Mémoire : {kib} Ko, programme et données de ${org:04X} à ${end:04X} au plus ; écran en ${screen:04X}.
        org     ${org:04X}
{draw}{driver}params:
        fdb     ${screen:04X}           ; adresse de l'écran
        fcb     {bpl},{lines}          ; octets par ligne, lignes
        fcb     ${pia:02X}             ; PIA 1 : A/G, GM2-GM0, CSS (PMODE {pmode}, CSS {css})
        fcb     {sam}               ; SAM : mode V2-V0
        fcb     ${p0:02X},${p1:02X}         ; motif du fond
        fcb     {n}               ; nombre de positions
{pos}frame:
        incbin  "{data}"
"#,
        kib = e.memory.kib(),
        end = e.memory.end() - 1,
        screen = crate::native::dragon::SCREEN,
        draw = DRAGON_DRAW,
        driver = DRAGON_DRIVER,
        bpl = g.bytes_per_line(),
        lines = g.lines,
        pia = g.pia_bits(),
        pmode = g.pmode,
        css = g.css,
        sam = g.sam_v,
        p0 = e.pattern[0],
        p1 = e.pattern[1],
        n = e.positions.len(),
        data = e.data,
    )
}

// ---------------------------------------------------------------------------
// Acorn Electron (6502, vasm6502_oldstyle)
// ---------------------------------------------------------------------------

/// Routine 6502 d'affichage masqué Electron (`vasm6502_oldstyle`), pour le
/// format `electron-bitmap` de [`crate::native::electron`] : **code
/// relogeable** (branchements relatifs seulement, aucune adresse absolue),
/// indépendant du mode (pixels par octet et hauteur lus dans l'en-tête de la
/// frame, géométrie de l'écran lue dans un descripteur).
///
/// - Entrée (page zéro, zone `&70`–`&8F` laissée à l'utilisateur par le
///   BASIC) : `&70`/`&71` = frame, `&72`/`&73` = colonne `x` en pixels,
///   `&74` = ligne `y`, `&75`/`&76` = descripteur de l'écran (début sur
///   2 octets, octets par rangée de caractères sur 2 octets, octets par
///   ligne, rangées de 8 lignes), mots de poids faible d'abord ;
/// - sortie : `C` = 0 dessiné (ou hauteur nulle) ; `C` = 1 et rien d'écrit
///   si `x / P + L > octets par ligne` ou `y + h > 8 × rangées` ;
/// - effet : `écran = (écran AND masque) OR données` avec le bloc du
///   décalage `x mod P`, cellule de caractère par cellule (passage à la
///   rangée suivante après la ligne 7 d'une cellule) ;
/// - détruit `A`, `X`, `Y` et `&77`–`&8B` ; préserve `&70`–`&76` ;
///   2 octets de pile (adresse de retour) ; interruptions non modifiées.
pub const ELECTRON_DRAW: &str = r#"; ---------------------------------------------------------------------------
; electron_draw : sprite masqué sur un écran graphique de l'ULA (format electron-bitmap).
;   CPU 6502, vasm6502_oldstyle ; Acorn Electron, modes 0, 1, 2, 4 et 5 ; code relogeable.
;   Entrée (page zéro, zone &70-&8F de l'utilisateur du BASIC) : &70/&71 = frame,
;   &72/&73 = colonne x en pixels, &74 = ligne y, &75/&76 = descripteur de l'écran :
;   début (2 octets), octets par rangée de caractères (2 octets), octets par ligne, rangées.
;   Sortie : C = 0 dessiné ; C = 1 et rien d'écrit si x / P + L > octets par ligne ou y + h > lignes.
;   Effet : écran = (écran AND masque) OR données (bloc du décalage x mod P).
;   Détruit A, X, Y et &77-&8B ; préserve &70-&76 ; pile : 2 octets ; interruptions non modifiées.
; ---------------------------------------------------------------------------
electron_draw:
        ldy     #0
        lda     ($70),y         ; hauteur h (2 octets, poids faible d'abord)
        sta     $77
        iny
        lda     ($70),y
        sta     $78
        ora     $77
        bne     ed_go
        clc                     ; h = 0 : rien à dessiner
        rts
ed_out:
        sec                     ; C = 1 : refusé
        rts
ed_go:
        lda     $77             ; 2h = pas d'une colonne du bloc
        asl     a
        sta     $79
        lda     $78
        rol     a
        sta     $7A
        clc                     ; t = y + h
        lda     $74
        adc     $77
        sta     $8A
        lda     #0
        adc     $78
        sta     $8B
        ldy     #5              ; lignes = rangées × 8
        lda     ($75),y
        asl     a
        asl     a
        asl     a
        tax
        lda     #0
        rol     a
        cmp     $8B
        bcc     ed_out          ; au-delà des lignes de l'écran
        bne     ed_hok
        cpx     $8A
        bcc     ed_out
ed_hok:
        ldy     #2
        lda     ($70),y         ; P = pixels par octet
        tax
        dex
        txa
        and     $72             ; s = x mod P
        sta     $8A
        asl     a
        adc     $8A
        adc     #3              ; entrée du décalage : 3 + 3 s
        tay
        lda     ($70),y
        sta     $7B             ; L = octets par ligne du bloc
        iny
        clc
        lda     ($70),y         ; src = frame + position du bloc
        adc     $70
        sta     $7D
        iny
        lda     ($70),y
        adc     $71
        sta     $7E
        lda     $72             ; colonne = x / P
        sta     $81
        lda     $73
        sta     $82
        ldy     #2
        lda     ($70),y
ed_shift:
        lsr     a
        beq     ed_col
        lsr     $82
        ror     $81
        clc
        bcc     ed_shift
ed_col:
        lda     $82
        bne     ed_out          ; colonne > 255
        clc
        lda     $81
        adc     $7B             ; colonne + L
        bcs     ed_out
        ldy     #4
        cmp     ($75),y
        beq     ed_wok
        bcs     ed_out          ; au-delà des octets de la ligne
ed_wok:
        ldy     #0              ; cellule = début + (y / 8) × rangée + 8 × colonne
        lda     ($75),y
        sta     $7F
        iny
        lda     ($75),y
        sta     $80
        lda     $74
        lsr     a
        lsr     a
        lsr     a
        tax
        beq     ed_rows
ed_rowadd:
        ldy     #2
        clc
        lda     $7F
        adc     ($75),y
        sta     $7F
        iny
        lda     $80
        adc     ($75),y
        sta     $80
        dex
        bne     ed_rowadd
ed_rows:
        lda     #0
        sta     $82
        lda     $81
        asl     a
        rol     $82
        asl     a
        rol     $82
        asl     a
        rol     $82
        clc
        adc     $7F
        sta     $7F
        lda     $82
        adc     $80
        sta     $80
        lda     $7B             ; colonnes restantes
        sta     $7C
        sec
        bcs     ed_column
ed_nextcol:
        clc                     ; colonne suivante du bloc : + 2h
        lda     $7D
        adc     $79
        sta     $7D
        lda     $7E
        adc     $7A
        sta     $7E
        clc                     ; colonne suivante de l'écran : + 8
        lda     $7F
        adc     #8
        sta     $7F
        bcc     ed_column
        inc     $80
ed_column:
        lda     $7F             ; écran = cellule de la colonne
        sta     $81
        lda     $80
        sta     $82
        lda     $74
        and     #7
        sta     $8A             ; ligne dans la cellule = y mod 8
        sec                     ; masques = src - (y mod 8)
        lda     $7D
        sbc     $8A
        sta     $83
        lda     $7E
        sbc     #0
        sta     $84
        clc                     ; données = masques + h
        lda     $83
        adc     $77
        sta     $85
        lda     $84
        adc     $78
        sta     $86
        lda     $77             ; lignes restantes = h
        sta     $87
        lda     $78
        sta     $88
        ldy     $8A
        sec
        bcs     ed_seg
ed_hop:
        bne     ed_nextcol
ed_advance:
        clc                     ; cellule suivante : masques et données + fin, écran + rangée
        lda     $83
        adc     $89
        sta     $83
        bcc     ed_a1
        inc     $84
ed_a1:
        clc
        lda     $85
        adc     $89
        sta     $85
        bcc     ed_a2
        inc     $86
ed_a2:
        ldy     #2
        clc
        lda     $81
        adc     ($75),y
        sta     $81
        iny
        lda     $82
        adc     ($75),y
        sta     $82
        ldy     #0
ed_seg:
        sty     $8A             ; première ligne du segment dans la cellule
        lda     #8
        sec
        sbc     $8A             ; n = 8 - première ligne
        ldx     $88
        bne     ed_n
        cmp     $87
        bcc     ed_n
        lda     $87             ; n = lignes restantes
ed_n:
        sta     $8B
        clc
        adc     $8A
        sta     $89             ; fin du segment
        sec                     ; lignes restantes - n
        lda     $87
        sbc     $8B
        sta     $87
        bcs     ed_byte
        dec     $88
ed_byte:
        lda     ($81),y
        and     ($83),y         ; masque
        ora     ($85),y         ; données
        sta     ($81),y
        iny
        cpy     $89
        bne     ed_byte
        lda     $87
        ora     $88
        bne     ed_advance
        dec     $7C
        bne     ed_hop
        clc                     ; C = 0
        rts
"#;

/// Programme principal de l'exemple Electron (après [`ELECTRON_DRAW`]) :
/// lit la copie de `&FE07` par `OSBYTE &F2`, masque les interruptions,
/// règle l'ULA (mode, début de l'écran, 8 registres de palette), remplit
/// l'écran d'un motif, affiche la frame aux positions de la table `params`
/// (voir [`electron_example_params`]) et boucle (`JMP *`).
const ELECTRON_DRIVER: &str = r#"start:
        lda     #$F2            ; OSBYTE &F2 : copie en mémoire de &FE07
        ldx     #0
        ldy     #$FF
        jsr     $FFF4
        sei                     ; interruptions masquées (curseur et clignotement logiciels arrêtés)
        txa
        and     #$C7            ; mode (bits 5-3) remplacé, autres bits conservés
        ora     params+8
        sta     $FE07
        lda     params+6        ; début de l'écran : &FE02, &FE03
        sta     $FE02
        lda     params+7
        sta     $FE03
        ldx     #7              ; registres de palette &FE08-&FE0F
el_pal:
        lda     params+9,x
        sta     $FE08,x
        dex
        bpl     el_pal
        lda     #0              ; remplissage : octet i = motif((i / 8 + i) mod 8)
        sta     $70
        lda     params+1
        sta     $71
        ldy     #0
el_fill:
        tya
        lsr     a
        lsr     a
        lsr     a
        sta     $72
        tya
        clc
        adc     $72
        and     #7
        tax
        lda     params+17,x
        sta     ($70),y
        iny
        bne     el_fill
        inc     $71
        bpl     el_fill         ; jusqu'à &7FFF
        lda     #<params        ; descripteur de l'écran
        sta     $75
        lda     #>params
        sta     $76
        lda     params+27       ; nombre de positions
        sta     $8E
        lda     #0
        sta     $8F             ; position courante dans la table
el_next:
        lda     params+25       ; frame
        sta     $70
        lda     params+26
        sta     $71
        ldx     $8F
        lda     params+28,x     ; x (2 octets) puis y
        sta     $72
        lda     params+29,x
        sta     $73
        lda     params+30,x
        sta     $74
        jsr     electron_draw
        clc
        lda     $8F
        adc     #3
        sta     $8F
        dec     $8E
        bne     el_next
el_done:
        jmp     el_done         ; boucle finale
"#;

/// Octets produits par `vasm6502_oldstyle` pour [`ELECTRON_DRAW`] suivi du
/// programme principal de l'exemple, **assemblés en `$0000`** ; les octets
/// de poids fort des adresses absolues internes (positions
/// [`ELECTRON_RELOCATIONS`]) reçoivent la page de chargement dans
/// [`electron_example_code`]. Le test `electron_example_matches_vasm` les
/// compare à l'assemblage de `exemple.s` quand vasm est présent.
#[rustfmt::skip]
pub const ELECTRON_EXAMPLE_CODE: &[u8] = &[
    0xA0, 0x00, 0xB1, 0x70, 0x85, 0x77, 0xC8, 0xB1, 0x70, 0x85, 0x78, 0x05,
    0x77, 0xD0, 0x04, 0x18, 0x60, 0x38, 0x60, 0xA5, 0x77, 0x0A, 0x85, 0x79,
    0xA5, 0x78, 0x2A, 0x85, 0x7A, 0x18, 0xA5, 0x74, 0x65, 0x77, 0x85, 0x8A,
    0xA9, 0x00, 0x65, 0x78, 0x85, 0x8B, 0xA0, 0x05, 0xB1, 0x75, 0x0A, 0x0A,
    0x0A, 0xAA, 0xA9, 0x00, 0x2A, 0xC5, 0x8B, 0x90, 0xD8, 0xD0, 0x04, 0xE4,
    0x8A, 0x90, 0xD2, 0xA0, 0x02, 0xB1, 0x70, 0xAA, 0xCA, 0x8A, 0x25, 0x72,
    0x85, 0x8A, 0x0A, 0x65, 0x8A, 0x69, 0x03, 0xA8, 0xB1, 0x70, 0x85, 0x7B,
    0xC8, 0x18, 0xB1, 0x70, 0x65, 0x70, 0x85, 0x7D, 0xC8, 0xB1, 0x70, 0x65,
    0x71, 0x85, 0x7E, 0xA5, 0x72, 0x85, 0x81, 0xA5, 0x73, 0x85, 0x82, 0xA0,
    0x02, 0xB1, 0x70, 0x4A, 0xF0, 0x07, 0x46, 0x82, 0x66, 0x81, 0x18, 0x90,
    0xF6, 0xA5, 0x82, 0xD0, 0x94, 0x18, 0xA5, 0x81, 0x65, 0x7B, 0xB0, 0x8D,
    0xA0, 0x04, 0xD1, 0x75, 0xF0, 0x02, 0xB0, 0x85, 0xA0, 0x00, 0xB1, 0x75,
    0x85, 0x7F, 0xC8, 0xB1, 0x75, 0x85, 0x80, 0xA5, 0x74, 0x4A, 0x4A, 0x4A,
    0xAA, 0xF0, 0x13, 0xA0, 0x02, 0x18, 0xA5, 0x7F, 0x71, 0x75, 0x85, 0x7F,
    0xC8, 0xA5, 0x80, 0x71, 0x75, 0x85, 0x80, 0xCA, 0xD0, 0xED, 0xA9, 0x00,
    0x85, 0x82, 0xA5, 0x81, 0x0A, 0x26, 0x82, 0x0A, 0x26, 0x82, 0x0A, 0x26,
    0x82, 0x18, 0x65, 0x7F, 0x85, 0x7F, 0xA5, 0x82, 0x65, 0x80, 0x85, 0x80,
    0xA5, 0x7B, 0x85, 0x7C, 0x38, 0xB0, 0x18, 0x18, 0xA5, 0x7D, 0x65, 0x79,
    0x85, 0x7D, 0xA5, 0x7E, 0x65, 0x7A, 0x85, 0x7E, 0x18, 0xA5, 0x7F, 0x69,
    0x08, 0x85, 0x7F, 0x90, 0x02, 0xE6, 0x80, 0xA5, 0x7F, 0x85, 0x81, 0xA5,
    0x80, 0x85, 0x82, 0xA5, 0x74, 0x29, 0x07, 0x85, 0x8A, 0x38, 0xA5, 0x7D,
    0xE5, 0x8A, 0x85, 0x83, 0xA5, 0x7E, 0xE9, 0x00, 0x85, 0x84, 0x18, 0xA5,
    0x83, 0x65, 0x77, 0x85, 0x85, 0xA5, 0x84, 0x65, 0x78, 0x85, 0x86, 0xA5,
    0x77, 0x85, 0x87, 0xA5, 0x78, 0x85, 0x88, 0xA4, 0x8A, 0x38, 0xB0, 0x2A,
    0xD0, 0xB1, 0x18, 0xA5, 0x83, 0x65, 0x89, 0x85, 0x83, 0x90, 0x02, 0xE6,
    0x84, 0x18, 0xA5, 0x85, 0x65, 0x89, 0x85, 0x85, 0x90, 0x02, 0xE6, 0x86,
    0xA0, 0x02, 0x18, 0xA5, 0x81, 0x71, 0x75, 0x85, 0x81, 0xC8, 0xA5, 0x82,
    0x71, 0x75, 0x85, 0x82, 0xA0, 0x00, 0x84, 0x8A, 0xA9, 0x08, 0x38, 0xE5,
    0x8A, 0xA6, 0x88, 0xD0, 0x06, 0xC5, 0x87, 0x90, 0x02, 0xA5, 0x87, 0x85,
    0x8B, 0x18, 0x65, 0x8A, 0x85, 0x89, 0x38, 0xA5, 0x87, 0xE5, 0x8B, 0x85,
    0x87, 0xB0, 0x02, 0xC6, 0x88, 0xB1, 0x81, 0x31, 0x83, 0x11, 0x85, 0x91,
    0x81, 0xC8, 0xC4, 0x89, 0xD0, 0xF3, 0xA5, 0x87, 0x05, 0x88, 0xD0, 0xA2,
    0xC6, 0x7C, 0xD0, 0x9C, 0x18, 0x60, 0xA9, 0xF2, 0xA2, 0x00, 0xA0, 0xFF,
    0x20, 0xF4, 0xFF, 0x78, 0x8A, 0x29, 0xC7, 0x0D, 0x19, 0x02, 0x8D, 0x07,
    0xFE, 0xAD, 0x17, 0x02, 0x8D, 0x02, 0xFE, 0xAD, 0x18, 0x02, 0x8D, 0x03,
    0xFE, 0xA2, 0x07, 0xBD, 0x1A, 0x02, 0x9D, 0x08, 0xFE, 0xCA, 0x10, 0xF7,
    0xA9, 0x00, 0x85, 0x70, 0xAD, 0x12, 0x02, 0x85, 0x71, 0xA0, 0x00, 0x98,
    0x4A, 0x4A, 0x4A, 0x85, 0x72, 0x98, 0x18, 0x65, 0x72, 0x29, 0x07, 0xAA,
    0xBD, 0x22, 0x02, 0x91, 0x70, 0xC8, 0xD0, 0xEB, 0xE6, 0x71, 0x10, 0xE7,
    0xA9, 0x11, 0x85, 0x75, 0xA9, 0x02, 0x85, 0x76, 0xAD, 0x2C, 0x02, 0x85,
    0x8E, 0xA9, 0x00, 0x85, 0x8F, 0xAD, 0x2A, 0x02, 0x85, 0x70, 0xAD, 0x2B,
    0x02, 0x85, 0x71, 0xA6, 0x8F, 0xBD, 0x2D, 0x02, 0x85, 0x72, 0xBD, 0x2E,
    0x02, 0x85, 0x73, 0xBD, 0x2F, 0x02, 0x85, 0x74, 0x20, 0x00, 0x00, 0x18,
    0xA5, 0x8F, 0x69, 0x03, 0x85, 0x8F, 0xC6, 0x8E, 0xD0, 0xD7, 0x4C, 0x0E,
    0x02,
];

/// Positions, dans [`ELECTRON_EXAMPLE_CODE`], des octets de poids fort des
/// adresses absolues internes au programme (`params`, `el_done`,
/// `electron_draw`) : ils reçoivent `org >> 8` (chargement à une adresse
/// multiple de 256, les octets de poids faible ne changent donc pas).
pub const ELECTRON_RELOCATIONS: &[usize] = &[
    405, 411, 417, 425, 438, 458, 473, 478, 487, 492, 499, 504, 509, 514, 528,
];

/// Position de l'étiquette `start` (point d'entrée) dans
/// [`ELECTRON_EXAMPLE_CODE`].
pub const ELECTRON_EXAMPLE_START: u16 = 0x186;

/// Position de la boucle finale (`JMP *`) dans [`ELECTRON_EXAMPLE_CODE`].
pub const ELECTRON_EXAMPLE_LOOP: u16 = 0x20E;

/// Code de l'exemple Electron chargé en `org` (multiple de 256) :
/// [`ELECTRON_EXAMPLE_CODE`] relogé.
pub fn electron_example_code(org: u16) -> Vec<u8> {
    let mut code = ELECTRON_EXAMPLE_CODE.to_vec();
    let page = (org >> 8) as u8;
    for &at in ELECTRON_RELOCATIONS {
        code[at] = code[at].wrapping_add(page);
    }
    code
}

/// Paramètres du programme d'exemple Electron.
#[derive(Debug, Clone, Copy)]
pub struct ElectronExample<'a> {
    /// Organisation mémoire (option `memoire`) : adresse de chargement.
    pub memory: crate::native::electron::Memory,
    /// Écran graphique.
    pub graphics: sprite_hardware::profiles::electron::Graphics,
    /// Fichier de la frame inclus (`incbin`).
    pub data: &'a str,
    /// Valeurs des registres de palette `&FE08`–`&FE0F`.
    pub palette: [u8; 8],
    /// Motif du fond : octet de décalage `i` de l'écran = `pattern[(i / 8 +
    /// i) mod 8]`.
    pub pattern: [u8; 8],
    /// Positions (x, y) en pixels de la frame (1 à 255).
    pub positions: &'a [(u16, u8)],
}

/// Table `params` du programme d'exemple : descripteur de l'écran de
/// [`ELECTRON_DRAW`] (début, octets par rangée, octets par ligne, rangées),
/// valeurs de `&FE02` et `&FE03` (début de l'écran / 2, voir le guide
/// avancé, figure 14.2), bits du mode de `&FE07`, 8 registres de palette,
/// motif (8 octets), adresse de la frame, nombre de positions, positions
/// (x sur 2 octets, y), mots de poids faible d'abord.
pub fn electron_example_params(e: &ElectronExample<'_>) -> Vec<u8> {
    let g = e.graphics;
    let base = g.base();
    let frame = electron_example_frame_address(e);
    let mut out = base.to_le_bytes().to_vec();
    out.extend((g.row_bytes() as u16).to_le_bytes());
    out.extend([
        g.columns as u8,
        (sprite_hardware::profiles::electron::Graphics::LINES / 8) as u8,
        ((base >> 1) & 0xE0) as u8,
        (base >> 9) as u8,
        g.ula_mode_bits(),
    ]);
    out.extend(e.palette);
    out.extend(e.pattern);
    out.extend(frame.to_le_bytes());
    out.push(e.positions.len() as u8);
    for &(x, y) in e.positions {
        out.extend(x.to_le_bytes());
        out.push(y);
    }
    out
}

/// Adresse de la frame dans le programme d'exemple (après le code et la
/// table `params`).
pub fn electron_example_frame_address(e: &ElectronExample<'_>) -> u16 {
    e.memory.org() + (ELECTRON_EXAMPLE_CODE.len() + 28 + 3 * e.positions.len()) as u16
}

/// Octets chargés en [`crate::native::electron::Memory::org`] par le
/// programme d'exemple : code relogé ([`electron_example_code`]), table
/// [`electron_example_params`], frame `frame` (format `electron-bitmap`).
pub fn electron_example_binary(e: &ElectronExample<'_>, frame: &[u8]) -> Vec<u8> {
    let mut out = electron_example_code(e.memory.org());
    out.extend(electron_example_params(e));
    out.extend_from_slice(frame);
    out
}

/// Source `vasm6502_oldstyle` du programme d'exemple Electron :
/// `vasm6502_oldstyle -Fbin -o exemple.bin exemple.s` produit exactement les
/// octets de [`electron_example_binary`] (binaire brut à charger en
/// `org`, entrée en `start`).
pub fn electron_example_source(e: &ElectronExample<'_>) -> String {
    use std::fmt::Write as _;
    let g = e.graphics;
    let org = e.memory.org();
    let base = g.base();
    let mut pos = String::new();
    for &(x, y) in e.positions {
        // Écriture dans une String : ne peut pas échouer.
        let _ = writeln!(pos, "        word    {x}\n        byte    {y}");
    }
    let hex = |b: &[u8]| {
        b.iter()
            .map(|v| format!("${v:02X}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        r#"; Programme Acorn Electron d'exemple généré par l'éditeur de sprites rétro.
; CPU 6502 ; assemblage : vasm6502_oldstyle -Fbin -o exemple.bin exemple.s
; Binaire brut chargé en ${org:04X}, entrée en start ; exemple.uef contient ces octets (*RUN EXEMPLE).
; Mémoire : PAGE = ${org:04X} (memoire={mem}), programme et données sous l'écran en ${base:04X}.
        org     ${org:04X}
{draw}{driver}params:
        word    ${base:04X}           ; début de l'écran
        word    {rb}             ; octets par rangée de caractères
        byte    {cols},{rows}           ; octets par ligne, rangées
        byte    ${fe02:02X},${fe03:02X}         ; &FE02, &FE03 : début de l'écran / 2
        byte    ${mode:02X}             ; &FE07 : mode {m} (bits 5-3)
        byte    {pal}  ; registres de palette &FE08-&FE0F
        byte    {pat}  ; motif du fond
        word    frame
        byte    {n}               ; nombre de positions
{pos}frame:
        incbin  "{data}"
"#,
        mem = e.memory.name(),
        draw = ELECTRON_DRAW,
        driver = ELECTRON_DRIVER,
        rb = g.row_bytes(),
        cols = g.columns,
        rows = sprite_hardware::profiles::electron::Graphics::LINES / 8,
        fe02 = (base >> 1) & 0xE0,
        fe03 = base >> 9,
        mode = g.ula_mode_bits(),
        m = g.mode,
        pal = hex(&e.palette),
        pat = hex(&e.pattern),
        n = e.positions.len(),
        data = e.data,
    )
}
