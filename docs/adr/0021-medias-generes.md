# ADR 0021 — Des médias générés par une extension, réglables à la main
statut: accepté
date: 2026-12-31
remplace: —
ticket: SV-512

## Contexte

Le propriétaire veut monter des vidéos 3D et des vidéos faites par du code
(graphes d'enquête, animations de données) dans Svarog, et en régler les
détails à la main dans la fenêtre : la couleur d'une courbe, l'angle d'une
caméra, un texte dans une scène, sans repasser par un script à éditer.

Ce qui existe au 2026-12-31 :

- Un clip lit un média par son `MediaId` ; le domaine de la timeline ne sait
  rien de l'origine du fichier.
- L'ADR 0014 interdit à Svarog d'exécuter du code venu d'une demande, et §7
  interdit tout outil « exécuter une commande ».
- L'ADR 0019 fait d'une extension un programme installé par l'utilisateur,
  qui parle MCP ; elle apporte des outils, un connecteur, un panneau, et
  bientôt des effets (SV-510).
- Blender tourne sans fenêtre (`blender -b`) et la chaîne 3D du propriétaire
  l'utilise déjà ; three.js tourne dans un navigateur sans fenêtre.

## Décision

**Un média généré est une recette : une extension, un de ses générateurs, et
des valeurs de paramètres.** L'extension déclare `provides = ["generator"]`
et décrit chaque générateur dans son manifeste : son nom, ses paramètres
typés (nombre borné, booléen, couleur, texte court, choix, fichier choisi par
l'utilisateur), ses formats de sortie (vidéo avec ou sans alpha, son, image).

1. **Le projet garde la recette, pas seulement le fichier.** La médiathèque
   reçoit une entrée « générée » : la recette, la durée, la taille, la
   cadence. Le fichier produit vit dans le cache du projet, sous une clé qui
   hache la recette, la version du générateur et ses fichiers d'entrée. Le
   domaine de la timeline ne change pas : le clip cite un `MediaId` comme
   avant.
2. **Le code vient toujours d'une extension installée.** L'agent MCP et la
   fenêtre ne font que choisir un générateur et des valeurs, validées contre
   le manifeste. Aucun code n'arrive par une requête : ADR 0014 et §7 tiennent.
3. **La génération tourne en arrière-plan.** Changer une valeur relance le
   générateur sur une copie de la recette ; le clip garde l'ancien fichier
   jusqu'à ce que le nouveau soit prêt, puis bascule. Un générateur en échec
   garde l'ancien fichier et dit pourquoi.
4. **Trois familles de générateurs, livrées comme extensions d'exemple** :
   Python (bibliothèque de dessin, graphes), Blender (scène `.blend` ou script
   de scène, rendu `-b`), three.js (page rendue dans un navigateur sans
   fenêtre). Le contrat est le même pour les trois : des valeurs en entrée,
   des images ou un fichier vidéo dans un dossier donné en sortie.
5. **Un projet dont l'extension manque s'ouvre quand même** : le dernier
   fichier en cache sert tant qu'il existe, et la recette est signalée comme
   non régénérable.

## Conséquences

- Le catalogue MCP reste à 30 outils : une recette se pose et se règle par
  les opérations existantes de la médiathèque et de la timeline, étendues.
- Le rendu final n'attend jamais un générateur : il rend avec le fichier en
  cache, et refuse proprement si une recette n'a jamais été générée.
- Un générateur est lent (Blender) : la fenêtre montre la progression, et une
  annulation arrête le processus de l'extension.
- Le format `.svarog` gagne une entrée de médiathèque : migration et version
  du format, comme pour toute forme nouvelle.

## Options écartées

- **Exécuter un script Python ou JavaScript fourni par l'agent** : contraire
  à l'ADR 0014, et c'est l'injection de code qu'on ne veut pas.
- **Un moteur 3D dans la fenêtre (wgpu)** : des mois de travail pour refaire
  moins bien ce que Blender et three.js font déjà.
- **Un type de clip « généré » dans le domaine** : le domaine n'a pas à
  savoir d'où vient un fichier ; la médiathèque suffit.
