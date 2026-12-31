# Les outils d'une extension

La fenêtre est client MCP de l'extension, sur son entrée et sa sortie
standard. Elle passe la poignée de main (`initialize`), lit ses outils
(`tools/list`, toutes pages), puis appelle celui qu'on lance (`tools/call`).

## Le formulaire

Chaque outil a sa carte dans l'onglet Extensions : son `title` (sinon son
`name`), sa `description`, et un formulaire tiré de son `inputSchema`.

| Propriété du schéma | Champ |
|---|---|
| `"type": "string"` | texte |
| `"type": "string"` avec `enum` | liste |
| `"type": "number"` | nombre |
| `"type": "integer"` | entier |
| `"type": "boolean"` | case |
| `"type": "object"` ou `"array"` | texte, tapé en JSON |

Le `title` d'une propriété en est l'étiquette, sa `description` l'aide au
survol, son `default` la valeur de départ ; une propriété de `required` doit
être remplie. Une propriété nommée `svarog` n'est jamais montrée.

## L'objet `svarog`

Chaque appel reçoit, en plus des champs du formulaire, un objet `svarog` que
la fenêtre écrit et qui remplace tout champ de ce nom :

```json
"svarog": {
  "server": "http://127.0.0.1:41873/mcp",
  "token": "…",
  "project": "/home/vous/films/essai.svarog",
  "playhead": "5/2",
  "selection": ["clip-7", "clip-9"]
}
```

| Clé | Ce qu'elle porte |
|---|---|
| `server` | le point MCP HTTP du serveur de Svarog, où monter |
| `token` | le jeton que sa porte exige, neuf à chaque ouverture ; `null` s'il n'en exige pas |
| `project` | le chemin absolu du projet ouvert |
| `playhead` | la tête de lecture, en secondes rationnelles `"num/den"`, la forme qu'attendent les outils du serveur |
| `selection` | les identifiants des clips choisis |

Déclarez `svarog` comme objet facultatif dans votre schéma : votre SDK le
laisse alors passer, et le formulaire ne le montre pas.

## La réponse

Les blocs de texte de la réponse s'affichent sous la carte, l'un sous
l'autre ; à défaut, son contenu structuré en JSON. Une réponse `isError`
s'affiche en orange, « Erreur : … ». Une erreur de protocole (outil
inconnu, arguments refusés) s'affiche « Perdu : … » et l'extension reste
prête.

## Les bornes

| Borne | Valeur | Au-delà |
|---|---|---|
| poignée de main et `tools/list` | 30 secondes | l'extension est montrée arrêtée, Relancer la relance |
| un appel | 10 minutes | l'extension est tuée puis relancée |
| un message | 1 Mio | refusé, l'extension tuée puis relancée |
| appels en vol | un par extension | Lancer est grisé pendant l'appel ; Arrêter tue l'extension, puis la relance |

Une extension vit tant que le projet est ouvert, et meurt avec lui. Une
extension qui meurt d'elle-même ne se relance pas seule : sa carte offre
Relancer, et Recharger, dans Réglages, les relance toutes.
