# ADR 0019 — Des extensions, qui montent par le serveur
statut: accepté
date: 2026-12-23
remplace: —
ticket: SV-406

## Contexte

Le propriétaire veut un « système de plugins » : ajouter à Svarog des
fonctions qu'il n'a pas (un générateur de miniatures, un traitement audio
maison, un import depuis un autre service) sans les écrire dans le dépôt.

Ce qui existe au 2026-12-23 :

- Chaque geste de la fenêtre est un appel du serveur MCP `svarog-mcp`
  (ADR 0014). Le serveur se partage en HTTP entre plusieurs clients sur le
  même projet (ADR 0016), et chacun voit ce que les autres changent
  (ADR 0017). Un client de plus ne demande donc aucun nouveau chemin de
  montage.
- Le serveur compte 21 outils sur 30 permis (§2.6).
- §7 interdit le shell et tout outil « exécuter une commande », et ne laisse
  sortir sur le réseau que des adaptateurs déclarés. L'ADR 0014 interdit à
  Svarog d'exécuter du code « venu d'une demande ».
- Les logiciels comparables chargent des greffons dans leur processus
  (OpenFX, VST, extensions Python de Blender, panneaux CEP/UXP de Premiere).

## Décision

**Une extension est un programme que l'utilisateur installe, et qui parle
MCP.** Elle vit dans un dossier `extensions/<nom>/` des données de Svarog
(`~/.local/share/svarog/extensions` sous Linux), avec un manifeste
`extension.toml` :

```toml
name = "miniatures"          # [a-z0-9-], 1 à 40 caractères, = nom du dossier
title = "Miniatures YouTube" # affiché
version = "0.1.0"
description = "Tire trois miniatures du clip choisi."
command = ["python3", "main.py"]   # argv, lancé depuis le dossier, sans shell
```

**Seule la fenêtre lance une extension, et seulement sur un geste de
l'utilisateur.** Le serveur MCP ne lance jamais d'extension, et aucun outil
MCP n'en déclenche une : un agent ne peut pas faire exécuter un programme.
§7 et l'ADR 0014 restent vrais pour le serveur.

**La fenêtre est client MCP de l'extension (stdio).** Elle liste ses outils
(`tools/list`) et les montre dans un panneau « Extensions » de la page
Montage. Lancer un outil appelle `tools/call` avec les arguments que son
schéma demande, plus un objet `svarog` réservé :

```json
{"svarog": {"server": "http://127.0.0.1:PORT/mcp", "token": "…",
            "project": "/abs/projet.svarog", "playhead": "5/2",
            "selection": ["clip-id", "..."]}}
```

**L'extension monte par le serveur de Svarog, comme un agent.** Elle se
connecte à `server` (le transport HTTP partagé, ADR 0016) et appelle les
outils publics : `timeline_edit`, `media_import`, `text_layer_edit`… Ses
modifications passent la même validation, entrent dans le même historique
(Annuler les défait), et la fenêtre les voit arriver (ADR 0017). Un fichier
qu'elle produit entre par `media_import`, donc sous une racine déclarée.

**Confiance explicite.** Une extension trouvée dans le dossier est inactive
tant que l'utilisateur ne l'a pas activée dans Réglages, qui montre sa
commande exacte. La fenêtre retient l'activation avec l'empreinte SHA-256 du
manifeste : un manifeste modifié redevient inactif. Une extension s'exécute
avec les droits de l'utilisateur, comme un greffon Blender ; Svarog ne la
confine pas, et le dit dans Réglages.

**Bornes.** Un appel d'outil d'extension dure au plus 10 minutes, se
montre en cours dans le panneau, s'arrête sur demande (le processus est tué).
Une réponse de plus de 1 Mio est refusée. Le processus d'une extension vit
tant que la fenêtre a son projet ouvert, et meurt avec elle.

## Conséquences

- Aucun outil MCP de plus ; le budget de 30 reste à 21.
- Une extension s'écrit dans n'importe quel langage qui a un SDK MCP.
  `docs/extensions.md` donne un exemple complet, et le dépôt en porte un dans
  `examples/extensions/` (Python, sans dépendance hors SDK), testé.
- La fenêtre gagne un client MCP stdio de plus (elle en a déjà un pour
  `svarog-mcp`) et un panneau ; Réglages gagne une liste d'extensions.
- Le serveur partagé HTTP doit tourner pour qu'une extension monte. Quand au
  moins une extension est active, la fenêtre lance son serveur en HTTP sur
  la boucle locale (port libre, jeton de la porte de l'ADR 0016) au lieu de
  stdio, et donne ce jeton à l'extension dans l'objet `svarog`, jamais en
  argument de commande. Sans extension active, rien ne change.
- Une extension malveillante peut tout ce que peut l'utilisateur. La
  confiance explicite et l'empreinte le rendent visible, pas impossible.
- Pas d'effets vidéo temps réel par extension : un filtre par image
  passerait par un autre mécanisme (une décision à part, si le besoin vient).

## Alternatives rejetées

### Charger des bibliothèques dynamiques dans le processus
Rust n'a pas d'ABI stable : une extension `.so` se recompile à chaque version
de Svarog et du compilateur, et un plantage d'extension tue la fenêtre. Il
faudrait de l'`unsafe` hors de l'adaptateur FFI, ce que §2 interdit.

### Un interpréteur embarqué (Lua, Rhai, WASM)
Chaque option ajoute un langage et une API à maintenir, en double de l'API
MCP qui existe déjà. WASM confinerait, mais une extension utile appelle des
programmes et le réseau : il faudrait ouvrir ces portes une à une, pour un
gain que la confiance explicite donne déjà au niveau visé.

### Un outil MCP `extension_run`
Il donnerait à un agent le pouvoir de lancer un programme : c'est l'outil
« exécuter une commande » que §7 interdit, sous un autre nom.
