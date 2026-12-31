# Svarog dans Claude Code

Le serveur MCP est l'interface de Svarog (docs/INGENIERIE.md § 1) : vingt-deux
outils, transport stdio par défaut ou HTTP streamable sur demande, un binaire
`svarog-mcp`. Ce document dit comment Claude Code le lance, ce qu'il refuse
tant qu'on ne lui a rien déclaré, ce que chaque variable d'environnement
change, et comment le servir en HTTP pour que deux clients travaillent sur le
même projet.

Ce qui suit a été mesuré sur Windows 11 avec le binaire du dépôt ; ce qui ne
l'a pas été est listé à la fin.

## Les racines, d'abord

Le serveur ne travaille que sous des **racines déclarées** (SV-164). Tout le
reste de ce document en dépend : un premier scénario qui les ignore ne rend
que des refus.

- `--root <dir>` déclare une racine, et se répète. Sans aucun `--root`, la
  racine est le répertoire de travail du processus serveur — celui depuis
  lequel le client l'a lancé.
- Un chemin d'outil doit être **absolu** et tomber sous une racine. Une forme
  relative est refusée même quand elle désigne un fichier de la racine.
- Un chemin hors racines est refusé par le code `path_outside_roots`, sans
  qu'aucun fichier ne soit ouvert :

  ```json
  {"code":"path_outside_roots","details":{"parameter":"path"},"message":"path : hors des racines autorisées"}
  ```

- Une racine absente, ou qui n'est pas un répertoire, arrête le démarrage avec
  le code de sortie 2 : le serveur ne sert pas une borne qu'il ne tient pas.

Conséquence pratique : le projet `.svarog`, les médias importés et le fichier
rendu doivent tous être sous une racine. Des rushes rangés ailleurs demandent
un second `--root` :

```json
"args": ["--root", ".", "--root", "D:\\rushes"]
```

**Le dossier temporaire, pour les seules sorties** (SV-491). L'image de
`preview {op:"frame", output}` et le fichier de `render_start` peuvent aussi
aller sous le dossier temporaire du système du serveur
(`std::env::temp_dir()` : `TMPDIR` sous Unix, `/tmp` à défaut), par exemple
`/tmp/claude-1000/essai.png`, sans `--root`. La règle est celle des racines :
la sortie doit tomber strictement sous ce dossier après résolution des liens,
et un lien ou un `..` qui en sort est refusé par `path_outside_roots`. Le
dossier temporaire **ne s'ouvre pas en lecture** : un fichier qui s'y trouve,
même écrit par Svarog, ne s'importe pas (`media_import`), ne sert ni de LUT ni
de projet, à moins d'être aussi sous une racine. Le dossier est partagé avec
les autres utilisateurs du poste : lire ce qu'ils ont pu y poser n'est pas une
commodité. Un `TMPDIR` qui ne se résout pas, ou qui vaut la racine du système
de fichiers, n'est pas posé ; le journal de démarrage dit sous `scratch` ce
qui l'a été.

## Installer le binaire

```bash
cargo build --release -p svarog-mcp-server   # target/release/svarog-mcp[.exe]
cargo install --path cmd/svarog-mcp          # ~/.cargo/bin/svarog-mcp[.exe]
```

Le suffixe est celui de l'OS : `.exe` sous Windows, rien ailleurs.

Le `.mcp.json` nomme la commande `svarog-mcp` : elle doit être sur le `PATH`.
À défaut, y écrire le chemin absolu du binaire construit.

`media_import` lance `ffprobe`, `render_start` lance `ffmpeg` et `ffprobe`.
Les deux ne les cherchent pas au même endroit dès que `SVAROG_FFMPEG_DIR` est
posé — la section des variables dit où. Sans cette variable, les deux s'en
remettent au `PATH`, et sans ces binaires sur le `PATH` ces deux outils seuls
refusent — mesuré, `PATH` réduit à `C:\Windows\system32`, aucune variable
posée :

```console
ok    project_new      {}
ok    timeline_inspect {"clips":[],"duration":"0/1",…}
ok    media_list       {"media":[],"next_cursor":null}
REFUS media_import     {"code":"media",…,"message":"lire le média … : lancer « ffprobe … »"}
REFUS render_start     {"code":"no_ffmpeg","details":{"reason":"not_found"},"message":"ffmpeg inutilisable sur ce poste : ni ffmpeg ni ffprobe sur ce poste"}
```

La ligne de commande ne connaît que `--root <dir>` et `--http <addr>`, lus à
la main : il n'y a pas de `--help`, et tout autre argument arrête le
démarrage sur le code 2.

```console
$ svarog-mcp --help
svarog-mcp : argument inconnu « --help » (attendu : --http <addr>, --root <dir>)
```

`--http <addr>` sert le transport HTTP streamable au lieu de stdio ; il a sa
section, plus bas (« Le serveur partagé, en HTTP »).

## Le fichier `.mcp.json`

Le `.mcp.json` de la racine du dépôt est ce qu'écrit, à l'octet près :

```bash
claude mcp add svarog --scope project -- svarog-mcp --root .
```

Une seule différence, vérifiée sur Claude Code 2.1.209 : `claude mcp add`
écrit 172 octets sans saut de ligne final, le fichier du dépôt en fait 173
parce que `.editorconfig` exige ce saut de ligne. Le bloc ci-dessous est le
fichier, recopié tel quel :

```json
{
  "mcpServers": {
    "svarog": {
      "type": "stdio",
      "command": "svarog-mcp",
      "args": [
        "--root",
        "."
      ],
      "env": {}
    }
  }
}
```

`"env": {}` est ce qu'écrit `claude mcp add` sans `-e`, et le fichier livré ne
pose **aucune** variable : une variable posée à vide n'est pas une variable
absente (section suivante), et une valeur utile ici serait un chemin de poste
dans un fichier versionné. Les variables se posent après copie, dans cet
objet.

Claude Code lit le `.mcp.json` du répertoire où il est lancé. Pour un montage
hors du dépôt, copier le fichier dans le répertoire de travail : `--root .`
borne alors ce répertoire-là.

Un serveur venu d'un `.mcp.json` n'est pas joint tant qu'il n'a pas été
approuvé dans une session interactive :

```console
$ claude mcp list
Checking MCP server health…

svarog: svarog-mcp --root . - ⏸ Pending approval (run `claude` to approve)
```

`claude mcp --help` dit que les serveurs approuvés, eux, sont joints et
testés ; cette approbation n'a pas été donnée ici (dernière section).

## Variables d'environnement

Les huit variables que `Config::load` lit (`crates/platform/src/config.rs`).
La dernière colonne dit ce qu'elles changent **au serveur MCP d'aujourd'hui**,
qui ne câble pas le journal en fichier.

| Variable | Règle | Défaut | Sur `svarog-mcp` |
|---|---|---|---|
| `SVAROG_FFMPEG_DIR` | répertoire qui porte `ffmpeg` et `ffprobe` | le `PATH` | décide si `media_import` et `render_start` fonctionnent |
| `SVAROG_CACHE_DIR` | proxys, vignettes, index des médias | convention de l'OS | le cache est créé là, sous `media/` ; une synthèse y est rendue sous `synth/`, puis rangée à côté du projet |
| `RUST_LOG` | filtre du journal, syntaxe `tracing` | `info` | change ce qui sort sur stderr |
| `SVAROG_LOG_FORMAT` | `auto`, `text`, `json` | `auto` (JSON hors terminal) | change la forme des lignes de stderr |
| `SVAROG_DATA_DIR` | répertoire des données | convention de l'OS | rien : résolu, consommé par personne |
| `SVAROG_LOG_DIR` | répertoire des journaux | convention de l'OS | rien : le journal va sur stderr |
| `SVAROG_OFFLINE` | `1` ou `0` | `0` | des vingt-deux outils, seuls `speech_synthesize` et `speech_voices` peuvent sortir sur le réseau : à `1`, ils refusent un moteur distant par `offline` ; une phrase déjà rangée se reprend encore |
| `SVAROG_TTS` | `piper`, `elevenlabs`, `google-tts` | `piper` | le moteur de `speech_synthesize` et `speech_voices`. Sans elle, `piper`, que ce binaire ne livre pas : les deux outils refusent par `no_synthesizer`, qui nomme `SVAROG_TTS` ; tous les autres servent |

Le journal va sur **stderr**, jamais sur stdout, qui est le transport.

### Où chaque outil cherche ffmpeg

