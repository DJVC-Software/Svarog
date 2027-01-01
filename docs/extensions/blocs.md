# Un onglet ou une carte fait de blocs

Une extension peut ajouter au panneau de gauche du montage **un onglet à
elle**, ou **une carte** en tête de la sienne dans l'onglet Extensions
(SV-498). Elle n'y dessine rien : elle rend des **blocs** (texte,
tableau, graphique, boutons), et la fenêtre les dessine dans son style
([guide de design](../design/README.md)). Aucun code de l'extension
n'entre dans la fenêtre.

L'exemple complet est [`examples/extensions/plans`](../../examples/extensions/plans) :
l'onglet « Plans » montre la durée de chaque plan vidéo et marque les plans
trop longs. Il est éprouvé contre le vrai serveur de Svarog par
`cmd/svarog-mcp/tests/review/plans.rs`.

## 1. Le manifeste

```toml
name = "plans"
title = "Plans"
version = "0.1.0"
command = ["python3", "main.py"]
provides = ["panel"]            # ou ["tools", "panel"] pour garder les formulaires

[panel]
title = "Plans"                 # le titre de l'onglet ou de la carte, 40 caractères au plus
glyph = "P"                     # une lettre ou un chiffre, sur la pastille
color = "#5a8ce6"               # la teinte de la pastille
place = "tab"                   # "tab" : un onglet ; "card" : une carte dans l'onglet Extensions
```

- `"panel"` dans `provides` exige la section `[panel]`, et la section exige
  `"panel"` ; un emplacement inconnu ou une pastille faite d'un symbole
  refusent le manifeste.
- Sans `"tools"`, l'extension n'offre aucun formulaire : ses outils ne
  s'appellent que par les boutons de ses blocs.
- L'extension tourne avec le projet, comme une extension d'outils : elle
  reçoit l'objet `svarog` à chaque appel (voir [`outils.md`](outils.md)).

## 2. L'outil `panel_render`

La fenêtre appelle `panel_render` :

- à la première image où l'onglet ou la carte se montre ;
- après chaque appel d'un autre outil de l'extension (un bouton, un
  formulaire) ;
- sur **Actualiser**, dans l'en-tête du panneau.

Il reçoit l'objet `svarog` et rien d'autre. Il rend `{"blocks": [...]}`, en
contenu structuré (un SDK le fait quand l'outil rend un objet), ou en texte
JSON. Une erreur (`isError`) se lit à la place des blocs. Un seul appel
court à la fois : pendant qu'il court, les boutons sont grisés.

## 3. Les blocs

Chaque bloc porte `type`. Un champ en trop, un type inconnu ou une borne
passée refusent **la réponse entière** ; la fenêtre dit pourquoi, en
nommant le bloc.

| `type` | Champs | Ce que la fenêtre dessine |
|---|---|---|
| `text` | `text` ; `style` : `title`, `body` (défaut), `detail`, `told` | un titre de section (13, fort), le texte courant, un détail en retrait (11), ou un constat en orange |
| `table` | `columns` : 1 à 8 titres ; `rows` : 200 lignes au plus, une cellule par colonne | un tableau rayé, les titres en retrait ; il défile s'il est plus large que le panneau |
| `chart` | `shape` : `bars` ou `line` ; `points` : 1 à 120 `{"label", "value"}` ; `title`, `unit` facultatifs | des barres à l'accent sur une piste grise, dans l'ordre des points, la valeur au bout ; ou une courbe graduée sur une aire légère, la valeur au survol |
| `buttons` | `buttons` : 1 à 6 `{"label", "tool", "arguments"?, "primary"?}` | une rangée de boutons ; le premier `primary` du panneau est plein, les autres neutres |
| `frames` | `frames` : 1 à 9 `{"clip_id", "label", "tool", "arguments"?, "key"?, "chosen"?}` ; un seul bloc `frames` par panneau | des vignettes côte à côte : l'image du clip `clip_id` sous la tête de lecture de la fenêtre, son libellé dessous ; chacune est un bouton (SV-536, ADR 0024) |

- Les cellules et les libellés sont des chaînes : écrivez les nombres à la
  française (« 3,0 s », « 12 345 »). Les valeurs d'un graphique sont des
  nombres ; la fenêtre les écrit à la française, avec `unit`.
- Un texte fait 2 000 caractères au plus ; un libellé, une cellule ou un
  titre, 200. Une réponse porte 64 blocs au plus, et 1 Mio en tout.
- Un bouton appelle `tool` avec `arguments`, plus l'objet `svarog`. Un outil
  que l'extension ne publie pas grise le bouton, sa raison au survol.
  Ce que l'outil répond s'affiche sous les blocs, puis les blocs sont
  redemandés.

### Les vignettes de clips (`frames`)

Une vignette ne porte **aucune image** : elle nomme un clip de la timeline
(`clip_id`, tel que `timeline_inspect` le rend), et la fenêtre dessine
l'image de ce clip sous **sa** tête de lecture, tirée de son album, comme
la bande de la timeline. L'image suit donc la tête de lecture sans que
`panel_render` soit rappelé, à la demi-seconde d'en dessous ; hors du
clip, la case dit « hors du plan », et « clip absent » pour un clip que la
scène n'a pas.

- Un clic appelle `tool` avec `arguments`, comme un bouton ; une vignette
  n'est jamais l'action principale.
- `key`, un seul chiffre de `"1"` à `"9"`, fait de même au clavier, sans
  modificateur, tant que le panneau est montré et qu'aucun champ texte n'a
  le focus. Deux vignettes n'ont pas la même touche.
- `chosen` trace l'accent autour de la vignette, et son libellé finit par
  « à l'antenne ».

L'exemple est [`examples/extensions/multicam`](../../examples/extensions/multicam) :
une vignette par angle, la touche de son numéro.

```json
{"blocks": [
  {"type": "text", "text": "3 plans · 3,0 s en moyenne", "style": "title"},
  {"type": "chart", "shape": "bars", "title": "Durée des plans", "unit": "s",
   "points": [{"label": "Plan 1", "value": 3.0}]},
  {"type": "table", "columns": ["Plan", "Durée"], "rows": [["1", "3,0 s"]]},
  {"type": "buttons", "buttons": [
    {"label": "Marquer les plans longs", "tool": "mark_long",
     "arguments": {"seconds": 4}, "primary": true}]}
]}
```

## 4. Ce qui reste vrai

Les bornes de l'[ADR 0019](../adr/0019-extensions.md) tiennent : seule la
fenêtre lance l'extension, après son activation dans Réglages sous
l'empreinte de son manifeste, et Recharger ne réactive jamais un manifeste
modifié. Les blocs ne sont que des données : la fenêtre n'exécute rien de
ce que l'extension envoie, et un bouton n'appelle que ses propres outils.
