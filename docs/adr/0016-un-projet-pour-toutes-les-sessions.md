# ADR 0016 — Un projet pour toutes les sessions, et la porte du transport HTTP
statut: accepté
date: 2026-10-03
remplace: —
ticket: SV-275

## Contexte

L'ADR 0014 fait de l'humain un second opérateur : chaque geste de
l'application de montage est « un appel du serveur MCP : un seul historique,
que le geste vienne de l'humain ou de l'agent ». Deux clients doivent donc
parler au **même** serveur. stdio ne le permet pas : un processus, un client.
SV-166 apporte le transport HTTP streamable, et portait une phrase qui,
appliquée à la lettre, isolait chaque session dans son projet — l'inverse de
ce que l'ADR 0014 demande.

Ce que `rmcp` 3.3.0 fait, lu dans sa source
(`transport/streamable_http_server/tower.rs`, `session/local.rs`) :

- `StreamableHttpService::new` prend une **fabrique** de service, un
  gestionnaire de sessions et une configuration. La fabrique est appelée à
  chaque `initialize` d'une session (protocoles antérieurs au 2026-07-28),
  mais aussi à **chaque requête** du protocole 2026-07-28, qui n'a plus de
  session, et une fois par nom d'outil pour en lire le schéma.
- `LocalSessionManager` ferme une session restée 300 s sans requête ; le
  client reçoit ensuite `404` et refait `initialize`.
- La configuration par défaut borne `Host` à `localhost`, `127.0.0.1` et
  `::1`, ce qui arrête le rebinding DNS. Elle laisse vide la liste des
  origines, et une liste vide **coupe** la validation d'`Origin`. Le chemin
  de la requête n'est pas regardé. Aucune authentification n'est faite côté
  serveur : la feature `auth` est l'OAuth du client.
- `rmcp` recopie les en-têtes de la requête dans le contexte que les outils
  reçoivent.

Ce que le serveur porte : `SvarogServer` dérive `Clone` et ne tient que des
`Arc` — le service du projet derrière un `Mutex` de `std`, la file de rendu,
le moteur de synthèse, les racines. Chaque outil synchrone tient ce `Mutex`
pendant tout son appel.

Un serveur HTTP local qui édite des fichiers est joignable par toute page web
ouverte dans un navigateur du poste : directement sur `127.0.0.1`, ou par un
nom que la page fait pointer sur la boucle locale. La spécification du
transport HTTP streamable demande de valider `Origin`, de ne lier que la
boucle locale par défaut, et d'authentifier.

L'ADR 0007, § Idempotence, écarte une clé d'idempotence fournie par le
client parce qu'il y a « un seul opérateur, sur stdio ». Cette prémisse
cesse d'être vraie ; l'ADR 0007 ne se modifie pas (`docs/adr/README.md`),
c'est celui-ci qui le dit.

## Décision

### Une session par client, un projet par processus

La fabrique de session rend **un clone du serveur, jamais un service neuf**
(`cmd/svarog-mcp/src/http.rs`). Toutes les sessions — et toutes les requêtes
sans session du protocole 2026-07-28 — partagent donc le projet ouvert, son
historique, son verrou et sa sauvegarde automatique, la file de rendu, le
moteur de synthèse et les racines. Ce qui est propre à une session vit chez
`rmcp`, dans le contexte de chaque requête : le pair, le jeton d'annulation,
le jeton de progression, si bien qu'une notification de progression revient
à la session qui l'a demandée.

Partagés aussi, et voulus : un `timeline_undo` d'une session défait
l'écriture d'une autre ; une écriture d'une session périme les curseurs de
l'autre (`invalid_cursor`) ; un rendu lancé par l'une se lit et s'annule par
l'autre.

### La fermeture vaut pour toutes les sessions

`project_close` ferme le projet du processus. Une autre session qui y
travaillait reçoit ensuite `no_project`, un état nommé, et en sort par
`project_open`. `project_new` et `project_open` sont refusés par
`already_open` quelle que soit la session qui a ouvert ; les autres outils
agissent sur le projet ouvert sans rien ouvrir. Les descriptions publiées
des trois outils le disent.