Un répertoire ne l'emporte que s'il porte **`ffmpeg` et `ffprobe`** :
`ffmpeg_bin/locate.rs` saute celui qui n'en porte qu'un, plutôt que d'apparier
un `ffmpeg` du répertoire déclaré à un `ffprobe` du `PATH`. Et les deux outils
n'en font pas le même usage :

- `media_import` passe par `project.rs`, qui joint le répertoire déclaré au
  nom du binaire et s'arrête là : **aucun repli sur le `PATH`**.
- `render_start` passe par `ffmpeg_bin/locate.rs`, qui enchaîne le répertoire
  déclaré devant les entrées du `PATH` : s'il n'y trouve pas les deux
  binaires, il **continue** sur le `PATH`.

Mesuré, la variable pointée sur un répertoire réel et vide, `PATH` complet
portant ffmpeg. Le chemin de ce répertoire est remplacé ici par un repère ; la
mesure portait sur un répertoire vide de ce poste :

```console
ok    project_new    {}
REFUS media_import   {"code":"media",…,"message":"… lancer « <répertoire déclaré>\ffprobe -v error … » : The system cannot find the file specified. (os error 2)"}
ok    render_start   {"render_id":"1"}
```

Mesuré aussi, la même variable pointée sur un répertoire qui porte bien les
deux binaires, `PATH` réduit à `C:\Windows\system32` : `media_import` et
`render_start` réussissent tous les deux.

Conséquence : la pointer sur le mauvais répertoire casse l'import sans casser
le rendu. Ne la régler que sur un répertoire qui porte les deux binaires, ou
pas du tout.

**Une variable posée à vide n'est pas une variable absente.** Trois d'entre
elles arrêtent le démarrage, avant toute réponse :

```console
$ SVAROG_OFFLINE= svarog-mcp
svarog-mcp : charger la configuration : SVAROG_OFFLINE= : attendu 1 ou 0
$ SVAROG_TTS= svarog-mcp
svarog-mcp : charger la configuration : SVAROG_TTS= : moteur de synthèse inconnu «  » (attendu : piper, elevenlabs, google-tts)
$ SVAROG_LOG_FORMAT= svarog-mcp
svarog-mcp : charger la configuration : SVAROG_LOG_FORMAT= : format de journal inconnu «  » (attendu : auto, text, json)
```

`SVAROG_CACHE_DIR=` démarre, mais écrit le cache dans `media/` du répertoire
de travail.

`SVAROG_FFMPEG_DIR=` démarre, et n'est pas inerte non plus — d'un seul côté
des deux vus plus haut. Pour `media_import`, `""` joint à `ffprobe` redonne
`ffprobe` : exactement ce que donne la variable absente, et l'OS le résout sur
le `PATH`. Pour `render_start`, `locate.rs` place ce `""` devant les entrées
du `PATH`, et `""` joint à `ffmpeg.exe` est un chemin **relatif**, résolu
contre le répertoire de travail du serveur. Ce répertoire gagne donc sur le
`PATH` s'il porte `ffmpeg` **et** `ffprobe` ; s'il n'en porte qu'un, il est
sauté comme tout autre.

Mesuré, `PATH` réduit à `C:\Windows\system32`, un `ffmpeg.exe` **et** un
`ffprobe.exe` vides posés dans le répertoire de travail : le refus change de
raison, et la seconde est la pire des deux — un ffmpeg trouvé qu'on ne sait
pas lancer.

```console
$ svarog-mcp --root .                        # variable absente
REFUS render_start {"code":"no_ffmpeg","details":{"reason":"not_found"},"message":"ffmpeg inutilisable sur ce poste : ni ffmpeg ni ffprobe sur ce poste"}
$ SVAROG_FFMPEG_DIR= svarog-mcp --root .     # variable vide
REFUS render_start {"code":"no_ffmpeg","details":{"reason":"launch"},"message":"ffmpeg inutilisable sur ce poste : le ffmpeg trouvé ne répond pas"}
```

Avec le seul `ffmpeg.exe` dans ce répertoire, les deux donnent `not_found` :
faute de `ffprobe`, le répertoire est sauté. Sans aucun des deux — le cas
courant —, `not_found` aussi, et la variable vide retombe bien sur le `PATH`.
C'est pour ne pas laisser au hasard laquelle de ces trois mesures le lecteur
obtient que le `.mcp.json` livré ne pose aucune variable.

### Les clés des moteurs de synthèse

Deux variables de plus, que `Config::load` ne lit pas. La fabrique du moteur
de synthèse (`cmd/svarog-mcp/src/synthesizer.rs`) lit celle du moteur que
`SVAROG_TTS` nomme, et celle-là seule ; `main.rs` la passe au serveur sans
la faire tourner, et elle ne tourne qu'au premier appel de
`speech_synthesize` ou de `speech_voices`. Le serveur démarre donc sans
clé, quel que soit `SVAROG_TTS`, et c'est l'outil qui refuse, en nommant la
variable où la clé manque, jamais une valeur.

| Variable | Lue quand `SVAROG_TTS` vaut | Absente, ou faite de blancs, l'agent voit |
|---|---|---|
| `ELEVENLABS_API_KEY` | `elevenlabs` | `missing_credential`, détails `{"provider":"eleven_labs","variable":"ELEVENLABS_API_KEY"}` |
| `GOOGLE_TTS_API_KEY` | `google-tts` | `missing_credential`, détails `{"provider":"google_tts","variable":"GOOGLE_TTS_API_KEY"}` |

`provider` est le nom qu'une réponse publie pour un moteur, en
`snake_case` (ADR 0007) : **ce n'est pas une valeur de `SVAROG_TTS`**.
`SVAROG_TTS=eleven_labs` arrête le démarrage sur « moteur de synthèse
inconnu » (plus haut) ; la variable s'écrit `elevenlabs` ou `google-tts`,
et le refus `no_synthesizer` les donne sous `accepted`.

Ce que voient les deux outils de parole selon ce qui est posé, joué sur le
binaire par `cmd/svarog-mcp/tests/speech.rs`, et sur la fabrique seule par
`cmd/svarog-mcp/src/synthesizer/tests.rs` :

- rien : `no_synthesizer`, détails
  `{"provider":"piper","variable":"SVAROG_TTS","accepted":["elevenlabs","google-tts"]}` ;
- `SVAROG_TTS=elevenlabs` sans sa clé : `missing_credential`, la clé
  d'un autre moteur posée ou non ;
- `SVAROG_TTS=elevenlabs`, `SVAROG_OFFLINE=1` et la clé posée :
  `offline`, détails `{"provider":"eleven_labs","variable":"SVAROG_OFFLINE"}`
  — hors ligne se juge avant la clé, et aucun client HTTP n'est bâti ;
- `SVAROG_TTS=elevenlabs` et une clé factice, en ligne : la clé est lue,
  le client bâti, et les deux outils joignent le service — dans l'épreuve,
  par un mandataire mort de la boucle locale (`HTTPS_PROXY`), qui refuse
  le tunnel : `unreachable`, détails `{"provider":"eleven_labs"}`, et la
  clé n'apparaît ni dans les réponses ni dans le journal en `debug`.

Le refus entier, relevé avec `SVAROG_TTS=elevenlabs` et aucune clé, sur
`speech_voices` :

```json
{"code":"missing_credential","details":{"provider":"eleven_labs","variable":"ELEVENLABS_API_KEY"},"message":"ElevenLabs : clé d'API absente de ELEVENLABS_API_KEY"}
```

Une phrase déjà dite se reprend du dossier `voix/` du projet sans joindre le
moteur : ni clé ni réseau ne sont demandés pour la relire, et rien n'est
facturé (`reused: true`, `cost: null`). Le nom du fichier vient de la
requête — moteur, voix, vitesse, forme demandée, texte —, si bien qu'une
même phrase n'est payée qu'une fois par dossier de projet. `ElevenLabs`
rend du MP3, que l'outil range et importe tel quel, sans conversion ; ce
MP3-là n'a pas été vu (dernière section).

Ce que « une seule fois » ne couvre pas, et qui coûte une synthèse de plus :

- **Deux serveurs sur un même dossier.** Deux sessions ouvertes sur deux
  projets d'un même dossier partagent son `voix/` ; si toutes deux
  demandent la même phrase au même instant, chacune la paie. Le tour de
  parole qui l'empêche est celui d'un processus.
