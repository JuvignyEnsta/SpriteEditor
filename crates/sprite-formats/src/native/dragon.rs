//! Dragon 32 et Dragon 64 : sprites logiciels masqués sur les écrans
//! graphiques du VDG MC6847 (machine `dragon`), et cassettes `.cas` du
//! BASIC (`CLOADM`).
//!
//! Références : `[dragon]` dans `docs/hardware/verification.md` (fiche du
//! MC6847 ; *Dragon 32 Information for Machine Code Users*, Dragon Data,
//! 1983 ; MAME 0.264 `mc6847.cpp`, `6883sam.cpp`, `coco12_m.cpp`,
//! `dragon.cpp`, `coco_cas.cpp`).
//!
//! ## Format `dragon-bitmap` (`.dgb`), une frame
//!
//! Écran de 16 ou 32 octets par ligne (voir
//! [`sprite_hardware::profiles::dragon::Graphics`]), pixel de gauche dans
//! les bits de **poids fort** : 4 couleurs, 4 pixels de 2 bits par octet
//! (pixel `x` dans les bits `7 − 2·(x mod 4)` et `6 − 2·(x mod 4)`) ;
//! 2 couleurs, 8 pixels de 1 bit (bit `7 − x mod 8`). Un sprite placé en `x`
//! commence au pixel `s = x mod P` de son premier octet (`P` = pixels par
//! octet) : chaque frame porte ses **`P` décalages précalculés**.
//!
//! 1. **en-tête de `2 + 3P` octets** : hauteur `h` (1 à 192), `P` (4 ou 8),
//!    puis pour `s` = 0 à `P − 1` : largeur en octets `L_s = ⌈(w + s) / P⌉`
//!    et position du bloc depuis le début de la frame sur 2 octets, **poids
//!    fort d'abord** (ordre du 6809) ;
//! 2. **`P` blocs** : pour chaque ligne, `L_s` octets de **masque** puis
//!    `L_s` octets de **données**. Masque : bits à 1 = pixel transparent ou
//!    hors du sprite (écran conservé), à 0 = pixel du sprite ; données :
//!    valeur du pixel, 0 sous un pixel transparent. Affichage :
//!    `écran = (écran AND masque) OR données`.
//!
//! Les données du bloc `s = 0` sont les octets à copier tels quels dans la
//! mémoire de l'écran quand `x` est multiple de `P` (sprite opaque).
//! Taille : `2 + 3P + 2h·ΣL_s` octets, au plus 65 535. Aucune couleur n'est
//! écrite : le jeu de couleurs est celui du bit `CSS`, commun à l'écran.
//!
//! ## Cassette `.cas` (`CLOADM`)
//!
//! Suite d'octets telle que la lisent les routines de la ROM (format repris
//! par MAME, `coco_cas.cpp`) : amorce de 128 × `$55`, bloc d'en-tête, amorce
//! de 128 × `$55`, blocs de données, bloc de fin. Bloc : `$55 $3C`, type
//! (`$00` en-tête, `$01` données, `$FF` fin), longueur (0 à 255), octets,
//! somme de contrôle (type + longueur + octets, modulo 256), `$55`. En-tête
//! de 15 octets : nom (8 caractères complétés d'espaces), type de fichier
//! (`$02` = code machine), `$00` (binaire), `$00` (sans pause), adresse
//! d'exécution puis adresse de chargement (poids fort d'abord).
//! [`cas_file`] l'écrit, [`read_cas`] le relit. Un programme BASIC tokenisé
//! (`CLOAD`) porte le type `$00` et des adresses nulles ([`cas_basic`],
//! export `dragon-basic`).

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::profiles::dragon::Graphics;
use sprite_i18n::tr;

/// Valeur d'un pixel opaque, `None` s'il est transparent.
fn value_at(frame: &Frame, t: Transparency, p: Point) -> Option<u32> {
    if !frame.is_opaque(p, t) {
        return None;
    }
    frame.pixels.get(p)
}

fn corrupt() -> FormatError {
    FormatError::Corrupt(tr!("frame Dragon tronquée ou incohérente"))
}

/// Largeur en octets du bloc du décalage `shift` d'une frame large de
/// `width` pixels.
pub fn block_width(g: Graphics, width: u32, shift: u32) -> u32 {
    (width + shift).div_ceil(g.ppb)
}

