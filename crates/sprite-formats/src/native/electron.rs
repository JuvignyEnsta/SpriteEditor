//! Acorn Electron : sprites logiciels masqués sur les écrans graphiques de
//! l'ULA (machine `electron`, modes 0, 1, 2, 4 et 5), et cassettes `.uef`
//! du système de fichiers cassette (`*RUN`).
//!
//! Références : `[electron]` dans `docs/hardware/verification.md` (*The
//! Advanced User Guide for the Acorn Electron*, Adder, 1984, chapitres 11.5
//! « *ROM data format », 13 et 14 ; MAME 0.264 `electron_v.cpp`,
//! `electron_m.cpp`, `uef_cas.cpp`).
//!
//! ## Format `electron-bitmap` (`.elk`), une frame
//!
//! Écran en **cellules de caractère** de 8 lignes (voir
//! [`sprite_hardware::profiles::electron::Graphics`]) : l'octet de la
//! colonne `c` et de la ligne `y` est en `début + (y / 8) × 8·C + 8·c +
//! (y mod 8)`. Pixels entrelacés dans l'octet (2 couleurs : bit `7 − p` ;
//! 4 couleurs : bits `7 − p` et `3 − p` ; 16 couleurs : bits `7 − p`,
//! `5 − p`, `3 − p`, `1 − p`). Un sprite placé en `x` commence au pixel
//! `s = x mod P` de son premier octet (`P` = 8, 4 ou 2 pixels par octet) :
//! chaque frame porte ses **`P` décalages précalculés**.
//!
//! 1. **en-tête de `3 + 3P` octets** : hauteur `h` sur 2 octets (1 à 256,
//!    **poids faible d'abord**, ordre du 6502), `P`, puis pour `s` = 0 à
//!    `P − 1` : largeur en octets `L_s = ⌈(w + s) / P⌉` et position du bloc
//!    depuis le début de la frame sur 2 octets (poids faible d'abord) ;
//! 2. **`P` blocs**, rangés **par colonne d'octets** comme la mémoire de
//!    l'écran : pour chaque colonne `k` de 0 à `L_s − 1`, `h` octets de
//!    **masque** (lignes 0 à `h − 1`) puis `h` octets de **données**.
//!    Masque : bits à 1 = pixel transparent ou hors du sprite (écran
//!    conservé), à 0 = pixel du sprite ; données : couleur logique du
//!    pixel, 0 sous un pixel transparent. Affichage : `écran = (écran AND
//!    masque) OR données`.
//!
//! Quand `y` est multiple de 8, chaque groupe de 8 lignes d'une colonne du
//! bloc `s = 0` se copie tel quel dans une cellule de l'écran. Taille :
//! `3 + 3P + 2h·ΣL_s` octets, au plus 65 535. Aucune couleur n'est écrite
//! dans la frame : les couleurs logiques sont celles des registres de
//! palette de l'ULA, communs à l'écran ([`sprite_hardware::profiles::electron::ula_palette`]).
//!
//! ## Cassette `.uef` (système de fichiers cassette, `*RUN`)
//!
//! Conteneur UEF (« Unified Emulator Format ») tel que le lit MAME 0.264
//! (`uef_cas.cpp`) : en-tête `UEF File!` + `00`, version 0.10 (`0A 00`),
//! puis des morceaux (type sur 2 octets, longueur sur 4, poids faible
//! d'abord) : `&0110` porteuse à 2 400 Hz (nombre de périodes sur 2 octets),
//! `&0100` octets transmis à 1 200 bauds (bit de départ 0, 8 bits de poids
//! faible d'abord, bit d'arrêt 1). Blocs du système de fichiers cassette
//! (guide avancé, 11.5 et `&3B2`–`&3D0`) : `&2A`, nom (1 à 10 caractères)
//! terminé par `&00`, adresse de chargement et adresse d'exécution (4 octets
//! chacune, poids faible d'abord), numéro de bloc (2), longueur (2), drapeau
//! (bit 7 = dernier bloc), 4 octets libres, **CRC de l'en-tête** (du nom
//! aux octets libres), données (256 octets au plus), **CRC des données** ;
//! CRC-16 du polynôme `&1021` à valeur initiale 0, **poids fort d'abord**.
//! [`uef_file`] l'écrit, [`read_uef`] le relit.

