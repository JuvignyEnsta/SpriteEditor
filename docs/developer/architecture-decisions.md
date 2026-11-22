# Décisions d'architecture (ADR)

Format court : contexte, décision, conséquences. Les décisions sont réversibles sauf mention contraire.

## ADR-001 — Workspace Cargo à six crates

- **Contexte** : `CLAUDE.md` impose un noyau indépendant de l'interface, des validateurs et encodeurs utilisables sans GUI, et une CLI.
- **Décision** : `sprite-core` (modèle) ← `sprite-hardware` (règles) ← `sprite-render` (rendu) ← `sprite-formats` (stockage et exports) ← `sprite-cli` et `sprite-app`. Chaque crate ne dépend que des crates situées avant lui.
- **Conséquences** : le noyau se teste sans fenêtre et la CLI réutilise exactement le code de l'application. Le crate `sprite-render` reste petit, mais il isole le rendu de la logique d'export.

## ADR-002 — Interface en egui/eframe 0.33

- **Contexte** : il faut un rendu pixel net au zoom, une distribution simple (un seul binaire) et du Rust pur.
- **Décision** : egui/eframe en mode immédiat, textures filtrées au plus proche voisin, dialogues de fichiers via `rfd` (portail XDG sous Linux, sans GTK).
- **Alternatives écartées** : Iced (écosystème de widgets plus jeune pour ce type d'outil), GTK-rs (dépendance système lourde, GTK absent ici), Slint (licence et modèle déclaratif moins adaptés au canevas libre).
- **Conséquences** : le mode immédiat impose de mettre en cache la texture du canevas (clé de vue) et les miniatures (révision du document).

## ADR-003 — Valeur de pixel unique `Px = u32`

- **Contexte** : les modes indexés et les modes en couleur directe doivent partager les outils.
- **Décision** : un pixel est un `u32`, qui vaut un index de palette logique en mode indexé, ou une couleur empaquetée `0xRRGGBBAA` en mode direct. Son interprétation est donnée par le `ColorModel` du mode.
- **Conséquences** : un seul jeu d'algorithmes (tracés, remplissage, transformations). Le validateur vérifie la plage des index et la quantification. Le coût est de 4 octets par pixel, négligeable pour des sprites.

## ADR-004 — Transparence décrite par le profil

- **Décision** : `Transparency::{None, Index(n), Mask, Alpha}` est fourni par le mode. L'index 0 n'est jamais supposé transparent. Le masque interne utilise `true` pour opaque ; la convention propre à chaque export (souvent 1 = transparent pour l'AND/OR) est documentée dans l'encodeur.
- **Choix de structure** : masque en `Raster<bool>` (1 octet par pixel) plutôt qu'un bitset, pour partager les algorithmes génériques. À réviser après profilage pour les très grandes planches.

## ADR-005 — Palettes physique et logique séparées, rôles des entrées

- **Décision** : `PhysicalPalette` (couleurs que la machine sait produire) est distincte de `Palette` (entrées utilisables en même temps). `PaletteRule::{Free, Fixed, Roles}` modélise le Spectrum (palette fixe) et les registres matériels (C64 : transparent, partagé `$D025`, propre `$D027+n`, partagé `$D026`). Les couleurs propres à un sprite sont stockées dans `Sprite::own_colors`.

## ADR-006 — Historique par éditions réversibles

- **Décision** : chaque `Edit` stocke l'état avant et l'état après. Les frames utilisent un `FrameDelta` creux quand moins d'un quart des pixels change, et une copie complète sinon. Un trait est capturé au début et enregistré à la fin en une seule étape. Les `Batch` sont atomiques. La capacité minimale est de 32 étapes, 256 par défaut.
- **Conséquences** : la mémoire de l'historique reste raisonnable, et annuler ou rétablir est exact (vérifié par un test de 32 étapes mixtes).

## ADR-007 — Mode strict et mode assisté au niveau du document

- **Décision** : à la fin d'un trait ou d'une transformation, l'application compare les erreurs de conformité de la frame avant et après. En mode strict, toute erreur *nouvelle* annule l'opération. En mode assisté, l'opération est conservée, un avertissement s'affiche et une réparation est proposée (aperçu, puis étape annulable). Les erreurs déjà présentes, par exemple après un import, ne bloquent pas l'édition.

## ADR-008 — Format de projet JSON versionné

- **Décision** : une enveloppe `{format, version, generator, project}` contient les pixels en base64 (`u8`, `u32le` ou `bits`). Les migrations s'appliquent sur le JSON brut avant la désérialisation ; une version future est refusée explicitement. La sauvegarde est atomique (fichier temporaire, `fsync`, renommage).
- **Alternatives** : RON ou bincode (moins lisibles ou moins portables). Une compression pourra venir dans une version 2 du format, avec sa migration.

## ADR-009 — Catalogue statique et familles « prévues »

- **Décision** : les profils sont des `const` Rust (`&'static`). Les familles non vérifiées n'ont que des `PlannedMode`, qui gardent la formulation du cahier et une remarque de vérification ; elles ne sont pas éditables. La matrice de support et le tableau du manuel sont **générés** depuis le catalogue (`sprite-cli matrix`).

## ADR-010 — Validation du color clash par bloc aligné

- **Décision** : les contraintes par bloc sont évaluées avec le sprite aligné sur la grille des attributs (coin supérieur gauche sur une frontière de bloc), sur les pixels **opaques** uniquement. Le placement non aligné et l'interaction avec le décor relèvent de la validation de scène (jalon 2).

## ADR-011 — Conversion non destructive

- **Décision** : `convert_project` produit un nouveau projet et la liste des pertes (couleurs modifiées, palette réduite, taille adaptée, transparence perdue, ratio de pixel différent). L'interface les montre avant que l'utilisateur applique, puis enregistre une étape `Edit::Project` annulable. Le ratio de pixel n'est pas rééchantillonné.

## ADR-013 — Mode « attributs » (color clash géré comme sur la machine)

- **Contexte** : sur Spectrum, l'utilisateur veut dessiner sans jamais dépasser une encre et un papier par bloc 8×8, comme sur la machine, plutôt que de voir ses traits refusés (mode strict) ou signalés (mode assisté).
- **Décision** : un troisième `EditMode::Clash`. La couleur peinte devient l'encre du bloc et recolore les pixels d'encre ; le papier est la couleur dominante du bloc avant le trait ; BRIGHT suit la couleur peinte. La règle est calculée par `sprite_hardware::clash::resolve_attribute_clash` à partir de la frame capturée au début du trait, appliquée pendant le tracé pour l'aperçu et à la fin pour l'enregistrement (fonction idempotente, une seule étape d'historique). Ce mode est choisi par défaut pour les projets Spectrum.
- **Conséquences** : un trait ne peut plus rendre un bloc non conforme (test de propriété). Le choix « papier = couleur dominante avant le trait » est une heuristique déterministe ; une gestion explicite des attributs par bloc (pipette d'attribut, échange encre/papier) pourra compléter ce mode.
- **Affichage associé** : les cases du damier de fond prennent la taille des blocs d'attributs du mode (`ModeProfile::attribute_block`, 8×8 sur Spectrum), et un voile alterné optionnel (touche K) marque les blocs par-dessus les pixels.

## ADR-012 — Chaînes de l'interface

- **Décision provisoire** : les chaînes sont en français, directement dans le code de l'application et des diagnostics. L'extraction vers un catalogue de traduction (par exemple Fluent) est inscrite dans la feuille de route. Les identifiants de code et les codes de diagnostic (`spectrum.attr.colors`…) sont stables et en anglais.
