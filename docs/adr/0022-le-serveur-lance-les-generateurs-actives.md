# ADR 0022 — Le serveur lance les générateurs que l'utilisateur a activés
statut: accepté
date: 2026-12-31
remplace: —
ticket: SV-512

## Contexte

L'ADR 0019 dit : « Le serveur MCP ne lance jamais d'extension, et aucun
outil MCP n'en déclenche une : un agent ne peut pas faire exécuter un
programme. » L'ADR 0021 dit qu'un média généré se pose et se règle par les
outils MCP existants, et que « changer une valeur relance le générateur ».
Les deux phrases ne tiennent pas ensemble : régler une recette par MCP
(SV-512), puis par l'inspecteur de la fenêtre, qui monte elle aussi par le
serveur (SV-513, ADR 0014), fait lancer un générateur à la suite d'un
appel d'outil.

Ce qui existe au 2026-12-31 :

- Le serveur lance déjà un programme sur une demande d'agent, sous la même
  garde : `media_import {generate}` (SV-472) appelle un fournisseur
  « serveur MCP » que l'utilisateur a branché et confirmé dans la fenêtre,
  et le binaire du serveur le lance (`svarog_review::summon`).
- Une extension n'est active que si l'utilisateur l'a cochée dans
  Réglages, sous l'empreinte SHA-256 de son manifeste (ADR 0019) ; la
  fenêtre l'écrit dans `extensions.json`, dans le répertoire des données.
- Le serveur tourne sans fenêtre (Claude Code, la CLI) : une génération
  qui n'aurait lieu que dans la fenêtre laisserait l'agent seul avec des
  recettes jamais générées, que l'export refuse.

## Décision

**Le serveur lance un générateur, et seulement un générateur d'une
extension que l'utilisateur a activée dans Réglages, sous l'empreinte de
son manifeste actuel.** Il relit le dossier des extensions et
`extensions.json` à chaque demande ; une extension désactivée, ou dont le
manifeste a changé, est refusée en `generator_unavailable` dès la demande
suivante.

1. **Ce que l'agent choisit est borné par le manifeste** : un générateur
   déclaré, des valeurs jugées contre ses paramètres typés (ADR 0021,
   point 2), un fichier d'entrée sous les racines autorisées (§ 7). Aucune
   commande, aucun argument, aucun code ne vient de la demande : la
   commande est celle que Réglages a montrée.
2. **Une extension qui fournit des générateurs ne fournit rien d'autre.**
   Sa commande se lance une fois par génération ; des outils, un onglet ou
   un connecteur restent lancés par la fenêtre seule, comme l'ADR 0019 le
   dit, et aucun outil MCP ne les déclenche.
3. **Une génération est bornée** : trente minutes, deux à la fois sur tout
   le serveur, une par média ; une nouvelle valeur arrête la précédente.

## Conséquences

- La phrase de l'ADR 0019 vaut toujours pour les outils, les onglets et
  les connecteurs ; elle ne vaut plus pour les générateurs.
- L'activation dans Réglages devient le seul geste qui autorise un agent à
  faire tourner un programme d'extension. Réglages doit le dire à côté
  d'une extension qui fournit des générateurs (SV-518).
- Le serveur dépend, à son binaire, de ce que la fenêtre écrit dans le
  répertoire des données : le même couplage que pour les fournisseurs
  (`fournisseurs.json`, SV-472).
- Une extension malveillante activée peut être lancée par un agent avec
  des valeurs valides. C'est le niveau de confiance de l'ADR 0019 : visible,
  pas impossible.

## Alternatives rejetées

### Générer dans la fenêtre seulement

La fenêtre lancerait le générateur en voyant une recette sans fichier.
Sans fenêtre ouverte — Claude Code seul, la CLI —, rien ne se générerait,
et un export serait refusé sans recours. Deux processus capables de
générer le même média auraient aussi à se partager le cache du projet.

### Un outil MCP `generator_run`

Il ferait du lancement un geste à part, mais c'est l'outil « exécuter une
commande » que § 7 interdit, et le catalogue est arrêté à trente noms. La
recette est déjà la demande : la régler suffit.
