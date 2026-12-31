# Serveur MCP — démarrage jusqu'à `initialize`, image de `preview`

Budget (docs/INGENIERIE.md § 4.2) : « démarrage du serveur MCP jusqu'à
`initialize` : < 100 ms ». La mesure va du `spawn` du binaire à la première
ligne de stdout, qui est la réponse `initialize` : elle englobe la création du
processus par l'OS, le chargement du binaire, l'exécuteur tokio, la
configuration, le journal, la lecture de la requête et l'écriture de la
réponse. C'est ce qu'un client attend.

## Procédures

Test d'intégration (`cmd/svarog-mcp/tests/initialize.rs`, SV-138) : le test
lance le binaire comme un client, chronomètre du `spawn` à la réponse et
écrit une ligne (opération, profil, ms) dans `perf/mcp-startup.log` du
répertoire cible. Dix exécutions, profil `release` — c'est le binaire livré
qu'un client lance :

```bash
rm -f target/perf/mcp-startup.log
for i in 1 2 3 4 5 6 7 8 9 10; do
  cargo nextest run -p svarog-mcp-server --test initialize --cargo-profile release \
    -E 'test(initialize_names_svarog_and_tools_list_carries_every_published_tool)'
done
sort -t$'\t' -k3 -n target/perf/mcp-startup.log
```

Le filtre nomme un test : un renommage le laisse sans cible. `cargo nextest`
(0.9.144 ici) refuse alors la commande par « no tests to run » et n'écrit
rien dans le journal — relire cette ligne quand le test change de nom.

Binaire seul, sans harnais de test (node 20 ; `cargo build --release -p
svarog-mcp-server` avant) : même mesure, `spawn` → première ligne de stdout,
dix lancements dans un seul processus de mesure.

```js
// mcp-startup.mjs — node mcp-startup.mjs target/release/svarog-mcp [n]
import { spawn } from "node:child_process";
const [bin, n = 10] = process.argv.slice(2);
const init = '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}\n';
const once = () => new Promise((done) => {
  const t0 = performance.now();
  const child = spawn(bin, [], { stdio: ["pipe", "pipe", "ignore"] });
  let out = "";
  child.stdout.on("data", (chunk) => {
    out += chunk;
    if (!out.includes("\n")) return;
    const ms = performance.now() - t0;
    child.stdin.end();
    child.on("exit", () => done(ms));
  });
  child.stdin.write(init);
});
const ms = [];
for (let i = 0; i < Number(n); i++) ms.push(await once());
ms.sort((a, b) => a - b);
const at = (p) => ms[Math.ceil(p * ms.length) - 1].toFixed(0);
console.log(`n=${ms.length} min ${at(1 / ms.length)} médiane ${at(0.5)} p95 ${at(0.95)} max ${at(1)} ms`);
```

Référence, création d'un processus vide : le même script avec
`spawn("cmd.exe", ["/c", "exit"])` et l'arrêt au signal `exit`.

## Mesures (SV-138)

Lancement → réponse `initialize`, ms, n = 10 par ligne. Charge : processeur
total échantillonné autour de la série (d'autres tâches tournaient sur le
poste).

| Procédure | Profil | min / médiane / p95 / max | Charge |
|---|---|---|---|
| test d'intégration | `release` | 23 / 29 / 56 / 56 | 31-70 % |
| test d'intégration | `dev` | 20 / 23 / 68 / 68 | 22-75 % |
| binaire seul | `release` | 18 / 19 / 49 / 49 | 25-27 % |
| binaire seul | `release` | 28 / 31 / 37 / 37 | 34-75 % |
| binaire seul | `release` | 24 / 33 / 78 / 78 | 80-93 % |
| binaire seul | `release` | 34 / 51 / 153 / 153 | 100 % |
| binaire seul | `release` | 29 / 31 / 54 / 54 | 100 %, série suivante |
| binaire seul | `dev` | 25 / 28 / 31 / 31 | 34-75 % |
| binaire seul | `dev` | 27 / 36 / 103 / 103 | 80-93 % |

Référence, même sessions (min / médiane / p95) :

| Commande | 25-27 % | 34-75 % | 80-93 % |
|---|---|---|---|
| `cmd.exe /c exit` | 26 / 28 / 40 | 43 / 48 / 75 | 37 / 40 / 53 |

