//! Disquette Amiga **ADF** (880 Kio, double densité) au format de fichiers
//! **OFS** (*Old File System*, AmigaDOS 1.x) : écriture d'une disquette
//! contenant des fichiers et des répertoires, relecture.
//!
//! Référence : `[adf-ofs]` dans `docs/hardware/verification.md` (Laurent
//! Clévy, *The .ADF (Amiga Disk File) format FAQ*, et l'*AmigaDOS
//! Technical Reference Manual*, chapitre *Disk Structure*).
//!
//! ## Disposition
//!
//! 1 760 blocs de 512 octets (80 cylindres × 2 faces × 11 secteurs) ; tous
//! les mots longs sont **gros-boutistes**. Le bloc `n` est à l'octet
//! `512 · n` du fichier.
//!
//! - blocs 0–1 : **bloc d'amorçage** (`"DOS",0` = OFS, somme de contrôle à
//!   l'octet 4, numéro du bloc racine 880 à l'octet 8) ; une disquette de
//!   données a un code nul ;
//! - bloc 880 : **racine** (type 2, sous-type 1), table de hachage de
//!   72 entrées (mots longs 6 à 77), drapeau de bitmap valide (`-1`, octet
//!   `$138`), numéro du bloc de bitmap (octet `$13C`), nom du volume
//!   (longueur à l'octet `$1B0`, puis les caractères) ;
//! - bloc 881 : **bitmap** des blocs 2 à 1 759 (bit à 1 = libre ; bit
//!   `i % 32` du mot long `1 + i / 32` pour le bloc `i + 2`), somme de
//!   contrôle au mot long 0 ;
//! - **en-tête de fichier** (type 2, sous-type −3) : numéros des blocs de
//!   données rangés **à rebours** depuis le mot long 77 (le premier bloc en
//!   `$134`), leur nombre au mot long 2, le premier bloc de données au mot
//!   long 4, la taille en octets en `$144`, le nom en `$1B0`, le chaînage
//!   de hachage en `$1F0`, le parent en `$1F4`, le bloc d'extension en
//!   `$1F8` (au-delà de 72 blocs de données ; bloc de type 16, même
//!   disposition) ;
//! - **répertoire** (type 2, sous-type 2) : table de hachage comme la
//!   racine ;
//! - **bloc de données OFS** (type 8) : en-tête de 24 octets (bloc
//!   d'en-tête du fichier, numéro d'ordre à partir de 1, nombre d'octets
//!   utiles, bloc suivant, somme de contrôle) puis **488 octets** de
//!   données.
//!
//! Somme de contrôle des blocs d'en-tête et de données : mot long à
//! l'octet 20 tel que la somme (modulo 2³²) des 128 mots longs du bloc
//! soit nulle. Hachage d'un nom (AmigaDOS non international) :
//! `h = longueur ; h = (h · 13 + majuscule(c)) & $7FF` pour chaque
//! caractère, puis `h % 72`. Les dates sont laissées à zéro (export
//! déterministe).

use crate::error::FormatError;
use sprite_i18n::tr;

/// Taille d'un bloc.
pub const BLOCK: usize = 512;
/// Nombre de blocs d'une disquette double densité.
pub const BLOCKS: usize = 1760;
/// Taille d'un fichier ADF.
pub const ADF_SIZE: usize = BLOCK * BLOCKS;
/// Bloc racine.
pub const ROOT: usize = 880;
/// Octets utiles d'un bloc de données OFS.
pub const OFS_DATA: usize = 488;
/// Longueur maximale d'un nom de fichier AmigaDOS.
pub const MAX_NAME: usize = 30;

/// Fichier ou répertoire d'une disquette : chemin relatif à la racine,
/// séparé par `/` (`AMOS_System/Mouse.abk`), et contenu (`None` pour un
/// répertoire).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdfEntry {
    /// Chemin depuis la racine, composants séparés par `/`.
    pub path: String,
    /// Contenu d'un fichier ; `None` = répertoire.
    pub data: Option<Vec<u8>>,
}