- **Un rangement qui échoue après la synthèse.** `voix/` est créé avant
  que le moteur ne soit appelé : un dossier impossible est refusé
  (`output_unwritable`) sans rien facturer. Mais un disque plein entre ce
  moment et le rangement laisse la phrase payée dans le cache, et le même
  refus ne dit pas qu'elle l'a été : la redemander la repaie.
- **Une annulation.** `speech_synthesize` est un appel unique, sans
  progression et sans arrêt : annulé par le client, il va au bout, et la
  phrase payée est rangée sous son nom — le prochain appel la reprend sans
  frais.

#### Poser la clé sans la versionner

Une clé se pose dans l'environnement, jamais dans un fichier versionné
(docs/INGENIERIE.md § 7), et le `.mcp.json` du dépôt n'en nomme aucune.
Dans la copie du `.mcp.json`, nommer la variable sans sa valeur : selon la
documentation de Claude Code, il y remplace `${…}` par la variable de son
propre environnement au lancement du serveur — **cela n'a pas été joué
ici** (dernière section). La clé vit alors dans le profil du shell qui
lance `claude`, ou dans les variables d'utilisateur de Windows, jamais dans
le fichier :

```json
"env": {
  "SVAROG_TTS": "elevenlabs",
  "ELEVENLABS_API_KEY": "${ELEVENLABS_API_KEY:-}"
}
```

`:-` donne une valeur vide à une variable absente, au lieu d'un fichier
que Claude Code refuserait de lire : le serveur démarre, et une clé vide
compte comme absente (`missing_credential`). La même écriture est
interdite à `SVAROG_TTS`, qu'une valeur vide empêche de démarrer
(plus haut).

**Pas de `claude mcp add -e ELEVENLABS_API_KEY=…`.** La valeur passerait
en argument de la commande, visible dans la liste des processus le temps
de l'appel (docs/INGENIERIE.md § 7 : « jamais en argument »), puis resterait
en clair dans la configuration de Claude Code de l'utilisateur, hors du
dépôt — `claude mcp add --help`, Claude Code 2.1.209, le dit de la portée
`local`. Toute session Claude Code de ce poste peut lire ce fichier : une
session qui inspecterait sa configuration MCP verserait la clé dans son
transcript, hors de toutes les gardes du serveur.

## Premier scénario

```bash
mkdir montage && cd montage
cp <dépôt>/.mcp.json .
ffmpeg -f lavfi -i "testsrc=size=1920x1080:rate=25" -f lavfi -i "sine=frequency=440" \
  -t 10 -c:v libx264 -pix_fmt yuv420p -c:a aac source.mp4
claude
```

Puis, à l'agent :

> Crée un projet `montage.svarog` en 1920x1080 à 25 i/s, importe `source.mp4`,
> pose ses trois premières secondes sur une piste vidéo, et rends
> `montage.mp4` en `youtube_1080p`.

Les chemins que l'agent donnera aux outils doivent être absolus et sous
`montage`, qui est la racine — c'est ce que `--root .` déclare.

Pour un vrai épisode — voix, musique, titres, sous-titres —, la recette
[`montage.md`](montage.md) le monte en cinq appels.

### Le même scénario sans Claude Code

Le serveur que ce `.mcp.json` décrit, lancé depuis le répertoire de travail,
appelé par la séquence ci-dessus. `node premier-scenario.mjs`, node 20 :

```js
// premier-scenario.mjs — le premier scénario sans Claude Code : le serveur
// que .mcp.json décrit, une ligne par réponse.
import { spawn } from "node:child_process";
import { readFileSync, statSync } from "node:fs";
import { createInterface } from "node:readline";
import path from "node:path";

const dossier = process.cwd();
const { command, args = [], env = {} } =
  JSON.parse(readFileSync(".mcp.json", "utf8")).mcpServers.svarog;
const serveur = spawn(command, args, {
  env: { ...process.env, ...env },
  stdio: ["pipe", "pipe", "ignore"], // stderr : le journal du serveur
});
const lignes = createInterface({ input: serveur.stdout })[Symbol.asyncIterator]();

let id = 0;
async function demander(method, params) {
  serveur.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: ++id, method, params }) + "\n");
  return JSON.parse((await lignes.next()).value);
}
async function appeler(name, args) {
  const { result } = await demander("tools/call", { name, arguments: args });
  const corps = JSON.stringify(result.structuredContent);
  console.log(`${result.isError ? "REFUS" : "ok   "} ${name.padEnd(16)} ${corps.slice(0, 150)}`);
  return result.structuredContent;
}

await demander("initialize", {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "premier-scenario", version: "0" },
});
serveur.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
const { result } = await demander("tools/list", {});
console.log(`ok    tools/list       ${result.tools.length} outils`);

await appeler("project_new", {
  path: path.join(dossier, "montage.svarog"),
  name: "Démonstration",
  frame_rate: "25/1",
  resolution: { width: 1920, height: 1080 },
});
const media = await appeler("media_import", { path: path.join(dossier, "source.mp4") });
const piste = await appeler("timeline_edit", { op: "add_track", kind: "video", name: "V1" });
await appeler("timeline_edit", {
  op: "insert",
  track_id: piste.created_track_ids[0],
  at: "0/1",
  source: { media_id: media.media_id, start: "0/1", duration: "3/1" },
});
await appeler("timeline_inspect", {});
await appeler("project_save", {});
// Hors racine : le refus que toute la configuration tient.
await appeler("media_import", { path: path.join(path.parse(dossier).root, "source.mp4") });

const sortie = path.join(dossier, "montage.mp4");
const lance = await appeler("render_start", { output: sortie, preset: "youtube_1080p" });
let etat = "running";
while (etat === "running" || etat === "queued") {
  await new Promise((fini) => setTimeout(fini, 500));
  const page = await appeler("render_status", { render_id: lance.render_id });
  etat = page.renders[0].status;
}
serveur.stdin.end();
console.log(`      ${path.relative(dossier, sortie)} — ${statSync(sortie).size} octets`);
```

Sa sortie sur ce poste, dans le répertoire `montage` du scénario ci-dessus,
lignes coupées à 150 caractères par le script :

```console
ok    tools/list       22 outils
ok    project_new      {}
ok    media_import     {"info":{"container":"mov,mp4,m4a,3gp,3g2,mj2","duration":"10/1","duration_display":"00:00:10.000","streams":[{"codec":"h264","color":null,"frame_rate
ok    timeline_edit    {"created_clip_ids":[],"created_marker_ids":[],"created_track_ids":["1"],"duration":"0/1","duration_display":"00:00:00.000","history_position":1}
ok    timeline_edit    {"created_clip_ids":["2"],"created_marker_ids":[],"created_track_ids":[],"duration":"3/1","duration_display":"00:00:03.000","history_position":2}
ok    timeline_inspect {"clips":[{"duration":"3/1","duration_display":"00:00:03.000","enabled":true,"end":"3/1","end_display":"00:00:03.000","id":"2","link_group_id":null,"m
ok    project_save     {}
REFUS media_import     {"code":"path_outside_roots","details":{"parameter":"path"},"message":"path : hors des racines autorisées"}
ok    render_start     {"render_id":"1"}
ok    render_status    {"next_cursor":null,"renders":[{"error":null,"id":"1","progress":{"fps":null,"frame":0,"out_time":"2410667/1000000","out_time_display":"00:00:02.410",
ok    render_status    {"next_cursor":null,"renders":[{"error":null,"id":"1","progress":null,"result":{"duration":"3/1","duration_display":"00:00:03.000","elapsed":"83/100",
      montage.mp4 — 177951 octets
```

Deux lignes varient d'une passe à l'autre, et une autre valeur ne varie pas :

- Le nombre de lignes `render_status` et ce que `progress` y porte dépendent
  du moment où le client interroge. Trois passes de suite en ont donné deux
  chacune, `frame` à 0 et `out_time` entre 2,304 s et 2,410 s : le rendu
  tient en moins d'une seconde (`elapsed` entre 0,812 s et 0,83 s, binaire
  de développement) et le script attend 500 ms entre deux appels. Une
  machine plus lente en donnera davantage.
- `montage.mp4` fait 177 951 octets aux trois passes, et `source.mp4`
  306 198 : ffmpeg 9.0.1 rend ici le même fichier à chaque fois. Un autre
  ffmpeg rendra une autre taille.

La première ligne a été relevée de nouveau avec SV-148, qui publie les deux
outils de parole, sur le binaire de développement (`cargo build -p
svarog-mcp-server`) et non celui de `--release` : la liste en compte
dix-neuf. Les autres lignes fixes sont restées identiques, tailles des deux
fichiers comprises ; ce binaire plus lent a donné trois lignes
`render_status` au lieu de deux.