use crate::error::FormatError;
use sprite_core::{Frame, Point, Size, Transparency};
use sprite_hardware::ColorContext;
use sprite_hardware::profiles::electron::Graphics;
use sprite_i18n::tr;

/// Valeur d'un pixel opaque, `None` s'il est transparent.
fn value_at(frame: &Frame, t: Transparency, p: Point) -> Option<u32> {
    if !frame.is_opaque(p, t) {
        return None;
    }
    frame.pixels.get(p)
}

fn corrupt() -> FormatError {
    FormatError::Corrupt(tr!("frame Electron tronquée ou incohérente"))
}

/// Hauteur maximale d'une frame (lignes de l'écran).
pub const MAX_HEIGHT: u32 = Graphics::LINES;

/// Largeur en octets du bloc du décalage `shift` d'une frame large de
/// `width` pixels.
pub fn block_width(g: Graphics, width: u32, shift: u32) -> u32 {
    (width + shift).div_ceil(g.ppb)
}

/// Octets de l'en-tête d'une frame (`3 + 3P`).
pub fn header_len(g: Graphics) -> usize {
    3 + 3 * g.ppb as usize
}

/// Taille d'une frame encodée de taille `size`.
pub fn encoded_len(g: Graphics, size: Size) -> usize {
    header_len(g)
        + (0..g.ppb)
            .map(|s| 2 * (size.height * block_width(g, size.width, s)) as usize)
            .sum::<usize>()
}

/// Encode une frame au format `electron-bitmap` pour l'écran `g`.
///
/// # Erreurs
/// Valeur de pixel hors des couleurs du mode ou de la palette, taille nulle
/// ou plus grande que l'écran, frame encodée de plus de 65 535 octets.
pub fn encode_frame(
    ctx: &ColorContext,
    frame: &Frame,
    g: Graphics,
) -> Result<Vec<u8>, FormatError> {
    let size = frame.size();
    let t = ctx.mode.transparency;
    let max = g.colours() - 1;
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
    if size.height == 0 || size.height > MAX_HEIGHT || size.width == 0 || size.width > g.width {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : l'écran fait {}×{} pixels",
            size.width,
            size.height,
            g.width,
            MAX_HEIGHT
        )));
    }
    let len = encoded_len(g, size);
    if len > usize::from(u16::MAX) {
        return Err(FormatError::Unsupported(tr!(
            "frame {}×{} : {len} octets avec ses {} décalages, plus que les 65 535 adressables par le 6502",
            size.width,
            size.height,
            g.ppb
        )));
    }
    let h = size.height as usize;
    let mut out = vec![0u8; header_len(g)];
    out[..2].copy_from_slice(&(size.height as u16).to_le_bytes());
    out[2] = g.ppb as u8;
    for s in 0..g.ppb {
        let lw = block_width(g, size.width, s) as usize;
        let offset = out.len() as u16;
        let e = 3 + 3 * s as usize;
        out[e] = lw as u8;
        out[e + 1..e + 3].copy_from_slice(&offset.to_le_bytes());
        // Colonnes du bloc : masques puis données, ligne par ligne.
        let mut block = vec![0u8; 2 * h * lw];
        for k in 0..lw {
            block[2 * h * k..2 * h * k + h].fill(0xFF);
        }
        for y in 0..size.height as i32 {
            for x in 0..size.width as i32 {
                let Some(v) = value_at(frame, t, Point::new(x, y)) else {
                    continue;
                };
                let pos = x as u32 + s;
                let k = (pos / g.ppb) as usize;
                let at = 2 * h * k + y as usize;
                block[at] &= !g.pixel_mask(pos);
                block[at + h] |= g.pixel_bits(pos, v);
            }
        }
        out.extend(block);
    }
    Ok(out)
}

/// En-tête relu d'une frame `electron-bitmap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameHeader {
    /// Hauteur `h` en lignes (1 à 256).
    pub height: u32,
    /// Pixels par octet `P` (8, 4 ou 2) : nombre de blocs.
    pub ppb: u32,
    /// Pour chaque décalage `s` de 0 à `P − 1` : (largeur `L` du bloc en
    /// octets, position du bloc dans la frame en octets).
    pub blocks: Vec<(u32, usize)>,
}

