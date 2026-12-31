//! La réponse assemblée : le résumé en tête, les quatre listes d'une page,
//! et la mesure de ce que tout cela pèse.
//!
//! Le résumé porte la durée totale, la cadence et la résolution du projet,
//! puis, par piste, son état — muette, verrouillée — et ce que le filtre
//! retient — pas ce que la page montre : l'agent sait ainsi ce qu'il lui
//! reste à lire avant de recopier `next_cursor`. La somme des comptes d'un
//! résumé est la longueur de la suite paginée.
//!
//! Une piste guide (SV-485) le dit, `guide: true`, et donne le passage à
//! choisir dans l'application, `guide_passage` (`passage`).
//!
//! La cadence et l'état d'une piste sont au résumé parce qu'une interface
//! les dessine sans les inventer (SV-268) : une grille de trames lue du
//! serveur plutôt qu'écrite à 24 dans son code, un glissé qui ne part pas
//! sur la piste qui le refuserait en `track_locked`.
//!
//! La taille est mesurée, jamais estimée : une page pleine tient sous les
//! 64 Kio de l'ADR 0007 par la borne du `limit`, et ce qu'aucune borne ne
//! prévoit — mille pistes dans un résumé, cent calques de deux mille
//! caractères — est refusé par `response_too_large`, jamais tronqué. Une
//! réponse tronquée est une réponse fausse que l'agent lit comme complète.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use svarog_timeline::{LinkGroup, Timeline, TimelineSettings, Track, TrackId};

use crate::error::adapter::RESPONSE_TOO_LARGE;
use crate::error::{ToolError, text, tool_error};
use crate::tools::time;

use super::entries::{Entry, Filter};
use super::items;

/// Le plafond d'une réponse d'outil : 65 536 octets de JSON (ADR 0007).
const BUDGET: usize = 64 * 1024;

