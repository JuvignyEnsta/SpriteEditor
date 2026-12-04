//! ZX Spectrum : programme pour **Boriel ZX Basic** (famille C, compilateur
//! `zxbc`), avec la routine d'affichage en assembleur intégré.
//!
//! Le source produit déclare `SUB SpriteShow(n, x, y, f)` (n° de sprite,
//! x en points, y = ligne, n° de frame), qui écrit les paramètres dans le
//! bloc assembleur (`@zxbblob + 6` à `+ 10`, étiquette BASIC placée juste
//! avant le bloc `ASM`) puis l'appelle (`RANDOMIZE USR (@zxbblob)`) ; avec
//! des tampons de fond, `SpriteShowSave(b, n, x, y, f)` sauve d'abord ce
//! que le sprite recouvre et `SpriteRestore(b)` le restaure
//! (`RANDOMIZE USR (@zxbblob + 3)`). Le bloc contient, dans l'ordre : le
//! préambule
//! [`super::zx::ZXB_STUB`] et les routines de
//! [`crate::asm::ZX_DRAW_MASKED`] **converties à la syntaxe de zxbasm**
//! ([`to_zxbasm`]), la table des sprites (`DEFW` d'étiquettes) et les
//! frames `zx-linear` masquées en `DEFB`. Les adresses sont résolues par
//! l'assembleur de Boriel : rien n'est relogé à la main.
//!
//! Compilation : `zxbc -f tap -B -a -o prog.tap prog.bas` (chargeur BASIC,
//! lancement automatique ; code en 32 768 par défaut).

use super::zx::{SpriteData, ZXB_STUB};
use crate::error::FormatError;
use sprite_i18n::tr;

/// Convertit un source sjasmplus de l'éditeur à la syntaxe de zxbasm :
/// étiquettes locales `.nom` → `globale_nom`, `0x…` → `$…`, `db`/`dw` →
/// `DEFB`/`DEFW` ; les commentaires sont conservés tels quels.
pub fn to_zxbasm(src: &str) -> String {
    let mut current = String::new();
    let mut out = String::new();
    for line in src.lines() {
        let (code, comment) = match line.find(';') {
            Some(i) => (&line[..i], &line[i..]),
            None => (line, ""),
        };
        let trimmed = code.trim_start();
        if !code.starts_with(char::is_whitespace)
            && let Some(name) = trimmed.split(':').next()
            && trimmed.contains(':')
            && !name.starts_with('.')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            current = name.to_owned();
        }
        let mut conv = String::new();
        let chars: Vec<char> = code.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let prev_ident = i > 0 && (chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_');
            if c == '.' && !prev_ident && chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic())
            {
                conv.push_str(&current);
                conv.push('_');
                i += 1;
                continue;
            }
            if c == '0' && !prev_ident && matches!(chars.get(i + 1), Some('x' | 'X')) {
                conv.push('$');
                i += 2;
                continue;
            }
            conv.push(c);
            i += 1;
        }
        let words: Vec<String> = conv
            .split(' ')
            .map(|w| match w {
                "db" => "DEFB".to_owned(),
                "dw" => "DEFW".to_owned(),
                "ds" => "DEFS".to_owned(),
                _ => w.to_owned(),
            })
            .collect();
        out.push_str(&words.join(" "));
        out.push_str(comment);
        out.push('\n');
    }
    out
}

/// Exemple d'animation (même contenu que la famille A).
pub use super::zx::Example;