/// Relit l'en-tête d'une frame `electron-bitmap` (hauteur, pixels par
/// octet, largeur et position de chaque bloc pré-décalé).
///
/// # Erreurs
/// Données tronquées, `P` autre que 2, 4 ou 8, hauteur au-delà de 256,
/// bloc hors des données.
pub fn decode_header(bytes: &[u8]) -> Result<FrameHeader, FormatError> {
    let head = bytes.get(..3).ok_or_else(corrupt)?;
    let h = u32::from(u16::from_le_bytes([head[0], head[1]]));
    let p = u32::from(head[2]);
    if !matches!(p, 2 | 4 | 8) || h > MAX_HEIGHT {
        return Err(corrupt());
    }
    let mut blocks = Vec::with_capacity(p as usize);
    for s in 0..p as usize {
        let e = bytes.get(3 + 3 * s..6 + 3 * s).ok_or_else(corrupt)?;
        let (lw, off) = (
            u32::from(e[0]),
            usize::from(u16::from_le_bytes([e[1], e[2]])),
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

/// Modèle de la mémoire d'un écran graphique (de `début` à `&7FFF`), pour
/// vérifier l'encodeur et calculer l'image attendue dans `sprite-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Géométrie.
    pub graphics: Graphics,
    /// Octets de l'écran, dans l'ordre de la mémoire (cellules de
    /// caractère).
    pub bytes: Vec<u8>,
}

impl Screen {
    /// Écran rempli comme par le programme d'exemple : l'octet de décalage
    /// `i` depuis le début vaut `pattern[(i / 8 + i) mod 8]` (pour la ligne
    /// `y` de la colonne `c` : `pattern[(c + y) mod 8]`, bandes en
    /// diagonale).
    pub fn filled(graphics: Graphics, pattern: [u8; 8]) -> Self {
        let bytes = (0..graphics.screen_bytes())
            .map(|i| pattern[((i / 8 + i) % 8) as usize])
            .collect();
        Self { graphics, bytes }
    }

    /// Applique une frame encodée à la position `(x, y)` en pixels, comme la
    /// routine `electron_draw` : rien n'est dessiné (résultat `false`) si la
    /// frame dépasse la ligne (`x / P + L_s >` octets par ligne) ou l'écran
    /// (`y + h > 256`).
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
        if y + h > Graphics::LINES || x / p + lw > g.columns {
            return Ok(false);
        }
        for k in 0..lw {
            for row in 0..h {
                let m = bytes[offset + (2 * h * k + row) as usize];
                let d = bytes[offset + (2 * h * k + h + row) as usize];
                let at = g.offset(x / p + k, y + row) as usize;
                self.bytes[at] = (self.bytes[at] & m) | d;
            }
        }
        Ok(true)
    }

    /// Couleur logique du pixel `(x, y)`.
    pub fn value(&self, x: u32, y: u32) -> u32 {
        let g = self.graphics;
        let byte = self.bytes[g.offset(x / g.ppb, y) as usize];
        g.pixel_value(byte, x)
    }
}

/// Organisation mémoire des programmes d'exemple (option `memoire`) :
/// adresse de chargement = `PAGE` (haut de l'espace réservé au système et
/// aux ROM d'extension), mesuré dans MAME 0.264 (voir `[electron]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    /// Electron seul, ou avec le Plus 1 : `PAGE` = `&E00`.
    Cassette,
    /// Electron avec le Plus 3 (ADFS) : `PAGE` = `&1D00` ; le chargement
    /// depuis la cassette demande `*TAPE`.
    Plus3,
}

impl Memory {
    /// Option `memoire` : `cassette` ou `plus3`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cassette" => Some(Self::Cassette),
            "plus3" => Some(Self::Plus3),
            _ => None,
        }
    }

    /// Valeur de l'option.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cassette => "cassette",
            Self::Plus3 => "plus3",
        }
    }

    /// Adresse de chargement du programme d'exemple (`PAGE`).
    pub fn org(self) -> u16 {
        match self {
            Self::Cassette => 0x0E00,
            Self::Plus3 => 0x1D00,
        }
    }

    /// Fin (exclue) de la zone du programme pour l'écran `g` : début de
    /// l'écran (`HIMEM` du mode, `&3000` ou `&5800`).
    pub fn end(self, g: Graphics) -> u16 {
        g.base()
    }
}