fn put_u32(block: &mut [u8], at: usize, v: u32) {
    block[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn get_u32(block: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([block[at], block[at + 1], block[at + 2], block[at + 3]])
}

/// Hachage AmigaDOS (non international) d'un nom : index 0–71 de la table.
///
/// ```
/// use sprite_formats::native::adf::hash_name;
/// // Insensible à la casse ASCII.
/// assert_eq!(hash_name("AUTOEXEC.AMOS"), hash_name("AutoExec.AMOS"));
/// assert!(hash_name("s") < 72);
/// ```
pub fn hash_name(name: &str) -> usize {
    let mut h = name.len() as u32;
    for c in name.bytes() {
        h = (h * 13 + u32::from(c.to_ascii_uppercase())) & 0x7FF;
    }
    (h % 72) as usize
}

/// Somme de contrôle d'un bloc : mot long à l'octet `at` tel que la somme
/// des 128 mots longs soit nulle.
fn checksum(block: &mut [u8], at: usize) {
    put_u32(block, at, 0);
    let sum = block
        .chunks_exact(4)
        .fold(0u32, |s, c| s.wrapping_add(get_u32(c, 0)));
    put_u32(block, at, sum.wrapping_neg());
}

/// Écrit le nom (longueur puis caractères) à l'octet `$1B0`.
fn put_name(block: &mut [u8], name: &str) {
    block[0x1B0] = name.len() as u8;
    block[0x1B1..0x1B1 + name.len()].copy_from_slice(name.as_bytes());
}

fn check_name(name: &str) -> Result<(), FormatError> {
    if name.is_empty()
        || name.len() > MAX_NAME
        || !name.is_ascii()
        || name.contains([':', '/'])
        || name.bytes().any(|b| b < 0x20)
    {
        return Err(FormatError::Unsupported(tr!(
            "nom de fichier AmigaDOS invalide : « {name} » (1 à 30 caractères ASCII, ni « : » ni « / »)"
        )));
    }
    Ok(())
}

/// Disquette en construction.
struct Builder {
    image: Vec<u8>,
    used: Vec<bool>,
    next: usize,
    /// (bloc du répertoire, [(nom, bloc)]).
    dirs: Vec<(usize, Vec<(String, usize)>)>,
    /// Blocs d'en-tête en attente (chaînage de hachage et somme à faire).
    headers: Vec<(usize, Vec<u8>)>,
}

impl Builder {
    fn new() -> Self {
        let mut used = vec![false; BLOCKS];
        for b in [0, 1, ROOT, ROOT + 1] {
            used[b] = true;
        }
        Self {
            image: vec![0; ADF_SIZE],
            used,
            next: ROOT + 2,
            dirs: vec![(ROOT, Vec::new())],
            headers: Vec::new(),
        }
    }

    /// Bloc libre suivant (de 882 à la fin, puis de 2 à 879).
    fn alloc(&mut self) -> Result<usize, FormatError> {
        for _ in 0..BLOCKS {
            if self.next >= BLOCKS {
                self.next = 2;
            }
            let b = self.next;
            self.next += 1;
            if !self.used[b] {
                self.used[b] = true;
                return Ok(b);
            }
        }
        Err(FormatError::Unsupported(tr!(
            "disquette pleine : les fichiers dépassent les 880 Kio d'une disquette ADF"
        )))
    }

    fn write(&mut self, b: usize, block: &[u8]) {
        self.image[b * BLOCK..(b + 1) * BLOCK].copy_from_slice(block);
    }

    fn dir_index(&self, block: usize) -> Option<usize> {
        self.dirs.iter().position(|(b, _)| *b == block)
    }

    /// Répertoire parent de `path` (créé s'il manque) et nom final.
    fn parent<'p>(&mut self, path: &'p str) -> Result<(usize, &'p str), FormatError> {
        let mut parent = ROOT;
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let name = parts
            .pop()
            .ok_or_else(|| FormatError::Unsupported(tr!("chemin vide sur la disquette")))?;
        for part in parts {
            parent = self.mkdir(parent, part)?;
        }
        Ok((parent, name))
    }

    fn lookup(&self, parent: usize, name: &str) -> Option<usize> {
        let i = self.dir_index(parent)?;
        self.dirs[i]
            .1
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, b)| *b)
    }

    fn link(&mut self, parent: usize, name: &str, block: usize) -> Result<(), FormatError> {
        if self.lookup(parent, name).is_some() {
            return Err(FormatError::Unsupported(tr!(
                "« {name} » figure deux fois dans le même répertoire de la disquette"
            )));
        }
        let i = self
            .dir_index(parent)
            .ok_or_else(|| FormatError::Unsupported(tr!("répertoire parent introuvable")))?;
        self.dirs[i].1.push((name.to_owned(), block));
        Ok(())
    }

    fn mkdir(&mut self, parent: usize, name: &str) -> Result<usize, FormatError> {
        if let Some(b) = self.lookup(parent, name) {
            if self.dir_index(b).is_some() {
                return Ok(b);
            }
            return Err(FormatError::Unsupported(tr!(
                "« {name} » est à la fois un fichier et un répertoire"
            )));
        }
        check_name(name)?;
        let b = self.alloc()?;
        let mut block = vec![0u8; BLOCK];
        put_u32(&mut block, 0, 2);
        put_u32(&mut block, 4, b as u32);
        put_name(&mut block, name);
        put_u32(&mut block, 0x1F4, parent as u32);
        put_u32(&mut block, 0x1FC, 2);
        self.link(parent, name, b)?;
        self.dirs.push((b, Vec::new()));
        self.headers.push((b, block));
        Ok(b)
    }

    fn file(&mut self, parent: usize, name: &str, data: &[u8]) -> Result<(), FormatError> {
        check_name(name)?;
        let header = self.alloc()?;
        let chunks: Vec<&[u8]> = data.chunks(OFS_DATA).collect();
        let mut blocks = Vec::with_capacity(chunks.len());
        for _ in &chunks {
            blocks.push(self.alloc()?);
        }
        for (i, chunk) in chunks.iter().enumerate() {
            let mut block = vec![0u8; BLOCK];
            put_u32(&mut block, 0, 8);
            put_u32(&mut block, 4, header as u32);
            put_u32(&mut block, 8, i as u32 + 1);
            put_u32(&mut block, 12, chunk.len() as u32);
            put_u32(&mut block, 16, blocks.get(i + 1).map_or(0, |&b| b as u32));
            block[24..24 + chunk.len()].copy_from_slice(chunk);
            checksum(&mut block, 20);
            self.write(blocks[i], &block);
        }
        let groups: Vec<&[usize]> = if blocks.is_empty() {
            vec![&[]]
        } else {
            blocks.chunks(72).collect()
        };
        let mut extensions = Vec::with_capacity(groups.len() - 1);
        for _ in 1..groups.len() {
            extensions.push(self.alloc()?);
        }
        let fill = |block: &mut [u8], group: &[usize]| {
            for (i, &b) in group.iter().enumerate() {
                put_u32(block, (77 - i) * 4, b as u32);
            }
            put_u32(block, 8, group.len() as u32);
        };
        let mut block = vec![0u8; BLOCK];
        put_u32(&mut block, 0, 2);
        put_u32(&mut block, 4, header as u32);
        fill(&mut block, groups[0]);
        put_u32(&mut block, 16, blocks.first().map_or(0, |&b| b as u32));
        put_u32(&mut block, 0x144, data.len() as u32);
        put_name(&mut block, name);
        put_u32(&mut block, 0x1F4, parent as u32);
        put_u32(
            &mut block,
            0x1F8,
            extensions.first().map_or(0, |&b| b as u32),
        );
        put_u32(&mut block, 0x1FC, (-3i32) as u32);
        self.link(parent, name, header)?;
        self.headers.push((header, block));
        for (k, &e) in extensions.iter().enumerate() {
            let mut ext = vec![0u8; BLOCK];
            put_u32(&mut ext, 0, 16);
            put_u32(&mut ext, 4, e as u32);
            fill(&mut ext, groups[k + 1]);
            put_u32(&mut ext, 0x1F4, header as u32);
            put_u32(
                &mut ext,
                0x1F8,
                extensions.get(k + 1).map_or(0, |&b| b as u32),
            );
            put_u32(&mut ext, 0x1FC, (-3i32) as u32);
            checksum(&mut ext, 20);
            self.write(e, &ext);
        }
        Ok(())
    }

    fn finish(mut self, label: &str, boot: Option<&[u8; 1024]>) -> Vec<u8> {
        let mut root = vec![0u8; BLOCK];
        put_u32(&mut root, 0, 2);
        put_u32(&mut root, 12, 72);
        put_u32(&mut root, 0x138, u32::MAX);
        put_u32(&mut root, 0x13C, ROOT as u32 + 1);
        put_name(&mut root, label);
        put_u32(&mut root, 0x1FC, 1);
        self.headers.push((ROOT, root));
        // Tables de hachage : chaque entrée insérée en tête de sa chaîne,
        // dans l'ordre des blocs (déterministe).
        let dirs = std::mem::take(&mut self.dirs);
        for (dir, mut entries) in dirs {
            entries.sort_by_key(|(_, b)| *b);
            for (name, b) in entries {
                let slot = 24 + 4 * hash_name(&name);
                let Some(d) = self.headers.iter().position(|(hb, _)| *hb == dir) else {
                    continue;
                };
                let previous = get_u32(&self.headers[d].1, slot);
                put_u32(&mut self.headers[d].1, slot, b as u32);
                if let Some(e) = self.headers.iter().position(|(hb, _)| *hb == b) {
                    put_u32(&mut self.headers[e].1, 0x1F0, previous);
                }
            }
        }
        for (b, mut block) in std::mem::take(&mut self.headers) {
            checksum(&mut block, 20);
            self.write(b, &block);
        }
        let mut bitmap = vec![0u8; BLOCK];
        for i in 0..BLOCKS - 2 {
            if !self.used[i + 2] {
                let at = 4 + 4 * (i / 32);
                let v = get_u32(&bitmap, at) | 1 << (i % 32);
                put_u32(&mut bitmap, at, v);
            }
        }
        checksum(&mut bitmap, 0);
        self.write(ROOT + 1, &bitmap);
        match boot {
            Some(b) => self.image[..1024].copy_from_slice(b),
            None => {
                self.image[..4].copy_from_slice(b"DOS\0");
                put_u32(&mut self.image, 8, ROOT as u32);
            }
        }
        self.image
    }
}

