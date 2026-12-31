//! Les sous-titres d'une langue (SV-354) : `subtitles_get` pour les lire,
//! `subtitles_set` pour en corriger une réplique. En attache enfant,
//! l'échange ouvre le projet puis le referme autour des outils, aux règles
//! de la lecture (`read.rs`) ; sur le serveur partagé, il lit et écrit ce
//! que le processus tient, sans rien ouvrir ni fermer.
//!
//! **La correction garde, écrit, puis relit**, d'un seul tenant : la langue
//! relue d'abord, et rien n'est écrit si sa piste ou son texte ont changé
//! depuis la lecture de la fenêtre ([`Rewrite::holds`]) ; puis
//! `subtitles_set`, le texte en clair, sous la même langue et la même
//! piste ; puis la langue relue, que la correction ait abouti ou non. Ce
//! que la garde ou l'écriture laissent à dire se dit au-dessus des
//! sous-titres relus ; une relecture qui n'a rien rendu se dit à côté
//! ([`Delivery::Unread`]), comme après un geste (`write.rs`).
//!
//! **Aucune sauvegarde en attache enfant.** L'attache écrit le texte à côté
//! du projet au moment de l'appel, hors du modèle sauvegarde/abandon, et
//! range sous la langue la piste qui y était, mode et style compris : le
//! fichier de projet n'a rien de neuf à recevoir, et le réécrire ferait
//! tourner sa copie `.bak` pour rien.
//!
//! **Ce qui ne se lit pas** : une réponse qui n'a pas la forme de
//! `subtitles_get`, ou un texte que le lecteur de la fenêtre refuse
//! (`domain/subtitles/srt.rs`).

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;

use super::Tenure;
use super::decode::Failure;
use super::read::{self, call, close};
use super::write::request;
use crate::domain::{
    Delivery, ProjectPath, Rewrite, Said, SubtitleMode, SubtitleStyle, SubtitleTrack, Subtitles,
};

/// La réponse de `subtitles_get`.
#[derive(Deserialize)]
struct Got {
    language: String,
    mode: SubtitleMode,
    style: Option<SubtitleStyle>,
    srt: String,
}

/// Les sous-titres de `language`, lus aux règles de `tenure`.
pub(super) async fn read(tenure: &Tenure, peer: &Peer<RoleClient>, language: &str) -> Delivery {
    let read = match tenure {
        Tenure::Own(path) => {
            if let Err(refused) = opening(peer, path).await {
                return *refused;
            }
            closing(peer, get(peer, language).await).await
        }
        Tenure::Held(_) | Tenure::Shared(_) | Tenure::Served(_) => get(peer, language).await,
    };
    match read {
        Ok(subtitles) => Delivery::Captioned {
            said: None,
            subtitles,
        },
        Err(failure) => failure.into(),
    }
}

/// La réplique corrigée par `rewrite`, aux règles de `tenure`, puis sa
/// langue relue.
pub(super) async fn write(tenure: &Tenure, peer: &Peer<RoleClient>, rewrite: &Rewrite) -> Delivery {
    let own = match tenure {
        Tenure::Own(path) => Some(path),
        Tenure::Held(_) | Tenure::Shared(_) | Tenure::Served(_) => None,
    };
    if let Some(path) = own
        && let Err(refused) = opening(peer, path).await
    {
        return *refused;
    }
    let said = match correct(peer, rewrite).await {
        Ok(said) => said,
        Err(failure) => match failure.said() {
            Some(said) => Some(said),
            None => return Delivery::Lost,
        },
    };
    let reread = get(peer, &rewrite.language).await;
    let reread = match own {
        Some(_) => closing(peer, reread).await,
        None => reread,
    };
    corrected(said, reread)
}

/// La garde, puis `subtitles_set` si elle tient : ce qu'elles laissent à
/// dire, `None` si la correction a abouti.
async fn correct(peer: &Peer<RoleClient>, rewrite: &Rewrite) -> Result<Option<Said>, Failure> {
    let now = get(peer, &rewrite.language).await?;
    if !rewrite.holds(&now) {
        return Ok(Some(Said::Stale));
    }
    call::<IgnoredAny>(peer, request::subtitles(rewrite)).await?;
    Ok(None)
}

/// La réponse d'une correction : sa langue relue, sous ce qu'elle laisse à
/// dire ; ou, sans relecture, ce qui l'a empêchée à côté, un même refus ne
/// se disant qu'une fois.
fn corrected(said: Option<Said>, reread: Result<Subtitles, Failure>) -> Delivery {
    match reread {
        Ok(subtitles) => Delivery::Captioned { said, subtitles },
        Err(failure) => match failure.said() {
            Some(reread) => Delivery::Unread {
                said: said.filter(|said| *said != reread),
                reread,
            },
            None => Delivery::Lost,
        },
    }
}

/// `subtitles_get` sur `language`, et les sous-titres qu'il rend.
async fn get(peer: &Peer<RoleClient>, language: &str) -> Result<Subtitles, Failure> {
    let arguments = JsonObject::from_iter([("language".to_owned(), Value::from(language))]);
    let request = CallToolRequestParams::new("subtitles_get").with_arguments(arguments);
    let Got {
        language,
        mode,
        style,
        srt,
    } = call(peer, request).await?;
    Subtitles::read(language, SubtitleTrack { mode, style }, srt).map_err(|_| Failure::Unexpected)
}

/// `project_open` sur `path` ; ce que la fenêtre voit s'il n'a pas ouvert,
/// le projet refermé d'abord si sa réponse ne se lit pas. En boîte : une
/// réponse peut porter une scène, et n'a pas à alourdir chaque `Result`
/// (`clippy::result_large_err`).
async fn opening(peer: &Peer<RoleClient>, path: &ProjectPath) -> Result<(), Box<Delivery>> {
    let refused = match call::<IgnoredAny>(peer, read::open(path)).await {
        Ok(IgnoredAny) => return Ok(()),
        Err(Failure::Unexpected) => read::abandon(peer, Failure::Unexpected).await,
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => failure.into(),
    };
    Err(Box::new(refused))
}

/// `project_close` après `read` : une fermeture qui échoue l'emporte sur une
/// lecture qui a abouti, et non sur un premier échec.
async fn closing(
    peer: &Peer<RoleClient>,
    read: Result<Subtitles, Failure>,
) -> Result<Subtitles, Failure> {
    if let Err(Failure::Lost) = read {
        return read;
    }
    match (read, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Err(Failure::Lost),
        (Err(first), _) => Err(first),
        (Ok(_), Err(failure)) => Err(failure),
        (Ok(subtitles), Ok(IgnoredAny)) => Ok(subtitles),
    }
}
