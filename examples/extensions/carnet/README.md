# Carnet, l'exemple d'un connecteur

L'exemple complet d'une extension qui fournit un connecteur de publication
à Diffusion (SV-498). « Carnet » est un service **fictif** : son API est
décrite ci-dessous, et l'épreuve du dépôt la rejoue sur un faux serveur
local (`crates/review/src/extension/outlet/tests/carnet.rs`). Pour un vrai
service, gardez la forme et changez les requêtes.

Le guide est `docs/extensions/connecteur.md`.

## Ce qu'il faut

- Python 3.11 ou plus récent ;
- le SDK MCP officiel, version 2 : `pip install --user "mcp>=2"`.

## Brancher

1. Copiez ce dossier dans le dossier `extensions/` des données de Svarog.
2. Réglages › Extensions : cochez « Carnet », puis cliquez Recharger : le
   connecteur se branche sans relancer la fenêtre.
3. Diffusion › Connexions : la carte « Carnet » attend une clé,
   `jeton@https://votre-instance`. Elle va au trousseau du système,
   jamais dans un fichier.
4. Au premier post publié par Carnet, Publier demande de confirmer.

## L'API de Carnet

Toutes les requêtes portent `Authorization: Bearer <jeton>`.

| Requête | Réponse |
|---|---|
| `GET /api/v1/me` | `{"email": "…"}` |
| `GET /api/v1/accounts` | `[{"id", "name", "network", "handle"}]` |
| `GET /api/v1/posts?since=<secondes Unix>` | `[{"id", "account", "at", "text", "link", "media", "views", "likes", "comments", "shares"}]` |
| `POST /api/v1/posts` `{"account", "text", "kind", "at", "ai", "media": [url]}` | `{"id"}` |

HTTP 401 devient « clé refusée », 429 « quota atteint », 5xx « en panne »,
une erreur de réseau « injoignable ».
