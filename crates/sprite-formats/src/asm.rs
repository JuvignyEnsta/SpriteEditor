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

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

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