/// Construit une disquette OFS nommée `label` avec les fichiers et
/// répertoires `entries` (les répertoires intermédiaires sont créés).
/// `boot` : bloc d'amorçage à reprendre tel quel (disquette amorçable) ;
/// `None` = disquette de données (`"DOS",0`, somme nulle, racine 880,
/// sans code).
///
/// # Erreurs
/// Nom invalide (vide, plus de 30 caractères, non ASCII, `:` ou `/`),
/// doublon, disquette pleine.
///
/// ```
/// use sprite_formats::native::adf::{AdfEntry, build_ofs, read_ofs};
/// let adf = build_ofs("SPRITES", None, &[AdfEntry {
///     path: "dir/hello.txt".into(),
///     data: Some(b"bonjour".to_vec()),
/// }])
/// .unwrap();
/// assert_eq!(adf.len(), 901_120);
/// let files = read_ofs(&adf).unwrap();
/// assert!(files.iter().any(|e| e.path == "dir/hello.txt"
///     && e.data.as_deref() == Some(&b"bonjour"[..])));
/// ```
pub fn build_ofs(
    label: &str,
    boot: Option<&[u8; 1024]>,
    entries: &[AdfEntry],
) -> Result<Vec<u8>, FormatError> {
    check_name(label)?;
    let mut b = Builder::new();
    for e in entries {
        let (parent, name) = b.parent(&e.path)?;
        match &e.data {
            Some(data) => b.file(parent, name, data)?,
            None => {
                b.mkdir(parent, name)?;
            }
        }
    }
    Ok(b.finish(label, boot))
}

