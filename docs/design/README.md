# Guide de design de la fenêtre Svarog

Ce guide fixe l'apparence et l'ergonomie de `svarog-review`. Toute PR qui
change un écran le suit. Si elle s'en écarte, elle modifie d'abord ce guide,
et dit pourquoi.

Il s'inspire des usages communs aux logiciels de montage. Les logiciels libres
sous GPL, comme Svarog, servent de référence d'ergonomie : **Kdenlive**,
**Shotcut** et **Olive**. Les logiciels fermés (Premiere, DaVinci Resolve,
CapCut) fixent des habitudes que l'utilisateur a déjà : raccourcis J/K/L,
place des panneaux, noms des menus. **On reprend des habitudes, jamais une
apparence** : aucun logo, aucune icône, aucune mise en page copiés.

## 1. Principes

1. **L'image domine.** Le moniteur et la timeline prennent la place. Les
   panneaux autour sont plus clairs et plus calmes que ces deux zones, jamais
   l'inverse.
2. **Un écran, une action principale.** Un seul bouton plein (vert) par zone :
   Créer, Exporter, Publier, Convertir, Lancer. Les autres boutons sont neutres.
3. **Tout se fait de trois façons** quand c'est un geste courant : menu,
   raccourci, souris (bouton, glisser, clic droit). Les trois appellent la même
   logique ; le code n'est jamais dupliqué.
4. **Rien ne bouge sans prévenir.** Un appel en vol se voit (bouton grisé,
   « en cours… », barre de progression). Une erreur s'affiche en orange
   (`TOLD`), près de ce qui l'a causée, en une phrase claire.
5. **Rien n'est coupé.** Une zone trop petite défile. Un texte trop long
   s'abrège avec « … » et donne le texte entier au survol.
6. **Pas de phrase là où une donnée suffit.** Un panneau montre des libellés
   et des valeurs. Les explications vont dans l'infobulle ou l'aide (F1).

## 2. Disposition

```
┌───────────────────────────────────────────────────────────────────┐
│ Menus : Fichier  Édition  Montage  Affichage  Aide                │
├──┬────────────────────────────────────────────────────────────────┤
│  │ Barre du projet : nom · format · cadence · durée │ ↶ ↷ … Exporter │
│R ├─────────────┬──────────────────────────────┬───────────────────┤
│a │ Médias      │                              │ Inspecteur        │
│i │ Bibliothèque│        Moniteur              │ (cartes           │
│l │ Extensions  │  ─ transport + timecode ─    │  repliables)      │
│  ├─────────────┴──────────────────────────────┴───────────────────┤
│  │ Timeline : en-têtes de pistes │ règle, clips, tête de lecture  │
└──┴────────────────────────────────────────────────────────────────┘
```

- **Le rail des onglets** est à gauche : Montage, Diffusion, Convertisseur,
  Réglages, puis les onglets ajoutés. Son ordre se règle dans Réglages.
- **Le panneau de gauche** contient les sources : Médias, Bibliothèque,
  Textes, Transitions, Contrôle, Extensions, en onglets segmentés serrés
  (4 points entre eux), **en lignes égales** (SV-506) : le moins de lignes
  où chacun tient, puis le moins d'onglets par ligne qui garde ce compte,
  pour qu'aucun ne reste seul sous les autres. Rien ne défile : un onglet
  hors de la vue ne se trouve pas. Le panneau ne descend pas sous
  200 points, où « Bibliothèque » tient entier ; un titre d'extension plus
  large s'abrège avec « … ». L'onglet Transitions montre les formes de
  Svarog, puis celles de chaque paquet sous son nom, un intertitre en
  `MUTED` de taille 11 (SV-552), comme la liste « Ajouter un effet » ; le
  nom d'une vignette trop long s'abrège avec « … », son survol le donne
  entier. Une extension peut y
  ajouter son onglet, ou une carte dans Extensions (SV-498) : la fenêtre
  y dessine ses blocs (texte, tableau, graphique, boutons, vignettes)
  avec les tailles, les teintes et le graphique de ce guide, sa pastille
  (une lettre sur sa teinte) devant son titre, Actualiser à droite. Les
  vignettes (SV-536) sont des cases au rapport de l'image du projet, au
  fond de la scène, coins de 4, 96 points de large au moins (deux côte à côte dans le panneau ouvert à 280), 8 points
  entre elles ; trait `IDLE_EDGE`, `HOVER_EDGE` au survol, `ACCENT` de
  2 points pour celle qui est marquée ; dessous, « touche · libellé »,
  abrégé avec « … ».
