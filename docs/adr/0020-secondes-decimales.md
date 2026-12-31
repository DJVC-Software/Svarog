# ADR 0020 — Des secondes décimales, exactes, aux frontières
statut: accepté
date: 2026-12-23
remplace: —
ticket: SV-430

## Contexte

L'ADR 0007 (§ Temps) n'admet que deux écritures d'un temps en entrée :
`"num/den"` et `"HH:MM:SS.mmm"`. Il rejette les secondes décimales
(`"2.5"`) en une phrase : « `"0.0333333"` n'est plus `1/30`, et l'agent
écrirait ce qu'il a lu ». L'ADR 0003 dit de la forme textuelle aux
frontières : « ce ne sera jamais un décimal », au sens d'un flottant.

Ce qu'on mesure trois mois plus tard (SV-430) : un agent qui monte un
épisode raisonne en secondes — ses répliques tombent à 1,48 s, 6,2 s —, et
il les convertit lui-même en fractions de la cadence avant chaque appel
(`round(t × 25)/25`). Le script de montage des épisodes 3D porte une
fonction pour cela seul. Chaque conversion coûte des tokens, et c'est à
elle qu'il se trompe, pas au serveur.

Deux faits rendent le rejet de l'ADR 0007 moins fort qu'il n'y paraît :

- Une écriture décimale **finie** est un rationnel exact : `"1.48"` vaut
  `148/100`, sans perte, comme `"00:00:01.480"` vaut `1480/1000`. Le
  domaine sait déjà la lire ainsi (`Timecode::from_decimal`, SV-288), pour
  les durées que ffprobe imprime.
- L'écart que l'ADR 0007 redoute — `"0.0333333"` au lieu de `1/30` — existe
  déjà avec `"00:00:00.033"`, admis : c'est le domaine qui dit ensuite si
  la valeur tombe sur une trame (`off_frame`, qui nomme la trame qui la
  contient), jamais un arrondi silencieux.

## Décision

En entrée, un instant ou une durée s'écrit aussi en **secondes décimales,
en chaîne** : un signe `-` facultatif, des chiffres ASCII, puis
facultativement un point et **un à neuf** chiffres — `"12"`, `"1.48"`,
`"-0.5"`. La valeur est le rationnel exact `chiffres / 10^n`, lu par
`Timecode::from_decimal`, sans flottant intermédiaire.

Restent refusés par `invalid_time` : un exposant (`"1e3"`), un point sans
chiffre d'un côté (`"1."`, `".5"`), plus de neuf décimales (le
dénominateur sortirait de `u32`), un `+`, des espaces, une virgule.

**Un nombre JSON reste hors schéma** (`invalid_params`). `serde_json` lit
`1.48` en `f64` avant que l'outil ne le voie ; `0.1` y est déjà
`0.1000000000000000055…`, et le texte écrit par l'agent est perdu. L'ADR
0003 interdit ce flottant, et deux guillemets ne coûtent rien.

La sortie ne change pas : `x` en `"num/den"`, `x_display` en
`"HH:MM:SS.mmm"`. L'agent qui recopie un champ de réponse recopie toujours
le rationnel.

Le reste de l'ADR 0007 § Temps tient : les deux formes d'avant gardent
leur grammaire, et ce que le domaine refuse (`off_frame`, `precision`) se
refuse de même quelle que soit l'écriture.

## Conséquences

- `crates/mcp/src/tools/time.rs` gagne une troisième lecture, qui ne
  recouvre pas les deux autres : seule l'horloge porte des deux-points,
  seul le rationnel une barre oblique.
- Tout appel valide avant l'est encore ; des appels refusés avant
  (`"2.5"`, `"2"`) passent. Les descriptions des champs de temps le disent,
  et l'instantané de `tools/list` change en conséquence.
- Un agent peut écrire un instant hors trame plus facilement
  (`"0.03"` à 25 i/s). Le refus `off_frame` porte la trame qui le contient,
  en `"num/den"` : l'agent la recopie.
- Le test qui fixait le refus de `"2.5"` et de `"2"` est réécrit pour les
  accepter ; ceux de `"1e3"`, `".5"` et des dix décimales prennent sa place.

## Alternatives rejetées

### Un nombre JSON (`"at": 1.48`)

- Lu en `f64` par `serde_json` avant l'outil : la perte a lieu avant toute
  règle de Svarog. La feature `arbitrary_precision` de `serde_json`
  garderait le texte, mais elle change la représentation de tous les
  nombres du serveur et de `rmcp`, pour économiser deux guillemets.

### Arrondir à la trame la plus proche

- `"1.47"` à 25 i/s deviendrait `37/25` (1,48 s) sans que l'agent le
  sache. C'est la perte silencieuse que l'ADR 0003 interdit ; le refus
  `off_frame`, qui nomme la trame, rend la même information sans mentir.

### Garder le refus de l'ADR 0007

- La conversion se fait alors côté agent, à chaque appel, par du code ou
  par le modèle : c'est elle qui coûte et qui se trompe (SV-430). Le
  serveur fait la même conversion exactement, une fois.