Les deux lignes `timeline_edit` et celle de `timeline_inspect` ont été
relevées de nouveau avec SV-272, sur le binaire de développement : les
réponses de `timeline_edit` portent `created_marker_ids`, et la page de
`timeline_inspect` portait déjà, depuis SV-268, `enabled` et
`link_group_id`, que la ligne relevée avant ne montrait pas. Les autres
lignes fixes sont restées identiques, `montage.mp4` à 177 951 octets et
`source.mp4` à 306 198 ; les deux lignes `render_status` de cette passe,
qui varient, ne sont pas reprises.

La première ligne a été relevée de nouveau avec SV-149, qui publie
`preview`, sur le binaire de développement : la liste en compte vingt.
Les autres lignes fixes sont restées identiques, `montage.mp4` à
177 951 octets et `source.mp4` à 306 198 ; les deux lignes
`render_status` de cette passe ne sont pas reprises.

SV-395 publie `media_analyze`, puis SV-475 `audio_edit` : la liste de la
première ligne en compte vingt-deux, ce que `tests/initialize.rs` relit sur
le binaire. Les
autres lignes n'ont pas été relevées de nouveau.

Les vingt-deux outils, leurs paramètres et leurs refus : `docs/adr/0007-conventions-outils-mcp.md`
en donne les conventions ; la référence générée depuis les schémas arrive
avec SV-160.

## Une op nouvelle, et le client qui garde les schémas

Claude Code garde les schémas des outils de sa première `tools/list` : une op
ajoutée à un outil existant reste invisible pour lui tant qu'il n'est pas
relancé, même si le serveur la sert déjà. **Un client qui garde les schémas
en cache doit être relancé après une mise à jour de Svarog.**

Pour qu'il le sache, `initialize` dit le catalogue (SV-491) :

- `serverInfo.version` vaut la version du paquet suivie de l'empreinte des
  schémas publiés, `0.0.0+c37ca826b0ed` par exemple : deux binaires dont un
  outil diffère n'annoncent pas la même version ;
- `instructions`, que Claude Code montre au modèle, répète cette version et
  liste les op de chaque outil qui en a : `Ops by tool: audio_edit
  (master_set); media_analyze (waveform, loudness, …); …`, puis demande de
  relancer le client si une op listée manque au schéma.

Le serveur n'envoie pas `notifications/tools/list_changed`, et n'annonce pas
`listChanged` : le catalogue est fixé pour toute la vie du processus. Une mise
à jour est un processus neuf, donc une session neuve dont `initialize` porte
déjà la nouvelle liste ; la notification n'aurait rien à dire en cours de
session.

## Le serveur partagé, en HTTP

stdio est un processus et un client : le serveur que Claude Code lance par le
`.mcp.json` n'est joignable que par lui. Pour que deux clients — l'agent et la
fenêtre de montage — travaillent sur le **même** projet, un seul serveur se
lance en HTTP streamable, et chacun s'y attache (SV-166, SV-275).

**Une session par client, un projet par processus, partagé par toutes les
sessions.** Ce qu'une session ouvre, monte ou défait, l'autre le voit et peut
le défaire : il n'y a qu'un projet et qu'un historique. `project_open` et
`project_new` sont refusés par `already_open` tant qu'un projet est ouvert,
par cette session ou une autre ; les autres outils agissent alors sur lui sans
rien ouvrir. `project_close` ferme le projet **de toutes les sessions** :
celle qui travaillait reçoit ensuite `no_project`, et rouvre par
`project_open`. Ce qui n'était pas sauvegardé est perdu pour elle aussi. Les
raisons de ce choix sont dans l'ADR 0016.

### Lancer le serveur

Le serveur HTTP ne se lance pas par le `.mcp.json` : on le lance soi-même,
dans un terminal, depuis le répertoire du montage, et il tourne jusqu'au
Ctrl-C :

```bash
svarog-mcp --http 127.0.0.1:7777 --root .
```

