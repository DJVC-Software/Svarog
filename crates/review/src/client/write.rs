//! L'écriture d'un geste d'un seul tenant (SV-242) : `project_open`, la
//! garde, `timeline_edit`, `project_save`, la relecture entière, puis
//! `project_close`, enchaînés ici sans rendre la main à la fenêtre. C'est
//! l'écriture de l'attache enfant ; sur le serveur partagé, la fenêtre
//! garde et opère de même ([`guard`], [`perform`]), sans ouvrir, sauvegarder
//! ni fermer (`shared.rs`).
//!
//! **Une session, un verrou.** Comme la lecture (`read.rs`), l'écriture
//! est un seul échange de la file, et le serveur de la fenêtre ne tient le
//! verrou du projet que le temps de cet échange, aucune image de la
//! fenêtre. La relecture se fait dans la même session que l'écriture :
//! fermée puis rouverte, la session laisserait l'agent prendre le verrou
//! entre les deux, la relecture tomberait en `locked`, et la vue
//! n'aurait jamais l'état que l'écriture a produit.
//!
//! **La garde d'abord.** La scène est une copie, et un rognage porte un
//! écart relatif : calculé sur une copie périmée, il écrirait faux sans
//! être refusé. Les pistes que les clips du geste occupent sont relues
//! sous le verrou (`timeline_inspect { track_id, range }`,
//! `domain/edit/guard.rs`) ; si un clip a bougé, rien n'est écrit, la
//! scène est relue, et la fenêtre le constate ([`Said::Stale`]). D'un
//! rognage, la garde ne compare que la piste, relue entière si le clip a
//! quitté l'intervalle relu ([`read::track`]) : son `seen` dit le reste au
//! serveur, qui refuse en `stale_clip` sans rien écrire, et ce refus se
//! montre tel qu'il l'écrit, sur la scène relue, comme tout refus.
//!
//! **Sauvegarder avant de fermer.** `project_close` sans `project_save`
//! n'est pas refusé : il perd ce que la session a écrit
//! (`ProjectService::close` : « Ce qui n'a pas été sauvegardé est perdu du
//! service »). La sauvegarde est sautée quand `timeline_edit` répond un
//! rang d'historique nul : la session part d'un historique vide, et un
//! rang nul dit que l'opération n'a rien écrit — un déplacement vers sa
//! propre place. Sauvegarder réécrirait le fichier, et ferait tourner sa
//! copie `.bak`, pour rien.
//!
//! **La relecture est entière, que l'écriture aboutisse ou non** : la
//! scène que la fenêtre montre ensuite est celle du serveur, jamais
//! l'aperçu du geste. Quatre cas en font une session neuve. La sauvegarde
//! refusée, ou sa réponse illisible ; la réponse illisible de
//! `timeline_edit` ; son refus en `unwritable` ou `json`, qui suit
//! l'opération faite, seule la sauvegarde automatique ne s'étant pas
//! écrite (`ProjectService::command`). La session porte alors, ou porte
//! peut-être, ce que le fichier n'a pas, et la relire montrerait un état
//! que la fermeture va perdre. Elle est donc fermée sans sauvegarde, puis
//! le projet relu, comme à l'attache : la vue montre le fichier, sous ce
//! que l'écriture laisse à dire. Sauvegarder l'opération qu'un refus
//! annonce mettrait au fichier ce que la réponse dit refusé. La sauvegarde
//! automatique que l'opération a pu écrire reste à côté du fichier, et le
//! prochain `project_open` le dit (`autosave_available`).
//!
//! **Le verrou est rendu quoi qu'il arrive**, aux règles de la lecture : un
//! `project_open` refusé n'a rien ouvert, et ni la relecture ni la
//! fermeture ne partent, la fenêtre gardant sa dernière scène ; un
//! `project_open` illisible est fermé ; une fermeture qui échoue
//! l'emporte. Un serveur qui cesse de répondre est arrêté par le délai de
//! l'attache, et son verrou tombe avec lui (`client.rs`).
//!
//! **L'import d'un dépôt de fichiers suit la même session** (SV-350,
//! `import.rs`) : ses `media_import` à la place de la garde et de
//! l'opération ([`within`]).

