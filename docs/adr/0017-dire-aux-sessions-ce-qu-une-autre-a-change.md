# ADR 0017 — Dire aux sessions ce qu'une autre a changé du projet
statut: accepté
date: 2026-10-04
remplace: —
ticket: SV-276

## Contexte

L'ADR 0016 donne un seul projet à toutes les sessions du serveur HTTP :
l'agent et la fenêtre de montage en sont deux. La fenêtre n'apprend ce que
l'agent a écrit qu'en relisant, et sous un agent qui écrit sans pause, ses
relectures par pages de `timeline_inspect` n'aboutissent pas (Écarts de
SV-240). Le serveur doit dire aux autres sessions qu'elles ont à relire ;
la ressource du projet (SV-156, `crates/mcp/src/resources.rs`) leur donne
de quoi relire d'un seul tenant.

La spécification du transport HTTP streamable (2025-06-18, § Transports,
« Listening for Messages from the Server ») : un client PEUT ouvrir un flux
SSE par `GET`, où le serveur lui envoie ce qui ne répond à aucune de ses
requêtes ; le serveur DOIT répondre `text/event-stream` ou `405` ; il NE
DOIT PAS diffuser un même message sur plusieurs flux.

Ce que `rmcp` 3.3.0 fait, lu dans sa source :

- `legacy_session_mode` vaut `true` par défaut
  (`transport/streamable_http_server/tower.rs:187`). Il ne vaut que pour
  les requêtes des protocoles antérieurs au 2026-07-28, qui ont une
  session ; une requête du 2026-07-28 est servie sans session.
- Un `GET` n'est servi qu'en mode hérité, ou avec un magasin d'événements ;
  sinon `405`, `Allow: POST` (`tower.rs:1495-1503`). Pour une requête du
  2026-07-28, le magasin ne sert qu'à reprendre un flux par
  `Last-Event-ID`, jamais à ouvrir un canal (`tower.rs:1543-1567`).
- Le magasin (`EventStore`, `session/store.rs:28`) n'a que deux méthodes
  asynchrones, `store_event` et `replay_events_after`, des identifiants
  uniques pour tout le serveur, et aucun crochet de fin de flux. Posé,
  chaque événement de chaque flux passe par un `store_event` attendu
  (`session/local.rs:299-314`). `rmcp` n'en livre aucune implémentation.
- Sans magasin, chaque flux garde ses 16 derniers événements en mémoire
  (`SessionConfig::DEFAULT_CHANNEL_CAPACITY`) pour une reprise par
  `Last-Event-ID`. Un événement envoyé à un flux fermé est perdu sans
  erreur (`local.rs:316-327`).
- `resources/subscribe` n'est servi qu'aux requêtes héritées,
  `subscriptions/listen` qu'aux autres (`handler/server.rs:147-199`), et
  `subscribe` est déprécié : « resources/subscribe is legacy-only;
  implement accepted_subscription_filter and listen for protocol version
  2026-07-28 ».
- `rmcp` ne tient aucun registre des pairs des autres sessions.
- Le délai d'inactivité d'une session, 300 s, repart à chaque événement
  qui passe par sa tâche, une notification comprise (`local.rs:1107-1127`).
- Le client de `rmcp`, que la fenêtre emploie (`serve_client`), négocie
  par `initialize`, en 2025-11-25 (`ProtocolVersion::LATEST`).

Ce que le serveur porte : les outils d'écriture sont synchrones et tiennent
le `Mutex` de `std` du projet le temps de leur appel (ADR 0016) ; le rang
d'historique de SV-269 ne bouge ni au palier de la profondeur de
l'historique, ni à l'ouverture ou à la fermeture d'un projet.

## Décision

### Le canal : le flux `GET` d'une session, en mode de session hérité

Le serveur HTTP garde le mode de session hérité, écrit en toutes lettres
dans sa configuration (`cmd/svarog-mcp/src/http/guard.rs`, `Gate::config`) :
c'est lui qui donne à un client une session, donc un flux `GET`, un
abonnement qui dure d'une requête à l'autre et une identité qui distingue
ses écritures. Aucun magasin d'événements n'est posé.