/// Octets de l'en-tête d'une frame (`2 + 3P`).
pub fn header_len(g: Graphics) -> usize {
    2 + 3 * g.ppb as usize
}

/// Taille d'une frame encodée de taille `size`.
pub fn encoded_len(g: Graphics, size: Size) -> usize {
    header_len(g)
        + (0..g.ppb)
            .map(|s| 2 * (size.height * block_width(g, size.width, s)) as usize)
            .sum::<usize>()
}

/// Bit de poids faible du pixel `pos` dans son octet.
fn shift_of(g: Graphics, pos: u32) -> u32 {
    g.bpp() * (g.ppb - 1 - pos % g.ppb)
}

/// Encode une frame au format `dragon-bitmap` pour l'écran `g`.
///
/// # Erreurs
/// Valeur de pixel hors des couleurs du mode, taille nulle ou plus grande
/// que l'écran, frame encodée de plus de 65 535 octets.
pub fn encode_frame(
    ctx: &ColorContext,
    frame: &Frame,
    g: Graphics,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let t = ctx.mode.transparency;
    let max = (1u32 << g.bpp()) - 1;
    if let Some(p) = size.rect().points().find(|&p| {
        frame.is_opaque(p, t)
            && frame
                .pixels
                .get(p)
                .is_none_or(|v| v > max || v as usize >= ctx.codes.len())
    }) {
        return Err(FormatError::Unsupported(tr!(
            "pixel ({}, {}) : valeur hors des {} couleurs du mode",
            p.x,
            p.y,
            max + 1
        )));
    }
    if size.height == 0 || size.height > g.lines || size.width == 0 || size.width > g.width {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : l'écran fait {}×{} pixels",
            size.width,
            size.height,
            g.width,
            g.lines
        )));
    }
    let len = encoded_len(g, size);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : {len} octets avec ses {} décalages, plus que les 65 535 adressables par le 6809",
            size.width,
            size.height,
            g.ppb
        )));
    }
    let pixel_mask = (1u8 << g.bpp()) - 1;
    let mut out = vec![0u8; header_len(g)];
    out[0] = size.height as u8;
    out[1] = g.ppb as u8;
    for s in 0..g.ppb {
        let lw = block_width(g, size.width, s) as usize;
        let offset = out.len() as u16;
        let h = 2 + 3 * s as usize;
        out[h] = lw as u8;
        out[h + 1..h + 3].copy_from_slice(&offset.to_be_bytes());
        for y in 0..size.height as i32 {
            let mut mask = vec![0xFFu8; lw];
            let mut data = vec![0u8; lw];
            for x in 0..size.width as i32 {
                let Some(v) = value_at(frame, t, Point::new(x, y)) else {
                    continue;
                };
                let pos = x as u32 + s;
                let (byte, shift) = ((pos / g.ppb) as usize, shift_of(g, pos));
                mask[byte] &= !(pixel_mask << shift);
                data[byte] |= (v as u8 & pixel_mask) << shift;
            }
            out.extend(mask);
            out.extend(data);
        }
    }
    Ok(out)
}

/// En-tête relu d'une frame `dragon-bitmap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameHeader {
    /// Hauteur `h` en lignes.
    pub height: u32,
    /// Pixels par octet `P` (4 ou 8) : nombre de blocs.
    pub ppb: u32,
    /// Pour chaque décalage `s` de 0 à `P − 1` : (largeur `L` du bloc en
    /// octets, position du bloc dans la frame en octets).
    pub blocks: Vec<(u32, usize)>,
}

/// Relit l'en-tête d'une frame `dragon-bitmap` (hauteur, pixels par octet,
/// largeur et position de chaque bloc pré-décalé).
///
/// # Erreurs
/// Données tronquées, `P` autre que 4 ou 8, bloc hors des données.
pub fn decode_header(bytes: &[u8]) -> Result<FrameHeader, FormatError> {
    let h = u32::from(*bytes.first().ok_or_else(corrupt)?);
    let p = u32::from(*bytes.get(1).ok_or_else(corrupt)?);
    if p != 4 && p != 8 {
        return Err(corrupt());
    }
    let mut blocks = Vec::with_capacity(p as usize);
    for s in 0..p as usize {
        let e = bytes.get(2 + 3 * s..5 + 3 * s).ok_or_else(corrupt)?;
        let (lw, off) = (
            u32::from(e[0]),
            usize::from(u16::from_be_bytes([e[1], e[2]])),
        );
        if off + 2 * (lw * h) as usize > bytes.len() {
            return Err(corrupt());
        }
        blocks.push((lw, off));
    }
    Ok(FrameHeader {
        height: h,
        ppb: p,
        blocks,
    })
}

