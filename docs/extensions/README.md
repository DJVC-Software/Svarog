# Écrire une extension Svarog

Une extension ajoute des outils à la page Montage de la fenêtre Svarog, un
onglet ou une carte fait de blocs, un connecteur de publication à
Diffusion, des effets vidéo et audio pour les clips, ou des transitions
pour les coupes. C'est
un programme que vous installez, qui parle [MCP](https://modelcontextprotocol.io)
sur son entrée et sa sortie standard. La décision et ses raisons sont dans
l'[ADR 0019](../adr/0019-extensions.md).

> **Une extension s'exécute avec vos droits.** Svarog ne la confine pas : elle
> lit et écrit ce que vous pouvez lire et écrire. N'activez que celles dont
> vous connaissez l'auteur, et relisez la commande que Réglages montre.

| Page | Ce qu'elle tient |
|---|---|
| ce guide | la première extension, pas à pas |
| [`manifeste.md`](manifeste.md) | chaque champ d'`extension.toml` |
| [`outils.md`](outils.md) | ce que la fenêtre fait des outils : formulaire, objet `svarog`, réponses, bornes |
| [`blocs.md`](blocs.md) | un onglet ou une carte fait de blocs, et l'exemple Plans |
| [`connecteur.md`](connecteur.md) | un connecteur de publication pour Diffusion, et l'exemple Carnet |
| [`effets.md`](effets.md) | des effets vidéo et audio pour les clips, décrits en données, et l'exemple Rétro |
| [`generateurs.md`](generateurs.md) | des médias générés par une recette réglable, et l'exemple Graphes |
| [`transitions.md`](transitions.md) | des transitions pour les coupes, nommées dans une liste blanche d'`xfade`, et le paquet Transitions+ |

## 1. Créer le squelette

```sh
svarog-mcp extension new mon-outil            # Python, le défaut
svarog-mcp extension new mon-outil --node     # JavaScript, Node 20 ou plus
svarog-mcp extension new mon-outil --rust     # Rust, `rmcp`
```

La commande écrit un dossier `mon-outil/` dans le dossier des extensions de
Svarog, là où la fenêtre les cherche ; `--dir <dossier>` le pose ailleurs. Le
nom est fait de `a-z`, `0-9` et `-` ; un dossier qui existe déjà n'est jamais
écrasé.

| Système | Dossier des extensions |
|---|---|
| Linux | `~/.local/share/svarog/extensions/` (ou `$XDG_DATA_HOME/svarog/extensions/`) |
| macOS | `~/Library/Application Support/svarog/extensions/` |
| Windows | `%APPDATA%\svarog\data\extensions\` |

`SVAROG_DATA_DIR` remplace le dossier des données. Réglages › Extensions
montre le chemin exact.

Le squelette porte :

| Fichier | Python | Node | Rust |
|---|---|---|---|
| le manifeste | `extension.toml` | `extension.toml` | `extension.toml` |
| l'outil d'exemple, « Dire bonjour » | `main.py` | `server.mjs` (lancé par `main.mjs`) | `src/main.rs` |
| son épreuve | `test_main.py` | `server.test.mjs` | dans `src/main.rs` |
| ce qu'il faut, et comment le brancher | `README.md` | `README.md` | `README.md` |

**Tout passe en UTF-8.** Les lignes JSON lues sur l'entrée et écrites sur la sortie sont en UTF-8. Svarog lance chaque extension avec `PYTHONUTF8=1` et `PYTHONIOENCODING=utf-8`, pour qu'une extension en Python tienne ses tubes en UTF-8 même sous Windows ; une extension dans un autre langage lit et écrit en UTF-8 elle-même (SV-539).

## 2. L'essayer hors de Svarog

| Langage | Ce qu'il faut | L'épreuve |
|---|---|---|
| Python | `pip install --user "mcp>=2"` | `python3 -m unittest` |
| Node | `npm install` | `npm test` |
| Rust | Rust 1.85 | `cargo test`, puis `cargo build --release` |

L'épreuve parle à l'outil en MCP, comme la fenêtre le fera : elle liste les
outils, appelle « Dire bonjour » avec un objet `svarog` d'essai, et lit sa
réponse.

## 3. L'activer

1. Ouvrez **Réglages › Extensions** : l'extension y est listée avec sa
   commande exacte, un argument par bloc. Un manifeste faux y est montré
   refusé, avec sa raison.
2. Cochez-la : Réglages montre ce qu'elle apporte, sa commande, sa
   provenance et qu'elle tournera avec vos droits ; **Activer** confirme
   (SV-511). L'activation est retenue avec l'empreinte SHA-256
   d'`extension.toml` : si le manifeste change, l'extension redevient
   inactive jusqu'à ce que vous la cochiez de nouveau.
3. Ouvrez un projet. La fenêtre lance chaque extension activée, et l'onglet
   **Extensions**, à côté de Médias dans le panneau de gauche, montre ses
   outils, chacun avec son formulaire et son bouton **Lancer**.

Une extension se lance la première fois à l'ouverture d'un projet : c'est là
que la fenêtre choisit de servir son projet en HTTP pour que les extensions
y montent.

## 4. La changer, et Recharger

Changez le code de l'outil (`main.py`, `server.mjs`, ou `src/main.rs` puis
`cargo build --release`), puis cliquez **Recharger** dans Réglages ›
Extensions. La fenêtre relit le dossier, tue les extensions du projet ouvert
et les relance : leurs nouveaux outils et leurs nouveaux formulaires
paraissent, sans relancer la fenêtre ni le projet. Sur l'accueil, Recharger
choisit ce que le prochain projet ouvert lancera. Recharger branche aussi
à Diffusion le connecteur d'une extension activée, et retire celui d'une
extension désactivée (`connecteur.md`).

Recharger ne réactive pas un manifeste modifié : cochez-le de nouveau après
l'avoir relu. Si aucune extension n'était active à l'ouverture du projet, le
projet n'est pas servi en HTTP : fermez-le et rouvrez-le pour lancer la
première.

Les traces de l'extension (sa sortie d'erreur) sont gardées dans le cache de
Svarog, `extensions/<nom>.log`, vidé à chaque lancement. Écrivez-y, **jamais
sur la sortie standard**, qui porte MCP.

## 5. Installer, mettre à jour, retirer

Une extension écrite par un autre s'installe sans copier de dossier à la
main, dans **Réglages › Extensions** ou en ligne de commande (SV-511).

| Source | Réglages | Ligne de commande |
|---|---|---|
| un dossier | le champ, ou `Parcourir…` | `svarog-mcp extension install ~/src/miniatures` |
| une archive `.zip`, `.tar.gz` ou `.tgz` | le champ, ou `Archive…` | `svarog-mcp extension install miniatures.zip` |
| un dépôt Git | l'adresse dans le champ | `svarog-mcp extension install https://exemple.org/miniatures.git` |
| un paquet du catalogue | l'onglet « Catalogue », un clic, ou son nom dans le champ | `svarog-mcp extension install retro` |

- Seules les adresses `https://` et `git@` sont admises ; `file://`,
  `ext::` et les autres sont refusées. Le dépôt est cloné par
  `git clone --depth 1`, sans ses sous-modules, sans question de mot de
  passe.
- Le manifeste est jugé **avant** que rien n'entre dans le dossier des
  extensions, comme Réglages le jugera. Une archive peut porter son
  extension à la racine ou dans un seul dossier de tête. Une entrée qui
  sortirait de son dossier (`..`, chemin absolu), un lien symbolique ou dur,
  ou plus de 256 Mio ou 20 000 fichiers une fois extraits font refuser
  l'archive entière. Un dossier copié ne reprend pas son `.git` ; un lien y
  est refusé de même.
- **Un nom déjà installé n'est jamais remplacé sans le dire** : Réglages
  demande « La remplacer ? », la ligne de commande exige `--replace`.
- **Une extension installée arrive désactivée**, même si elle en remplace
  une qui était activée. Cocher sa case montre d'abord ce qu'elle apporte,
  sa commande exacte, sa provenance et qu'elle tournera avec vos droits ;
  elle ne s'active que par **Activer**.
- **Mettre à jour** avance une extension clonée par `git pull --ff-only`,
  et réinstalle les autres depuis leur source enregistrée (le dossier,
  l'archive, ou le paquet, relu dans son catalogue). Si son manifeste a changé, elle redevient
  inactive jusqu'à ce que vous la cochiez de nouveau ; sinon, Recharger
  relance son nouveau code. Une extension posée à la main n'a pas de source
  enregistrée : réinstallez-la.
- **Désinstaller…** demande confirmation, puis arrête le processus de
  l'extension s'il tourne, et efface son dossier.

```sh
svarog-mcp extension list                     # nom, version, état, provenance
svarog-mcp extension update miniatures
svarog-mcp extension remove miniatures        # demande ; --yes pour ne pas demander
```

La ligne de commande rend 0 quand c'est fait, 2 pour une ligne à corriger
(adresse refusée, source introuvable, nom ou paquet inconnu, argument
manquant), et 1
pour le reste (manifeste refusé, nom pris sans `--replace`, git en échec,
retrait refusé). Elle ne lance ni n'arrête aucune extension : une fenêtre
qui tient une extension retirée en ligne de commande l'arrête à
Recharger, ou en fermant son projet.

La provenance est gardée dans `.svarog-origin.json`, à côté du manifeste
(voir [`manifeste.md`](manifeste.md)).

### Le catalogue des paquets (SV-529)

Chaque fonction en plus de Svarog se télécharge comme un paquet, à la
demande : le cœur reste léger. Les exemples d'`examples/extensions/` ne
sont plus compilés dans le binaire ; ce sont les premiers paquets.

- **L'index** est `packages/index.json`, versionné dans le dépôt : pour
  chaque paquet, son nom, son titre, sa description, son rayon (montage,
  son, image, titres, génération, diffusion), sa version, la version de
  Svarog qu'il demande au moins, la taille et l'empreinte SHA-256 de son
  archive, son adresse, et ce qu'il apporte (`provides`).
- **Les archives** sont des `.tar.gz` jointes aux versions
  `paquet-<nom>-<version>` du dépôt public.
- **Rien ne se lit au démarrage** : l'index se télécharge quand on ouvre
  l'onglet « Catalogue », ou qu'on installe ou met à jour un paquet. Il se
  lit à `https://raw.githubusercontent.com/DJVC-Software/Svarog/main/packages/index.json`,
  ou à l'adresse que donne `SVAROG_PACKAGES_INDEX`. Seul https est lu, sauf
  `http://` vers le poste lui-même.
- **Une archive dont la taille ou l'empreinte diffère est refusée**, et rien
  ne reste. Un paquet qui demande un Svarog plus récent est refusé avant
  d'être téléchargé ; sans réseau, le message le dit et renvoie à
  l'installation depuis un dossier ou une archive, toujours possible hors
  ligne.
- **Un paquet passe par le même gestionnaire** qu'une archive : il arrive
  désactivé, et la case montre ce qu'il apporte avant de l'activer.

```sh
svarog-mcp extension catalogue                # nom, version, rayon, taille, état
svarog-mcp extension install retro            # le paquet « retro » du catalogue
```

`just paquets` fabrique les archives dans `target/paquets/` et réécrit
`packages/index.json` depuis `examples/extensions/` et
`packages/sources.toml` (rayon et version minimale de chaque paquet). Une
archive se refait à l'octet près ; une épreuve vérifie que l'index commité
est celui que les exemples donnent. Rien n'est publié : les archives se
joignent ensuite aux versions du dépôt public.

## 6. Monter sur le projet

Une extension ne touche jamais le fichier du projet : elle se connecte au
serveur de Svarog nommé par `svarog.server`, en MCP sur HTTP, avec l'en-tête
`Authorization: Bearer <svarog.token>`, et appelle ses outils publics comme
un agent : `timeline_inspect`, `timeline_edit`, `media_import`… (voir
`docs/mcp/`). `media_info` rend `path`, le chemin absolu du fichier d'un
média, pour une extension qui doit le lire elle-même (SV-536). Ce qu'elle écrit entre dans l'historique du projet : la fenêtre
le voit arriver, et Ctrl+Z le défait. Le jeton est neuf à chaque ouverture et
n'est donné qu'à l'appel : ne l'écrivez nulle part.

L'exemple complet est `examples/extensions/marqueur/` : il pose un marqueur à
la tête de lecture. Il est écrit en Python avec le SDK MCP officiel,
version 2 :

```sh
pip install --user "mcp>=2"
cp -r examples/extensions/marqueur ~/.local/share/svarog/extensions/
```

(ou, sans le dépôt : `svarog-mcp extension install marqueur`, ou l'onglet
« Catalogue » de Réglages › Extensions.)

L'essentiel du code :

```python
server = MCPServer("marqueur", version="0.1.0")

@server.tool(title="Poser un marqueur")
async def place_marker(label: str = "Repère", svarog: dict | None = None) -> str:
    operation = {"op": "set_marker", "at": svarog["playhead"], "label": label}
    async with Client(svarog["server"], auth=Bearer(svarog["token"])) as svarog_client:
        await svarog_client.call_tool("timeline_edit", operation)
    return f"Marqueur « {label} » posé."

server.run("stdio")
```

Trois autres exemples complets montrent le reste :

| Exemple | Ce qu'il fournit | Guide |
|---|---|---|
| [`examples/extensions/plans`](../../examples/extensions/plans) | un onglet fait de blocs : la durée des plans, un bouton qui marque les plans longs | [`blocs.md`](blocs.md) |
| [`examples/extensions/carnet`](../../examples/extensions/carnet) | un connecteur de publication pour Diffusion | [`connecteur.md`](connecteur.md) |
| [`examples/extensions/retro`](../../examples/extensions/retro) | des effets pour les clips : grain, vignette, voile coloré, écho ; aucun code | [`effets.md`](effets.md) |

Une extension peut être écrite dans n'importe quel langage qui sait parler
JSON-RPC sur stdio ; un SDK MCP vous épargne la poignée de main et les
schémas.
