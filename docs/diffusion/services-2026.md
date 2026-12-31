# Ce que les services de programmation ouvrent à un particulier (décembre 2026)

Relevé le **26 décembre 2026** pour SV-496, dans la documentation officielle
de l'API de chaque service. La question posée : un créateur seul peut-il
obtenir une clé, à quel prix, et que permet l'API (comptes, publier,
programmer, état, supprimer, chiffres) ?

Chaque affirmation porte sa source. **[lu]** : la page officielle a été lue
ce jour-là. **[non vérifié]** : ce que l'on sait par ailleurs, ou une page
qui n'a pas pu être lue ; à revérifier avant d'écrire un connecteur.

Les services codés sont branchés sur le port de Diffusion
(`crates/review/src/connector/`, voir `connecteurs.md`) par
`Relay::with_networks`, leur clé au trousseau sous `connector:<id>`. Les
autres sont montrés dans Réglages › Comptes sous « Services sans
connecteur », avec leur raison
(`crates/review/src/tabs/analytics/apiless.rs`).

## Synthèse

| Service | Clé pour un particulier | Prix de l'API | Comptes | Publier | Programmer | État | Supprimer | Chiffres | Dans Svarog |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Zernio | oui, au tableau de bord | 2 comptes offerts, puis au compte | oui | oui | oui | oui | oui | posts et abonnés | **connecteur** `zernio` |
| Upload-Post | oui, au tableau de bord | 10 envois par mois offerts | oui, par profil | oui | oui | oui | oui (programmés) | posts et comptes | **connecteur** `uploadpost` |
| Ayrshare | oui, offre payante | dès 149 $ par mois | oui | oui | oui | oui | oui | posts et abonnés | **connecteur** `ayrshare` |
| Metricool | offres Advanced et Custom | offre haute | oui | oui | oui | [non vérifié] | [non vérifié] | oui | raison affichée |
| Publer | offres Business et Enterprise | offre haute | oui | oui | oui | oui (tâche) | [non vérifié] | [non vérifié] | raison affichée |
| Hootsuite | compte développeur approuvé | [non vérifié] | oui | sans TikTok ni YouTube | oui | [non vérifié] | [non vérifié] | [non vérifié] | raison affichée |
| Sprout Social | par un commercial | [non vérifié] | oui | brouillons seulement | non | non | non | oui | raison affichée |
| Later | aucune API publique trouvée | — | — | — | — | — | — | — | raison affichée |
| SocialBee | aucune API publique | — | — | — | — | — | — | — | raison affichée |

Bluesky est exclu par l'utilisateur : aucun connecteur.

## Zernio (ex-Late) — connecteur

- **Source** [lu] : <https://docs.zernio.com/llms.txt>, la spécification
  OpenAPI complète <https://zernio.com/openapi-v2.json>, la page des prix.
- **Clé** [lu] : `Authorization: Bearer <clé>`, créée sur
  <https://zernio.com/dashboard/api-keys>. Deux comptes reliés offerts
  (un crédit de 12 $), une carte avant le troisième ; ensuite 6 $ par
  compte du 3e au 10e, 3 $ du 11e au 100e, 1 $ au-delà. Les appels vers X
  sont refacturés au coût.
- **API** [lu] : base `https://api.zernio.com/v2`. `GET /accounts`
  (`excludeHidden`, `isEnabled`, `status`, `needsReconnection`,
  `followersCount`) ; `POST /posts` (`content`, `mediaItems` par URL,
  `platforms[{platform, accountId}]`, `scheduledFor` ou `publishNow`, en-tête
  `Idempotency-Key` obligatoire) ; `GET /posts` (état par réseau :
  `published`, `failed`, `processing`…) ; `DELETE /posts/{id}` ;
  `GET /metrics/posts` (vues, réactions, commentaires… par post) ;
  `GET /accounts/{id}` (abonnés). Story : `platformOptions.contentType:
  "story"` sur Instagram et Facebook. Contenu de synthèse sur YouTube :
  `platformOptions.containsSyntheticMedia`.
- **Erreurs** [lu] : 401 `invalid_credentials`, 402 `payment_required`, 429
  `rate_limited` avec `Retry-After` ; le corps porte `error.message`.
- **Note** [lu] : la v1 reste servie jusqu'au 7 mars 2027.

## Upload-Post — connecteur

- **Source** [lu] : <https://docs.upload-post.com/llm.txt> et ses pages
  (upload vidéo, photos, texte, utilisateurs, programmation, état,
  historique, chiffres, prix).
- **Clé** [lu] : `Authorization: Apikey <clé>`, générée dans le tableau de
  bord <https://app.upload-post.com>. Offre gratuite : 10 envois par mois ;
  offres Basic, Professional, Advanced, Business au-dessus. TikTok n'est pas
  ouvert à l'offre gratuite (403).
- **API** [lu] : base `https://api.upload-post.com`.
  `GET /api/uploadposts/users` (profils et leurs comptes par réseau, un
  objet quand le compte est relié, `reauth_required`) ;
  `POST /api/upload` (vidéo par URL publique), `/api/upload_photos`,
  `/api/upload_text`, avec `user`, `platform[]`, `title` (obligatoire pour
  YouTube), `scheduled_date` ISO à 365 jours au plus ; `media_type:
  "STORIES"` (Instagram), `facebook_media_type`, `is_ai_generated`.
  Réponses : 200 synchrone (`results` par réseau), 200 asynchrone
  (`request_id`), 202 programmé (`job_id`).
  `GET /api/uploadposts/schedule`, `DELETE /api/uploadposts/schedule/{job}` ;
  `GET /api/uploadposts/status` ; `GET /api/uploadposts/history` (fenêtre de
  deux mois au plus) ; `GET /api/uploadposts/post-analytics/{request_id}` ;
  `GET /api/analytics/{profil}` (abonnés, portée, vues…).