/// Modèle de la mémoire d'un écran graphique, pour vérifier l'encodeur et
/// calculer l'image attendue dans `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Géométrie.
    pub graphics: Graphics,
    /// Octets de l'écran, ligne par ligne.
    pub bytes: Vec<u8>,
}

impl Screen {
    /// Écran rempli : l'octet `i` vaut `pattern[(i / octets par ligne +
    /// i) mod 2]` (motif qui alterne d'un octet et d'une ligne à l'autre),
    /// comme le remplissage du programme d'exemple.
    pub fn filled(graphics: Graphics, pattern: [u8; 2]) -> Self {
        let bpl = graphics.bytes_per_line();
        let bytes = (0..graphics.screen_bytes())
            .map(|i| pattern[((i / bpl + i) % 2) as usize])
            .collect();
        Self { graphics, bytes }
    }

    /// Applique une frame encodée à la position `(x, y)` en pixels, comme la
    /// routine `dragon_draw` : rien n'est dessiné (résultat `false`) si la
    /// frame dépasse la ligne (`x / P + L_s >` octets par ligne) ou l'écran
    /// (`y + h >` lignes).
    ///
    /// # Erreurs
    /// Données tronquées ou en-tête incohérent, `P` différent de celui de
    /// l'écran.
    pub fn draw(&mut self, bytes: &[u8], x: u32, y: u32) -> Result<bool, FormatError> {
        let g = self.graphics;
        let FrameHeader {
            height: h,
            ppb: p,
            blocks,
        } = decode_header(bytes)?;
        if p != g.ppb {
            return Err(corrupt());
        }
        if h == 0 {
            return Ok(true);
        }
        let (lw, offset) = blocks[(x % p) as usize];
        let bpl = g.bytes_per_line();
        if y + h > g.lines || x / p + lw > bpl {
            return Ok(false);
        }
        for row in 0..h {
            for k in 0..lw {
                let m = bytes[offset + (2 * row * lw + k) as usize];
                let d = bytes[offset + (2 * row * lw + lw + k) as usize];
                let at = ((y + row) * bpl + x / p + k) as usize;
                self.bytes[at] = (self.bytes[at] & m) | d;
            }
        }
        Ok(true)
    }

    /// Valeur du pixel `(x, y)` (valeur 0 à 3 ou 0 à 1).
    pub fn value(&self, x: u32, y: u32) -> u8 {
        let g = self.graphics;
        let byte = self.bytes[(y * g.bytes_per_line() + x / g.ppb) as usize];
        (byte >> shift_of(g, x)) & ((1 << g.bpp()) - 1)
    }
}

/// Adresse de l'écran des programmes d'exemple : `$0C00` (registre `F` du
/// SAM = 6), au-dessus de la zone de travail de DragonDOS (`$0600`–`$0BFF`)
/// et dans les pages graphiques du BASIC (`PCLEAR 4`).
pub const SCREEN: u16 = 0x0C00;

/// Organisation mémoire des programmes d'exemple (option `memoire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// 32 Ko (Dragon 32, ou Dragon 64 dans son mode 32K) : programme chargé
    /// en [`Memory::ORG`], fin au plus en [`Memory::end`].
    K32,
    /// Dragon 64 en mode 64K (BASIC du mode 64K lancé par `EXEC 48000`) :
    /// même adresse de chargement, fin plus haute.
    K64,
}

impl Memory {
    /// Adresse de chargement du programme d'exemple (code puis données).
    pub const ORG: u16 = 0x2600;

    /// Option `memoire` : `32` ou `64`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "32" => Some(Self::K32),
            "64" => Some(Self::K64),
            _ => None,
        }
    }

    /// Fin (exclue) de la zone du programme : environ 1 Ko sous la pile du
    /// BASIC relevée dans MAME 0.264 avec DragonDOS (`S` = `$7F2A` ; `$BF1C`
    /// sur le Dragon 64 après `EXEC 48000`, voir `[dragon]`), pour laisser
    /// la pile de `CLOADM` intacte pendant le chargement.
    pub fn end(self) -> u16 {
        match self {
            Self::K32 => 0x7B00,
            Self::K64 => 0xBB00,
        }
    }

    /// Taille en Ko (32 ou 64).
    pub fn kib(self) -> u32 {
        match self {
            Self::K32 => 32,
            Self::K64 => 64,
        }
    }
}