Une fermeture n'interrompt pas un outil synchrone, qui tient le verrou du
service. Des deux outils asynchrones : `render_start` prend l'instantané de
la timeline sous le verrou, **avant** d'attendre la file — au premier rendu,
la sonde du poste, plusieurs secondes —, si bien qu'une fermeture, ou
l'ouverture d'un autre projet, pendant cette attente ne le touche pas : le
rendu est celui du projet tel qu'il était à l'appel
(`tools/render/tests/closing.rs`) ; `speech_synthesize`, qui choisit le
dossier de la voix avant la synthèse et l'importe après, relit le chemin du
projet sous le verrou de l'import et refuse par le code d'adaptateur
`project_changed` si un autre projet a été ouvert entre-temps — la voix
reste rangée, payée, à côté du premier.

### Une panique empoisonne le projet de toutes les sessions

Le verrou du projet qu'une panique d'outil empoisonne reste refusé
(SV-219) : le reprendre servirait un service dont un appel est mort au
milieu d'une écriture. Sur le serveur partagé, ce verrou est celui de toutes
les sessions, et une session neuve reçoit un clone qui porte le même : la
reconnexion, qui rend le projet en stdio parce qu'elle relance le
processus, ne le rend plus en HTTP. Seul le redémarrage du serveur le rend,
à l'agent comme à la fenêtre (`server/tests/unwind.rs`).

### La porte du transport HTTP

- `--http` prend une adresse IP littérale et un port. Le port 0 est admis ;
  l'adresse liée va à la ligne de démarrage, sur stderr.
- Est locale une adresse pour laquelle `IpAddr::is_loopback` est vrai ;
  `::ffff:127.0.0.1` ne l'est pas.
- Le jeton est `SVAROG_MCP_TOKEN`, lu dans l'environnement, blancs
  d'entourage retirés ; vide ou fait de blancs, il est absent.
- **Hors boucle locale sans jeton : refus au démarrage**, code de sortie 2,
  avant toute liaison. Une adresse qui ne se lie pas — un port déjà pris —
  arrête le démarrage sur le code 1 : ce n'est pas une ligne de commande
  fausse, mais un poste qui ne la sert pas.
- **Posé, le jeton est exigé de toute requête**, boucle locale comprise, en
  `Authorization: Bearer`, schéma lu sans casse. Il est comparé par
  empreinte BLAKE3, dont l'égalité est en temps constant et qui efface la
  longueur du jeton présenté ; un refus rend `401` et
  `WWW-Authenticate: Bearer`. Le jeton n'est jamais journalisé.
- L'en-tête `Authorization` est retiré de toute requête avant `rmcp`, jeton
  exigé ou non : aucun outil ne reçoit un identifiant.
- La liste des origines admises est celle du serveur lui-même au port lié
  (`localhost`, `127.0.0.1`, `[::1]`, l'adresse liée si elle n'est pas
  « toutes interfaces »). Le serveur ne sert aucune page : aucune page de
  navigateur n'a l'une de ces origines, et `rmcp` refuse en `403` une
  requête qui en porte une autre, `null` comprise. Une requête sans
  `Origin` passe.
- Sur la boucle locale, `Host` est borné aux noms de `rmcp` plus l'adresse
  liée. Hors boucle locale, il n'est pas vérifié.
- Seul `/mcp` est servi ; tout autre chemin rend `404`, après le jeton.
- Aucune couche CORS. La requête préliminaire qu'une page envoie porte son
  `Origin`, et `rmcp` juge l'origine avant la méthode : elle reçoit `403`.
  Un `OPTIONS` sans `Origin`, qu'aucun navigateur n'envoie, reçoit `405`.
- Les en-têtes d'une requête doivent arriver en 10 s, y compris ceux de la
  requête suivante d'une connexion gardée ouverte ; au plus 64 connexions
  sont servies à la fois, la suivante attendant dans la file de l'OS. La
  porte ne juge le jeton qu'une fois les en-têtes lus : sans ces bornes, un
  pair sans jeton tenait des connexions muettes sans fin, chacune avec un
  tampon d'en-têtes de hyper qui va jusqu'à 408 Kio. Les sessions de `rmcp`
  n'ont pas de plafond : seul un client que la porte admet en ouvre, et le
  délai d'inactivité de 300 s les borne.