Machine A : AMD Ryzen 5 5600H (6 cœurs, 12 fils), 24 Gio, Windows 11 Home,
Rust 1.98.1. Mesuré le 2026-09-15.

Lecture :

- Le budget est tenu sur cette machine : médiane 19 à 33 ms en `release`, p95
  sous 100 ms jusqu'à 90 % de charge. Le binaire répond plus vite qu'un
  `cmd.exe /c exit` ne sort : la part propre du binaire (exécuteur,
  configuration, journal, réponse) est de quelques millisecondes, le reste
  est la création du processus par Windows.
- `dev` et `release` se valent au démarrage : rien de coûteux ne s'exécute
  avant la réponse. Le binaire ne fait aucune I/O réseau ni disque hors le
  chargement de son image ; la configuration se lit dans l'environnement seul
  (`Sources { file: None }`) et aucun service n'est câblé.
- Le premier lancement d'un binaire fraîchement construit, ou qui n'a pas
  tourné depuis un moment, est froid : 139 ms en `release` et 1105 ms en
  `dev` juste après la compilation, 466 ms en `dev` en tête d'une série. Ces
  lancements sont hors du tableau ; lancer une fois avant de mesurer.
- La charge se voit dans la queue (p95), peu dans la médiane : à 100 %, deux
  séries à quelques secondes d'écart donnent un p95 de 153 puis 54 ms pour
  une médiane de 51 puis 31. Avec le processeur saturé par sept compilations
  en parallèle, une première série avait donné 112 / 479 / 850 ms en
  `release` et 121 / 220 / 354 en `dev` : elle mesurait l'ordonnanceur, pas
  le binaire, et a été écartée. Sur les runners de la CI, l'assertion demande
  un job seul sur sa machine.
- L'assertion `< 100 ms` (p95 de dix lancements, trois OS) n'est pas dans le
  test : c'est le critère de SV-186, qui posera aussi le profil de démarrage
  (`tracing` spans). Reproduire les deux procédures ci-dessus avant SV-186.

## Mesures (SV-141)

Le câblage du service du projet met de l'I/O disque devant `initialize` :
`Paths::resolve` puis `DiskCache::new`, qui crée le répertoire du cache des
médias, relit son `cache.json` et le réécrit synchronisé. La lecture de
SV-138 « le binaire ne fait aucune I/O disque hors le chargement de son
image » ne vaut plus.