**L'arrêter par Ctrl-C, pas en le tuant.** Le ffmpeg d'un rendu a son propre
groupe de processus, que le Ctrl-C du terminal n'atteint pas : c'est le
serveur qui l'arrête en s'arrêtant, et qui efface son dossier de travail.
Tué — `kill`, le gestionnaire des tâches, `Stop-Process` —, le serveur ne
fait rien de cela : ffmpeg encode jusqu'au bout, seul, et son dossier reste
dans le répertoire temporaire. Dans les deux cas, la sortie partielle d'un
rendu interrompu reste, et comme en stdio, ce qui n'a pas été sauvegardé est
perdu. Ce que l'un et l'autre font a été joué à la
main, un rendu en cours (« Ce qui n'a pas été vérifié »).

Les variables d'environnement de la section précédente — `SVAROG_FFMPEG_DIR`,
`SVAROG_TTS`, les clés des moteurs — sont celles **de ce terminal** : une
entrée `http` du `.mcp.json` n'a pas d'`env`, puisque Claude Code ne lance
pas le serveur.

`--http` prend une **adresse IP et un port**, jamais un nom : `localhost` se
résout ici en `::1`, là en `127.0.0.1`, et le serveur écouterait sur l'une
quand le client joint l'autre. Le port 0 laisse l'OS choisir ; l'adresse
liée se lit dans la ligne de démarrage, sur stderr. Mesuré, journal en texte
(`SVAROG_LOG_FORMAT=text`), racine raccourcie ici :

```console
$ svarog-mcp --http 127.0.0.1:0 --root racine
… INFO svarog_mcp::http: serveur MCP démarré transport="http" address=127.0.0.1:53842 endpoint="/mcp" token=false roots=["\\\\?\\C:\\…\\racine"]
$ svarog-mcp --http localhost:7777
svarog-mcp : --http localhost:7777 : adresse IP et port attendus (ex. 127.0.0.1:7777), jamais un nom
```

Un port déjà pris arrête le démarrage sur le code **1**, et non 2 : la ligne
de commande est juste, c'est le poste qui ne la sert pas. Mesuré, journal en
texte, un autre processus tenant le port :

```console
$ svarog-mcp --http 127.0.0.1:57708 --root racine
… ERROR svarog_mcp: arrêt du serveur MCP error=transport HTTP : lier 127.0.0.1:57708 : Only one usage of each socket address (protocol/network address/port) is normally permitted. (os error 10048)
```

Seul le chemin `/mcp` est servi.

### Le jeton

`SVAROG_MCP_TOKEN`, lu dans l'environnement du serveur :

- **Hors de la boucle locale, il est obligatoire.** Sans lui — absent, vide,
  ou fait de blancs —, le serveur refuse de démarrer, sur le code 2, avant
  d'avoir rien lié ; il n'y a donc rien à joindre. `::ffff:127.0.0.1` compte
  comme hors de la boucle locale. Mesuré :

  ```console
  $ svarog-mcp --http 0.0.0.0:7777
  svarog-mcp : --http 0.0.0.0:7777 : adresse hors de la boucle locale, SVAROG_MCP_TOKEN doit porter un jeton
  ```

- **Posé, il est exigé de chaque requête, sur la boucle locale aussi**, en
  `Authorization: Bearer <jeton>`. Une requête sans lui, ou avec un autre,
  reçoit `401` et `WWW-Authenticate: Bearer` ; celles du protocole
  2026-07-28, qui n'ont pas de session, de même.
- Les blancs qui entourent la valeur posée sont retirés : un en-tête HTTP
  les perd en route. Le jeton est comparé en temps constant, n'est jamais
  écrit dans le journal — pas même en `RUST_LOG=trace` — et l'en-tête est
  retiré de la requête avant qu'elle n'atteigne les outils.
- **Hors de la boucle locale, il passe en clair.** Le serveur ne chiffre
  rien : qui observe le réseau — un Wi-Fi partagé — lit l'en-tête
  `Authorization` et le rejoue, avec tous les outils derrière lui, écriture
  sous les racines et rendu compris. Pour un client distant, laisser le
  serveur sur la boucle locale et le joindre par un tunnel chiffré, par
  exemple `ssh -L 7777:127.0.0.1:7777 poste` côté client, qui nomme alors
  `127.0.0.1:7777` et passe la vérification de `Host` ; ou par un
  mandataire TLS. Ni l'un ni l'autre n'a été joué.

### Ce que le serveur refuse, même sur la boucle locale

Un serveur HTTP local qui édite des fichiers est joignable par toute page
web ouverte dans un navigateur du poste. Le serveur ne sert aucune page, et
refuse ce qu'une page enverrait. Joué par `cmd/svarog-mcp/tests/http/gate.rs`
sur le binaire :

| Requête `initialize` | Réponse |
|---|---|
| sans `Origin`, `Host` de la boucle locale | `200` |
| `Origin: http://evil.example`, `Origin: null`, ou l'origine d'un autre port | `403` |
| `Host: evil.example:<port>` (rebinding DNS) | `403` |
| un autre chemin que `/mcp` | `404` |
| jeton posé : sans `Authorization`, ou un autre jeton | `401` |
| `OPTIONS` préliminaire d'une page, `Origin: http://evil.example` | `403` |

Un client qui n'est pas un navigateur n'envoie pas d'`Origin` et passe. Hors
de la boucle locale, `Host` n'est pas vérifié : un client distant nomme le
serveur comme il veut, et c'est le jeton qui garde — un jeton qui passe en
clair (« Le jeton »).

Les connexions elles-mêmes sont bornées, parce que la porte ne juge le jeton
qu'une fois les en-têtes reçus. Une connexion qui n'a pas envoyé ses
en-têtes en 10 s est fermée, y compris entre deux requêtes d'une connexion
gardée ouverte ; un flux SSE en cours ne l'est pas. Au plus 64 connexions
sont servies à la fois, la suivante attend qu'une se ferme. Les sessions de
`rmcp` n'ont pas de plafond. Joué par `cmd/svarog-mcp/tests/http/connections.rs`.

Une session restée 300 s sans requête est fermée par `rmcp`
(`LocalSessionManager`, lu dans sa source) : le client reçoit alors `404` et
doit refaire `initialize`. Le projet, lui, reste ouvert.

Une panique d'outil sous le verrou du projet le laisse empoisonné (SV-219),
et sur le serveur partagé, pour toutes les sessions : chaque appel reçoit
`-32603` « le verrou du projet est empoisonné », et refaire `initialize` n'y
change rien, la session neuve partageant le même verrou. Seul le
redémarrage du serveur rend le projet.

### Ce qu'une session apprend des autres

Une session abonnée à la ressource du projet reçoit
`notifications/resources/updated` sur son flux `GET` à chaque appel d'une
**autre** session qui a changé ce que le serveur sert : une écriture, un
retour, une reprise, une ouverture, une fermeture, un import. Jamais pour
ses propres appels, ni pour une lecture, une sauvegarde, un refus qui n'a
rien écrit ou une écriture qui n'a rien changé. Un appel refusé après
avoir écrit est dit, ce qu'il a écrit étant servi : un `timeline_undo` de
plusieurs pas arrêté en route, une écriture dont la sauvegarde
automatique échoue, un import dont la vignette échoue après l'indexation
du média. La notification ne nomme que
`svarog://project/current` : elle dit « relis », pas ce qui a changé. Une
session n'en reçoit qu'une par quart de seconde au plus : les écritures
qui tombent dans cet intervalle n'en font qu'une, envoyée à son terme, et
la plus tardive est toujours dite. Les raisons, et ce qui a été écarté,
sont dans l'ADR 0017.

Un refus qui a tiré un identifiant avant de refuser — un `insert` sur un
média inconnu — n'est pas dit, et la ressource relue en diffère pourtant
par un seul nombre, le générateur d'identifiants que la timeline porte
(`ids`) ; rien de ce que montre la fenêtre de montage n'en dépend.

- **S'abonner** : `resources/subscribe`, paramètre
  `{"uri": "svarog://project/current"}`, sans qu'un projet soit ouvert ;
  `resources/unsubscribe` retire l'abonnement.
- **Écouter** : `GET /mcp`, avec `Mcp-Session-Id` et
  `Accept: text/event-stream`, gardé ouvert. Le serveur le sert parce qu'il
  garde le mode de session hérité de `rmcp`.
- **Rester abonné** : l'abonnement tombe avec sa session, au premier envoi
  refusé, et au bout de 180 s sans aucune de ces requêtes de sa session :
  appel d'outil, liste des outils, des ressources ou de leurs gabarits,
  lecture de la ressource, abonnement, `ping`. Un client qui ne fait
  qu'écouter garde donc son abonnement par un `ping` au moins toutes les
  trois minutes. Une session refaite après 300 s sans requête n'est
  abonnée à rien : le client se réabonne.
- **Un client du protocole 2026-07-28 n'apprend rien** : il n'a pas de
  session, donc ni flux `GET` ni abonnement, et sa découverte
  (`server/discover`) ne lui annonce pas l'abonnement.
- **Un abonné qui ne lit plus son flux ne retient personne** : une fois
  pleins les tampons du transport, l'envoi qui lui est destiné attend, et
  lui seul ; les écritures des autres sessions aboutissent, et les autres
  abonnés sont notifiés. Un abonné qui n'ouvre jamais son flux ne coûte
  au serveur que les seize dernières notifications de sa session, rejouées
  quand il l'ouvre. Joué, avec le premier point, par
  `cmd/svarog-mcp/tests/http/notify.rs`.

Joué à la main le 4 octobre 2026 sous Windows 11, `curl` 8.14.1, sur le
binaire de développement (`cargo build -p svarog-mcp-server --bin
svarog-mcp`) lancé en `svarog-mcp --http 127.0.0.1:0 --root <racine>`,
sans jeton ; `$URL` est l'adresse que sa ligne de démarrage donne, et
`$A` la session qu'un `initialize` a ouverte. Chaque `POST` porte
`-H 'content-type: application/json' -H 'accept: application/json,
text/event-stream'`, que les lignes ci-dessous taisent ; une requête du
protocole 2026-07-28 porte dans `_meta` sa version, ses capacités et
l'identité du client, noté `$META`. Réponses recopiées, corps abrégés :

| Commande | Réponse |
|---|---|
| `curl -X POST "$URL" --data '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18",…}}'` | `"capabilities":{"resources":{"subscribe":true},"tools":{}}` |
| `curl -i "$URL" -H 'accept: text/event-stream' -H "mcp-session-id: $A" -H 'mcp-protocol-version: 2025-06-18'` | `200`, `text/event-stream` ; l'amorce : `data:` vide, `id: 0`, `retry: 3000` |
| la même, sans `mcp-session-id` | `400`, `Bad Request: Session ID is required` |
| la même, sans session, `mcp-protocol-version: 2026-07-28` | `405`, `allow: POST` |
| `curl -X POST "$URL" -H "mcp-session-id: $A" -H 'mcp-protocol-version: 2025-06-18' --data '{…"method":"resources/subscribe","params":{"uri":"svarog://project/current"}}'` | `{"jsonrpc":"2.0","id":2,"result":{}}` |
| `curl -i -X POST "$URL" -H 'mcp-protocol-version: 2026-07-28' -H 'mcp-method: resources/subscribe' -H 'mcp-name: svarog://project/current' --data '{…"params":{"uri":…,"_meta":$META}}'` | `404`, `{"code":-32601,"message":"resources/subscribe"}` |
| `curl -i -X POST "$URL" -H 'mcp-protocol-version: 2026-07-28' -H 'mcp-method: subscriptions/listen' --data '{…"params":{"notifications":{"resourceSubscriptions":[…]},"_meta":$META}}'` | `404`, `{"code":-32601,"message":"subscriptions/listen"}` |
| `curl -X POST "$URL" -H 'mcp-protocol-version: 2026-07-28' -H 'mcp-method: server/discover' --data '{…"method":"server/discover","params":{"_meta":$META}}'` | `"capabilities":{"resources":{},"tools":{}}`, sans abonnement |

Sans `mcp-name`, le `resources/subscribe` du 2026-07-28 reçoit `400` et
`-32020`, « missing required Mcp-Name header ». Deux sessions abonnées et
à l'écoute par `curl -N`, la première fait `project_new`, puis
`timeline_edit` `add_track` et `set_track`, trois appels aboutis
(`"isError":false`) : son flux ne porte que l'amorce, celui de la seconde
deux notifications, la première tout de suite, la seconde au terme du
quart de seconde qui l'a suivie, pour les écritures tombées pendant.

```console
data: {"jsonrpc":"2.0","method":"notifications/resources/updated","params":{"uri":"svarog://project/current"}}
id: 0

data: {"jsonrpc":"2.0","method":"notifications/resources/updated","params":{"uri":"svarog://project/current"}}
id: 1
```

### Brancher Claude Code

Une entrée de type `http` dans le `.mcp.json` du répertoire de travail. La
forme est celle de la documentation de Claude Code
(<https://code.claude.com/docs/en/mcp>, lue le 2026-10-03) ; **elle n'a pas
été jouée dans une session Claude Code** (dernière section). Sur la boucle
locale, sans jeton :

```json
{
  "mcpServers": {
    "svarog": {
      "type": "http",
      "url": "http://127.0.0.1:7777/mcp"
    }
  }
}
```

Avec un jeton posé sur le serveur, le `.mcp.json` nomme la variable sans sa
valeur :

```json
"headers": {
  "Authorization": "Bearer ${SVAROG_MCP_TOKEN}"
}
```

Selon cette documentation, Claude Code remplace `${…}` dans `url` et
`headers` par la variable de son propre environnement ; une variable absente
y est transmise **telle quelle**, `${SVAROG_MCP_TOKEN}` compris, avec un
avertissement de `claude mcp list` — le serveur répond alors `401`, et
Claude Code, dont l'en-tête `Authorization` a été configuré, rapporte une
connexion en échec. `${SVAROG_MCP_TOKEN:-}` donnerait `Bearer ` à la place,
refusé de même. La documentation lit aussi « comme vides » certaines
variables d'identifiants (`ANTHROPIC_API_KEY`, `NPM_TOKEN`…) qu'elle ne donne
que par exemples ; `SVAROG_MCP_TOKEN` n'y figure pas.

**Pas de `claude mcp add --transport http … --header "Authorization: Bearer
…"`** avec la valeur du jeton : pour la même raison que les clés des moteurs
(« Poser la clé sans la versionner »), elle passerait en argument puis
resterait en clair dans la configuration de Claude Code.

Le `.mcp.json` du dépôt reste en stdio : c'est celui que
`cmd/svarog-mcp/tests/mcp_json.rs` éprouve, et le premier scénario n'a besoin
que d'un client.

### La fenêtre de montage

`svarog-review --url` s'attache au serveur de l'agent en session de plus :
le propriétaire y corrige à la main pendant que l'agent travaille, sans lui
écrire. Sans `--url`, la fenêtre lance son propre `svarog-mcp` sur stdio,
comme avant ; un projet que l'agent tient ouvert lui est alors refusé par
`locked`, jusqu'à ce que l'agent le ferme et qu'un clic sur « Relire » le
relise.

#### La marche à suivre, sous Windows

Trois terminaux PowerShell : le serveur, Claude Code, la fenêtre. Le montage
est ici dans `C:\Users\<vous>\Videos\montage`, le dépôt dans
`C:\Users\<vous>\Svarog`. Les deux binaires se construisent depuis le dépôt :

```powershell
Set-Location C:\Users\<vous>\Svarog
cargo build --release -p svarog-mcp-server
cargo build --release -p svarog-review-app --features review
```

Ils sont dans `target\release` (`svarog-mcp.exe`, `svarog-review.exe`). Dans
chacun des trois terminaux, les mettre en tête du `PATH` le temps de la
session :

```powershell
$env:Path = "C:\Users\<vous>\Svarog\target\release;$env:Path"
```

**Le jeton**, s'il en faut un. Sur la boucle locale, il est facultatif ; posé
sur le serveur, il est exigé de chaque client, l'agent et la fenêtre compris
(« Le jeton »). Il se pose dans **chacun des trois terminaux**, avant la
commande, jamais sur une ligne de commande :

```powershell
$env:SVAROG_MCP_TOKEN = [System.Net.NetworkCredential]::new('', (Read-Host -AsSecureString 'jeton')).Password
```

`Read-Host -AsSecureString` garde la saisie hors de l'écran et de l'historique
de PowerShell. La conversion vers le texte a été jouée sous Windows
PowerShell 5.1, une chaîne protégée faite d'un jeton d'essai tenant lieu de
la saisie.

1. **Le serveur**, dans le premier terminal ; il tourne jusqu'au Ctrl-C :

   ```powershell
   svarog-mcp --http 127.0.0.1:7777 --root C:\Users\<vous>\Videos\montage
   ```

   Joué avec le binaire `--release`, sur un répertoire d'essai : la ligne
   « serveur MCP démarré » nomme `127.0.0.1:7777`, et `token` y vaut
   `false` sans la variable.

2. **L'agent**, dans le deuxième : le `.mcp.json` de « Brancher Claude Code »
   posé dans le répertoire du montage, puis Claude Code lancé depuis lui.

   ```powershell
   Set-Location C:\Users\<vous>\Videos\montage
   $mcp = '{ "mcpServers": { "svarog": { "type": "http", "url": "http://127.0.0.1:7777/mcp" } } }'
   [System.IO.File]::WriteAllText("$PWD\.mcp.json", $mcp)
   claude
   ```

   Avec un jeton, la ligne `$mcp` est celle-ci, dont l'en-tête
   `Authorization` nomme la variable sans sa valeur (« Brancher Claude
   Code ») ; entre guillemets simples, PowerShell laisse
   `${SVAROG_MCP_TOKEN}` tel quel, pour Claude Code :

   ```powershell
   $mcp = '{ "mcpServers": { "svarog": { "type": "http", "url": "http://127.0.0.1:7777/mcp", "headers": { "Authorization": "Bearer ${SVAROG_MCP_TOKEN}" } } } }'
   ```

   `WriteAllText` écrit de l'UTF-8 sans marque d'ordre d'octets — joué, avec
   et sans l'en-tête : le fichier commence par `{`, et `ConvertFrom-Json` le
   relit, `Bearer ${SVAROG_MCP_TOKEN}` compris ; `Set-Content -Encoding utf8`
   et `Out-File` de Windows PowerShell 5.1 en écrivent une.

3. **La fenêtre**, dans le troisième :

   ```powershell
   svarog-review --url http://127.0.0.1:7777/mcp
   ```

   Ou, pour qu'elle ouvre le projet si le serveur n'en tient encore aucun
   quand elle s'attache :

   ```powershell
   svarog-review --url http://127.0.0.1:7777/mcp C:\Users\<vous>\Videos\montage\montage.svarog
   ```

   Elle lit le jeton dans `SVAROG_MCP_TOKEN`, ou dans la variable que
   `--token-env <NOM>` nomme, blancs d'entourage retirés comme le serveur
   les retire. Une variable que `--token-env` nomme sans qu'elle porte de
   jeton, absente ou vide, est une ligne fausse : la fenêtre ne s'ouvre
   pas, dit `svarog-review : --token-env <NOM> : variable absente ou vide`
   et sort par le code 2. L'adresse s'écrit en entier, `/mcp` compris, et
   en `http://` seulement : le serveur ne porte pas de TLS. `--server` et
   `--root` sont refusés à côté de `--url` : la fenêtre ne lance rien, et
   n'écrit rien sur le disque.

#### Ce que la fenêtre fait du projet de l'agent

- **Elle lit le projet que le serveur tient, sans l'ouvrir.** S'il n'en
  tient aucun, elle montre le refus du serveur, `no_project` puis
  `aucun projet ouvert`, et « Relire » ; dès que l'agent en ouvre un, elle
  le montre, sans clic et sans rien ouvrir. Avec un projet sur sa ligne de
  commande, elle l'ouvre elle-même, à l'attache seulement : c'est alors le
  projet de toutes les sessions, le `project_open` de l'agent est refusé
  par `already_open`, et l'agent y travaille sans rien ouvrir. « Relire »
  n'ouvre jamais rien : l'agent qui ferme le projet pour en ouvrir un
  autre ne trouve pas sa place prise par la fenêtre, qui montre alors
  `no_project`. Seule la reprise d'une attache refusée, par « Relire »,
  ouvre encore le projet de la ligne de commande.
- **Elle montre le projet que le serveur tient, pas forcément celui de sa
  ligne de commande**, et sans le dire : si l'agent en a ouvert un autre,
  c'est celui-là qu'elle lit. Aucun outil de lecture ne nomme le projet
  ouvert (ADR 0016).
- **Elle ne le ferme jamais.** Fermée, elle laisse le projet ouvert à
  l'agent ; aucun de ses appels n'est `project_close`.
- **Un geste est un seul `timeline_edit`**, dans l'historique de l'agent :
  un `timeline_undo` de l'agent le défait, comme il défait les siens
  (ADR 0016). La fenêtre relit ensuite le projet entier.
- **Elle ne sauvegarde jamais.** `project_save` écrirait l'état entier du
  processus, et avec lui une suite d'écritures que l'agent n'a peut-être
  pas finie. Un geste entre dans le prochain `project_save` de l'agent :
  pour le garder, le lui demander. La sauvegarde automatique du serveur,
  `<nom>.autosave.svarog` à côté du projet, n'a pas de minuterie : une
  commande, de l'agent ou de la fenêtre, la réécrit si 30 s ont passé
  depuis sa dernière écriture, et seulement alors. Un geste n'y entre
  qu'avec la première de ces écritures qui le suit ; si aucune commande ne
  vient ensuite, il n'y entre jamais. Un `project_close` de l'agent sans
  sauvegarde, ou l'arrêt du serveur, le perd comme toute écriture qui n'a
  pas été sauvegardée, et aucun outil ne recharge la sauvegarde
  automatique (ADR 0016).
- **Ce que l'agent écrit paraît sans clic.** La fenêtre s'abonne à la
  ressource du projet dès son attache (« Ce qu'une session apprend des
  autres », SV-276), et relit le projet quand le serveur lui notifie une
  écriture de l'agent : un quart de seconde au moins après la réponse de
  sa lecture précédente, jamais pendant qu'un de ses appels attend sa
  réponse, ni pendant qu'un geste est tenu, la relecture attendant alors
  le relâchement. Un refus qu'un geste a
  reçu reste affiché par-dessus ces relectures, jusqu'au clic ou au geste
  suivant. « Relire » relit aussi, sur demande.
- **Sans nouvelle du serveur pendant une minute**, ni notification ni
  appel, la fenêtre se réabonne et relit le projet : c'est un repli, pour
  un abonnement perdu sans qu'elle le sache — une session que son client a
  refaite, ou que le serveur a retirée au bout de 180 s sans appel —, pas
  la façon dont elle suit l'agent. Au repos, elle fait donc deux requêtes
  par minute.
- **Réduite, la fenêtre ne suit rien** : le système ne lui fait dessiner
  aucune image, et elle n'envoie aucune requête. Au-delà de trois
  minutes, le serveur la retire de ses abonnés, et au-delà de cinq, il
  ferme sa session. Rouverte après plus d'une minute, elle se réabonne
  en relisant, et montre l'état du serveur à ce moment (lu dans le code,
  non éprouvé sur une fenêtre réduite).
- **Un glissé qui commence pendant une relecture ne prend pas**, comme
  sous « Relire » : la main est gelée tant qu'un appel est en vol. Sous un
  agent qui écrit sans pause, cela arrive jusqu'à quatre fois par seconde,
  le temps d'une relecture ; il suffit alors de reprendre le glissé.
- **Une lecture est une seule requête**, la ressource
  `svarog://project/current`, que le serveur écrit sous une seule prise du
  verrou du projet : elle montre un seul état, et aboutit même quand
  l'agent écrit sans pause. Le banc des Écarts de SV-276, l'agent écrivant
  à chaque milliseconde ou presque, a vu aboutir chacune des relectures de
  la fenêtre ; lues par pages de `timeline_inspect`, comme avant, presque
  aucune n'aboutissait. Un projet que le serveur a ouvert malgré ses
  violations, deux clips qui se chevauchent par exemple, se montre tel
  qu'il est.
- **Un geste sur une vue périmée** est jugé par la garde de la fenêtre, qui
  dit « projet modifié », puis par le serveur, dont le refus se montre mot
  pour mot ; la vue revient alors à l'état du serveur, relu dans la
  foulée. Si cette relecture ne rend rien — l'agent a fermé le projet
  entre-temps —, la fenêtre
  dit ce que le geste laisse à dire, puis « non relu » et ce qui a empêché
  la relecture ; la vue reste celle d'avant le geste, et « Relire » montre
  l'état du serveur.
- **Un refus de la porte se montre tel qu'elle l'écrit**, son statut puis
  son corps, et rien d'autre : `401` et `jeton absent ou refusé` pour un
  jeton absent ou faux, `404` et `seul /mcp est servi` pour une adresse
  sans `/mcp`. La fenêtre est à relancer, avec le bon jeton ou la bonne
  adresse.
- **Le serveur arrêté ne s'apprend qu'à l'appel suivant** de la fenêtre, un
  geste, « Relire », ou le repli d'une minute (lu dans le code) : elle dit
  alors « serveur perdu ». Elle le dit aussi
  d'un appel resté 10 s sans réponse, le serveur vivant : un outil de
  l'agent qui tient le verrou du projet plus longtemps, un long
  `media_import`, y suffit (lu dans le code, non éprouvé). Rien ne reprend
  un serveur perdu : la fenêtre est à relancer.
- Une session que le serveur a fermée est refaite par le client de la
  fenêtre à sa requête suivante, le projet resté ouvert, et le repli la
  réabonne. Le repli faisant une requête par minute au plus tard, une
  fenêtre visible ne reste plus les 300 s sans requête au bout desquelles
  le serveur ferme une session ; une fenêtre réduite, si (lu dans le
  code).

**Ce que la fenêtre coûte à l'agent.** Chaque outil tient le verrou du projet
pendant tout son appel (ADR 0016) : un appel de la fenêtre fait attendre un
appel de l'agent au plus le temps qu'il dure. Elle n'appelle aucun outil au
défilement, au zoom, ni pendant un glissé ; au repos, elle ne relit que sur
notification, un quart de seconde au moins après la réponse de la lecture
précédente, et au repli d'une minute ; réduite, elle ne relit rien.
Une lecture tient le verrou le temps que le serveur écrive le projet
entier, 0,59 ms en médiane sur un projet de mille clips, 6,60 ms sur dix
mille (Écarts de SV-156) : la fenêtre ralentit donc encore l'agent, et
ne peut pas ne pas le faire tant qu'elle lit le projet qu'il écrit. Sur un
projet de mille clips, l'agent écrivant sans pause, le banc du suivi
(`cmd/svarog-mcp/tests/review/contention.rs`) a vu la fenêtre relire 56
ou 57 fois en 15 s, le p95 du `timeline_inspect` de l'agent au plus
0,06 ms au-dessus de celui de l'agent seul, et ses tours en perdre de
0,7 à 12,4 % selon la passe, sur un poste qui en faisait de 25 231 à
30 144 sans fenêtre. Relue en boucle, sans attendre de notification,
la même ressource portait ce p95 de 0,31 à 0,81 ms. Elle tient une connexion
ouverte tant que sa session vit : le flux où le serveur pousse ce qui ne
répond à aucune requête, que son client MCP ouvre dès l'attache, et où
arrivent ses notifications. Il ne
prend pas le verrou du projet, mais occupe l'une des 64 connexions que le
serveur sert à la fois (ADR 0016) ; une fois la session expirée, le client
le redemande à intervalles croissants, refusé à chaque fois (lu dans la
source de rmcp 3.3.0, non observé). Les mesures, et le banc qui les
rejoue, sont dans les Écarts de SV-240 et de SV-276
(le journal des tickets).

Joué contre le vrai serveur HTTP, lancé par l'épreuve, la fenêtre menée dans
un harnais sans fenêtre native et l'agent fait d'une session HTTP brute
(`cmd/svarog-mcp/tests/review/shared_*.rs`) : la fenêtre voit sans rien
ouvrir ce que l'agent a inséré, et lui laisse le projet ouvert en partant ;
un geste s'écrit dans sa session, et une seconde session de l'agent le
relit ; le journal du serveur ne compte de la fenêtre ni sauvegarde ni
fermeture, et une ouverture seulement quand elle reçoit un projet que le
serveur ne tient pas ; la fenêtre montre sans clic ce que l'agent ouvre
puis insère, et rien d'autre ne la fait relire ; « Relire » ne rouvre pas
le projet que l'agent a fermé ; tué
sous la fenêtre, le serveur est dit perdu à l'appel suivant ; un mauvais
jeton et une adresse sans `/mcp` se disent tels que la porte les écrit ;
sous un agent qui écrit sans pause, chaque relecture aboutit
(`cmd/svarog-mcp/tests/review/contention.rs`).

## Ce qui n'a pas été vérifié

- **macOS et Linux.** Tout ce qui précède a été joué sur Windows 11. Le
  `.mcp.json` ne porte rien qui dépende d'un OS — commande sans suffixe,
  racine relative, `env` vide —, mais aucune session n'a été montée ailleurs,
  et l'absence de dépendance visible n'est pas une mesure.
- **`cargo install --path cmd/svarog-mcp` dans `~/.cargo/bin`.** Rien n'a été
  posé dans le `~/.cargo/bin` de ce poste. Les mesures du scénario portaient
  sur le binaire de `cargo build --release -p svarog-mcp-server`, son
  répertoire `target/release` mis en tête du `PATH` : c'est bien la commande
  nue `svarog-mcp` du fichier que le client a lancée, résolue par le `PATH`,
  mais pas depuis l'emplacement qu'`install` lui donnerait.
- **Une session Claude Code complète.** Le serveur d'un `.mcp.json` reste en
  attente d'approbation tant qu'une session interactive ne l'a pas approuvé
  (capture ci-dessus), et cette approbation n'a pas été donnée ici. Ce qui a
  été joué, c'est la séquence du scénario sur le serveur que ce fichier
  décrit — commande, arguments et environnement lus **du fichier** —, par le
  script ci-dessus et par `cmd/svarog-mcp/tests/mcp_json.rs`.
- **Une synthèse sur un vrai moteur.** Ni `ElevenLabs` ni Google n'ont été
  joints par `speech_synthesize` ou `speech_voices` : leur forfait est celui
  du propriétaire. Les deux outils ont été joués sur un faux moteur, qui
  écrit un vrai WAV (`crates/mcp/src/testing/speech/fake.rs`), et leurs
  refus sur le vrai câblage, sans clé, hors ligne, ou la clé lue et le
  service visé par un mandataire mort de la boucle locale
  (`cmd/svarog-mcp/tests/speech.rs`).
  La voix d'un faux moteur — un sinus de 440 Hz d'une seconde et demie —,
  posée à 1 s par `timeline_edit insert` sur une piste audio, sur les 37
  trames à 25 i/s qui précèdent sa fin (SV-266), s'entend dans le fichier
  que `render_start` écrit en `youtube_1080p` sur le ffmpeg du poste, de
  1 s à 2,48 s et nulle part ailleurs
  (`crates/mcp/src/tools/speech/tests/heard.rs`) ; ce n'est pas le binaire
  qui y sert, mais les mêmes outils sur une file de rendu bâtie comme la
  sienne, le binaire n'ayant aucune porte par où recevoir un faux moteur.
  Un vrai moteur rendra du MP3 pour `ElevenLabs`, que l'import sonde comme
  tout média, sans que cela ait été vu ici.
- **Les clés données par Claude Code.** Le `${…}` d'un `.mcp.json` n'a pas
  été joué avec une clé (« Poser la clé sans la versionner ») : ce qu'en dit
  cette page vient de la documentation de Claude Code et de
  `claude mcp add --help`, pas d'une session.
- **Claude Code sur le serveur HTTP.** L'entrée `http` du `.mcp.json` vient
  de la documentation, pas d'une session : les en-têtes que Claude Code
  envoie — un `Origin`, ou non —, ce qu'il fait d'un `401` (une tentative
  de découverte OAuth, ou non) et sa reprise après une session fermée au
  bout de 300 s n'ont pas été observés. Ce qui a été joué en HTTP, ce sont
  les clients des épreuves (`cmd/svarog-mcp/tests/http/`), l'inspector en
  ligne de commande 0.15.0, qui négocie la version 2025-11-25 et liste les
  outils sans jeton, la porte des origines en place, et un essai à la main
  sur le binaire `--release`, en Python.
- **Les notifications chez un vrai client.** Ce qui les a reçues, ce sont
  les clients des épreuves (`cmd/svarog-mcp/tests/http/notify.rs`),
  `curl` (« Ce qu'une session apprend des autres »), et le client de la
  fenêtre de montage, menée dans un harnais sans fenêtre native
  (`cmd/svarog-mcp/tests/review/shared_follow.rs`) ; ni l'inspector, ni
  Claude Code, ni une fenêtre de montage ouverte à l'écran n'en ont reçu
  de ce serveur, et l'image qu'elle demande pour une relecture que son
  rythme retient n'a été lue que dans la sortie d'egui, pas vue dans
  eframe. Aucune fenêtre n'a été réduite puis rouverte : ce qu'elle fait
  alors est lu dans le code d'eframe et éprouvé sur son modèle seul. Ni
  Linux ni macOS : sous Windows 11, avant que le serveur ne rythme ses
  notifications, un abonné qui ne lisait pas, lu après 4 000 écritures,
  n'en avait reçu que 1 590, et les tampons d'un autre OS peuvent en
  tenir davantage.
- **Le serveur HTTP hors de la boucle locale, avec jeton.** Aucune épreuve
  ne lie une adresse hors de la boucle locale : sous Windows, écouter sur
  une interface du réseau fait intervenir le pare-feu du poste qui joue
  l'épreuve. Seule la décision — refus sans jeton, avant toute liaison —
  est éprouvée automatiquement, et un client distant n'a jamais joint ce
  serveur, ni directement ni par un tunnel SSH ou un mandataire TLS.
- **La fenêtre native attachée en HTTP.** `svarog-review --url` n'a pas
  été lancé : aucune fenêtre ne s'ouvre hors des épreuves, qui mènent la
  fenêtre dans un harnais, attachée par la même `attach_http` que le
  binaire (« La fenêtre de montage ») ; sa ligne de commande, la lecture
  du jeton et le code de sortie d'une variable de `--token-env` sans jeton
  sont éprouvés à part (`cmd/svarog-review/src/args/tests.rs`,
  `cmd/svarog-review/src/http/tests.rs`, `cmd/svarog-review/src/main.rs`).
  Claude Code et la fenêtre n'ont jamais partagé un même serveur : l'agent
  des épreuves est une session HTTP brute.
- **L'arrêt du serveur HTTP.** Aucune épreuve n'envoie de Ctrl-C au
  binaire : sous Windows, cela passe par `unsafe`, que le dépôt interdit.
  L'arrêt a été joué à la main sur le binaire de développement, un rendu de
  dix minutes en cours, le `CTRL_C_EVENT` envoyé à la console du serveur par
  un processus qui s'y attache — ce que fait le terminal. Le serveur sort
  sur le code 0, ffmpeg meurt, son dossier de travail est effacé et le
  `.lock` vidé ; la sortie partielle reste. Tué (`Stop-Process -Force`), il
  laisse ffmpeg encoder seul — la sortie grossissait encore six secondes
  après —, son dossier sur le disque et la déclaration du tenant dans le
  `.lock` ; le binaire d'avant SV-275, qui n'écoutait pas Ctrl-C, faisait de
  même sur un Ctrl-C, et sortait sur `0xC000013A`. Piège de l'essai :
  l'indicateur « ignorer Ctrl-C » passe d'un processus à ses enfants, et un
  serveur lancé par un processus qui le porte ne reçoit jamais le Ctrl-C ;
  l'essai l'a rabattu dans son lanceur, qui le portait. `SIGINT` et
  `SIGTERM` sous Linux et macOS n'ont pas été joués.

### L'épreuve manuelle contre `ElevenLabs`

`cmd/svarog-mcp/tests/elevenlabs.rs` joue le vrai service par le binaire :
`SVAROG_TTS=elevenlabs`, « Bonjour. » dit par la voix
`ELEVENLABS_VOICE_ID`, puis la même phrase redemandée. Elle juge que la
première réponse annonce 8 caractères facturés et range `voix/<nom>.mp3`,
que la seconde est reprise sans frais (`reused: true`, `cost: null`, même
`media_id`), et que la clé n'apparaît ni dans les réponses ni dans le
journal. Elle est ignorée par défaut — ni `just check` ni la CI ne la
jouent — et **n'a jamais été lancée** : chaque passe coûte 8 caractères au
compte dont la clé est posée.

```bash
read -rsp 'ELEVENLABS_API_KEY : ' ELEVENLABS_API_KEY && echo && export ELEVENLABS_API_KEY
export ELEVENLABS_VOICE_ID=<identifiant d'une voix du compte>
cargo nextest run -p svarog-mcp-server --test elevenlabs --run-ignored only --no-capture
```

`read -s` garde la clé hors de l'écran et de l'historique du shell. Sans
l'une des deux variables, l'épreuve échoue en la nommant, avant de lancer
le serveur. `--no-capture` montre les deux réponses, durée rendue et coût
annoncé compris.

ffprobe doit être joignable par le serveur — sur le `PATH`, ou par
`SVAROG_FFMPEG_DIR`, que l'épreuve lui transmet : l'import suit la
synthèse, et une passe dont l'import échoue a déjà payé ses 8 caractères.
