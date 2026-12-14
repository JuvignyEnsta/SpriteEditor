//! Mattel Aquarius et Aquarius II : routine Z80 `aq_draw` et programme
//! d'exemple (sjasmplus).
//!
//! ## Routine `aq_draw` ([`SPRITE`])
//!
//! - **CPU** : Z80 (3,58 MHz). **Assembleur** : sjasmplus (testé en
//!   1.21.0). **Machine** : Aquarius (ROM S1 ou S2), Aquarius II ; écran
//!   texte, caractères en `$3000 + n`, couleurs en `$3400 + n`.
//! - **Données** : une frame `.aqf` ([`crate::native::aquarius`]) : `W`,
//!   `H` en cellules, puis caractère et couleur par cellule ; caractère `$00`
//!   = cellule transparente (non écrite).
//! - **Entrée** : `HL` = frame, `D` = colonne (0 à 39), `E` = rangée des
//!   sprites (0 à 23, rangée `E + 1` de l'écran : la rangée 0 porte la
//!   cellule de la bordure).
//! - **Sortie** : `C` = 0 si la frame est dessinée (ou vide) ; `C` = 1 si
//!   `colonne + W > 40` ou `rangée + H > 24` : rien n'est alors écrit.
//! - **Registres** : `AF`, `BC`, `DE`, `HL` détruits ; `IX`, `IY` et les
//!   registres alternatifs préservés ; 4 octets de pile. Aucune interruption
//!   n'est en jeu (l'Aquarius n'en produit pas sans cartouche).
//! - **Relogeable** : ni variable ni adresse absolue (`JR`, `DJNZ`), seules
//!   les adresses de l'écran (`$3028`) sont fixes.
//! - **Granularité** : la cellule (8 × 8 points).
//!
//! ## Programme d'exemple ([`example_binary`])
//!
//! Chargé après les deux lignes BASIC de lancement
//! ([`crate::native::aquarius::launcher`]) par `CLOAD`, lancé par `RUN` ;
//! elles rangent l'adresse de `start` dans le vecteur de `USR` (`$3804`) et
//! appellent `USR(0)`. `start` relit cette adresse pour trouver `aq_draw` et
//! ses paramètres (code relogeable : `TXTTAB` vaut `$3901` avec la ROM S2,
//! `$38FA` avec la S1, `$3949` sur l'Aquarius II). Il remplit les 25 rangées (bordure comprise) de
//! cellules `$A0` (bloc vide) de papier `(colonne + rangée) mod 16`, dessine
//! la frame aux positions de la table, note dans l'octet `params + 1` les
//! positions refusées (bit `k` : position `k`), puis boucle sans rendre la
//! main au BASIC (qui afficherait « Ok » et ferait défiler l'écran).

