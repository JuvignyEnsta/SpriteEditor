//! Camputers Lynx : fichier cassette `.tap` d'un programme en code machine
//! (`MLOAD`), lu par MAME (`camplynx_cas.cpp`).
//!
//! Référence : `[lynx]` dans `docs/hardware/verification.md` ; structure
//! relue dans les ROM du 48K, du 96K et du 128K (sauvegarde du code machine
//! en `$3F15` du 48K, lecture par `MLOAD` en `$3F6A`–`$3FC3` ; `$5ECD` et
//! `$5F32` sur le 128K) et dans le lecteur de MAME, qui ajoute lui-même les
//! amorces de synchronisation (zéros et octet `$A5`) avant le nom et avant
//! le bloc.
//!
//! Disposition (octets dans l'ordre du fichier, mots **poids faible
//! d'abord**) :
//!
//! | Champ | Taille | Contenu |
//! |---|---|---|
//! | nom | `2 + n` | `"` (`$22`), nom, `"` |
//! | type | 1 | `M` (`$4D`) : code machine |
//! | longueur | 2 | nombre `L` d'octets du programme |
//! | adresse | 2 | adresse de chargement |
//! | programme | `L` | octets chargés |
//! | somme | 1 | somme des `L` octets modulo 256 (vérifiée par `MLOAD`) |
//! | fin | 1 | `E` (`$45`) ; `N` (`$4E`) annoncerait un autre bloc |
//! | exécution | 2 | adresse sautée par `MLOAD` (0 : retour au BASIC) |
//! | octet final | 1 | poids fort de l'adresse d'exécution, écrit par la sauvegarde de la ROM (`MLOAD` ne le lit pas) |
//!
//! Le chargement : `MLOAD "nom"`, la ROM cherche le nom puis charge et
//! saute à l'adresse d'exécution (pile du BASIC).

use crate::error::FormatError;
use sprite_i18n::tr;

/// Programme en code machine d'un fichier `.tap`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineCode {
    /// Nom (ASCII, sans guillemets).
    pub name: String,
    /// Adresse de chargement.
    pub load: u16,
    /// Octets du programme.
    pub data: Vec<u8>,
    /// Adresse d'exécution (0 : retour au BASIC).
    pub exec: u16,
}

/// Somme de contrôle de `MLOAD` : somme des octets modulo 256.
pub fn checksum(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |s, &b| s.wrapping_add(b))
}

/// Écrit le fichier `.tap` d'un programme (voir le module).
///
/// # Erreurs
/// Nom vide, non ASCII ou contenant `"`, programme vide ou plus long que
/// 65 535 octets.
///
/// # Exemple
/// ```
/// use sprite_formats::native::lynx_tap::{read, write, MachineCode};
/// let prog = MachineCode { name: "A".into(), load: 0x7000, data: vec![0xC9], exec: 0x7000 };
/// let tap = write(&prog).unwrap();
/// assert_eq!(tap, [0x22, b'A', 0x22, b'M', 1, 0, 0x00, 0x70, 0xC9, 0xC9, b'E', 0x00, 0x70, 0x70]);
/// assert_eq!(read(&tap).unwrap(), prog);
/// ```
pub fn write(p: &MachineCode) -> Result<Vec<u8>, FormatError> {
    if p.name.is_empty() || !p.name.is_ascii() || p.name.contains('"') {
        return Err(FormatError::Unsupported(tr!(
            "nom de cassette « {} » : ASCII, sans guillemet, non vide",
            p.name
        )));
    }
    let len = u16::try_from(p.data.len())
        .ok()
        .filter(|&l| l > 0)
        .ok_or_else(|| {
            FormatError::Unsupported(tr!(
                "programme de {} octets : 1 à 65 535 octets",
                p.data.len()
            ))
        })?;
    let mut out = vec![b'"'];
    out.extend_from_slice(p.name.as_bytes());
    out.extend_from_slice(b"\"M");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&p.load.to_le_bytes());
    out.extend_from_slice(&p.data);
    out.push(checksum(&p.data));
    out.push(b'E');
    out.extend_from_slice(&p.exec.to_le_bytes());
    out.push((p.exec >> 8) as u8);
    Ok(out)
}

/// Relit un fichier `.tap` d'un seul programme en code machine.
///
/// # Erreurs
/// Nom absent, type autre que `M`, données tronquées, somme de contrôle
/// fausse, bloc suivant annoncé (`N`) ou octets en trop.
pub fn read(bytes: &[u8]) -> Result<MachineCode, FormatError> {
    let corrupt = |why: String| FormatError::Corrupt(tr!("cassette Lynx : {why}"));
    let rest = bytes
        .strip_prefix(b"\"")
        .ok_or_else(|| corrupt(tr!("nom absent")))?;
    let end = rest
        .iter()
        .position(|&b| b == b'"')
        .ok_or_else(|| corrupt(tr!("nom non fermé")))?;
    let name = String::from_utf8_lossy(&rest[..end]).into_owned();
    let rest = &rest[end + 1..];
    if rest.first() != Some(&b'M') {
        return Err(corrupt(tr!("type autre que M (code machine)")));
    }
    let word = |i: usize| -> Result<u16, FormatError> {
        rest.get(i..i + 2)
            .map(|w| u16::from_le_bytes([w[0], w[1]]))
            .ok_or_else(|| corrupt(tr!("fichier tronqué")))
    };
    let len = usize::from(word(1)?);
    let load = word(3)?;
    let data = rest
        .get(5..5 + len)
        .ok_or_else(|| corrupt(tr!("programme tronqué")))?
        .to_vec();
    let tail = rest
        .get(5 + len..5 + len + 5)
        .ok_or_else(|| corrupt(tr!("fin tronquée")))?;
    if tail[0] != checksum(&data) {
        return Err(corrupt(tr!(
            "somme ${:02X} au lieu de ${:02X}",
            tail[0],
            checksum(&data)
        )));
    }
    if tail[1] != b'E' {
        return Err(corrupt(tr!(
            "un seul bloc attendu (octet ${:02X})",
            tail[1]
        )));
    }
    let exec = u16::from_le_bytes([tail[2], tail[3]]);
    if tail[4] != (exec >> 8) as u8 || rest.len() != 5 + len + 5 {
        return Err(corrupt(tr!("octets en trop après l'adresse d'exécution")));
    }
    Ok(MachineCode {
        name,
        load,
        data,
        exec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_errors() {
        let p = MachineCode {
            name: "EXEMPLE".into(),
            load: 0x7000,
            data: (0..=255u8).chain(0..10).collect(),
            exec: 0x7000,
        };
        let tap = write(&p).unwrap();
        assert_eq!(&tap[..12], b"\"EXEMPLE\"M\x0A\x01");
        assert_eq!(tap.len(), 9 + 1 + 4 + 266 + 5);
        assert_eq!(read(&tap).unwrap(), p);
        // Somme : 0 + 1 + … + 255 = 32 640 ≡ $80, plus 45 = $AD.
        assert_eq!(checksum(&p.data), 0xAD);
        let mut bad = tap.clone();
        bad[20] ^= 1;
        assert!(read(&bad).is_err());
        let mut next = tap.clone();
        let n = next.len();
        next[n - 4] = b'N';
        assert!(read(&next).is_err());
        assert!(read(&tap[..tap.len() - 1]).is_err());
        assert!(
            write(&MachineCode {
                name: "A\"B".into(),
                ..p.clone()
            })
            .is_err()
        );
        assert!(
            write(&MachineCode {
                data: Vec::new(),
                ..p
            })
            .is_err()
        );
    }
}