### Le message : `resources/subscribe`, puis `notifications/resources/updated`

Une session s'abonne à `svarog://project/current` par `resources/subscribe`
et s'en retire par `resources/unsubscribe`. Le serveur annonce
`resources: { subscribe: true }` à `initialize`, et l'annonce est partie
dans le même commit que la première notification. `subscriptions/listen`
n'est pas servi. La découverte d'un client du protocole 2026-07-28
(`server/discover`), servi sans session, n'annonce pas l'abonnement :
`rmcp` lit justement cette capacité, pour ce protocole, comme l'annonce
de `subscriptions/listen`, et lui refuserait l'un comme l'autre
(`crates/mcp/src/server/handler.rs`). La notification nomme la ressource
et rien d'autre : elle dit « relis », pas ce qui a changé.

### Une place par session, et l'émettrice exclue

La fabrique de session du transport rend `SvarogServer::session()` : le
même projet, sous une place à elle dans le registre des abonnés
(`crates/mcp/src/notify.rs`), que ses clones partagent. Le registre tient,
par place, le pair que la session a donné à `resources/subscribe`. Une
écriture est dite à chaque autre abonné, un message sur le flux de sa
session, jamais à la session qui l'a faite : sa réponse le lui dit déjà.
En stdio, il n'y a qu'une place, celle de l'émettrice, et rien n'est
jamais envoyé.

L'ADR 0016 écrit que la fabrique rend « un clone du serveur ». Ce que les
sessions partagent ne change pas ; une place s'y ajoute, qu'un clone
garderait de celui dont il vient, si bien que toutes les sessions n'en
feraient qu'une. L'ADR 0016 ne se modifie pas : c'est celui-ci qui le dit.

Un abonné est retiré par `resources/unsubscribe` ; quand le dernier clone
du serveur de sa session tombe (`DELETE`, délai d'inactivité, transport
fermé) ; au premier envoi refusé ; et au bout d'un bail de 180 s, que
renouvelle chaque requête de sa session qu'une capacité annoncée permet :
un appel d'outil, la liste des outils, des ressources ou de leurs
gabarits, la lecture de la ressource, un abonnement repris, et `ping`,
par lequel la spécification fait vérifier qu'un pair vit. Prompts et
complétion ne sont pas annoncés, et ne le renouvellent pas.

### Ce qui notifie : la révision du service

Un appel notifie si et seulement si la révision du service du projet a
bougé pendant qu'il le tenait (`crates/mcp/src/server/held.rs`) : une
écriture, un retour, une reprise, une ouverture, une fermeture, un import.
Un appel refusé sans rien écrire, une opération qui aboutit sans rien
changer, une lecture, une sauvegarde ne notifient pas ; une écriture dont
la sauvegarde automatique échoue a écrit, et notifie.

La révision ne suit pas tout ce que la ressource sert, à un champ près :
la timeline y est écrite dans la forme du fichier de projet, qui porte
le générateur d'identifiants (`ids`). Une opération qui tire un
identifiant puis refuse — un `insert` sur un média inconnu — n'avance
que lui : la révision ne bouge pas, rien n'est notifié, et la ressource
relue diffère de la précédente par ce seul nombre. Aucune lecture du
montage ne le voit, et rien de ce que montre la fenêtre de montage n'en
dépend. Ne plus le
servir demanderait une forme de la timeline sans lui, que la fenêtre
saurait relire ; la notifier ferait parler un refus, contre le deuxième
critère de SV-276.

### L'écriture n'attend rien

