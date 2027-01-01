//! La lecture d'un projet d'un seul tenant (SV-242) : `project_open`,
//! chaque page de `timeline_inspect`, chaque page de `media_list`, puis
//! `project_close`, enchaînés ici sans rendre la main à la fenêtre. C'est
//! la lecture de l'attache enfant ; sur le serveur partagé, la fenêtre lit
//! la ressource du projet, d'une seule requête, sans ouvrir ni fermer
//! (`current.rs`, `shared.rs`).
//!
//! **Aucune image de la fenêtre pendant que le verrou est tenu.** Le
//! serveur qui ouvre un projet en prend le verrou exclusif
//! (`project/io/lock.rs`), et tant qu'il le tient, le `project_open` de
//! l'agent est refusé par `locked`. Menée appel par appel depuis le modèle,
//! la lecture attendrait une image de la fenêtre entre deux appels, et le
//! verrou serait tenu d'image en image. Elle part donc en un seul échange
//! de la file, et la fenêtre n'en voit que l'issue.
//!
//! **Le verrou est rendu quoi qu'il arrive.** Dès que `project_open` a
//! répondu, `project_close` part, que la lecture ait abouti ou non. Un
//! `project_open` dont la réponse ne se lit pas a peut-être ouvert le
//! projet : il est fermé aussi. Un `project_open` refusé n'a rien ouvert,
//! et rien n'est fermé. Une fermeture qui échoue après une lecture entière
//! l'emporte sur elle : la fenêtre ne sait plus que le verrou est rendu,
//! et ne le laisse pas croire. Après une lecture déjà en échec, c'est ce
//! premier échec qui reste montré. Un serveur qui cesse de répondre ne
//! recevrait pas `project_close` : le délai de l'attache le tient pour
//! perdu et l'arrête, et son verrou tombe avec lui (`client.rs`).
//!
//! **`invalid_cursor` n'est pas une panne** : le serveur dit que l'état a
//! changé entre deux pages. Rejouer le curseur refusé bouclerait sans fin,
//! son empreinte étant celle d'un état qui n'est plus
//! (`tools/timeline/cursor.rs` du serveur) : les pages lues sont jetées, et
//! la lecture reprend depuis la première page, sans curseur. Deux reprises
//! au plus : sous une écriture soutenue, une lecture qui reprendrait sans
//! borne ne finirait jamais, verrou tenu. Au-delà, le refus se montre tel
//! que le serveur l'écrit. En attache enfant, ce refus ne peut pas naître :
//! le serveur de la fenêtre n'a qu'elle pour client, elle n'écrit jamais
//! entre deux pages, et son verrou tient les autres serveurs hors du
//! projet. La reprise servait le serveur partagé, où l'agent écrit entre
//! deux pages de la fenêtre ; sous un agent qui écrit sans pause, aucune
//! lecture n'y aboutissait (Écarts de SV-240), et l'attache partagée lit
//! désormais la ressource du projet, d'un tenant (SV-276). La reprise
//! reste la règle de toute lecture par pages.
//!
//! **Un autre rang d'historique fait reprendre aussi.** Un curseur ne
//! garde que l'identité et la place de chaque élément, pas son contenu :
//! un rognage sans ripple ou un `slip` entre deux pages n'est pas refusé.
//! Chaque page de `timeline_inspect` redonne le rang d'historique du
//! résumé (SV-269) ; une page qui ne porte pas celui de la première a été
//! lue sur un autre état, et la lecture reprend comme sur
//! `invalid_cursor`, dans les mêmes deux reprises. Au-delà,
//! [`Failure::Moved`], que la fenêtre dit « projet modifié ». Deux trous
//! restent, ceux du rang (`domain/scene/page/rank.rs`) : une écriture au
//! palier de la profondeur, de même nature que la précédente ; un retour
//! suivi d'une écriture de même nature.
//!
//! **Une page trop lourde se redemande plus courte.** Le serveur refuse
//! une réponse de plus de 64 Kio par `response_too_large`, pour qu'on le
//! rappelle avec un `limit` plus court (ADR 0007) : cent calques de
//! quelques centaines de caractères y suffisent. La même page, au même
//! curseur, se redemande donc à moitié moins d'entrées, jusqu'à une seule ;
//! au-delà, le refus se montre. La taille réduite reste pour les pages
//! suivantes de la même lecture, qui pèsent comme celle-ci.
//!
//! **Chaque page avance.** Un curseur que la lecture a déjà suivi ne mène
//! qu'à une page déjà lue : un serveur qui le rendrait ferait tourner la
//! lecture sans fin, verrou tenu. Il fait de sa réponse une réponse qui ne
//! se lit pas, et le projet est fermé. Le serveur de `main` ne le fait pas
//! — chaque curseur y nomme un rang plus loin que le précédent —, mais la
//! fenêtre n'a pas à le croire sur parole ; le délai de l'attache
//! (`client.rs`) borne, lui, une lecture qui avancerait sans fin.
//!
//! L'écriture (`write.rs`) reprend d'ici la relecture d'une session
//! ouverte et ses règles de fermeture, et la lecture entière d'une piste,
//! que la garde d'un rognage fait sans reprise ([`track`]).

