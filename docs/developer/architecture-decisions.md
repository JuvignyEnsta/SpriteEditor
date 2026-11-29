# Décisions d'architecture (ADR)

Format court : contexte, décision, conséquences. Les décisions sont réversibles sauf mention contraire.

## ADR-001 — Workspace Cargo à six crates (sept depuis le jalon 2)

- **Contexte** : `CLAUDE.md` impose un noyau indépendant de l'interface, des validateurs et encodeurs utilisables sans GUI, et une CLI.
- **Décision** : `sprite-core` (modèle) ← `sprite-hardware` (règles) ← `sprite-render` (rendu) ← `sprite-formats` (stockage et exports) ← `sprite-cli` et `sprite-app`. Chaque crate ne dépend que des crates situées avant lui.
- **Jalon 2** : ajout du crate outil `sprite-verify` (vérification en émulateur, hors des tests par défaut).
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

## ADR-014 — Scènes et identifiants stables de sprites (format v2)

- **Contexte** : les limites matérielles (sprites par ligne, nombre total, color clash entre sprites) ne se vérifient qu'en contexte, et les sprites composites demandent un positionnement relatif.
- **Décision** : `Project::scenes` contient des `Scene` (taille, liste ordonnée de `Placement` : sprite, animation, frame, position). L'ordre des placements donne la priorité : le placement 0 est devant, comme le sprite matériel 0. Les placements référencent les sprites par un **identifiant stable** `Sprite::id`, et non par un indice. Le format de projet passe en version 2 ; la migration v1 → v2 numérote les sprites et ajoute `scenes: []`.
- **Validation** : `sprite_hardware::scene::validate_scene` vérifie le nombre total de sprites, les sprites par ligne de balayage (le matériel compte un sprite sur toute sa hauteur, pixels transparents compris), la taille commune, l'alignement et le color clash sur l'image assemblée (écrans à attributs). Les erreurs de scène sont signalées dans le rapport mais **ne bloquent pas** l'export natif des sprites (`Report::data_errors`).
- **Composite** : une scène sert aussi à assembler un sprite composite ; elle compte ses canaux matériels. La combinaison OU du MSX2 (CC) est traitée par l'ADR-018 ; les sprites attachés de l'Amiga par l'ADR-019.

## ADR-015 — Contrainte « couleurs par ligne de sprite »

- **Décision** : `Constraint::ColorsPerSpriteLine { max }` (MSX2 mode 2) est distincte des contraintes de blocs de l'écran : elle porte sur chaque ligne d'un sprite. Deux sprites peuvent donc avoir des couleurs différentes sur une même ligne d'écran. `ModeProfile::screen_constraint` et `attribute_block` l'ignorent (pas de damier ni de clash de scène).

## ADR-016 — Générateurs de code adossés aux exports natifs

- **Décision** : les exporteurs `code-c`, `code-rust` et `code-python` exécutent le premier exporteur natif du mode et convertissent chaque fichier binaire en source : `DATA`, `OFFSETS`, `FRAME_COUNT` et `frame(i)`. Les exporteurs natifs publient pour cela le décalage de début de chaque frame (`ExportOutput::records`). Les fichiers texte (BASIC, listes, JASC-PAL) sont recopiés tels quels.
- **Vérification** : les tests compilent le code produit (C99 avec `-Wall -Wextra -Werror -pedantic`, C++17, Rust avec `-D warnings`) et l'exécutent, ou importent le module Python, puis comparent les octets aux données natives.

## ADR-017 — Vérification en émulateur automatisée

- **Décision** : un crate outil `sprite-verify`, hors des tests par défaut, car il exige une session graphique et des émulateurs. Pour le Spectrum : routine Z80 générée (`sprite_formats::asm`), assemblée par sjasmplus en `.sna`, exécutée dans Fuse et capturée par ImageMagick (`import`). Pour le C64 : `.prg` avec un chargeur 6502 assemblé à la main, exécuté dans VICE avec `-exitscreenshot` et la palette externe Pepto. La comparaison se fait pixel par pixel contre un modèle de l'écran indépendant de l'émulateur.
- **Conséquences** : les statuts « validé par émulateur » sont attachés à une version d'émulateur et à une date (`verification.md`) ; l'outil doit être relancé après toute modification de ces encodeurs. Retro Virtual Machine n'étant pas automatisable en ligne de commande, il servira à des vérifications manuelles.

## ADR-018 — Combinaison OU des sprites MSX2 (bit CC)