/// Routine `aq_draw` (source sjasmplus).
pub const SPRITE: &str = r#"; ---------------------------------------------------------------------------
; aq_draw : sprite en blocs semi-graphiques (format aquarius-blocks, frame .aqf).
;   CPU Z80, sjasmplus ; Mattel Aquarius et Aquarius II (écran $3000, couleurs $3400).
;   Entrée : HL = frame (W, H, puis caractère et couleur par cellule ; caractère 0 : transparente),
;   D = colonne (0-39), E = rangée (0-23 : rangées 1 à 24 de l'écran).
;   Sortie : C = 0 dessiné ; C = 1 et rien d'écrit si colonne + W > 40 ou rangée + H > 24.
;   Détruit AF, BC, DE, HL ; préserve IX, IY et les registres alternatifs ; 4 octets de pile ;
;   sans variable ni adresse absolue : relogeable.
; ---------------------------------------------------------------------------
aq_draw:
        push hl                 ; frame
        ld h,0
        ld l,e                  ; HL = rangée
        ld b,h
        ld c,l
        add hl,hl
        add hl,hl
        add hl,bc               ; 5 × rangée
        add hl,hl
        add hl,hl
        add hl,hl               ; 40 × rangée
        ld c,d
        add hl,bc               ; + colonne
        ld bc,$3028             ; cellule (0, 1) de l'écran
        add hl,bc
        ex (sp),hl              ; HL = frame, pile = adresse de la cellule
        ld c,(hl)               ; W
        inc hl
        ld b,(hl)               ; H
        inc hl
        ld a,b
        or a
        jr z,ad_ok              ; frame vide
        add a,e
        jr c,ad_out
        cp 25
        jr nc,ad_out            ; au-delà de la rangée 23
        ld a,c
        or a
        jr z,ad_ok
        add a,d
        jr c,ad_out
        cp 41
        jr nc,ad_out            ; au-delà de la colonne 39
        ex de,hl                ; DE = cellules
        pop hl                  ; HL = adresse de la cellule
ad_row:
        push bc                 ; B = rangées restantes, C = W
        push hl
        ld b,c
ad_cell:
        ld a,(de)               ; caractère ; 0 = cellule transparente
        inc de
        or a
        jr z,ad_skip
        ld (hl),a
        set 2,h                 ; $3400 + n : mémoire des couleurs
        ld a,(de)
        ld (hl),a
        res 2,h
ad_skip:
        inc de
        inc hl
        djnz ad_cell
        pop hl
        ld bc,40                ; rangée suivante
        add hl,bc
        pop bc
        djnz ad_row
        or a                    ; C = 0 : dessiné
        ret
ad_ok:
        pop hl
        or a                    ; C = 0 : dessiné (frame vide)
        ret
ad_out:
        pop hl
        scf                     ; C = 1 : refusé, rien d'écrit
        ret
"#;

/// Programme principal de l'exemple (avant [`SPRITE`]) ; lit la table
/// `params` qui suit la routine.
pub const DRIVER: &str = r#"start:
        ld hl,($3804)           ; vecteur de USR : adresse de start
        push hl
        ld de,aq_draw-start
        add hl,de
        push hl
        pop iy                  ; IY = aq_draw
        pop hl
        ld de,params-start
        add hl,de
        push hl
        pop ix                  ; IX = params
        ld hl,$3000             ; fond : les 25 rangées, bordure comprise
        ld c,0                  ; C = rangée
ex_row:
        ld d,0                  ; D = colonne
ex_cell:
        ld (hl),$A0             ; bloc semi-graphique vide
        ld a,d                  ; papier = encre = (colonne + rangée) mod 16
        add a,c
        and 15
        ld e,a
        rlca
        rlca
        rlca
        rlca
        or e
        set 2,h
        ld (hl),a
        res 2,h
        inc hl
        inc d
        ld a,d
        cp 40
        jr nz,ex_cell
        inc c
        ld a,c
        cp 25
        jr nz,ex_row
        ld b,(ix+0)             ; nombre de positions
        ld c,1                  ; bit du résultat de la position
        push ix
        pop hl
        ld de,4
        add hl,de               ; HL = première position
ex_draw:
        ld a,b
        or a
        jr z,loop
        push bc
        ld d,(hl)               ; colonne
        inc hl
        ld e,(hl)               ; rangée
        inc hl
        push hl
        push ix
        pop hl
        ld bc,ex_back-params
        add hl,bc
        push hl                 ; adresse de retour (ex_back)
        push ix
        pop hl
        ld c,(ix+2)
        ld b,(ix+3)
        add hl,bc               ; HL = frame
        jp (iy)                 ; aq_draw
ex_back:
        pop hl
        pop bc
        jr nc,ex_next
        ld a,c                  ; refusée : bit mis à 1 dans params+1
        or (ix+1)
        ld (ix+1),a
ex_next:
        sla c
        dec b
        jr ex_draw
loop:
        jr loop                 ; boucle finale
"#;

/// Octets produits par sjasmplus pour [`DRIVER`] suivi de [`SPRITE`] ; le
/// test `aquarius_example_matches_sjasmplus` (et `sprite-verify aquarius`)
/// les compare à l'assemblage de `exemple.asm`. Code relogeable : les
/// octets ne dépendent pas de l'adresse de chargement.
#[rustfmt::skip]
pub const EXAMPLE_CODE: &[u8] = &[
    0x2A, 0x04, 0x38, 0xE5, 0x11, 0x74, 0x00, 0x19, 0xE5, 0xFD, 0xE1, 0xE1,
    0x11, 0xC6, 0x00, 0x19, 0xE5, 0xDD, 0xE1, 0x21, 0x00, 0x30, 0x0E, 0x00,
    0x16, 0x00, 0x36, 0xA0, 0x7A, 0x81, 0xE6, 0x0F, 0x5F, 0x07, 0x07, 0x07,
    0x07, 0xB3, 0xCB, 0xD4, 0x77, 0xCB, 0x94, 0x23, 0x14, 0x7A, 0xFE, 0x28,
    0x20, 0xE8, 0x0C, 0x79, 0xFE, 0x19, 0x20, 0xE0, 0xDD, 0x46, 0x00, 0x0E,
    0x01, 0xDD, 0xE5, 0xE1, 0x11, 0x04, 0x00, 0x19, 0x78, 0xB7, 0x28, 0x2A,
    0xC5, 0x56, 0x23, 0x5E, 0x23, 0xE5, 0xDD, 0xE5, 0xE1, 0x01, 0x9C, 0xFF,
    0x09, 0xE5, 0xDD, 0xE5, 0xE1, 0xDD, 0x4E, 0x02, 0xDD, 0x46, 0x03, 0x09,
    0xFD, 0xE9, 0xE1, 0xC1, 0x30, 0x07, 0x79, 0xDD, 0xB6, 0x01, 0xDD, 0x77,
    0x01, 0xCB, 0x21, 0x05, 0x18, 0xD2, 0x18, 0xFE, 0xE5, 0x26, 0x00, 0x6B,
    0x44, 0x4D, 0x29, 0x29, 0x09, 0x29, 0x29, 0x29, 0x4A, 0x09, 0x01, 0x28,
    0x30, 0x09, 0xE3, 0x4E, 0x23, 0x46, 0x23, 0x78, 0xB7, 0x28, 0x31, 0x83,
    0x38, 0x31, 0xFE, 0x19, 0x30, 0x2D, 0x79, 0xB7, 0x28, 0x26, 0x82, 0x38,
    0x26, 0xFE, 0x29, 0x30, 0x22, 0xEB, 0xE1, 0xC5, 0xE5, 0x41, 0x1A, 0x13,
    0xB7, 0x28, 0x07, 0x77, 0xCB, 0xD4, 0x1A, 0x77, 0xCB, 0x94, 0x13, 0x23,
    0x10, 0xF0, 0xE1, 0x01, 0x28, 0x00, 0x09, 0xC1, 0x10, 0xE5, 0xB7, 0xC9,
    0xE1, 0xB7, 0xC9, 0xE1, 0x37, 0xC9,
];

/// Position de `aq_draw` dans [`EXAMPLE_CODE`] ; la routine seule
/// ([`SPRITE`]) en occupe la fin.
pub const DRAW_OFFSET: usize = 0x74;

/// Taille de la routine [`SPRITE`] seule.
pub const SPRITE_LEN: usize = EXAMPLE_CODE.len() - DRAW_OFFSET;

/// Position de la boucle finale (`loop: JR loop`) dans [`EXAMPLE_CODE`].
pub const LOOP_OFFSET: u16 = 0x72;

/// Taille de l'en-tête de la table `params` (nombre de positions, octet
/// des refus, décalage de la frame sur 2 octets).
pub const PARAMS_HEADER: usize = 4;

/// Position, dans le binaire de l'exemple, de l'octet où le programme note
/// les positions refusées (bit `k` : position `k`).
pub const REFUSED_OFFSET: usize = EXAMPLE_CODE.len() + 1;

/// Paramètres du programme d'exemple.
#[derive(Debug, Clone, Copy)]
pub struct Example<'a> {
    /// Fichier de la frame inclus (`incbin`).
    pub frame: &'a str,
    /// Positions (colonne 0 à 39, rangée 0 à 23) de la frame ; 8 au plus.
    pub positions: &'a [(u8, u8)],
}