fn corrupt(why: String) -> FormatError {
    FormatError::Corrupt(why)
}

fn block(image: &[u8], n: usize) -> Result<&[u8], FormatError> {
    image
        .get(n * BLOCK..(n + 1) * BLOCK)
        .ok_or_else(|| corrupt(tr!("ADF : bloc {n} hors de la disquette")))
}

fn read_name(b: &[u8]) -> String {
    let n = usize::from(b[0x1B0]).min(MAX_NAME + 1);
    String::from_utf8_lossy(&b[0x1B1..0x1B1 + n]).into_owned()
}

fn read_file(image: &[u8], header: usize) -> Result<Vec<u8>, FormatError> {
    let h = block(image, header)?;
    let size = get_u32(h, 0x144) as usize;
    let mut data = Vec::with_capacity(size);
    let mut next = get_u32(h, 16) as usize;
    let mut guard = 0;
    while next != 0 && data.len() < size {
        guard += 1;
        if guard > BLOCKS {
            return Err(corrupt(tr!("ADF : chaîne de blocs de données sans fin")));
        }
        let d = block(image, next)?;
        let n = (get_u32(d, 12) as usize).min(OFS_DATA);
        data.extend_from_slice(&d[24..24 + n]);
        next = get_u32(d, 16) as usize;
    }
    if data.len() != size {
        return Err(corrupt(tr!(
            "ADF : fichier de {size} octets annoncés, {} lus",
            data.len()
        )));
    }
    Ok(data)
}

