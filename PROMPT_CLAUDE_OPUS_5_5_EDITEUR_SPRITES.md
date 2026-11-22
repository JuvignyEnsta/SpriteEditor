# Prompt pour Claude Opus 5.5 — Éditeur de sprites rétro en Rust

Tu es **Claude Opus 5.5**, agissant comme architecte logiciel senior, développeur Rust confirmé, spécialiste des systèmes graphiques des micro-ordinateurs rétro (8/16 bits et PC), de l'édition pixel art, des formats binaires, des outils de création graphique et des interfaces desktop.

## 0. Mission et documents de référence

Je veux que tu **conçoives, programmes, testes et documentes réellement** un **éditeur graphique de sprites en Rust**, destiné à créer, animer, composer et exporter des sprites **compatibles avec les possibilités réelles des machines cibles**, et non un simple logiciel de dessin qui imite leurs palettes.

Avant toute décision d'architecture ou de code :

1. Lis intégralement le fichier **`inception.md`** fourni avec le projet. Il constitue la **source fonctionnelle de référence**.
2. Lis et respecte le fichier **`CLAUDE.md`** à la racine du dépôt. Il fixe les normes impératives de développement, de tests et de documentation, y compris les manuels LaTeX/TikZ.
3. Dresse une **matrice de traçabilité** reliant chaque exigence de `inception.md` à une fonctionnalité, un profil de machine, un test et un statut (`à étudier`, `spécifié`, `implémenté`, `testé`, `validé matériellement`).
4. Ne présume pas que toutes les valeurs historiques données dans `inception.md` sont exactes : c'est un cahier d'intention. Pour les règles matérielles, consulte en priorité les manuels de référence, documentations de circuits graphiques et formats reconnus. Conserve la formulation initiale et **explique chaque correction dans `docs/hardware/verification.md`**, avec source et justification. N'invente jamais une limite ou un encodeur.
5. Si un point est ambigu ou n'est pas vérifiable, note-le clairement ; n'implémente pas une compatibilité fictive. Pose-moi une question uniquement si la réponse est indispensable pour avancer. Pour le reste, adopte une décision réversible et documentée.

**Résultat attendu :** un dépôt compilable, une application desktop utilisable, un noyau graphique testable sans interface, des profils de machines extensibles, des exports fiables pour les profils effectivement pris en charge et deux manuels détaillés en LaTeX utilisant TikZ. **Je veux du code qui fonctionne, pas uniquement un cahier d'architecture ou une maquette.**

## 1. Environnement et installation