- **Hors de la boucle locale, le transport est en clair.** Rien ne le
  chiffre : le jeton passe lisible à chaque requête, et qui observe le
  réseau — un Wi-Fi partagé — le lit et le rejoue, avec tous les outils
  derrière lui. Le serveur ne porte pas de TLS ; pour un client distant, il
  reste sur la boucle locale et se joint par un tunnel chiffré — `ssh -L`,
  sous lequel le client nomme `127.0.0.1` et passe la vérification de
  `Host` — ou par un mandataire TLS. Ni l'un ni l'autre n'a été joué.

### L'arrêt

Le serveur HTTP s'arrête au premier Ctrl-C : il cesse d'accepter, rend la
main à `main`, et la chute de l'exécuteur fait tomber ses tâches et le
dernier clone du serveur. Le ffmpeg d'un rendu en cours, lancé dans son
propre groupe de processus pour que le Ctrl-C du terminal ne l'atteigne
pas (`platform::process`), meurt avec la tâche qui le suit
(`kill_on_drop`), qui efface aussi son dossier de travail ; le verrou du
fichier de projet est rendu. Comme en stdio, la sauvegarde automatique
n'est pas vidée, et une sortie partielle peut rester (`RenderQueue::drop`).

Un arrêt par `kill` — `SIGTERM`, `SIGKILL`, `TerminateProcess` — ne lance
aucun destructeur : ffmpeg survit et continue d'encoder, son dossier de
travail reste, et le fichier `.lock` garde la déclaration du tenant, que la
prise suivante journalise comme la reprise d'un verrou périmé
(`crates/project/src/io/lock.rs`). Seul `SIGINT` est écouté. Et
l'indicateur « ignorer Ctrl-C » de Windows passe d'un processus à ses
enfants : un serveur lancé par un processus qui le porte ne reçoit jamais
le Ctrl-C, et ne s'arrête que tué.

L'attente du signal est seule hors de portée d'une épreuve : envoyer un
`CTRL_C_EVENT` à un autre processus passe par `unsafe`, que le dépôt
interdit (`crates/cli/src/render/tests.rs`). Ce que l'arrêt fait est un
essai à la main, consigné avec SV-275 (le journal des tickets).

### L'idempotence, avec deux opérateurs

La clé d'idempotence fournie par le client reste écartée. Une réponse perdue
se rattrape toujours en relisant l'état ; ce que cette relecture ne dit plus
seule, c'est si l'écriture lue est la sienne ou celle de l'autre opérateur,
qui a pu écrire entre-temps. `history_position` et le résumé que chaque
écriture rend restent le moyen de le savoir.

## Conséquences

- `cmd/svarog-mcp` dépend de `hyper` (`server`, `http1`), de `hyper-util`
  (`tokio`), de `http-body-util` et de `bytes`, tous déjà dans l'arbre, et
  active la feature `transport-streamable-http-server` de `rmcp`, qui fait
  entrer cinq crates dans `Cargo.lock` : `async-trait`, `chacha20`,
  `rand` 0.10, `rand_core` 0.10 et `sse-stream`, sous MIT OR Apache-2.0.
  La feature `signal` de `tokio`, que `crates/cli` tire déjà, n'en fait
  entrer aucun. `cargo deny check` reste vert.
- Les épreuves du binaire (`cmd/svarog-mcp/tests/http/`) jouent deux
  sessions HTTP qui partagent un clip, deux écritures parallèles dont l'ordre
  final est sériel, une fermeture entre sessions, deux connexions tenues à
  la fois, les bornes des connexions, chaque refus du démarrage — sondé tant
  que le binaire vit — et chaque refus de la porte avec son témoin. Celles
  du crate (`tools/project/tests/sessions.rs`,
  `tools/speech/tests/changed.rs`, `tools/render/tests/closing.rs`,
  `server/tests/unwind.rs`) rejouent le partage sur des clones d'un
  serveur. Deux requêtes HTTP ne se chevauchent dans le serveur qu'au
  hasard : l'exclusion des écritures se provoque dans le crate, huit
  sessions sur quatre fils.
- La fenêtre de montage lit aujourd'hui par `project_open` … `project_close`
  sur son propre serveur enfant. Attachée à un serveur partagé, son
  ouverture serait refusée par `already_open` et sa fermeture fermerait le
  projet de l'agent : l'attache HTTP de la fenêtre (SV-240) doit lire sans
  ouvrir ni fermer.