/// Fichier d'une cassette `.uef` relu par [`read_uef`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfsFile {
    /// Nom.
    pub name: String,
    /// Adresse de chargement (4 octets ; `&FFFF` en tête pour la mémoire de
    /// l'Electron).
    pub load: u32,
    /// Adresse d'exécution.
    pub exec: u32,
    /// Octets chargés.
    pub data: Vec<u8>,
    /// Nombre de blocs.
    pub blocks: usize,
}

/// CRC-16 du système de fichiers cassette : polynôme `&1021`, valeur
/// initiale 0, octets de poids fort en tête (routine `crc` de la section
/// 11.6 du guide avancé).
///
/// ```
/// use sprite_formats::native::electron::cfs_crc;
/// assert_eq!(cfs_crc(b"123456789"), 0x31C3);
/// ```
pub fn cfs_crc(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |mut crc, &b| {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
        crc
    })
}

/// En-tête d'un fichier UEF (`UEF File!`, `00`, version 0.10).
const UEF_MAGIC: &[u8] = b"UEF File!\0";

/// Porteuse avant le premier bloc (périodes de 2 400 Hz : 5 s).
pub const LEADER_FIRST: u16 = 12_000;
/// Porteuse entre deux blocs (1 s) et après le dernier.
pub const LEADER_BLOCK: u16 = 2_400;