/// Fichier d'une cassette `.cas` relu par [`read_cas`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CasFile {
    /// Nom (sans les espaces de fin).
    pub name: String,
    /// Type de fichier (2 = code machine).
    pub file_type: u8,
    /// Adresse de chargement.
    pub load: u16,
    /// Adresse d'exécution.
    pub exec: u16,
    /// Octets chargés.
    pub data: Vec<u8>,
}

/// Leader : 128 octets `$55`.
const LEADER: usize = 128;

fn push_block(out: &mut Vec<u8>, kind: u8, data: &[u8]) {
    let sum = data
        .iter()
        .fold(kind.wrapping_add(data.len() as u8), |a, &b| {
            a.wrapping_add(b)
        });
    out.extend([0x55, 0x3C, kind, data.len() as u8]);
    out.extend_from_slice(data);
    out.extend([sum, 0x55]);
}

/// Cassette `.cas` d'un fichier de code machine `name` (8 caractères au
/// plus, majuscules recommandées) chargé en `load`, lancé en `exec` (voir le
/// module).
///
/// ```
/// use sprite_formats::native::dragon::{cas_file, read_cas};
/// let cas = cas_file("DEMO", 0x2600, 0x2602, &[0x12, 0x20, 0xFE]).unwrap();
/// let f = read_cas(&cas).unwrap();
/// assert_eq!((f.name.as_str(), f.load, f.exec, f.file_type), ("DEMO", 0x2600, 0x2602, 2));
/// assert_eq!(f.data, vec![0x12, 0x20, 0xFE]);
/// ```
///
/// # Erreurs
/// Nom vide, de plus de 8 caractères ou non ASCII ; données de plus de
/// 65 535 octets.
pub fn cas_file(name: &str, load: u16, exec: u16, data: &[u8]) -> Result<Vec<u8>, FormatError> {
    cas_with_type(name, 2, load, exec, data)
}

/// Cassette `.cas` d'un programme BASIC tokenisé (`CLOAD"NOM"`) : en-tête
/// de type 0 (programme BASIC), drapeau ASCII 0 (tokenisé), sans pause,
/// adresses d'exécution et de chargement nulles, comme l'en-tête que
/// `CSAVE` construit en `$01DA` (relevé dans MAME 0.264, voir
/// `[dragon-basic]` dans `docs/hardware/verification.md`) ; `program` =
/// octets de `TXTTAB` à `VARTAB` − 1 (lignes, puis les deux octets nuls de
/// fin).
///
/// ```
/// use sprite_formats::native::dragon::{cas_basic, read_cas};
/// let f = read_cas(&cas_basic("PROG", &[0x1E, 0x09, 0, 10, 0x82, 0x20, 0x41, 0, 0, 0]).unwrap()).unwrap();
/// assert_eq!((f.name.as_str(), f.file_type, f.load, f.exec), ("PROG", 0, 0, 0));
/// assert_eq!(f.data.len(), 10);
/// ```
///
/// # Erreurs
/// Comme [`cas_file`].
pub fn cas_basic(name: &str, program: &[u8]) -> Result<Vec<u8>, FormatError> {
    cas_with_type(name, 0, 0, 0, program)
}

/// En-tête de type `file_type` (0 programme BASIC, 2 code machine), puis
/// les données en blocs de 255 octets et le bloc de fin.
pub(crate) fn cas_with_type(
    name: &str,
    file_type: u8,
    load: u16,
    exec: u16,
    data: &[u8],
) -> Result<Vec<u8>, FormatError> {
    if name.is_empty() || name.len() > 8 || !name.is_ascii() {
        return Err(FormatError::Unsupported(tr!(
            "nom de cassette « {name} » : 1 à 8 caractères ASCII"
        )));
    }
    if data.len() > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "programme de {} octets : plus que les 65 535 adressables par le 6809",
            data.len()
        )));
    }
    let mut header = [b' '; 15];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[8] = file_type;
    header[9] = 0;
    header[10] = 0;
    header[11..13].copy_from_slice(&exec.to_be_bytes());
    header[13..15].copy_from_slice(&load.to_be_bytes());
    let mut out = vec![0x55; LEADER];
    push_block(&mut out, 0x00, &header);
    out.extend([0x55; LEADER]);
    for chunk in data.chunks(255) {
        push_block(&mut out, 0x01, chunk);
    }
    push_block(&mut out, 0xFF, &[]);
    Ok(out)
}

