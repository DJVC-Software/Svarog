# Multicaméra

Le paquet qui aligne plusieurs prises d'une même scène par le son, puis
coupe d'un angle à l'autre en les regardant côte à côte (SV-536). Il
s'installe depuis le catalogue (Réglages › Extensions › Catalogue, ou
`svarog-mcp extension install multicam`).

## Ce qu'il faut

- Python 3.11 ou plus récent, et le SDK MCP officiel, version 2 :
  `pip install --user "mcp>=2"` ;
- numpy : `pip install --user numpy` ;
- ffmpeg, celui de Svarog : cherché dans `SVAROG_FFMPEG_DIR`, puis dans le
  `PATH`.

S'il en manque un, l'onglet le dit à la place du bouton, et
« Synchroniser » le refuse sans rien poser.

## S'en servir

1. Posez les prises sur la timeline, n'importe où : les caméras et le micro.
2. Choisissez-les (Maj+clic), la référence d'abord, puis, dans l'onglet
   « Multicam », **Synchroniser les prises choisies**. Les clips choisis
   sont remplacés par des pistes alignées : « Angle 1 », « Angle 2 »… (muettes,
   elles servent de source), « Micro 1 »…, et « Montage » en haut, qui
   porte l'angle 1. Sans micro, le son de l'angle 1 est posé sur « Son ».
3. Placez la tête de lecture, puis cliquez un angle ou pressez sa touche,
   1 à 9 : « Montage » passe sur lui jusqu'à la fin du plan.

Chaque geste est un pas de l'historique : Ctrl+Z défait une coupe, ou la
synchronisation entière.

## Comment il marche

| Outil | Ce qu'il fait |
|---|---|
| `panel_render` | les blocs de l'onglet : le bouton, ou les angles (bloc `frames`) et leurs décalages |
| `multicam_sync` | décode le son de chaque prise (mono, 8 kHz, 300 premières secondes), le corrèle par FFT à la référence, puis pose les prises en un seul `timeline_edit` ; `paths` pour donner des fichiers plutôt que les clips choisis |
| `multicam_cut` | coupe « Montage » à la tête de lecture sur l'angle donné, au même instant de la scène |

Un pic de corrélation moins net que 8 écarts types refuse la prise : deux
prises sans son commun ne sont jamais alignées au hasard.

## Épreuves

```sh
python3 -B -m unittest
```

Sans Svarog ni réseau : les prises sont générées par `ffmpeg -f lavfi`.
L'épreuve contre le vrai serveur est `cmd/svarog-mcp/tests/review/multicam.rs`.
