# Décisions d'architecture

Toute décision structurante est un fichier `NNNN-titre.md` dans ce dossier
(`docs/INGENIERIE.md` § 2.7) : ce qui est décidé, pourquoi, ce que ça coûte,
ce qui a été écarté. Un ADR arrive par la PR du ticket qui porte la décision ;
la fusion vaut acceptation.

## Index

| N° | Titre | Statut | Date |
|---|---|---|---|
| [0000](0000-gabarit.md) | Gabarit | — | — |
| 0001 | Protection de `main` | réservé, SV-010 | — |
| [0003](0003-temps-rationnel.md) | Temps rationnel | accepté | 2026-09-14 |
| [0004](0004-licence.md) | Licence | remplacé par 0018 | 2026-09-25 |
| [0005](0005-format-projet.md) | Format de projet | accepté | 2026-09-15 |
| 0006 | Pipeline de localisation | réservé, SV-122 | — |
| [0007](0007-conventions-outils-mcp.md) | Conventions des outils MCP | accepté | 2026-09-17 |
| 0008 | ffmpeg par FFI | réservé, SV-192 | — |
| 0009 | Compositing GPU | réservé, SV-194 | — |
| 0010 | Versions et compatibilité | réservé, SV-232 | — |
| 0011 | Sortie de la 1.0 | réservé, SV-237 | — |
| 0012 | Interface de revue | réservé, SV-239 | — |
| 0013 | Référencement du répertoire frère | réservé, SV-279 | — |
| [0014](0014-monteur-pilote-par-agent.md) | Un monteur piloté par agent | accepté | 2026-09-25 |
| [0015](0015-schemars-dans-le-domaine.md) | `schemars` dans le domaine | accepté | 2026-09-27 |
| [0016](0016-un-projet-pour-toutes-les-sessions.md) | Un projet pour toutes les sessions, et la porte du transport HTTP | accepté | 2026-10-03 |
| [0017](0017-dire-aux-sessions-ce-qu-une-autre-a-change.md) | Dire aux sessions ce qu'une autre a changé du projet | accepté | 2026-10-04 |
| [0018](0018-licence-libre.md) | Licence libre : GPL-3.0 | accepté | 2026-12-23 |
| [0019](0019-extensions.md) | Des extensions, qui montent par le serveur | accepté | 2026-12-23 |
| [0020](0020-secondes-decimales.md) | Des secondes décimales, exactes, aux frontières | accepté | 2026-12-23 |
| [0021](0021-medias-generes.md) | Des médias générés par une extension, réglables à la main | accepté | 2026-12-31 |
| [0022](0022-le-serveur-lance-les-generateurs-actives.md) | Le serveur lance les générateurs que l'utilisateur a activés | accepté | 2026-12-31 |
| [0023](0023-bloc-imbrique-media-pre-rendu.md) | Un bloc imbriqué est un média du projet, pré-rendu | accepté | 2027-01-01 |
| [0024](0024-vignettes-de-clips-dans-les-blocs.md) | Des vignettes de clips dans les blocs d'une extension | accepté | 2027-01-01 |

Statuts de l'index, et rien d'autre :

- `accepté` : l'ADR est fusionné et fait foi.
- `remplacé par NNNN` : un ADR plus récent le remplace.
- `réservé, SV-NNN` : numéro attribué par un ticket pas encore livré, sans
  lien.
- `—` : le gabarit, qui ne décide rien.

L'index est tenu à la main : la PR qui ajoute ou remplace un ADR met cette
table à jour dans le même commit, et la PR qui attribue un numéro à un ticket
du backlog y ajoute la ligne `réservé`.

## On ne modifie pas, on remplace

Un ADR fusionné ne change plus (`docs/INGENIERIE.md` § 2.7) : ni retouche, ni
correction, ni mise à jour de son en-tête. La relecture de sa PR est le seul
moment où son texte bouge. Quand la décision évolue :

1. Écrire un nouvel ADR, numéro suivant, qui cite l'ancien dans `remplace:`
   et dit dans son Contexte ce qui a changé depuis.
2. Dans l'index, passer l'ancien à `remplacé par NNNN` et ajouter le nouveau.

L'ancien fichier garde son texte et son `statut: accepté` : il dit ce qui a
été décidé à sa date ; l'index dit ce qui vaut aujourd'hui. L'historique des
choix reste lisible dans l'ordre où ils ont été faits.

## Format

Copier `0000-gabarit.md`. En-tête sous le titre, de la même forme que celui
des tickets du backlog :

- `statut` : `accepté`, toujours — la fusion vaut acceptation et le fichier
  ne bouge plus ensuite. L'état courant se lit dans l'index.
- `date` : jour de rédaction, `AAAA-MM-JJ`.
- `remplace` : numéro de l'ADR remplacé, ou `—`.
- `ticket` : le `SV-NNN` qui porte la décision.

Puis quatre sections, toutes obligatoires : Contexte, Décision, Conséquences,
Alternatives rejetées. Un ADR sans alternative rejetée n'a rien décidé.

## Numérotation

Quatre chiffres, séquence continue. Le numéro est attribué par le ticket du
backlog qui porte la décision (le journal des tickets) et figure dans l'index dès
l'attribution, en `réservé` tant que l'ADR n'est pas livré.
