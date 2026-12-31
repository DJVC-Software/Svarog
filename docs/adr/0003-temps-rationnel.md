# ADR 0003 — Temps rationnel
statut: accepté
date: 2026-09-14
remplace: —
ticket: SV-019

## Contexte

Un moteur de montage ne manipule que des instants et des durées, et il les
reçoit dans des bases différentes : échantillons audio (1/48000, 1/44100),
trames vidéo (1/25, 1001/30000 pour 29,97 i/s), millisecondes des sous-titres,
`time_base` propre à chaque flux ffmpeg (1/90000 en MPEG-TS, 1/15360 ou
1/12288 dans les MP4 encodés par x264). Chaque opération de la timeline —
insérer, couper, rogner, aligner une voix synthétique sur un segment source —
compare et additionne ces valeurs.

Trois exigences de `docs/INGENIERIE.md` en découlent :

- § 3.5 : l'invariant « aucune séquence d'opérations ne produit deux clips qui
  se chevauchent sur une piste » est tenu sous `proptest`, donc par égalité et
  comparaison strictes. Un invariant à tolérance n'est pas un invariant.
- § 2.5 : le compilateur `timeline -> filter_complex` est testé par instantanés
  à l'octet près ; ces tests s'exécutent sur trois OS (§ 5.1), la même timeline
  doit donc y produire le même graphe.
- § 4.2 : une opération sur 10 000 clips coûte moins d'une milliseconde, en
  O(log n), ce qui suppose des instants ordonnables et hachables pour servir de
  clés.

Le cas d'usage fondateur (§ 1) durcit la contrainte : cent vidéos localisées
sans intervention, chacune découpée en autant de segments qu'elle a de phrases
et de titres. Une dérive d'une fraction de trame par opération devient, en bout
de chaîne, une voix décalée de son image.

## Décision

Le temps est un **rationnel exact**, en secondes :

```rust
pub struct Timecode {
    num: i64,
    den: NonZeroU32,
}
```

- La valeur est `num / den` secondes. `num` est signé : une différence
  d'instants ou un décalage de ripple peuvent être négatifs. C'est `TimeRange`
  (SV-024) qui refuse une durée négative ou nulle, pas `Timecode`.
- `den` est `NonZeroU32`, pas `u32` : le zéro est refusé par le type, pas
  seulement par le constructeur (§ 3.4, un type construit est un type valide).
  § 2.3 écrit `den: u32` ; cet ADR précise ce point dans le sens de SV-023,
  la mise à jour de § 2.3 est listée dans les conséquences.
- Deux instants sont égaux, ordonnés et hachés **par valeur** : `1/2` et `2/4`
  sont le même instant. `Eq`, `Ord` et `Hash` sont cohérents entre eux.
- Une cadence (`FrameRate`) est aussi un rationnel : `24000/1001`, jamais
  `23.976`.
- **Aucune perte silencieuse.** Une conversion vers une autre base (`rescale`)
  qui ne tombe pas juste renvoie une erreur `Precision`. L'arrondi existe, sous
  un nom qui le dit (`rescale_round`) et avec une règle d'arrondi documentée.
- **Aucun débordement silencieux.** Les intermédiaires se calculent en `i128` ;
  un résultat qui ne tient pas dans `i64`, ou un dénominateur commun qui ne
  tient pas dans `u32`, est une erreur `Overflow`. Jamais un wrap, jamais une
  saturation.
- Par conséquent, l'arithmétique est faite de méthodes qui renvoient `Result`
  (`checked_add`, `checked_sub`, `checked_mul`), et `Timecode` n'implémente ni
  `Add`, ni `Sub`, ni `Mul` : un opérateur de `std` ne peut ni rendre une
  erreur ni paniquer (§ 2.4).
- Le type est écrit à la main dans `crates/timeline` : la liste des dépendances
  du domaine (`std`, `serde`, `thiserror`, § 2.2) reste fermée.
- **`f64` n'apparaît qu'à l'affichage.** Et encore : `HH:MM:SS.mmm` et
  `HH:MM:SS:FF` se calculent en entiers. Dans le domaine, un `f64` en signature
  est un défaut de revue.
- Les temps reçus de l'extérieur sous forme flottante (horodatages whisper,
  alignement ElevenLabs, durées décimales de `ffprobe`) sont convertis **une
  fois, dans l'adaptateur**, avec un arrondi explicite vers la base de la
  timeline. Le domaine ne voit jamais le flottant.
- Sérialisé, un `Timecode` reste deux entiers. La forme textuelle admise aux
  frontières (outils MCP, CLI) relève de l'ADR des conventions MCP (jalon M7) ;
  ce ne sera jamais un décimal.

Ce que SV-023 implémente — normalisation, `FrameRate`, `Display`, `proptest` —
découle de cette liste et n'est pas répété ici.

## Conséquences

- Les invariants de timeline sont exacts et testables sous `proptest` ; les
  instantanés du compilateur de filtres sont reproductibles à l'octet.
- `Timecode` sert de clé de `BTreeMap` : les pistes s'indexent par instant, et
  les opérations en O(log n) du budget § 4.2 deviennent possibles.
- Toute `time_base` ffmpeg est un `AVRational` : le `pts` d'une trame devient
  un `Timecode` sans perte, et inversement.
