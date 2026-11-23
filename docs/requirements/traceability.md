# Matrice de traçabilité des exigences

Source : `conception/inception.md`. Statuts : **à étudier**, **spécifié**, **implémenté**, **testé** (tests automatisés exécutés), **validé matériellement** (émulateur ou machine réelle, précisé dans la ligne ; aucune exigence n'est encore validée sur machine réelle).

Mise à jour : 2026-11-23 (jalon 5, en cours).

## Exigences générales (toutes machines)

| # | Exigence (cahier) | Composant | Tests | Statut | Documentation |
|---|---|---|---|---|---|
| G1 | Palette propre à chaque machine, limitée en nombre de couleurs | `sprite-hardware::model` (`PhysicalPalette`, `ColorModel`, `PaletteRule`), profils | `validate::tests::*palette*`, `catalog::tests::default_palettes_are_consistent_with_modes` | testé | verification.md, manuel utilisateur |
| G2 | Plusieurs sprites (et leurs animations) partageant une palette | `sprite-core::Project.palettes`, `Sprite.palette`, `own_colors` | `context::tests::per_sprite_colour_overrides_shared_palette` | testé | ADR-005 |
| G3 | Table lumineuse pour mettre au point l'animation | `sprite-render::render_view` (`OnionSkin`) | `sprite-render::tests::onion_skin_never_modifies_project` | testé | manuel utilisateur |
| G4 | Nombre d'images par animation modifiable à tout moment | `Edit::InsertFrame/RemoveFrame/MoveFrame`, timeline | `history::tests::*`, `animation::tests::duplicate_and_move` | testé | — |
| G5 | Animation cyclique, ping-pong ou sans répétition | `sprite-core::playback::Player`, `LoopMode` | `playback::tests::sequences`, `once_stops_and_replays` | testé | manuel utilisateur |

## Machines cibles

| # | Exigence (cahier) | Profil | Tests de conformité | Statut | Remarques |
|---|---|---|---|---|---|
| M1 | C64 hardware 24×21 mono/multicolore, transparence | `c64/hw-hires`, `c64/hw-multicolor` | `validate::tests::c64_size_is_fixed`, `index_out_of_range_detected`, `native::c64::tests::*` | validé matériellement (émulateur VICE 3.7.1) | corrections : motif `0`/`00` transparent, multicolore par sprite (verification.md) |
| M2 | C64 software, modes écran, masque | — | — | à étudier | `PlannedMode` |
| M3 | Spectrum software, masque optionnel, encre/papier 8×8, attributs changeables entre frames | `zx-spectrum/sw-attr8x8` | `validate::tests::spectrum_*`, `transparent_pixels_do_not_count`, `native::spectrum::tests::*`, `tests/workflow.rs::spectrum_full_workflow` | validé matériellement (émulateur Fuse 1.6.0) | BRIGHT commun vérifié ; clash de scène vérifié (image assemblée) |
| M4 | SAM Coupé, 4 modes, palette 128 | `sam-coupe/sw-mode1` à `sw-mode4` (attributs 8×8 et 8×1 `BrightHalves`, MODE 3 4 couleurs, MODE 4 16 couleurs) | `profiles::sam::tests::simcoupe_levels`, `native::sam::tests::*`, `validate::tests::sam_bright_halves`, `export::tests::example_programs_assemble` | validé matériellement (émulateur SimCoupe 1.2.15, mémoire et rendu) | 259×192 → 256×192 ; attribut → CLUT résolu ; MODE 3 : entrées 1/2 permutées |
| M5 | Spectrum Next hardware et software | `spectrum-next/hw-sprite-8bit`, `hw-sprite-4bit` ; ULA et Layer 2 prévus | `profiles::next::tests::identity_palette`, `native::next::tests::reference_vectors`, `export::tests::next_example_assembles` | validé matériellement pour les sprites (émulateur CSpect 4.5.1) | 128 sprites ; 64/128 = motifs 8/4 bits ; ≥ 100 par ligne |
| M6 | Oric, masque, 2 couleurs par 6 pixels, 240×200 | `oric/sw-hires` (encre/papier de la ligne, masque, cellules de 6 pixels) | `profiles::oric::tests::cells`, `native::oric::tests::reference_vector`, `export::tests::oric_example_assembles` | validé matériellement (émulateur Oricutron, Atmos) | attributs série gérés par le programme ; bit 5 = pixel de gauche (correction du manuel) |
| M7 | Thomson TO7, MO5, TO8, TO9 | `thomson-mo5/sw-attr8x1`, `thomson-to7/sw-attr8x1-to770`, `sw-attr8x1-to7`, `thomson-to8/sw-attr8x1`, `sw-bitmap4`, `sw-bitmap16`, `thomson-to9/sw-attr8x1` ; TO9 bitmap prévus | `profiles::thomson::tests::palettes`, `native::thomson::tests::*`, `export::tests::thomson_examples_assemble` | validé matériellement (émulateur dcmoto 2026.01.14) sauf TO7 8 couleurs (vecteurs) | codes `$E7DC` des modes bitmap du TO9 à établir |
| M8 | Enterprise | catalogue (prévue) | — | spécifié (partiel) | attributs 8×1 |
| M9 | DAI | catalogue (prévue) | — | à étudier | 528×240 non confirmé |
| M10 | TI-99 hardware 8×8/16×16 | `ti99/hw-sprite` (profil TMS9918 partagé) | `native::msx1::tests::*`, `export::tests::every_editable_mode_has_png_and_a_native_exporter` | testé | même VDP que le MSX1 |
| M11 | Amstrad CPC software, 27 couleurs, modes 0/1/2 | `cpc/sw-mode0/1/2` | `native::cpc::tests::*` (vecteurs modes 0/1/2), `convert::tests::cpc_to_rgba_roundtrip_is_lossless`, `tests/workflow.rs::conversion_non_regression_*` | validé matériellement (émulateur cpcec 20241224, modes 0/1/2) | 200 lignes (pas 256) |
| M12 | CPC Plus hardware 16×16, palette 4096 | `cpc-plus/hw-sprite-x1/x2/x4` | `native::cpcplus::tests::reference_vectors` | validé matériellement (émulateur cpcec, ×1/×2/×4) | « sprite mode » = agrandissement |
| M12b | CPC Plus software, modes CPC, palette 4096 | `cpc-plus/sw-mode0/1/2` ; `cpc-linear`, `cpc-asm` (ADR-032) | `export::tests::cpc_plus_software_modes_share_cpc_bytes`, `native::cpcplus::tests::reference_vectors` (`encode_inks`), `example_programs_assemble`, `sprite-verify::cpcplus::tests::sw_test_projects_are_compliant` | validé matériellement (émulateur cpcec `-m3`, modes 0/1/2, 2026-11-23) | octets du CPC, encres de l'ASIC en `&6400` ; overscan prévu |
| M13 | MSX1 hardware 8×8/16×16, 32 sprites | `msx1/hw-sprite` | `native::msx1::tests::*`, `validate::tests::msx1_sprite_size_is_global` | validé matériellement (émulateurs msxec et openMSX 19.1) | taille commune vérifiée ; limite de 4 par ligne vérifiée dans les scènes |
| M14 | MSX1 software | catalogue (prévue) | — | spécifié | pas de mode « Spectrum » |
| M15 | MSX2 hardware et software, palette 512 | `msx2/hw-sprite-m2` (contrainte une couleur par ligne, combinaison OU des scènes) | `native::msx2::tests::*`, `scene::tests::combine_warnings`, `sprite-render::tests::msx2_or_combination` | validé matériellement pour les sprites (msxec et openMSX 19.1, OU arbitré par openMSX) | EC non géré |
| M15b | MSX2 software SCREEN 5–8, palette 512 | `msx2/sw-screen5..8` ; `msx2-bitmap`, `msx2-bitmap-asm` (ADR-033) | `native::msx2_bitmap::tests::reference_vectors`, `export::tests::msx2_bitmap_roundtrip_and_palette`, `example_programs_assemble`, `sprite-verify::msx2_sw::tests::test_projects_are_compliant` | validé matériellement (openMSX 19.1, C-BIOS MSX2, 2026-11-23) | SCREEN 8 en couleur directe 3-3-2 ; modes à motifs du MSX1 prévus |
| M16 | MSX2+ | `msx2plus/sw-yjk` (contrainte `YjkGroups`, réparation `repair_yjk`), exporteurs `msx2plus-yjk`, `msx2plus-rom` | `yjk::tests::known_groups`, `validate::tests::yjk_groups`, `native::msx2plus::tests::reference_vector`, assemblage sjasmplus, `sprite-verify msx2plus` | validé par émulateur (openMSX 19.1, C-BIOS MSX2+) | pas de 16 millions ; 19 268 couleurs ; SCREEN 10/11 et sprites matériels prévus |
| M17 | MSX turbo R | `msx-turbo-r/sw-yjk` (modes du MSX2+, même V9958), exporteurs `msx2plus-yjk` et `msx2plus-rom` avec statut propre (`status_for`) | `turbo_r_shares_msx2plus_yjk_bytes_with_its_own_status`, assemblage sjasmplus, `sprite-verify turbor` (prêt, ROM système absentes) | `msx2plus-yjk` validé par tests (vecteurs) ; `msx2plus-rom` expérimental | pas de 512×512 256 c. ; SCREEN 10/11 et sprites matériels prévus |
| M17b | Enterprise 64/128 software, Nick PIXEL 2/4/16/256 couleurs | `enterprise/sw-pixel2..256` (règle `NickFixBias`) ; `ep-linear`, `ep-asm` (ADR-034) | `profiles::enterprise::tests::nick_color_bits`, `validate::tests::enterprise_fixbias_block`, `native::enterprise::tests::reference_vectors`, `export::tests::enterprise_roundtrip_palette_and_fixbias`, `convert::tests::rgba_to_enterprise_16_keeps_a_fixbias_block`, `example_programs_assemble`, `sprite-verify::enterprise::tests::*` | validé matériellement (MAME 0.264, ep128, 2026-11-23) | ATTRIBUTE 8×1 (correction du cahier), LPIXEL, entrelacé prévus |
| M17c | DAI software, 88/176/352 points, 4 et 16 couleurs | `dai/sw-352-16` … `sw-88-4` (contraintes `ColorsPerBlock` 8×1, `UniformBlockMask` 8×1) ; `dai-linear`, `dai-asm` (ADR-035) | `profiles::dai::tests::layouts`, `validate::tests::dai_fields_two_colours_and_uniform_mask`, `native::dai::tests::reference_vectors`, `export::tests::dai_roundtrip_and_registers`, `export::tests::dai_examples_assemble_as_8080`, `sprite-verify::dai::tests::test_projects_are_compliant` | validé matériellement (MAME 0.264, dai, 2026-11-23) | 528 points et modes caractères prévus (correction n° 11) ; registre changé par ligne prévu |
| M18 | Amiga OCS/ECS hardware et software | `amiga-ocs/hw-sprite`, `amiga-ocs/hw-sprite-attached` ; logiciel `sw-lores32`, `sw-lores16`, `sw-hires16` (exporteurs `amiga-planar`, `amiga-asm`) | `native::amiga::tests::*`, `native::amiga_planar::tests::reference_vectors`, `export::tests::amiga_example_assembles`, `sprite-verify amiga-sw` | validé par émulateur (FS-UAE 3.0.3, A500, Kickstart 1.3) pour les sprites et les bitplans | EHB, HAM6, routine blitter prévus |
| M19 | Amiga AGA | `amiga-aga/hw-sprite-16/32/64`, `hw-sprite-attached-16/32/64` (palette 24 bits) ; logiciel `sw-lores256` (8 bitplans) | `native::amiga::tests::aga_reference_vectors`, `profiles::amiga::aga::tests::layouts` | validé matériellement pour les sprites (émulateur FS-UAE 3.0.3, A1200) | FMODE `10` exclu |
| M20 | Atari ST / STE / Falcon | `atari-st/sw-low, sw-med`, `atari-ste/sw-low, sw-med`, `atari-falcon/sw-256, sw-tc` ; haute résolution, blitter, autres résolutions Falcon prévus | `profiles::atari::tests::palette_words`, `native::atari::tests::reference_vectors`, `export::tests::atari_example_assembles` | validé matériellement (émulateur Hatari 2.4.1 : ST TOS 1.02, STE TOS 2.06, Falcon TOS 4.04) | |
| M21 | Archimedes | `archimedes/sw-mode9`, `sw-mode12`, `sw-mode13` ; mode 15 et format Sprite RISC OS prévus | `profiles::archimedes::tests::mode13_default_palette`, `native::archimedes::tests::reference_vectors`, `export::tests::archimedes_examples_assemble` | validé matériellement (émulateur MAME 0.264, aa310, RISC OS 3.10) | pixel de gauche dans les bits faibles |
| M22 | PC MCGA / VGA | `pc-vga/sw-mode13h` (256 couleurs parmi 262 144, masque) ; VGA 12h et mode X prévus | `profiles::vga::tests::palette`, `native::vga::tests::reference_vectors`, `export::tests::vga_example_assembles` | validé matériellement (émulateur DOSBox 0.74-3) | 262 144 couleurs |
| M23 | PC moderne 65 536 / 16 millions de couleurs, sans limite | `pc-modern/rgba32, rgb24, rgb565, indexed8` | `validate::tests::direct_mode_rules`, `native::pc::tests::reference_vectors`, `tests/workflow.rs::pc_modern_workflow_with_alpha` | testé | |

## Fonctionnalités de l'éditeur

| # | Exigence (cahier) | Composant | Tests | Statut |
|---|---|---|---|---|
| F1 | Choisir sa machine cible | dialogue « Nouveau projet », `catalog` | `catalog::tests::*` | implémenté (GUI), testé (catalogue) |
| F2 | Dessin zoomé, grille (8×8 par défaut, pas réglable), damier aligné sur les blocs d'attributs | `canvas.rs`, `ViewState`, `ModeProfile::attribute_block` | `catalog::tests::attribute_blocks` ; rendu vérifié par capture | implémenté |
| F3 | Droite, ligne brisée, cercle, ellipse, arc, polygone, polygone régulier, forme de pinceau | `sprite-core::tools::shapes`, `brush` | `shapes::tests::*` (dont tests de propriétés), `brush::tests::*` | testé |
| F4 | Flouter et rendre plus net une zone | `tools::filter` (réindexé) | `filter::tests::*` | testé |
| F5 | Remplissage de zone | `tools::fill` | `fill::tests::*` | testé |
| F6 | Transparence d'un pixel (booléenne sans alpha) | `Frame::paint`, `Transparency` | `frame::tests::*`, `validate::tests::direct_mode_rules` | testé |
| F7 | Rotation avec interpolation | `transform::rotate` (plus proche voisin par défaut) | `transform::tests::rotation_never_creates_new_values` | testé ; interpolation bilinéaire réindexée non implémentée |
| F8 | Modifier la résolution d'une planche | dialogue « Redimensionner » (option planche entière), `transform::scale_nearest` | `transform::tests::resize_and_scale` | implémenté |
| F9 | Changer de machine cible | `sprite-hardware::convert` + dialogue + CLI | `convert::tests::*`, `tests/workflow.rs` | testé |
| F10 | Aérographe, points aléatoires par seconde réglables | `tools::spray` | `spray::tests::*` | testé |
| F11 | Créer une frame en recopiant la précédente | timeline, `Animation::duplicate_frame` | `animation::tests::duplicate_and_move` | testé |
| F12 | Décaler un sprite de *n* pixels | `transform::shift` + dialogue | `transform::tests::shift_wrap_and_clear` | testé |
| F13 | Coordonnées du pixel pointé depuis le coin supérieur gauche | barre d'état | — (GUI) | implémenté |
| F14 | Couleurs indexées choisies dans la palette de la machine | panneau Couleurs, dialogue d'entrée de palette | `validate::tests::*palette*` | implémenté |
| F15 | Composer un sprite avec plusieurs sprites matériels | scènes (`sprite_core::Scene`, `sprite_hardware::scene`, fenêtre Scènes) | `scene::tests::*`, `render::tests::scene_priority_first_placement_in_front` | testé (composition, limites) ; OU MSX2 / sprites attachés Amiga à faire |
| F16 | Vue par calques transparents (table lumineuse) | voir G3 | voir G3 | testé |
| F17 | Lecture : FPS, boucle, ping-pong, une fois, arrêt, image par image, sens inverse, fond tramé, zoom | `Player`, timeline, damier | `playback::tests::*` | testé (lecteur), implémenté (GUI) |
| F18 | Insérer ou supprimer une frame entre deux frames | `Edit::InsertFrame/RemoveFrame` | `history::tests::*` | testé |
| F19 | Sauvegarder/charger ; exporter dans un format usuel de la machine | `project_file`, `export`, `native::*` | `project_file::tests::*`, `export::tests::*`, `native::*::tests` | testé (vecteurs) ; Spectrum et C64 validés en émulateur |
| F20 | Annuler et rétablir sur plusieurs pas (32 ?) | `History` (≥ 32, 256 par défaut) | `history::tests::undo_redo_at_least_32_mixed_steps` | testé |
| F21 | Zoom et défilement si le sprite ne tient pas à l'écran | `ScrollArea`, bouton du milieu, Ctrl+molette | — (GUI) | implémenté |
| F22 | Utilisation à la souris | canevas (boutons gauche, droit et milieu) | — | implémenté |
| F23 | Frames affichées en bas de l'écran | timeline à vignettes | — | implémenté |
| F24 | Visualiser la planche de sprites | export `png-atlas` ; arbre du projet | `atlas::tests::*` | testé ; vue planche intégrée à la GUI à faire |
| F25 | Respecter ou non le color clash | validateur + modes strict/assisté/attributs (`clash.rs` : la couleur peinte devient l'encre du bloc 8×8) | `validate::tests::spectrum_*`, `clash::tests::*` (dont propriété `always_conformant_and_idempotent`), `document::tests::strict_mode_rejects_clash_and_assisted_accepts`, `document::tests::clash_mode_keeps_blocks_conformant` | testé |
| F26 | Planche PNG + TXT (taille et coordonnée minimale de chaque sprite) | `atlas::to_txt` / `to_json` | `atlas::tests::layout_is_stable_*`, `tests/workflow.rs` | testé |
| F27 | Fonctions de chargement Rust/C++/Python ; routines assembleur au pixel ou au caractère, avec ou sans masque | `codegen.rs` (code-c, code-rust, code-python), `asm.rs` + exporteur `zx-asm` | `codegen::tests::*` (compilation cc/c++/rustc, import python3), `export::tests::zx_asm_export_assembles`, `sprite-verify spectrum` | testé ; routine Z80 Spectrum validée en émulateur (au pixel en Y, au caractère en X, masquée) ; autres CPU à faire |
| F28 | Import PNG (complément du prompt) | `import.rs` | `import::tests::*` | testé |
| F29 | Mode strict / assisté, réparation annulable (prompt) | `document.rs`, `repair.rs` | `repair::tests::*`, `document::tests::*` | testé |
| F30 | CLI (prompt) | `sprite-cli` | essais manuels de chaque commande (jalon 1) | implémenté |
| F31 | Vérification des limites en contexte de scène (prompt) | `sprite_hardware::scene` | `scene::tests::msx1_four_per_line_ok_five_refused`, `c64_total_limit`, `spectrum_composite_clash_and_alignment`, `sam_scene_checks_clut_halves_across_sprites`, `sam_scene_with_many_indices_has_no_false_clash`, `yjk_scene_checks_groups_of_the_composite` | testé |
| F32 | Vérification en émulateur (prompt) | `sprite-verify` (Fuse, VICE) | exécution manuelle de l'outil (session graphique) | validé matériellement (émulateurs) pour Spectrum et C64 |
| F33 | Format de projet versionné avec migrations (prompt) | `project_file::migrate` (v1 → v2) | `project_file::tests::version_1_file_is_migrated` | testé |