/// Table `params` : nombre de positions, octet des refus (0), décalage de
/// la frame depuis `params` (poids faible d'abord), positions.
pub fn example_params(e: &Example<'_>) -> Vec<u8> {
    let offset = (PARAMS_HEADER + 2 * e.positions.len()) as u16;
    let mut out = vec![e.positions.len() as u8, 0];
    out.extend(offset.to_le_bytes());
    for &(c, r) in e.positions {
        out.extend([c, r]);
    }
    out
}

/// Octets chargés après les lignes de lancement : [`EXAMPLE_CODE`], table
/// [`example_params`], frame `.aqf`.
pub fn example_binary(e: &Example<'_>, frame: &[u8]) -> Vec<u8> {
    let mut out = EXAMPLE_CODE.to_vec();
    out.extend(example_params(e));
    out.extend_from_slice(frame);
    out
}

/// Positions refusées attendues (octet `params + 1` après l'exécution) pour
/// une frame de `w` × `h` cellules.
pub fn expected_refusals(positions: &[(u8, u8)], w: u32, h: u32) -> u8 {
    positions
        .iter()
        .enumerate()
        .filter(|&(_, &(c, r))| {
            h > 0 && (u32::from(r) + h > 24 || (w > 0 && u32::from(c) + w > 40))
        })
        .fold(0u8, |acc, (k, _)| acc | (1 << k))
}