- **Contexte** : sur V9938, un sprite dont la ligne a CC = 1 combine ses index de couleur par OU avec les sprites plus prioritaires qu'il recouvre (3 couleurs avec deux sprites). Le comportement sur une ligne sans sprite CC = 0 n'est pas documenté et diffère entre openMSX (sprite masqué) et msxec (sprite affiché).
- **Décision** : `Placement::combine` (sérialisé seulement s'il est vrai, format v2 inchangé) et `HardwareLimits::or_combine` (vrai pour le MSX2 seul). `render_scene` applique la règle d'openMSX. Les diagnostics `scene.combine-unsupported` (machine sans OU) et `scene.combine-first` (placement en tête, sans sprite plus prioritaire) avertissent. L'export `msx2-sprites` liste dans le manifeste les plans à combiner ; le bit CC reste à poser dans la table de couleurs de la scène (il dépend du placement, pas du sprite).
- **Vérification** : `sprite-verify msx2-or` (openMSX : écran identique au rendu de scène ; msxec : écart limité aux lignes non documentées, compté à part).

## ADR-019 — Sprites attachés Amiga : mode distinct

- **Décision** : un mode `amiga-ocs/hw-sprite-attached` (16 entrées, 0 transparent, 15 couleurs partagées, 4 sprites au plus) plutôt qu'une option du mode simple : la palette, la validation et le nombre de canaux diffèrent. L'encodeur produit pour chaque frame la structure du sprite pair (bits 0–1) puis celle du sprite impair (bits 2–3, bit ATTACH).
- **Conséquences** : la conversion simple ↔ attaché passe par la conversion de mode existante (pertes affichées).

## ADR-020 — SAM Coupé MODE 4 seul, en sprite logiciel masqué

- **Contexte** : le SAM Coupé n'a pas de sprites matériels ; MODE 1/2 dépendent d'une correspondance attribut → CLUT non confirmée.
- **Décision** : seul MODE 4 (256×192, 16 couleurs parmi 128) devient éditable, avec un masque binaire par pixel. Le format `sam-linear` reprend la disposition de l'écran (quartet fort = pixel de gauche) pour qu'une routine copie les octets sans décalage ; la granularité de position est de 2 pixels (documentée). La palette physique est construite à la compilation à partir de la formule de la CLUT et vérifiée contre les niveaux de SimCoupe.

## ADR-021 — Programmes d'exemple et vérification multi-émulateurs

- **Décision** : chaque exporteur « assembleur » fournit un programme d'exemple complet (instantané `.sna`, cartouche `.rom`/`.cpr`, fichier `.sbt`) généré par `sprite_formats::asm` ; le même générateur sert à `sprite-verify`, qui exécute donc exactement ce que l'utilisateur obtient. Quand deux émulateurs sont disponibles pour une machine (msxec et openMSX), les deux sont exécutés ; un désaccord est arbitré et documenté (`verification.md`), jamais masqué.
- **Affichage isolé (jalon 4)** : tous les émulateurs tournent dans un Xephyr dédié (`capture::display`, `capture::on_display`) ; auparavant, une fenêtre de l'utilisateur au premier plan pouvait être capturée à la place de l'émulateur (constaté lors d'un essai A1200 : la capture contenait une page du navigateur, aussitôt supprimée).
- **Captures** : capture de fenêtre X11 quand l'émulateur n'a pas d'export d'écran scriptable (Fuse, cpcec, msxec, FS-UAE), capture native sinon (VICE `-exitscreenshot`, openMSX `screenshot -raw`, SimCoupe `SaveSSX`, ce dernier comparé octet par octet). Pour FS-UAE, dont la fenêtre est mise à l'échelle, deux pixels repères d'un bitplan donnent l'origine et l'échelle ; la position des sprites est donc vérifiée par rapport au décor.
- **Amiga** : le programme est un bloc d'amorçage de disquette (1 024 octets) généré par `sprite-verify` (pas encore proposé comme export utilisateur) ; il prend le contrôle de la machine après `AllocMem` et ne rend pas la main.

## ADR-022 — Atari ST : bitplans + masque, vérification par disquette AUTO

- **Décision** : format `atari-planar` calqué sur l'écran (groupes de 16 pixels, un mot de masque puis un mot par plan) pour que la routine `st_draw_masked` travaille mot à mot ; décalage de `x mod 16` à l'exécution sur 32 bits plutôt que des copies prédécalées (16 fois plus de données). Largeur multiple de 16 imposée par le profil.
- **Vérification** : la TOS disponible (1.02) ne gère pas le disque dur émulé de Hatari ; `sprite-verify` fabrique donc une disquette FAT12 de 720 Ko contenant `\AUTO\VERIF.PRG` et pilote Hatari par `hconsole` (capture `screenshot`, puis `kill`).
- **STE** : Hatari refuse le mode STE avec une TOS ≤ 1.04 ; `sprite-verify` cherche une TOS ≥ 1.06 dans `~/Emulations/Atari` (ou `ATARI_TOS_STE`) et vérifie la palette 4096 couleurs avec des niveaux impairs et une comparaison RVB stricte (une erreur d'ordre des bits décale le niveau d'un cran au moins).

## ADR-023 — Spectrum Next : deux modes de sprites, taille fixe

- **Décision** : `hw-sprite-8bit` et `hw-sprite-4bit` plutôt qu'une option, car palette (256 ou 16 entrées), index transparent (`$E3` ou 3) et capacité de la mémoire de motifs (64 ou 128) diffèrent. Taille imposée 16×16 : l'agrandissement ×2/×4/×8 et la rotation sont des attributs de placement, pas des propriétés du dessin. Les index transparents suivent la valeur par défaut du registre `$4B`, global à tous les sprites.
- **Vérification** : CSpect n'obtient pas toujours le focus à l'ouverture (mutter) ; `sprite-verify` active la fenêtre par un message `_NET_ACTIVE_WINDOW` avant d'envoyer F5, avec trois essais.

## ADR-024 — Thomson : deux banques, octet couleur conservé, dcmoto dans Xephyr

- **Format** : `thomson-linear` suit la disposition en deux banques ; la routine 6809 fait deux passes (forme puis couleur) pour ne changer de banque que deux fois par sprite. En attributs 8×1, un octet `conserver` permet de garder la couleur de fond de l'écran dans un groupe à une seule couleur ; un groupe entièrement transparent ne touche pas la banque couleur.
- **Cartouches** : le code d'une cartouche TO est en `$0000` ; vasm choisit l'adressage direct pour les étiquettes sous `$0100`, or le moniteur TO ne laisse pas DP à 0. Les appels du programme d'exemple forcent l'adressage étendu (`jsr >étiquette`) — défaut trouvé par la vérification en émulateur.
- **Vérification** : dcmoto (Windows) n'a pas de ligne de commande ; il est piloté à la souris dans un serveur X imbriqué Xephyr dédié, avec un préfixe wine jetable : aucun événement n'atteint le bureau de l'utilisateur et aucune fenêtre ne peut prendre le focus. Le clavier simulé n'atteint pas wine dans Xephyr : le TO7 d'origine (démarrage par une touche du menu) reste « validé par tests ».

## ADR-025 — Amiga AGA : un mode par largeur, vérification avec chargement disque

- **Décision** : la largeur des sprites (`FMODE`) est globale ; elle est donc une propriété du mode (`hw-sprite-16/32/64`, simple ou attaché) et non du sprite. Le code `FMODE = 10` (32 px en page mode) est exclu : WinUAE n'y lit que le premier mot de chaque long mot. La position par défaut garde le bord gauche de la fenêtre standard (`HSTART35 = $200`).
- **Vérification** : une structure de 64 pixels attachée dépasse les 1024 octets d'un bloc d'amorçage ; le bloc AGA lit donc ses données dans les secteurs suivants (`trackdisk`, `CMD_READ` par `DoIO`) avant de prendre le contrôle. Les cas éprouvent `BPLCON4` hors valeur par défaut et l'écriture 24 bits (bits forts puis LOCT) en banques 0 et 1.

## ADR-026 — Oric : sprite encre/papier, attributs laissés au programme

- **Décision** : les couleurs de l'Oric dépendent d'attributs série qui occupent chacun une cellule de 6 pixels ; les modéliser dans le dessin imposerait de réserver des cellules dans chaque ligne du sprite. Le mode `sw-hires` exporte donc un sprite à deux couleurs logiques (papier, encre) avec masque ; les attributs de ligne restent à la charge du programme (le programme d'exemple en place un en début de ligne). Le bit 6 des données est forcé à 1 pour qu'un octet du sprite ne devienne jamais un attribut.
- **Vérification** : Oricutron lit ROM et configuration à côté de son exécutable ; `sprite-verify` en utilise une copie privée (`target/verify-cache/oric/`) avec la ROM Atmos extraite du jar JOric de l'utilisateur, sans modifier son installation. La cassette est produite directement par vasm (`rorg` pour l'en-tête).

## ADR-027 — SAM MODE 1 à 3 : contrainte de moitié de CLUT, réutilisation du Spectrum

- **Décision** : contrainte `BrightHalves { block }` (deux index par bloc, de la même moitié de la palette) distincte de `SpectrumAttributes`, car sur le SAM les entrées 0 et 8 sont deux couleurs programmables distinctes. MODE 1 reprend le format et la routine Z80 du Spectrum en projetant la page écran en `&4000` ; MODE 2 reprend le principe « masque, forme, attribut, conserver » du Thomson ; MODE 3 réutilise la routine du MODE 4.
- **Vérification** : le `SaveSSX` de SimCoupe n'enregistre que la mémoire écran (il ne prouve pas la correspondance des couleurs) ; la vérification compare aussi le `SavePNG` (écran rendu) avec une CLUT personnalisée. C'est ce rendu qui a établi la permutation des entrées 1 et 2 du MODE 3, intégrée à l'encodeur.

## ADR-028 — Archimedes : programme injecté par Lua dans MAME

- **Décision** : le programme d'exemple est un binaire pour `&8000` (directement exécutable comme fichier *Absolute*). Pour la vérification, plutôt que de construire une disquette ADFS, un script Lua de MAME ouvre la ligne de commande (F12), écrit le binaire en mémoire, le relit, puis tape `Go 8000` ; la capture est la vue native de MAME (`video:snapshot()`). `-str 120` est nécessaire pour que l'écran d'avertissement de l'`aa310` ne bloque pas le script ; `-noreadconfig` et des répertoires jetables protègent la configuration de l'utilisateur.
- **Conséquences** : le mode 256 couleurs n'expose que la palette par défaut (les 16 registres « teinte » ne fournissent que les bits faibles des composantes) ; le mode 15, refusé par l'A310 émulé, reste prévu.

## ADR-029 — MSX2+ : couleur directe contrainte par groupes YJK

- **Décision** : le mode SCREEN 12 est un mode à couleur directe 5-5-5 (le dessin garde des couleurs RGB éditables) avec une contrainte `YjkGroups` validée par groupe de 4×1, plutôt qu'un mode indexé : la palette YJK dépend du groupe et ne peut pas être une palette globale. Le module `sprite_hardware::yjk` résout exactement un groupe (`solve`) ou en donne la meilleure approximation (`best`), partagé par le validateur, la réparation et l'encodeur. Le masque est par groupe (la routine Z80 écrit les 4 octets ou saute le groupe, sans relire la VRAM).
- **Vérification** : la conversion 5 → 8 bits d'openMSX n'étant pas linéaire, la cartouche de vérification écrit une ligne d'étalonnage dont la composante rouge donne la table des niveaux ; c'est cette ligne qui a révélé l'arrondi du bleu (`+ 2`), confirmé ensuite dans le code d'openMSX.

## ADR-030 — Amiga logiciel : ordre ILBM, routine 68000, programme relogeable

- **Décision** : les données d'un sprite logiciel Amiga suivent l'ordre du `BODY` d'un fichier ILBM avec masque (par ligne : plans puis masque), ce qui permet d'exporter de vrais fichiers IFF lisibles par les outils de l'époque et par Netpbm, et de vérifier l'export par un décodeur indépendant. La routine fournie est au 68000 (décalage par `lsr.l`, accès longs) plutôt qu'au blitter : plus simple à documenter et à vérifier, utilisable sur toutes les machines ; une routine blitter reste prévue. Le programme d'exemple n'emploie que l'adressage relatif au PC : le même source donne l'exécutable AmigaDOS (`-Fhunkexe`) et le binaire brut chargé par le bloc d'amorçage de vérification, donc c'est bien le programme exporté qui est vérifié.
- **Vérification** : à l'échelle 1,45 de la fenêtre FS-UAE, l'échantillonnage des pixels haute résolution était ambigu (186 écarts) ; une fenêtre de 1280 × 1024 sans bordure (échelle 2 × 4) donne 0 écart.

## ADR-031 — MSX turbo R : modes du MSX2+, statut d'export par machine

- **Décision** : le turbo R a le même VDP V9958 et la même VRAM (128 Kio) que le MSX2+ ; la machine `msx-turbo-r` réutilise donc `msx2plus::MODES` et les exporteurs `msx2plus-yjk` et `msx2plus-rom`, plutôt que de dupliquer profil et encodeurs. Elle reste une machine distincte du catalogue, pour que l'utilisateur la trouve et que son statut de vérification soit propre.
- **Statut** : `Exporter::status_for` donnait au turbo R « validé par tests (vecteurs) » pour les données et « expérimental » pour la cartouche, tant qu'elle n'avait pas été exécutée par un R800 émulé : le statut du MSX2+ ne se transmettait pas au turbo R. Depuis le 2026-11-26, la cartouche est exécutée sur FS-A1GT émulé, en Z80 et en R800 (0 pixel différent) : les deux exporteurs sont « validés par émulateur » sur les deux machines et les surcharges de `status_for` ont été retirées.
- **Décision (2026-11-26)** : le BIOS lance une cartouche en mode Z80 (relevé d'openMSX) ; la cartouche d'exemple passe en mode R800 ROM par `CHGCPU` (`YjkExample::r800`, garde sur la version du BIOS en `&002D`, sans effet sur MSX2+), pour profiter du R800 et pour que la vérification couvre ce processeur. La routine `yjk_draw` n'insère pas d'attente : le S1990 ralentit lui-même les accès au VDP depuis le R800.
- **Vérification** : `sprite-verify turbor` exécute la cartouche de vérification du MSX2+ sur la machine openMSX Panasonic FS-A1ST ou FS-A1GT. Ces machines exigent des ROM système commerciales : l'outil ne les télécharge pas. Il les cherche par SHA-1 dans `~/.openMSX/share/systemroms` (ou `$OPENMSX_SYSTEMROMS`) et les rend visibles dans le `HOME` jetable d'openMSX par un lien symbolique.

## ADR-032 — CPC Plus logiciel : exporteurs du CPC, encres de l'ASIC, cartouche

- **Décision** : les modes logiciels du CPC Plus (`sw-mode0/1/2`) ont la géométrie et le codage des octets du CPC ; seule la palette change (4096 couleurs de l'ASIC au lieu des 27 du Gate Array). Ils réutilisent donc l'encodeur `native::cpc` et la routine `cpc_draw_masked` au travers des exporteurs `cpc-linear` et `cpc-asm`, comme le turbo R réutilise les exporteurs du MSX2+ (ADR-031). Seul le traitement des encres diffère : fichier `.pal` de registres ASIC (`native::cpcplus::encode_inks`) au lieu du fichier BASIC, et cartouche `.cpr` (`asm::cpcplus_sw_example_cpr`) au lieu de l'instantané `.sna`, car il faut déverrouiller l'ASIC, ce qu'un instantané v2 ne décrit pas.
- **Vérification** : `sprite-verify cpcplus` exécute cette cartouche dans cpcec `-m3` avec des encres choisies hors des 27 couleurs du CPC, et compare l'écran entier au modèle de la mémoire écran : 0 pixel différent. Le statut « validé par émulateur » de `cpc-linear` et `cpc-asm` vaut donc aussi pour le CPC Plus.

## ADR-033 — MSX2 bitmap : SCREEN 8 en couleur directe, routine par tampon de ligne

- **Décision** : SCREEN 5, 6 et 7 sont des modes indexés (palette libre de 16 ou 4 entrées parmi 512) ; SCREEN 8, qui n'a pas de palette (chaque octet est une couleur `GGGRRRBB`), est modélisé en couleur directe 3-3-2, comme la couleur vraie du Falcon : le dessin garde des couleurs RGB et l'encodeur refuse une couleur hors des niveaux 3-3-2. Le format `msx2-bitmap` reprend le principe de `cpc-linear` (masque puis donnée par octet de VRAM), car la VRAM du V9938 ne peut être modifiée qu'octet par octet par le CPU. La routine `msx2_bmp_draw` lit chaque ligne de VRAM dans un tampon en RAM (une seule adresse de lecture par ligne), puis la réécrit masquée (une seule adresse d'écriture) : plus simple et plus rapide qu'un aller-retour d'adresse par octet. Les commandes du VDP (LMMC avec opération logique TIMP) n'ont pas été retenues : leur transparence ne porte que sur la couleur 0, pas sur un masque.
- **Vérification** : la capture brute normale d'openMSX (320×240) réduit les modes de 512 colonnes ; la cible `msx2-sw` utilise `screenshot -raw -doublesize` (640×480) et classe chaque pixel parmi les couleurs attendues, car openMSX convertit les niveaux de façon non linéaire.

## ADR-034 — Enterprise : palette FIXBIAS, application de type 5, injection Lua

- **Décision** : en 16 couleurs, les couleurs 8 à 15 de Nick ne sont pas libres : elles forment le bloc `8 × FIXBIAS + n`, commun à l'écran. Plutôt qu'une contrainte de bloc de pixels, c'est une règle de palette (`PaletteRule::NickFixBias`, diagnostic `palette.fixbias`) : les entrées 0 à 7 restent libres et la validation refuse un bloc 8–15 incohérent. Le mode 256 couleurs, dont l'octet est la couleur, est en couleur directe 3-3-2 (comme SCREEN 8 du MSX2, ADR-033) ; la permutation des bits de l'octet Nick reste confinée à l'encodeur et au profil (`nick_color`). Le programme d'exemple est une application EXOS de type 5 (format chargeable depuis cassette ou disquette) qui coupe EXOS et installe sa propre LPT, la seule façon de maîtriser FIXBIAS et la bordure qu'EXOS réécrit à chaque interruption vidéo.
- **Vérification** : faute de « quickload » dans le pilote `ep128`, la cible `enterprise` injecte le code de cette même application en `&0100` par un script Lua (comme l'Archimedes, ADR-028) et met le PC du Z80 à `&0100`. `-video none` suffit pour `video:snapshot()`. Comme la conversion des couleurs de MAME (réseau de résistances) est connue et a été confirmée par un prototype à 0 écart, la comparaison est exacte, sans classement des couleurs.

## ADR-035 — DAI : champs à masque entier, encodeur « avant-plan = premier point », 8080

- **Décision** : en 16 couleurs, un champ de 8 points porte un motif et deux couleurs ; une routine qui ne réécrirait qu'une partie du champ mélangerait les couleurs du sprite et celles du décor. La nouvelle contrainte générique `UniformBlockMask { block }` (diagnostic `block.mask`, réparation : bloc rendu opaque si au moins la moitié de ses points le sont, sinon effacé) impose donc un masque par champ entier, comme les groupes YJK (ADR-029). L'encodeur met toujours en avant-plan la couleur du premier point du champ : la règle d'extension du fond du matériel, que MAME n'émule pas, ne peut alors jamais se manifester, et le résultat est le même sur la machine et dans l'émulateur. La routine est écrite pour l'**Intel 8080** (pas d'IX, pas de DJNZ ; échange `DE`/`HL` par `XCHG`) et assemblée par `sjasmplus --i8080`, qui refuse toute instruction Z80.
- **Vérification** : comme pour l'Enterprise (ADR-034), injection Lua du programme d'exemple (binaire pour `&1000`, dans la banque A que le générateur graphique ne lit jamais) et comparaison exacte avec la palette de MAME. Le programme construit lui-même sa liste d'affichage, qui est le seul « mode vidéo » de la machine.

## ADR-036 — Amiga EHB et HAM6 : règle de palette, couleur directe contrainte, blitter

- **Décision (EHB)** : les index 32–63 de l'Extra Half-Brite n'ont pas de registre ; ils sont modélisés comme des entrées de palette **imposées** par la règle `PaletteRule::HalfBrite` (entrée `32 + n` = `(entrée n >> 1) & $777`), sur le modèle de `NickFixBias` (ADR-034). Les pixels restent des index ordinaires, ce qui conserve tous les outils indexés ; l'interface recalcule la demi-teinte en une seule édition annulable, et le validateur refuse une demi-teinte incohérente. Le fichier `.pal` ne contient que les 32 registres ; la `CMAP` de l'ILBM en contient 64 (demi-teintes exactes, voir `[amiga-ham-ehb]`).
- **Décision (HAM6)** : un pixel HAM n'est pas un index mais une couleur 12 bits dont l'accessibilité dépend du voisin de gauche. Le mode est donc en **couleur directe** (`ColorModel::Direct` 4-4-4) avec une contrainte `Constraint::HoldAndModify(HamMode)` ; les 16 registres de base sont la palette du sprite (`ColorContext::base`). Le projet conserve la couleur voulue de chaque pixel ; le codage en opérations HAM (registre, ou une composante modifiée) n'a lieu qu'à l'export, et il est déterministe (premier registre égal, sinon la seule composante qui change). Règle propre au sprite logiciel : premier pixel opaque d'un segment = couleur de base, car le décor à gauche est inconnu. `HamMode` prépare HAM8 (AGA) sans le promettre.
- **Alternative écartée** : stocker les opérations HAM (6 bits) dans les pixels. Elle aurait rendu chaque retouche dépendante de toute la ligne à droite (modifier un pixel change la couleur des suivants) et interdit les outils de dessin ordinaires.
- **Décision (blitter)** : `amiga_blit_masked` garde l'interface et le format de données d'`amiga_draw_masked` (un blit « cookie-cut » par plan sur les données au format ILBM avec masque), pour que les deux routines soient interchangeables ; le programme d'exemple exporté utilise le blitter et recopie les données en mémoire Chip.
- **Vérification** : `sprite-verify amiga-sw` exécute chaque mode logiciel avec les deux routines (12 cas) ; voir `docs/hardware/verification.md`.

## ADR-037 — Amiga HAM8 : généralisation du module `ham`

- **Décision** : HAM8 (AGA) réutilise le modèle de l'ADR-036 (couleur directe, ici 8-8-8, et contrainte `HoldAndModify(HamMode::Ham8)`, 64 registres de base). Le module `ham` est paramétré par `HamMode` (bits par composante, bits de donnée) au lieu de dupliquer les fonctions : codes couleur sur 32 bits (`$RGB` en HAM6, `$RRGGBB` en HAM8), règle « une composante modifiée » généralisée — en HAM8 seuls les 6 bits forts sont remplacés, les 2 bits faibles de la composante restent ceux du pixel de gauche, ce qui ajoute une condition d'accessibilité. La position du code de contrôle dans la valeur de pixel (bits 5–4 en HAM6, bits 1–0 en HAM8) est confinée à `HamOp::value`/`from_value`. Les fonctions `frame_row`, `base_codes` et `approximate_frame_row` remplacent quatre copies de la même extraction de ligne (validation, réparation, conversion, encodeur).
- **Décision** : le fichier `.pal` AGA garde ses 256 registres (les 64 premiers sont les registres de base) : le programme d'exemple charge la palette AGA par banques entières, comme pour `sw-lores256`.
- **Désaccord documenté** : `ilbmtoppm` (Netpbm) lit le contrôle HAM8 dans les 2 bits **forts** de la valeur, alors que Denise le lit dans les plans 1 et 2 (WinUAE, vérifié dans FS-UAE) ; la cible `amiga-sw` ne relit donc pas le `.iff` HAM8 par ilbmtoppm et le dit dans son rapport.

## ADR-038 — Mode strict : erreurs « nouvelles » par couverture de zone

- **Contexte** : le mode strict refusait un trait dès qu'un diagnostic d'erreur de la frame après le trait n'était pas **égal** à un diagnostic d'avant. Or les diagnostics de ligne ou de bloc portent un compte (pixels Hold-And-Modify inaccessibles, couleurs d'un bloc) dans leur message et leur zone : corriger une partie d'une ligne HAM fautive changeait le diagnostic et le trait était refusé, rendant l'édition impossible.
- **Décision** : `validate::new_errors(before, after)` ne retient que les erreurs non **couvertes** (`Diagnostic::covered_by` : même code, même localisation hors zone, zone incluse dans une zone déjà signalée). Une retouche à l'intérieur d'une zone déjà en erreur est acceptée, y compris si elle l'aggrave sans en sortir : compromis assumé, la zone restant signalée et réparable.

## ADR-039 — Enterprise LPIXEL et ATTRIBUTE : une entrée de LPT par ligne

- **Décision** : `profiles::enterprise::NickLayout` (mode d'affichage, pixels par octet, octets par ligne, bits de couleur) remplace les calculs à partir du seul nombre de pixels par octet. LPIXEL réutilise le format et l'encodeur de PIXEL (même codage des octets, 40 octets par ligne) ; la routine `ep_draw_masked` était déjà paramétrée par `DE` (octets par ligne), seule une variante d'adresse `ep_scr_addr40` est ajoutée.
- **Décision (ATTRIBUTE)** : les cellules sont de 8×1 à condition que chaque entrée de LPT ne couvre qu'une ligne : MAME recharge LD1 (attributs) à chaque ligne d'une entrée tandis que LD2 (motifs) avance, et le comportement de VRES sur le matériel n'est pas établi. Le programme d'exemple construit donc 256 entrées d'une ligne, ce qui rend le résultat indépendant de cette question. Comme pour le DAI (ADR-035), le sprite réécrit l'attribut des cellules qu'il couvre : contraintes `ColorsPerBlock` 8×1 (2 couleurs) et `UniformBlockMask` 8×1, position à la cellule près. L'encodeur prend le fond = couleur du premier point (déterministe) et fusionne deux index de même code, comme le validateur.
- **Disposition mémoire** : motifs en `&0000` et attributs en `&2800` (40 octets par ligne chacun), fixée par la constante `EP_ATTR_OFS` de `ep_draw_attr` et par la LPT de l'exemple.

## ADR-040 — DAI 528 points : 240 lignes, lignes de service en 88 points

- **Décision** : modes `sw-528-16` et `sw-528-4` (66 champs, 134 octets par ligne, pixels 2:3 d'après le rendu de MAME, même largeur totale que 352 points). Avec 260 lignes comme les autres modes, la liste d'affichage descendrait sous `&4000`, où le programme d'exemple est injecté ; l'éditeur retient **240 lignes** (480 balayages). La valeur coïncide avec l'infobox citée par le cahier (correction n° 11), mais c'est un choix de mémoire, documenté comme tel, et non une limite matérielle établie.
- **Décision** : les lignes de service du programme d'exemple (4 chargements de registres, bourrage jusqu'à 604 balayages) passent en résolution 88 points pour **tous** les modes (24 octets au lieu de 134 en 528 points) ; `dai_image_top()` ne dépend plus de la résolution, `dai_padding_lines` calcule le bourrage et `dai_list_bytes` la taille de la liste, contrôlée par un test (≤ `&8000` octets). Les six modes déjà vérifiés l'ont été de nouveau après ce changement.

## ADR-041 — Sinclair QL : sprites au mot près, programme relogeable lancé par le BASIC

- **Contexte** : machine ajoutée à la demande de l'utilisateur (hors cahier), émulateur sQLux fourni.
- **Décision** : modes `sw-mode4` et `sw-mode8` à palettes fixes (règle `PaletteRule::Fixed`) ; format `ql-linear` sur le modèle des bitplans entrelacés de l'Atari (mot de masque puis mot de données) et routine 68008 au **mot près** (8 ou 4 points), comme les routines à l'octet de l'Enterprise et du VGA : un décalage au point près dans un mot où les bits verts et rouges (MODE 4) ou les paires (MODE 8) sont séparés en deux octets compliquerait la routine sans changer le format. Le bit de clignotement du MODE 8 est écrit à 0 (il modifierait l'affichage de la suite de la ligne, hors du sprite).
- **Décision** : le programme d'exemple est relogeable (adressage relatif au PC) et lancé par `RESPR`/`LBYTES`/`CALL` depuis le BASIC : c'est la méthode standard de QDOS pour du code machine, et la commande de démarrage de sQLux (`--boot_cmd`) l'automatise sans fichier de démarrage ni format d'exécutable QDOS. Le programme passe en superviseur (`TRAP #0`) et masque les interruptions pour que QDOS ne redessine pas l'écran pendant la capture.

## ADR-042 — Apple IIGS : super haute résolution 320, palette unique, cc65

- **Contexte** : machine ajoutée à la demande de l'utilisateur ; ROM 01 et ROM 03 fournies.
- **Décision** : premier mode `sw-shr320` avec une seule palette (SCB à 0) : 16 couleurs parmi 4096 pour l'écran, comme les autres modes indexés libres ; les palettes par ligne (3200 couleurs) et le mode remplissage changeraient le modèle (couleurs dépendant de la ligne, voire du point précédent) et restent prévus. Le mode 640 n'est pas exposé tant que l'attribution des sous-palettes aux colonnes diffère entre MAME et la documentation d'Apple.
- **Décision** : routine en 65816 natif assemblée par **cc65** (`ca65`/`ld65`), installé à la demande pour ce besoin (vasm ne gère pas le 65816) : adresse d'écran longue en page directe (`[GS_ECRAN],Y`), données indexées par `X` dans la banque de données. Le programme d'exemple écrit NEWVIDEO avant toute écriture dans l'image : c'est l'ordre normal d'initialisation, et MAME range la mémoire autrement s'il est inversé.

## ADR-043 — Apple //e : haute résolution en 140 points logiques, vérification par l'algorithme de MAME

- **Décision** : la haute résolution est éditée en **140 points logiques de 2 points de l'écran** et 6 couleurs (noir, blanc, violet, vert, bleu, orange), avec une contrainte `AppleHgrGroups` (un groupe de couleurs par octet de 7 points) et des largeurs et positions multiples de 7 points logiques (2 octets) : c'est le modèle couramment utilisé pour dessiner en couleur sur Apple II, et il se traduit exactement en octets (points pair/impair, bit 7). Les octets qui ne portent que du noir ou du blanc gardent le bit 7 de l'écran, pour ne pas changer la couleur du décor voisin.
- **Limite** : les scènes ne vérifient ni l'alignement à 7 points ni les groupes de l'image composée (`AppleHgrGroups` n'est pas une contrainte d'écran pour `screen_constraint`) ; seul chaque sprite est contrôlé.
- **Limite acceptée** : un moniteur couleur montre des **franges** aux transitions (la couleur d'un point dépend de ses voisins dans le signal NTSC) ; l'éditeur dessine en couleurs idéales. **Aperçu NTSC** (2026-11-26) : l'algorithme de MAME vit dans `sprite_hardware::profiles::apple2` (`ntsc_render_row`, `NTSC_PALETTE`, `hgr_row_bytes`), partagé par la vérification et par le rendu de la vue (`ViewOptions::ntsc` de `sprite-render` : image de 4 colonnes par point logique, points transparents comptés noirs dans le signal et montrant le fond) ; l'application le propose par une case du panneau Affichage, pour les modes que désigne `ntsc_preview` (haute et double haute résolution). L'aperçu n'affecte ni le dessin ni les exports.
- **Vérification** : la cible `apple2` ne compare pas la capture aux couleurs de l'éditeur, mais au rendu par une **copie de l'algorithme de MAME** (`double_7_bits`, bit 7, `artifact_color_lut[0]`) de la mémoire attendue : la comparaison est exacte et établit que les octets écrits sont les bons ; un test unitaire établit séparément que l'intérieur des aplats a les couleurs de l'éditeur.

## ADR-044 — Apple //e : basse, double basse et double haute résolution

- **Décision** : la basse résolution (`sw-lgr`, 40×48) et la double basse (`sw-dlgr`, 80×48) sont éditées en **blocs** de 16 couleurs, sans contrainte : chaque bloc est un quartet indépendant. En double basse, l'encodeur stocke dans la mémoire auxiliaire la couleur tournée d'un bit vers la droite, ce que MAME défait à l'affichage ; le fichier `a2-lores` contient donc directement les octets de l'écran.
- **Décision** : la double haute résolution (`sw-dhgr`) est éditée en **140 points logiques de 4 points de l'écran** et 16 couleurs, avec largeur et position multiples de 7 points logiques (2 colonnes, une colonne auxiliaire et une principale, colonne paire pour garder la phase des couleurs). Le motif d'une couleur `c` est `rotr4(c)` : déduit de l'algorithme de MAME (phase 80 colonnes), établi par le test `dhgr_patterns_give_their_colour` puis par la capture.
- **Décision** : les routines 6502 atteignent la mémoire auxiliaire par **`80STORE` + `PAGE2`** (avec `HIRES` pour la page haute résolution) et non par `RAMRD`/`RAMWRT` : seule la page de l'écran bascule, si bien que la routine lit et écrit l'écran auxiliaire (`AND` masque, `OR` données) tout en lisant le sprite dans la mémoire principale. Elles laissent `80STORE` actif.
- **Limite acceptée** : MAME affiche la basse résolution en blocs nets (« Lores artifacts » coupé par défaut) ; un moniteur réel montre des franges en basse résolution, que l'éditeur ne modélise pas.

## ADR-045 — MSX2+ et turbo R : sprites matériels du MSX2 partagés

- **Contexte** : le V9958 a les sprites du V9938 sans changement ; le MSX2+ et le turbo R n'offraient que SCREEN 12.
- **Décision** : le mode `hw-sprite-m2` devient une constante publique `msx2::HW_SPRITE_M2`, reprise dans `msx2plus::MODES` (que le turbo R partage) : même identifiant de mode, mêmes règles, même palette par défaut. Les exporteurs `msx2-sprites` et `msx2-rom` acceptent les trois machines (`is_msx2_family`) et produisent les mêmes octets ; pas de statut propre par machine, puisque la cartouche a été exécutée sur les trois.
- **Vérification** : les cibles `msx2plus` et `turbor` enchaînent SCREEN 12 et les cartouches de `msx2` et `msx2-or`, généralisées par machine (`run_machine`, `run_or_machine`, captures openMSX sur C-BIOS MSX2+ et sur FS-A1GT).
- **Complément (2026-11-28)** : les modes bitmap SCREEN 5 à 8 suivent le même chemin : constantes `msx2::SCREEN5`…`SCREEN8` reprises par `msx2plus::MODES`, exporteurs `msx2-bitmap` et `msx2-bitmap-asm` ouverts par `is_msx2_family`, vérification `msx2_sw::run_machine` ajoutée aux cibles `msx2plus` et `turbor` (`with_msx2_modes`). La cartouche n'écrit pas R#25 : le YJK est coupé au lancement d'une cartouche sur les deux BIOS vérifiés.
- **Suite** : SCREEN 10/11 (YJK + palette), voir ADR-046.

## ADR-046 — SCREEN 10/11 : couleur directe, palette de base et masque qui préserve la chrominance

- **Décision** : un seul mode `sw-yae` pour SCREEN 10 et SCREEN 11, qui ont le même registre (R#25 = `&18`), la même mémoire et le même affichage ; ils ne diffèrent que par les instructions graphiques du BASIC, que l'éditeur ne produit pas.
- **Décision** : couleur directe 5-5-5 (comme SCREEN 12) avec la contrainte `Constraint::YjkPalette` ; la palette du sprite donne les 16 couleurs de palette (codes 3-3-3), sur le modèle des registres de base Hold-And-Modify (ADR-036) : `ModeProfile::base_palette` donne leur palette physique (`Rgb` 3-3-3, distincte de celle des pixels) et le panneau de l'application les présente comme les registres HAM (`DirectPalette`). Un pixel est de palette si sa couleur égale exactement une entrée (première égale), sinon YJK (Y pair). Les couleurs de palette, hors de la grille 5 bits, sont admises par `ColorContext::quantize`, le validateur et la réparation (`ColorContext::direct_palette`).
- **Décision (masque)** : groupe contenant un pixel YJK → entièrement opaque (sa chrominance est écrite) ; groupe de pixels de palette → masque `&07` par pixel : la routine `msx2_bmp_draw` (lecture, AND, OR, écriture) garde les bits de chrominance de l'écran, si bien que le décor YJK du groupe ne change pas de couleur. Le format est celui de `msx2-bitmap` en SCREEN 8 ; la cartouche `msx2_bmp_example_rom` reçoit `r25: Some(&18)`.
- **Décision (édition)** : les pixels de palette étant stockés par leur couleur, modifier une entrée recolore les pixels de cette couleur dans les sprites qui partagent la palette (`yae::recolor`, un `Edit::Batch` annulable).
- **Alternative écartée** : un modèle indexé étendu (index 0–15 + couleurs YJK). Il aurait demandé un nouveau type de pixel dans tout l'éditeur ; la couleur directe réutilise le rendu, les outils et la conversion.
- **Limite** : les scènes ne vérifient pas la règle des groupes (`YjkPalette` n'est pas une contrainte d'écran : elle dépend de la palette de chaque sprite).

## ADR-047 — Apple IIGS : palette par ligne en mode indexé à 256 entrées

- **Décision** : le mode `sw-shr320-scb` est **indexé à 256 entrées** (entrée = palette × 16 + couleur, les 16 palettes du VGC mises bout à bout) avec la contrainte `Constraint::LinePalette { bank: 16 }` : tous les points opaques d'une ligne ont le même `index / 16`. Le modèle indexé garde tous les outils (pinceau, remplissage, palette) ; la palette d'une ligne se lit directement sur ses index.
- **Décision** : la règle est une contrainte d'**écran** (`screen_constraint`) : deux sprites sur une même ligne d'une scène doivent employer la même palette, puisque le SCB vaut pour toute la ligne.
- **Décision (export)** : chaque ligne des données commence par son numéro de palette, `$FF` pour une ligne entièrement transparente ; la routine `gs_draw_scb` écrit le SCB (palette, mode 320, ni remplissage ni interruption) des lignes non vides. Le décor de ces lignes prend la palette du sprite : c'est le matériel, que le manifeste et les manuels signalent.
- **Décision (conversion)** : les 16 palettes sont construites à partir des lignes (classes de lignes consécutives, coupe médiane par classe, réaffectation de chaque ligne à sa palette la plus fidèle, quatre itérations au plus) ; chaque ligne convertie prend sa palette la plus fidèle (`line_palette::best_bank`).
- **Écarté** : les images « 3200 couleurs » (palettes rechargées pendant le balayage) ; elles dépendent d'une routine synchronisée sur le faisceau et non d'un mode du VGC.

## ADR-048 — Apple IIGS : mode remplissage, l'index 0 comme point de remplissage

- **Décision** : le mode `sw-shr320-fill` garde le modèle indexé (16 couleurs, palette 0) ; l'index **0** y est un point de remplissage, comme dans la mémoire vidéo : `fill::display_colors` calcule la couleur affichée de gauche à droite, et `render_frame` (vue, onion skin, scènes, atlas) comme la conversion l'emploient. Les outils de dessin ne changent pas : peindre l'index 0 crée un aplat qui prolonge la couleur de gauche.
- **Décision (règle)** : contrainte propre au sprite `Constraint::FillMode` (comme Hold-And-Modify, hors `screen_constraint`) : le premier point opaque d'une suite ne vaut pas 0 (`fill.start`), son voisin de gauche étant le décor ; réparation : premier index non nul à sa droite dans la suite (l'aplat garde sa couleur), sinon 1. Une frame neuve est remplie de l'index 1 (`default_fill`) ; conversion et import réservent l'entrée 0 et n'emploient pas l'index 0 (`fill::quantize_explicit`).
- **Décision (export)** : format `.gsc` et routine `gs_draw_scb` des palettes par ligne (ADR-047), octet de ligne `$20` : aucune nouvelle routine.
- **Constat** : en tête de ligne, MAME 0.264 remplit avec `fillmode_init[SCB & $1F]` (couleur 2 pour la palette 0, couleur `n` sinon), règle issue de tests sur matériel selon son commentaire ; la vérification l'applique au fond, l'éditeur n'en dépend pas puisqu'il interdit un 0 en tête de suite.
- **Non proposé** : remplissage combiné aux palettes par ligne (un mode de plus, sans demande).

## ADR-049 — Apple IIGS : mode 640, répartition d'Apple et règle portant sur la couleur

- **Contexte** : MAME 0.264 (et sa version actuelle) attribue au point k d'un octet les entrées `4k` à `4k + 3` ; la documentation d'Apple (table 4-21 du *Hardware Reference*), Clemens et KEGS attribuent 8–11, 12–15, 0–3, 4–7. L'ADR-042 avait différé le mode pour ce désaccord.
- **Décision** : l'éditeur suit **Apple** (trois sources indépendantes de MAME contre une). La vérification dans MAME porte sur ce qui ne dépend pas du désaccord : avec la palette standard de QuickDraw II (sous-palettes paires égales, impaires égales), les deux répartitions donnent la même image et la comparaison est exacte (octets, positions, SCB) ; un second cas à palette distincte mesure l'écart (28 800 points). Les exports de ce mode portent le statut « validé par tests (vecteurs) » (`status_for`) : aucun émulateur exécuté ne confirme la répartition retenue.
- **Décision (modèle)** : la règle `Shr640Columns` porte sur la **couleur** (code de l'entrée), pas sur l'index : un point est valide si sa couleur figure dans la sous-palette de sa colonne, et l'export écrit la position de cette couleur (`shr640_value`). C'est ce que le matériel affiche ; avec la palette standard, noir et blanc vont partout, et une frame neuve (index 0, noir) est conforme. Une règle sur l'index aurait rendu toute frame neuve invalide dans trois colonnes sur quatre.
- **Suite possible** : vérification de la répartition dans un émulateur qui la suit (KEGS/GSplus ou Clemens, non installés), ou sur matériel.

## ADR-050 — Export de programmes BASIC : exporteurs par famille, binaire relogeable vérifié, options

- **Contexte** : demande de l'utilisateur (2026-11-28) d'exporter des programmes BASIC (routine en `DATA` et appel machine, extension du BASIC, BASIC moderne, et instructions natives de sprites), machine par machine ; proposition et décisions dans `docs/requirements/proposition-export-basic.md`.
- **Décision** : un **exporteur par machine et par famille** dans le registre existant (`cpc-basic`, `cpc-basic-ext`, …), plutôt qu'une commande dédiée : listés par `sprite-cli exporters`, disponibles dans l'application, avec statut et manifeste comme les autres. Module `basic` : numérotation (`Program`), lignes `DATA` à somme de contrôle (`data_payloads`), choix hexadécimal/décimal par **comparaison de la taille des deux programmes** (`DataFormat`, option `data`).
- **Décision (options)** : `Exporter::options()` déclare les options acceptées ; `run_export_with` refuse une option inconnue ; `sprite-cli export --opt clé=valeur` (répétable) et `sprite-cli exporters --options` ; le manifeste les recopie. Les exporteurs existants n'en ont aucune.
- **Décision (code machine)** : le BASIC charge des **octets**, sans assembleur au moment de l'export. Le binaire est donc constant dans le code (assemblé en `ORG 0`) avec la liste de ses opérandes absolus à reloger ; un test l'assemble avec sjasmplus à une autre adresse et compare (garantie que constantes et source ne divergent pas). Le préambule réutilise les routines déjà validées des exports `*-asm`.
- **Décision (vérification)** : chaque export BASIC est exécuté par l'émulateur de la machine, à partir de son conteneur chargeable (disquette `.dsk` pour le CPC, écrite par `native::cpc_dsk`), avec des lignes de vérification ajoutées au programme exporté sans exemple ; comparaison point par point comme pour les autres cibles.
- **Décision (Spectrum, 2026-11-28)** : famille A : le BASIC 48K n'a pas de paramètres d'`USR`, donc `POKE` dans 4 octets du bloc puis `RANDOMIZE USR` ; le programme est livré en texte et en cassette `.tap` tokenisée (`native::zx_tap`), le choix hexadécimal/décimal se fait sur la taille tokenisée. Famille C : source Boriel ZX Basic où l'assembleur de Boriel résout les adresses (pas de relogement) ; les routines sjasmplus sont converties mécaniquement (`basic::zx_boriel::to_zxbasm`) plutôt que dupliquées. Vérification par ZXSEC (Fuse ne lançait pas les `.tap` en automatique).
- **Décision (MSX, 2026-11-28)** : famille D d'abord, car le MSX-BASIC gère les sprites du VDP (`SPRITE$`, `PUT SPRITE`, `COLOR SPRITE$`) : aucune routine machine. Disquette FAT12 720 Ko (`native::msx_dsk`) avec `AUTOEXEC.BAS`, plutôt qu'un répertoire monté, pour que l'utilisateur reçoive un fichier unique utilisable dans tout émulateur. Vérification sur les ROM de Microsoft fournies avec msxec (MSX, MSX2, MSX2+) et sur le turbo R d'openMSX. Identifiant `msx-basic-sprites` plutôt que `<machine>-basic-native` (proposition, § 2, révisée) : un exporteur pour toute la famille MSX. Les exports BASIC déclarent `Exporter::is_basic_program()`, que `codegen::base_exporter` écarte : les exports de code partent toujours des données brutes, quel que soit le rang dans le registre (test `codegen::tests::base_exporter_skips_basic_programs`).
- **Décision (MSX famille A, 2026-11-28)** : la mémoire libre du MSX dépend des lecteurs et du DOS : au lieu d'une adresse fixe choisie à l'export, le programme abaisse `HIMEM` (`CLEAR`) et **reloge lui-même** le bloc (liste d'offsets en `DATA`), d'où l'absence d'option `adresse`. Une seule routine (`msx2_bmp_draw`) pour SCREEN 5 à 12, la table du bloc portant décalage, alignement et octets par ligne du mode. Vérification exacte par relecture de la VRAM dans openMSX.
- **Décision (C64, 2026-11-28)** : le C64 n'a que des modes à sprites matériels : la famille D pilote le VIC-II en BASIC (sous-programme `GOSUB`), la famille A fait le même travail par une routine 6502 en `$C000` (RAM libre hors du BASIC : pas de relogement). Tokeniseur BASIC V2 de l'éditeur (`native::c64_prg`) plutôt qu'un appel à petcat à l'export, comparé octet par octet à petcat dans les tests. Texte en minuscules (convention petcat).
- **Décision (Sinclair QL, 2026-11-28)** : le 68008 permet un code indépendant de la position (adressage relatif au PC) : le bloc est chargé à l'adresse rendue par `RESPR` sans relogement. Un seul bloc sert aux familles A (`CALL a+4`) et B (`CALL a` relie `SPRITE` par `BP.INIT`). Le SuperBASIC se charge en texte : pas de tokeniseur.
- **Décision (Apple //e, 2026-11-28)** : bloc à adresse fixe `$6000` (`HIMEM: 24576`), assemblé une fois par mode : pas de relogement. Famille B par le vecteur `&` et les sous-programmes de l'Applesoft. Livrable texte (pas de disquette DOS 3.3) : il se saisit ou se colle ; la vérification le saisit touche par touche dans MAME, comme un utilisateur. Double haute résolution différée (effacement de la page auxiliaire, absence de primitive de tracé).
- **Décision (Oric Atmos, 2026-11-28)** : bloc juste sous `$9800` (jeu de caractères HIRES), à une adresse alignée sur une page choisie à l'export selon sa taille, plutôt qu'une adresse fixe : la mémoire de l'Oric est comptée et le bloc grandit avec les frames. Le 6502 n'étant pas relogeable, le code est assemblé en `$8000` et l'export ajoute le décalage de page aux 57 octets de poids fort listés (`OB_RELOC`, liste vérifiée par un double assemblage avec vasm), comme le relogement du CPC mais sans liste en `DATA`. Famille B par l'instruction `!` (vecteur `$02F5`), seul point d'extension en instruction de la ROM 1.1 (`&` y est une fonction) ; ses sous-programmes de lecture sont propres à l'Atmos. Livrables : texte `.bas` (lignes de 78 caractères, tampon de saisie de la ROM) et cassette `.tap` tokenisée par l'éditeur (`native::oric_tap`, copie de `TokeniseLine`, table comparée à la ROM) : la vérification charge la cassette, plus rapide et plus sûre qu'une saisie au clavier. Sauvegarde du fond intégrée dès le départ (option `fonds`).
- **Décision (SAM Coupé, 2026-11-28)** : aucun outil de référence n'étant disponible pour le SAM BASIC, la tokenisation et le format de disquette ont été établis sur des **fichiers enregistrés par la ROM 3.0** dans SimCoupe (programmes saisis par XTest sur une disquette vierge), repris comme vecteurs de test (`native::sam_basic`). Bloc à une adresse linéaire multiple de 16 384 (65 536, ou 49 152 au-delà de 16 Kio) : `CALL` l'exécute en `&8000`, d'où un code assemblé une fois et aucun relogement. Famille A par les paramètres de `CALL` (lus par `JGETINT`, deux entrées par paramètre sur la pile du calculateur, constaté) ; famille B par des procédures `DEF PROC` : la ROM ne recalcule pas le pointeur caché d'un appel, que l'éditeur calcule donc pour `PROG = &5CD5`. Un seul préambule pour les quatre modes : l'octet de mode de la table choisit la routine, `CUSCRNP` donne la page de l'écran (et un écran d'un autre mode n'est pas dessiné). Livrables : texte `.bas` et disquette `.mgt` (fichier `auto`) qui se lance au `BOOT` ; la vérification relit la mémoire écran brute (`SaveSSX`).
- **Décision (Thomson, 2026-11-28)** : famille A seulement (le BASIC 1.0 n'a pas de mécanisme d'extension), le BASIC 1.0 étant commun aux machines (MO5, TO7/70, TO8 et TO9 par leur menu) ; le BASIC 512/128 n'est pas utilisé. Le 6809 permettant l'adressage relatif au PC, le préambule et la table sont **indépendants de la position** : le bloc se place juste sous le haut de la mémoire de chaque BASIC (relevé dans dcmoto) sans liste de relogement ni adresse fixe. Livrable : texte `.bas` seulement, comme l'Apple //e ; la vérification le fait taper par dcmoto (« Simuler le clavier », depuis le presse-papiers d'un Xephyr isolé) et compare l'écran capturé au modèle, pixel par pixel. Pendant la mise au point seulement, l'écran du BASIC a été lu par comparaison des caractères 8 × 8 avec des motifs appris, et tesseract (installé par l'utilisateur) a repéré les menus et boîtes de dialogue de dcmoto. TO7/70 : BASIC sur cartouche absente de dcmoto, export « expérimental ».
- **Décision (DAI, 2026-11-29)** : famille A seulement (`CALLM` et `POKE`). Les faits du BASIC V1.1 (numéros de `MODE`, géométrie de la liste d'affichage, pointeurs `&02A3`/`&02A5`, `MID$` à partir de 0, longueur des lignes) ont été **relevés dans MAME** par vidage de la mémoire, faute de manuel du BASIC en ligne. Le 8080 n'étant pas relogeable, le préambule finit à une adresse fixe par résolution, juste sous la mémoire d'écran (et sous celle du mode texte) : trois variantes assemblées, sans relogement, les données étant placées dessous et repérées par un en-tête écrit à l'export. Le programme charge le bloc en mode texte (ses messages restent lisibles ; le `MODE` plein écran n'a pas de fenêtre de texte), puis ouvre l'écran graphique. Livrable texte seulement (le DAI de MAME n'a qu'une cassette audio) ; la vérification le tape par `natkeyboard` avec une attente après chaque retour chariot et compare la liste d'affichage octet par octet.
- **Décision (sauvegarde du fond, seconde tranche, 2026-11-28)** : une conception commune aux sprites logiciels (CPC, Spectrum, MSX en modes bitmap, QL, Apple //e) : option `fonds` (0 à 16 tampons, 1 par défaut, 0 garde le comportement de la première tranche) ; tampons (« fiches » : indicateur, position, dimensions, octets recouverts) en **fin de bloc, non chargés par les `DATA`** (le programme remet seulement leurs indicateurs à 0, ce qui garde des programmes courts) ; en-tête (adresse, taille, nombre) écrit dans le préambule à l'export ; un affichage avec un numéro de tampon sauve puis dessine, la restauration remet la zone et libère le tampon, sans effet sur un tampon vide (la boucle d'animation peut restaurer dès le premier tour). Taille d'une fiche calculée sur la plus grande largeur et la plus grande hauteur des sprites exportés. Les exemples restaurent puis affichent en sauvant, au lieu des effacements de la première tranche (fenêtre `CLS #1`, `HPLOT`/`HLIN`, `LINE …,BF`). Les sprites matériels (MSX famille D, C64) n'en ont pas besoin. Vérification : une zone de plus par cible (frame 0 affichée, frame 1 sauvée par-dessus, deux restaurations, frame 1 sauvée plus loin et laissée).

## ADR-012 — Chaînes de l'interface

- **Décision provisoire** : les chaînes sont en français, directement dans le code de l'application et des diagnostics. L'extraction vers un catalogue de traduction (par exemple Fluent) est inscrite dans la feuille de route. Les identifiants de code et les codes de diagnostic (`spectrum.attr.colors`…) sont stables et en anglais.
