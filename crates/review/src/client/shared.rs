//! La lecture et l'écriture sur le serveur de l'agent, partagé (SV-240,
//! ADR 0016) : la fenêtre y est une session de plus, et le projet ouvert
//! est celui du processus, pour toutes les sessions.
//!
//! **Jamais de `project_close`** : il fermerait le projet de l'agent, qui
//! recevrait `no_project` à son appel suivant. Aucun chemin d'ici ne
//! l'envoie, refus et réponses illisibles compris. Un `project_open` dont
//! la réponse ne se lit pas n'est donc pas refermé, comme il l'est en
//! attache enfant (`read.rs`) : ce que la fermeture fermerait, c'est le
//! projet du processus, quel que soit celui qui l'a ouvert.
//!
//! **La lecture lit la ressource du projet, sans rien ouvrir**, d'une seule
//! requête qui décrit un seul état, quoi que l'agent écrive pendant ce
//! temps (`current.rs`). Si le processus ne tient aucun projet, le serveur
//! la refuse par `no_project`, et ce refus se montre mot pour mot. À
//! l'attache seulement, un projet donné est alors ouvert, puis lu
//! ([`read`]). Une relecture demandée par la fenêtre n'ouvre jamais
//! ([`reread`]) : l'agent qui ferme le projet pour en ouvrir un autre
//! trouverait sinon sa place prise entre ses deux appels, son
//! `project_open` refusé par `already_open`. Si l'ouverture de l'attache
//! est refusée par `already_open`, quelqu'un a ouvert un projet entre la
//! lecture refusée et l'ouverture : c'est le projet du processus, et il est
//! lu quand même.
//!
//! **La lecture de l'attache s'abonne d'abord** à la ressource du projet
//! (SV-276, `current.rs`), avant sa première lecture : le serveur dira à la
//! fenêtre ce que l'agent écrit ensuite. Une relecture ne se réabonne pas ;
//! le repli le fait (`exchange.rs`).
//!
//! **La fenêtre montre le projet que le processus tient**, qui peut n'être
//! pas celui qu'on lui a donné, et sans le dire. Aucun outil de lecture ne
//! nomme le projet ouvert (ADR 0016) ; seul le refus `already_open` d'un
//! `project_open` le nomme, et la fenêtre n'en appelle pas quand le
//! processus tient un projet : sur le projet même que l'agent a ouvert,
//! elle montrerait ce refus à chaque attache. La ressource du projet
//! qu'elle lit ne le nomme pas davantage (SV-156).
//!
//! **L'écriture garde, opère, puis relit, sans ouvrir ni sauvegarder** : la
//! garde, un seul `timeline_edit`, puis la relecture entière, dans la
//! session partagée. Elle n'ouvre jamais : le geste est calculé sur la
//! scène d'un projet que le processus tenait ; s'il n'en tient plus, la
//! garde est refusée par `no_project`, et rouvrir est l'affaire d'une
//! lecture. La relecture se fait quelle que soit l'issue de l'opération,
//! et la session partagée fait foi : un refus en `unwritable` ou `json`,
//! qui suit l'opération faite, n'en ouvre pas de neuve comme en attache
//! enfant (`write.rs`), puisque c'est cette session que l'agent et la
//! fenêtre écrivent. La relecture montre l'opération, et le refus est dit
//! au-dessus ; une relecture qui ne rend aucune scène se dit à côté de ce
//! que l'opération laisse à dire, sans le remplacer (`write::wrote`).
//!
//! **La fenêtre ne sauvegarde jamais.** `project_save` écrirait l'état
//! entier du processus, écritures de l'agent comprises, peut-être au milieu
//! d'une suite qu'il n'a pas finie ; il ferait tourner la copie `.bak` à
//! chaque geste, et tiendrait le `Mutex` du service le temps d'écrire le
//! fichier entier, l'agent attendant derrière. Un geste est une commande
//! de l'historique unique (ADR 0014), comme celles de l'agent : il entre
//! dans le `project_save` de l'agent, et dans la sauvegarde automatique du
//! serveur, qu'une commande n'écrit que si son intervalle est écoulé
//! depuis l'écriture précédente (`project/io/autosave.rs`) ; sans commande
//! après lui, un geste venu plus tôt n'y entre pas. Le prix : un
//! `project_close` de l'agent sans sauvegarde, ou l'arrêt du serveur, perd
//! le geste comme toute écriture qui n'a pas été sauvegardée (ADR 0016).
//!
//! **La garde ne ferme pas la course.** Rien ne tient le projet entre la
//! garde et l'opération : l'agent peut écrire entre les deux. La garde
//! rétrécit la fenêtre de la course à un aller-retour, elle ne la ferme
//! pas. Pour un rognage, `seen` la ferme (SV-273, SV-344) : le serveur
//! compare ce que la fenêtre a lu sous le verrou même de l'écriture, et
//! refuse en `stale_clip` sans rien écrire. Un déplacement, une coupe et
//! un fondu n'ont pas `seen` : pour eux, elle reste ouverte.