fn walk(
    image: &[u8],
    dir: usize,
    prefix: &str,
    out: &mut Vec<AdfEntry>,
    depth: usize,
) -> Result<(), FormatError> {
    if depth > 32 {
        return Err(corrupt(tr!(
            "ADF : répertoires imbriqués trop profondément"
        )));
    }
    let d = block(image, dir)?.to_vec();
    for slot in 0..72 {
        let mut b = get_u32(&d, 24 + 4 * slot) as usize;
        let mut guard = 0;
        while b != 0 {
            guard += 1;
            if guard > BLOCKS {
                return Err(corrupt(tr!("ADF : chaîne de hachage sans fin")));
            }
            let e = block(image, b)?;
            let name = read_name(e);
            let path = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let next = get_u32(e, 0x1F0) as usize;
            match get_u32(e, 0x1FC) as i32 {
                2 => {
                    out.push(AdfEntry {
                        path: path.clone(),
                        data: None,
                    });
                    walk(image, b, &path, out, depth + 1)?;
                }
                -3 => out.push(AdfEntry {
                    path,
                    data: Some(read_file(image, b)?),
                }),
                t => {
                    return Err(corrupt(tr!("ADF : bloc {b} de sous-type {t} inattendu")));
                }
            }
            b = next;
        }
    }
    Ok(())
}

