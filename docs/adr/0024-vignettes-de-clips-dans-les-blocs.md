# ADR 0024 — Des vignettes de clips dans les blocs d'une extension
statut: accepté
date: 2027-01-01
remplace: —
ticket: SV-536

## Contexte

Le paquet « Multicaméra » (SV-536) doit montrer les angles d'une scène côte
à côte, et couper sur celui qu'on clique. Un paquet dessine par des blocs
(SV-498, `docs/extensions/blocs.md`) : texte, tableau, graphique, boutons.
La frontière est écrite dans `extension/blocks.rs` : « aucun code, aucune
image, aucune adresse de l'extension n'arrive dans la fenêtre ».

Ce qui manque au paquet :

- **une image par angle** : aucun bloc n'en porte ;
- **une image qui suit la tête de lecture** : `panel_render` n'est rappelé
  qu'à l'ouverture du panneau, après un outil et sur Actualiser. Une image
  rendue par l'extension serait fausse dès que la tête bouge, et la
  rappeler à chaque image de la lecture passerait la borne d'un appel en vol
  par extension (ADR 0019) ;
- **une touche par angle** (1 à 9, l'habitude de Premiere et de Resolve) :
  un bouton n'a pas de raccourci.

La fenêtre sait déjà montrer l'image d'un média à un instant : l'album de la
timeline (SV-395) la demande au serveur, la garde en mémoire et sur le
disque, et la bande des clips comme le panneau Médias la dessinent.

## Décision

**Un bloc `frames` : de 1 à 9 vignettes, chacune l'image d'un clip du
projet sous la tête de lecture de la fenêtre.**

```json
{"type": "frames", "frames": [
  {"clip_id": "12", "label": "Angle 1", "tool": "multicam_cut",
   "arguments": {"angle": 1}, "key": "1", "chosen": true}]}
```

- `clip_id` nomme un clip de la timeline. La fenêtre cherche ce clip dans
  la scène qu'elle a lue, calcule l'instant de sa source sous sa tête de
  lecture (vitesse comprise), arrondi à la demi-seconde d'en dessous, et
  dessine l'image que son album donne pour ce média à cet instant. L'image
  vient donc du serveur, jamais de l'extension. Hors du clip, ou pour un
  clip inconnu, la case le dit (« hors du plan », « clip absent »).
- `label` (200 caractères au plus) s'écrit sous l'image ; `tool` et
  `arguments` font de la vignette un bouton, au même régime qu'un bouton de
  `buttons` : seulement un outil que l'extension publie, grisé pendant un
  appel.
- `key`, facultatif, est un seul chiffre de « 1 » à « 9 » ; deux vignettes
  d'un même panneau n'ont pas la même. La touche seule, sans modificateur,
  appelle l'outil tant que le panneau est montré et qu'aucun champ texte n'a
  le focus. Ctrl+1 à Ctrl+4 restent aux onglets ; aucun raccourci de montage
  ne prend un chiffre seul.
- `chosen` trace autour de la vignette le trait `ACCENT` de 2 points d'un
  clip choisi, et son libellé dit « à l'antenne » pour qui ne voit pas la
  couleur.
- Un panneau porte un seul bloc `frames` ; un second est refusé, comme un
  champ en trop : deux jeux de touches se disputeraient les chiffres.

La phrase de `extension/blocks.rs` devient : aucun code, aucune image
venue de l'extension, aucune adresse n'entre ; une vignette n'est que le
nom d'un clip que la fenêtre connaît déjà.

## Conséquences

- La fenêtre lit un bloc de plus (`extension/blocks.rs`) et le dessine
  (`window/extensions/frames.rs`) ; le panneau reçoit l'album, la scène et
  la tête de lecture, ce qu'il n'avait pas besoin de connaître.
- Une vignette coûte une image d'album par demi-seconde de tête de lecture
  et par angle : neuf angles pendant une minute de lecture, un peu plus de
  mille images de 171 × 96, demandées une à une, gardées dans le plafond
  de 600 images de la mémoire et sur le disque. En lecture, les vignettes
  ont du retard sur le moniteur ; arrêtées, elles montrent l'image à la
  demi-seconde près.
- Tout paquet qui parle de clips s'en sert : avant et après un
  étalonnage, choix d'une prise, cadre d'un recadrage.
- Aucun outil MCP de plus : le catalogue reste à 30 (ADR 0007).

## Alternatives rejetées

### Une image rendue par l'extension (PNG en base64, ou un chemin)
Elle ouvre la fenêtre à des octets venus d'un programme tiers (décodeur
d'image exposé, taille à borner par image), et elle ne suit pas la tête de
lecture sans rappeler `panel_render` à chaque image, ce que la borne d'un
appel en vol par extension interdit. La fenêtre a déjà l'image, par le
serveur.

### Rappeler `panel_render` quand la tête de lecture bouge
Un appel par image de lecture, à travers un processus Python qui relit la
timeline par HTTP : des dizaines de millisecondes chacun, un appel en vol à
la fois. Les vignettes seraient toujours en retard, et les boutons toujours
grisés.

### Des touches sur les boutons plutôt que sur des vignettes
Le besoin est de voir l'angle avant de le choisir ; un bouton « Angle 2 »
ne montre rien. Une touche sur un bouton reste possible plus tard, par un
ticket à lui, si un paquet en a l'usage.

### Une vue multicaméra dans le moniteur, dans le cœur
C'est ce que font Premiere et Resolve, mais c'est une fonction entière dans
le binaire : l'inverse de SV-529, qui veut chaque fonction en plus dans un
paquet.
