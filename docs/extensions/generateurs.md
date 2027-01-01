# Les générateurs de médias

Un générateur fabrique un média — une vidéo, un son, une image — à partir
de valeurs qu'on règle : un graphe animé, une scène 3D, un titre. Le projet
ne garde pas seulement le fichier, il garde la **recette** : l'extension,
le générateur, les valeurs. Changer une valeur refait le fichier en
arrière-plan, et le clip passe au nouveau quand il est prêt. Les décisions
sont dans l'[ADR 0021](../adr/0021-medias-generes.md) et
l'[ADR 0022](../adr/0022-le-serveur-lance-les-generateurs-actives.md).

L'exemple complet est [`examples/extensions/graphes`](../../examples/extensions/graphes) :
une courbe, des barres, une carte de liens d'enquête, en Python avec pycairo.
[`examples/extensions/scene-blender`](../../examples/extensions/scene-blender)
fait d'une scène Blender une recette : un `.blend`, un script de scène ou
une démonstration construite par code, rendue par `blender -b`, avec la
caméra, la lumière, le texte et le moteur réglables. Il montre aussi un
générateur qui lance lui-même un autre programme : l'annuler doit
l'arrêter aussi, puisque Svarog ne tue que le processus qu'il a lancé.
[`examples/extensions/scene-three`](../../examples/extensions/scene-three)
rend une page web three.js image par image dans un Chromium sans fenêtre,
piloté par le protocole DevTools sur deux tubes : la page reçoit l'instant
de chaque image par `window.svarogFrame(t)`, n'a ni réseau ni profil
persistant, et three.js est livré avec l'exemple.
[`examples/extensions/titres`](../../examples/extensions/titres), un paquet
du catalogue (SV-535), dessine des titres animés transparents : un bandeau
bas, un titre d'ouverture, un compteur, un appel à s'abonner. Ses
mouvements se règlent en secondes, pas en fraction de la durée.

## Le manifeste

Une extension de générateurs dit `provides = ["generator"]`, et rien
d'autre : sa commande se lance **une fois par génération**, elle ne reste
pas lancée et ne parle pas MCP. Chaque générateur a sa section
`[[generator]]`, chacun de ses paramètres sa section `[[generator.param]]`,
dans l'ordre où l'inspecteur les montrera.

```toml
name = "graphes"
title = "Graphes animés"
version = "0.1.0"
command = ["python3", "main.py"]
provides = ["generator"]

[[generator]]
id = "barres"
title = "Barres qui montent"
output = "video_alpha"
duration = "5"
frame_rate = "30"
width = 1920
height = 1080

[[generator.param]]
name = "title"
title = "Titre"
kind = "text"
default = "Budget"
max_length = 80
group = "Textes"
```

| Champ de `[[generator]]` | Exigé | Règle |
|---|---|---|
| `id` | oui | `a-z`, `0-9`, `-`, de 1 à 40 caractères, unique dans l'extension |
| `title` | oui | non vide, 200 caractères au plus |
| `description` | non | ce que le générateur fait |
| `output` | oui | `video`, `video_alpha` (garde la transparence), `audio`, `image` |
| `duration` | non | secondes décimales, de plus de 0 à 600 ; `"5"` par défaut |
| `frame_rate` | non | `"30"` ou `"30000/1001"`, de 1 à 120 ; `"30"` par défaut |
| `width`, `height` | non | de 16 à 7680 pixels ; 1920 × 1080 par défaut |

| Champ de `[[generator.param]]` | Pour | Règle |
|---|---|---|
| `name` | tous | `a-z`, `0-9`, `_`, de 1 à 40 caractères ; la clé de la valeur |
| `title`, `description`, `group` | tous | l'étiquette, l'aide, le groupe de l'inspecteur |
| `kind` | tous | `number`, `bool`, `color`, `text`, `choice`, `file` |
| `default` | tous sauf `file` | une valeur que le paramètre admet ; exigée pour `number` et `color` |
| `min`, `max`, `step` | `number` | `min` et `max` exigés et finis ; `step`, s'il est là, compte depuis `min` |
| `max_length` | `text` | de 1 à 2 000 caractères ; 200 par défaut |
| `choices` | `choice` | de 1 à 64 choix distincts ; le premier est le défaut |
| `extensions` | `file` | `["csv", "json"]` : les extensions admises, sans point |