Même procédure (test d'intégration, binaire chaud, cache déjà créé), n = 10
par ligne :

| Procédure | Profil | min / médiane / p95 / max | Charge |
|---|---|---|---|
| test d'intégration | `release` | 37 / 39 / 77 / 77 | 10-46 % |
| test d'intégration | `dev` | 39 / 53 / 125 / 125 | 4-16 % |
| test d'intégration | `dev` | 38 / 54 / 148 / 148 | non échantillonnée |
| test d'intégration | `dev` | 42 / 57 / 154 / 154 | non échantillonnée |

Machine A, Rust 1.98.1, mesuré le 2026-09-20, répertoire cible hors du dépôt
(`CARGO_TARGET_DIR` sur `%LOCALAPPDATA%\Temp`).

Lecture :

- **Le budget tient sur le binaire livré, pas sur `dev`.** En `release` — le
  profil de la procédure documentée, et celui qu'un client lance — le p95
  est de 77 ms. En `dev`, trois séries donnent un p95 de 125 à 154 ms : le
  budget des 100 ms n'y est pas tenu. SV-138 mesurait déjà `dev` plus lent
  en queue (68 ms) que `release` (56 ms) ; l'écart s'est creusé.
- **La première publication de cette section n'était pas reproductible.**
  Elle annonçait 32 / 36 / 88 / 88 en `dev` sous « même procédure », alors
  que la procédure citée filtrait un test que cette même branche avait
  renommé : la commande s'arrêtait sur « no tests to run » sans rien écrire
  dans le journal. Les trois séries `dev` ci-dessus sont ce que la procédure
  corrigée produit, et aucune ne retrouve ces chiffres — la médiane est de
  53 à 57 ms, pas 36. La ligne d'origine a été retirée plutôt que corrigée :
  rien ne dit d'où elle venait.
- Le coût reste celui d'un service que `initialize` n'utilise pas : aucun
  outil de SV-141 n'importe de média. SV-142, qui amène `media_import`,
  décidera si le cache se crée au premier import plutôt qu'au démarrage.
- Les séries ci-dessus sortent d'un répertoire cible posé sur `Temp`, que
  l'antivirus du poste traite autrement que le dépôt : c'est une condition
  de plus entre ces chiffres et ceux de SV-138, et une raison de plus de
  n'en tirer aucune assertion ici. L'assertion `< 100 ms` reste celle de
  SV-186, qui demande un job seul sur sa machine.

## Ce que SV-142 change, et ce qu'il ne change pas

Les trois outils des médias n'ajoutent rien devant `initialize` : le
serveur publie trois schémas de plus, tirés de leurs structures à la
construction du routeur, et rien d'autre. Aucune série n'a donc été
reprise, et **aucun chiffre n'est publié ici** : ceux de SV-141 restent
ceux du démarrage. La procédure, elle, a changé de cible — le test
qu'elle filtre s'appelle désormais
`initialize_names_svarog_and_tools_list_carries_every_published_tool`,
parce qu'il ne nomme plus seulement les outils du projet ; la commande de
la section « Procédures » est à jour.

**Le cache des médias reste créé au démarrage.** SV-141 laissait la
question à ce ticket ; la réponse est non, et pour deux raisons. Le
déplacer changerait le câblage du binaire
(`cmd/svarog-mcp/src/project.rs`), pas l'adaptateur, et ferait payer à
`media_import` ce que `initialize` paie aujourd'hui : la même I/O, à un
autre moment. Et ce n'est pas au serveur MCP de décider seul quand la
racine du cache se crée — la CLI câble le même service (`cmd/svarog`), et
un cache paresseux d'un côté, pas de l'autre, serait deux comportements
pour une même racine. Le budget est tenu en `release` (p95 77 ms) ; s'il
cesse de l'être, c'est SV-186 qui le dira.

**Ce que ces outils coûtent n'a pas de budget en § 4.2.** `media_list` ne
lance rien, il lit l'index en mémoire. `media_info` ne lance ffmpeg que si
le cache a évincé la vignette qu'il redemande. `media_import` sonde, puis
réencode quand la politique demande un proxy : c'est l'encodage qui
domine, de plusieurs secondes sur une source 4K, et aucun plafond ne le
borne ici. Le budget qui s'en approche est celui de `preview_frame`
(< 300 ms, cache froid, depuis proxy), que SV-149 mesurera.

## L'image d'un instant — `preview { op: "frame" }` (SV-149)

Budgets (docs/INGENIERIE.md § 4.2) : « `preview_frame` 1080p, cache froid,
depuis proxy : < 300 ms » et « `preview_frame`, cache chaud : < 50 ms ».
**Aucun des deux n'est tenu**, et le second n'a pas d'objet ici : il n'y a
pas de cache de trames (SV-181), si bien qu'un appel suivant rend sa trame
comme le premier, la construction du moteur en moins. Ce que la table
appelle « froid » est donc le **premier appel d'un serveur**, qui bâtit le
moteur — ffmpeg cherché, encodeurs matériels sondés, polices lues — avant
sa trame, et « chaud » chacun des suivants.

Procédure : `just fixtures`, puis

```bash
rm -f target/perf/mcp-preview.log
for i in 1 2 3 4 5 6 7; do
  cargo nextest run -p svarog-mcp-server --test preview --test-threads 1 \
    --cargo-profile release -E 'test(the_latency_of_a_preview_is_measured_and_recorded)'
done
sort target/perf/mcp-preview.log
```

(Sous `CARGO_TARGET_DIR`, le journal est `$CARGO_TARGET_DIR/perf/mcp-preview.log`.)

`the_latency_of_a_preview_is_measured_and_recorded`
(`cmd/svarog-mcp/tests/preview/latency.rs`) lance le binaire, pose la
fixture `testsrc-1080p-10s.mp4` entière sur un projet 1920 × 1080 à
25 i/s, et chronomètre `preview { op: "frame", at: "9/1" }` — `small`,
480 × 270 — de l'envoi à la réponse lue, image comprise : un premier
appel, puis cinq. Le serveur sauvegarde et s'arrête, et la **même
exécution** mesure le port seul, de la même façon, pour la même trame :
`FramePreview::render_frame` sur le projet relu puis `FrameEncoder::encode`
de la trame rendue, un premier appel (`port_first`, les deux réunis), puis
cinq, dont chacun écrit sa trame (`render_frame`) et son image (`encode`).
Une ligne par mesure (opération, profil, ms) ; les lignes d'une exécution
vont d'un `cold` au suivant. À 9 s : la fixture n'a qu'une image clé, à
0 s, et c'est l'instant que `docs/perf/render.md` mesure au port. La 1080p
n'a pas de proxy sous la politique livrée (`WhenLargerThan { height:
1080 }`) : tout est lu **depuis la source**.

| Mesure | Ce qu'elle couvre | ms (min / médiane / max) | n |
|---|---|---|---|
| `cold` | premier `preview` d'un serveur : moteur, trame, image, transport | 883 / 1 102 / 1 266 | 7 |
| `warm` | `preview` suivant, même instant | 421 / 557 / 654 | 35 |
| `port_first` | premier appel du port dans le processus de l'épreuve : trame et image | 438 / 570 / 661 | 7 |
| `render_frame` | le port seul, appel suivant, même trame, hors du serveur | 376 / 486 / 568 | 35 |
| `encode` | l'encodeur seul, appel suivant, la trame rendue, en WebP | 46 / 68 / 106 | 35 |

Machine A, Rust 1.98.1, ffmpeg 9.0.1, profil `release`, mesuré le
2026-10-08 entre 20 h 09 et 20 h 12, sept exécutions toutes vertes,
**pendant qu'un autre programme occupait le poste** : la charge du
processeur, relevée après chaque exécution, valait 15 % après la
première, puis 43 à 54 %. Le poste n'a pas d'encodeur matériel que la
sonde retienne (« aucun encodeur matériel : libx264 »), et le WebP y est
écrit par `libwebp`, à la qualité 75, que l'image de la fixture tient.

Lecture :

- **Ce que l'outil ajoute au port ne se voit pas à cette résolution.**
  Appels suivants contre appels suivants, exécution par exécution — la
  médiane des cinq `warm` moins celle des cinq sommes `render_frame` +
  `encode` —, l'écart vaut +2, −93, +28, −13, −14, +19 et +32 ms ; sur
  les trente-cinq appels réunis, 557 ms pour l'outil et 556 pour le port.
  La copie sous le verrou, le base64 et le transport stdio se perdent
  dans la dérive d'une exécution à l'autre, qui déplace la médiane du port
  de 438 à 600 ms sur ce poste chargé. Ce qui coûte est le décodage depuis
  la dernière image clé (`docs/perf/render.md`, SV-288), puis un processus
  de plus pour l'image.
- **L'image est un processus de plus**, que le budget n'avait pas compté :
  68 ms de médiane en 480 × 270. La supprimer demanderait d'encoder dans
  le processus qui rend, c'est-à-dire un autre port de `render` et de
  `media`.
- **Le premier appel paie le moteur** : 1 102 ms de médiane, environ cinq
  cents de plus qu'un appel suivant. C'est le même prix qu'au premier
  `render_start`, et le premier des deux le paie pour l'autre. Le premier
  appel du port dans un processus, lui, ne coûte pas sensiblement plus que
  les suivants (`port_first`).
- **Sous charge, la sonde du poste peut dépasser dix secondes** au premier
  appel : le client des bancs attend une minute
  (`cmd/svarog-mcp/tests/client/mod.rs`).
- **Ni proxy ni cache ne sont mesurés ici**, faute de l'un et de l'autre
  sur ce chemin : la 1080p n'en reçoit pas, et SV-181 n'est pas fait.
  `docs/perf/render.md` mesure le port depuis un proxy écrit à la main.

La série précédente, prise le même jour, ne mesurait le port qu'une fois
par exécution, au premier appel de son processus, contre cinq appels
suivants de l'outil : elle ne pouvait pas dire ce que l'outil ajoute.
Elle est remplacée par celle-ci.