/// Engendre le source Boriel ZX Basic.
///
/// # Erreurs
/// Plus de 255 sprites ou frames, frame de plus de 65 535 octets.
pub fn program(
    sprites: &[SpriteData],
    example: Option<&Example>,
    slots: u8,
    title: &str,
) -> Result<String, FormatError> {
    if sprites.len() > 255 || sprites.iter().any(|s| s.frames.len() > 255) {
        return Err(FormatError::Unsupported(tr!(
            "plus de 255 sprites ou de 255 frames par sprite"
        )));
    }
    let mut s = String::new();
    // Commentaires traduits, ramenés à l'ASCII comme le reste du source.
    let comment = |text: String| super::basic_ascii(&text);
    s.push_str(&comment(tr!("' {title} (famille C, Boriel ZX Basic)\n")));
    s.push_str(&comment(tr!(
        "' Editeur de sprites retro. Compilation : zxbc -f tap -B -a -o prog.tap prog.bas\n"
    )));
    s.push_str(&comment(tr!(
        "' Afficher : SpriteShow(sprite, x, y, frame) ; x en points, y = ligne 0-191\n"
    )));
    if slots > 0 {
        s.push_str(&comment(tr!(
            "' Fond : SpriteShowSave(tampon, sprite, x, y, frame) le sauve puis affiche ;\n' SpriteRestore(tampon) le restaure\n"
        )));
    }
    s.push('\n');
    s.push_str(
        "SUB SpriteShow(n AS UBYTE, x AS UBYTE, y AS UBYTE, f AS UBYTE)\n    POKE @zxbblob + 6, n\n    POKE @zxbblob + 7, x\n    POKE @zxbblob + 8, y\n    POKE @zxbblob + 9, f\n    POKE @zxbblob + 10, 255\n    RANDOMIZE USR (@zxbblob)\nEND SUB\n\n",
    );
    if slots > 0 {
        s.push_str(
            "SUB SpriteShowSave(b AS UBYTE, n AS UBYTE, x AS UBYTE, y AS UBYTE, f AS UBYTE)\n    POKE @zxbblob + 6, n\n    POKE @zxbblob + 7, x\n    POKE @zxbblob + 8, y\n    POKE @zxbblob + 9, f\n    POKE @zxbblob + 10, b\n    RANDOMIZE USR (@zxbblob)\nEND SUB\n\nSUB SpriteRestore(b AS UBYTE)\n    POKE @zxbblob + 10, b\n    RANDOMIZE USR (@zxbblob + 3)\nEND SUB\n\n",
        );
    }
    if let Some(ex) = example {
        let col = (32u32.saturating_sub(ex.width_bytes)) / 2;
        let rows = ex.height.div_ceil(8);
        let row = (24u32.saturating_sub(rows)) / 2;
        let pause = (50.0 / ex.fps.max(0.5)).round().max(1.0) as u32;
        s.push_str("DIM f AS UBYTE\n");
        s.push_str("BORDER 7: PAPER 7: INK 0: CLS\n");
        s.push_str("DO\n");
        s.push_str(&format!(
            "    FOR f = 0 TO {}\n",
            ex.frames.saturating_sub(1)
        ));
        if slots > 0 {
            // Tampon 0 : restaure ce que la frame précédente recouvrait.
            s.push_str(&format!(
                "        SpriteRestore(0)\n        SpriteShowSave(0, 0, {}, {}, f)\n",
                col * 8,
                row * 8
            ));
        } else {
            for r in 0..rows {
                s.push_str(&format!(
                    "        PRINT AT {}, {}; \"{}\"\n",
                    row + r,
                    col,
                    " ".repeat(ex.width_bytes as usize)
                ));
            }
            s.push_str(&format!(
                "        SpriteShow(0, {}, {}, f)\n",
                col * 8,
                row * 8
            ));
        }
        s.push_str(&format!("        PAUSE {pause}\n    NEXT f\nLOOP\n"));
    }
    s.push_str("END\n\nzxbblob:\nASM\n");
    let mut asm = ZXB_STUB.to_owned();
    if slots > 0 {
        // En-tête des tampons : adresse (étiquette), taille, nombre.
        let size = super::zx::slot_size(sprites);
        for (label, value) in [
            ("zxb_slots:", "dw zxb_fonds".to_owned()),
            ("zxb_slotsize:", format!("dw {size}")),
            ("zxb_nslots:", format!("db {slots}")),
        ] {
            let at = asm
                .find(label)
                .ok_or_else(|| FormatError::Unsupported(tr!("préambule : {label} introuvable")))?;
            let line_end = asm[at..].find('\n').map_or(asm.len(), |i| at + i + 1);
            let next_end = asm[line_end..]
                .find('\n')
                .map_or(asm.len(), |i| line_end + i + 1);
            asm.replace_range(line_end..next_end, &format!("        {value}\n"));
        }
    }
    asm.push_str(crate::asm::ZX_DRAW_MASKED);
    asm.push_str(&format!("zxb_table:\n        db {}\n", sprites.len()));
    for (n, sp) in sprites.iter().enumerate() {
        let frame_len = sp.frames.first().map_or(0, Vec::len);
        let frame_len = u16::try_from(frame_len).map_err(|_| {
            FormatError::Unsupported(tr!("frame de {frame_len} octets (65 535 au plus)"))
        })?;
        asm.push_str(&format!(
            "        dw zxb_s{n}\n        dw {frame_len}\n        db {}, {}, {}, 0\n",
            sp.frames.len(),
            sp.width_bytes,
            sp.height
        ));
    }
    for (n, sp) in sprites.iter().enumerate() {
        asm.push_str(&format!("zxb_s{n}:\n"));
        let bytes: Vec<u8> = sp.frames.concat();
        for chunk in bytes.chunks(16) {
            let list: Vec<String> = chunk.iter().map(|b| format!("0x{b:02X}")).collect();
            asm.push_str(&format!("        db {}\n", list.join(",")));
        }
    }
    if slots > 0 {
        asm.push_str(&format!(
            "zxb_fonds:\n        ds {}\n",
            usize::from(slots) * super::zx::slot_size(sprites)
        ));
    }
    s.push_str(&to_zxbasm(&crate::asm::localize_comments(&asm, ';')));
    s.push_str("END ASM\n");
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zxbasm_conversion() {
        let src = "zx_draw_masked:\n.ligne:\n        and 0x1F ; 0x12 .ignore\n        djnz .ligne\n        db 1,0x02\n";
        let out = to_zxbasm(src);
        assert_eq!(
            out,
            "zx_draw_masked:\nzx_draw_masked_ligne:\n        and $1F ; 0x12 .ignore\n        djnz zx_draw_masked_ligne\n        DEFB 1,$02\n"
        );
    }

    #[test]
    fn boriel_source_layout() {
        let sp = [SpriteData {
            frames: vec![vec![0x0F, 0xA0, 0x47]],
            width_bytes: 1,
            height: 1,
        }];
        let s = program(&sp, None, 0, "t").unwrap();
        assert!(s.contains("SUB SpriteShow(n AS UBYTE, x AS UBYTE, y AS UBYTE, f AS UBYTE)"));
        assert!(s.contains("RANDOMIZE USR (@zxbblob)"));
        assert!(!s.contains("SpriteRestore"));
        assert!(!s.contains("zxb_fonds"));
        assert!(s.contains("zxbblob:\nASM\n"));
        let t = program(&sp, None, 2, "t").unwrap();
        assert!(t.contains("SUB SpriteRestore(b AS UBYTE)"));
        assert!(t.contains("DEFW zxb_fonds"));
        assert!(t.contains(&format!("DEFS {}", 2 * super::super::zx::slot_size(&sp))));
        assert!(s.contains("DEFW zxb_s0"));
        assert!(s.contains("DEFB $0F,$A0,$47"));
        assert!(
            s.lines()
                .all(|l| !l.split(';').next().unwrap_or("").contains("0x")),
            "hexadécimal sjasmplus restant hors commentaire"
        );
        assert_eq!(s.matches("zxb_par:").count(), 1);
        assert!(s.trim_end().ends_with("END ASM"));
    }

    /// Le source se compile avec Boriel (si `zxbc.py` est disponible).
    #[test]
    fn boriel_compiles() {
        let zxbc = std::env::var("ZXBC").ok().or_else(|| {
            let p = std::path::Path::new(&std::env::var("HOME").ok()?)
                .join("Logiciels/zxbasic/zxbc.py");
            p.exists().then(|| p.display().to_string())
        });
        let Some(zxbc) = zxbc else {
            eprintln!("zxbc absent : compilation non vérifiée");
            return;
        };
        let sp = [SpriteData {
            frames: vec![vec![0x0F, 0xA0, 0x47], vec![0xF0, 0x05, 0x38]],
            width_bytes: 1,
            height: 1,
        }];
        let ex = Example {
            width_bytes: 1,
            height: 1,
            frames: 2,
            fps: 8.0,
        };
        let src = program(&sp, Some(&ex), 1, "essai").unwrap();
        let dir = std::env::temp_dir().join(format!("boriel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("p.bas"), src).unwrap();
        let r = std::process::Command::new("python3")
            .arg(&zxbc)
            .args(["-f", "tap", "-B", "-a", "-o", "p.tap", "p.bas"])
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(
            r.status.success(),
            "{}{}",
            String::from_utf8_lossy(&r.stdout),
            String::from_utf8_lossy(&r.stderr)
        );
        assert!(dir.join("p.tap").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
