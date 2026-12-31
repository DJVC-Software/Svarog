//! La suite que `timeline_inspect` pagine : tout ce que le filtre retient,
//! dans un ordre total que deux appels sur le même état redonnent identique.
//!
//! Une page est une tranche de cette suite, et son curseur un rang dedans :
//! l'ordre doit donc être celui du domaine, non celui d'un parcours à nous.
//! Les clips d'abord, piste par piste dans l'ordre d'empilement et par
//! instant de début sur chacune ; puis les calques, puis les transitions,
//! par les mêmes deux clés ; les marqueurs en dernier, par position — ils
//! n'appartiennent à aucune piste, et une piste nommée les écarte.
//!
//! Un clip désactivé occupe sa place comme un autre (`timeline/query.rs`) :
//! l'agent lit l'état, ce n'est pas le rendu qui choisit.

use svarog_timeline::{
    Clip, Marker, TextLayer, TimeRange, Timecode, Timeline, Track, TrackId, Transition,
};

/// Un élément de la suite paginée.
pub(super) enum Entry<'a> {
    /// Un clip et la piste qui le porte.
    Clip(TrackId, &'a Clip),
    /// Un calque texte et sa piste.
    Layer(TrackId, &'a TextLayer),
    /// Une transition, sa piste et l'instant de sa coupe.
    Transition(TrackId, Timecode, &'a Transition),
    /// Un marqueur de la timeline.
    Marker(&'a Marker),
}

/// Ce que l'appel demande de lire : une piste, un intervalle, ou tout.
pub(super) struct Filter {
    /// La seule piste lue ; toutes si absente.
    pub(super) track: Option<TrackId>,
    /// L'intervalle lu ; toute la timeline si absent.
    pub(super) range: Option<TimeRange>,
}

/// La suite entière, filtre appliqué.
///
/// Elle est construite en entier à chaque appel, y compris pour une page du
/// milieu : le rang d'un curseur ne veut rien dire sans la suite qui le
/// porte, et c'est aussi elle qui donne le résumé et l'empreinte. O(n) sur
/// ce que le filtre retient.
pub(super) fn sequence<'a>(timeline: &'a Timeline, filter: &Filter) -> Vec<Entry<'a>> {
    let tracks: Vec<&Track> = timeline
        .tracks()
        .iter()
        .filter(|track| filter.track.is_none_or(|only| only == track.id()))
        .collect();
    let mut entries = Vec::new();
    for track in &tracks {
        clips(track, filter, &mut entries);
    }
    for track in &tracks {
        layers(track, filter, &mut entries);
    }
    for track in &tracks {
        transitions(track, filter, &mut entries);
    }
    if filter.track.is_none() {
        markers(timeline, filter, &mut entries);
    }
    entries
}

/// Les clips de la piste, par instant de début.
fn clips<'a>(track: &'a Track, filter: &Filter, into: &mut Vec<Entry<'a>>) {
    let id = track.id();
    match filter.range {
        // `clips_in` rend ceux qui partagent un instant avec l'intervalle,
        // dans le même ordre : un clip à cheval sur une borne en est.
        Some(range) => into.extend(track.clips_in(range).map(|clip| Entry::Clip(id, clip))),
        None => into.extend(track.clips().values().map(|clip| Entry::Clip(id, clip))),
    }
}

/// Les calques de la piste, par instant de début ; vide hors d'une piste
/// `Text`.
///
/// `Track` n'a pas de lecture par intervalle des calques comme `clips_in`
/// en est une des clips : la boucle est donc ici, mais la règle qu'elle
/// applique est celle du domaine, `TimeRange::overlaps`.
fn layers<'a>(track: &'a Track, filter: &Filter, into: &mut Vec<Entry<'a>>) {
    let id = track.id();
    into.extend(
        track
            .layers()
            .filter(|layer| {
                filter
                    .range
                    .is_none_or(|range| layer.range.overlaps(&range))
            })
            .map(|layer| Entry::Layer(id, layer)),
    );
}

/// Les transitions de la piste, par instant de coupe.
///
/// Une transition est retenue sur sa coupe, et non sur les instants qu'elle
/// mélange de part et d'autre : c'est la coupe qui la nomme, et c'est elle
/// que l'agent recopie dans un paramètre.
fn transitions<'a>(track: &'a Track, filter: &Filter, into: &mut Vec<Entry<'a>>) {
    let id = track.id();
    into.extend(
        track
            .transitions()
            .iter()
            .filter(|(at, _)| filter.range.is_none_or(|range| range.contains(**at)))
            .map(|(at, transition)| Entry::Transition(id, *at, transition)),
    );
}

/// Les marqueurs de la timeline, par position.
fn markers<'a>(timeline: &'a Timeline, filter: &Filter, into: &mut Vec<Entry<'a>>) {
    into.extend(
        timeline
            .markers()
            .iter()
            .filter(|marker| filter.range.is_none_or(|range| range.contains(marker.at)))
            .map(Entry::Marker),
    );
}
