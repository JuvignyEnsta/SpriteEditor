//! Générateurs de code source : données natives et fonctions d'accès en
//! **C/C++**, **Rust** et **Python**.
//!
//! Chaque générateur exécute l'exporteur natif du mode (le premier exporteur
//! natif compatible du registre) puis transforme chaque fichier binaire
//! produit en un fichier source contenant :
//!
//! - les octets (`DATA`) ;
//! - le décalage de début de chaque frame (`OFFSETS`, terminé par la taille
//!   totale) et le nombre de frames (`FRAME_COUNT`) ;
//! - une fonction d'accès `frame(i)` qui retourne les octets de la frame `i`.
//!
//! Le format des octets est exactement celui de l'exporteur natif (ordre des
//! bits, masques, attributs…), décrit en tête du fichier (description du
//! format natif). Les fichiers texte de l'exporteur (palette BASIC, listes) sont
//! conservés tels quels.
//!
//! Vérification : les tests compilent le code produit avec `cc` (C99,
//! `-Wall -Wextra -Werror`), `c++` (C++17), `rustc` et `python3` lorsque ces
//! outils sont installés.
//!
//! Les commentaires des sources produits sont rédigés dans la langue
//! courante (`sprite_i18n`) ; les identifiants (`DATA`, `OFFSETS`,
//! `FRAME_COUNT`, `frame`) ne changent pas.

use crate::error::FormatError;
use crate::export::{ExportContext, ExportOutput, ExportStatus, Exporter, OutputFile, exporters};
use sprite_i18n::{t, tr};

/// Langage cible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// En-tête C99, utilisable en C++.
    C,
    /// Module Rust.
    Rust,
    /// Module Python 3.
    Python,
}

/// Exporteur de code source.
pub struct CodeExporter(pub Language);

/// Exporteur natif utilisé comme source des données.
pub fn base_exporter(machine: &str, mode: &str) -> Option<&'static dyn Exporter> {
    exporters().iter().copied().find(|e| {
        e.is_native()
            && !e.id().starts_with("code-")
            && !e.is_basic_program()
            && e.supports(machine, mode)
    })
}

/// Identifiant source valide (lettres, chiffres, `_`, ne commence pas par un
/// chiffre).
pub fn identifier(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if s.is_empty() || s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    s
}