/// Le résumé en tête : durée totale, cadence et résolution, puis chaque
/// piste retenue avec son état et ce que le filtre y garde.
pub(super) fn summary(
    timeline: &Timeline,
    filter: &Filter,
    entries: &[Entry<'_>],
) -> Map<String, Value> {
    let counts = counted(entries);
    let tracks: Vec<Value> = timeline
        .tracks()
        .iter()
        .filter(|track| filter.track.is_none_or(|only| only == track.id()))
        .map(|track| {
            let (clips, layers) = counts.get(&track.id()).copied().unwrap_or_default();
            let mut written = json!({
                "track_id": text(track.id()),
                "kind": items::kind(track.kind()),
                "name": track.name,
                "muted": track.muted,
                "locked": track.locked,
                "volume": track.volume,
                "solo": track.solo,
                "synthetic": track.synthetic,
                "pan": track.pan,
                // L'identifiant en chaîne décimale, comme tous ceux d'une
                // réponse (ADR 0007), et non l'entier du fichier.
                "duck": track.duck.map(|duck| json!({
                    "under": text(duck.under),
                    "depth": duck.depth,
                })),
                "clip_count": clips,
                "layer_count": layers,
                "guide": track.guide,
            });
            if let Some(passage) = passage(timeline, track) {
                written["guide_passage"] = passage;
            }
            written
        })
        .collect();
    let mut fields = Map::new();
    time::write(&mut fields, "duration", timeline.duration());
    settings(&mut fields, timeline.settings());
    // Tu sans master : la page d'un projet qui n'en a pas reste la même.
    if !timeline.master().is_off() {
        let master = crate::tools::audio::written(timeline.master());
        fields.insert("master".to_owned(), master);
    }
    fields.insert("tracks".to_owned(), Value::Array(tracks));
    fields
}

/// Le passage que la piste guide `track` demande dans l'application :
/// l'instant exact du son, sa forme `m:ss.d`, et la phrase à recopier ;
/// `null` dedans pour un clip guide posé plus loin que sa source n'a de
/// son avant lui. Aucun hors guide, ou sans clip actif.
fn passage(timeline: &Timeline, track: &Track) -> Option<Value> {
    if !track.guide || !track.clips().values().any(|clip| clip.enabled) {
        return None;
    }
    // Un débordement n'arrive qu'à des instants que `Timecode` tient à
    // peine : le passage se tait, la page reste servie.
    let found = timeline.guide_passage(track).ok().flatten();
    Some(found.map_or_else(
        || json!({ "at": null, "says": LATE }),
        |passage| {
            let mut fields = Map::new();
            time::write(&mut fields, "at", passage.start());
            fields.insert("shown".to_owned(), json!(passage.to_string()));
            fields.insert("says".to_owned(), json!(passage.sentence()));
            Value::Object(fields)
        },
    ))
}

/// Ce que `guide_passage` dit d'un clip guide posé trop loin.
const LATE: &str = "le clip guide commence plus loin dans la vidéo que dans son son : \
                    l'application le jouerait dès 0:00 ; pose-le plus tôt ou rogne son début";

/// La cadence et la résolution du projet, fixées à sa création.
///
/// La cadence est la fraction que le domaine tient, `"24000/1001"` et
/// jamais `23.976`, sans `_display` : ce n'est pas un temps (ADR 0007
/// § Temps). La résolution a la forme du paramètre de `project_new`.
fn settings(fields: &mut Map<String, Value>, settings: TimelineSettings) {
    let (width, height) = settings.resolution();
    fields.insert("frame_rate".to_owned(), json!(settings.frame_rate()));
    fields.insert(
        "resolution".to_owned(),
        json!({ "width": width, "height": height }),
    );
}

/// Les quatre listes de la page, chacune dans l'ordre de la suite.
///
/// `timeline` est celle dont la page est une tranche : le groupe de liens
/// d'un clip n'est pas sur le clip, il est dans les liens de la timeline.
///
/// # Errors
///
/// Celle du domaine si un clip de la page n'a pas d'intervalle sur sa
/// piste ([`items::clip`]).
pub(super) fn listed(
    timeline: &Timeline,
    page: &[Entry<'_>],
) -> Result<Map<String, Value>, ToolError> {
    let (mut clips, mut layers) = (Vec::new(), Vec::new());
    let (mut transitions, mut markers) = (Vec::new(), Vec::new());
    for entry in page {
        match entry {
            Entry::Clip(track, clip) => {
                let group = timeline.link_of(clip.id).map(LinkGroup::id);
                clips.push(items::clip(*track, clip, group)?);
            }
            Entry::Layer(track, layer) => layers.push(items::layer(*track, layer)),
            Entry::Transition(track, at, transition) => {
                transitions.push(items::transition(*track, *at, transition));
            }
            Entry::Marker(marker) => markers.push(items::marker(marker)),
        }
    }
    Ok(Map::from_iter([
        ("clips".to_owned(), Value::Array(clips)),
        ("layers".to_owned(), Value::Array(layers)),
        ("transitions".to_owned(), Value::Array(transitions)),
        ("markers".to_owned(), Value::Array(markers)),
    ]))
}

/// La réponse, une fois pesée.
///
/// # Errors
///
/// `response_too_large` si son JSON dépasse les 64 Kio de l'ADR 0007 ; les
/// détails portent ce qu'elle pèse, pour que l'agent rappelle l'outil avec
/// un `limit` plus court.
pub(super) fn measured(fields: Map<String, Value>) -> Result<Value, ToolError> {
    let response = Value::Object(fields);
    // Écrire une `Value` n'échoue pas ; si cela arrivait, la réponse ne
    // serait de toute façon pas servie, et le refus le dit.
    let bytes = serde_json::to_vec(&response).map_or(usize::MAX, |json| json.len());
    if bytes > BUDGET {
        return Err(tool_error(
            RESPONSE_TOO_LARGE,
            format!("réponse de {bytes} octets, au-delà des {BUDGET} admis"),
        )
        .with_details(json!({ "bytes": bytes, "maximum": BUDGET })));
    }
    Ok(response)
}

/// Combien de clips et de calques la suite retient par piste.
fn counted(entries: &[Entry<'_>]) -> BTreeMap<TrackId, (usize, usize)> {
    let mut counts: BTreeMap<TrackId, (usize, usize)> = BTreeMap::new();
    for entry in entries {
        match entry {
            Entry::Clip(track, _) => counts.entry(*track).or_default().0 += 1,
            Entry::Layer(track, _) => counts.entry(*track).or_default().1 += 1,
            Entry::Transition(..) | Entry::Marker(_) => {}
        }
    }
    counts
}
