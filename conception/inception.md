# Fonctionnalités voulues pour l'éditeur de Sprite

## Choix de la machine cible

Pour toutes les machines :
- l'éditeur proposera une palette de couleurs (avec la restriction en nombre de couleurs) propre à chaque machine;
- On pourra concevoir plusieurs sprites (avec leurs animations) qui partagent la même palette de couleur;
- L'animation pourra se faire avec une technique de type lighttable pour pouvoir mettre au point l'animation
- Pour un sprite avec animation, on pourra définir le nombre d'images par animation (avec possibilité de modifier ce nombre d'images à tout moment)
  en définissant si cette animation doit être cyclique, ping-pong, sans cyclique

L'éditeur doit pouvoir concevoir des sprites avec les contraintes d'une machine cible spécifique. Ces machines peuvent être :
- Sprites pour Commodore 64 :
   - Soit hardware : format fixe de 24 pixels de large et 21 pixel de hauteur; monocouleur ou multicouleur (en regroupant les sprites par pair); la couleur 0 est réservée pour la transparence
   - Soit Software : pas de limite de taille; choisir le type de mode écran correspondant avec la palette de couleur associée; on peut associer un masque pour la transparence à chaque sprite
- Sprites pour Spectrum     : Que software. Possibilité d'avoir un masque ou non pour la transparence. Contrainte : Une couleur papier et une couleur encre par blocs de 8x8 pixels. Possibilité de changer les deux couleurs entre deux frames d'animation
- Sprites pour Sam coupé     : Que software. Possibilité d'utiliser l'un des quatre modes : 256x192 en 16 couleurs, 512x192 en 4 couleurs, 256x192 avec bloc 8x1 pour l'encre et le papier (comme le MSX) sur une palette de 16 couleurs, 259x192 avec même contrainte que Spectrum sur palette de 16 couleurs. La palette contient 128 couleurs différentes avec deux composantes pour le R,G et B et un bit pour le half-bright. Possibilité de masquage des sprites.
- Sprites pour Spectrum next:
    - Hardware : Sprites 16x16 avec 16 ou 256 couleurs. 64 ou 128 sprites simultanés
	- Software : En utilisant les divers modes du Spectrum Next (ULA amélioré en basse/haute résolution avec contraint 8x8 ou 8x1 ou bien  256x192 en 256 couleurs ou 320x256 en 256 couleurs ou 640x256 en 16 couleurs)
- Sprites pour Oric         : Sprite software avec masque. 8 couleurs avec contrainte de 2 couleurs par 6 pixels. Résolution : 240 x 200 pixels 
- Sprites pour Thomson TO7 : Software avec 8 couleurs avec contrainte 8x1 encre/papier
- Sprites pour Thomson MO5 : Idem mais avec 16 couleurs
- Sprites pour Thomson TO8 : Software uniquement avec 160x200 16 couleurs sans contraintes, 320x200 avec 16 couleurs contraintes 8x1, Haute résolution 640x200 en 2 couleurs. Palette de 4096 couleurs
- Sprites pour Thonson TO9 : Idem software + 320x200 en 4 couleurs. 
- Sprites pour Elan Enterprise : Software avec résolutions 80x256 en 256 couleurs, 640x256 ou 640x512 en 2 couleurs ou 16 couleurs en abaissant la résolution horizontale, ou 320x256 en 16 couleurs avec contrainte comme spectrum
- Sprites pour DAI Imagination Machine : Software avec soit 352x260 pixels ou 528x240 pixels, palette de 16 couleurs,  avec soit 4 couleurs par ligne avec changement une couleur par ligne, ou 16 couleurs sur une ligne mais avec deux couleurs par bloc de 8 pixels.
- Sprites pour TI 99 :
   - Hardware : 8x8 ou 16x16, une couleur mais combinaison sprites pour multi-couleur
- Sprites pour Amstrad CPC  : Software uniquement. Palette de 27 couleurs. Modes 160x256 en 16 couleurs, 320x256 en 4 couleurs, 640x256 en 2 couleurs.
- Sprites pour Amstrad CPC +: Palette de 4096 couleurs
    - Hardware : Pixels 16x16 en 16 couleurs, 16 sprites max. Choisir entre sprite mode 2, mode 1 ou mode 0 !
	- SoftWare : Idem que CPC
- Sprites MSX 1 :
    - Hardware : Sprites monochromes 8x8 ou 16x16 sur une palette de 15 couleurs, 32 sprites actifs simultanés
	- Software : 256x192, 16 couleurs avec deux couleurs par paquet de 8 pixels ou 256x192 ave mêmes contraintes que Spectrum
- Sprites MSX 2 : Palette de 512 couleurs
    - Hardware : 8 sprites par ligne horizontale, taille 8x8 ou 16x16, une couleur par ligne du sprite, et possibilité superposition ou fusion de sprites pour plus de nuances
	- Software : MSX1 + 256x212 en 16 couleurs, 512x212 en 4 couleurs, 512x212 en 16 couleurs, 256x212 en 256 couleurs