use rmcp::service::{Peer, RoleClient};

use super::decode::Failure;
use super::{current, read, write};
use crate::domain::{Delivery, Edit, Followed, ProjectPath, Said};

/// Le code d'un outil appelé quand le processus ne tient aucun projet
/// (ADR 0016).
pub(super) const NO_PROJECT: &str = "no_project";

/// Le code d'un `project_open` refusé parce que le processus tient déjà un
/// projet (ADR 0016).
const ALREADY_OPEN: &str = "already_open";

/// La lecture de l'attache, une fois la fenêtre abonnée : le projet que le
/// processus tient ; s'il n'en tient aucun, `project` ouvert puis lu, s'il
/// est donné.
pub(super) async fn read(peer: &Peer<RoleClient>, project: Option<&ProjectPath>) -> Delivery {
    current::subscribe(peer).await;
    match (current::scene(peer, None).await, project) {
        (Delivery::Refused(refusal), Some(path)) if refusal.code == NO_PROJECT => {
            open(peer, path).await
        }
        (delivery, _) => delivery,
    }
}

/// Ouvre `path`, puis le lit ; lit le projet qu'un autre a ouvert
/// entre-temps.
async fn open(peer: &Peer<RoleClient>, path: &ProjectPath) -> Delivery {
    let name = match read::opened(peer, path).await {
        Ok(name) => name,
        Err(Failure::Refused(refusal)) if refusal.code == ALREADY_OPEN => None,
        Err(failure) => return failure.into(),
    };
    current::scene(peer, name).await
}

/// La relecture d'une scène montrée : le projet que le processus tient, ou
/// `no_project`, sans jamais rien ouvrir.
pub(super) async fn reread(peer: &Peer<RoleClient>) -> Delivery {
    current::scene(peer, None).await
}

/// Écrit `edit` dans le projet que le processus tient, puis le relit.
pub(super) async fn write(peer: &Peer<RoleClient>, edit: &Edit) -> Delivery {
    let mut followed = None;
    let said = match apply(peer, edit, &mut followed).await {
        Ok(said) => said,
        Err(failure) => {
            let Some(said) = failure.said() else {
                return Delivery::Lost;
            };
            Some(said)
        }
    };
    let wrote = write::wrote(said, current::scene(peer, None).await);
    write::tracked(followed, wrote)
}

/// La garde, puis l'opération si la garde tient : ce qu'elles laissent à
/// dire, `None` si l'opération a abouti ; ce qu'un suivi a posé, dans
/// `followed`.
async fn apply(
    peer: &Peer<RoleClient>,
    edit: &Edit,
    followed: &mut Option<Followed>,
) -> Result<Option<Said>, Failure> {
    if !write::guard(peer, edit).await? {
        return Ok(Some(Said::Stale));
    }
    *followed = write::perform(peer, &edit.op).await?.followed();
    Ok(None)
}