La prise du projet rend le verrou, puis réveille le relais de chaque autre
abonné, une tâche à lui, et rend la main. Le relais envoie, puis attend
un quart de seconde avant d'envoyer de nouveau ; il ne garde qu'un réveil
pendant son envoi et pendant cette attente, si bien que mille écritures
font une notification de plus, pas mille, et qu'un abonné n'en reçoit
pas plus de quatre par seconde, qu'il lise ou non. Sans ce rythme, un
abonné qui lit recevait une notification par écriture : plus d'un
millier par seconde sous un agent qui écrit sans pause, chacune par tout
le chemin d'envoi, sur l'exécuteur qui sert les appels de l'agent, quand
la fenêtre de montage n'en exploite qu'une par quart de seconde. Les
outils d'écriture restent synchrones et n'ont pas besoin de leur pair.

## Conséquences

- **Un client du protocole 2026-07-28 n'apprend rien.** Il n'a pas de
  session : son `GET` reçoit `405`, et `resources/subscribe` comme
  `subscriptions/listen` lui rendent `-32601` ; sa découverte ne lui
  annonce pas l'abonnement. La fenêtre négocie
  2025-11-25 et l'agent n'a rien à apprendre de ses propres écritures, si
  bien que rien ne manque aujourd'hui ; un client de la fenêtre qui
  passerait au 2026-07-28 n'apprendrait plus rien. Servir
  `subscriptions/listen` demandera de dire ce qu'est l'émettrice sans
  session.
- **Une reprise du flux peut perdre des notifications sans le dire** : au
  delà des 16 derniers événements du flux, `Last-Event-ID` ne rejoue que
  ce qui reste. Une notification dit « relis » et se répète à
  l'identique : un client qui reprend son flux relit le projet, et n'a
  rien perdu de ce qu'il en lirait.
- **Une session refaite perd son abonnement.** Le client de `rmcp` refait
  une session expirée à la requête suivante (`reinit_on_expired_session`) ;
  la session neuve n'est abonnée à rien, et le client doit se réabonner.
  Un client qui veut rester abonné fait aussi une requête au moins toutes
  les 180 s, ou le bail le retire ; `ping` y suffit. La fenêtre de
  montage réduite n'en fait aucune, eframe n'appelant pas son interface :
  rouverte après plus d'une minute de silence, elle se réabonne en
  relisant (`crates/review/src/domain/follow.rs`).
- **Un client parti sans `DELETE` reste abonné jusqu'à son bail** : chaque
  notification qu'il reçoit relance le délai d'inactivité de sa session,
  et un envoi à un flux fermé « réussit ». Un client dont le flux reste
  ouvert sans être lu — figé, ou coupé du réseau sans que la connexion
  tombe — bloque son relais une fois pleins les tampons du transport, et
  seulement lui. Avant le rythme du relais, sous Windows 11, un essai de
  4 000 écritures de l'agent, toutes abouties : une fenêtre qui lisait en
  avait reçu 4 000 notifications, l'abonné qui ne lisait pas, lu après
  coup, 1 590. Au rythme d'une notification par quart de seconde, ces
  tampons se remplissent bien plus lentement — un calcul, non une
  mesure — ; l'épreuve qui en est restée garde
  l'issue des écritures (`cmd/svarog-mcp/tests/http/notify.rs`). Un
  abonné qui n'ouvre jamais son flux ne coûte que les seize dernières
  notifications que `rmcp` garde pour le rejouer, éprouvé de même.
- Ce qu'un abonné coûte à une écriture : un réveil, sous le verrou du
  registre, après que le verrou du projet est rendu ; une épreuve tient
  le registre et voit une autre prise du projet aboutir pendant que le
  réveil attend (`crates/mcp/src/server/tests/held.rs`).
- **La fenêtre qui suit ralentit encore l'agent.** Chaque relecture
  écrit le projet entier sous le verrou que les outils de l'agent
  attendent (`crates/mcp/src/resources.rs`) : une `Timeline` ne se clone
  pas, et l'instantané du rendu lui-même s'écrit sous le verrou
  (`tools/render.rs`). Ce que la notification ajoute est borné, pas
  supprimé : au plus une relecture par quart de seconde après la réponse
  de la précédente, aucune pendant qu'un appel de la fenêtre est en vol,
  aucune tant qu'elle est réduite. Le prix se rejoue par le banc du suivi
  (`cmd/svarog-mcp/tests/review/contention.rs`), chiffres aux Écarts de
  SV-276 ; la contrainte « la fenêtre ne ralentit jamais l'agent » n'y est
  pas tenue à la lettre, et ne peut pas l'être tant que lecture et
  écritures partagent ce verrou.
