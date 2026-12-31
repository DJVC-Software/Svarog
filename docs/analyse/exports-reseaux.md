# Les exports des réseaux (SV-440, SV-464)

Buffer ne donne d'un post que ses vues, réactions, commentaires, partages
et enregistrements. Les signaux qui pèsent le plus en 2026
(`algorithmes-2026.md`) ne viennent que des exports des réseaux
eux-mêmes : durée moyenne vue, pourcentage moyen vu, part ayant choisi de
regarder, revisionnages, nouveaux abonnés, sources de trafic.

## Le geste

Dans **Diffusion › Analyse**, carte **Statistiques des réseaux** :

- glisser un export CSV sur la vue, ou **Importer un export…** (le
  sélecteur de fichiers de SV-376) ;
- la carte dit ce que le fichier a donné : le réseau reconnu, les lignes
  lues, celles reliées à un post, celles **sans post**, listées une à une
  (numéro de ligne, titre, date, et pourquoi : aucun post ne lui va, ou
  plusieurs) ; et les colonnes ignorées ;
- chaque réseau des comptes dit combien de ses posts ont des statistiques
  détaillées, ou qu'il ne donne pas d'export que Svarog lise (LinkedIn,
  X…) ;
- la fiche d'un post (SV-437) montre ses statistiques, et ce que son
  réseau ne donne pas.

Une archive `.zip` (YouTube Studio exporte ainsi) ou un classeur
`.xlsx` est refusé avec ce qu'il faut faire : décompresser, ou enregistrer
en CSV. Les statistiques se gardent dans le cache de Diffusion
(`diffusion.json`, clé `archive.watch`, par clé de post) et s'oublient
avec leur post, 90 jours après sa publication. Un export plus récent
remplace ce qu'il redit et garde le reste.

## Lecture tolérante

Le code : `crates/review/src/insight/export/`.

- **Encodage** : UTF-8 avec ou sans BOM, UTF-16 avec BOM (« texte
  Unicode » d'un tableur), sinon Windows-1252 (un Excel français).
- **Séparateur** : virgule, point-virgule ou tabulation, celui que la
  première ligne porte le plus. Guillemets RFC 4180.
- **Ligne des libellés** : parmi les dix premières, celle qui en nomme le
  plus (un titre ou une période au-dessus ne gêne pas). La ligne **Total**
  de YouTube Studio est sautée.
- **Libellés** comparés repliés : minuscules, sans accent, sans ce qui est
  entre parenthèses, la ponctuation en espaces. « Average percentage viewed
  (%) » se lit « average percentage viewed ».
- **Nombres** : « 1 234 », « 1,234 », « 1.234,5 », « 12,5 % », « 8.4s ».
  Une seule virgule suivie de trois chiffres sépare des milliers ; sinon
  c'est la virgule décimale.
- **Durées** : « 0:45 », « 0:00:45 », « 45 », « 45 s ».
- **Dates** : « 2026-12-03 », « 2026-12-03T18:04:00Z », « 03/12/2026 »
  (jour et mois tentés dans les deux sens), « Dec 3, 2026 »,
  « 3 déc. 2026 », « mardi 3 décembre 2026 ».
- **Une colonne inconnue est ignorée**, et nommée à l'écran.
- **Pas de crate CSV** : séparateur et encodage resteraient à deviner, et
  la lecture tient en une centaine de lignes.

## Le rapprochement

Une ligne rejoint un post connu, du réseau de l'export s'il est reconnu :

1. **par lien** : le lien de l'export et celui du post, sans protocole,
   `www.`, paramètres de suivi ni barre finale (`?v=` gardé) ;
2. **par identifiant** : l'identifiant du réseau (« Content » de YouTube,
   « Video ID » de TikTok) trouvé entre deux séparateurs du lien du post ;
