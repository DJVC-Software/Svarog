# ADR 0014 — Un monteur piloté par agent
statut: accepté
date: 2026-09-25
remplace: —
ticket: SV-297

## Contexte

`docs/INGENIERIE.md` §1 donnait à Svarog un cas d'usage fondateur, localiser
des vidéos du français vers le serbe, et jugeait chaque jalon sur sa
contribution à ce cas. Il excluait « un générateur de vidéos » et faisait
attendre toute fonctionnalité qui ne servait pas la localisation.

L'usage visé a changé : produire des vidéos longues, dix minutes et plus, à
partir de la voix de l'auteur, avec des visuels explicatifs (schémas animés,
scènes 3D, plans d'ambiance) et leurs déclinaisons courtes. La localisation
en reste une étape, plus la raison d'être.

État au 2026-09-25 :

- Ce qui est livré ne dépend pas de la localisation : domaine `timeline`
  (M1), sondage et extraction `media` (M2), compilateur de rendu ffmpeg (M3,
  16 tickets sur 31), format `.svarog` et export OTIO (M5), serveur MCP à
  14 outils qui rend un MP4 depuis une conversation (M7). 112 tickets fermés
  sur 266.
- M6 (localisation) n'a aucun ticket fermé sur 16. La transcription
  (SV-096), dont dépendent M6 comme le dérushage par le texte, est ouverte.
- M9 à M12 (performance, GPU, qualité et sécurité, distribution) comptent
  63 tickets. Aucun ne rapproche d'une vidéo publiée.
- Les visuels voulus sortent d'outils qui existent : Manim pour les schémas,
  Blender pour la 3D, des services de génération vidéo pour l'ambiance.
  Blender a un séquenceur, mais son API est un interpréteur Python : un agent
  qui y monte écrit du code sans vue structurée de la timeline.

Règles en jeu : le budget de 30 outils (§2.6), l'absence de shell et
d'outil « exécuter une commande » (§7), la liste fermée des sorties réseau
(§7).

## Décision

**Svarog est un logiciel de montage vidéo dont l'opérateur est un agent.**
Son cas d'usage de référence est la vidéo longue parlée : une prise de
parole entre, une vidéo dérushée, illustrée, sous-titrée, mixée, chapitrée
et publiée en privé sort. La localisation vers le serbe est une étape de ce
cas, portée par M6.

**Svarog pilote des générateurs, il n'en est pas un.** Il ne produit aucune
image lui-même. Un générateur reçoit une demande et rend un fichier. Ce
fichier entre dans l'index des médias comme tout autre, avec sa provenance :
générateur, version, gabarit, paramètres, graine, coût.

**Un générateur programmatique n'exécute que des gabarits livrés avec
Svarog.** Un gabarit Manim ou Blender déclare un schéma de paramètres, et
les paramètres sont validés à la frontière. Aucun chemin ne fait exécuter
par Svarog du code venu d'une demande. Le code qu'un agent écrit lui-même
s'exécute dans les outils de l'agent, qui importe ensuite le rendu par
`media_import`.

**Deux outils MCP au plus s'ajoutent : `plan_edit` et `generate`.** Le reste
de M14 entre dans les outils existants, sous forme d'opérations :
`timeline_edit` pour le montage par le texte et le cadrage, `audio_edit`
pour la musique sous la voix et la réduction de bruit, `subtitles_set` pour
les sous-titres mot à mot. Le catalogue des gabarits est une ressource MCP,
pas une description d'outil.

**Chaque fournisseur de génération par réseau est un adaptateur déclaré** :
hôte fixé, délai et taille de réponse plafonnés, clé lue dans
l'environnement, coût porté au `CostLedger` (SV-134).

**L'humain monte aussi, dans une interface graphique.** L'agent n'est pas
le seul opérateur : l'auteur voit la timeline, la lecture et le résultat de
chaque appel, et reprend la main à la souris et au clavier. C'est
l'application de montage de M13 (ADR 0012), dont chaque écriture est un
appel du serveur MCP : un seul historique, que le geste vienne de l'humain
ou de l'agent. Le terminal n'est pas l'interface de l'humain.

**Ordre des jalons.** Le MVP devient : une prise de parole française d'au
moins dix minutes entre, une vidéo montée et publiée en privé sort, pilotée
depuis Claude Code et revue ou corrigée dans l'application de montage. Il
couvre M0 à M5, M7, M13 et le cœur de M14 : transcription (SV-096,
SV-104), dérushage (SV-304, SV-305), sous-titres mot à mot (SV-307), plan de
montage et placement (SV-298, SV-313). M6 suit. M8 à M12 viennent après la
première vidéo publiée.

## Conséquences

- §1, §6.4, §7 et §8 de `docs/INGENIERIE.md` et le `README.md` changent dans la
  même PR que cet ADR.
- Le budget est déjà dépassé avant cet ADR : l'ADR 0007 nomme trente-deux
  outils pour un budget de trente, et aucun test ne garde le plafond
  (SV-159 n'est pas livré). `plan_edit` et `generate` portent le compte à
  trente-quatre. SV-159 doit donc fusionner au moins quatre noms, et SV-314
  ne publie ses deux outils qu'une fois ce plafond gardé par un test.
- Les gabarits deviennent du code du dépôt : ils se testent comme le reste
  (rendu de chaque gabarit dans les tests d'intégration) et leur version
  entre dans la provenance.
- Manim et Blender rejoignent ffmpeg parmi les binaires externes détectés.
  Leur absence est une erreur typée, jamais une panique.
- M13 passe devant M6 et M8 : le MVP n'est atteint qu'avec l'application de
  montage, ce qui l'allonge de ses tickets.
- M8 à M12 ne sont pas abandonnés : ils attendent. Un besoin mesuré (un
  budget de §4.2 dépassé sur une vraie vidéo, une faille) en fait remonter
  un ticket.
- Ce qu'on perd : un agent ne peut pas demander à Svarog une scène que
  personne n'a écrite en gabarit. Il l'écrit lui-même, la rend avec ses
  propres outils et l'importe.

## Alternatives rejetées

### Monter dans Blender, piloté par MCP

Le séquenceur de Blender ne transcrit pas et ne monte pas par le texte. Son
API est un interpréteur Python : l'agent y écrit du code et relit l'état à
la main, sans la timeline typée, l'historique annulable ni les erreurs à
code stable que Svarog expose déjà. Blender reste le meilleur outil pour
les scènes 3D, et c'est à ce titre qu'il entre, comme générateur.

### Réécrire un nouveau logiciel

Le moteur livré est indépendant du cas d'usage. Une réécriture referait
M1, M2, M3, M5 et M7 pour arriver au même point.

### Exécuter les scripts fournis par l'agent

Un gabarit libre (script Manim ou Blender passé en paramètre) donne toute
liberté, mais c'est l'outil « exécuter une commande » de §7 sous un autre
nom. L'agent garde cette liberté dans ses propres outils, hors de Svarog.

### Garder la localisation comme seul critère

Les tickets de M14 attendraient tous, alors que leur socle (transcription,
rendu, MCP) est commun aux deux usages et que la localisation n'a encore
rien livré.