Tout le reste est refusé au chargement, et Réglages montre la phrase qui
dit pourquoi : un genre inconnu, un `min` sur un texte, un défaut hors
bornes, un fichier avec un défaut, deux paramètres du même nom,
`generator` mêlé à `tools`.

Une valeur s'écrit d'une seule façon : un nombre entier sans décimale, une
couleur en `#rrggbbaa` minuscules (`#e4572e` devient `#e4572eff`). C'est
cette écriture que le générateur reçoit.

## Le contrat du processus

Svarog lance la commande du manifeste **sans shell**, depuis le dossier de
l'extension, avec l'environnement de l'utilisateur, une fois par
génération.

**L'entrée** porte une seule ligne JSON, puis se ferme :

```json
{"svarog_generator": 1, "generator": "barres",
 "values": {"title": "Budget", "color": "#3d8bfdff", "show_values": true},
 "output_dir": "/…/projet.svarog.d/generated/.3f9c….partial",
 "output": "video_alpha", "duration": "5/1", "frame_rate": "30/1",
 "frames": 150, "width": 1920, "height": 1080}
```

| Clé | Ce qu'elle porte |
|---|---|
| `svarog_generator` | la version du contrat, `1` ; refusez une version que vous ne connaissez pas |
| `generator` | l'`id` du générateur demandé |
| `values` | une valeur par paramètre, jugée contre le manifeste ; `null` pour un fichier non choisi |
| `output_dir` | un dossier **vide**, où écrire |
| `duration`, `frame_rate` | des fractions `"num/den"` |
| `frames` | le nombre d'images, `duration × frame_rate` arrondi au-dessus |
| `width`, `height` | la taille des images |

**La sortie** du générateur va dans `output_dir` :

- soit des **images numérotées**, `00001.png`, `00002.png`… — en PNG, la
  transparence est gardée ;
- soit **un seul fichier** : une vidéo, un son ou une image.

**La sortie standard** ne porte que des lignes JSON, une par message :

| Ligne | Sens |
|---|---|
| `{"progress": 0.4}` | la fraction faite, de 0 à 1 |
| `{"error": "pycairo manque : pip install --user pycairo"}` | pourquoi la génération échoue, en clair ; écrivez-la avant de sortir en échec |

Une ligne qui n'est pas du JSON est ignorée. Écrivez vos traces sur la
**sortie d'erreur** : Svarog la garde dans le journal
`extensions/<nom>.generate.log` de son cache.

**Le code de sortie** dit le résultat : `0` réussi, autre chose échoué. Un
succès qui n'a rien écrit compte comme un échec.

**Une dépendance qui manque** se dit par une ligne `error` qui la nomme et
dit comment l'installer ; jamais par une trace Python que personne ne lit.

## Ce que Svarog borne

| Borne | Valeur | Au-delà |
|---|---|---|
| une génération | 30 minutes | le processus est arrêté, la génération échoue |
| générations en même temps | deux sur tout le serveur | les suivantes attendent leur tour |
| générations par média | une | une nouvelle valeur arrête la précédente |

**Arrêter, c'est tuer le processus** : à la borne, quand une nouvelle
valeur arrive, quand on annule. Un générateur n'a pas à écouter de signal ;
ce qu'il a écrit dans `output_dir` est jeté.

## Ce que Svarog fait du fichier

Un dossier de sortie réussi est renommé sous la **clé** de la recette,
dans le répertoire frère du projet : `<projet>.svarog.d/generated/<clé>/`.
La clé hache la recette (générateur, valeurs, durée, cadence, taille), la
version de l'extension et le contenu de chaque fichier d'entrée. Une
recette inchangée a la même clé et ne régénère rien ; une valeur remise à
ce qu'elle était reprend son dossier sans relancer le générateur. Changez
la `version` du manifeste quand votre code change ce qu'il dessine : les
recettes se régénéreront.