- Aucun outil de lecture ne dit quel projet est ouvert ; une session qui
  arrive ne l'apprend que par le refus `already_open`, dont le message porte
  le chemin **absolu** du projet. Sur un serveur partagé, ce chemin sort vers
  une autre session, peut-être distante, quand l'ADR 0007 veut un chemin
  rendu relatif à sa racine : cela relève de SV-262, et la ressource du
  projet de SV-156 comblerait le premier manque.
- Une fermeture par une autre session perd ce qui n'était pas sauvegardé :
  la sauvegarde automatique est écrite au plus toutes les 30 s par le
  binaire, et aucun outil ne la recharge.
- Les outils synchrones attendent le `Mutex` de `std` sur un fil de
  l'exécuteur tokio. Pour deux clients, sans conséquence ; au-delà du nombre
  de fils de l'exécuteur, des appels en attente le bloqueraient (SV-162).
- Une session inactive 300 s est perdue pour son client, qui refait
  `initialize` ; le projet reste ouvert.
- SV-276, qui apprendra à un client ce que l'autre a fait, aura besoin d'un
  registre des pairs partagé entre les clones : la fabrique-clone est ce qui
  le rend possible.
- La forme d'une entrée `http` dans le `.mcp.json` de Claude Code vient de
  sa documentation ; les en-têtes qu'il envoie et sa conduite devant un
  `401` ne sont pas observés (`docs/mcp/claude-code.md`).

## Alternatives rejetées

### Un service neuf par session

C'est ce que demandait la phrase de SV-166. Deux sessions auraient deux
`ProjectService`, deux historiques, et le second `project_open` du même
fichier tomberait sur le verrou du premier : l'humain et l'agent ne se
verraient jamais. Et `rmcp` appelle la fabrique à chaque requête du
protocole 2026-07-28 : un service neuf y donnerait un projet par requête,
pas même un par session.

### Compter les ouvertures, refuser la fermeture, la réserver à qui a ouvert

Les trois demandent de savoir quelle session a ouvert, et si une autre vit
encore. En 2026-07-28, une requête n'a pas de session : un appel est servi
sans `initialize`. Avant, une session meurt au bout de 300 s d'inactivité
pendant que le projet doit rester ouvert. Aucune notion fiable de « l'autre
session » n'existe, et l'ADR 0014 fait de l'humain et de l'agent deux
opérateurs d'un même historique, pas un propriétaire et un invité.

### Laisser `Origin` à la configuration par défaut de `rmcp`

La liste vide coupe la validation : une requête qui porte l'origine d'une
page étrangère est servie. Ce qui arrête aujourd'hui un navigateur, ce sont
d'autres refus de `rmcp` — le préflight par `405`, une requête simple par
`406` ou `415` selon ses en-têtes `Accept` et `Content-Type` —, qui n'ont
pas été écrits pour cela et qu'aucune règle d'ici ne tient.

### Le jeton seulement hors de la boucle locale

Une page web du poste est un client de la boucle locale comme un autre. Un
jeton posé que le serveur n'exigerait pas en local laisserait croire à une
protection qui n'existe pas.

### Un nom d'hôte dans `--http`

`localhost` se résout en `::1` ou en `127.0.0.1` selon le poste : le serveur
écouterait sur l'une quand le client joint l'autre, et la décision « boucle
locale ou non » porterait sur une adresse que l'opérateur n'a pas écrite.

### axum pour loger le service

Quatre crates de plus (`axum`, `axum-core`, `matchit`, `mime`) pour une
seule route, que hyper sert en quelques lignes.

### S'arrêter seulement tué

C'était la première version : ni le serveur stdio ni le serveur HTTP ne
vident la sauvegarde automatique à l'arrêt, et l'attente d'un Ctrl-C est du
code qu'aucune épreuve ne garde sous Windows. Mais la sauvegarde n'est pas
tout ce qu'un arrêt défait : tué, le serveur laissait le ffmpeg d'un rendu
encoder seul, hors d'atteinte du Ctrl-C, et son dossier de travail sur le
disque. En stdio, la fin de stdin fait déjà tomber l'exécuteur ; le Ctrl-C
donne la même issue au serveur HTTP.

### TLS dans le serveur

Un certificat à produire, à renouveler et à faire accepter par chaque
client, pour un serveur que le premier usage lance sur la boucle locale.
Un tunnel chiffré ou un mandataire fait ce travail sans que le serveur en
porte la charge.
