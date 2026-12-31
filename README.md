# Svarog

*[English version](README.en.md)*

Logiciel de montage vidéo dont l'opérateur est un agent, en Rust. L'interface
primaire est un serveur MCP ; l'humain monte dans une application graphique
dont chaque geste est un appel de ce serveur. Cas d'usage de référence : la vidéo longue parlée,
de la prise de parole à la publication — dérushage par le texte, visuels
générés par des outils tiers puis placés, sous-titres, mixage, extraits courts.
La localisation du français vers le serbe en est une étape
([ADR 0014](docs/adr/0014-monteur-pilote-par-agent.md)).

État : en développement. Le serveur MCP rend une vidéo depuis une conversation.

| Document | Contenu |
|---|---|
| [`docs/INGENIERIE.md`](docs/INGENIERIE.md) | Architecture, style Rust, budgets de performance, CI/CD, processus, sécurité, catalogue MCP |
| [`docs/mcp/claude-code.md`](docs/mcp/claude-code.md) | Brancher le serveur MCP dans Claude Code : racines, variables, premier scénario |
| [`docs/mcp/montage.md`](docs/mcp/montage.md) | Monter une vidéo en quelques appels : lots, pistes nommées, fichiers posés par leur chemin, mesure |
| [`docs/media/compatibilite.md`](docs/media/compatibilite.md) | Matrice conteneurs × codecs : testé, attendu, refusé |

## Jalons

| | Jalon | Sortie |
|---|---|---|
| M0 | Fondations | CI verte sur trois OS, `main` protégée |
| M1 | Timeline | Domaine pur, testé, sans I/O |
| M2 | Média | Sondage, proxys, vignettes, extraction de trame |
| M3 | Rendu | Timeline → vidéo via ffmpeg |
| M4 | Parole | Transcription locale, synthèse |
| M5 | Projet | Format `.svarog`, OTIO |
| M6 | Localisation | Pipeline FR→SR de bout en bout |
| M7 | MCP | ≤ 30 outils, `preview_frame` |
| M8 | CLI | Traitement par lots |
| M9 | Performance | Budgets tenus et gardés |
| M10 | GPU | Compositing wgpu |
| M11 | Qualité, sécurité | Fuzz, deny, SBOM |
| M12 | Distribution | Binaires, paquets, docs |
| M13 | Montage | Application graphique de montage, chaque geste passe par le serveur MCP |
| M14 | Production | Dérushage par le texte, visuels générés, habillage, extraits courts, mise en ligne |

MVP : M0 à M5, M7, M13 et le cœur de M14 — une prise de parole de dix minutes
entre, une vidéo montée par l'agent, revue et corrigée dans l'application, puis
publiée en privé, sort. M6 suit ; M8 à M12 après la première vidéo publiée.

## Vérifier avant une PR

```bash
just check
```

Enchaîne `fmt`, `lint`, `deny`, `machete`, `test`, `doc` ; chaque sortie est aussi
écrite dans `target/ci-logs/`.

## Licence

Svarog est un logiciel libre, publié sous **GPL-3.0 ou ultérieure** : voir
[`LICENSE`](LICENSE) et l'[ADR 0018](docs/adr/0018-licence-libre.md). Les mentions
des dépendances sont dans [`NOTICE-TIERS.md`](NOTICE-TIERS.md).
