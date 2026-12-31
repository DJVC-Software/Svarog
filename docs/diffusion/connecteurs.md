# Écrire un connecteur de publication

Diffusion (comptes, Publier, File d'attente, Vue d'ensemble, Analyse) ne parle
à aucun service directement. Elle parle à un port, `Connector`, que Buffer
implémente le premier (SV-495). Un nouveau service (SV-496), un réseau ouvert
(SV-497) ou une extension (SV-498) s'y branche sans toucher Diffusion ni
l'analyse.

Tout est dans `crates/review/src/connector/` :

| Fichier | Ce qu'il tient |
| --- | --- |
| `port.rs` | le trait `Connector`, `Roster`, `Draft`, `Audience`, `Call` |
| `card.rs` | la fiche : `Card`, `Capability` |
| `error.rs` | `ConnectorError` et ses `Fault` |
| `registry.rs` | les connecteurs branchés (`Connectors`) |
| `keychain.rs` | les clés de chaque connecteur (`Keychain`) |
| `vault.rs` | les clés au trousseau, et la migration de `buffer.json` |
| `sweep.rs` | la relève des chiffres et la lecture du bureau, sur tous |
| `merge.rs` | un compte vu par deux connecteurs n'apparaît qu'une fois |
| `tests/proof.rs` | le connecteur d'épreuve, un faux service en mémoire |

