//! Génération de la matrice de support (Markdown et LaTeX) à partir du
//! catalogue et des exporteurs : la documentation ne peut pas diverger du
//! code (`sprite-cli matrix`).

use crate::export::exporters;
use sprite_core::Transparency;
use sprite_hardware::machines;
use sprite_hardware::model::{ColorModel, Constraint, ModeProfile, PaletteRule};

fn colors(m: &ModeProfile) -> String {
    match m.color {
        ColorModel::Indexed {
            physical,
            max_entries,
            rule,
        } => {
            let kind = match rule {
                PaletteRule::Free => "libres",
                PaletteRule::Fixed(_) => "fixes",
                PaletteRule::Roles(_) => "par rôles",
                PaletteRule::NickFixBias => "libres (0–7) + bloc FIXBIAS (8–15)",
                PaletteRule::HalfBrite => "dont 32 libres + 32 demi-teintes (EHB)",
            };
            format!("{max_entries} {kind} parmi {}", physical.len())
        }
        ColorModel::Direct {
            r_bits,
            g_bits,
            b_bits,
            alpha,
        } => format!(
            "direct {r_bits}-{g_bits}-{b_bits}{}",
            if alpha { " + alpha" } else { "" }
        ),
    }
}

fn transparency(t: Transparency) -> String {
    match t {
        Transparency::None => "aucune".into(),
        Transparency::Index(i) => format!("index {i}"),
        Transparency::Mask => "masque 1 bit".into(),
        Transparency::Alpha => "alpha 8 bits".into(),
    }
}

fn constraints(m: &ModeProfile) -> String {
    if m.constraints.is_empty() {
        return "—".into();
    }
    m.constraints
        .iter()
        .map(|c| match c {
            Constraint::ColorsPerBlock { block, max } => {
                format!("{max} coul./bloc {}×{}", block.width, block.height)
            }
            Constraint::SpectrumAttributes => "attributs 8×8 + BRIGHT".into(),
            Constraint::YjkGroups => "groupes YJK 4×1".into(),
            Constraint::LinePalette { bank } => format!("1 palette de {bank} par ligne"),
            Constraint::FillMode => "remplissage : index 0 = point de gauche".into(),
            Constraint::Shr640Columns => "sous-palette selon la colonne (x mod 4)".into(),
            Constraint::YjkPalette => {
                "palette 16 ou YJK à Y pair ; chrominance commune par groupe 4×1".into()
            }
            Constraint::UniformBlockMask { block } => {
                format!("masque par bloc {}×{}", block.width, block.height)
            }
            Constraint::BrightHalves { block } => {
                format!(
                    "attributs {}×{} (moitié de CLUT)",
                    block.width, block.height
                )
            }
            Constraint::ColorsPerSpriteLine { max } => format!("{max} coul./ligne de sprite"),
            Constraint::AppleHgrGroups => {
                "un groupe de couleurs (violet/vert ou bleu/orange) par octet".to_owned()
            }
            Constraint::HoldAndModify(ham) => format!(
                "{} : {} registres de base, une composante changée par pixel",
                ham.label(),
                ham.base_entries()
            ),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn limits(m: &ModeProfile) -> String {
    m.limits.map_or_else(
        || "—".into(),
        |l| match l.max_per_line {
            Some(n) => format!(
                "{} sprites, {n}/ligne{}",
                l.max_sprites,
                if l.uniform_size {
                    ", taille commune"
                } else {
                    ""
                }
            ),
            None => format!(
                "{} sprites{}",
                l.max_sprites,
                if l.uniform_size {
                    ", taille commune"
                } else {
                    ""
                }
            ),
        },
    )
}

fn exports(machine: &str, mode: &str) -> String {
    let v: Vec<String> = exporters()
        .iter()
        .filter(|e| e.supports(machine, mode))
        .map(|e| format!("{} ({})", e.id(), e.status_for(machine, mode).label()))
        .collect();
    if v.is_empty() {
        "—".into()
    } else {
        v.join(", ")
    }
}

/// Matrice au format Markdown.
pub fn markdown() -> String {
    let mut s = String::from(
        "# Matrice de support\n\n> Fichier **généré** par `cargo run -p sprite-cli -- matrix --format markdown` ; ne pas éditer à la main.\n> Statuts : prévue / spécifiée / édition fonctionnelle / export natif testé. Exports : générique, expérimental, validé par tests (vecteurs), validé par émulateur, validé sur matériel.\n\n## Modes spécifiés\n\n| Machine | Mode | Type | Écran | Ratio | Couleurs | Transparence | Taille sprite | Contraintes | Limites | Exports | Statut |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for m in machines() {
        for mode in m.modes {
            let screen = mode.screen.map_or_else(
                || "libre".into(),
                |sz| format!("{}×{}", sz.width, sz.height),
            );
            s.push_str(&format!(
                "| {} | {} (`{}`) | {} | {} | {}:{} | {} | {} | {} | {} | {} | {} | {} |\n",
                m.name,
                mode.name,
                mode.id,
                mode.kind.label(),
                screen,
                mode.pixel_aspect.x,
                mode.pixel_aspect.y,
                colors(mode),
                transparency(mode.transparency),
                mode.size_rule.describe(),
                constraints(mode),
                limits(mode),
                exports(m.id, mode.id),
                mode.support.label()
            ));
        }
    }
    s.push_str("\n## Familles et modes prévus (non vérifiés, non éditables)\n\n| Machine | Mode | Formulation du cahier | Remarque de vérification |\n|---|---|---|---|\n");
    for m in machines() {
        for p in m.planned {
            s.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                m.name,
                p.name,
                p.inception_claim,
                if p.remark.is_empty() { "—" } else { p.remark }
            ));
        }
    }
    s
}

fn tex(s: &str) -> String {
    s.replace('\\', "\\textbackslash{}")
        .replace('&', "\\&")
        .replace('%', "\\%")
        .replace('$', "\\$")
        .replace('#', "\\#")
        .replace('_', "\\_")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace('×', "$\\times$")
        .replace('→', "$\\to$")
        .replace('≥', "$\\geq$")
        .replace('—', "---")
}

/// Tableau LaTeX (`longtable`) des modes et familles, inclus par le manuel
/// utilisateur.
pub fn latex() -> String {
    let mut s = String::from(
        "% Fichier généré par `sprite-cli matrix --format latex` : ne pas éditer.\n\\begin{longtable}{p{2.6cm}p{4.2cm}p{3.2cm}p{2.4cm}p{2.6cm}}\n\\toprule\nMachine & Mode & Couleurs & Transparence & Statut \\\\\n\\midrule\\endhead\n",
    );
    for m in machines() {
        for mode in m.modes {
            s.push_str(&format!(
                "{} & {} & {} & {} & {} \\\\\n",
                tex(m.name),
                tex(mode.name),
                tex(&colors(mode)),
                tex(&transparency(mode.transparency)),
                tex(mode.support.label())
            ));
        }
    }
    for m in machines().iter().filter(|m| m.modes.is_empty()) {
        let names: Vec<&str> = m.planned.iter().map(|p| p.name).collect();
        s.push_str(&format!(
            "{} & {} & --- & --- & prévue \\\\\n",
            tex(m.name),
            tex(&names.join(", "))
        ));
    }
    s.push_str("\\bottomrule\n\\end{longtable}\n");
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn matrix_mentions_all_machines() {
        let md = super::markdown();
        for m in sprite_hardware::machines() {
            assert!(md.contains(m.name), "{}", m.name);
        }
        let tex = super::latex();
        assert!(tex.contains("\\begin{longtable}"));
        assert!(!tex.contains('×'));
    }
}