use std::collections::HashSet;

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

use super::decode::{self, Failure};
use crate::domain::{Delivery, MediaPage, Page, Paged, ProjectPath, Scene, TrackId};

/// La plus grande page que `timeline_inspect` et `media_list` admettent :
/// moins de pages, donc moins d'allers-retours sous le verrou.
pub(super) const LIMIT: u32 = 100;

/// Le code d'un curseur que l'état du serveur ne reconnaît plus
/// (ADR 0007).
const STALE: &str = "invalid_cursor";

/// Le code d'une réponse plus lourde que le serveur n'en rend (ADR 0007).
const TOO_LARGE: &str = "response_too_large";

/// Combien de fois une lecture reprend depuis la première page.
const RESTARTS: usize = 2;

/// La réponse de `project_open`. Sur `main`, elle ne porte aucun `name` :
/// le projet est ouvert, et la fenêtre reste sans titre.
#[derive(Deserialize)]
struct Opened {
    name: Option<String>,
}

/// Ce qu'une lecture entière rapporte, avant d'être assemblé.
struct Pages {
    timeline: Vec<Page>,
    media: Vec<MediaPage>,
}

/// Lit le projet de `path`, et rend la scène ou ce qui l'a empêchée.
pub(super) async fn read(peer: &Peer<RoleClient>, path: &ProjectPath) -> Delivery {
    match opened(peer, path).await {
        Ok(name) => reread(peer, name).await,
        Err(Failure::Unexpected) => abandon(peer, Failure::Unexpected).await,
        // Refusé, `project_open` n'a rien ouvert ; perdu, il n'y a plus
        // personne à qui rendre le verrou. Un appel seul ne rend jamais
        // `Moved`, qui ne naît que d'une lecture de plusieurs pages.
        Err(failure) => failure.into(),
    }
}

/// Toutes les pages du projet que la session tient ouvert, puis
/// `project_close` ; `name` est celui que l'ouverture a rendu.
pub(super) async fn reread(peer: &Peer<RoleClient>, name: Option<String>) -> Delivery {
    let read = pages(peer).await.map(|pages| (name, pages));
    if let Err(Failure::Lost) = read {
        return Delivery::Lost;
    }
    let closed = call::<IgnoredAny>(peer, close()).await.map(drop);
    finish(read, closed)
}

/// `project_close` après `failure`, que la fenêtre voit ensuite, à moins
/// que le serveur ne se perde en fermant.
pub(super) async fn abandon(peer: &Peer<RoleClient>, failure: Failure) -> Delivery {
    let closed = call::<IgnoredAny>(peer, close()).await.map(drop);
    finish(Err(failure), closed)
}

/// `project_open` sur `path`, et le nom que sa réponse porte.
pub(super) async fn opened(
    peer: &Peer<RoleClient>,
    path: &ProjectPath,
) -> Result<Option<String>, Failure> {
    call::<Opened>(peer, open(path))
        .await
        .map(|Opened { name }| name)
}

/// Ce que la fenêtre voit d'une lecture, une fois `project_close`
/// répondu.
fn finish(read: Result<(Option<String>, Pages), Failure>, closed: Result<(), Failure>) -> Delivery {
    match (read, closed) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(first), _) => first.into(),
        (Ok(_), Err(failure)) => failure.into(),
        (Ok((name, pages)), Ok(())) => assemble(name, pages),
    }
}

/// La scène que des pages lues entières font.
fn assemble(name: Option<String>, pages: Pages) -> Delivery {
    match Scene::assemble(pages.timeline, pages.media) {
        Ok(scene) => Delivery::Read { name, scene },
        // Des pages qui ne font pas une scène sont une réponse qui ne se
        // lit pas : une piste que le résumé ne porte pas.
        Err(_) => Delivery::Unexpected,
    }
}

/// Les pages de la timeline puis celles du catalogue, relues depuis la
/// première tant que l'état a changé en route, et au plus [`RESTARTS`]
/// fois.
async fn pages(peer: &Peer<RoleClient>) -> Result<Pages, Failure> {
    let mut restarts = 0;
    loop {
        match attempt(peer).await {
            Err(failure) if moved(&failure) && restarts < RESTARTS => restarts += 1,
            read => return read,
        }
    }
}

