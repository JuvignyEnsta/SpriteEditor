//! Génération de la matrice de support (Markdown et LaTeX) à partir du
//! catalogue et des exporteurs : la documentation ne peut pas diverger du
//! code (`sprite-cli matrix`).
//!
//! Les textes sont produits dans la langue courante (`sprite_i18n`) : la
//! matrice des documents du dépôt, rédigés en français, se régénère avec
//! la langue française.

use crate::export::exporters;
use sprite_core::Transparency;
use sprite_hardware::machines;
use sprite_hardware::model::{ColorModel, Constraint, ModeProfile, PaletteRule};
use sprite_i18n::{t, tr};

fn colors(m: &ModeProfile) -> String {
    match m.color {
        ColorModel::Indexed {
            physical,
            max_entries,
            rule,
        } => {
            let kind = match rule {
                PaletteRule::Free => t("libres").to_owned(),
                PaletteRule::Fixed(_) => t("fixes").to_owned(),
                PaletteRule::Roles(_) => t("par rôles").to_owned(),
                PaletteRule::NickFixBias => t("libres (0–7) + bloc FIXBIAS (8–15)").to_owned(),
                PaletteRule::HalfBrite => t("dont 32 libres + 32 demi-teintes (EHB)").to_owned(),
                PaletteRule::BackgroundAndSet(sets) => {
                    tr!("(fond libre + 1 des {} jeux fixes)", sets.len())
                }
                PaletteRule::SharedThenFixed { shared, fixed } => {
                    tr!(
                        "({shared} registres communs libres + {} fixes)",
                        fixed.len()
                    )
                }
                PaletteRule::Slots(slots) if slots.windows(2).all(|w| w[0] == w[1]) => {
                    t("(registres communs à l'écran)").to_owned()
                }
                PaletteRule::Slots(_) => {
                    t("(registres communs, couleurs admises propres à chacun)").to_owned()
                }
                PaletteRule::Gtia(g) => tr!("(GTIA : {})", g.describe()),
            };
            tr!("{max_entries} {kind} parmi {}", physical.len())
        }
        ColorModel::Direct {
            r_bits,
            g_bits,
            b_bits,
            alpha,
        } => tr!(
            "direct {r_bits}-{g_bits}-{b_bits}{}",
            if alpha { " + alpha" } else { "" }
        ),
    }
}

fn transparency(t: Transparency) -> String {
    match t {
        Transparency::None => tr!("aucune"),
        Transparency::Index(i) => format!("index {i}"),
        Transparency::Mask => tr!("masque 1 bit"),
        Transparency::Alpha => tr!("alpha 8 bits"),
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
                tr!("{max} coul./bloc {}×{}", block.width, block.height)
            }
            Constraint::SpectrumAttributes => tr!("attributs 8×8 + BRIGHT"),
            Constraint::YjkGroups => tr!("groupes YJK 4×1"),
            Constraint::LinePalette { bank } => tr!("1 palette de {bank} par ligne"),
            Constraint::FillMode => tr!("remplissage : index 0 = point de gauche"),
            Constraint::Shr640Columns => tr!("sous-palette selon la colonne (x mod 4)"),
            Constraint::YjkPalette => {
                tr!("palette 16 ou YJK à Y pair ; chrominance commune par groupe 4×1")
            }
            Constraint::UniformBlockMask { block } => {
                tr!("masque par bloc {}×{}", block.width, block.height)
            }
            Constraint::BrightHalves { block } => {
                tr!(
                    "attributs {}×{} (moitié de CLUT)",
                    block.width,
                    block.height
                )
            }
            Constraint::ColorsPerSpriteLine { max } => tr!("{max} coul./ligne de sprite"),
            Constraint::SharedColorsPerBlock { block, shared, max } => tr!(
                "{max} coul./bloc {}×{} + {shared} communes",
                block.width,
                block.height
            ),
            Constraint::AppleHgrGroups => {
                tr!("un groupe de couleurs (violet/vert ou bleu/orange) par octet")
            }
            Constraint::HoldAndModify(ham) => tr!(
                "{} : {} registres de base, une composante changée par pixel",
                ham.label(),
                ham.base_entries()
            ),
            Constraint::Ef9345Characters { max, .. } => {
                tr!("{max} caractères redéfinis par sprite")
            }
            Constraint::Mosaic(l) => tr!(
                "blocs semi-graphiques {}×{} par cellule {}×{}",
                l.columns.len(),
                l.rows.len(),
                l.cell.width,
                l.cell.height
            ),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn limits(m: &ModeProfile) -> String {
    m.limits.map_or_else(
        || "—".into(),
        |l| match l.max_per_line {
            Some(n) => tr!(
                "{}, {n}/ligne{}",
                l.count_label(),
                if l.uniform_size {
                    t(", taille commune")
                } else {
                    ""
                }
            ),
            None => format!(
                "{}{}",
                l.count_label(),
                if l.uniform_size {
                    t(", taille commune")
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
    let mut s = tr!(
        "# Matrice de support\n\n> Fichier **généré** par `cargo run -p sprite-cli -- --lang fr matrix --format markdown` ; ne pas éditer à la main.\n> Statuts : prévue / spécifiée / édition fonctionnelle / export natif testé. Exports : générique, expérimental, validé par tests (vecteurs), validé par émulateur, validé sur matériel.\n\n## Modes spécifiés\n\n| Machine | Mode | Type | Écran | Ratio | Couleurs | Transparence | Taille sprite | Contraintes | Limites | Exports | Statut |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n"
    );
    for m in machines() {
        for mode in m.modes {
            let screen = mode
                .screen
                .map_or_else(|| tr!("libre"), |sz| format!("{}×{}", sz.width, sz.height));
            s.push_str(&format!(
                "| {} | {} (`{}`) | {} | {} | {}:{} | {} | {} | {} | {} | {} | {} | {} |\n",
                t(m.name),
                t(mode.name),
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
    s.push_str(t("\n## Familles et modes prévus (non vérifiés, non éditables)\n\n| Machine | Mode | Formulation du cahier | Remarque de vérification |\n|---|---|---|---|\n"));
    for m in machines() {
        for p in m.planned {
            s.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                t(m.name),
                t(p.name),
                t(p.inception_claim),
                if p.remark.is_empty() {
                    "—"
                } else {
                    t(p.remark)
                }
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
    let mut s = t("% Fichier généré par `sprite-cli matrix --format latex` : ne pas éditer.\n\\begin{longtable}{p{2.6cm}p{4.2cm}p{3.2cm}p{2.4cm}p{2.6cm}}\n\\toprule\nMachine & Mode & Couleurs & Transparence & Statut \\\\\n\\midrule\\endhead\n").to_owned();
    for m in machines() {
        for mode in m.modes {
            s.push_str(&format!(
                "{} & {} & {} & {} & {} \\\\\n",
                tex(t(m.name)),
                tex(t(mode.name)),
                tex(&colors(mode)),
                tex(&transparency(mode.transparency)),
                tex(mode.support.label())
            ));
        }
    }
    for m in machines().iter().filter(|m| m.modes.is_empty()) {
        let names: Vec<&str> = m.planned.iter().map(|p| t(p.name)).collect();
        s.push_str(&tr!(
            "{} & {} & --- & --- & prévue \\\\\n",
            tex(t(m.name)),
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
