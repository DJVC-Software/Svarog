# Relier ta chaîne YouTube à Svarog, pas à pas

Svarog publie sur YouTube par l'API de données v3, **avec un client OAuth
que tu crées toi-même** dans ta console Google Cloud : aucun intermédiaire,
aucun mot de passe. Ce que tu accordes, tu peux le retirer à tout moment sur
<https://myaccount.google.com/permissions>.

Guide écrit le 25/12/2026, d'après
<https://developers.google.com/identity/protocols/oauth2/native-app> et
<https://developers.google.com/youtube/v3/docs/videos/insert>. Les menus de
la console changent de nom de temps en temps : cherche le mot entre
guillemets si tu ne le trouves pas tel quel.

## 1. Un projet Google Cloud

1. Ouvre <https://console.cloud.google.com/> avec le compte Google de ta
   chaîne.
2. En haut, ouvre le sélecteur de projet, puis « Nouveau projet ». Nomme-le
   comme tu veux (« Svarog »), crée-le, puis choisis-le.

## 2. L'API YouTube

1. Menu « API et services » › « Bibliothèque ».
2. Cherche « YouTube Data API v3 », ouvre-la, clique « Activer ».

## 3. L'écran de consentement

1. « API et services » › « Écran de consentement OAuth » (ou « Google Auth
   Platform » › « Branding »).
2. Type d'utilisateur : **Externe**. Donne un nom d'application et ton
   adresse.
3. Accès aux données (« Scopes ») : ajoute
   `https://www.googleapis.com/auth/youtube`. C'est ce que Svarog demande :
   envoyer, programmer et supprimer tes vidéos, lire leurs chiffres.
4. Audience : ajoute ton adresse dans les **utilisateurs test**.

Une application en mode « Test » donne des jetons qui expirent au bout de
sept jours : Svarog dira alors « Clé refusée » et il faudra te reconnecter.
Pour l'éviter, passe l'application « En production » (« Publier
l'application ») : Google n'exige pas de validation tant que tu en es le seul
utilisateur, mais affichera « Google n'a pas validé cette application » au
consentement. *Cette règle des sept jours n'est pas dans les pages lues
pour ce guide : vérifie-la dans l'aide de la console.*

## 4. L'identifiant client

1. « API et services » › « Identifiants » › « Créer des identifiants » ›
   « ID client OAuth ».
2. Type d'application : **Application de bureau**. Nomme-le « Svarog ».
3. Google montre l'**ID client** (`…apps.googleusercontent.com`) et le
   **code secret** (`GOCSPX-…`). Pour une application de bureau, Google ne
   tient pas ce secret pour confidentiel, mais Svarog le range au trousseau
   avec le reste.

Aucune adresse de redirection à déclarer : une application de bureau accepte
`http://127.0.0.1:<port>`, où Svarog écoute le temps du consentement.

## 5. Dans Svarog

1. Diffusion › Connexions, carte **Comptes YouTube**.
2. Colle `ID client:code secret` (les deux, séparés par « : ») dans le
   champ, puis **Me connecter à YouTube**.
3. Ton navigateur s'ouvre sur la page de Google. Choisis le compte de ta
   chaîne ; si Google prévient que l'application n'est pas validée, c'est la
   tienne : « Paramètres avancés » › « Accéder à Svarog ». Accepte.
4. L'onglet dit « C'est fait » : reviens à Svarog. La chaîne apparaît dans
   Réglages › Comptes avec l'état « Relié ».

Le consentement attend cinq minutes ; au-delà, recommence. Ce qui va au
trousseau du système (entrée `connector:youtube`) : l'ID client, le secret
et le **jeton de rafraîchissement**. Rien n'est écrit dans un fichier ni un
journal.

## Ce que Svarog fait avec

| Geste | Appel | Quota |
| --- | --- | --- |
| Lire la chaîne et ses abonnés | `channels.list` | 1 unité |
| Lire les dernières vidéos et leurs chiffres | `playlistItems.list`, `videos.list` | 1 unité chacun |
| Envoyer une vidéo ou un Short | `videos.insert`, envoi résumable | réserve des envois, 100 par jour par défaut |
| Poser la miniature | `thumbnails.set` | 50 unités |
| Supprimer | `videos.delete` | 50 unités |

- **Titre et description** : la première ligne de la légende est le titre
  (100 caractères au plus ; le nom du fichier si elle est vide), le reste
  la description. Un Reel part en Short : Svarog ajoute `#Shorts` à la
  description s'il n'y est pas.
- **Miniature** : si l'export a une couverture (`<nom>.cover.png`, SV-488) à
  côté de lui, elle devient la miniature. YouTube ne pose une miniature
  personnalisée que sur une chaîne vérifiée par téléphone : sinon la vidéo
  part quand même, sans elle.
- **Programmer** : la vidéo part privée avec son heure de mise en ligne
  (`status.publishAt`), et YouTube la rend publique à l'heure dite.
- **Déclaration d'IA** : la case de Publier remplit
  `status.containsSyntheticMedia`.

Le quota quotidien de ton projet se lit dans « API et services » ›
« Quotas ». Atteint, Svarog dit « Quota atteint » et attend le lendemain.
