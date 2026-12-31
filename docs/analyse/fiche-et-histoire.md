# La fiche et l'histoire de chaque post (SV-435)

Ce que Diffusion garde de chaque post publié, pour que l'Analyse
(SV-436 à SV-438) puisse dire ce qui marche.

## Ce que la relève lit de Buffer

La requête `Posts` (`crates/review/src/buffer/wire.rs`) demande, en plus
des compteurs : `id`, `text`, `externalLink` et `assets { type mimeType }`.
Ces champs figurent dans la référence publique du type `Post`
(developers.buffer.com, relevée en décembre 2026).

- **Hashtags** : Buffer n'a pas de champ pour eux (ses `tags` sont ses
  étiquettes internes) ; ils se lisent dans le texte, en minuscules, sans
  doublon.
- **Nature du média** : vidéo si un média est une vidéo, sinon image ;
  texte sans média ; inconnue si Buffer n'a rien dit.
- **Tolérance** : si Buffer refuse la requête (champ retiré, schéma
  changé), la relève se rabat sur la requête d'avant, sans fiche : les
  chiffres arrivent quand même.

## L'histoire

Gardée dans le fichier du cache de Diffusion (`diffusion.json`, SV-416),
clé `archive.entries` : pour chaque post, sa dernière fiche, ses derniers
compteurs, et des points `{ "t": instant, "v": vues, "e": engagés }`.

- Au plus un point par heure pendant les deux premiers jours du post, puis
  au plus un par jour : un post suivi trois mois garde environ cent trente
  points.
- Les statistiques importées des exports des réseaux (SV-440) se gardent
  à côté, clé `archive.watch`, par clé de post (`exports-reseaux.md`).
- Un post s'oublie 90 jours après sa publication, et ses statistiques
  importées avec lui. La relève couvre elle
  aussi 90 jours.
- La vitesse d'un post se lit dans ces points : vues à +1 h, +24 h et +7 j,
  quand une relève les a vues entre l'âge visé et une fois et demie cet
  âge.

## Le lien au projet

Un post publié depuis Diffusion garde l'identifiant que Buffer lui donne
et le fichier publié (`archive.links`). Le projet est le `.svarog` le plus
récent du dossier du fichier, sinon du dossier au-dessus ; il est lu en
lecture seule, en JSON brut, sans serveur (la fenêtre n'ouvre jamais un
projet, SV-240). La fiche de la vidéo :

| Champ | Ce qu'il dit |
|---|---|
| `seconds` | la durée (fin du dernier clip ou calque) |
| `shots`, `cuts_per_minute` | les clips actifs des pistes vidéo, et les coupes par minute |
| `opening` | titres et sous-titres qui commencent avant 3 s |
| `subtitles` | une piste de sous-titres non vide, ou un réglage de sous-titres |
| `music`, `tempo` | la première piste son nommée « musique » : son fichier, et `tempo`/`bpm` s'il est écrit |
| `voice` | la part de la durée couverte par les pistes son nommées « voix » |
| `frame` | vertical, horizontal ou carré |
| `series` | le nom du dossier du projet |

Un champ absent laisse sa mesure vide. Aucune clé ni jeton n'entre dans
ces fichiers.
