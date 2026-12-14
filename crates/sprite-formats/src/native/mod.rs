//! Encodeurs/décodeurs natifs (niveau C).
//!
//! Chaque sous-module documente précisément l'**ordre des bits et des
//! octets**, la disposition mémoire et la référence matérielle. Chaque
//! encodeur est confronté à des vecteurs de référence calculés à la main à
//! partir de la documentation ; les encodages non triviaux ont en plus un
//! décodeur inverse testé en aller-retour (Spectrum, C64, MSX1, MSX2, CPC Plus,
//! Amiga OCS et AGA en sprites et en bitplans, Atari ST, Next, SAM MODE 4,
//! Alice (`alice::Screen`, modèle de l'EF9345), PC VGA, PC CGA (160×100 et 320×200), PC EGA (modes 0Dh et 10h), Tandy 1000 (Video II 640×200), Commodore Plus/4 (modèle d'écran du TED,
//! `plus4::Screen`), Graphic II du TMS9918A/9928A (`tms_graphic2::Screen`), MSX2 en mode bitmap, Enterprise (mode PIXEL), DAI, Camputers Lynx (`lynx::decode_frame` et
//! `lynx::Screen`, cassette `lynx_tap`), octet CPC ; Thomson et Oric sont vérifiés par un modèle de l'écran
//! dans `sprite-verify`). Les octets YJK du MSX2+ se relisent avec
//! `sprite_hardware::yjk::decode` (test `known_groups`).
//! L'export PC (copie directe des composantes), l'Archimedes, le Falcon
//! (8 plans et couleur vraie) et les MODE 1 à 3 du SAM n'ont que des vecteurs
//! dans ce crate ; leurs exports sont vérifiés en émulateur par
//! `sprite-verify`.

pub mod adam_dsk;
pub mod adf;
pub mod alice;
pub mod amiga;
pub mod amiga_planar;
pub mod apple2;
pub mod apple2gs;
pub mod aquarius;
pub mod archimedes;
pub mod atari;
pub mod atari8;
pub mod c64;
pub mod c64_prg;
pub mod cga;
pub mod cpc;
pub mod cpc_dsk;
pub mod cpcplus;
pub mod dai;
pub mod dragon;
pub mod ef9345;
pub mod ega;
pub mod electron;
pub mod enterprise;
pub mod exl100;
pub mod fat12;
pub mod hector;
pub mod hector_for;
pub mod lynx;
pub mod lynx_tap;
pub mod msx1;
pub mod msx2;
pub mod msx2_bitmap;
pub mod msx2plus;
pub mod msx_dsk;
pub mod next;
pub mod oric;
pub mod oric_tap;
pub mod pc;
pub mod plus4;
pub mod plus4_prg;
pub mod ql;
pub mod rp6502;
pub mod sam;
pub mod sam_basic;
pub mod spectrum;
pub mod tandy;
pub mod thomson;
pub mod tms_graphic2;
pub mod vg5000;
pub mod vga;
pub mod zx_tap;

use sprite_core::{Frame, Project, Sprite, SpriteRef};

/// Frame d'une portée d'export, avec sa provenance.
pub struct ScopedFrame<'a> {
    /// Sprite.
    pub sprite_ref: SpriteRef,
    /// Sprite.
    pub sprite: &'a Sprite,
    /// Index d'animation.
    pub anim: usize,
    /// Index de frame.
    pub frame_index: usize,
    /// Frame.
    pub frame: &'a Frame,
}

impl ScopedFrame<'_> {
    /// Libellé `sprite/animation/frame`.
    pub fn label(&self) -> String {
        format!(
            "{}/{}/{}",
            self.sprite.name,
            self.sprite
                .animations
                .get(self.anim)
                .map_or("?", |a| a.name.as_str()),
            self.frame_index
        )
    }
}

/// Toutes les frames des sprites sélectionnés, dans l'ordre planche →
/// sprite → animation → frame.
pub fn scoped_frames<'a>(project: &'a Project, sprites: &[SpriteRef]) -> Vec<ScopedFrame<'a>> {
    let mut out = Vec::new();
    for &sref in sprites {
        let Ok(sprite) = project.sprite(sref) else {
            continue;
        };
        for (ai, anim) in sprite.animations.iter().enumerate() {
            for (fi, frame) in anim.frames.iter().enumerate() {
                out.push(ScopedFrame {
                    sprite_ref: sref,
                    sprite,
                    anim: ai,
                    frame_index: fi,
                    frame,
                });
            }
        }
    }
    out
}

/// Nom de fichier sûr (ASCII alphanumérique, `-`, `_`).
pub fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => c,
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'ç' => 'c',
            'ô' => 'o',
            'î' | 'ï' => 'i',
            'ù' | 'û' => 'u',
            _ => '_',
        })
        .collect();
    if s.is_empty() { "sprite".into() } else { s }
}

/// Vidage hexadécimal court (pour les manifestes et la documentation).
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