/// Relit tous les fichiers et répertoires d'une disquette **OFS** (le
/// format des disquettes AMOS et de [`build_ofs`]), triés par chemin.
///
/// # Erreurs
/// Taille de fichier incorrecte, disquette FFS (non gérée), chaînes de
/// blocs incohérentes.
pub fn read_ofs(image: &[u8]) -> Result<Vec<AdfEntry>, FormatError> {
    if image.len() != ADF_SIZE {
        return Err(corrupt(tr!(
            "ADF de {} octets ({ADF_SIZE} attendus)",
            image.len()
        )));
    }
    if &image[..3] != b"DOS" || image[3] & 1 != 0 {
        return Err(FormatError::Unsupported(tr!(
            "disquette non OFS (seul l'Old File System est lu)"
        )));
    }
    let mut out = Vec::new();
    walk(image, ROOT, "", &mut out, 0)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Nom du volume d'une disquette ADF.
///
/// # Erreurs
/// Taille incorrecte.
pub fn volume_name(image: &[u8]) -> Result<String, FormatError> {
    Ok(read_name(block(image, ROOT)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum_ok(block: &[u8]) -> bool {
        block
            .chunks_exact(4)
            .fold(0u32, |s, c| s.wrapping_add(get_u32(c, 0)))
            == 0
    }

    #[test]
    fn empty_data_disk_layout() {
        let adf = build_ofs("VIDE", None, &[]).unwrap();
        assert_eq!(&adf[..4], b"DOS\0");
        assert_eq!(get_u32(&adf, 8), 880);
        let root = &adf[ROOT * BLOCK..(ROOT + 1) * BLOCK];
        assert_eq!(get_u32(root, 0), 2);
        assert_eq!(get_u32(root, 12), 72);
        assert_eq!(get_u32(root, 0x138), u32::MAX);
        assert_eq!(get_u32(root, 0x13C), 881);
        assert_eq!(get_u32(root, 0x1FC), 1);
        assert_eq!(&root[0x1B0..0x1B5], b"\x04VIDE");
        assert!(sum_ok(root));
        // Bitmap : 1 758 blocs dont 880 et 881 occupés.
        let bm = &adf[(ROOT + 1) * BLOCK..(ROOT + 2) * BLOCK];
        assert!(sum_ok(bm));
        let free: u32 = (1..56).map(|i| get_u32(bm, 4 * i).count_ones()).sum();
        assert_eq!(free, 1758 - 2);
        assert_eq!(volume_name(&adf).unwrap(), "VIDE");
    }

    #[test]
    fn hash_reference_values() {
        // Valeurs calculées à la main avec l'algorithme de la FAQ ADF :
        // "s" : h = 1 ; h = 1·13 + 'S'(83) = 96 ; 96 % 72 = 24.
        assert_eq!(hash_name("s"), 24);
        // "c" : 13 + 67 = 80 ; 80 % 72 = 8.
        assert_eq!(hash_name("c"), 8);
        assert_eq!(hash_name("S"), hash_name("s"));
    }

    #[test]
    fn roundtrip_with_extension_blocks_and_dirs() {
        // 100 000 octets : 205 blocs de données, deux blocs d'extension.
        let big: Vec<u8> = (0..100_000u32).map(|i| (i * 7 + i / 300) as u8).collect();
        let entries = vec![
            AdfEntry {
                path: "AMOS_System/Mouse.abk".into(),
                data: Some(vec![1, 2, 3]),
            },
            AdfEntry {
                path: "gros".into(),
                data: Some(big.clone()),
            },
            AdfEntry {
                path: "vide".into(),
                data: Some(Vec::new()),
            },
            AdfEntry {
                path: "s".into(),
                data: None,
            },
        ];
        let adf = build_ofs("ESSAI", None, &entries).unwrap();
        let files = read_ofs(&adf).unwrap();
        let get = |p: &str| files.iter().find(|e| e.path == p).cloned();
        assert_eq!(get("gros").unwrap().data.unwrap(), big);
        assert_eq!(
            get("AMOS_System/Mouse.abk").unwrap().data.unwrap(),
            [1, 2, 3]
        );
        assert!(get("AMOS_System").unwrap().data.is_none());
        assert!(get("s").unwrap().data.is_none());
        assert_eq!(get("vide").unwrap().data.unwrap(), Vec::<u8>::new());
        // Toutes les sommes de contrôle des blocs utilisés.
        for b in 2..BLOCKS {
            let blk = &adf[b * BLOCK..(b + 1) * BLOCK];
            if blk.iter().any(|&x| x != 0) && b != ROOT + 1 {
                assert!(sum_ok(blk), "bloc {b}");
            }
        }
        // Déterminisme.
        assert_eq!(adf, build_ofs("ESSAI", None, &entries).unwrap());
    }

    #[test]
    fn refusals() {
        let long = "x".repeat(31);
        for bad in ["", long.as_str(), "a:b", "é"] {
            let e = [AdfEntry {
                path: bad.into(),
                data: Some(vec![]),
            }];
            assert!(build_ofs("V", None, &e).is_err(), "{bad}");
        }
        let dup = [
            AdfEntry {
                path: "a".into(),
                data: Some(vec![]),
            },
            AdfEntry {
                path: "A".into(),
                data: Some(vec![]),
            },
        ];
        assert!(build_ofs("V", None, &dup).is_err());
        let full = [AdfEntry {
            path: "plein".into(),
            data: Some(vec![0; 900_000]),
        }];
        assert!(build_ofs("V", None, &full).is_err());
        assert!(read_ofs(&[0u8; 100]).is_err());
    }
}
