//! La création d'un projet neuf d'un seul tenant (SV-355) : `project_new`,
//! ses pistes, `project_save`, puis `project_close`, sans rendre la main à
//! la fenêtre.
//! La lecture de l'attache suit, qui rouvre le fichier écrit : la fenêtre
//! montre ce que le disque porte, comme de tout projet (`read.rs`).
//!
//! **Rien ne s'écrit par-dessus un fichier.** `project_new` ne refuse pas
//! un fichier présent, et `project_save` le remplacerait sans un mot,
//! l'ancien passant en `.bak`. Le binaire juge le disque avant de lancer le
//! serveur, mais l'agent peut écrire le même chemin ensuite : entre ce
//! jugement et `project_new`, ou pendant qu'une création refusée en
//! `locked`, sur le verrou qu'il tenait, attend « Relire ». Le fichier se
//! regarde donc ici, `project_new` accepté : son verrou pris, aucun autre
//! serveur ne l'écrit plus jusqu'à la fermeture. S'il est là, le projet
//! est refermé sans sauvegarde, et la fenêtre le dit
//! ([`Delivery::Exists`]).
//!
//! **Le verrou est rendu quoi qu'il arrive**, aux règles de la lecture :
//! `project_new` prend le verrou du fichier ; refusé, il n'a rien ouvert,
//! et rien n'est fermé ; illisible, il a peut-être ouvert, et le projet est
//! fermé. Une sauvegarde refusée laisse le fichier non écrit : le projet est
//! fermé, puis le refus se montre, et la reprise de l'attache recrée le
//! projet au lieu de lire un fichier qui n'existe pas (`domain/ask.rs`).
//!
//! **Le serveur partagé ne crée rien** : l'accueil ne lance que le serveur
//! de la fenêtre (`tenure.rs`).

use std::path::Path;

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::TrackKind;

use super::decode::Failure;
use super::read::{self, call, close};
use super::write::request::{add_track, save};
use crate::domain::{Delivery, Draft, ProjectPath};

/// Les pistes d'un projet neuf : sans elles, rien ne s'y dépose.
const TRACKS: [(TrackKind, &str); 4] = [
    (TrackKind::Video, "Vidéo"),
    (TrackKind::Text, "Titres"),
    (TrackKind::Audio, "Voix"),
    (TrackKind::Audio, "Musique"),
];

/// Crée en `path` le projet neuf `draft`, l'écrit, puis le referme.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, draft: &Draft) -> Delivery {
    match call::<IgnoredAny>(peer, new(path, draft)).await {
        Ok(IgnoredAny) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        // Refusée, la création n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return failure.into(),
    }
    if Path::new(path.as_str()).exists() {
        return found(peer).await;
    }
    let saved = match tracks(peer).await {
        Ok(()) => call::<IgnoredAny>(peer, save()).await.map(drop),
        Err(failure) => Err(failure),
    };
    if let Err(Failure::Lost) = saved {
        return Delivery::Lost;
    }
    match (saved, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(()), Err(failure)) => failure.into(),
        (Ok(()), Ok(IgnoredAny)) => Delivery::Created,
    }
}

/// Pose [`TRACKS`] dans le projet ouvert, jusqu'au premier échec.
async fn tracks(peer: &Peer<RoleClient>) -> Result<(), Failure> {
    for (kind, name) in TRACKS {
        call::<IgnoredAny>(peer, add_track(kind, name)).await?;
    }
    Ok(())
}

/// `project_close` sans sauvegarde, le fichier du projet neuf trouvé
/// déjà écrit ; une fermeture qui échoue l'emporte, la fenêtre ne sachant
/// plus que le verrou est rendu.
async fn found(peer: &Peer<RoleClient>) -> Delivery {
    match call::<IgnoredAny>(peer, close()).await {
        Ok(IgnoredAny) => Delivery::Exists,
        Err(failure) => failure.into(),
    }
}

/// `project_new` : le chemin, le nom, la cadence en `"num/1"` et le cadre,
/// dans la forme que l'outil lit (`tools/project/params.rs` du serveur).
fn new(path: &ProjectPath, draft: &Draft) -> CallToolRequestParams {
    let (width, height) = draft.format.size();
    let resolution = JsonObject::from_iter([
        ("width".to_owned(), Value::from(width)),
        ("height".to_owned(), Value::from(height)),
    ]);
    let arguments = JsonObject::from_iter([
        ("path".to_owned(), Value::from(path.as_str())),
        ("name".to_owned(), Value::from(draft.name.as_str())),
        (
            "frame_rate".to_owned(),
            Value::from(format!("{}/1", draft.cadence.fps())),
        ),
        ("resolution".to_owned(), Value::Object(resolution)),
    ]);
    CallToolRequestParams::new("project_new").with_arguments(arguments)
}
