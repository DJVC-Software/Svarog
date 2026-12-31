//! La description d'un média (SV-349) : `media_info`, que le panneau des
//! médias demande quand le propriétaire en choisit un. En attache enfant,
//! l'échange ouvre le projet puis le referme, aux règles de la lecture
//! (`read.rs`) ; sur le serveur partagé, il lit ce que le processus tient,
//! sans rien ouvrir.
//!
//! Seul l'objet de la réponse est lu, ce que la sonde a dit. La vignette
//! qui l'accompagne en bloc image ne l'est pas : elle est en WebP là où
//! ffmpeg sait l'écrire, et la fenêtre n'a pas de quoi la décoder.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;

use super::decode::Failure;
use super::read::{self, call, close, opened};
use crate::domain::{Delivery, Described, Probe, ProjectPath};

/// La réponse de `media_info`, dont seule la sonde se lit.
#[derive(Deserialize)]
struct Info {
    info: Probe,
}

/// `media`, décrit dans le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, media: &str) -> Delivery {
    match probe(peer, media).await {
        Ok(probe) => described(media, probe),
        Err(failure) => failure.into(),
    }
}

/// Le projet de `path` ouvert, `media` décrit, puis le projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, media: &str) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return failure.into(),
    }
    let probed = probe(peer, media).await;
    if let Err(Failure::Lost) = probed {
        return Delivery::Lost;
    }
    match (probed, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => failure.into(),
        (Ok(probe), Ok(IgnoredAny)) => described(media, probe),
    }
}

/// `media_info` sur `media`, et ce que la sonde en a dit.
async fn probe(peer: &Peer<RoleClient>, media: &str) -> Result<Probe, Failure> {
    let arguments = JsonObject::from_iter([("media_id".to_owned(), Value::from(media))]);
    let request = CallToolRequestParams::new("media_info").with_arguments(arguments);
    call::<Info>(peer, request).await.map(|Info { info }| info)
}

fn described(media: &str, probe: Probe) -> Delivery {
    Delivery::Described(Described {
        media: media.to_owned(),
        probe,
    })
}