Le média garde son ancien fichier jusqu'à ce que le nouveau soit prêt, puis
bascule ; un échec garde l'ancien et dit pourquoi. Le rendu final n'attend
jamais un générateur : il rend le fichier du cache, et refuse
(`not_generated`) un montage qui cite une recette jamais générée.

Un fichier d'entrée rangé sous le dossier du projet est gardé **relatif à
lui**, avec `/` pour séparateur : `donnees/prix.csv`. La clé hache cette
forme écrite, si bien qu'un projet déplacé avec ses fichiers garde ses
clés et ne régénère rien ; le générateur, lui, reçoit toujours le chemin
absolu. Un fichier hors du dossier du projet reste absolu. Un chemin
relatif donné par l'agent l'est au dossier du projet, sans `..`.

Le cache voyage avec le projet : ouvert sur un poste sans l'extension, le
projet sert le dernier fichier généré, et la recette est dite non
régénérable.

À l'ouverture du projet, **le ménage du cache** efface chaque dossier
`generated/<clé>/` qu'aucune recette ne cite plus : ni la clé du fichier
qu'un média sert, ni celle de sa recette actuelle. Les valeurs quittées
pendant une séance gardent leur dossier jusque-là, pour qu'une valeur
remise ou un retour dans l'historique le reprenne sans régénérer ;
l'historique, lui, ne survit pas à la fermeture.

## Activer, et qui lance

Une extension de générateurs s'active dans **Réglages › Extensions**, comme
les autres, sous l'empreinte de son manifeste. Une fois activée, **le
serveur de Svarog la lance quand une recette le demande** — celle d'un
agent comme celle de la fenêtre (ADR 0022). Sa ligne dans Réglages le dit,
sous son titre, avant même qu'on la coche (SV-518). Un agent ne choisit que le
générateur et des valeurs jugées contre le manifeste ; il ne peut faire
lancer que ce que vous avez activé.

## Poser une recette par MCP

`media_import` prend `recipe` au lieu de `path` :

```json
{"recipe": {"extension": "graphes", "generator": "barres",
            "values": {"title": "Budget"}, "duration": "4"},
 "track": "Titres", "at": "12"}
```

La réponse rend `media_id` et `generated.state` (`generating`, ou `ready`
si le cache avait déjà le fichier). `recipe: {"media_id": "…", "values":
{…}}` règle une recette posée. Une valeur hors bornes est refusée en
`invalid_params`, `details.parameter` vaut `recipe.values.<nom>`.
`media_info` redit l'état : `ready`, `generating` avec `progress` et
`elapsed` (secondes), `failed` avec `reason`, `never_generated`, `stale`.
`media_list` et la ressource du projet le disent aussi, sous `generated`,
sur chaque ligne d'un média généré, même jamais généré (SV-513) ;
`media_list {"generated": true}` ne rend que ces lignes-là (SV-518).

`recipe: {"media_id": "…", "cancel": true}` arrête la génération en cours
sans toucher la recette ; rien d'autre ne l'accompagne. Poser et régler une
recette sont des pas d'historique, nommés `media_recipe` : `timeline_edit`
`undo` rend la recette d'avant et reprend son dossier du cache, sans
régénérer ; après une pose, il retire le média et arrête sa génération, et
`redo` le repose sous son identifiant (SV-518). Une pose sur `track` fait
deux pas : le clip se défait d'abord, puis le média.

## Régler à la main

Choisir un clip dont le média est généré montre, dans l'inspecteur, la
carte « Généré par <titre de l'extension> » : le générateur, l'état — la
barre et le temps qui reste, « Annuler la génération », ou la cause d'un
échec —, puis un réglage par paramètre, rangés sous leurs `group` dans
l'ordre où le manifeste les nomme, ceux sans groupe d'abord, et la durée.
Un réglage n'écrit qu'au relâchement ou à Entrée. **Fichier › Nouveau
média généré…** pose une recette d'un générateur actif à ses valeurs par
défaut ; le média entre dans la liste des médias, d'où il se glisse sur la
timeline.
