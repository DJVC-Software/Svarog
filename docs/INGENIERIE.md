# Svarog — ingénierie

Moteur de montage vidéo **agent-first**, écrit en Rust. L'interface primaire est
un serveur MCP ; l'agent (Claude Code ou tout client MCP) est l'opérateur. Le
cas d'usage de référence est la vidéo longue parlée, de la prise de parole à la
publication ; la localisation vers le serbe en est une étape (ADR 0014). Tout
ce qui suit découle de ces trois phrases.

Ce document est la référence. Les tickets en sont la
déclinaison opérationnelle ; en cas de contradiction, ce document gagne et le
ticket est corrigé.

---

## 1. Vision et périmètre

### Ce que Svarog est

- Un **moteur** : modèle de timeline, sondage et transformation de médias,
  rendu, parole (transcription, synthèse), persistance de projet.
- Un **serveur MCP** qui expose ce moteur en 20 à 30 outils composés.
- Une **CLI** pour le traitement par lots sans agent dans la boucle.
- Une **application de montage** graphique : l'humain y voit ce que l'agent
  monte et le corrige à la souris et au clavier. Chaque geste est un appel du
  serveur MCP ; humain et agent partagent un seul historique (ADR 0014).

### Ce que Svarog n'est pas

- Un concurrent de Resolve ou Premiere sur l'étendue des fonctions :
  l'application de montage sert le montage piloté par agent, pas
  l'étalonnage fin ni le compositing ; l'export OTIO mène à eux.
- Un implémenteur de codecs. Le décodage et l'encodage passent par ffmpeg,
  comme chez tous les éditeurs du marché.
- Un générateur de vidéos. Svarog monte des médias existants ; il **pilote**
  des générateurs (Manim, Blender, services de génération vidéo) et monte ce
  qu'ils rendent. Un générateur programmatique n'exécute que des gabarits
  livrés avec Svarog, jamais du code venu d'une demande (ADR 0014).

### Cas d'usage de référence

Une prise de parole en français, d'au moins dix minutes, avec la voix de
l'auteur. Sortie : la vidéo dérushée (silences, mots parasites et prises
ratées coupés), illustrée par des visuels placés sur le texte (schémas animés,
scènes 3D, plans d'ambiance), sous-titrée mot à mot, mixée (musique sous la
voix, sonie à −14 LUFS), chapitrée, publiée en privé, avec ses extraits
courts. Le tout piloté depuis une conversation, avec des points de contrôle
quand on le veut.