- Les épreuves : dans le crate (`crates/mcp/src/notify/tests/`), sur des
  sessions en mémoire, les six critères de SV-276, le palier de
  l'historique, la fermeture, le bail, ses renouvellements dont `ping`,
  le rythme du relais et le relais bloqué ; le réveil hors du verrou du
  projet (`crates/mcp/src/server/tests/held.rs`) ; sur le binaire
  (`cmd/svarog-mcp/tests/http/notify.rs`), le flux `GET` de deux
  sessions, l'abonné qui ne lit plus et celui qui n'écoute pas ;
  l'annonce de l'abonnement, et sa découverte sans lui, dans
  `crates/mcp/src/resources/tests/listing.rs` et
  `cmd/svarog-mcp/tests/initialize.rs`.
- Deux garde-fous de SV-276 tombent : le flux `GET` est servi par défaut,
  le mode hérité étant le défaut de `rmcp` ; les outils d'écriture n'ont
  pas à devenir asynchrones.

## Alternatives rejetées

### Un magasin d'événements

`rmcp` n'en livre aucun, et son trait n'a pas de fin de flux : la mémoire
ne se libère qu'en bornant le magasin entier. Or chaque appel d'outil est
un flux, sa réponse un événement : borné à un millier d'événements, le
magasin ne garderait, au rythme d'un agent qui enchaîne les appels, qu'une
fraction de seconde de reprise. Chaque événement de chaque flux, la
réponse de chaque appel de l'agent comprise, passerait par un
`store_event` attendu. Et pour un client du 2026-07-28, il ne rouvre que
la reprise d'un flux de `POST`, jamais un canal où le serveur parle de
lui-même : ce qu'il achète, personne ici n'en a besoin.

### Quitter le mode de session hérité

Sans session, chaque requête est servie par un serveur neuf de la
fabrique : l'abonnement qu'une requête inscrit tombe avec elle, et la
sonde de conception de SV-276 n'a vu arriver aucune notification. Sans
magasin, le `GET` reçoit `405`. Et rien ne distingue plus l'émettrice des
autres.

### `subscriptions/listen`

`rmcp` ne le sert qu'aux requêtes du 2026-07-28, que la fenêtre ne
négocie pas, ni l'inspector dans son ère par défaut selon la sonde de
conception. Sans session, l'émettrice ne s'y distingue pas : chaque
écriture serait dite à son auteur, l'agent compris, à chaque appel.

### Envoyer la notification dans l'écriture

Rendre les outils d'écriture asynchrones, leur donner leur pair et
attendre l'envoi à chaque abonné, comme le rendu attend sa file : un
abonné qui ne lit pas tiendrait chaque écriture de l'agent. La sonde de
conception a vu un envoi tenu 3,8 s, jusqu'à la coupure du flux ; joué en
mutation sous l'épreuve du binaire, l'agent n'a pas fini ses écritures.

### Notifier sur le succès d'un appel, ou sur le rang d'historique

`remove_transition` sur une coupe sans fondu aboutit sans rien écrire ;
une écriture au palier de la profondeur de l'historique laisse le rang tel
qu'il était ; une ouverture ou une fermeture ne le touchent pas. Le premier
notifierait pour rien, le second se tairait sur des écritures.

### Ne rien notifier, et laisser la fenêtre sonder

Sonder le rang de SV-269 ne dit pas à coup sûr que rien n'a bougé, et
chaque sonde prend le verrou du projet que l'agent attend. Le repli que
SV-276 demande à la fenêtre, qui relit faute de notification, reste un
repli : il ne remplace pas la notification.
