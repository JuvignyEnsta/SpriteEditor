//! Lecture des images de disquette Pasti (`.STX`, Atari ST) : suite des
//! secteurs de 512 octets dans l'ordre logique d'une image `.ST`, relue
//! ensuite par [`sprite_formats::native::fat12::read_files`]. Utilisée par
//! `sprite-verify stos-tokens` pour lire les programmes des disquettes de
//! STOS de l'utilisateur.
//!
//! Format (petit-boutiste), tel que le décrivent les lecteurs libres du
//! format Pasti, et seulement la partie qu'il faut aux disquettes de STOS
//! (pas de pistes brutes ni de secteurs flous) ; la lecture est contrôlée
//! par les programmes relus, qui se retokenisent à l'identique :
//! en-tête de 16 octets (`RSY\0`, version, nombre de pistes à l'octet 10),
//! puis un enregistrement par piste : taille de l'enregistrement (mot long),
//! taille des octets « flous » (mot long), nombre de secteurs (mot),
//! drapeaux (mot ; bit 0 = descripteurs de secteurs présents), longueur de
//! la piste (mot), numéro de piste (octet ; bit 7 = face 1), type (octet).
//! Avec descripteurs : 16 octets par secteur (position des données comptée
//! après les descripteurs et les octets flous, en-tête d'adresse dont le
//! numéro de secteur à l'octet 10 et le code de taille à l'octet 11, état
//! du contrôleur à l'octet 14 ; bit 4 = secteur introuvable), sinon des
//! secteurs de 512 octets numérotés à partir de 1. La géométrie de l'image
//! produite vient du BPB du secteur d'amorçage.

/// Mot petit-boutiste.
fn le16(d: &[u8], o: usize) -> Result<usize, String> {
    d.get(o..o + 2)
        .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
        .ok_or_else(|| "STX tronqué".into())
}

/// Mot long petit-boutiste.
fn le32(d: &[u8], o: usize) -> Result<usize, String> {
    d.get(o..o + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or_else(|| "STX tronqué".into())
}

/// Secteurs d'une piste : (numéro, données).
type Sectors = Vec<(usize, Vec<u8>)>;

/// Image `.ST` brute (secteurs de 512 octets, piste par piste, face 0 puis
/// face 1) d'une image `.STX`. Les secteurs absents (protections) restent
/// nuls.
pub fn stx_to_st(d: &[u8]) -> Result<Vec<u8>, String> {
    if d.get(..4) != Some(b"RSY\0") {
        return Err("signature RSY absente".into());
    }
    let count = usize::from(*d.get(10).ok_or("STX tronqué")?);
    let mut p = 16;
    let mut tracks: Vec<(usize, usize, Sectors)> = Vec::new();
    for _ in 0..count {
        let record = le32(d, p)?;
        let fuzzy = le32(d, p + 4)?;
        let nsec = le16(d, p + 8)?;
        let flags = le16(d, p + 10)?;
        let tnum = usize::from(*d.get(p + 14).ok_or("STX tronqué")?);
        let mut q = p + 16;
        let mut sectors = Vec::new();
        if flags & 1 != 0 {
            let mut descs = Vec::new();
            for _ in 0..nsec {
                let head = d.get(q..q + 16).ok_or("STX tronqué")?;
                descs.push((
                    le32(head, 0)?,
                    usize::from(head[10]),
                    128usize << (head[11] & 3),
                    head[14],
                ));
                q += 16;
            }
            let data = q + fuzzy;
            for (off, num, size, fdc) in descs {
                if fdc & 0x10 != 0 {
                    continue;
                }
                let b = d
                    .get(data + off..data + off + size)
                    .ok_or("secteur tronqué")?;
                sectors.push((num, b.to_vec()));
            }
        } else {
            let data = q + fuzzy;
            for s in 0..nsec {
                let b = d
                    .get(data + s * 512..data + (s + 1) * 512)
                    .ok_or("secteur tronqué")?;
                sectors.push((s + 1, b.to_vec()));
            }
        }
        tracks.push((tnum & 0x7F, tnum >> 7, sectors));
        if record == 0 {
            return Err("enregistrement de piste vide".into());
        }
        p += record;
    }
    let boot = tracks
        .iter()
        .find(|(c, s, _)| *c == 0 && *s == 0)
        .and_then(|(_, _, secs)| secs.iter().find(|(n, _)| *n == 1))
        .map(|(_, b)| b.clone())
        .ok_or("secteur d'amorçage absent")?;
    let total = le16(&boot, 19)?;
    let spt = le16(&boot, 24)?;
    let sides = le16(&boot, 26)?;
    if spt == 0 || sides == 0 || total == 0 {
        return Err("BPB invalide".into());
    }
    let mut out = vec![0u8; total * 512];
    for (c, s, secs) in &tracks {
        for (n, b) in secs {
            if *n == 0 || *n > spt || b.len() != 512 || *s >= sides {
                continue;
            }
            let lba = (c * sides + s) * spt + n - 1;
            if lba < total {
                out[lba * 512..(lba + 1) * 512].copy_from_slice(b);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Image STX synthétique : une piste, face 0, deux secteurs sans
    /// descripteurs ; BPB d'une disquette de 2 secteurs.
    #[test]
    fn plain_track() {
        let mut d = b"RSY\0".to_vec();
        d.extend([3, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
        let record = 16 + 1024;
        d.extend((record as u32).to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(2u16.to_le_bytes());
        d.extend(0u16.to_le_bytes());
        d.extend(6250u16.to_le_bytes());
        d.extend([0, 0]);
        let mut boot = vec![0u8; 512];
        boot[19..21].copy_from_slice(&2u16.to_le_bytes());
        boot[24..26].copy_from_slice(&2u16.to_le_bytes());
        boot[26..28].copy_from_slice(&1u16.to_le_bytes());
        d.extend(&boot);
        d.extend([0xAB; 512]);
        let st = stx_to_st(&d).unwrap();
        assert_eq!(st.len(), 1024);
        assert_eq!(&st[..512], &boot[..]);
        assert!(st[512..].iter().all(|&b| b == 0xAB));
        assert!(stx_to_st(b"XXXX").is_err());
    }
}
