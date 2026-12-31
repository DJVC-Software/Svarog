//! La frontière de progression : le seul endroit du serveur où un `f64`
//! s'écrit, et pourquoi il a le droit de s'y écrire.
//!
//! MCP veut `progress` et `total` en `f64`
//! ([`ProgressNotificationParam`]), et l'ADR 0003 n'admet le flottant
//! qu'à l'affichage. C'est une frontière de protocole, imposée : le choix
//! s'écrit, il ne se subit pas.
//!
//! Ce qui traverse ici est un [`Percent`], un entier borné de 0 à 100,
//! converti une fois, écrit sur le fil, jamais relu ni comparé. Aucune des
//! quatre raisons de l'ADR 0003 ne s'y applique : pas de fraction sans
//! représentation binaire finie — 0 à 100 et 100 sont exacts en `f64` —,
//! pas d'égalité à epsilon, pas de clé ordonnée, pas de formatage
//! instable. L'alternative, les trames rendues sur les trames totales,
//! demanderait un total que la file ne porte pas. Aucun `f64` n'entre dans
//! l'objet de réponse, qui garde l'entier.
//!
//! Deux choses que le domaine impose et qu'on ne contourne pas : un rendu
//! en attente et un rendu pris mais pas encore mesuré n'ont pas
//! d'avancement, et zéro serait la mesure inventée que SV-080 a refusé
//! d'écrire. On ne notifie alors rien.
//!
//! **La seconde frontière : `progress` ne croît pas.** La spécification
//! veut qu'il augmente à chaque notification ([`ProgressNotificationParam`]
//! le rappelle sur le champ). Ici, une notification part par interrogation
//! et rien n'est retenu d'un appel à l'autre : deux interrogations d'un
//! rendu dont l'avancement n'a pas bougé portent deux fois la même valeur,
//! et un jeton que le client repose sur un autre rendu porte la mesure de
//! celui-là, fût-elle inférieure. C'est un écart assumé, écrit à
//! l'ADR 0007 § Progression avec les trois raisons qui l'emportent sur une
//! table de dernières valeurs par jeton, et fixé par deux tests
//! (`tests/notifying.rs`). Le taire ici en ferait une négligence ; l'écrire
//! sans le mesurer en ferait une promesse.

use rmcp::RoleServer;
use rmcp::model::ProgressNotificationParam;
use rmcp::service::RequestContext;
use svarog_render::{Percent, RenderEntry, RenderStatus};

use super::paging::Page;

/// Le total d'une progression : ce qu'un pourcentage vaut quand il est
/// plein. Publié pour que le client montre une barre et non un sablier.
const TOTAL: f64 = 100.0;

/// L'avancement à notifier pour cette page, s'il y en a un.
///
/// Un seul rendu nommé, en cours, et déjà mesuré. Une liste n'en a pas :
/// la progression de quel rendu serait-ce ? Un rendu terminé non plus :
/// la spécification veut que les notifications cessent avec la tâche.
pub(super) fn measured(page: &Page, entries: &[RenderEntry]) -> Option<Percent> {
    // Rien à notifier pour une page : la valeur du rendu nommé ne sert
    // qu'à être là.
    page.only?;
    let [entry] = entries else {
        return None;
    };
    match &entry.status {
        RenderStatus::Running(block) => block.as_ref().and_then(|block| block.percent),
        RenderStatus::Queued
        | RenderStatus::Done(_)
        | RenderStatus::Failed(_)
        | RenderStatus::Cancelled => None,
    }
}

/// La notification `notifications/progress`, si le client a donné un
/// jeton, que la file a mesuré quelque chose, et que la requête vit
/// encore.
///
/// Émise dans la requête qui l'a demandée, avant sa réponse : un jeton ne
/// vaut que pour une requête vivante. Le `CancellationToken` du contexte
/// est armé par le `notifications/cancelled` du client, et `rmcp` jette
/// alors la réponse de cette requête (`service.rs`, « dropping response
/// for cancelled request ») ; la notification, elle, partirait quand même.
/// La relire ici ferme cette fenêtre — elle reste ouverte entre ce test et
/// l'écriture sur le fil, et c'est une course que le protocole ne permet
/// pas de fermer autrement.
pub(super) async fn notify(context: &RequestContext<RoleServer>, percent: Option<Percent>) {
    if context.ct.is_cancelled() {
        return;
    }
    // Le jeton ne se lit pas, il se recopie : sa forme est au client, et
    // absent comme malformé rendent le même `None`.
    let (Some(token), Some(percent)) = (context.meta.get_progress_token(), percent) else {
        return;
    };
    let notification =
        ProgressNotificationParam::new(token, f64::from(percent.value())).with_total(TOTAL);
    if let Err(error) = context.peer.notify_progress(notification).await {
        // Une notification perdue ne change pas ce que la file a dit : le
        // client n'a plus de canal, la réponse en a encore un, et en faire
        // un refus transformerait une interrogation réussie en échec parce
        // que personne n'écoutait. L'erreur meurt ici, et c'est le seul
        // endroit qui la voit.
        let _ = error;
    }
}
