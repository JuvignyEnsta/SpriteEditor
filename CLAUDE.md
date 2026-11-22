# CLAUDE.md — Directives de développement pour l'éditeur de sprites rétro

> Ce document s'applique à **toutes les contributions de Claude** au dépôt. À lire avant de modifier du code, des tests ou de la documentation.
>
> Source fonctionnelle : [`inception.md`](inception.md). Prompt de lancement : `PROMPT_CLAUDE_OPUS_5_5_EDITEUR_SPRITES.md` (si présent dans le dépôt).

## 1. Mission et principes non négociables

Développer une application **desktop en Rust** pour éditer, animer et exporter des sprites vers différentes machines, en respectant leurs **vraies** limites graphiques et matérielles.

- **Exactitude avant quantité** : une machine ou un export non vérifié n'est jamais présenté comme compatible.
- **Tranches fonctionnelles** : à chaque étape, le dépôt reste compilable et l'éditeur conserve un parcours utilisateur utilisable.
- **Code, tests et documentation ensemble** : une fonctionnalité n'est pas terminée si ses tests ou son manuel manquent.
- **Pas de compatibilité supposée** : aucune spécification matérielle inventée, aucune règle approximative cachée, aucun export factice.
- **Interface décorrélée du noyau** : un validateur ou un encodeur doit fonctionner sans GUI et, si possible, en CLI.
- Interface et manuels en **français** ; identifiants de code cohérents (préférer l'anglais) ; messages d'erreur utilisateurs compréhensibles.

## 2. Références et traçabilité

1. Lire entièrement `inception.md` avant tout choix fonctionnel.
2. Maintenir `docs/requirements/traceability.md` : exigence originale → composant → test → statut → documentation.
3. Maintenir `docs/hardware/verification.md` : machine, mode, référence technique, hypothèse, décision, date de vérification, désaccord éventuel avec `inception.md`.
4. Maintenir `docs/hardware/support-matrix.md` : machine, modèle, mode, type hardware/software, résolutions, couleurs, palette, attributs, masques/transparence, limites d'objets/par scanline, export, statut.
5. Tout ajout de machine, de mode ou de format d'export doit inclure des **tests de conformité** et une référence technique ; sinon statut `expérimental` ou `non vérifié`.
6. Les corrections du cahier d'inception sont documentées, jamais appliquées silencieusement.
7. Ne confondre ni profondeur de palette et couleurs simultanées, ni couleurs d'écran et couleurs de sprite, ni taille du sprite et facteur d'agrandissement, ni alpha et masque binaire.

## 3. Architecture Rust

Privilégier un **workspace Cargo** à dépendances orientées vers le noyau :

```text
crates/
  sprite-core/       # modèle, édition, animation, historique, projet
  sprite-hardware/   # profils de machines, capacités, validation
  sprite-render/     # rendu pixel-perfect et aperçu, sans GUI
  sprite-formats/    # stockage, imports, exports, encodeurs
  sprite-app/        # application desktop et interactions utilisateur
  sprite-cli/        # outils non interactifs (si présent)
docs/
  requirements/
  hardware/
  user-manual/
  developer-manual/
tests/
```

La structure peut évoluer si la motivation est expliquée dans `docs/developer/architecture-decisions.md` ou un ADR équivalent. Ne pas multiplier les crates par principe si un découpage plus simple suffit.

Règles :

- Éviter toute logique d'encodage machine dans les widgets de l'interface.
- Employer des types forts pour dimensions, coordonnées, index, identifiants, modes, pixels et palettes quand cela empêche les confusions.
- Préférer les `enum` aux combinaisons de booléens ambiguës.
- Exposer les opérations d'édition comme **commandes réversibles** ou transactions adaptées à undo/redo.
- Définir les invariants près des structures : dimensions, plage d'indices, transparence, attributs, nombre d'objets et limites par ligne.
- S'assurer que le fichier de projet conserve les données éditables, même si un export les dégrade.
- Les sérialisations sont **versionnées** ; prévoir les migrations et des tests de roundtrip.
- Prévoir des opérations de conversion explicites et non destructives avec prévisualisation des pertes.

## 4. Style et bonnes pratiques Rust

Suivre les conventions du **Rust API Guidelines**, de l'**édition Rust stable choisie**, du *Rust Book* et du *Rust Clippy Book* lorsque pertinents.

### Lisibilité et API

- Noms explicites en `snake_case` pour fonctions/variables/modules, `CamelCase` pour types/traits, `SCREAMING_SNAKE_CASE` pour constantes.
- Fonctions courtes avec une responsabilité claire, sans abstractions gratuites.
- Utiliser `Option` et `Result` ; propager les erreurs avec `?` et les contextualiser.
- Pas de `unwrap()` ou `expect()` sur des opérations susceptibles d'échouer dans les chemins de production. Les tests peuvent les utiliser si c'est judicieux.
- Utiliser `match` exhaustif quand il rend le traitement des variantes matériellement plus sûr.
- `unsafe` interdit par défaut ; exception possible seulement avec justification, invariants de sûreté documentés et tests dédiés.
- Pas de `clone()` inutile, de copies massives de buffers ou de recalcul complet du canevas à chaque déplacement de souris sans nécessité mesurée.
- Préférer les itérateurs et les types standard aux boucles complexes quand cela améliore la clarté ; ne pas sacrifier la lisibilité à la concision.
- Encapsuler les dépendances externes derrière des interfaces utiles et limiter leur nombre.

### Gestion des erreurs

- Erreurs structurées distinguant problème utilisateur, corruption de fichier, profil invalide, export non supporté et erreur interne.
- Les messages d'interface doivent nommer le sprite/frame/bloc/ligne et proposer une piste de correction quand possible.
- Pas d'erreur avalée (`let _ = ...`) sans commentaire justifiant une décision volontaire.
- La GUI reste réactive ; tâches longues non bloquantes, annulation/progression si pertinent.

### Documentation du code

- **Tout élément `pub` doit recevoir une documentation rustdoc `///`** décrivant son rôle, ses paramètres, unités, invariants, conditions d'erreur et, si utile, un exemple compilable.
- Ajouter des commentaires de module `//!` pour le rôle général, les choix d'architecture et les limites d'usage.
- Commenter **pourquoi** une règle matérielle ou un algorithme est correct, pas simplement paraphraser la syntaxe.
- Lorsque le code encode une règle de VDP/ULA/ASIC/blitter, mentionner une référence vérifiable dans la documentation du module ou dans `docs/hardware/verification.md`.
- Documenter **l'ordre des bits/octets**, la disposition mémoire et les conversions de palette dans chaque encodeur.
- Commenter les invariants, algorithmes complexes et compromis de performance ; supprimer les commentaires périmés.
- Fournir des exemples d'utilisation des API publiques de sérialisation, validation, conversion et export.

### Outils qualité

Avant chaque jalon, lancer si disponibles :

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```

Corriger les avertissements pertinents. Ne pas désactiver globalement `clippy` pour masquer les erreurs ; si une exception localisée est indispensable, la commenter.

## 5. Matériel rétro : règles de correction

Les contraintes doivent être respectées **à l'édition et à l'export** :

- palette de la machine, sous-palette active et registres partagés ;
- couleurs locales encre/papier, blocs de taille pertinente (8×8, 8×1, etc.) ou attributs par ligne ;
- écran, largeur/hauteur logique, ratio des pixels et dimensions des sprites ;
- transparence par index, par masque binaire ou alpha véritable (si autorisé) ;
- représentation mono/multicolore, bitplanes et pixels horizontaux regroupés ;
- canaux de sprites matériels, composition/superposition, taille et limites globales/par ligne ;
- éventuelles contraintes sur les coordonnées ou sur les routines de tracé ;
- formats de fichiers et mémoire propres à la machine.

Toute violation est retournée par un validateur avec une localisation stable et une sévérité. Le mode strict refuse l'opération ; le mode assisté propose une réparation explicite et annulable. Un export natif doit **échouer proprement** si le sprite n'est pas conforme.

Ne pas mettre arbitrairement la couleur 0 en transparence pour tous les modes ; ne pas supposer de l'alpha quand le format n'admet qu'un masque. Ne pas déclarer compatible un fichier simplement parce que les pixels ressemblent visuellement à l'écran d'origine.

## 6. Tests obligatoires

### Tests unitaires et de propriétés

- Dessin, sélection, remplissage, décalage, rotation, redimensionnement, flou/filtrage indexé, masques, gestion de palette, composition.
- Timeline, insertion/suppression/duplication/relecture d'images, FPS, ping-pong, lecture inversée, onion skin (qui ne modifie jamais les données).
- Undo/redo d'au moins 32 opérations, y compris une séquence mixte de dessins, changement de palette et frames.
- Invariants du noyau, refus des indices de couleur invalides, bornes de coordonnées, états vides et import non conforme.
- Contraintes par bloc, par ligne, par palette et par scène selon les profils implémentés.
- Sérialisation/désérialisation sans perte, y compris versions et erreurs.

### Tests d'intégration et de conformité

- Parcours complet : créer → dessiner → animer → sauvegarder → recharger → exporter → vérifier métadonnées.
- Un test positif et un test négatif pour chaque règle importante d'une machine.
- Vecteurs binaires de référence pour chaque encodeur, avec comparaison bit à bit lorsque possible.
- Validation par décodeur inverse ou émulateur quand approprié ; documenter exactement quel niveau de vérification a été obtenu.
- Tests de non-régression lors du changement de machine/mode et de la quantification de palette.
- Pour les exports en code source : vérifier compilation/syntaxe avec les outils pertinents, quand ils sont installés ; sinon mentionner explicitement l'absence de vérification.

Ne jamais écrire « tous les tests passent » sans les avoir exécutés dans l'environnement courant.

## 7. Deux manuels détaillés en LaTeX et TikZ — LIVRABLES OBLIGATOIRES

Les deux manuels doivent être de **véritables documents complets**, maintenus avec le code, et non un README copié dans un `.tex`. Leur langue est le **français**. Les fichiers sources LaTeX, les figures TikZ et les commandes de compilation doivent être fournis dans le dépôt.

### Manuel utilisateur

Emplacement conseillé : `docs/user-manual/main.tex` et `docs/user-manual/figures/*.tex`.

Inclure a minima :

1. Présentation du logiciel, installations et premier lancement, configuration, fenêtre principale.
2. Concepts : machine, mode, palette physique/logique, sprite matériel/logiciel, planche, frame, animation, masque, alpha et transparence.
3. Projet guidé : créer une planche, un sprite, choisir ses couleurs, dessiner avec outils et grilles, zoomer, manipuler des sélections.
4. Frames et animations : copier, insérer, supprimer, FPS, boucle, ping-pong, sens inverse, table lumineuse, prévisualisation et fond damier.
5. Contraintes matérielles : color clash, contraintes locales de couleurs, limites par ligne, composition hardware, diagnostics, modes strict/assisté.
6. Conversion d'une machine à l'autre et interprétation des pertes ; masques et adaptation des palettes.
7. Sauvegarde et restauration ; exports projet, PNG/atlas + TXT/JSON, exports natifs vérifiés.
8. **Tutoriels complets** adaptés aux profils réellement implémentés (au moins PC moderne et une machine rétro avec contraintes).
9. Raccourcis clavier, problèmes fréquents, sauvegarde, dépannage, glossaire et limitations connues.
10. Table des machines/modes disponibles **générée ou tenue à jour depuis la matrice de support**, avec statuts visibles.

Illustrer avec des captures **réelles de l'application quand elles sont réalisables** (ne pas inventer de captures), des schémas TikZ de blocs de couleurs, de grille, de masques et de déroulement des animations. Ajouter table des matières, figures légendées, index ou glossaire si pertinent et références croisées.

### Manuel développeur

Emplacement conseillé : `docs/developer-manual/main.tex` et `docs/developer-manual/figures/*.tex`.

Inclure a minima :

1. Objectifs, prérequis système, toolchain Rust, dépendances et étapes de build/test.
2. Organisation Cargo/workspace et **diagramme TikZ de l'architecture** montrant les dépendances entre crates.
3. **Diagrammes de classes/structures en TikZ** pour `Project`, `SpriteSheet`, `Sprite`, `Animation`, `Frame`, `Palette`, `Mask`, `MachineProfile`, `VideoMode`, `Validator`, `Exporter` (adapter aux noms effectifs, ne pas inventer des types inexistants).
4. Modèle de coordonnées, pixels indexés/RGB, palettes et attributs locaux, données composites, invariants.
5. Architecture de l'édition, transactions undo/redo, rendu, timeline et masques ; **diagrammes de séquence/flux TikZ**.
6. Moteur de profils matériels : description d'un mode, règles, diagnostic, vérification et références ; procédure complète pour ajouter une machine.
7. Sérialisation, versionnement et migration du format de projet ; spécification des exports ; bitplanes, encodage, alignements et exemples hexadécimaux validés.
8. Interfaces/API publiques avec extraits de code **qui compilent**, intégration de l'app et de la CLI.
9. Processus de test, vecteurs de référence, fixtures, émulateurs, tests de performance, CI, dépannage.
10. Procédure de contribution, ajout d'un outil graphique et d'un exporter, conventions de code, limitations et roadmap.

Les diagrammes doivent être **faits en TikZ/PGF** dans des sources lisibles et réutilisables ; éviter les images bitmap pour les diagrammes d'architecture. Les exemples de code doivent refléter la version courante du dépôt.

### Construction des manuels

- Ajouter un `Makefile` dédié ou un script `scripts/build-manuals.sh` documenté.
- Produire `docs/user-manual/main.pdf` et `docs/developer-manual/main.pdf` lorsque LaTeX est disponible, ou un répertoire de génération conventionnel (`build/docs/`).
- Documenter les packages TeX requis et les versions/compilateurs connus compatibles.
- Tester réellement la compilation LaTeX **sans erreurs**, corriger les références manquantes et vérifier les figures si les outils sont disponibles.
- Si `latexmk`/TikZ/fontes/packages manquent : **demander à l'utilisateur les installations nécessaires**, fournir les commandes, et laisser les `.tex` complets. Ne pas prétendre que les PDF existent.
- Ajouter une bibliographie ou des liens stables vers les références historiques de hardware utilisées pour les validations.

## 8. Exports et génération de code

Tout export doit :

1. Déclarer explicitement son profil machine/mode, format, contraintes et statut de vérification.
2. Valider les données et refuser clairement les états non compatibles.
3. Être déterministe et documenter les coordonnées, ordres des bits/octets, palettes, masques et mémoires.
4. Générer, pour les planches PNG, un fichier TXT avec tailles et coordonnées minimales de chaque sprite ; proposer JSON structuré pour les utilisateurs avancés.
5. Ne fournir de chargement Rust/C++/Python ou de routines assembleur que si leur syntaxe, protocole de données et hypothèses sont documentés et testables.
6. Pour l'assembleur, préciser le CPU et l'assembleur exact, le mode vidéo, les registres altérés, la convention d'appel, le masque et la granularité de positionnement.

Marquer distinctement `générique`, `expérimental`, `validé par tests`, `validé par émulateur`, `validé sur matériel`.

## 9. Collaboration et dépendances manquantes

- Inspecter d'abord l'existant (`git status`, arborescence, `rustc --version`, `cargo --version`, outils TeX disponibles) ; ne pas écraser les modifications de l'utilisateur.
- **L'utilisateur autorise les demandes d'installation de packages manquants.** Avant d'en demander un : expliquer l'usage, la nécessité, la commande proposée selon l'OS/distribution, et le test de vérification.
- Ne pas faire de `sudo`, d'installation globale, de suppression destructive ni de changement de configuration système sans approbation explicite.
- Garder une liste concise d'ADR (décisions importantes), bugs et tâches restantes.
- Réaliser le plus possible sans bloquer sur des questions secondaires. Proposer des choix par défaut réversibles et les documenter.
- En cas de blocage, laisser le dépôt en état sain et fournir précisément les fichiers/commandes pour reprendre.

## 10. Définition de « terminé » pour une fonctionnalité

Une fonctionnalité n'est terminée que si :

- elle est réellement utilisable dans l'application ou par l'API/CLI annoncée ;
- ses règles de machine sont exactes **ou son statut expérimental apparaît explicitement** ;
- ses tests appropriés existent et ont été exécutés, ou l'empêchement est indiqué ;
- son interface gère les erreurs et son état invalide ;
- sa documentation rustdoc, utilisateur et développeur est synchronisée ;
- les matrices des exigences et des profils ont été actualisées ;
- les commandes de build/test/documentation et les limitations sont rapportées fidèlement.

**Ne pas confondre progression de la roadmap avec fonctionnalité opérationnelle.**