mod reply;
pub(super) mod request;

use std::future::Future;

use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::decode::Failure;
use super::read::{self, call, close, open};
use crate::domain::{Delivery, Edit, Followed, Op, Page, ProjectPath, Said, loud_volume};

pub(super) use reply::Edited;

/// Les codes d'un refus qui suit l'écriture faite, seule la sauvegarde
/// automatique ne s'étant pas écrite : `Error::Unwritable` et
/// `Error::Json` de `ProjectService::command`, et de
/// `ProjectService::import_media`.
pub(super) const UNSAVED: [&str; 2] = ["unwritable", "json"];

/// La réponse de `media_analyze` op `loudness`, dont seule la sonie
/// intégrée se lit.
#[derive(Deserialize)]
struct Measured {
    integrated_lufs: f64,
}

/// Ce que l'écriture laisse dans la session ouverte.
pub(super) enum Step {
    /// Le serveur ne tient rien que le fichier n'ait : la relecture se
    /// fait dans la même session. Ce qui est à dire, `None` si l'écriture a
    /// abouti.
    Kept(Option<Said>),
    /// Le serveur tient, ou tient peut-être, ce que le fichier n'a pas : la
    /// session se ferme sans sauvegarder, et la relecture se fait dans une
    /// session neuve.
    Spoiled(Said),
    /// Le serveur n'est plus là.
    Lost,
}

/// Écrit `edit` dans le projet de `path`, puis le relit.
pub(super) async fn write(peer: &Peer<RoleClient>, path: &ProjectPath, edit: &Edit) -> Delivery {
    let mut followed = None;
    let delivery = within(peer, path, apply(peer, edit, &mut followed)).await;
    tracked(followed, delivery)
}

/// `delivery`, précédée de ce qu'un suivi du sujet a posé (SV-502).
pub(super) fn tracked(followed: Option<Followed>, delivery: Delivery) -> Delivery {
    match followed {
        Some(followed) => Delivery::Followed {
            followed,
            wrote: Box::new(delivery),
        },
        None => delivery,
    }
}

/// Le projet de `path` ouvert, `step` mené dans sa session, puis relu :
/// dans la même session si `step` la laisse telle que le fichier, dans une
/// session neuve sinon. `step` ne part qu'une fois l'ouverture répondue.
pub(super) async fn within(
    peer: &Peer<RoleClient>,
    path: &ProjectPath,
    step: impl Future<Output = Step>,
) -> Delivery {
    match call::<IgnoredAny>(peer, open(path)).await {
        Ok(IgnoredAny) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return failure.into(),
    }
    match step.await {
        Step::Kept(said) => wrote(said, read::reread(peer, None).await),
        Step::Spoiled(said) => wrote(Some(said), fresh(peer, path).await),
        Step::Lost => Delivery::Lost,
    }
}

/// La garde, l'opération, puis la sauvegarde si l'opération a écrit ; ce
/// qu'un suivi a posé, dans `followed`.
async fn apply(peer: &Peer<RoleClient>, edit: &Edit, followed: &mut Option<Followed>) -> Step {
    match guard(peer, edit).await {
        Ok(true) => {}
        Ok(false) => return Step::Kept(Some(Said::Stale)),
        Err(failure) => return kept(failure),
    }
    let performed = perform(peer, &edit.op).await.map(|edited| {
        let position = edited.history_position;
        *followed = edited.followed();
        position
    });
    match performed {
        Ok(0) => Step::Kept(None),
        Ok(_) => save(peer).await,
        // Illisible, l'opération a peut-être écrit.
        Err(Failure::Unexpected) => Step::Spoiled(Said::Unexpected),
        Err(Failure::Refused(refusal)) if UNSAVED.contains(&refusal.code.as_str()) => {
            Step::Spoiled(Said::Refused(refusal))
        }
        Err(failure) => kept(failure),
    }
}