/// Vrai si `failure` dit que l'état a changé pendant la lecture : le
/// serveur a refusé un curseur, ou deux pages portent deux rangs.
fn moved(failure: &Failure) -> bool {
    match failure {
        Failure::Refused(refusal) => refusal.code == STALE,
        Failure::Moved => true,
        Failure::Unexpected | Failure::Lost => false,
    }
}

/// Une lecture de toutes les pages, depuis la première.
async fn attempt(peer: &Peer<RoleClient>) -> Result<Pages, Failure> {
    let whole = JsonObject::new();
    // Le contenu des blocs, que la fenêtre ouvre sans rien redemander
    // (SV-526).
    let contents = JsonObject::from_iter([("nested_content".to_owned(), Value::Bool(true))]);
    Ok(Pages {
        timeline: paginate(peer, "timeline_inspect", &whole).await?,
        media: paginate(peer, "media_list", &contents).await?,
    })
}

/// Toutes les pages de la piste `track`, d'une seule lecture : ce que la
/// garde d'un rognage relit d'une piste dont un clip a quitté l'intervalle
/// relu (`write.rs`). Sans reprise : un état qui bouge en route, curseur
/// refusé compris, se dit [`Failure::Moved`], « projet modifié ».
pub(super) async fn track(peer: &Peer<RoleClient>, track: &TrackId) -> Result<Vec<Page>, Failure> {
    let filter = JsonObject::from_iter([("track_id".to_owned(), Value::from(track.0.as_str()))]);
    match paginate(peer, "timeline_inspect", &filter).await {
        Err(failure) if moved(&failure) => Err(Failure::Moved),
        read => read,
    }
}

/// Chaque page de `tool` sous les arguments de `filter`, la suivante
/// nommée par le curseur de la précédente, jusqu'à celle qui n'annonce
/// plus de suite ; une page trop lourde redemandée deux fois plus courte.
///
/// [`Failure::Moved`] si une page ne porte pas le rang de la première ;
/// [`Failure::Unexpected`] si elle rend un curseur déjà suivi.
async fn paginate<P>(
    peer: &Peer<RoleClient>,
    tool: &'static str,
    filter: &JsonObject,
) -> Result<Vec<P>, Failure>
where
    P: Paged + DeserializeOwned,
{
    let mut pages: Vec<P> = Vec::new();
    let mut followed = HashSet::new();
    let mut limit = LIMIT;
    loop {
        let cursor = pages.last().and_then(Paged::next_cursor);
        let page: P = match call(peer, page(tool, filter, cursor, limit)).await {
            Err(Failure::Refused(refusal)) if refusal.code == TOO_LARGE && limit > 1 => {
                limit /= 2;
                continue;
            }
            answer => answer?,
        };
        if pages.first().is_some_and(|first| !page.same_rank(first)) {
            return Err(Failure::Moved);
        }
        if page
            .next_cursor()
            .is_some_and(|next| !followed.insert(next.to_owned()))
        {
            return Err(Failure::Unexpected);
        }
        let last = !page.continues();
        pages.push(page);
        if last {
            return Ok(pages);
        }
    }
}

/// Appelle l'outil de `request`, et lit sa réponse dans la forme `T`.
pub(super) async fn call<T: DeserializeOwned>(
    peer: &Peer<RoleClient>,
    request: CallToolRequestParams,
) -> Result<T, Failure> {
    decode::answer(peer.call_tool(request).await)
}

/// `project_open` sur le chemin, et rien d'autre.
pub(super) fn open(path: &ProjectPath) -> CallToolRequestParams {
    let arguments = JsonObject::from_iter([("path".to_owned(), Value::from(path.as_str()))]);
    CallToolRequestParams::new("project_open").with_arguments(arguments)
}

/// La page de `tool` sous `filter` qui suit `cursor`, ou la première, d'au
/// plus `limit` entrées.
fn page(
    tool: &'static str,
    filter: &JsonObject,
    cursor: Option<&str>,
    limit: u32,
) -> CallToolRequestParams {
    let mut arguments = filter.clone();
    arguments.insert("limit".to_owned(), Value::from(limit));
    if let Some(cursor) = cursor {
        arguments.insert("cursor".to_owned(), Value::from(cursor));
    }
    CallToolRequestParams::new(tool).with_arguments(arguments)
}

/// `project_close`, qui ne prend rien.
pub(super) fn close() -> CallToolRequestParams {
    CallToolRequestParams::new("project_close").with_arguments(JsonObject::new())
}