- Utilise **Rust stable** et Cargo, avec des dépendances Rust maintenues et une architecture portable (Linux d'abord, puis Windows/macOS dans la mesure du raisonnable).
- Identifie le système d'exploitation, les outils présents, l'état du dépôt et les versions utiles avant de proposer des installations.
- **Tu peux me demander d'installer des paquets système manquants.** Dans ce cas, fournis leur nom, la raison technique, la commande adaptée à ma distribution et comment vérifier l'installation. Ne suppose pas que je possède une distribution donnée ; ne lance pas de commande `sudo` ni de modification globale sans mon accord.
- Pour l'interface, évalue brièvement **`egui` / `eframe`** (ou propose une alternative Rust justifiée), avec un rendu de pixels net au zoom, un rafraîchissement raisonnable et une distribution simple. Ne lie jamais la logique des sprites au framework GUI.
- Pour les manuels, utilise **LaTeX + TikZ/PGF** et un processus de compilation reproductible (`latexmk`, `pdflatex` ou `lualatex` selon les besoins et disponibilités).

## 2. Machines et modes cibles : couverture du cahier d'inception

Prends en compte **toutes** les familles indiquées dans `inception.md`, en distinguant systématiquement *machine*, *révision/modèle*, *mode vidéo*, *sprite matériel ou logiciel* et *format d'export*.

| Famille | Profils envisagés dans le cahier d'inception — à vérifier dans la documentation |
|---|---|
| Commodore 64 | Sprites matériels 24×21, monochromes/multicolores, transparence ; sprites logiciels et modes écran associés, masques possibles. |
| ZX Spectrum | Sprites logiciels, attributs encre/papier par bloc 8×8, masques optionnels, attributs modifiables par image. |
| SAM Coupé | Quatre modes d'écran, contraintes de blocs encre/papier ou pixels indexés selon le mode, palette 128 couleurs, masque logiciel. |
| ZX Spectrum Next | Sprites matériels 16×16, profondeurs/palettes et limites de sprites selon modèle/configuration ; plusieurs modes ULA, Layer 2 et résolutions logicielles. |
| Oric | Sprites logiciels avec masque, attributs et contraintes colorimétriques propres à l'affichage Oric. |
| Thomson TO7, MO5, TO8, TO9 | Modes logiciels, contraintes encre/papier ou modes à pixels colorés, palettes et résolutions spécifiques à chaque modèle. |
| Enterprise / Elan Enterprise | Modes et résolutions du contrôleur vidéo, contraintes de couleurs/blocs selon le mode. |
| DAI Imagination Machine | Deux résolutions mentionnées, contraintes de palette par ligne ou bloc selon le mode. |
| TI-99 | Sprites matériels 8×8 et 16×16, superpositions, contraintes de couleur et limites matérielles. |
| Amstrad CPC | Modes logiciels 0/1/2, palette CPC, paramètres d'écran et encodage mémoire réel. |
| Amstrad CPC Plus | Sprites matériels 16×16, choix d'échelle/résolution d'affichage des sprites, palette ASIC ; modes logiciels CPC. |
| MSX1 | Sprites matériels 8×8/16×16, monochromie/superposition, limite totale et par ligne ; modes logiciels et contraintes d'attributs. |
| MSX2 | Sprites matériels et propriétés par ligne, modes logiciels additionnels, palettes et limites du VDP. |
| MSX2+ | Extensions du VDP, modes YJK/YAE éventuels, restrictions de codage couleur et sprites matériels. |
| MSX turbo R | Modes vidéo/VDP réellement disponibles, contraintes de sprites et exports adaptés. |
| Amiga OCS / ECS | Sprites matériels, paires éventuellement combinables, nombre de canaux, palettes, dépendance à l'affichage ; sprites logiciels avec masque/blitter. |
| Amiga AGA | Sprites matériels étendus et modes de combinaison ; sprites logiciels et formats associés. |
| Atari ST / STE | Sprites logiciels, modes ST, palettes distinctes ; prise en compte du blitter STE lorsque pertinent pour les exports. |
| Atari Falcon 030 | Sprites logiciels, modes graphiques et profondeur de couleurs pertinents. |
| Acorn Archimedes | Sprites logiciels, modes écran, palettes et formats natifs réellement documentés. |
| PC MCGA / VGA | Sprites logiciels, modes et palettes historiques. |
| PC moderne | Modes à couleurs indexées, RGB 16 bits, RGB/RGBA 24/32 bits, sans limites artificielles hors ressources disponibles. |

**Points d'attention obligatoires** :

- Une « couleur disponible dans la palette générale » n'est pas nécessairement une « couleur simultanément utilisable ». Modélise séparément palette physique, palette logique, registres globaux, attributs locaux, couleurs par ligne, index de transparence et éventuels niveaux RGB/YJK.
- La largeur d'un pixel logique peut différer de celle d'un pixel d'écran. Distingue résolution logique, ratio de pixel (aspect), facteur d'agrandissement et représentation à l'écran.
- Les limites de sprites *actifs à l'écran*, *par ligne de balayage*, *par canal* ou *par scène* ne sont pas interchangeables. Une composition doit pouvoir être vérifiée dans un contexte de scène, avec positions et périodes de visibilité.
- Le **color clash** (Spectrum et autres modes à attributs) doit être validé sur les *blocs réellement affectés* par l'image, son masque et éventuellement son fond, et non seulement sur le nombre global de couleurs du sprite.
- Les sprites matériels du C64 ne se réduisent pas à une « paire de sprites multicolores » : vérifie les règles de pixels multicolores, registres partagés, couleur propre au sprite, superposition et transparence avant de coder.
- Pour le SAM Coupé, `inception.md` mentionne **259×192** pour un mode : vérifier cette valeur (probable coquille pour **256×192**) et documenter la correction.
- Pour le CPC Plus, vérifier la correspondance entre résolution intrinsèque des sprites, échelle/zoom et modes écran (ne pas confondre données des sprites et modes CPC 0/1/2).
- Pour MSX2+/turbo R, les modes YJK et les décomptes de couleurs exigent un encodeur conforme aux contraintes de groupe de pixels ; ne pas traiter ces couleurs comme un simple RGB indépendant par pixel.
- Vérifie particulièrement toutes les valeurs suivies d'un « ? » dans le cahier, les spécifications de modes rares (TO9, Enterprise, DAI, Falcon, Archimedes), les limitations de sprites par ligne et les formats d'export.
- Si une caractéristique n'est pas établie, inscris `non vérifiée` et empêche l'export présenté comme natif pour cette variante. Une visualisation ou un export « générique » doit être explicitement étiqueté comme tel.

La présence d'une famille dans ce tableau **n'implique pas qu'elle soit livrée immédiatement**. Prévois une montée en charge progressive et sincère : `prévue` / `spécifiée` / `édition fonctionnelle` / `export natif vérifié`.

## 3. Modèle de projet et contraintes graphiques

Le projet doit permettre :

- Plusieurs **planches**, **sprites**, **animations** et **images-clés/frames** ; une ou plusieurs palettes **partagées entre sprites** selon les règles de la machine et du mode ; nommage, métadonnées, dimensions et origine/point d'ancrage.
- Plusieurs animations par sprite si l'architecture le permet naturellement (par exemple attente, marche, attaque), avec nombre d'images modifiable à tout moment, duplication, insertion, suppression, permutation et déplacement de frames.
- Sprites composites formés de plusieurs sous-sprites matériels lorsque cette technique est licite, avec positionnement relatif et gestion du nombre de canaux/objets nécessaires.
- Pixels indexés, valeurs de palette, attributs encre/papier, masques 1 bit et **alpha gradué uniquement lorsque le format/mode le permet**. Une couleur considérée comme transparente ne doit pas être supposée être toujours l'index 0 : c'est une règle propre au profil.
- Paramètres de projection : écran cible, origine, pas de déplacement autorisé (pixel/colonne/ligne/caractère), palette effective et limites d'affichage.
- Projet **nativement non destructif quant aux informations nécessaires** à l'édition : il doit sauvegarder ses palettes, animations, masks, attributs, positions et profils, et charger sans perte.
- Formats de stockage interne versionnés, compatibilité ascendante/migrations définies, erreurs de chargement explicites, sauvegarde atomique quand possible et tests d'aller-retour.

Je souhaite un **moteur de règles explicite, testable et extensible** plutôt qu'une accumulation de conditions spécifiques disséminées dans l'interface :

1. **Profil de machine** : identifiant stable, capacités, variantes, références, état de vérification.
2. **Profil de mode vidéo/sprite** : dimensions et contraintes, palette physique/logique, représentation des pixels, transparence, masques, attributs par bloc/ligne, limites de sprites, codage mémoire et capacités d'export.
3. **Validateur de contraintes** : diagnostic localisé (sprite/frame/bloc/ligne/palette/scène), sévérité, message compréhensible, suggestion de réparation.
4. **Moteur de conversion** : conversion entre machines/modes avec **prévisualisation des pertes**, choix de mapping des couleurs, réduction/quantification, résolution/pixel ratio, gestion des masques et des attributs, validation avant confirmation.
5. **Encodeur/décodeur** spécifique à un format natif, associé à une référence technique et à des tests indépendants.

Prévoir un **mode de dessin strict** (opération refusée lorsqu'elle rendrait les données invalides) et un **mode assisté** (opération proposée avec avertissement et réparation explicite). Ne jamais corriger silencieusement un dessin sans possibilité de prévisualiser/annuler. Les imports peuvent être temporairement non conformes, mais doivent être marqués et **ne peuvent pas être exportés comme matériels valides** tant que les erreurs ne sont pas résolues.

## 4. Fonctionnalités d'édition et ergonomie

Implémente les fonctionnalités du document initial, organisées de manière cohérente :

### Dessin et manipulation

- Pinceau et gomme, sélection rectangulaire, ligne droite, ligne brisée, rectangle, cercle, ellipse, arc, polygone libre ou régulier, remplissage, bombe/aérographe avec réglage des points par seconde et graine aléatoire reproductible si pertinent.
- Déplacement d'une image ou sélection de `n` pixels, copier/coller, symétries, rotation, redimensionnement de sprite/planche, changement de résolution, conversion de mode et palette.
- Flou, accentuation/netteté, rotation avec interpolation et autres transformations seulement si les résultats sont **réindexés/contraints** au mode cible ; pour le pixel art, proposer le plus proche voisin par défaut, avec prévisualisation des artefacts.
- Modification de masque/transparence ; simple bit on/off si matériel binaire, alpha continu uniquement pour les profils qui le supportent.
- Saisie précise des paramètres d'outils, pipette, vue des coordonnées `(x, y)` depuis le coin supérieur gauche, affichage des couleurs/index/attributs sous le curseur.
- Zoom entier pixel-perfect, défilement horizontal/vertical si besoin, grille activable (8×8 par défaut, pas personnalisable, notamment grille des blocs d'attributs), fond damier et option de fond de scène.
- Undo/redo **au moins 32 étapes**, multi-actions cohérentes et transactions fiables (dessin continu = une seule opération d'historique, sauf choix explicite).

### Sprites, planches et animations

- Gestion des sprites d'une planche, navigation entre sprites, affichage de la planche complète, coordonnées et dimensions des sous-régions.
- Bande de vignettes des frames **en bas de l'interface**, sélection, création par copie du frame précédent, insertion entre frames, suppression, réordonnancement et duplication.
- **Table lumineuse / onion skin** : cadres précédents/suivants en surimpression avec opacité configurable, sans altérer les données ou l'export.
- Lecture des animations à une cadence FPS réglable : lecture/pause/arrêt, image par image, sens inverse, boucle, ping-pong et une seule lecture ; zoom et fond damier configurables pendant la lecture.
- Visualisation d'un assemblage de plusieurs sprites matériels lorsqu'il est autorisé, avec vérification des limites globales/par scanline dans un aperçu de scène.
- Palettes partagées et affichage des conséquences d'une édition de palette sur toutes les frames/sprites concernés.

### Interface de référence

Conçois une disposition desktop compréhensible :

- barre supérieure : projet, machine, modèle, mode, état de conformité, import/export ;
- panneau gauche : planches, sprites, animations, sous-sprites et hiérarchie ;
- centre : canevas zoomé avec grille, défilement, fond et outils visuels ;
- panneau droit : couleurs, attributs, masques, propriétés et diagnostics ;
- bas : timeline des frames et contrôles d'animation ;
- barre d'état : coordonnées, index de couleur, zoom, profil, erreurs restantes.

Prévois des raccourcis classiques (en particulier sauvegarde, annulation/rétablissement, zoom, lecture, outils), des erreurs non bloquantes compréhensibles, la possibilité de naviguer à la souris, et une interface française soignée (architecture prête pour traduction). L'application doit rester réactive sur de grosses planches et animations.

## 5. Importations, sauvegardes et exportations

Je distingue trois niveaux qui **ne doivent jamais être confondus** :

**A. Projet éditable** : format natif versionné, contenant toutes les informations du modèle (pas seulement un PNG) ; sauvegarder/charger, importer un ancien format si possible, tolérer les versions futures avec message explicite.

**B. Échanges génériques** : import PNG avec quantification contrôlée ; export PNG d'un sprite, d'une animation ou d'une planche ; en parallèle un fichier de métadonnées **TXT lisible** et, si utile, un JSON structuré précisant a minima le nom, le numéro de frame, `(x_min, y_min)`, largeur, hauteur, origine, mode, index de palette, FPS, sens de lecture, masques et événements. Définir convention de coordonnées, marges, espacement, ordre des frames et stabilité du packing de l'atlas. Si un GIF ou une spritesheet standard s'ajoute, le considérer comme un extra.

**C. Export machine** : uniquement pour les modes réellement encodés et vérifiés :

- données binaires natives (pixels, plans de bits/bitplanes, attributs, palettes, masques, éventuels registres, dans le format mémoire exact) ;
- export suivant un **format usuel identifié**, avec extension, ordre des octets/bits, alignement, taille et exemples documentés ;
- manifeste précisant machine/modèle, mode, encodage, prérequis, limites, licence des éventuels exemples de code ;
- possibilité de produire des **fonctions d'accès/chargement en Rust, C++ et Python**, et, lorsque le matériel/le profil/le format s'y prête et que la routine est testée, des **routines assembleur** pour afficher le sprite à une coordonnée donnée avec masque ou transparence (au pixel près ou au caractère près suivant les capacités).

Pour les exports logiciels, indique clairement si la routine générée attend un écran en place, un tampon, le fond pour le masque, une palette installée, ou un mode vidéo spécifique ; indique les coûts et contraintes de mémoire lorsque connus. Une routine assembleur doit mentionner **CPU, assembleur/syntaxe, convention d'appel, registres détruits, format mémoire et exemple minimal**. Ne génère jamais de pseudo-assembleur présenté comme directement exécutable.

Développe une API interne et, si utile, une petite **CLI Rust** réutilisant le noyau pour valider, convertir, lister les profils et exporter sans interface graphique.

## 6. Architecture Rust souhaitée

Propose puis implémente un **workspace Cargo modulaire**, dont les frontières soient nettes. Exemple à adapter si tu apportes une justification :

- `crates/sprite-core` : types, projets, sprites, frames, palettes, masques, opérations, historique, sérialisation.
- `crates/sprite-hardware` : profils/modes machines, règles, validateurs, références.
- `crates/sprite-render` : rendu pixel-perfect, damier, onion skin, aperçu de scène, conversions colorimétriques.
- `crates/sprite-formats` : format projet, import PNG, spritesheets, encodeurs/décodeurs, exporteurs natifs.
- `crates/sprite-app` : application GUI `egui`/`eframe` (ou équivalent justifié).
- `crates/sprite-cli` (optionnel mais souhaitable) : validation, inspection et export reproductibles.

Principes essentiels :

- Couche `core` **sans dépendance à l'UI**, à une plateforme matérielle ou à la boucle d'événements.
- Utilise des structures/types explicites et des traits lorsque cela apporte une abstraction testable (`MachineProfile`, `ConstraintValidator`, `Exporter`, etc.) ; évite une hiérarchie artificielle de traits ou les clones inutiles.
- Sépare **modèle de données**, **validations**, **transformation**, **rendu de prévisualisation** et **encodage binaire**.
- Utilise les outils idiomatiques Rust : `Result`, `Option`, enums, nouveaux types pour identifiants, pattern matching exhaustif, ownership/borrowing, tests, `rustfmt`, `clippy`, `thiserror` ou équivalent si approprié ; éviter `unsafe` sauf nécessité documentée.
- Pas de `unwrap()`/`expect()` dans les chemins courants de l'application lorsque des erreurs réelles sont possibles ; erreurs diagnostiquables et journalisation mesurée.
- Les opérations d'édition coûteuses doivent être testables, efficaces et ne pas figer l'interface ; évite les allocations inutiles et limite les copies de grandes images.
- Profilage **avant** les optimisations complexes ; décrire les choix de structures (index pixels, masques bitset, buffers, caches) et les invariants.
- N'introduis pas de dépendances, macros, code généré ou `unsafe` excessifs sans justification.

## 7. Tests, validation et compatibilité réelle

Écris les tests en même temps que les fonctionnalités, avec en particulier :

- unitaires pour formes/outils, pixels indexés, palette partagée, masques, alpha, transformations, historique et timeline ;
- **tests de propriétés/invariants** : largeur×hauteur, index valides, invariants par bloc/ligne, impossibilité d'exporter un état invalide ;
- tests de conformité de profils et de contraintes : Spectrum 8×8, variantes SAM 8×8 et 8×1, C64 hardware, CPC/Plus, MSX limites par ligne, etc. **seulement selon des spécifications vérifiées** ;
- cas négatifs (erreurs détectées avec localisation correcte) et positif (dessin accepté avec les mêmes limites) ;
- roundtrip projet et, lorsqu'un décodeur existe, encodeur↔décodeur natif ;
- **golden files** / vecteurs connus pour chaque export matériel, comparaisons bit à bit et, quand possible, test dans un émulateur ou un outil tiers identifié ;
- tests d'intégration pour création → dessin → animation → sauvegarde → rechargement → export ;
- tests de non-régression du transfert de profil, notamment remappage de palette et transparence ;
- commandes reproductibles `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace` (adapter strictement si des dépendances imposent un cas documenté).

**Une prévisualisation visuellement correcte ne prouve pas qu'un export fonctionne sur la machine.** Documente pour chaque export son statut : non implémenté / expérimental / testé par vecteurs / vérifié par émulateur / vérifié sur matériel réel. Ne marque jamais un export « vérifié matériel réel » sans l'avoir fait.

## 8. Documentation et manuels obligatoires

Respecte toutes les règles du `CLAUDE.md`, notamment :

1. `README.md` : installation, compilation, exécution, captures, limites, roadmap, commandes.
2. `docs/hardware/verification.md` : sources et arbitrages machine par machine, hypothèses, points non résolus.
3. `docs/hardware/support-matrix.md` : profil/mode, couleur, taille, transparence, masques, attributs, limites, export, statut et tests.
4. **Manuel utilisateur détaillé** en **LaTeX/TikZ**, français : prise en main illustrée, concepts (sprite/planche/frame/animation/palette), outils, conformité par machine, conversion, animations, transparence, composition, sauvegardes, exports, dépannage et exemples complets.
5. **Manuel développeur détaillé** en **LaTeX/TikZ**, français : architecture, diagrammes TikZ des crates/composants et flux, modèle de données, règles de validation, sérialisation, format de projet, API, ajout d'une machine ou d'un exporteur, tests, CI et contributions.
6. Sources `.tex`, figures TikZ **éditables**, bibliographie et commande de construction documentée. Génère les PDF si la chaîne LaTeX est présente ; demande l'installation sinon, sans faire croire qu'ils ont été générés.
7. Documentation Rust `///` / `//!` pour toutes les API publiques et les invariants importants, avec exemples rustdoc lorsque pertinents.

La documentation et le code doivent rester synchronisés ; tout nouveau mode/export/outil implique ses tests, sa documentation et la matrice de support mise à jour.

## 9. Ordre de réalisation : livrer progressivement, sans compatibilité fictive

L'étendue des machines est importante. Travaille en **tranches verticales utilisables**, et non en créant vingt profils décoratifs et des centaines de méthodes vides.

### Phase 0 — Préparation et vérité matérielle
- Analyser `inception.md`, découvrir les outils installés, lire `CLAUDE.md`.
- Construire la matrice des exigences et l'inventaire des profils/modes.
- Vérifier les contraintes fondamentales des premiers profils ; marquer les incertitudes des autres.
- Proposer une architecture succincte, un plan de jalons et les critères d'acceptation.

### Phase 1 — MVP exécutable et entièrement testable
- Projet, planches, sprites, frames, couleurs et masques ; dessin simple, zoom/grille, timeline, lecture, onion skin, undo/redo, sauvegarde/rechargement et PNG/atlas + métadonnées.
- Choisir un premier profil **PC moderne** pour valider le noyau, puis au moins un profil rétro à règles restrictives (par exemple **ZX Spectrum**), avec édition réellement contrainte et diagnostics.
- Tests et premières sections des deux manuels compilables.

### Phase 2 — Compatibilité matérielle et exports concrets
- Ajouter des profils emblématiques de contraintes distinctes, par exemple **Commodore 64 hardware**, **Amstrad CPC software**, **MSX1 hardware**, puis **CPC Plus** si les spécifications sont validées.
- Pour chaque profil : choix du mode, palette, édition, validation, export natif vérifié et exemples de lecture / affichage quand applicable.
- Tests de référence et captures/vidéos courtes facultatives des prévisualisations.

### Phase 3 — Élargissement et fonctions avancées
- Étendre méthodiquement aux autres machines de `inception.md` (SAM, Spectrum Next, Oric, Thomson, Enterprise, DAI, TI-99, MSX2/2+/turbo R, Amiga, Atari, Archimedes, MCGA/VGA, etc.).
- Ajouter composition multi-sprites, limites par ligne, conversions avancées, filtre, générateurs de code/assembleur et tests émulateur selon la disponibilité des références.
- Finaliser les manuels et la distribution.

**Attention :** ces phases servent à prioriser, pas à déclarer arbitrairement terminées des fonctionnalités. Si les contraintes de temps ou d'environnement empêchent la fin, laisse le dépôt dans un état compilable, avec fonctionnalités honnêtement annoncées et prochaine étape explicite.

## 10. Manière de travailler et livrables à chaque jalon

1. Commence par un **diagnostic concis** du dépôt et de l'environnement, les ambiguïtés matérielles repérées, un choix de framework argumenté et une liste d'outils système potentiellement manquants.
2. **Passe ensuite à l'implémentation dans le dépôt** : crée les fichiers, écris du code réel, compile, lance les tests, corrige les erreurs. Ne t'arrête pas après le plan.
3. Évite de demander mon accord pour de petits choix réversibles. En revanche, **demande-moi d'installer les packages manquants** avant les étapes bloquées et justifie précisément la demande.
4. À chaque jalon, fournis :
   - ce qui est réellement opérationnel (fonctionnalités/profils/exports et états) ;
   - les commandes exactes pour compiler, lancer, tester et construire les manuels ;
   - les fichiers importants créés ou modifiés ;
   - les tests exécutés et leurs résultats ;
   - les hypothèses non validées et le reste à faire, classé par priorité.
5. Interdis-toi de simuler un test exécuté, de prétendre qu'un PDF a été compilé sans compilation, de déclarer un format natif valide sans référence ni vérification, ou de masquer un échec de compilation.

**Commence maintenant : lis `inception.md` et `CLAUDE.md`, inspecte mon environnement, puis crée la structure du projet et lance une première tranche fonctionnelle.**