- **Erreurs** [lu] : 400 `message`, 401 « Invalid or expired token », 403
  offre insuffisante, 404 « User not found » ou « Job not found » (en
  `error`), 429 « This upload would exceed your monthly limit. ».
- **Noms de réseaux** [lu] : X y est `x`, Google Business `google_business`.

## Ayrshare — connecteur

- **Source** [lu] : <https://www.ayrshare.com/docs/apis/overview> et les
  pages post, user, history, delete, analytics (post, social), YouTube,
  Instagram, codes HTTP, prix.
- **Clé** [lu] : `Authorization: Bearer <clé>`, sur
  <https://app.ayrshare.com>. Pas d'offre gratuite : Premium 149 $ par mois,
  Launch 299 $ (essai de 28 jours, carte demandée), Business 599 $,
  Enterprise sur devis ; toutes ouvrent l'API. Les vidéos demandent une
  offre payante.
- **API** [lu] : base `https://api.ayrshare.com/api`. `GET /user`
  (`accounts` avec `linkedAccountId`, `displayNames` avec nom, identifiant
  et avatar) ; `POST /post` (`post`, `platforms`, `mediaUrls` en https,
  `isVideo`, `scheduleDate`, `linkedAccountIds` quand un réseau a plusieurs
  comptes, `youTubeOptions.title` obligatoire, `instagramOptions.stories`) ;
  `GET /history` (`lastDays`, `limit` ≤ 1000, `status`) ; `DELETE /post` ;
  `POST /analytics/post` et `POST /analytics/social` (abonnés, parfois en
  chaîne pour YouTube).
- **Limites** [lu] : 300 requêtes par 5 minutes et par profil (429, codes
  105, 106, 444), suspension après 1000 dépassements en 24 h ; 401 clé
  refusée ; 403 profil suspendu ; 400 avec `errors[].message` (156 réseau
  non relié, 114 identifiant inconnu, 221 historique vide). Google Business
  y est `gmb`.

## Metricool — sans connecteur

- **Source** [lu] : la page des offres, l'aide « Basic API », la
  spécification <https://app.metricool.com/api/swagger.json> (603 routes) et
  <https://app.metricool.com/resources/apidocs/index.html>.
- **Accès** [lu] : l'API n'est ouverte qu'aux offres **Advanced** et
  **Custom** ; Free et Starter en sont exclues. Le serveur MCP est ouvert à
  toutes les offres.
- **API** [lu] : jeton en `X-Mc-Auth`, plus `userId` et `blogId` en
  paramètres. `GET /admin/simpleProfiles` (profils),
  `POST /v2/scheduler/posts` (`publicationDate`, `text`, `providers`,
  `media` par URL, `autoPublish`).
- **Verdict** : la documentation suffirait à coder un connecteur ; il n'est
  pas fait dans ce lot, l'API étant réservée à l'offre haute. Réglages dit
  pourquoi. Un connecteur se ferait dans un ticket à lui.

## Publer — sans connecteur

- **Source** [lu] : <https://publer.com/docs> (version complète pour
  agents, avec la spécification OpenAPI).
- **Accès** [lu] : l'API est « réservée aux clients Business et
  Enterprise ».
- **API** [lu] : base `https://app.publer.com/api/v1`,
  `Authorization: Bearer-API <clé>` et en-tête `Publer-Workspace-Id`.
  `GET /users/me`, `/workspaces`, `/accounts` ; `POST /posts/schedule` rend
  une tâche à suivre ; `GET /posts`. 100 requêtes par 2 minutes, erreurs en
  `{"errors": […]}`.
- **Verdict** : codable de la même façon que Metricool, réservé à l'offre
  haute ; laissé à un ticket à lui.

## Hootsuite — sans connecteur

- **Source** [lu] : <https://developer.hootsuite.com/perch/overview/>.
- **Accès** [lu] : il faut un compte développeur, approuvé par Hootsuite
  (« you will be notified by email when your account has been approved »),
  et une app OAuth 2.
- **API** [lu] : l'API de publication ne prend en charge ni TikTok, ni
  YouTube, ni Bluesky.
- **Verdict** : une approbation qu'un outil personnel n'a pas de raison
  d'obtenir, et les deux réseaux vidéo absents.

## Sprout Social — sans connecteur

- **Source** [lu] : <https://api.sproutsocial.com/docs/>.
- **Accès** [lu] : « Your account needs to be on the appropriate plan which
  enables API access… contact your sales representative ».
- **API** [lu] : la publication « ne prend en charge que les posts en
  brouillon » ; 60 requêtes par minute, 250 000 par mois. Les chiffres
  sont lus.
- **Verdict** : passer par un commercial, et ne publier que des brouillons.

## Later — sans connecteur

- **Source** [lu] : `later.com/api` et `later.com/developers` rendent 404 ;
  la recherche du centre d'aide ne trouve aucune API publique.
- [non vérifié] : des sites tiers parlent d'une API réservée à des
  partenaires.
- **Verdict** : aucune API publique documentée.

## SocialBee — sans connecteur

- **Source** [non vérifié] : la page d'aide officielle « Do you have a
  public API » (help.socialbee.com, article 29979123668375) a été refusée
  à la lecture (403) ; son extrait dans la recherche dit « At the moment,
  no, we don't ». Seuls des connecteurs Zapier et Make existent.
- **Verdict** : aucune API publique ; à relire si la page s'ouvre.

## Ce qui reste à faire

- Metricool et Publer : un connecteur chacun, dans un ticket à lui, si
  l'on accepte qu'il ne serve qu'aux offres hautes.
- Relire SocialBee et Later dans six mois.