/// Relit une cassette `.cas` d'un seul fichier : en-tête, blocs de données
/// jusqu'au bloc de fin ; sommes de contrôle vérifiées.
///
/// # Erreurs
/// Synchronisation `$55 $3C` absente, bloc tronqué, somme fausse, premier
/// bloc autre qu'un en-tête, bloc de fin absent.
pub fn read_cas(bytes: &[u8]) -> Result<CasFile, FormatError> {
    let bad = |what: &str| FormatError::Corrupt(tr!("cassette Dragon : {what}"));
    let mut i = 0;
    let mut blocks: Vec<(u8, Vec<u8>)> = Vec::new();
    loop {
        while bytes.get(i) == Some(&0x55) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] != 0x3C {
            return Err(bad(&tr!("synchronisation absente à l'octet {i}")));
        }
        let kind = *bytes.get(i + 1).ok_or_else(|| bad(&tr!("bloc tronqué")))?;
        let len = usize::from(*bytes.get(i + 2).ok_or_else(|| bad(&tr!("bloc tronqué")))?);
        let data = bytes
            .get(i + 3..i + 3 + len)
            .ok_or_else(|| bad(&tr!("bloc tronqué")))?;
        let sum = *bytes
            .get(i + 3 + len)
            .ok_or_else(|| bad(&tr!("bloc tronqué")))?;
        let want = data
            .iter()
            .fold(kind.wrapping_add(len as u8), |a, &b| a.wrapping_add(b));
        if sum != want {
            return Err(bad(&tr!("somme de contrôle fausse à l'octet {i}")));
        }
        blocks.push((kind, data.to_vec()));
        i += 4 + len;
        if kind == 0xFF {
            break;
        }
    }
    let mut it = blocks.into_iter();
    let (kind, header) = it.next().ok_or_else(|| bad(&tr!("aucun bloc")))?;
    if kind != 0 || header.len() != 15 {
        return Err(bad(&tr!("premier bloc autre qu'un en-tête")));
    }
    let mut data = Vec::new();
    let mut ended = false;
    for (kind, d) in it {
        match kind {
            0x01 => data.extend(d),
            0xFF => ended = true,
            _ => return Err(bad(&tr!("bloc de type {kind}"))),
        }
    }
    if !ended {
        return Err(bad(&tr!("bloc de fin absent")));
    }
    Ok(CasFile {
        name: String::from_utf8_lossy(&header[..8]).trim_end().to_owned(),
        file_type: header[8],
        exec: u16::from_be_bytes([header[11], header[12]]),
        load: u16::from_be_bytes([header[13], header[14]]),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Project, SpriteRef};
    use sprite_hardware::model::default_palette;
    use sprite_hardware::profiles::dragon::graphics_of;
    use sprite_hardware::{find_mode, validate::validate_project};

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn project(mode_id: &str, size: Size) -> Project {
        let (_, mode) = find_mode("dragon", mode_id).unwrap();
        Project::new("t", "dragon", mode_id, default_palette(mode), size, 0).unwrap()
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("dragon", &p.mode).unwrap();
        ColorContext::for_sprite(mode, p, &p.sheets[0].sprites[0])
    }

    fn paint(p: &mut Project, f: impl Fn(i32, i32) -> Option<u32>) {
        let size = p.sheets[0].sprites[0].size;
        let fm = p.frame_mut(fr()).unwrap();
        for pt in size.rect().points() {
            fm.paint(
                pt,
                f(pt.x, pt.y).map_or(Ink::Erase, Ink::Color),
                Transparency::Mask,
            );
        }
    }

    /// 3×2 en PMODE 3 : ligne 0 = 1, 2, 3 ; ligne 1 = 0, transparent, 3.
    #[test]
    fn four_colour_reference_vector() {
        let mut p = project("sw-pmode3-css0", Size::new(3, 2));
        paint(&mut p, |x, y| match (x, y) {
            (1, 1) => None,
            (0, 1) => Some(0),
            (_, 1) => Some(3),
            _ => Some(x as u32 + 1),
        });
        assert!(!validate_project(&p).has_errors());
        let g = graphics_of("sw-pmode3-css0").unwrap();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap(), g).unwrap();
        #[rustfmt::skip]
        let want = vec![
            // En-tête : h = 2, P = 4 ; (L, position poids fort d'abord).
            2, 4, 1, 0, 14, 1, 0, 18, 2, 0, 22, 2, 0, 30,
            // s = 0 : masque puis données, ligne 0 puis ligne 1.
            0x03, 0b01_10_11_00, 0x33, 0b00_00_11_00,
            // s = 1.
            0xC0, 0b00_01_10_11, 0xCC, 0b00_00_00_11,
            // s = 2 : le troisième pixel passe dans l'octet suivant.
            0xF0, 0x3F, 0b0000_0110, 0b11_00_00_00,
            0xF3, 0x3F, 0b0000_0000, 0b11_00_00_00,
            // s = 3.
            0xFC, 0x0F, 0b0000_0001, 0b10_11_00_00,
            0xFC, 0xCF, 0b0000_0000, 0b00_11_00_00,
        ];
        assert_eq!(bytes, want);
        assert_eq!(bytes.len(), encoded_len(g, Size::new(3, 2)));
        let head = decode_header(&bytes).unwrap();
        assert_eq!((head.height, head.ppb, head.blocks[3]), (2, 4, (2, 30)));
    }

    #[test]
    fn two_colour_reference_vector() {
        let mut p = project("sw-pmode4-css1", Size::new(3, 1));
        paint(&mut p, |x, _| match x {
            0 => Some(1),
            1 => None,
            _ => Some(0),
        });
        let g = graphics_of("sw-pmode4-css1").unwrap();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap(), g).unwrap();
        assert_eq!(bytes.len(), 26 + 2 * (6 + 2 * 2));
        assert_eq!(&bytes[..5], &[1, 8, 1, 0, 26]);
        // s = 0 : masque 0101_1111, données 1000_0000.
        assert_eq!(&bytes[26..28], &[0b0101_1111, 0b1000_0000]);
        // s = 7 : pixel 0 en bit 0 du premier octet, pixel 2 en bit 6 du second.
        let off = usize::from(u16::from_be_bytes([bytes[24], bytes[25]]));
        assert_eq!(bytes[23], 2);
        assert_eq!(&bytes[off..off + 4], &[0xFE, 0xBF, 0x01, 0x00]);
    }

    #[test]
    fn decoding_through_the_screen_model_gives_the_sprite_back() {
        for mode in [
            "sw-pmode0-css0",
            "sw-pmode1-css1",
            "sw-pmode2-css0",
            "sw-pmode3-css1",
            "sw-pmode4-css0",
        ] {
            let g = graphics_of(mode).unwrap();
            let size = Size::new(13, 9);
            let mut p = project(mode, size);
            let colours = 1 << g.bpp();
            paint(&mut p, |x, y| {
                ((x * 3 + y * 5) % 7 != 0).then_some(((x + 2 * y) % colours) as u32)
            });
            let frame = p.frame(fr()).unwrap().clone();
            let bytes = encode_frame(&ctx(&p), &frame, g).unwrap();
            for x in [0u32, 1, 2, 3, 5, 6, 7, 101, g.width - 13] {
                let mut screen = Screen::filled(g, [0x1B, 0xE4]);
                let before = screen.clone();
                assert!(screen.draw(&bytes, x, 7).unwrap());
                for sy in 0..g.lines {
                    for sx in 0..g.width {
                        let inside = (x..x + 13).contains(&sx) && (7..16).contains(&sy);
                        let pt = Point::new(sx as i32 - x as i32, sy as i32 - 7);
                        let got = u32::from(screen.value(sx, sy));
                        if inside && frame.is_opaque(pt, Transparency::Mask) {
                            assert_eq!(got, frame.pixels.get(pt).unwrap(), "{mode} {x} {pt:?}");
                        } else {
                            assert_eq!(got, u32::from(before.value(sx, sy)), "{mode} ({sx}, {sy})");
                        }
                    }
                }
            }
            // Positions refusées : rien n'est écrit.
            let mut screen = Screen::filled(g, [0x55, 0xAA]);
            let before = screen.clone();
            assert!(!screen.draw(&bytes, g.width - 12, 0).unwrap());
            assert!(!screen.draw(&bytes, 0, g.lines - 8).unwrap());
            assert_eq!(screen, before);
            assert!(screen.draw(&bytes, g.width - 13, g.lines - 9).unwrap());
        }
    }

    #[test]
    fn refuses_bad_values_sizes_and_data() {
        let p = project("sw-pmode4-css0", Size::new(4, 4));
        let g = graphics_of("sw-pmode4-css0").unwrap();
        let mut f = p.frame(fr()).unwrap().clone();
        f.pixels.set(Point::new(0, 0), 2);
        assert!(encode_frame(&ctx(&p), &f, g).is_err());
        let q = project("sw-pmode1-css0", Size::new(4, 4));
        let g1 = graphics_of("sw-pmode1-css0").unwrap();
        assert!(encode_frame(&ctx(&q), &Frame::new(Size::new(4, 97), 0).unwrap(), g1).is_err());
        assert!(encode_frame(&ctx(&q), &Frame::new(Size::new(129, 4), 0).unwrap(), g1).is_err());
        assert!(encoded_len(g, Size::new(256, 192)) > 65_535);
        assert!(encoded_len(g1, Size::new(128, 96)) < 65_535);
        assert!(decode_header(&[2, 5]).is_err());
        assert!(decode_header(&[2, 4, 1, 0, 14]).is_err());
        // Frame d'un écran à 4 couleurs sur un écran à 2 couleurs.
        let r = project("sw-pmode3-css0", Size::new(4, 4));
        let g3 = graphics_of("sw-pmode3-css0").unwrap();
        let bytes = encode_frame(&ctx(&r), r.frame(fr()).unwrap(), g3).unwrap();
        assert!(Screen::filled(g, [0, 0]).draw(&bytes, 0, 0).is_err());
    }

    #[test]
    fn filled_screen_alternates_bytes_and_lines() {
        let g = graphics_of("sw-pmode0-css0").unwrap();
        let s = Screen::filled(g, [0x0F, 0xF0]);
        assert_eq!(&s.bytes[..2], &[0x0F, 0xF0]);
        assert_eq!(&s.bytes[16..18], &[0xF0, 0x0F]);
        assert_eq!(s.bytes.len(), 1536);
    }

    #[test]
    fn cassette_round_trip_and_errors() {
        let data: Vec<u8> = (0..600u32).map(|i| (i * 7) as u8).collect();
        let cas = cas_file("EXEMPLE", 0x2600, 0x2700, &data).unwrap();
        // Amorce, en-tête (15 octets), amorce, 3 blocs de données, fin.
        assert_eq!(cas.len(), 128 + 21 + 128 + (255 + 6) * 2 + (90 + 6) + 6);
        assert_eq!(&cas[128..132], &[0x55, 0x3C, 0x00, 0x0F]);
        assert_eq!(&cas[132..147], b"EXEMPLE \x02\x00\x00\x27\x00\x26\x00");
        assert_eq!(&cas[cas.len() - 6..], &[0x55, 0x3C, 0xFF, 0x00, 0xFF, 0x55]);
        let f = read_cas(&cas).unwrap();
        assert_eq!((f.load, f.exec, f.data.len()), (0x2600, 0x2700, 600));
        assert_eq!(f.data, data);
        let mut bad = cas.clone();
        bad[300] ^= 1;
        assert!(read_cas(&bad).is_err());
        assert!(read_cas(&cas[..cas.len() - 6]).is_err());
        assert!(cas_file("TROPLONGNOM", 0, 0, &[]).is_err());
        assert!(cas_file("", 0, 0, &[]).is_err());
    }

    #[test]
    fn memory_layouts_leave_the_screen_and_dos_alone() {
        for m in [Memory::K32, Memory::K64] {
            assert!(u32::from(SCREEN) + 6144 <= u32::from(Memory::ORG));
            assert!(Memory::ORG < m.end());
            assert_eq!(SCREEN % 512, 0);
            const { assert!(SCREEN >= 0x0C00) };
        }
        assert!(Memory::K64.end() > Memory::K32.end());
        assert_eq!(Memory::parse("64"), Some(Memory::K64));
        assert_eq!(Memory::parse("16"), None);
    }
}