3. **par date et titre** : la date à 36 h près (un export date au jour,
   dans le fuseau du compte, qu'il ne dit pas), et un titre qui commence
   comme le texte du post (40 caractères au plus, 8 au moins, ponctuation
   et accents ignorés) ou que le texte contient.

Deux posts qui conviennent laissent la ligne sans post : le doute ne relie
pas.

Le réseau se reconnaît aux libellés que lui seul emploie (« Video publish
time », « Watched full video », « Permalink »…), sinon au domaine de ses
liens.

## Les colonnes attendues

**D'où viennent ces libellés.** Aucun vrai export n'a été relu pour
écrire ce code. Les libellés anglais de YouTube Studio (mode avancé,
« Table data.csv ») sont ceux de son interface, que les guides publics
reprennent ; ceux de TikTok Studio et de Meta Business Suite, et tous les
libellés français, sont **déduits de leurs interfaces et de leur
documentation d'aide, non vérifiés sur un fichier**. Chaque libellé
manquant s'ajoute en une ligne à `LABELS` de
`crates/review/src/insight/export/columns.rs`, avec un test.

### YouTube Studio (Analytics › mode avancé › Exporter › CSV)

| Signal | Anglais | Français |
|---|---|---|
| identifiant | Content | Contenu |
| titre | Video title | Titre de la vidéo |
| date | Video publish time | Heure de publication de la vidéo |
| durée moyenne vue | Average view duration | Durée moyenne de visionnage |
| pourcentage moyen vu | Average percentage viewed (%) | Pourcentage moyen de visionnage (%), Pourcentage moyen regardé (%) |
| a choisi de regarder (Shorts) | Stayed to watch (%), Viewed (%) | Ont choisi de regarder (%) |
| revisionnages | Average views per viewer | Nombre moyen de vues par spectateur |
| nouveaux abonnés | Subscribers | Abonnés |

YouTube n'exporte pas les sources de trafic par vidéo dans ce tableau
(elles forment un autre tableau, par source) : elles restent vides.

### TikTok (TikTok Studio › Analytics › contenu, téléchargement)

| Signal | Anglais | Français |
|---|---|---|
| identifiant | Video ID | ID de la vidéo |
| lien | Video link | Lien de la vidéo |
| titre | Video title, Title | Titre de la vidéo |
| date | Post time, Posted on, Date posted | Date de publication |
| durée moyenne vue | Average watch time | Durée moyenne de visionnage |
| vue en entier | Watched full video (%), Full video watch rate | Vidéo regardée en entier (%) |
| nouveaux abonnés | New followers | Nouveaux abonnés |
| sources de trafic | For You, Personal profile, Following, Search, Sound, Hashtag, Other (préfixe « Traffic source » toléré) | Pour toi, Profil personnel, Abonnements, Recherche, Son |

TikTok ne donne ni pourcentage moyen vu ni vues par spectateur.

### Instagram (Meta Business Suite › Insights › Contenu › Exporter)

| Signal | Anglais | Français |
|---|---|---|
| identifiant | Post ID | Identifiant de la publication |
| lien | Permalink | Lien permanent |
| titre | Description | Description |
| date | Publish time | Heure de publication |
| durée moyenne vue | Average watch time | Durée moyenne de visionnage, Temps de visionnage moyen |
| taux de saut (SV-460) | Skip rate, Reels skip rate | Taux de saut |
| nouveaux abonnés | Follows | Nouveaux abonnés |

Le taux de saut est la part des vues où le Reel a été passé dans ses
trois premières secondes (Meta, décembre 2025) ; il dit aussi qu'un export
vient d'Instagram.

### Rétention à 3 s, tous réseaux (SV-460)

Une colonne « 3 second retention », « Retention at 3 seconds » ou
« Rétention à 3 s » se lit quel que soit le réseau. Aucun export connu ne
la porte (`TikTok` la montre sur sa courbe par seconde, pas dans le CSV) :
ces libellés sont une porte ouverte, non vérifiée.

L'identifiant d'Instagram n'est pas dans le lien du post : un export
Instagram se relie par son lien permanent, ou par date et titre.

## La courbe de rétention seconde par seconde (SV-464)

Relevé du 25 décembre 2026, documentation officielle d'abord ; une source
tierce est dite telle.

| Réseau | Courbe à l'écran | Dans un fichier exporté | Par API |
|---|---|---|---|
| `YouTube` | oui, par seconde dans Studio depuis le 25 novembre 2026 ([aide Studio, 9314415](https://support.google.com/youtube/answer/9314415)) | **non** : l'export du mode avancé est un tableau par vidéo, sans la courbe | **oui**, l'API Analytics : dimension `elapsedVideoTimeRatio` (100 points, 0,01 à 1), métriques `audienceWatchRatio`, `relativeRetentionPerformance`, et depuis le 5 juin 2024 `startedWatching`, `stoppedWatching`, `totalSegmentImpressions` ; une vidéo par requête, filtre `video` ([channel_reports](https://developers.google.com/youtube/analytics/channel_reports), [metrics](https://developers.google.com/youtube/analytics/metrics), [dimensions](https://developers.google.com/youtube/analytics/dimensions), [revision_history](https://developers.google.com/youtube/analytics/revision_history), dernière entrée le 3 décembre 2026). L'API Reporting n'a plus la rétention depuis le 22 juin 2016 |
| `TikTok` | oui, par seconde dans TikTok Studio (sources tierces seulement) | **non vérifié, probablement non** : l'export CSV/XLSX de Studio (60 jours au plus) est un tableau par vidéo | la Display API n'a pas de rétention ([objet vidéo](https://developers.tiktok.com/doc/tiktok-api-v2-video-object), mis à jour le 26 novembre 2026). La Business API (`/v1.3/business/video/list/`, champ `video_view_retention`, une liste `{second, percentage}`, 61 points au plus) n'est connue que par des sources tierces (SDK bububa/tiktok-business, python-tiktok, Zernio, Windsor.ai) : la page officielle n'a pas pu être lue |
| Instagram | oui, pour les Reels (Social Media Today, 24 août 2025, source tierce) | **non** | **non** : la Graph API v27.0 n'a pas de courbe, seulement `reels_skip_rate`, `ig_reels_avg_watch_time`, `ig_reels_video_view_total_time` ([insights des médias](https://developers.facebook.com/docs/instagram-platform/reference/instagram-media/insights)) |
| Facebook | oui | non vérifié | **oui**, la Graph API v27.0 : `/{video-id}/video_insights`, `total_video_retention_graph`, 40 intervalles égaux (officiel) ; pour les Reels, `post_video_retention_graph`, dont le format des clés n'est pas officiel (Zernio, tiers : des secondes entières, 41 points au plus) |
| LinkedIn | non | non | **non** : la Video Analytics API (Microsoft Learn, mise à jour le 16 octobre 2025) donne `VIDEO_VIEW`, `VIEWER`, `TIME_WATCHED`, `TIME_WATCHED_FOR_VIDEO_VIEWS` ; l'aide (a590236) ne montre pas de courbe |
| X | quartiles seulement | l'export CSV de Media Studio porte « Organic playback 25 % / 50 % / 75 % / completes » (libellés lus dans des extraits de recherche, à confirmer) | quartiles seulement : `non_public_metrics.playback_0/25/50/75/100_count`, pour les posts de moins de 30 jours ([métriques](https://docs.x.com/x-api/fundamentals/metrics)) |

**Aucun réseau n'exporte la courbe par seconde dans un fichier depuis son
interface.** Svarog n'appelle pas ces API (une connexion de plus par
réseau, des droits que Buffer ne donne pas) : la courbe s'importe **post
par post**, dans la fiche du post ouvert de Diffusion › Analyse, bouton
**Importer la courbe…**, depuis un fichier que l'utilisateur écrit (en
recopiant l'écran du réseau) ou qu'un outil a tiré d'une API. Un fichier
de courbe ne dit pas de quel post il s'agit : il se relie au post ouvert.
Le code : `crates/review/src/insight/export/curve.rs`.

### Le format

Un CSV de deux colonnes, la lecture tolérante plus haut (encodage,
séparateur, virgule décimale) :

```csv
Seconde;Restants (%)
0;100
1;71,5
2;66
3;63,2
```

| Colonne | Libellés reconnus, repliés | Valeurs |
|---|---|---|
| temps, en secondes | seconde(s), second(s), temps, time, instant, moment, timestamp, position, video position, position dans la vidéo, elapsed time, temps écoulé | « 12 », « 12,5 », « 0:12 » |
| temps, en part de la durée | `elapsedVideoTimeRatio` (API `YouTube`), part de la durée ; ou un libellé de temps qui porte « % » | 0,01 à 1, ou 1 à 100 avec « % » ; la durée vient du projet relié, sinon de l'export du réseau |
| part restée | `audienceWatchRatio` (API `YouTube`), `percentage` (Business API `TikTok`), restants, restant, spectateurs restants, part restante, encore là, rétention, rétention d'audience, audience retention, absolute audience retention, pourcentage, remaining, viewers remaining, still watching | une fraction (0,715) ou un pourcentage (71,5) : au-delà de 1,5, c'est un pourcentage |

La courbe rendue a un point par seconde depuis 0, interpolée entre ceux du
fichier, rapportée au premier point. Elle se refuse, avec ce qu'il faut
faire, si le fichier est vide, si aucune ligne ne nomme les deux colonnes,
si le temps est en part de la durée sans durée connue, ou si elle couvre
moins de 5 secondes. Elle se garde dans `diffusion.json`, clé
`archive.curves`, par clé de post.

**Non vérifiés sur un vrai fichier** : tous ces libellés. Ceux des API
sont les noms de leurs champs (officiels pour `YouTube`, tiers pour
`TikTok`) ; un fichier tiré d'une API peut les renommer. Les libellés en
français et « absolute audience retention » sont déduits des écrans, pas
d'un fichier. La courbe Facebook (40 intervalles numérotés) ne se lit pas
telle quelle : il faut d'abord en faire des parts de la durée.

## Ce que l'analyse en fait

Chaque signal devient un **facteur** du moteur (SV-436, `moteur.md`),
comparé comme les autres : « Pourcentage moyen vu : 80 à 100 % — ×1,8,
14 posts contre 11 ».

| Facteur | Niveaux |
|---|---|
| Durée moyenne vue | moins de 5 s, 5 à 10, 10 à 20, 20 à 40, 40 s et plus |
| Pourcentage moyen vu | moins de 30 %, 30 à 50, 50 à 80, 80 à 100, 100 % et plus (boucle) |
| A choisi de regarder | moins de 60 %, 60 à 75, 75 à 90, 90 % et plus |
| Vue en entier | moins de 10 %, 10 à 25, 25 à 50, 50 % et plus |
| Revisionnages | moins de 1,1 vue par spectateur, 1,1 à 1,5, 1,5 et plus |
| Nouveaux abonnés | aucun, moins de 1 pour 1 000 vues, 1 à 5, 5 et plus |
| Source principale | la source qui a apporté le plus de vues |

Le pourcentage vu se lit aussi **à durée égale**, et la part restée
après l'accroche (« a choisi de regarder », 1 − taux de saut, rétention à
3 s) face à l'ordinaire du compte, croisée avec l'accroche et l'ouverture
du montage : `moteur.md` §12.

Ce sont des **résultats**, pas des choix : un constat les dit, aucune
suggestion n'en sort (« mise sur 80 % vus » ne se décide pas). Un réseau
qui n'en donne pas laisse ses posts sans ces facteurs, et l'écran le dit.

## À confirmer sur un vrai export

- les libellés exacts de chaque réseau, en français surtout ;
- le format des dates de TikTok et de Meta (fuseau, ordre jour/mois) ;
- si TikTok écrit ses parts en pourcentage (« 81,2 % ») ou en fraction
  (« 0.812 ») : une fraction serait lue telle quelle, cent fois trop
  petite ;
- les liens que Buffer rend pour chaque réseau (`externalLink`), qui
  décident du rapprochement par lien et par identifiant.
- si l'export de TikTok Studio porte la courbe par seconde, et si un
  fichier tiré de la Business API garde les noms `second` et
  `percentage` ;
- les libellés de l'export de X Media Studio.