/// Vrai si chaque piste de la garde, relue, porte encore les clips gardés
/// là où la scène les plaçait ; pour un rognage, sur leur piste, relue
/// entière si l'intervalle ne les rend pas.
pub(super) async fn guard(peer: &Peer<RoleClient>, edit: &Edit) -> Result<bool, Failure> {
    // Des clips qu'aucune fraction ne couvre ensemble : aucune lecture ne
    // dirait s'ils ont bougé, et rien ne s'écrit.
    let watches = edit.watches().map_err(|_| Failure::Unexpected)?;
    let mut pages = Vec::with_capacity(watches.len());
    for watch in &watches {
        pages.push(call::<Page>(peer, request::watch(watch)).await?);
    }
    for track in edit.strays(&pages) {
        pages.extend(read::track(peer, &track).await?);
    }
    Ok(edit.holds(&pages))
}

/// `timeline_edit` portant `op`, et ce qu'il rend : un rang d'historique
/// nul dit que l'opération n'a rien écrit.
pub(super) async fn perform(peer: &Peer<RoleClient>, op: &Op) -> Result<Edited, Failure> {
    let request = match op {
        Op::Normalize { clip, target, .. } => {
            let Measured { integrated_lufs } = call(peer, request::edit(op)).await?;
            let (percent, _) = loud_volume(tenths(integrated_lufs), *target);
            request::leveled(clip, percent)
        }
        // `media_import` ne rend pas de rang (SV-513) : une recette posée
        // ou réglée change le projet, que la sauvegarde suit.
        Op::Recipe(_) => {
            call::<IgnoredAny>(peer, request::edit(op)).await?;
            return Ok(Edited::written());
        }
        _ => request::edit(op),
    };
    call::<Edited>(peer, request).await
}

/// `lufs` en dixièmes, ce que le serveur a arrondi au dixième.
#[expect(
    clippy::cast_possible_truncation,
    reason = "le cast d'un flottant sature : une sonie tient dans ±1 000 LUFS"
)]
fn tenths(lufs: f64) -> i32 {
    (lufs * 10.0).round() as i32
}

/// `project_save` après une opération qui a écrit, ou un import.
pub(super) async fn save(peer: &Peer<RoleClient>) -> Step {
    match call::<IgnoredAny>(peer, request::save()).await {
        Ok(IgnoredAny) => Step::Kept(None),
        Err(failure) => failure.said().map_or(Step::Lost, Step::Spoiled),
    }
}

/// Un échec qui n'a rien écrit : la session porte ce que le fichier porte.
fn kept(failure: Failure) -> Step {
    failure
        .said()
        .map_or(Step::Lost, |said| Step::Kept(Some(said)))
}

/// La session fermée sans sauvegarde, puis le projet relu dans une session
/// neuve : ce que le fichier porte.
async fn fresh(peer: &Peer<RoleClient>, path: &ProjectPath) -> Delivery {
    match call::<IgnoredAny>(peer, close()).await {
        Ok(IgnoredAny) => read::read(peer, path).await,
        // La fenêtre ne sait plus que le verrou est rendu, et ne relit
        // rien : un second `project_open` serait refusé sur la session
        // restée ouverte.
        Err(failure) => failure.into(),
    }
}

/// La relecture qui suit une écriture, et ce que l'écriture laisse à dire.
///
/// Une relecture qui n'a pas abouti ne remplace pas ce que l'écriture
/// laisse à dire : elle se dit à côté ([`Delivery::Unread`]), sans quoi une
/// opération faite se montrerait refusée (`domain/desk.rs`). Un même refus
/// ne se dit qu'une fois : une garde refusée par `no_project` est suivie
/// d'une relecture refusée de même.
pub(super) fn wrote(said: Option<Said>, reread: Delivery) -> Delivery {
    let reread = match reread {
        Delivery::Read { scene, .. } => return Delivery::Wrote { said, scene },
        Delivery::Refused(refusal) => Said::Refused(refusal),
        Delivery::Unexpected => Said::Unexpected,
        Delivery::Moved => Said::Stale,
        other => return other,
    };
    Delivery::Unread {
        said: said.filter(|said| *said != reread),
        reread,
    }
}