- **Le panneau de droite** est l'inspecteur de ce qui est choisi. Ses cartes
  vont dans cet ordre : Clip, Audio, « Généré par <extension> » pour un
  média généré (SV-513), Transformation, Couleur, puis les effets,
  Mouvement, Stabilisation — l'état de son analyse et « Annuler » au pied,
  en alerte tant que le clip se lit tel quel (SV-522) —, puis ceux
  qu'apportent les extensions après ceux de Svarog (SV-510). Leur liste
  « Ajouter un effet » range les effets sous le nom de leur paquet, un
  intertitre en `MUTED` de taille 11 par paquet, et prend la plus grande
  place libre au-dessus ou au-dessous du choix ; ce qui ne tient pas
  défile, barre pleine, et le choix que les flèches prennent s'amène dans
  la vue (SV-550). **Toutes les listes de l'inspecteur sont cette liste**
  (SV-553, `inspector/dropdown.rs`) : forme d'une transition, Fusion,
  Baisser sous, Sonie cible repliée, réplique du punch-in, choix d'un
  effet ou d'un générateur d'extension. Ouverte, elle reste dans
  l'inspecteur : elle couvre la colonne des valeurs, du bord gauche de
  son bouton au bord droit du panneau, pour se lire là où l'on vient de
  cliquer sans passer sur le moniteur ; si cette place est sous
  200 points (le panneau ouvert à 280), elle s'étend vers la gauche, sur
  les libellés, jusqu'à 200 points, où un titre d'effet ou une réplique
  abrégée tiennent entiers. Un choix plus long s'abrège avec « … » et se
  lit au survol. Les flèches suivent l'ordre de la liste : la première,
  depuis le bouton, mène au choix en cours, ou au premier. La liste
  « Forme » montre les formes de Svarog, puis celles des paquets sous
  leur nom ; celle d'un paquet absent se dit « Manquante », en `TOLD`
  (SV-552). Les
  réglages d'un paramètre d'extension, d'effet ou de générateur, sont les
  mêmes partout (`inspector/control.rs`) : curseur avec unité et champ,
  bascule, carré de couleur et `#rrggbb`, liste, champ, `Parcourir…` ; rien
  ne part pendant le geste. **Une unité longue n'est jamais coupée**
  (SV-553) : le curseur rétrécit, jusqu'à 56 points, pour que le champ et
  l'unité (« demi-tons ») tiennent dans les 400 points du panneau.
  La carte Transformation finit par le menu « Fusion » (SV-521), les huit
  modes de fusion de l'image sur les pistes du dessous, « Normal » d'abord.
  Rien de choisi, il le dit et dit comment choisir, jamais une colonne vide.
  Il s'ouvre à 280 points comme les sources et **ne dépasse jamais
  400 points** (SV-492) : la place d'un curseur avec unité derrière la
  colonne des libellés, dans sa carte et son panneau ; à 1280 points, le
  moniteur garde ainsi celle de son transport. Une ligne plus large se
  replie (les trois sonies cibles deviennent une liste) au lieu d'élargir
  le panneau.
- **Le moniteur** a toujours sa barre de transport dessous : ⏮ ◀ ▶/⏸ ▶ ⏭, le
  timecode en gros, la durée totale. Ce qu'elle dit à droite (« composé »,
  le rendu d'une lecture) ne passe jamais sur un bouton : faute de place,
  il s'abrège avec « … », puis se tait (SV-492).
