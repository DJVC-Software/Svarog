# {{titre}}

Une extension Svarog, en Python. Le guide est `docs/extensions/` du dépôt
de Svarog.

## Ce qu'il faut

- Python 3.11 ou plus récent ;
- le SDK MCP officiel, version 2 : `pip install --user "mcp>=2"`.

## Essayer

```sh
python3 -m unittest
```

## Brancher dans Svarog

1. Ce dossier doit être dans le dossier `extensions/` des données de Svarog
   (`svarog-mcp extension new` l'y crée par défaut).
2. Réglages › Extensions : coche « {{titre}} », après avoir relu sa commande.
3. Ouvre un projet : l'onglet Extensions, à côté de Médias, montre l'outil
   « Dire bonjour ».
4. Après chaque changement de `main.py`, clique « Recharger » dans Réglages
   › Extensions : l'extension repart avec son nouveau code. Un changement
   d'`extension.toml` la rend inactive : coche-la de nouveau.

## Monter sur le projet

Pour changer le projet, connecte-toi au serveur de Svarog que nomme
`svarog["server"]`, avec l'en-tête `Authorization: Bearer
<svarog["token"]>`, et appelle ses outils comme un agent (`timeline_edit`,
`media_import`…). L'exemple `examples/extensions/marqueur/` du dépôt pose
un marqueur de cette façon.
