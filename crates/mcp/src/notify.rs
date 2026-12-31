//! Ce qu'une session apprend des écritures des autres (SV-276) : le
//! registre des abonnés à `svarog://project/current`, et le relais qui
//! porte la notification à chacun.
//!
//! **Une session, une place.** Toutes les sessions partagent le projet
//! (ADR 0016), et `rmcp` ne tient aucun registre de leurs pairs : c'est au
//! serveur de savoir qui écoute. Chaque session reçoit sa place ([`Slot`]),
//! que `SvarogServer::session` tire neuve et que `clone` partage, si bien
//! qu'elle tombe avec le dernier clone du serveur de sa session. Le
//! registre (`hub.rs`) tient, sous la place, le pair que la session a
//! donné à `resources/subscribe`.
//!
//! **Une écriture ne fait qu'éveiller.** La garde du projet compare la
//! révision du service à la prise et au rendu (`server/held.rs`) ; si elle
//! a bougé, elle rend le verrou, puis réveille le relais de chaque autre
//! abonné, sans rien attendre. Le relais (`relay.rs`), une tâche à lui,
//! envoie `notifications/resources/updated`. Un abonné qui ne lit pas son
//! flux bloque son relais, jamais l'écriture : la sonde de conception a vu
//! un envoi tenu 3,8 s, jusqu'à la coupure du flux, que l'agent aurait
//! attendu à chaque écriture. Et un relais n'envoie qu'une notification
//! par quart de seconde au plus, et ne garde qu'un réveil pendant son envoi
//! et le délai qui le suit : mille écritures pendant qu'il attend font une
//! notification de plus, pas mille, sous un abonné bloqué comme sous un
//! abonné qui lit. Une notification dit « relis », pas ce qui a changé :
//! deux réveils fondus en un ne perdent rien.
//!
//! **L'émettrice n'est pas réveillée** : elle sait ce qu'elle vient
//! d'écrire, sa réponse le lui dit. Ce n'est pas une diffusion, que le
//! transport HTTP interdit : un message par abonné, sur le flux de sa
//! session.
//!
//! **Un abonné est retiré** par `resources/unsubscribe` ; à la chute de sa
//! place, quand le serveur de sa session tombe (DELETE, délai d'inactivité
//! de `rmcp`, transport fermé) ; à l'échec d'un envoi ; et à l'échéance de
//! son bail, que renouvelle chaque requête de sa session qu'une capacité
//! annoncée permet : un appel d'outil, l'une des trois listes, la lecture
//! de la ressource, un abonnement repris, un `ping` (`server/handler.rs`).
//! Le bail est ce qui retire un client mort sans DELETE : en HTTP, chaque
//! notification envoyée à sa session relance son délai d'inactivité, et
//! l'envoi « réussit » dans un flux que personne ne lit (sonde de
//! conception). Sans bail, un agent qui écrit au moins une fois toutes les
//! 300 s le garderait à jamais.
//!
//! En stdio, il n'y a qu'une session, donc qu'une place, celle de
//! l'émettrice : rien n'est jamais envoyé.

mod hub;
mod relay;
mod slot;

#[cfg(test)]
mod tests;

pub(crate) use self::slot::Slot;