fn bytes_list(bytes: &[u8], per_line: usize, indent: &str) -> String {
    bytes
        .chunks(per_line)
        .map(|c| {
            format!(
                "{indent}{},",
                c.iter()
                    .map(|b| format!("0x{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn comment_block(prefix: &str, lines: &[String]) -> String {
    lines
        .iter()
        .map(|l| format!("{prefix}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Génère le source d'un fichier binaire.
pub fn generate(
    lang: Language,
    stem: &str,
    bytes: &[u8],
    offsets: &[usize],
    header: &[String],
) -> String {
    let id = identifier(stem);
    let mut ends = offsets.to_vec();
    ends.push(bytes.len());
    let frames = offsets.len();
    let n = bytes.len();
    let c_data = t("Octets au format natif décrit ci-dessus.");
    let c_offsets = t("Début de chaque frame, puis taille totale.");
    match lang {
        Language::C => {
            let up = id.to_ascii_uppercase();
            format!(
                "/*\n{}\n */\n#ifndef {up}_H\n#define {up}_H\n\n#include <stddef.h>\n\n\
                 /* {c_data} */\n\
                 static const unsigned char {up}_DATA[{n}] = {{\n{}\n}};\n\n\
                 /* {c_offsets} */\n\
                 static const size_t {up}_OFFSETS[{}] = {{ {} }};\n\n\
                 #define {up}_FRAME_COUNT {frames}u\n\n\
                 /* {c_frame} */\n\
                 static inline const unsigned char *{id}_frame(size_t i, size_t *len)\n{{\n\
                 \x20   if (i >= {up}_FRAME_COUNT) {{\n        return NULL;\n    }}\n\
                 \x20   if (len) {{\n        *len = {up}_OFFSETS[i + 1] - {up}_OFFSETS[i];\n    }}\n\
                 \x20   return {up}_DATA + {up}_OFFSETS[i];\n}}\n\n#endif /* {up}_H */\n",
                comment_block(" * ", header),
                bytes_list(bytes, 12, "    "),
                ends.len(),
                ends.iter()
                    .map(|o| format!("{o}u"))
                    .collect::<Vec<_>>()
                    .join(", "),
                c_frame = t(
                    "Octets de la frame i (NULL si i est hors limites) ; *len reçoit leur nombre."
                ),
            )
        }
        Language::Rust => format!(
            "{}\n\n/// {c_data}\npub static DATA: [u8; {n}] = [\n{}\n];\n\n\
             /// {c_offsets}\npub const OFFSETS: [usize; {}] = [{}];\n\n\
             /// {c_count}\npub const FRAME_COUNT: usize = {frames};\n\n\
             /// {c_frame}\n\
             pub fn frame(i: usize) -> Option<&'static [u8]> {{\n\
             \x20   if i >= FRAME_COUNT {{\n        return None;\n    }}\n\
             \x20   Some(&DATA[OFFSETS[i]..OFFSETS[i + 1]])\n}}\n",
            comment_block("//! ", header),
            bytes_list(bytes, 12, "    "),
            ends.len(),
            ends.iter()
                .map(|o| o.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            c_count = t("Nombre de frames."),
            c_frame = t("Octets de la frame `i` (`None` si `i` est hors limites)."),
        ),
        Language::Python => format!(
            "\"\"\"\n{}\n\"\"\"\n\n# {c_data}\nDATA = bytes([\n{}\n])\n\n\
             # {c_offsets}\nOFFSETS = ({},)\n\nFRAME_COUNT = {frames}\n\n\n\
             def frame(i):\n    \"\"\"{c_frame}\"\"\"\n\
             \x20   if not 0 <= i < FRAME_COUNT:\n        raise IndexError(i)\n\
             \x20   return DATA[OFFSETS[i]:OFFSETS[i + 1]]\n",
            header.join("\n").replace("\"\"\"", "'''"),
            bytes_list(bytes, 12, "    "),
            ends.iter()
                .map(|o| o.to_string())
                .collect::<Vec<_>>()
                .join(", "),
            c_frame = t("Octets de la frame i (IndexError si i est hors limites)."),
        ),
    }
}

/// Fichiers texte recopiés tels quels (listes, BASIC, palette JASC-PAL) ;
/// les palettes binaires (MSX2, CPC Plus) deviennent du code.
fn is_text(f: &OutputFile) -> bool {
    [".txt", ".bas", ".json"]
        .iter()
        .any(|e| f.name.ends_with(e))
        || f.bytes.starts_with(b"JASC-PAL")
}

/// Générateur C/C++.
pub static CODE_C: CodeExporter = CodeExporter(Language::C);
/// Générateur Rust.
pub static CODE_RUST: CodeExporter = CodeExporter(Language::Rust);
/// Générateur Python.
pub static CODE_PYTHON: CodeExporter = CodeExporter(Language::Python);

impl Exporter for CodeExporter {
    fn id(&self) -> &'static str {
        match self.0 {
            Language::C => "code-c",
            Language::Rust => "code-rust",
            Language::Python => "code-python",
        }
    }
    fn name(&self) -> &'static str {
        match self.0 {
            Language::C => t("Code C/C++ : données natives + fonction d'accès (en-tête .h)"),
            Language::Rust => t("Code Rust : données natives + fonction d'accès (module .rs)"),
            Language::Python => t("Code Python : données natives + fonction d'accès (module .py)"),
        }
    }
    fn status(&self) -> ExportStatus {
        ExportStatus::TestedByVectors
    }
    fn description(&self) -> &'static str {
        t(
            "Les fichiers binaires de l'exporteur natif du mode sont convertis en code source : tableau \
         DATA (octets au format natif), OFFSETS (début de chaque frame puis taille totale), FRAME_COUNT \
         et une fonction frame(i) qui retourne les octets d'une frame. La description du format natif \
         est recopiée en commentaire. Compilation vérifiée par les tests (cc -std=c99 -Wall -Wextra \
         -Werror -pedantic, c++ -std=c++17, rustc, python3).",
        )
    }
    fn supports(&self, machine: &str, mode: &str) -> bool {
        base_exporter(machine, mode).is_some()
    }
    fn export(&self, ctx: &ExportContext<'_>) -> Result<ExportOutput, FormatError> {
        let base = base_exporter(ctx.machine.id, ctx.mode.id)
            .ok_or_else(|| FormatError::Unsupported(tr!("aucun exporteur natif pour ce mode")))?;
        let native = base.export(ctx)?;
        let mut header = vec![
            tr!(
                "Généré par l'éditeur de sprites rétro {} — ne pas modifier à la main.",
                env!("CARGO_PKG_VERSION")
            ),
            tr!(
                "Machine : {} — mode : {}",
                t(ctx.machine.name),
                t(ctx.mode.name)
            ),
            tr!(
                "Format natif : {} ({}, {})",
                base.name(),
                base.id(),
                base.status_for(ctx.machine.id, ctx.mode.id).label()
            ),
        ];
        header.extend(textwrap(base.description(), 90));
        let mut files = Vec::new();
        let mut manifest = vec![tr!("Données issues de l'exporteur « {} ».", base.id())];
        for f in native.files {
            if is_text(&f) {
                manifest.push(tr!("{} : fichier texte recopié tel quel", f.name));
                files.push(f);
                continue;
            }
            let offsets = native
                .records
                .iter()
                .find(|(n, _)| *n == f.name)
                .map_or_else(|| vec![0], |(_, o)| o.clone());
            let stem = f.name.replace('.', "_");
            let (ext, name) = match self.0 {
                Language::C => ("h", format!("{stem}.h")),
                Language::Rust => ("rs", format!("{stem}.rs")),
                Language::Python => ("py", format!("{stem}.py")),
            };
            let mut h = header.clone();
            h.push(tr!(
                "Fichier natif d'origine : {} ({} octets, {} frame(s))",
                f.name,
                f.bytes.len(),
                offsets.len()
            ));
            manifest.push(tr!(
                "{name} : {} octets, {} frame(s) (.{ext})",
                f.bytes.len(),
                offsets.len()
            ));
            files.push(OutputFile {
                name,
                bytes: generate(self.0, &stem, &f.bytes, &offsets, &h).into_bytes(),
            });
        }
        manifest.extend(native.manifest);
        Ok(ExportOutput {
            files,
            manifest,
            records: Vec::new(),
        })
    }
}

/// Coupe un texte en lignes d'au plus `width` caractères.
fn textwrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{ExportScope, run_export};
    use sprite_core::{Ink, Point, Project, SpriteRef, Transparency};
    use sprite_hardware::find_mode;
    use sprite_hardware::model::{default_fill, default_palette};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn project(machine: &str, mode: &str) -> Project {
        let (_, m) = find_mode(machine, mode).unwrap();
        let mut p = Project::new(
            "Démo code",
            machine,
            mode,
            default_palette(m),
            m.default_size,
            default_fill(m),
        )
        .unwrap();
        let fr = SpriteRef::new(0, 0).anim(0).frame(0);
        p.frame_mut(fr)
            .unwrap()
            .paint(Point::new(1, 1), Ink::Color(1), m.transparency);
        p.sheets[0].sprites[0].animations[0]
            .duplicate_frame(0)
            .unwrap();
        p.frame_mut(fr.anim.frame(1)).unwrap().paint(
            Point::new(2, 1),
            Ink::Color(1),
            Transparency::Mask,
        );
        p
    }

    fn tool(name: &str) -> bool {
        Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn write_all(dir: &Path, files: &[OutputFile]) {
        std::fs::create_dir_all(dir).unwrap();
        for f in files {
            std::fs::write(dir.join(&f.name), &f.bytes).unwrap();
        }
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sprite-codegen-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Octets natifs de référence (exporteur de base) pour comparaison.
    fn native(p: &Project) -> Vec<OutputFile> {
        let base = base_exporter(&p.machine, &p.mode).unwrap();
        run_export(p, base.id(), &ExportScope::Project).unwrap()
    }

    /// Les exports de programmes BASIC ne servent jamais de source aux
    /// exports de code, quel que soit leur rang dans le registre.
    #[test]
    fn base_exporter_skips_basic_programs() {
        for (machine, mode, want) in [
            ("zx-spectrum", "sw-attr8x8", "zx-linear"),
            ("cpc", "sw-mode1", "cpc-linear"),
            ("msx1", "hw-sprite", "msx1-patterns"),
            ("msx2", "hw-sprite-m2", "msx2-sprites"),
            ("msx2plus", "hw-sprite-m2", "msx2-sprites"),
            ("msx-turbo-r", "hw-sprite-m2", "msx2-sprites"),
        ] {
            assert_eq!(
                base_exporter(machine, mode).map(|e| e.id()),
                Some(want),
                "{machine}/{mode}"
            );
        }
        for m in sprite_hardware::machines() {
            for mode in m.modes {
                if let Some(b) = base_exporter(m.id, mode.id) {
                    assert!(
                        !b.is_basic_program(),
                        "{} pour {}/{}",
                        b.id(),
                        m.id,
                        mode.id
                    );
                }
            }
        }
    }

    #[test]
    fn c_and_cpp_compile_and_return_native_bytes() {
        if !tool("cc") || !tool("c++") {
            eprintln!("cc/c++ absents : compilation non vérifiée");
            return;
        }
        for (machine, mode) in [
            ("zx-spectrum", "sw-attr8x8"),
            ("c64", "hw-multicolor"),
            ("amiga-ocs", "hw-sprite"),
        ] {
            let p = project(machine, mode);
            let files = run_export(&p, "code-c", &ExportScope::Project).unwrap();
            let dir = temp(&format!("c-{machine}"));
            write_all(&dir, &files);
            let header = files.iter().find(|f| f.name.ends_with(".h")).unwrap();
            let stem = header.name.trim_end_matches(".h");
            let up = identifier(stem).to_ascii_uppercase();
            let native_file = native(&p)
                .into_iter()
                .find(|f| f.name.replace('.', "_") == stem)
                .unwrap();
            let main = format!(
                "#include <stdio.h>\n#include \"{}\"\nint main(void) {{\n  size_t len = 0;\n  const unsigned char *f = {}_frame(1, &len);\n  if (!f || {}_frame({up}_FRAME_COUNT, NULL)) return 1;\n  unsigned long sum = 0;\n  for (size_t i = 0; i < sizeof {up}_DATA; i++) sum += {up}_DATA[i];\n  printf(\"%lu %u %lu\\n\", (unsigned long)len, (unsigned){up}_FRAME_COUNT, sum);\n  return 0;\n}}\n",
                header.name,
                identifier(stem),
                identifier(stem)
            );
            std::fs::write(dir.join("main.c"), &main).unwrap();
            std::fs::write(dir.join("main.cpp"), &main).unwrap();
            let out = Command::new("cc")
                .args([
                    "-std=c99",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "main.c",
                    "-o",
                    "prog",
                ])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let out = Command::new("c++")
                .args([
                    "-std=c++17",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "main.cpp",
                    "-o",
                    "progxx",
                ])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let run = Command::new(dir.join("prog")).output().unwrap();
            let text = String::from_utf8_lossy(&run.stdout).to_string();
            let sum: u64 = native_file.bytes.iter().map(|&b| b as u64).sum();
            assert!(
                text.trim().ends_with(&format!("{sum}")),
                "{machine}: {text}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn rust_compiles_and_python_imports() {
        let p = project("cpc", "sw-mode1");
        let native_files = native(&p);
        if tool("rustc") {
            let files = run_export(&p, "code-rust", &ExportScope::Project).unwrap();
            let dir = temp("rust");
            write_all(&dir, &files);
            let module = files.iter().find(|f| f.name.ends_with(".rs")).unwrap();
            let stem = module.name.trim_end_matches(".rs");
            let nat = native_files
                .iter()
                .find(|f| f.name.replace('.', "_") == stem)
                .unwrap();
            let main = format!(
                "#[path = \"{}\"]\nmod data;\nfn main() {{\n    assert_eq!(data::FRAME_COUNT, 2);\n    assert!(data::frame(2).is_none());\n    let all: Vec<u8> = (0..data::FRAME_COUNT).flat_map(|i| data::frame(i).unwrap().to_vec()).collect();\n    assert_eq!(all.len(), {});\n    println!(\"{{}}\", all.iter().map(|&b| b as u64).sum::<u64>());\n}}\n",
                module.name,
                nat.bytes.len()
            );
            std::fs::write(dir.join("main.rs"), main).unwrap();
            let out = Command::new("rustc")
                .args(["--edition=2021", "-D", "warnings", "main.rs", "-o", "prog"])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let run = Command::new(dir.join("prog")).output().unwrap();
            assert!(run.status.success());
            let sum: u64 = nat.bytes.iter().map(|&b| b as u64).sum();
            assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), sum.to_string());
            std::fs::remove_dir_all(&dir).unwrap();
        } else {
            eprintln!("rustc absent : compilation non vérifiée");
        }
        if tool("python3") {
            let files = run_export(&p, "code-python", &ExportScope::Project).unwrap();
            let dir = temp("py");
            write_all(&dir, &files);
            let module = files.iter().find(|f| f.name.ends_with(".py")).unwrap();
            let stem = module.name.trim_end_matches(".py");
            let nat = native_files
                .iter()
                .find(|f| f.name.replace('.', "_") == stem)
                .unwrap();
            let script = format!(
                "import {stem} as m\nassert m.FRAME_COUNT == 2\nassert m.frame(0) + m.frame(1) == m.DATA\ntry:\n    m.frame(2)\n    raise SystemExit(1)\nexcept IndexError:\n    pass\nprint(m.DATA.hex())\n"
            );
            // Module généré par le test lui-même : import depuis son répertoire.
            let out = Command::new("python3")
                .args(["-c", &script])
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let hex: String = nat.bytes.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), hex);
            std::fs::remove_dir_all(&dir).unwrap();
        } else {
            eprintln!("python3 absent : import non vérifié");
        }
    }

    #[test]
    fn identifiers_are_valid() {
        assert_eq!(identifier("Démo-1.zxs"), "D_mo_1_zxs");
        assert_eq!(identifier("9lives"), "_9lives");
    }
}