fn push_chunk(out: &mut Vec<u8>, kind: u16, data: &[u8]) {
    out.extend(kind.to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

/// Blocs du système de fichiers cassette d'un fichier `name` chargé en
/// `load`, lancé en `exec` (adresses complétées par `&FFFF`), blocs de
/// 256 octets.
///
/// # Erreurs
/// Nom vide, de plus de 10 caractères, non ASCII ou contenant un espace ou
/// un caractère de contrôle ; données vides ou de plus de 32 768 octets.
pub fn cfs_blocks(
    name: &str,
    load: u16,
    exec: u16,
    data: &[u8],
) -> Result<Vec<Vec<u8>>, FormatError> {
    if name.is_empty() || name.len() > 10 || !name.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(FormatError::Unsupported(tr!(
            "nom de cassette « {name} » : 1 à 10 caractères ASCII sans espace"
        )));
    }
    if data.is_empty() || data.len() > 0x8000 {
        return Err(FormatError::Unsupported(tr!(
            "fichier de {} octets : 1 à 32 768 octets (mémoire de l'Electron)",
            data.len()
        )));
    }
    let chunks: Vec<&[u8]> = data.chunks(256).collect();
    let last = chunks.len() - 1;
    let mut out = Vec::with_capacity(chunks.len());
    for (n, chunk) in chunks.into_iter().enumerate() {
        let mut header = name.as_bytes().to_vec();
        header.push(0);
        header.extend((0xFFFF_0000u32 | u32::from(load)).to_le_bytes());
        header.extend((0xFFFF_0000u32 | u32::from(exec)).to_le_bytes());
        header.extend((n as u16).to_le_bytes());
        header.extend((chunk.len() as u16).to_le_bytes());
        header.push(if n == last { 0x80 } else { 0x00 });
        header.extend([0u8; 4]);
        let mut block = vec![0x2A];
        block.extend(&header);
        block.extend(cfs_crc(&header).to_be_bytes());
        block.extend_from_slice(chunk);
        block.extend(cfs_crc(chunk).to_be_bytes());
        out.push(block);
    }
    Ok(out)
}

/// Cassette `.uef` (non compressée) d'un fichier de code machine `name`
/// chargé en `load`, lancé en `exec` (voir le module) : porteuse de 5 s,
/// puis chaque bloc suivi d'une porteuse de 1 s.
///
/// ```
/// use sprite_formats::native::electron::{read_uef, uef_file};
/// let uef = uef_file("DEMO", 0x0E00, 0x0E10, &[0xA9; 300]).unwrap();
/// let f = read_uef(&uef).unwrap();
/// assert_eq!((f.name.as_str(), f.load & 0xFFFF, f.exec & 0xFFFF, f.blocks), ("DEMO", 0x0E00, 0x0E10, 2));
/// assert_eq!(f.data.len(), 300);
/// ```
///
/// # Erreurs
/// Comme [`cfs_blocks`].
pub fn uef_file(name: &str, load: u16, exec: u16, data: &[u8]) -> Result<Vec<u8>, FormatError> {
    let blocks = cfs_blocks(name, load, exec, data)?;
    let mut out = UEF_MAGIC.to_vec();
    out.extend([0x0A, 0x00]);
    push_chunk(&mut out, 0x0110, &LEADER_FIRST.to_le_bytes());
    for b in blocks {
        push_chunk(&mut out, 0x0100, &b);
        push_chunk(&mut out, 0x0110, &LEADER_BLOCK.to_le_bytes());
    }
    Ok(out)
}

/// Relit une cassette `.uef` non compressée d'un seul fichier : morceaux
/// `&0100` (blocs), en-têtes et CRC vérifiés, numéros de blocs consécutifs,
/// dernier bloc marqué.
///
/// # Erreurs
/// En-tête UEF absent, morceau tronqué, bloc sans `&2A`, CRC faux, numéro
/// de bloc inattendu, nom ou adresses qui changent, dernier bloc absent.
pub fn read_uef(bytes: &[u8]) -> Result<CfsFile, FormatError> {
    let bad = |what: &str| FormatError::Corrupt(tr!("cassette Electron : {what}"));
    if !bytes.starts_with(UEF_MAGIC) || bytes.len() < 12 {
        return Err(bad(&tr!("en-tête UEF absent")));
    }
    let mut i = 12;
    let mut file: Option<CfsFile> = None;
    let mut ended = false;
    while i < bytes.len() {
        let head = bytes
            .get(i..i + 6)
            .ok_or_else(|| bad(&tr!("morceau tronqué")))?;
        let kind = u16::from_le_bytes([head[0], head[1]]);
        let len = u32::from_le_bytes([head[2], head[3], head[4], head[5]]) as usize;
        let body = bytes
            .get(i + 6..i + 6 + len)
            .ok_or_else(|| bad(&tr!("morceau tronqué")))?;
        i += 6 + len;
        if kind != 0x0100 {
            continue;
        }
        if ended {
            return Err(bad(&tr!("bloc après le dernier")));
        }
        if body.first() != Some(&0x2A) {
            return Err(bad(&tr!("bloc sans octet de synchronisation &2A")));
        }
        let nul = body
            .iter()
            .skip(1)
            .position(|&b| b == 0)
            .ok_or_else(|| bad(&tr!("nom sans fin")))?
            + 1;
        let header = body
            .get(1..nul + 18)
            .ok_or_else(|| bad(&tr!("en-tête de bloc tronqué")))?;
        let crc = body
            .get(nul + 18..nul + 20)
            .ok_or_else(|| bad(&tr!("en-tête de bloc tronqué")))?;
        if cfs_crc(header) != u16::from_be_bytes([crc[0], crc[1]]) {
            return Err(bad(&tr!("CRC d'en-tête faux")));
        }
        let name = String::from_utf8_lossy(&body[1..nul]).into_owned();
        let f = &header[nul..];
        let word = |at: usize| u32::from_le_bytes([f[at], f[at + 1], f[at + 2], f[at + 3]]);
        let (load, exec) = (word(0), word(4));
        let number = usize::from(u16::from_le_bytes([f[8], f[9]]));
        let length = usize::from(u16::from_le_bytes([f[10], f[11]]));
        let flag = f[12];
        let data = body
            .get(nul + 20..nul + 20 + length)
            .ok_or_else(|| bad(&tr!("données de bloc tronquées")))?;
        if length > 0 {
            let crc = body
                .get(nul + 20 + length..nul + 22 + length)
                .ok_or_else(|| bad(&tr!("données de bloc tronquées")))?;
            if cfs_crc(data) != u16::from_be_bytes([crc[0], crc[1]]) {
                return Err(bad(&tr!("CRC des données faux (bloc {number})")));
            }
        }
        let f = file.get_or_insert_with(|| CfsFile {
            name: name.clone(),
            load,
            exec,
            data: Vec::new(),
            blocks: 0,
        });
        if number != f.blocks || name != f.name || load != f.load || exec != f.exec {
            return Err(bad(&tr!("bloc {number} inattendu")));
        }
        f.data.extend_from_slice(data);
        f.blocks += 1;
        ended = flag & 0x80 != 0;
    }
    match file {
        Some(f) if ended => Ok(f),
        _ => Err(bad(&tr!("dernier bloc absent"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_core::{Ink, Project, SpriteRef};
    use sprite_hardware::model::default_palette;
    use sprite_hardware::profiles::electron::graphics_of;
    use sprite_hardware::{find_mode, validate::validate_project};

    fn fr() -> sprite_core::FrameRef {
        SpriteRef::new(0, 0).anim(0).frame(0)
    }

    fn project(mode_id: &str, size: Size) -> Project {
        let (_, mode) = find_mode("electron", mode_id).unwrap();
        Project::new("t", "electron", mode_id, default_palette(mode), size, 0).unwrap()
    }

    fn ctx(p: &Project) -> ColorContext {
        let (_, mode) = find_mode("electron", &p.mode).unwrap();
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

    /// 3×2 en mode 1 : ligne 0 = 1, 2, 3 ; ligne 1 = 0, transparent, 3.
    #[test]
    fn four_colour_reference_vector() {
        let mut p = project("sw-mode1", Size::new(3, 2));
        paint(&mut p, |x, y| match (x, y) {
            (1, 1) => None,
            (0, 1) => Some(0),
            (_, 1) => Some(3),
            _ => Some(x as u32 + 1),
        });
        assert!(!validate_project(&p).has_errors());
        let g = graphics_of("sw-mode1").unwrap();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap(), g).unwrap();
        // Pixel p de valeur v : bit fort en 7 − p, bit faible en 3 − p.
        // Ligne 0, s = 0 : 1 → bit 3 ; 2 → bit 6 ; 3 → bits 5 et 1.
        #[rustfmt::skip]
        let want = vec![
            // En-tête : h = 2 (poids faible d'abord), P = 4 ; (L, position).
            2, 0, 4, 1, 15, 0, 1, 19, 0, 2, 23, 0, 2, 31, 0,
            // s = 0, colonne 0 : masques des lignes 0 et 1, puis données.
            0x11, 0x55, 0b0110_1010, 0b0010_0010,
            // s = 1 : pixels 1 à 3 de l'octet.
            0x88, 0xAA, 0b0011_0101, 0b0001_0001,
            // s = 2 : colonne 0 (pixels 2, 3), colonne 1 (pixel 0).
            0xCC, 0xDD, 0b0001_0010, 0b0000_0000,
            0x77, 0x77, 0b1000_1000, 0b1000_1000,
            // s = 3 : colonne 0 (pixel 3), colonne 1 (pixels 0 et 1).
            0xEE, 0xEE, 0b0000_0001, 0b0000_0000,
            0x33, 0xBB, 0b1100_0100, 0b0100_0100,
        ];
        assert_eq!(bytes, want);
        assert_eq!(bytes.len(), encoded_len(g, Size::new(3, 2)));
        let head = decode_header(&bytes).unwrap();
        assert_eq!((head.height, head.ppb, head.blocks[3]), (2, 4, (2, 31)));
    }

    #[test]
    fn sixteen_and_two_colour_reference_vectors() {
        // Mode 2 : 2 pixels de 4 bits, pixel de gauche en 7, 5, 3, 1.
        let mut p = project("sw-mode2", Size::new(2, 1));
        paint(&mut p, |x, _| Some(if x == 0 { 0b1001 } else { 0b0110 }));
        let g = graphics_of("sw-mode2").unwrap();
        let bytes = encode_frame(&ctx(&p), p.frame(fr()).unwrap(), g).unwrap();
        assert_eq!(&bytes[..9], &[1, 0, 2, 1, 9, 0, 2, 11, 0]);
        // s = 0 : masque 0, données 1000_0010 | 0001_0100.
        assert_eq!(&bytes[9..11], &[0x00, 0b1001_0110]);
        // s = 1 : colonne 0 (pixel 1 ← x = 0), colonne 1 (pixel 0 ← x = 1).
        assert_eq!(&bytes[11..15], &[0xAA, 0b0100_0001, 0x55, 0b0010_1000]);
        // Mode 0 : 3×1, 1, transparent, 0 ; décalage 7 : x = 0 en bit 0.
        let mut q = project("sw-mode0", Size::new(3, 1));
        paint(&mut q, |x, _| match x {
            0 => Some(1),
            1 => None,
            _ => Some(0),
        });
        let g0 = graphics_of("sw-mode0").unwrap();
        let bytes = encode_frame(&ctx(&q), q.frame(fr()).unwrap(), g0).unwrap();
        assert_eq!(bytes.len(), 27 + 2 * (6 + 2 * 2));
        assert_eq!(&bytes[27..29], &[0b0101_1111, 0b1000_0000]);
        let h = decode_header(&bytes).unwrap();
        let (lw, off) = h.blocks[7];
        assert_eq!(lw, 2);
        assert_eq!(&bytes[off..off + 4], &[0xFE, 0x01, 0xBF, 0x00]);
    }

    #[test]
    fn decoding_through_the_screen_model_gives_the_sprite_back() {
        for mode in ["sw-mode0", "sw-mode1", "sw-mode2", "sw-mode4", "sw-mode5"] {
            let g = graphics_of(mode).unwrap();
            let size = Size::new(13, 11);
            let mut p = project(mode, size);
            let colours = g.colours() as i32;
            paint(&mut p, |x, y| {
                ((x * 3 + y * 5) % 7 != 0).then_some(((x + 2 * y) % colours) as u32)
            });
            let frame = p.frame(fr()).unwrap().clone();
            let bytes = encode_frame(&ctx(&p), &frame, g).unwrap();
            for (x, y) in [
                (0u32, 0u32),
                (1, 7),
                (2, 5),
                (3, 8),
                (5, 13),
                (7, 245),
                (g.width - 13, 3),
            ] {
                let mut screen =
                    Screen::filled(g, [0x1B, 0xE4, 0x5A, 0xC3, 0x0F, 0xF0, 0x33, 0x99]);
                let before = screen.clone();
                assert!(screen.draw(&bytes, x, y).unwrap(), "{mode} ({x}, {y})");
                for sy in 0..256 {
                    for sx in 0..g.width {
                        let inside = (x..x + 13).contains(&sx) && (y..y + 11).contains(&sy);
                        let pt = Point::new(sx as i32 - x as i32, sy as i32 - y as i32);
                        let got = screen.value(sx, sy);
                        if inside && frame.is_opaque(pt, Transparency::Mask) {
                            assert_eq!(got, frame.pixels.get(pt).unwrap(), "{mode} {x} {pt:?}");
                        } else {
                            assert_eq!(got, before.value(sx, sy), "{mode} ({sx}, {sy})");
                        }
                    }
                }
            }
            // Positions refusées : rien n'est écrit.
            let mut screen = Screen::filled(g, [0x55, 0xAA, 0, 0xFF, 1, 2, 3, 4]);
            let before = screen.clone();
            assert!(!screen.draw(&bytes, g.width - 12, 0).unwrap());
            assert!(!screen.draw(&bytes, 0, 256 - 10).unwrap());
            assert_eq!(screen, before);
            assert!(screen.draw(&bytes, g.width - 13, 256 - 11).unwrap());
        }
    }

    #[test]
    fn refuses_bad_values_sizes_and_data() {
        let p = project("sw-mode4", Size::new(4, 4));
        let g = graphics_of("sw-mode4").unwrap();
        let mut f = p.frame(fr()).unwrap().clone();
        f.pixels.set(Point::new(0, 0), 2);
        assert!(encode_frame(&ctx(&p), &f, g).is_err());
        let q = project("sw-mode5", Size::new(4, 4));
        let g5 = graphics_of("sw-mode5").unwrap();
        assert!(encode_frame(&ctx(&q), &Frame::new(Size::new(4, 257), 0).unwrap(), g5).is_err());
        assert!(encode_frame(&ctx(&q), &Frame::new(Size::new(161, 4), 0).unwrap(), g5).is_err());
        assert!(encode_frame(&ctx(&q), &Frame::new(Size::new(160, 256), 0).unwrap(), g5).is_err());
        assert!(encoded_len(g5, Size::new(160, 256)) > 65_535);
        assert!(encoded_len(g5, Size::new(64, 64)) < 65_535);
        assert!(decode_header(&[2, 0, 5]).is_err());
        assert!(decode_header(&[1, 1, 4]).is_err());
        assert!(decode_header(&[2, 0, 4, 1, 15, 0]).is_err());
        // Frame d'un écran à 4 couleurs sur un écran à 2 couleurs.
        let bytes = encode_frame(&ctx(&q), q.frame(fr()).unwrap(), g5).unwrap();
        assert!(Screen::filled(g, [0; 8]).draw(&bytes, 0, 0).is_err());
        // Hauteur 256 : acceptée (2 octets).
        let tall = project("sw-mode4", Size::new(8, 256));
        let bytes = encode_frame(&ctx(&tall), tall.frame(fr()).unwrap(), g).unwrap();
        assert_eq!(&bytes[..3], &[0, 1, 8]);
        assert_eq!(decode_header(&bytes).unwrap().height, 256);
    }

    #[test]
    fn filled_screen_follows_the_cells() {
        let g = graphics_of("sw-mode4").unwrap();
        let s = Screen::filled(g, [0, 1, 2, 3, 4, 5, 6, 7]);
        // Colonne 0 : lignes 0 à 7 ; colonne 1 : décalée d'un.
        assert_eq!(&s.bytes[..9], &[0, 1, 2, 3, 4, 5, 6, 7, 1]);
        assert_eq!(s.bytes.len(), 10240);
        // Ligne y de la colonne c : motif (c + y) mod 8.
        assert_eq!(s.bytes[g.offset(5, 19) as usize], (5 + 19) % 8);
    }

    #[test]
    fn crc_and_cassette_round_trip_and_errors() {
        // Vecteur de contrôle de CRC-16/XMODEM.
        assert_eq!(cfs_crc(b"123456789"), 0x31C3);
        assert_eq!(cfs_crc(&[]), 0);
        let data: Vec<u8> = (0..600u32).map(|i| (i * 7) as u8).collect();
        let blocks = cfs_blocks("EXEMPLE", 0x0E00, 0x0E40, &data).unwrap();
        assert_eq!(blocks.len(), 3);
        let b0 = &blocks[0];
        assert_eq!(b0[0], 0x2A);
        assert_eq!(&b0[1..9], b"EXEMPLE\0");
        // Chargement &FFFF0E00, exécution &FFFF0E40, bloc 0, 256 octets,
        // drapeau 0, 4 octets libres.
        assert_eq!(
            &b0[9..26],
            &[
                0x00, 0x0E, 0xFF, 0xFF, 0x40, 0x0E, 0xFF, 0xFF, 0, 0, 0, 1, 0, 0, 0, 0, 0
            ]
        );
        assert_eq!(u16::from_be_bytes([b0[26], b0[27]]), cfs_crc(&b0[1..26]));
        assert_eq!(b0.len(), 28 + 256 + 2);
        // Dernier bloc : 88 octets, drapeau &80.
        assert_eq!(&blocks[2][17..22], &[2, 0, 88, 0, 0x80]);
        let uef = uef_file("EXEMPLE", 0x0E00, 0x0E40, &data).unwrap();
        assert!(uef.starts_with(b"UEF File!\0\x0A\x00"));
        // Porteuse de tête : morceau &0110 de 2 octets.
        assert_eq!(&uef[12..20], &[0x10, 0x01, 2, 0, 0, 0, 0xE0, 0x2E]);
        let f = read_uef(&uef).unwrap();
        assert_eq!((f.load, f.exec, f.blocks), (0xFFFF_0E00, 0xFFFF_0E40, 3));
        assert_eq!(f.data, data);
        let mut bad = uef.clone();
        bad[100] ^= 1;
        assert!(read_uef(&bad).is_err());
        assert!(read_uef(&uef[..uef.len() - 300]).is_err());
        assert!(read_uef(b"pas une cassette").is_err());
        assert!(cfs_blocks("TROPLONGNOM", 0, 0, &[1]).is_err());
        assert!(cfs_blocks("A B", 0, 0, &[1]).is_err());
        assert!(cfs_blocks("", 0, 0, &[1]).is_err());
        assert!(cfs_blocks("A", 0, 0, &[]).is_err());
    }

    #[test]
    fn memory_layouts_stay_below_the_screen() {
        for g in ["sw-mode0", "sw-mode5"].map(|m| graphics_of(m).unwrap()) {
            for m in [Memory::Cassette, Memory::Plus3] {
                assert!(m.org() < m.end(g));
                assert_eq!(m.org() % 256, 0);
                assert_eq!(Memory::parse(m.name()), Some(m));
            }
        }
        assert_eq!(Memory::parse("32"), None);
        assert_eq!(Memory::Plus3.org(), 0x1D00);
    }
}
