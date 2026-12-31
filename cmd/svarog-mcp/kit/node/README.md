# {{titre}}

Une extension Svarog, en JavaScript pour Node. Le guide est
`docs/extensions/` du dépôt de Svarog.

## Ce qu'il faut

- Node 20 ou plus récent ;
- ses dépendances : `npm install` dans ce dossier.

## Essayer

```sh
npm install
npm test
```

## Brancher dans Svarog

1. Ce dossier doit être dans le dossier `extensions/` des données de Svarog
   (`svarog-mcp extension new` l'y crée par défaut).
2. Réglages › Extensions : coche « {{titre}} », après avoir relu sa commande.
3. Ouvre un projet : l'onglet Extensions, à côté de Médias, montre l'outil
   « Dire bonjour ».
4. Après chaque changement de `server.mjs`, clique « Recharger » dans
   Réglages › Extensions : l'extension repart avec son nouveau code. Un
   changement d'`extension.toml` la rend inactive : coche-la de nouveau.

## Monter sur le projet

Pour changer le projet, connecte-toi au serveur de Svarog que nomme
`svarog.server` (`StreamableHTTPClientTransport` du SDK), avec l'en-tête
`Authorization: Bearer <svarog.token>`, et appelle ses outils comme un agent
(`timeline_edit`, `media_import`…). L'exemple `examples/extensions/marqueur/`
du dépôt, en Python, pose un marqueur de cette façon.