La localisation en est une étape : la même vidéo en serbe, voix synthétique
(générique d'abord, clonée ensuite), sous-titres, titres remplacés lorsqu'ils
sont des calques, piste audio alternative prête pour YouTube, reproductible sur
cent vidéos sans intervention.

Chaque jalon est jugé sur sa contribution à ce cas d'usage. Une fonctionnalité
qui ne le sert pas attend.

---

## 2. Architecture

### 2.1 Principe

Hexagonale, découpée en tranches verticales par domaine métier. Le métier ne
dépend de rien ; tout dépend du métier.

```
cmd/
  svarog-mcp/            binaire : serveur MCP — câblage des dépendances, rien d'autre
  svarog/                binaire : CLI — câblage des dépendances, rien d'autre
crates/
  timeline/              domaine pur : temps rationnel, pistes, clips, calques, opérations, invariants
  media/                 port Prober/FrameSource ; adaptateur ffmpeg (processus, puis FFI)
  render/                port Renderer ; compilateur timeline -> filter_complex ; adaptateur ffmpeg
  speech/                ports Transcriber/Synthesizer ; adaptateurs whisper-rs, ElevenLabs, Piper ; ajustement de durée par ffmpeg
  localize/              cas d'usage : pipeline de localisation, points de contrôle, lots
  project/               persistance : format .svarog versionné, migrations, OTIO
  mcp/                   adaptateur entrant : outils rmcp -> cas d'usage
  cli/                   adaptateur entrant : commandes clap -> cas d'usage
  gpu/                   phase 2 : compositing wgpu
  review/                phase 3 : interface de revue egui
  platform/              technique partagé : config, journalisation, chemins, processus
```

`speech` est au-dessus de `media` : l'ajustement de la durée d'une synthèse
(SV-103) sonde et rééchantillonne par les binaires ffmpeg que `media` a
trouvés et vérifiés au démarrage, plutôt que de les chercher une seconde
fois. `media` ne connaît pas `speech`.

Chaque crate `crates/<domaine>/` suit la même disposition interne :

```
src/
  lib.rs                 exports publics, rien d'autre
  domain.rs              entités, règles, erreurs métier — aucune dépendance externe
  port.rs                traits que le domaine exige (ce que l'appelant veut, pas ce que l'implémentation offre)
  service.rs             cas d'usage, orchestration
  <adaptateur>.rs        un fichier par adaptateur sortant (ffmpeg.rs, elevenlabs.rs…)
```

### 2.2 Règles non négociables

- **Sens des dépendances** : `adaptateur -> service -> domaine`. Jamais
  l'inverse. `timeline` ne connaît ni ffmpeg, ni tokio, ni serde_json, ni MCP.
- **Les traits appartiennent à l'appelant.** `render` définit le trait
  `FrameSource` qu'il consomme ; `media` l'implémente. Pas l'inverse.
- **Injection par construction.** Toute dépendance arrive dans `new(...)`.
  Aucun `static mut`, aucun `lazy_static`/`OnceLock` porteur d'état métier,
  aucune fonction `init()` cachée.
- **Découper par domaine, jamais par couche.** Pas de crate `utils`, `common`,
  `models`, `helpers`. Le technique partagé va dans `platform`, et `platform`
  ne contient rien de métier.
- **Le domaine est synchrone.** `async` n'existe que dans les adaptateurs et
  les binaires (tokio). Un cas d'usage qui a besoin d'I/O reçoit un port ; c'est
  l'adaptateur qui est asynchrone derrière.
- **Dépendances du domaine** : `std`, `serde` (derive uniquement), `thiserror`.
  Rien d'autre. Cette liste est fermée ; l'étendre est une décision d'architecture
  (ADR).

### 2.3 Temps

Le temps est **rationnel**, jamais flottant. `Timecode { num: i64, den: u32 }`
avec la base de temps de la timeline (ex. 1/48000 pour aligner audio et vidéo).
Toute conversion vers ou depuis une base différente est explicite et testée.
Un `f64` n'apparaît qu'à l'affichage.

### 2.4 Erreurs

- Domaine : `enum Error` par crate avec `thiserror`, variantes nommées par la
  règle violée (`ClipOverlap`, `MediaMissing { path }`), jamais `Other(String)`.
- Adaptateurs : traduisent les erreurs externes vers les variantes du port.
  Contexte ajouté à chaque étape : `.map_err(|e| Error::Probe { path, source: e })`.
- Binaires : `anyhow` autorisé, uniquement là. C'est la frontière où l'erreur
  est journalisée, **une seule fois**, puis convertie en code de sortie ou en
  erreur MCP.
- `unwrap()` et `expect()` sont interdits hors tests (`clippy::unwrap_used`,
  `clippy::expect_used` en `deny`). Un invariant prouvé s'exprime avec
  `unreachable!()` et un commentaire qui donne la preuve.
- Aucune erreur ignorée. `let _ = ...` sur un `Result` porte un commentaire qui
  dit pourquoi l'échec est acceptable.
- Une panique d'outil MCP est rattrapée à la frontière (`call_tool`),
  journalisée une fois avec l'outil et la requête, et rendue en erreur
  JSON-RPC `-32603` : l'appel reçoit une réponse. `panic = "abort"` est
  refusé à la compilation, parce que la garde n'y rattraperait rien.

### 2.5 Médias : ffmpeg, en deux temps

1. **Processus** (`ffmpeg`/`ffprobe` sur le PATH, version épinglée minimale).
   Arguments passés en tableau, jamais par un shell. Sortie parsée en JSON
   (`-print_format json`, `-progress pipe:`). C'est l'adaptateur du MVP :
   simple, robuste, portable, et il rend le rendu inspectable — la ligne de
   commande complète est journalisée et rejouable.
2. **FFI** (`ffmpeg-next`) derrière le même port quand un profil montre que le
   coût du processus ou de la sérialisation des trames domine. Pas avant.

Le compilateur `timeline -> filter_complex` est du code pur, testé par
instantanés : une timeline donnée produit un graphe de filtres donné, à l'octet
près.

### 2.6 MCP

- SDK : `rmcp` (officiel). Transport stdio par défaut, HTTP streamable en
  option.
- **Budget d'outils : 30 maximum.** Chaque outil exposé coûte des tokens à chaque
  appel, utilisé ou non. On compose (`timeline_edit` avec une opération en
  paramètre) plutôt que d'exposer une fonction par méthode.
- Un outil = un cas d'usage. L'outil valide ses entrées à la frontière et
  appelle un service ; il ne contient pas de logique métier.
- `preview_frame(t)` renvoie une image. C'est l'outil qui permet à l'agent de
  *voir* ; sans lui, il monte à l'aveugle. Taille plafonnée, format WebP.
- Les erreurs métier sont renvoyées comme résultats d'outil structurés
  (`is_error: true`, code stable, message court), jamais comme erreurs de
  protocole. L'agent doit pouvoir réagir.
- L'état du projet est exposé en **ressource** MCP (`svarog://project/current`),
  pas dans chaque réponse d'outil.

### 2.7 Décisions d'architecture

Toute décision structurante est un fichier `docs/adr/NNNN-titre.md` : contexte,
décision, conséquences, alternatives rejetées. Un ADR n'est jamais modifié ; il
est remplacé par un autre qui le cite.

---

## 3. Rust : style et conventions

### 3.1 Outils

| Outil | Réglage | Gate CI |
|---|---|---|
| `rustfmt` | `rustfmt.toml` : `max_width = 100`, `use_field_init_shorthand = true` | `cargo fmt --check` |
| `clippy` | `-D warnings`, `-W clippy::pedantic`, `-D clippy::unwrap_used`, `-D clippy::expect_used`, `-D clippy::panic` | bloquant |
| `cargo-deny` | licences autorisées, advisories, doublons | bloquant |
| `cargo-nextest` | exécution des tests, sortie JUnit | bloquant |
| `cargo-doc` | `-D rustdoc::broken_intra_doc_links` | bloquant |
| `cargo-machete` | dépendances inutilisées | bloquant |
| `cargo-fuzz` | parseurs (`.svarog`, OTIO, sortie ffprobe) | nocturne |
| `criterion` | bancs de performance | comparatif sur PR, consultatif |

Toolchain épinglée dans `rust-toolchain.toml` (stable, montée de version par
PR dédiée). MSRV = la toolchain épinglée ; on ne promet rien en dessous.

### 3.2 Limites de taille

| Portée | Maximum |
|---|---|
| Fonction | 40 lignes |
| Paramètres | 4 — au-delà, une structure |
| Profondeur d'imbrication | 3 |
| Fichier adaptateur entrant (`mcp/`, `cli/`) | 10 fonctions publiques |
| Fichier domaine / service / adaptateur sortant | 5 fonctions publiques |
| Fichier | 300 lignes |

Dépasser n'est pas un motif de refus : c'est le signal qu'il faut découper, **par
responsabilité**. `service_1.rs` et `service_2.rs` sont une régression.

### 3.3 Langue

- **Identifiants en anglais.** C'est l'idiome Rust et celui des crates qu'on
  consomme ; mélanger rend le code illisible.
- **Documentation, commentaires, messages de commit, tickets en français.**
- Un commentaire dit **pourquoi**, un piège, une décision non évidente. Un
  commentaire qui paraphrase le code est supprimé en revue.
- `// SAFETY:` obligatoire au-dessus de chaque bloc `unsafe`, et `unsafe`
  n'existe que dans l'adaptateur FFI.

### 3.4 Idiomes retenus

- Types nouveaux plutôt qu'alias : `struct ClipId(u64)`, jamais `type ClipId = u64`.
- Constructeurs qui valident : `Timecode::new(num, den) -> Result<Self>` ; un
  type construit est un type valide.
- Pas de `Box<dyn Error>` dans les signatures publiques.
- `impl Trait` en argument, `Arc<dyn Trait>` pour l'injection quand le
  polymorphisme est dynamique par nature (plusieurs adaptateurs TTS à
  l'exécution).
- Pas de `clone()` de trames. Une trame est `Arc<Frame>` ; on partage, on ne
  copie pas.
- `#[must_use]` sur tout ce qui renvoie une valeur qu'ignorer serait un bogue.
- Pas de macro maison sauf pour éliminer une duplication mesurée (≥ 3 sites).
- Pas de code mort, pas de fonction « au cas où », pas d'abstraction anticipée.
  Le deuxième usage justifie l'abstraction, pas le premier.

### 3.5 Tests

- Unitaires dans le module (`#[cfg(test)] mod tests`), nommés par le
  comportement : `split_at_boundary_keeps_both_halves`.
- Intégration dans `tests/` par crate, avec un ffmpeg réel.
- **Aucun média binaire dans le dépôt.** Les fixtures sont générées à la volée
  par `ffmpeg -f lavfi` (`testsrc`, `sine`) dans un répertoire temporaire.
- Invariants de timeline sous `proptest` : aucune séquence d'opérations ne
  produit deux clips qui se chevauchent sur une piste.
- Instantanés `insta` pour le compilateur de filtres et les schémas JSON MCP.
- Un test qui asserte contre la constante que le code lit ne garde rien. On
  asserte contre une valeur indépendante.
- Un banc `criterion` par budget de performance (§ 4), rien de plus.

---

## 4. Performance : ce qu'on cherche, et comment

### 4.1 Méthode

Mesurer avant d'optimiser. Chaque budget ci-dessous a un banc `criterion` ou un
test d'intégration chronométré. Une optimisation sans mesure avant/après dans la
PR est refusée. Les `tracing` spans instrumentent chaque étape du pipeline ;
`tracing-flame` produit un flamegraph à la demande.

### 4.2 Budgets

| Mesure | Budget | Où |
|---|---|---|
| Démarrage du serveur MCP jusqu'à `initialize` | < 100 ms | `cmd/svarog-mcp` |
| Opération de timeline (insert, split, trim) sur 10 000 clips | < 1 ms, O(log n) | `timeline` |
| `preview_frame` 1080p, cache froid, depuis proxy | < 300 ms | `media` |
| `preview_frame`, cache chaud | < 50 ms | `media` |
| Rendu 1080p H.264, CPU 8 cœurs | ≥ 1× temps réel | `render` |
| Rendu 1080p, NVENC/QSV/AMF disponible | ≥ 4× temps réel | `render` |
| Transcription 10 min, whisper `small`, CPU | < 2× durée | `speech` |
| Mémoire : cache de trames | plafond configurable, 512 Mo par défaut, jamais dépassé | `media` |
| Ouverture d'un projet de 10 000 clips | < 200 ms | `project` |

### 4.3 Leviers, dans l'ordre

1. **Proxys.** Toute source > 1080p reçoit un proxy 540p à l'import. Aperçus et
   transcription travaillent sur le proxy ; seul le rendu final touche la source.
2. **Zéro copie.** Trames en `Arc<Frame>`, tampons `bytes::Bytes`, pas de
   `Vec<u8>` cloné entre étapes.
3. **Cache de trames LRU** borné en octets, clé = (média, temps, résolution).
4. **Rendu par segments.** Sans effet transversal, la timeline se découpe en
   segments rendus en parallèle puis concaténés sans ré-encodage.
5. **Encodeur matériel** détecté à l'exécution (nvenc, qsv, amf, videotoolbox)
   avec repli logiciel silencieux et journalisé.
6. **FFI** ffmpeg derrière le port `FrameSource` quand un profil montre que le
   processus domine. Pas avant.
7. **GPU** (wgpu) pour le compositing quand le `filter_complex` devient le goulot
   sur les superpositions et le texte. Phase 2, sur mesure.

### 4.4 Ce qu'on refuse

- Optimiser sans banc.
- Un cache sans plafond.
- Une dépendance ajoutée pour gagner moins de 10 % sur une mesure.
- Un `unsafe` pour la performance hors adaptateur FFI.

---

## 5. CI/CD

### 5.1 Pipeline `ci.yml` — sur chaque PR et chaque poussée sur `main`

```
fmt ──┐
clippy ┤
deny  ─┼──> test (ubuntu, windows, macos) ──> build release ──> doc
machete┘         │
                 └── artefacts : journaux complets, rapport JUnit, binaires
```

- ffmpeg installé sur chaque runner (version épinglée par OS).
- `cargo nextest run --no-fail-fast --profile ci` : tout s'exécute, tout est
  rapporté, rien n'est masqué par le premier échec.
- **Journaux** : chaque job téléverse `target/ci-logs/` (sortie brute, JUnit,
  `RUST_LOG=debug` des tests en échec). Rétention 30 jours. C'est la matière
  première de toute correction.
- Cache `Swatinem/rust-cache`, clé par OS et par `Cargo.lock`.
- Durée cible du pipeline complet : < 15 min. Au-delà, on découpe.

### 5.2 `main` est protégée

- PR obligatoire, `ci` vert obligatoire, historique linéaire (squash).
- Une PR = un ticket. Le titre suit le format de commit ; le corps dit
  `Closes #N`.
- Personne ne pousse sur `main`, agents compris.

### 5.3 Un échec sur `main`

Un échec de `ci` sur `main` passe avant tout le reste. Il se corrige par une PR
qui cite l'étape en échec et son journal ; jamais de poussée sur `main`, et un
humain fusionne.

### 5.4 Livraison `release.yml`

- Sur tag `vX.Y.Z` : build des trois OS, `sha256sums`, notes générées par
  `git-cliff` depuis les commits, GitHub Release.
- Paquet Debian (`cargo-deb`) et manifestes winget/scoop/Homebrew produits par
  le même workflow.
- Semver strict. Le format `.svarog` a sa propre version, indépendante.

### 5.5 Nocturne `nightly.yml`

- `cargo-fuzz` 10 min par cible.
- Bancs `criterion` complets, historique publié.
- `cargo update` d'essai : compile-t-on avec les dernières versions ? Résultat
  en issue si non, sans modifier `Cargo.lock`.
- Propriété globale des invariants de la timeline (`proptest`, SV-047) à
  100 000 cas, dix fois ce que `ci` joue : job `properties`, recette
  `just properties`.

### 5.6 Dépendances

Dependabot, hebdomadaire, cargo et GitHub Actions. Une montée de version majeure
est une PR à part avec justification. `Cargo.lock` est commité.

---

## 6. Processus

### 6.1 Tickets

- Un ticket est une issue GitHub. Il a une clé stable `SV-NNN`, un jalon, des
  labels, des étapes, des critères d'acceptation, des dépendances.
- Un ticket est **fait** quand ses critères sont vérifiés par un test ou une
  commande reproductible citée dans la PR. « Ça marche chez moi » n'est pas un
  critère.
- Un ticket qui grossit se découpe ; il ne se rallonge pas.

### 6.2 Branches et commits

- `feat/SV-123-slug`, `fix/SV-124-slug`.
- Message : `type(portée): sujet`, impératif, français. Types : `feat`, `fix`,
  `refactor`, `perf`, `test`, `docs`, `chore`, `ci`. Le sujet dit ce qui change,
  le corps dit pourquoi. Pas de description du diff.
- Aucune mention d'assistant, d'IA ou de co-auteur automatique.

### 6.3 Revue

Une PR est relue pour : sens des dépendances, limites de taille, erreurs
enveloppées, tests qui peuvent échouer, budget de performance touché. Une PR
sans test pour une correction de bogue est renvoyée.

### 6.4 Jalons

| Jalon | Contenu | Sortie |
|---|---|---|
| M0 | Fondations du dépôt, CI | `cargo test` vert sur trois OS, `main` protégée |
| M1 | Domaine timeline | Bibliothèque testée, bancs, aucune I/O |
| M2 | Média | Sondage, proxys, vignettes, extraction de trame |
| M3 | Rendu | Timeline -> fichier vidéo via ffmpeg, progression, annulation |
| M4 | Parole | Transcription locale, synthèse par trois adaptateurs |
| M5 | Projet | Format `.svarog`, migrations, OTIO |
| M6 | Localisation | Pipeline FR->SR de bout en bout, mode lot |
| M7 | Serveur MCP | 30 outils max, `preview_frame`, ressource projet |
| M8 | CLI | Traitement par lots sans agent |
| M9 | Performance | Tous les budgets de § 4 tenus et gardés en CI |
| M10 | GPU | Compositing wgpu derrière le port `Compositor` |
| M11 | Qualité et sécurité | Fuzz, deny, validation aux frontières, SBOM |
| M12 | Distribution | Binaires, paquets, documentation publiée |
| M13 | Montage | Application graphique de montage, chaque geste passe par le serveur MCP |
| M14 | Production | Dérushage par le texte, visuels générés et placés, habillage, extraits courts, mise en ligne |

Le **MVP** (ADR 0014) : une prise de parole française d'au moins dix minutes
entre, une vidéo montée et publiée en privé sort, pilotée depuis Claude Code et
revue ou corrigée dans l'application de montage. Il couvre M0 à M5, M7, M13 et
le cœur de M14 : transcription (SV-096, SV-104), dérushage (SV-304, SV-305),
sous-titres mot à mot (SV-307), plan de montage et placement (SV-298, SV-313).
M6 suit. M8 à M12 viennent après la première vidéo publiée ; un besoin mesuré
en fait remonter un ticket. La persistance (M5)
précède la localisation et le MCP parce que les deux ouvrent, sauvegardent et
reprennent des projets.

---

## 7. Sécurité

- **Aucun shell.** ffmpeg, ffprobe, whisper : processus lancés avec un tableau
  d'arguments. Un chemin de fichier n'est jamais interpolé dans une chaîne.
- **Racines autorisées.** Le serveur MCP n'ouvre que des chemins sous les
  racines déclarées au démarrage. Un chemin hors racine est refusé avant tout
  accès disque, y compris via lien symbolique. Seule exception, en écriture :
  une sortie d'aperçu ou de rendu peut aller sous le dossier temporaire du
  système, jugée de même ; il ne s'ouvre jamais en lecture (SV-491).
- **Secrets** : clés d'API lues dans l'environnement, jamais en argument, jamais
  journalisées, jamais dans un fichier de projet.
- **Entrées externes** validées à la frontière (outil MCP, commande CLI,
  fichier `.svarog`) et nulle part ailleurs.
- **Réseau** : seuls les adaptateurs déclarés (ElevenLabs, Google TTS,
  téléchargement de modèles whisper, fournisseurs de génération et mise en
  ligne de M14, ADR 0014) sortent, vers des hôtes fixés, avec délai et taille
  de réponse plafonnés.
- **Chaîne d'approvisionnement** : `Cargo.lock` commité, `cargo-deny` bloquant,
  SBOM CycloneDX publié avec chaque release.
- Pas d'outil MCP « exécuter une commande ». Jamais.

---

## 8. Catalogue des outils MCP (cible, ≤ 30)

| Outil | Rôle |
|---|---|
| `project_open` / `project_save` / `project_new` | cycle de vie du projet |
| `media_import` | importe, sonde, génère proxy et vignettes |
| `media_list` / `media_info` | catalogue et métadonnées |
| `timeline_inspect` | état des pistes et clips, paginé |
| `timeline_edit` | une opération : insert, overwrite, split, trim, move, ripple_delete, lift |
| `text_layer_edit` | créer, modifier, supprimer un calque texte |
| `audio_edit` | replace, mix, volume, fade, normalize |
| `subtitles_set` | attacher des sous-titres (sidecar ou incrustés) |
| `transcribe` | segments horodatés au mot |
| `synthesize` | texte -> audio via l'adaptateur choisi |
| `fit_audio_to_segments` | ajuste la durée de la synthèse aux segments source |
| `preview_frame` | image à l'instant t |
| `preview_sheet` | planche-contact sur un intervalle |
| `waveform` | pics audio sur un intervalle |
| `scene_detect` | coupes détectées |
| `render_start` / `render_status` / `render_cancel` | rendu asynchrone |
| `export_otio` / `import_otio` | interopérabilité |
| `undo` / `redo` | historique |
| `localize_run` / `localize_status` | pipeline de localisation, points de contrôle |
| `plan_edit` | plan de montage : ajouter, modifier, retirer, placer les plans (ADR 0014) |
| `generate` | demande à un générateur, par gabarit ; rend un média importé (ADR 0014) |

Ressources : `svarog://project/current`, `svarog://render/<id>/log`.
Prompts : `localize-video`, `review-cut`.

---

## 9. Ce que ce document ne décide pas encore

- Le format exact des points de contrôle de localisation (fichier ou ressource
  MCP). ADR au jalon M5.
- Le passage ffmpeg processus -> FFI. Décision sur profil, jalon M9.

La licence, qui figurait ici, est tranchée par l'ADR 0018 : GPL-3.0 ou
ultérieure, dépôt public. Elle remplace l'ADR 0004.
