//! Programmes Forth générés.
//!
//! Un seul dialecte pour l'instant : le Forth Pampuk en ROM du Micronique
//! Hector HRX, MX40c et MX80c ([`hector`], ADR-082). Le programme est un
//! texte lisible (`.fth`) et une cassette d'écrans (`.for`) ; il ne contient
//! aucun code machine. Comme pour les programmes BASIC, les noms des mots
//! définis restent en français dans toutes les langues ; le programme ne
//! porte que des commentaires neutres (pile, titre), si bien que ses
//! fichiers sont identiques dans les quatre langues de l'interface.

pub mod hector;