- Sprites MSX 2+: 16 millions de couleurs ?
    - Hardware : Idem MSX 2 avec plus possibilité résolution écran et palette
	- Software : 256x212 en 19268 couleurs en +
- Sprites pour MSX Turbo R : Même palette que MSX 2+ ?
    - Hardware : Idem MSX 2+
	- Software : 512x512 en 256 couleurs
- Sprites Amiga OCS (idem ECS):
    - Hardware : 8 sprites : 16 pixels de large, hauteur comme on veut. 4 couleurs par sprites dont une couleur transparente. Palette parmi 4096 couleurs. Dépendent résolution écran
	- Software : Tous les modes amiga + masque (utilisation blitter)
- Sprites Amiga AGA : en hardware, largeur étendue : 16, 32 ou 64 pixels. Indépendant de la résolution écran, 4 couleurs + combinaisons possibles.
- Sprites Atari ST : Software uniquement. Palette de 512 couleurs, 320x200 en 16 couleurs, 640x200 en 4 couleurs
- Sprites Atari STE : Software + Blitter, Palette 4096 couleurs sinon même résolution que Atari ST
- Sprites Atari Falcon 030 : Software mais on peut passer par blitter, résolution proche PC : 640x480 en 16, 256, 65536 couleurs, Palette de 262,144 couleurs au total.
- Sprites Archimede : Palette 4096 couleurs, résolutions 640x512 en 16 couleurs ou 640x256 en 256 couleurs, sprites software
- Sprites PC MCGA : Software uniquement, 320x200 résolution, 256 couleurs parmi 16 millions
- SPrites PC VGA  : MCGA + 640x480 avec 16 couleurs
- Sprites PC moderne (choix 65536, 16 millions de couleurs) : comme on veut, pas de limites :-)

Résumé :
- Pour les machines dédiées, sprites hardware à traiter
- Pour le software, on propose plusieurs résolutions avec palette générale (512, 4096, etc.) ou spécifique (Amstrad CPC, Spectrum, etc.)

## Fonctionnalités de l'éditeur de sprite

- Choisir sa machine cible
- Dessin zoomé pour dessiner, avec possibilité affichage grille (par défaut 8x8 mais possible autre pas)
- Possibilité dessiner droite, ligne brisée, cercle, ellipse, arc de cercle, polygone, polygone régulier, forme pinceau, flouter une zone, rendre une zone + nette, remplissage zone, rendre plus ou moins transparent un pixel (booléen si pas de masque alpha, pas de degrés de transparence dans ce cas), rotation avec interpolation, modifier la résolution d'une planche de sprites, changer de machine cible, bombe peinture avec possibilité de régler le nombre de pixels aléatoires par secondes
- Créer un frame en recopiant le frame précédant
- Possibilité de décaler un sprite de $n$ pixels
- Affichage coordonnées pixel pointé par la souris par rapport au coin haut-gauche du sprite
- Si couleur indexée, choisir les couleurs parmis la palette de la machine cible
- Composer un sprite avec plusieurs sprites (si la machine cible le permet en hardware)
- Vue par calques transparents pour l'animation
- Joueur une animation avec contrôle du nombre de frames par seconde, en boucle, en ping-pong ou pas de répétition, arrêter de jouer, ou jouer frame par frame (en cliquant sur un bouton pour regarder), possibilité de jouer à l'envers, possibilité de rajouter un fond tramé pour vérifier les masques/transparences des sprites. Possibilité de joueur avec un facteur zoom
- Possibilité d'insérer un frame entre deux frames déjà existant, ou supprimer un frame
- Sauvegader/charger ou bien exporter pour la machine spécifique avec un format utilisé communément par la machine
- Possibilité d'undo sur plusieurs pas (32 pas ?) ou de Redo
- Choix du zoom et possibilité de scroller si le sprite zoomé ne tient pas sur l'écran
- Utilisation d'une souris pour utiliser le logiciel
- En bas de l'écran, affichage des différents frames pour un sprite
- Possibilité de visualiser la planche de sprites qu'on sauvegardera pour une machine donnée
- Respecter la couleur clash ou non pour une machine qui possède cette caractéristique (spectrum, certains modes du C64, etc.)
- Possibilité de sauvegarder la planche de sprite en png + un fichier txt donnant la taille des sprites et la coordonnée min de chaque sprite.
- Pour sauvegarder les sprites, format dédié et logiciel offre fonctions rust, c++ ou python permettant de charger des sprites pour un jeu, ou des routines assembleur pour afficher un sprite à l'écran à une coordonnée donnée (possibilité selon machine affichage au pixel près ou au caractère près) de la machine dédiée avec application masque ou non.
- 
