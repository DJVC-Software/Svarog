# Ce que les réseaux fermés ouvrent à un particulier (décembre 2026)

Relevé le **25 décembre 2026** pour SV-497, dans la documentation officielle
des développeurs de chaque réseau. La question posée : un créateur seul, sans
société, peut-il brancher **son propre client OAuth** sur l'API officielle
pour publier ses vidéos depuis Svarog, installé sur son poste ?

Chaque affirmation porte sa source. **[lu]** : la page officielle a été lue
ce jour-là. **[non vérifié]** : ce que l'on sait par ailleurs, ou une page
qui n'a pas pu être lue ; à revérifier avant d'écrire un connecteur.

Ces réseaux n'ont **pas de connecteur direct** dans Svarog : Réglages ›
Comptes les montre sous « Passent par un service », avec la raison
(`crates/review/src/tabs/analytics/closed.rs`). On les relie par Buffer.

## Synthèse

| Réseau | Publier soi-même | Ce qui bloque | Programmer | Chiffres |
| --- | --- | --- | --- | --- |
| TikTok | partiellement | sans audit, privé seulement ; l'audit écarte un outil pour ses propres comptes | non documenté | liste des vidéos |
| Instagram | oui, compte pro | app Meta à soi, média sur une adresse publique | non (à l'app de le faire) | oui |
| Facebook | oui, une Page | app Meta à soi ; un profil n'est pas une Page | **oui**, natif | [non vérifié] |
| Threads | oui, testeur de son app | média sur une adresse publique | non | oui |
| LinkedIn | partiellement | relire ses posts et leurs chiffres demande une approbation | non | restreints |
| X | oui, payant | chaque post est facturé à l'usage | non | payants |
| Pinterest | partiellement | deux revues, dont une vidéo de démonstration | non mentionné | oui |

**Ce qui pourrait devenir un connecteur**, chacun dans un ticket à lui :
Facebook (Pages, avec la programmation native), Threads et Instagram (si le
média passe par le site Svarog, qui sert déjà des liens publics à Buffer),
et X pour qui accepte de payer. TikTok, LinkedIn et Pinterest ne publient
pas pour un particulier sans une revue qu'un outil personnel n'obtient pas,
ou sans perdre les chiffres.

## TikTok

- **API** : Content Posting API. Vidéo par
  `POST /v2/post/publish/video/init/` (envoi du fichier ou `PULL_FROM_URL`),
  photos par `POST /v2/post/publish/content/init/` (`PULL_FROM_URL`, 35 au
  plus) ; `creator_info/query` avant chaque post, `status/fetch` pour le
  suivi ; ou un brouillon que l'utilisateur termine dans l'app. Pas de texte
  seul. **[lu]** <https://developers.tiktok.com/doc/content-posting-api-get-started>
- **Sans audit** : posts en `SELF_ONLY`, 5 utilisateurs au plus par 24 h, le
  compte en privé ; pour tous, environ 15 posts par jour et par créateur.
  **[lu]** <https://developers.tiktok.com/doc/content-sharing-guidelines>
- **L'audit** classe comme non acceptable « A utility tool to help upload
  contents to the account(s) you or your team manages » et demande un
  client pour « a wide audience, not limited to internal groups/private
  use ». **[lu]**, même page.
- **Programmation** : non documentée. **Chiffres** : `video.list`
  **[lu]** <https://developers.tiktok.com/doc/tiktok-api-v2-video-list> ;
  les champs de compteurs **[non vérifié]**.
- **Verdict** : passe par un service. Un client personnel ne publie qu'en
  privé, et l'audit refuse justement l'outil « pour ses propres comptes ».

## Instagram

- **API** : Instagram Platform, Content Publishing : un conteneur par
  `/<IG_ID>/media`, publié par `/<IG_ID>/media_publish`. Images (JPEG
  seulement), vidéos, Reels, carrousels de 20, Stories. Le média doit être
  sur un serveur public au moment de la publication, sauf l'envoi résumable
  `rupload` en Facebook Login. 100 posts par 24 h glissantes (la page dit
  aussi 50 ailleurs : `content_publishing_limit` fait foi). **[lu]**
  <https://developers.facebook.com/docs/instagram-platform/content-publishing>
- **Accès** : compte professionnel (Business ou Creator) ; avec Instagram
  Login, pas de Page Facebook. « Standard Access is all your app needs »
  pour son propre compte ; App Review et vérification d'entreprise ne
  servent qu'à l'Advanced Access (les comptes des autres). **[lu]**
  <https://developers.facebook.com/docs/instagram-platform/overview>
- **Programmation** : non, à l'app de la tenir. **Chiffres** : oui
  (insights). **[lu]**
- **Verdict** : faisable pour son propre compte pro, avec une app Meta à
  soi. Passe par un service tant que Svarog n'a pas de connecteur Meta.

## Facebook (Pages)

- **API** : Graph API. Vidéo par `POST /<PAGE_ID>/videos` après un envoi
  résumable (`/<APP_ID>/uploads`) **[lu]**
  <https://developers.facebook.com/docs/video-api/guides/publishing> ;
  Reels par `POST /<PAGE_ID>/video_reels` en trois temps, 9:16, 3 à 90 s,
  30 par 24 h **[lu]**
  <https://developers.facebook.com/docs/video-api/guides/reels-publishing>.
  Texte et image (`/feed`, `/photos`) **[non vérifié]**.
- **Permissions** : `pages_show_list`, `pages_read_engagement`,
  `pages_manage_posts`, un jeton de Page d'une personne qui a la tâche
  `CREATE_CONTENT`. **[lu]** Que l'accès Standard suffise pour sa propre
  Page, comme pour Instagram : **[non vérifié]**.
- **Programmation** : **oui, native** : `video_state=SCHEDULED` et
  `scheduled_publish_time`, de 10 minutes à 29 jours (Reels). **[lu]**
- **Chiffres** : insights de Page et de post **[non vérifié]**.
- **Verdict** : faisable pour une Page dont on est administrateur ; un profil
  personnel n'est pas couvert. Passe par un service pour l'instant.

## Threads

- **API** : Threads API. Un conteneur par `POST /{threads-user-id}/threads`
  (`TEXT`, `IMAGE`, `VIDEO`, par adresse publique), publié par
  `POST /{id}/threads_publish` une trentaine de secondes après ; carrousels
  de 2 à 20 ; 250 posts par 24 h. **[lu]**
  <https://developers.facebook.com/docs/threads/posts>
- **Accès** : `threads_basic` et `threads_content_publish` ; sans advanced
  access, l'app « can only post on behalf of Threads testers on your app » :
  il suffit de s'ajouter testeur de sa propre app. **[lu]**
- **Programmation** : non. **Chiffres** : oui, par
  `threads_manage_insights` (vues, j'aime, réponses, partages ; abonnés).
  **[lu]** <https://developers.facebook.com/docs/threads/insights>
- **Verdict** : faisable en testeur de sa propre app, le média sur une
  adresse publique. Passe par un service pour l'instant.

## LinkedIn

- **Share on LinkedIn** : produit en libre-service, `w_member_social`,
  publie sur son profil (`POST /v2/ugcPosts`, envoi par
  `/v2/assets?action=registerUpload`) ; texte, lien, image, vidéo ; 150
  requêtes par membre et par jour. Page datée de 2023. **[lu]**
  <https://learn.microsoft.com/en-us/linkedin/consumer/integrations/self-serve/share-on-linkedin>
- **Posts API** : `POST /rest/posts` remplace `ugcPosts`, en-tête
  `Linkedin-Version` obligatoire ; `r_member_social`, qui relit ses propres
  posts, est « restricted… approved users only ». **[lu]**
  <https://learn.microsoft.com/en-us/linkedin/marketing/community-management/shares/posts-api>
  Que la Community Management API demande une entité légale :
  **[non vérifié]**.
- **Programmation** : non, la création n'accepte que `PUBLISHED`. **[lu]**
- **Verdict** : publier sur son profil est possible, mais sans relire ses
  posts ni leurs chiffres : passe par un service.

## X

- **API** : v2. `POST /2/tweets` (100 par 15 minutes et par utilisateur,
  10 000 par 24 h et par app) ; médias par `/2/media/upload` (`initialize`,
  `append`, `finalize`). **[lu]** <https://docs.x.com/x-api/fundamentals/rate-limits>
- **Accès** : paiement à l'usage, crédits prépayés sur console.x.com, sans
  revue. **[lu]** <https://docs.x.com/x-api/getting-started/about-x-api>.
  0,015 $ par post créé, 0,20 $ par post qui contient une adresse, 0,001 $
  par lecture de ses propres données ; 20 $ offerts à la première carte.
  **[lu]** <https://docs.x.com/x-api/getting-started/pricing> Les anciens
  paliers Free, Basic et Pro n'apparaissent plus dans la documentation lue.
- **Programmation** : absente **[non vérifié]**. **Chiffres** : lisibles,
  chaque lecture payée. **[lu, partiel]**
- **Verdict** : techniquement ouvert, mais chaque post est facturé : passe
  par un service tant qu'un ticket ne décide pas d'un connecteur payant.

## Pinterest

- **API** : v5, `POST /v5/pins`, vidéo par `/v5/media` **[non vérifié]** :
  <https://developers.pinterest.com/docs/api/v5/pins-create/> n'a pas pu
  être lue (contenu tronqué).
- **Accès** : un compte professionnel administre l'app ; Pinterest examine la
  demande d'accès Trial. **[lu]**
  <https://developers.pinterest.com/docs/getting-started/connect-app/>
  En Trial, les épingles créées sont « only visible to their creator as
  Sandbox entities », 1 000 requêtes par jour ; le Standard demande une
  vidéo de démonstration du parcours OAuth, même pour un seul utilisateur.
  **[lu]** <https://developers.pinterest.com/docs/key-concepts/access-tiers/>
  (<https://developers.pinterest.com/docs/getting-started/set-up-app/>
  rendait 404.)
- **Programmation** : non mentionnée. **Chiffres** : oui en Trial. **[lu]**
- **Verdict** : rien n'est public avant deux revues : passe par un service.

## Les réseaux ouverts, pour mémoire

Mastodon et YouTube ont leur connecteur direct (SV-497) : un jeton d'instance
pour Mastodon, un client OAuth que l'on crée soi-même pour YouTube
([youtube.md](youtube.md)). Bluesky a été retiré du ticket à la demande de
l'utilisateur, le 25/12/2026.
