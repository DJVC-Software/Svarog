//! L'image de la timeline enregistrée (SV-448) : `preview`, op `frame`
//! avec `output`, que le serveur écrit en PNG au cadre entier du projet.
//! La fenêtre ne décode rien : l'image va au fichier, pas au moniteur.
//!
//! Les sous-titres que la fenêtre montre partent sous `subtitle_language`
//! (SV-455) : l'image les porte comme l'export.
//!
//! En attache enfant, l'échange ouvre le projet puis le referme autour de
//! l'outil, aux règles de la lecture (`read.rs`) ; sur le serveur partagé,
//! il lit ce que le processus tient, sans rien ouvrir. C'est un appel du
//! bureau, comme la description d'un média (`describe.rs`).

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::de::IgnoredAny;
use serde_json::Value;

use super::decode::Failure;
use super::read::{self, call, close, opened};
use crate::domain::{Delivery, ProjectPath, Still};

/// L'image `still` écrite dans son fichier, sur le projet que le
/// processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, still: &Still) -> Delivery {
    match save(peer, still).await {
        Ok(IgnoredAny) => Delivery::Saved(still.output.clone()),
        Err(failure) => failure.into(),
    }
}

/// Le projet de `path` ouvert, l'image `still` écrite dans son fichier,
/// puis le projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, still: Still) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return failure.into(),
    }
    let saved = save(peer, &still).await;
    if let Err(Failure::Lost) = saved {
        return Delivery::Lost;
    }
    match (saved, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => failure.into(),
        (Ok(IgnoredAny), Ok(IgnoredAny)) => Delivery::Saved(still.output),
    }
}

/// `preview` à l'instant de `still`, l'image écrite dans son fichier,
/// sous-titres compris.
async fn save(peer: &Peer<RoleClient>, still: &Still) -> Result<IgnoredAny, Failure> {
    let (at, output) = (still.at, &still.output);
    let mut arguments = JsonObject::from_iter([
        ("op".to_owned(), Value::from("frame")),
        (
            "at".to_owned(),
            Value::from(format!("{}/{}", at.num(), at.den())),
        ),
        (
            "output".to_owned(),
            Value::from(output.to_string_lossy().into_owned()),
        ),
    ]);
    if let Some(language) = &still.language {
        arguments.insert(
            "subtitle_language".to_owned(),
            Value::from(language.as_str()),
        );
    }
    let request = CallToolRequestParams::new("preview").with_arguments(arguments);
    call::<IgnoredAny>(peer, request).await
}