L'exemple complet est Buffer : `crates/review/src/buffer/connector.rs`. Les
réseaux ouverts (SV-497) en donnent deux autres, en direct sur leur API :
Mastodon (`crates/review/src/mastodon/`, un jeton d'instance) et YouTube
(`crates/review/src/youtube/`, un consentement OAuth). Ce que les réseaux
fermés permettent à un particulier : [reseaux-2026.md](reseaux-2026.md).
Les services de programmation (SV-496) en donnent trois de plus, par une
clé d'API : Zernio (`zernio/`), Upload-Post (`uploadpost/`) et Ayrshare
(`ayrshare/`) ; ce que chacun des services relevés ouvre à un particulier :
[services-2026.md](services-2026.md).

## 1. Le port

```rust
pub(crate) trait Connector: Send + Sync + 'static {
    fn card(&self) -> Card;
    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster>;
    fn harvest<'a>(&'a self, key, roster: &'a Roster, since: i64) -> Call<'a, Vec<Post>>;
    fn queue<'a>(&'a self, key, roster: &'a Roster) -> Call<'a, Vec<Queued>>;
    fn publish<'a>(&'a self, key, draft: Draft<'a>) -> Call<'a, String>;
    fn delete<'a>(&'a self, key, id: &'a str) -> Call<'a, ()>;
    fn audience<'a>(&'a self, key, account: &'a Account) -> Call<'a, Audience>;
    fn authorize<'a>(&'a self, client: &'a SecretString, open: Opener) -> Call<'a, SecretString>;
}
```

Seuls `card` et `roster` sont exigés. Les autres méthodes ont une
implémentation par défaut qui rend `Fault::Unsupported` : n'écris que ce que
le service sait faire.

| Méthode | Ce que Diffusion en attend |
| --- | --- |
| `card` | la fiche, lue **une fois** au branchement : ne fais aucun appel réseau |
| `roster` | les comptes que la clé relie : `id`, `name`, `network`, `handle`, `avatar`, `disconnected` ; `owner` nomme le compte du service (une adresse) |
| `harvest` | les posts publiés depuis `since` (secondes Unix), avec leur `Harvest` (vues, réactions, commentaires, partages, enregistrements) et leur `Sheet` (identifiant, texte, lien, nature) |
| `queue` | les derniers posts, quel que soit leur sort : `status` vaut `scheduled`, `sending`, `sent`, `error` ou `needs_approval` |
| `publish` | publie `draft` tout de suite (`draft.request.when` absent) ou à l'heure dite ; rend l'identifiant du post, vide si le service n'en dit pas |
| `delete` | supprime un post pas encore parti |
| `audience` | les abonnés d'un compte |
| `authorize` | la clé qu'un consentement dans le navigateur donne (SV-497) : `client` est ce que l'utilisateur a collé, `open` ouvre la page de consentement ; appelée seulement si la fiche dit `consent` |

Ce que tu n'as pas à faire, Diffusion le fait :

- **poser `connector`, `key` et `pack`** sur chaque compte, et `connector` et
  `key` sur chaque post de la file : laisse-les vides ;
- **ranger les clés** : tu reçois une clé à la fois, jamais leur liste ;
- **déposer les fichiers** : le `Draft` porte déjà leurs liens publics sur le
  site Svarog (`assets`, dans l'ordre), et le choix JPEG ou recadré pour
  Instagram est fait ;
- **refuser d'avance** ce que ta fiche ne déclare pas : une méthode dont la
  capacité manque n'est jamais appelée.

`Roster::scopes` est à toi : Diffusion te le rend tel quel dans `harvest` et
`queue`. Buffer y met ses organisations, pour ne pas redemander le compte à
chaque lecture.

Les identifiants de compte sont ceux de ton service, que tes posts reprennent
(`Post::account`, `Queued::channel`). S'ils peuvent croiser ceux d'un autre
service, préfixe-les de ton identifiant (`bluesky:did:plc:…`). **Ne change
jamais ceux de Buffer** : le cache et l'histoire des posts en dépendent.

## 2. Les capacités

`Card::can` liste ce que le connecteur sait faire, `Card::why` dit pourquoi il
ne sait pas faire le reste :

| `Capability` | Méthode |
| --- | --- |
| `Accounts` | `roster` |
| `Publish` | `publish` sans créneau |
| `Schedule` | `publish` avec créneau |
| `Status` | `queue` |
| `Delete` | `delete` |
| `PostFigures` | `harvest` |
| `AccountFigures` | `audience` |

Une capacité absente est **grisée dans la fenêtre avec sa raison**, jamais
simulée : Réglages › Comptes la barre et dit la raison, la File d'attente
grise Supprimer, Publier refuse un compte dont le connecteur ne sait pas
programmer. Écris la raison comme une phrase qui se lit seule, au
tutoiement si elle s'adresse à l'utilisateur : « l'API de Buffer ne rend pas
les abonnés d'un compte ». Sans raison, la fenêtre dit « X ne le déclare
pas ».

Le nombre de capacités départage deux connecteurs qui voient le même compte
(même réseau, même `handle`, ou même `name` sans `handle`, en minuscules et
sans `@`) : celui qui en a le plus le garde, le premier branché à égalité.
Les posts de l'autre sont les mêmes posts : ils ne comptent pas deux fois ;
ceux de sa file se rangent sous le compte gardé. Remplis `handle` avec
l'identifiant du compte sur le réseau, sinon la fusion se fait sur le nom.

La fiche porte aussi :

- `id`, en minuscules et pour toujours : il nomme l'entrée du trousseau
  (`connector:<id>`) et range les comptes ;
- `name`, le nom d'usage, qui entre dans les messages d'erreur ;
- `glyph`, une lettre et sa teinte : le logo de service est un glyphe simple,
  jamais la marque copiée (`docs/design/README.md`). Les logos des réseaux,
  eux, viennent de `tabs/network/` ;
- `key_page`, la page où l'utilisateur crée sa clé, que Réglages lie.

Et, depuis SV-497, quatre champs qu'un service comme Buffer laisse à leur
valeur par défaut (`..Card::default()`) :

| Champ | Ce qu'il change |
| --- | --- |
| `network` | le réseau que le connecteur publie seul (`mastodon`, `youtube`) : Réglages montre son logo de `tabs/network/` à la place du glyphe |
| `key_hint` | ce que le champ de la clé dit tant qu'il est vide : la forme de la clé (`jeton@instance`) ; vide, « Clé d'API » et le nom |
| `reads_files` | le connecteur envoie lui-même les fichiers du poste (`draft.request.files`) : Publier ne les dépose pas sur le site Svarog pour lui, et `draft.assets` est vide si aucun autre compte choisi n'en a besoin |
| `consent` | la clé s'obtient par `authorize` : Connexions montre « Me connecter à … » au lieu d'« Ajouter la clé », et garde au trousseau la clé rendue |

## 3. Les erreurs

Rends un `ConnectorError::new(name, fault)`, ou convertis l'erreur de ton
adaptateur par `From` comme `buffer/connector.rs`. Le `Fault` est ce que la
fenêtre lit pour l'état du connecteur :

| `Fault` | Quand | État dans Réglages |
| --- | --- | --- |
| `KeyRefused` | HTTP 401, jeton révoqué ou expiré | Clé refusée |
| `Throttled` | HTTP 429, quota atteint | Quota atteint |
| `Unreachable(raison)` | réseau, DNS, délai | Injoignable |
| `Unsupported(capacité)` | rendu par le port par défaut | — |
| `Down(code)` | HTTP 5xx | En échec |
| `Status(code)` | un autre statut d'échec | En échec |
| `Unreadable(raison)` | réponse trop longue ou mal formée | En échec |
| `Refused(raison)` | le service refuse et dit pourquoi | En échec |

**Aucune erreur ne porte la clé**, ni l'URL d'une requête qui la
contiendrait (`reqwest::Error::without_url`). Une clé qui échoue n'empêche
pas les autres : son message rejoint ce qu'elles ont rendu.

## 4. Les clés

Elles vont au trousseau du système, jamais dans un fichier ni un journal :
Diffusion › Connexions a une carte par connecteur où elles se collent, et
chaque changement part au trousseau (`vault.rs`, sur le port `Keyring` de
SV-471). Tu ne les vois qu'en `SecretString`, que `Debug` masque ; n'expose
la clé que dans l'en-tête de la requête. Quand le réseau offre un jeton ou un
OAuth, ne demande jamais le mot de passe du compte (SV-497).

Une clé est une ligne sans blanc (`BufferKeys::add`). Un jeton qui demande
plusieurs champs (instance Mastodon et jeton, identifiant et mot de passe
d'application Bluesky) s'y écrit en une ligne que ton connecteur relit.

## 5. Le cache

Diffusion garde la dernière relève, le dernier bureau et l'histoire des posts
dans le cache (SV-416), sous l'empreinte des clés : tu n'as rien à faire.
Deux règles le protègent :

- **un champ nouveau d'`Account`, de `Post` ou de `Queued` prend
  `#[serde(default)]`** : un cache d'avant lui doit se relire ;
- les clés de Buffer entrent dans l'empreinte comme avant SV-495, celles des
  autres sous leur identifiant : ajouter un connecteur ne fait pas perdre le
  cache de Buffer.

Buffer ne rafraîchit ses chiffres qu'une fois par jour, et chaque requête
entame un quota : la relève ne part qu'à la visite, puis au bouton
Actualiser. Ne relève pas plus souvent que la fenêtre ne le demande.

## 6. Brancher

Le connecteur est construit avec son adaptateur réseau et branché au
`Relay`. Les réseaux ouverts le sont par `Relay::with_networks(web)`, que le
binaire appelle avec le client `Web` ; ajoute le tien à côté de Mastodon,
YouTube et des services. `Relay::plug` reste réservé aux épreuves.

L'adaptateur https des réseaux ouverts est `crates/review/src/web/` : le
client de Buffer (`buffer/https.rs::client` : `ring`, les racines du poste,
sans redirection, une réponse bornée), qui rend le statut, l'en-tête
`Location` et le corps de chaque réponse. Le jugement du statut revient à
chaque réseau (`mastodon/api.rs`, `youtube/api.rs`) : un quota ne se dit pas
de la même façon partout. Une API REST en JSON derrière une clé d'en-tête
passe par `web/rest.rs` : `Rest` envoie une `Ask` (méthode, chemin,
paramètres, corps JSON) avec la clé dans l'en-tête de son `Scheme`, et
`judge` rend 401 en clé refusée, 429 en quota, 5xx en panne, et le reste
avec la raison que le service donne (`zernio/api.rs`, `uploadpost/api.rs`,
`ayrshare/api.rs`). `web::plain` n'admet le clair que vers le poste
lui-même : un jeton ne traverse jamais le réseau en clair.

Une clé qui demande plusieurs champs s'écrit en une ligne que le connecteur
relit : `jeton@instance` pour Mastodon (`mastodon/key.rs`),
`client:secret:jeton` pour YouTube (`youtube/key.rs`), où le jeton de
rafraîchissement suit l'identifiant client que l'utilisateur a collé.

Un connecteur venu d'une extension (SV-498) se branche par
`Relay::with_outlets` : ses méthodes sont des outils MCP de l'extension,
sa fiche vient du manifeste. Voir
[`docs/extensions/connecteur.md`](../extensions/connecteur.md).

## 7. Les tests

Aucun appel réseau réel, aucune vraie clé :

- **l'adaptateur** se teste sur un faux serveur qui rejoue les réponses
  documentées du service, datées (le faux GraphQL de Buffer est
  `buffer/tests.rs::Fake`) ; pour un réseau en HTTP, `web/fake.rs` écoute
  sur le poste, rejoue par route les réponses qu'on lui donne (la dernière
  ajoutée l'emporte) et retient chaque requête : au minimum le succès, la
  clé refusée, le quota et le média trop gros (`mastodon/tests/`,
  `youtube/tests/`, et pour les services le refus d'offre :
  `zernio/tests/`, `uploadpost/tests/`, `ayrshare/tests/`) ;
- **le connecteur** se teste par le port : `connector::survey`,
  `connector::desk` et `publish::send` sur `Connectors` où il est seul
  branché, ou à côté de Buffer pour la fusion des comptes ;
- **la fenêtre** se teste dans le harnais `egui_kittest`
  (`tabs/tests/connectors.rs`), le trousseau en mémoire
  (`provider/tests/keyring.rs`).

Le connecteur d'épreuve (`connector/tests/proof.rs`) sert de modèle et de
banc : un monde en mémoire (comptes, posts, file, abonnés), des clés qui
disent ce qu'elles répondent (`refusee`, `quota`, `coupee`), des capacités
qu'on lui retire (`lacks`), et la liste des appels reçus (`calls`). Un test
par comportement, nommé par lui ; au minimum : les comptes et leurs posts, une
clé refusée qui laisse les autres, un quota, ce que la fiche ne déclare pas
qui n'est jamais demandé, et la publication avec sa clé.