/// Source sjasmplus du programme d'exemple : `sjasmplus --raw=exemple.bin
/// exemple.asm` produit exactement les octets de [`example_binary`].
/// `org` = adresse de chargement avec la ROM S2 (pour la lecture seulement :
/// le code est relogeable).
pub fn example_source(e: &Example<'_>, org: u16, name: &str) -> String {
    use std::fmt::Write as _;
    let mut pos = String::new();
    for &(c, r) in e.positions {
        // Écriture dans une String : ne peut pas échouer.
        let _ = writeln!(pos, "        db {c},{r}");
    }
    format!(
        r#"; Programme Aquarius d'exemple généré par l'éditeur de sprites rétro.
; CPU Z80 ; assemblage : sjasmplus --raw=exemple.bin exemple.asm
; Code relogeable chargé après les lignes BASIC de lancement : exemple.caq, CLOAD"{name}" puis RUN.
; Adresse avec la ROM S2 : ${org:04X} (TXTTAB = $3901) ; 7 octets plus bas avec la ROM S1, 72 plus haut sur l'Aquarius II (TXTTAB = $3949).
        org ${org:04X}
{driver}{draw}params:
        db {n}                   ; nombre de positions
        db 0                    ; positions refusées (bit k : position k), écrit par le programme
        dw frame-params         ; décalage de la frame
{pos}frame:
        incbin "{frame}"
"#,
        driver = DRIVER,
        draw = SPRITE,
        n = e.positions.len(),
        frame = e.frame,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_constants() {
        assert_eq!(EXAMPLE_CODE.len(), 0xC6);
        assert_eq!(SPRITE_LEN, 82);
        // aq_draw commence par PUSH HL ; la boucle finale est JR $.
        assert_eq!(EXAMPLE_CODE[DRAW_OFFSET], 0xE5);
        assert_eq!(
            &EXAMPLE_CODE[LOOP_OFFSET as usize..LOOP_OFFSET as usize + 2],
            &[0x18, 0xFE]
        );
        // Décalages relatifs codés dans start : aq_draw − start, params − start.
        assert_eq!(EXAMPLE_CODE[5], DRAW_OFFSET as u8);
        assert_eq!(EXAMPLE_CODE[13], EXAMPLE_CODE.len() as u8);
        // Aucune suite de 10 octets nuls (CLOAD s'y arrêterait).
        assert!(!EXAMPLE_CODE.windows(10).any(|w| w.iter().all(|&b| b == 0)));
    }

    #[test]
    fn params_and_refusals() {
        let e = Example {
            frame: "f.aqf",
            positions: &[(0, 0), (39, 0), (0, 23)],
        };
        assert_eq!(example_params(&e), vec![3, 0, 10, 0, 0, 0, 39, 0, 0, 23]);
        assert_eq!(expected_refusals(e.positions, 2, 2), 0b110);
        assert_eq!(expected_refusals(e.positions, 1, 1), 0);
        let s = example_source(&e, 0x3937, "SPRITE");
        assert!(s.contains("org $3937") && s.contains("incbin \"f.aqf\""));
    }
}