- Coût arithmétique : un PGCD par opération et des intermédiaires `i128`.
  Négligeable devant la milliseconde du budget, mais mesuré : un banc
  `criterion` par budget (§ 3.5).
- Étendue : à `den = 48000`, `i64` couvre six millions d'années. Le risque
  n'est pas la portée mais le dénominateur commun, qui grandit quand on
  additionne des bases premières entre elles. Les bases en jeu (48000, 44100,
  24000, 30000, 90000, 15360…) partagent leurs facteurs et le PPCM reste petit ;
  le cas contraire est une erreur `Overflow` explicite, pas une corruption.
- Chaque adaptateur qui reçoit un flottant porte un arrondi explicite et le
  test qui le prouve. C'est le seul endroit où une précision se perd, et il
  est nommé.
- Les sorties brutes montrent des rationnels ; `Display` et les conventions
  MCP donnent la forme lisible à l'agent et à l'opérateur.
- Pas de `num-rational` : une centaine de lignes à maintenir dans le domaine,
  contre une dépendance de plus dans une liste fermée.
- Trois textes existants sont à ajuster par les tickets qui les portent, cet
  ADR ne les modifie pas :
  - SV-023 prévoit `Add`, `Sub`, `Mul<i64>` et ne nomme que `Precision` :
    ce sont `checked_add`, `checked_sub`, `checked_mul` renvoyant `Result`,
    `Error` gagne la variante `Overflow`, et le `proptest`
    `(a + b) - b == a` s'écrit sur ces méthodes.
  - SV-024 interdit la « durée nulle » : la durée négative l'est aussi, par la
    même variante ou une variante nommée.
  - `docs/INGENIERIE.md` § 2.3 écrit `Timecode { num: i64, den: u32 }` : à
    passer en `NonZeroU32`. Aucun ticket ne porte cette retouche à ce jour.

## Alternatives rejetées

### `f64` en secondes

Le choix par défaut de la plupart des bibliothèques, rejeté pour quatre raisons
mesurables :

- `1/30`, `1/1001` et `1/48000` n'ont pas de représentation binaire finie.
  Chaque opération arrondit ; l'erreur s'accumule au fil des insertions et des
  ripples, et deux instants qui devraient coïncider ne coïncident plus.
- L'égalité devient une tolérance (`|a - b| < ε`) dont la valeur dépend de la
  base et de la position dans la timeline. Le non-chevauchement n'est plus
  démontrable.
- `f64` n'est ni `Eq`, ni `Ord`, ni `Hash` (à cause de `NaN`) : pas de clé de
  `BTreeMap`, pas de structure ordonnée, pas d'instantané stable.
- Le formatage décimal d'un flottant dépend de la valeur et de
  l'implémentation ; un instantané qui contient `0.03333333333333333` n'est pas
  un contrat.

### Entier dans une base fixe unique

`i64` nanosecondes, `std::time::Duration`, ou les *flicks* (1/705 600 000 s),
conçus pour représenter exactement les cadences et fréquences usuelles.

- Nanosecondes et `Duration` : `1/30` s vaut 33 333 333,33 ns. Même dérive que
  `f64`, plus lente à détecter.
- Flicks : couvrent 24, 25, 30, 50, 60, 24000/1001, 44100, 48000, 90000… mais
  pas toute `time_base` ffmpeg. Le `1/15360` des MP4 x264 à 30 i/s donne
  705 600 000 / 15360 = 45 937,5 ; le `1/12288` des MP4 à 24 i/s, 57 421,875.
  Une base fixe trouve toujours une source qu'elle ne représente pas, et la
  perte se produit à l'import, en silence.

### Entier dans la base du projet

`i64` ticks dans une base choisie à la création du projet (1/48000 par exemple),
sans dénominateur porté par la valeur.

- C'est un cas particulier du rationnel : la base du projet est un `den` que
  `rescale` sait produire. Le rationnel ajoute la capacité de porter un instant
  dans la base native de son média, sans conversion, jusqu'à ce qu'une
  opération demande l'alignement.
- Sans dénominateur porté, l'import doit arrondir ou échouer : il faut de toute
  façon la machinerie `Precision`, mais sans le type qui la rend explicite.

### Crate `num-rational`

`Ratio<i64>` fournit le PGCD, l'arithmétique, et des variantes `checked_add`,
`checked_sub`, `checked_mul`, `checked_div` qui renvoient `None` au
débordement.

- Le domaine n'importe que `std`, `serde` et `thiserror` (§ 2.2). Ouvrir la
  liste pour cent lignes de code crée un précédent qui coûte plus que le code
  (et `num-rational` tire `num-traits` et `num-integer` avec lui).
- Le type expose aussi ce que cet ADR interdit : `Ratio::new` panique sur un
  dénominateur nul, et les opérateurs `+`, `-`, `*` existent avec la sémantique
  des entiers primitifs (panique en debug, wrap en release). Les `checked_*`
  sont disponibles, pas imposés ; la garantie « aucun débordement silencieux »
  reposerait sur la relecture, pas sur le type.
- Aucune notion de `Precision` : la conversion de base exacte-ou-erreur serait
  à écrire par-dessus.