- **Les fenêtres détachées** (SV-456) : un onglet du rail (clic droit
  « Ouvrir dans une fenêtre », ou tiré hors du rail) et, dans Montage, les
  sources, le moniteur, la timeline et l'inspecteur (bouton ou glissé de
  leur en-tête) s'ouvrent chacun dans une fenêtre native que décore le
  bureau, titrée « Svarog — Diffusion », avec les mêmes thèmes et les mêmes
  marges. Dès qu'un panneau est parti, ceux qui restent portent un en-tête
  de 24 pt à leur nom, et le reste reprend la place sans trou ; un onglet
  détaché garde dans le rail sa cellule, marquée de deux fenêtres. Fermer
  une fenêtre la rattache ; Échap y rattache tout.
- **Les panneaux masqués** (SV-467) : les sources, le moniteur et
  l'inspecteur se ferment par la croix de leur en-tête, par Affichage ou
  par F2, F3, F4, et se rouvrent de même ; un double-clic sur un clip
  rouvre l'inspecteur. La timeline ne se masque pas. Sans moniteur, au
  centre ou dans sa fenêtre, la timeline prend toute la hauteur, et ses
  pistes grandissent (160 pt au plus) quand elles tiennent toutes.
- **Les pistes** s'empilent ainsi : les pistes vidéo en haut, la plus haute en
  premier (V2 au-dessus de V1, comme dans l'image), puis les titres, puis les
  pistes son.

## 3. Couleurs

Toutes les teintes sont des constantes nommées de `crates/review/src/look/`
ou de `window/style.rs`. Une couleur écrite en dur dans un widget est un
défaut.

| Rôle | Valeur | Constante |
|---|---|---|
| Accent de la marque : choix, focus, action principale | `#4FD1A5` | `look::ACCENT` |
| Accent en fond : sélection sous un texte clair | `#1E6852` | `ACCENT_DEEP` |
| Texte d'un bouton principal | `#08261B` | `style::primary` |
| Fond de la scène (timeline, moniteur) | gris 16 à 18 | `extreme_bg_color` |
| Fond des panneaux de côté | gris 30 | `style::SIDE` |
| Fond de la barre et des cartes | gris 38 | `style::BAR` |
| Séparateurs | gris 52 | `style::EDGE` |
| Libellé en retrait | gris 140 | `style::MUTED` |
| Constat, erreur, avertissement | `#F0AA5A` | `style::TOLD` |
| Tête de lecture | `#E6463C` | `marks::PLAYHEAD` |
| Coupe proposée (« Couper les silences ») : pleine si cochée, contour seul si gardée | `#D64034` | `hush::CUT` |

Chaque nature de piste a sa couleur, la même partout : clip, en-tête de piste,
icône du panneau Médias.

| Nature | Clip | Icône |
|---|---|---|
| Vidéo | `#2E548C` | `#5A8CE6` |
| Son | `#1E6246` | `#46BE78` |
| Titre | `#8A642A` | — |
| Sous-titres | `#684E88` | — |

Une couleur ne porte jamais seule une information : un état se lit aussi par
une icône, un libellé ou une forme.

**Les graphiques** (Diffusion, SV-425) sont tracés au pinceau d'egui, sans
bibliothèque de graphiques :

- un total prend l'accent, sur une aire légère ; un compte prend la teinte de
  son réseau (`tabs/network.rs`), éclaircie ou foncée pour le deuxième ou le
  troisième compte d'un même réseau, et son nom est toujours écrit à côté ;
- les parts de l'engagement prennent les teintes de `look::ENGAGEMENT`,
  séparées de 2 points ;
- les lignes mesurent 2 points, les barres ont des coins de 4 sur une piste
  gris 46 ; la grille est en `EDGE`, les graduations en `MUTED`, taille 11 ;
- le survol trace un repère et ouvre une bulle : la date et la valeur avec
  son unité (« mar. 22 déc. · 12 345 vues ») ;
- un changement de régime d'un compte (SV-461) se marque d'un trait vertical
  pointillé `MUTED` à son jour, libellé en tête en taille 11 (« compte
  ×2,4 »), sa phrase au survol ;
- une période sans donnée montre une phrase à la place du graphique, jamais
  un cadre vide.

## 4. Texte

| Usage | Taille | Graisse |
|---|---|---|
| Titre d'une page (Diffusion, Réglages) | 20 | normale |
| Titre d'une carte ou d'une section | 13 | forte |
| Texte courant, libellés, valeurs | 12,5 (défaut egui) | normale |
| Détail (chemin, date, unité) | 11 | normale, `MUTED` |
| Timecode du moniteur | 18, chiffres à chasse fixe | normale |
| Chiffre clé (carte de Diffusion) | 24 | normale |

- **Les nombres sont écrits à la française** : espace fine pour les milliers,
  virgule décimale, `%` précédé d'une espace (« 8,0 % », « 462 400 »).
- **Les durées** s'écrivent `hh:mm:ss.mmm` dans la timeline et l'inspecteur,
  et en `m:ss` dans les listes.
- **Les unités** sont toujours affichées : px, %, °, dB, s, K.

## 5. Espaces et formes

- La grille de base fait **4 points**. Les marges valent 4, 8, 12 ou 16 ; rien
  entre deux.
- L'intérieur d'une carte fait 16, celui d'un panneau de côté 12, celui de la
  barre 12 × 8.
- Les coins mesurent 4 pour ce qui se clique, 6 pour les cartes, 8 pour les
  fenêtres et les menus.
- Une cible cliquable mesure au moins **24 points** de haut ; les poignées et
  les petites icônes ont une zone de prise de 20 × 20 au minimum.

## 6. États

Chaque élément interactif a cinq états visibles.

| État | Rendu |
|---|---|
| Normal | fond gris 46, trait gris 58 |
| Survol | fond gris 60, trait gris 88, curseur adapté (main, flèches de redimensionnement, rotation) |
| Pressé / actif | fond gris 72, trait `ACCENT` |
| Choisi | fond `ACCENT_DEEP` ou trait `ACCENT` de 2 points autour d'un clip |
| Grisé | texte à 40 % d'opacité, aucune réaction ; l'infobulle dit pourquoi |

**Une bascule allumée** (muet, solo, verrou) prend l'accent. Éteinte, elle
reste neutre.

## 7. Icônes

- Les icônes sont **tracées** au pinceau d'egui (`window/glyph.rs`), jamais
  tirées d'une police de symboles que le système n'a peut-être pas.
- Le trait mesure 1,5 point, dans un carré de 16, sans remplissage sauf pour
  la lecture.
- Chaque icône porte un libellé accessible, que son infobulle reprend.
- **Seule exception : le logo d'un réseau** (Diffusion, Convertisseur,
  SV-453). Un compte se reconnaît à la marque de son réseau, qu'on ne
  redessine pas : le tracé SVG de Simple Icons (CC0, `NOTICE-TIERS.md`),
  rempli, carré de la hauteur d'une ligne de texte, placé avant le nom du
  réseau qui en est le libellé. Sa couleur de marque est éclaircie jusqu'à
  un contraste de 4,5:1 sur le gris des cartes ; une marque noire passe au
  gris des textes. Un réseau sans logo garde une pastille de sa couleur.
