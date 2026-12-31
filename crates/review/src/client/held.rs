//! Le projet que la fenêtre garde ouvert, en attache enfant : elle l'ouvre
//! à sa première lecture et ne le referme pas avant sa propre fermeture.
//!
//! L'historique vit dans la session du serveur : rouvert à chaque échange
//! (`write.rs`), un projet n'aurait jamais rien à annuler. Le verrou reste
//! donc pris tant que la fenêtre est là, comme chez tout logiciel de
//! montage ; un agent qui veut travailler avec elle sert le projet en HTTP
//! (ADR 0016). L'OS rend le verrou quand l'enfant sort.
//!
//! Chaque écriture est sauvegardée aussitôt. Une sauvegarde refusée se dit,
//! et la session garde l'écriture : la suivante la sauvera avec elle.

use rmcp::service::{Peer, RoleClient};
use serde::de::IgnoredAny;

use super::read::call;
use super::write::request;
use super::{current, import, read, shared};
use crate::domain::{Delivery, Dropped, Edit, ProjectPath, Said};

/// La lecture du projet `path`, ouvert s'il ne l'est pas encore.
pub(super) async fn read(peer: &Peer<RoleClient>, path: &ProjectPath) -> Delivery {
    match current::scene(peer, None).await {
        Delivery::Refused(refusal) if refusal.code == shared::NO_PROJECT => {
            match read::opened(peer, path).await {
                Ok(name) => current::scene(peer, name).await,
                Err(failure) => failure.into(),
            }
        }
        delivery => delivery,
    }
}

/// La lecture de l'attache du serveur servi pour les extensions : la
/// fenêtre s'abonne d'abord, pour que le serveur lui dise ce qu'elles
/// écrivent (`shared.rs`), puis lit comme [`read`].
pub(super) async fn followed(peer: &Peer<RoleClient>, path: &ProjectPath) -> Delivery {
    current::subscribe(peer).await;
    read(peer, path).await
}

/// Écrit `edit`, relit le projet, puis le sauvegarde.
pub(super) async fn write(peer: &Peer<RoleClient>, edit: &Edit) -> Delivery {
    saved(peer, shared::write(peer, edit).await).await
}

/// Importe `files`, relit le projet, puis le sauvegarde.
pub(super) async fn import(peer: &Peer<RoleClient>, files: &[Dropped]) -> Delivery {
    saved(peer, import::shared(peer, files).await).await
}

/// `delivery`, une fois le projet sauvegardé ; ce qui a empêché la
/// sauvegarde se dit à la place d'un succès, jamais à celle d'un refus.
pub(super) async fn saved(peer: &Peer<RoleClient>, delivery: Delivery) -> Delivery {
    if matches!(delivery, Delivery::Lost) {
        return delivery;
    }
    let unsaved = match call::<IgnoredAny>(peer, request::save()).await {
        Ok(IgnoredAny) => return delivery,
        Err(failure) => failure.said(),
    };
    unsaved.map_or(Delivery::Lost, |unsaved| tell(delivery, unsaved))
}

/// `delivery`, qui dit `unsaved` si elle ne disait rien.
fn tell(delivery: Delivery, unsaved: Said) -> Delivery {
    match delivery {
        Delivery::Wrote { said, scene } => Delivery::Wrote {
            said: said.or(Some(unsaved)),
            scene,
        },
        Delivery::Followed { followed, wrote } => Delivery::Followed {
            followed,
            wrote: Box::new(tell(*wrote, unsaved)),
        },
        Delivery::Unread { said, reread } => Delivery::Unread {
            said: said.or(Some(unsaved)),
            reread,
        },
        Delivery::Captioned { said, subtitles } => Delivery::Captioned {
            said: said.or(Some(unsaved)),
            subtitles,
        },
        other => other,
    }
}