- **Un fournisseur de génération** (Réglages › Fournisseurs, SV-471) n'a pas
  de logo : une pastille de la couleur de sa marque, son initiale dessus.

## 8. Menus et raccourcis

Ce sont les noms et les touches des logiciels de montage courants. Une entrée
impossible à l'instant est grisée, pas cachée.

| Menu | Entrées |
|---|---|
| Fichier | Nouveau projet Ctrl+N · Ouvrir… Ctrl+O · Projets récents › · Enregistrer Ctrl+S · Importer un média… Ctrl+I · Nouveau média généré… › (les générateurs des extensions actives, par extension ; grisé sans eux, et dit pourquoi) · Exporter… Ctrl+E · Fermer le projet Ctrl+W · Quitter Ctrl+Q |
| Édition | Annuler Ctrl+Z · Rétablir Ctrl+Maj+Z / Ctrl+Y · Couper Ctrl+X · Copier Ctrl+C · Coller Ctrl+V · Coller les réglages Ctrl+Alt+V · Dupliquer Ctrl+D · Supprimer Suppr · Tout sélectionner Ctrl+A |
| Montage | Couper à la tête de lecture S · Couper toutes les pistes Ctrl+Maj+B · Poser un marqueur M · Fondu enchaîné Ctrl+T · Lier · Délier · Imbriquer la sélection Ctrl+G · Désimbriquer le bloc Ctrl+Maj+G · Figer l'image · Poser l'entrée I · Poser la sortie O · Effacer les points Alt+X · Extraire entre les points ' · Raccourcir jusqu'à la tête Q / W · Décaler d'une image Alt+Gauche / Alt+Droite · Choisir le clip sous la tête D · Rouler la coupe jusqu'à la tête Maj+E · Glisser le contenu Ctrl+Alt+Gauche / Ctrl+Alt+Droite · Faire coulisser Alt+, / Alt+. |
| Affichage | Zoomer + · Dézoomer − · Ajuster la timeline Maj+Z · Panneaux › · Ouvrir dans une fenêtre › · Tout rattacher Échap · Sources F2 · Moniteur F3 · Inspecteur F4 (marqués quand ils sont visibles) |
| Aide | Raccourcis F1 · À propos |

Raccourcis de montage :
- **Lecture** : Espace lit ou arrête ; J, K, L comme ailleurs.
- **Déplacement** : flèches pour une image ; Maj+flèches pour une seconde ;
  Haut et Bas pour la coupe précédente ou suivante, Maj+Haut et Maj+Bas pour
  le marqueur précédent ou suivant ; Maj+I et Maj+O pour l'entrée et la
  sortie.
- **Points** : I et O posent l'entrée et la sortie, Alt+X les efface ; `'`
  extrait entre les deux ; Q et W retirent de la coupe précédente à la tête
  de lecture, ou de la tête à la coupe suivante, trou refermé.
- **Montage** : S ou Ctrl+B coupe ; M pose un marqueur ; Ctrl+T pose un fondu ;
  Alt+Gauche et Alt+Droite décalent la sélection d'une image ; Ctrl+Alt+V
  colle les réglages de l'image copiés ; D choisit le clip sous la tête de
  lecture ; Maj+E roule jusqu'à elle la coupe la plus proche ;
  Ctrl+Alt+Gauche et Ctrl+Alt+Droite glissent le contenu du clip d'une
  image ; Alt+, et Alt+. le font coulisser entre ses voisins.
- **Panneaux d'extension** : 1 à 9 appellent la vignette de ce numéro
  du panneau montré (SV-536), un angle du paquet Multicaméra par exemple ;
  jamais sous un champ de texte.

La liste qui fait foi est l'aide F1 (`window/help.rs`). Elle et ce tableau
changent dans la même PR.

## 9. Formulaires et réglages

- Un réglage numérique **se glisse** horizontalement sur sa valeur, se tape
  après un double-clic, et revient à sa valeur neutre par double-clic ou par
  « Réinitialiser ».
- **La molette fait défiler l'inspecteur, jamais un réglage** (SV-544) :
  un curseur qu'elle croise ou survole garde sa valeur. Seuls le volume et
  le panoramique de la colonne des pistes se règlent à la molette, comme
  sur une console.
- Une valeur exacte de l'inspecteur (vitesse, fondus, durées, volume d'un
  clip, opacité) est un **curseur avec unité** : le curseur, sa plage et
  son pas, compté en pas entiers (pour cent, images), puis un champ à côté
  qui se tape dans la forme exacte (`1/3`, `0,5`) et part à Entrée, puis
  l'unité (SV-482, `inspector/gauge.rs`).
- Les cartes de l'inspecteur partagent **une seule colonne de libellés**
  (SV-466, `inspector/column.rs`) : la largeur du plus long libellé
  mesuré dans la police du poste, 118 points au moins. Valeurs, curseurs
  et champs commencent au même x d'une carte à l'autre, et un nombre
  glissé part du bord gauche de son réglage. L'en-tête nomme ce qui est
  choisi, puis sa piste et son instant (`inspector/head.rs`) : un clip,
  une transition ou un titre, le texte d'un titre abrégé à sa première
  ligne.
- Sur la timeline, **le bord commun de deux clips se partage comme dans
  DaVinci Resolve** : une bande étroite centrée sur la coupe, trois points
  de chaque côté, la roule (curseur colonne) ; juste à côté, dans chaque
  clip, la poignée de bord rogne ce clip seul (double flèche), et la bulle
  dit « Rogner le début » ou « Rogner la fin ». Un bord libre se rogne sur
  toute sa poignée (SV-482, `window/grip/hold.rs`).
- **Un bloc imbriqué se reconnaît sans se lire** (SV-525,
  `window/stacked.rs`) : un liseré violet et deux feuillets décalés au coin
  bas droit de son pavé, son nom « Bloc N » au coin haut gauche. Tant que
  son pré-rendu n'est pas prêt, le pavé est voilé et dit « pré-rendu… »,
  « en attente » ou « en échec » au coin haut droit, dans la même teinte ;
  pendant qu'il tourne, il peint sa part rendue seule, « 42 % », pour ne pas
  couvrir le nom sur un pavé court, et la dit « pré-rendu 42 % » à l'arbre
  d'accessibilité (SV-526).
- **Un double-clic sur un bloc l'ouvre dans la timeline** (SV-526,
  `window/inside.rs`) : un fil d'Ariane « Projet › Bloc 1 » au-dessus des
  pistes, « Projet » en bouton qui ramène, le nom du bloc en gras. Les
  gestes de la timeline y écrivent le contenu du bloc, chacun un pas de
  l'historique commun ; le bloc se pré-rend à nouveau, et le clip du projet
  bascule quand le fichier est prêt. **Le reste de l'écran suit le bloc**
  (SV-551) : le moniteur montre l'image de son contenu et la lecture le
  joue, à sa tête de lecture à lui, qui part de zéro ; l'inspecteur règle
  le clip choisi dans le bloc, et le menu Montage y coupe et y pose ses
  points. La tête de lecture et les points du projet reviennent au retour.
  Les sous-titres du projet ne s'y dessinent pas.
- **Le formulaire d'un outil d'extension** (onglet Extensions, SV-408)
  range ses champs dans l'ordre où l'extension les déclare, jamais par
  nom, et chaque champ se nomme par son libellé ; un nombre s'y tape à la
  virgule ou au point et s'affiche à la virgule (SV-549).
- Le réglage montre sa valeur pendant le glissé, et **un seul appel part au
  relâchement**. Échap annule le geste en cours.
- Une valeur neutre (100 %, 0 dB, 0°) s'affiche en `MUTED`, une valeur
  modifiée en `ACCENT`. On voit ainsi d'un coup d'œil ce qui a été touché.
- **Un calcul du serveur se demande d'un bouton, et la carte dit ce qu'il
  a posé** (SV-502) : sous les réglages de Transformation, « Suivre le
  sujet » envoie le fichier de suivi, le zoom, le lissage et le punch-in
  réglés sans rien envoyer avant ; puis la carte dit les clés posées et la
  part du clip hors zone, ou le refus en une phrase `TOLD`, jamais son
  code.
- **Ce qu'un service ne sait pas faire est grisé, jamais caché** (SV-495) :
  dans Réglages › Comptes, chaque connecteur montre son logo de service
  (une lettre sur sa teinte, jamais la marque copiée), son état, sa page de
  clé et ses capacités ; une capacité absente est grisée et barrée, sa
  raison au survol et en `MUTED` sous la ligne.

## 10. Vérification

- Chaque changement visible arrive avec sa **capture** (`just capture`,
  `target/captures/`), regardée avant la PR, en grande comme en petite
  fenêtre (1280 × 720).
- Un geste nouveau a son test dans le harnais `egui_kittest`
  (`crates/review/src/window/tests/`) : ce qu'il envoie au serveur, ce qu'il
  montre.
