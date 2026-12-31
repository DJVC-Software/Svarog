//! Un fondu qu'OTIO écrit et que le montage ne porte pas : **nommé**, jamais un
//! refus du fichier entier.
//!
//! Les deux formes qu'un logiciel de montage écrit tous les jours et que le
//! domaine ne peut pas porter : une transition en **tête** de piste — le fondu
//! d'entrée depuis le noir — et une transition suivie d'un **trou** — le fondu
//! de sortie vers le noir. OTIO les prévoit explicitement
//! (`NeighborGapPolicy.around_transitions`) ; le montage n'a de transition que
//! sur une coupe, entre un clip qui finit et un clip qui commence
//! (`Track::set_transition`). Monter la piste avec ces fondus refusait **tout**
//! le montage pour un seul fondu.
//!
//! Le troisième cas est de la même famille et vient du même endroit : un fondu
//! plus long que le plus court de ses deux clips. Le domaine le refuse aussi, et
//! cette lecture ne recopie ni l'une ni l'autre de ses deux règles — elle lui
//! demande de poser chaque fondu et rapporte ce qu'il répond.
//!
//! Tous les attendus sont recopiés à la main, la règle violée comprise.

use svarog_timeline::{Error as TimelineError, Timeline, TrackId, Transition, TransitionKind};

use super::*;

/// L'endroit du fondu dans le document, quand il est le premier enfant.
const FIRST: &str = "tracks.children[0].children[0]";

/// L'endroit du fondu quand il est le deuxième enfant.
const SECOND: &str = "tracks.children[0].children[1]";

/// Un clip d'identifiant `id` jouant `duration` images du média `media`.
fn plan(id: u64, media: u64, duration: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Clip.1","metadata":{{"svarog":{{"id":{id},"media":{media},
        "speed":"1/1"}}}},"name":"média {media}","source_range":{},"effects":[],
        "markers":[],"enabled":true,"media_reference":{{"OTIO_SCHEMA":"MissingReference.1",
        "metadata":{{}},"name":"","available_range":null}}}}"#,
        range(0, duration)
    )
}

/// Un fondu enchaîné mordant `before` et `after` images de chaque côté de sa
/// coupe : sa durée est leur somme.
fn fade(before: i64, after: i64) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Transition.1","metadata":{{"svarog":{{"kind":"CrossFade"}}}},
        "name":"","transition_type":"SMPTE_Dissolve","in_offset":{},"out_offset":{}}}"#,
        images(before),
        images(after)
    )
}

/// Le document entier : une seule piste vidéo, qui porte `children`.
fn one_track(children: &[String]) -> String {
    format!(
        r#"{{"OTIO_SCHEMA":"Timeline.1","metadata":{{"svarog":{{"schema_version":1,
        "settings":{{"frame_rate":"25/1","resolution":[1920,1080],"time_base":48000}}}}}},
        "name":"Référence","global_start_time":null,
        "tracks":{{"OTIO_SCHEMA":"Stack.1","metadata":{{}},"name":"tracks",
        "source_range":null,"effects":[],"markers":[],"enabled":true,"children":[{}]}}}}"#,
        track(r#"{"id":0,"kind":"Video","locked":false}"#, children)
    )
}

/// L'identifiant de la seule piste du document, recopié de sa métadonnée.
fn only_track() -> Result<TrackId, Box<dyn StdError>> {
    Ok(serde_json::from_str("0")?)
}

/// Le montage relu de ces enfants, et ce que la lecture a laissé.
fn read(children: &[String]) -> Result<(Timeline, Vec<Dropped>), Box<dyn StdError>> {
    let (report, _) = imported(&one_track(children))?;
    Ok((report.project.timeline, report.dropped))
}

/// La transition posée sur la coupe `at` de la seule piste du montage.
fn on_cut(timeline: &Timeline, at: Timecode) -> Option<Transition> {
    let track = timeline.tracks().first()?;
    track.transition_at(at).copied()
}

/// Un fondu d'entrée depuis le noir : la transition ouvre la piste, aucun clip
/// ne finit à zéro. Le montage entre sans elle, et le rapport la nomme avec la
/// règle que le domaine a opposée.
///
/// Tombe sur : monter la piste avec ses fondus — le fichier entier était alors
/// refusé, et un fondu d'entrée est la forme normale d'un début de montage.
#[test]
fn a_fade_in_from_black_is_named_and_the_montage_enters() -> TestResult {
    let (timeline, dropped) = read(&[fade(6, 6), plan(1, 2, 25)])?;
    let track = timeline.tracks().first().ok_or("aucune piste")?;
    assert_eq!(track.clips().len(), 1);
    assert_eq!(on_cut(&timeline, Timecode::ZERO), None);
    assert_eq!(
        dropped,
        vec![Dropped {
            at: FIRST.to_owned(),
            kind: DroppedKind::Fade {
                source: TimelineError::NoCutAt {
                    track: only_track()?,
                    at: Timecode::ZERO,
                },
            },
        }]
    );
    Ok(())
}

/// Un fondu de sortie vers le noir : le clip finit à une seconde, la transition
/// vise cette coupe, et c'est un trou qui suit — aucun clip n'y commence.
#[test]
fn a_fade_to_black_before_a_gap_is_named_and_the_montage_enters() -> TestResult {
    let (timeline, dropped) = read(&[plan(1, 2, 25), fade(6, 6), gap()])?;
    let cut = Timecode::new(1, 1)?;
    assert_eq!(on_cut(&timeline, cut), None);
    assert_eq!(
        dropped,
        vec![Dropped {
            at: SECOND.to_owned(),
            kind: DroppedKind::Fade {
                source: TimelineError::NoCutAt {
                    track: only_track()?,
                    at: cut,
                },
            },
        }]
    );
    Ok(())
}

/// Un fondu plus long que le plus court de ses deux clips : le premier clip dure
/// une seconde, le fondu 2 s, et le domaine ramène la plus longue durée possible
/// à **1 s, écrite à la main**. La coupe reste, sans fondu.
#[test]
fn a_fade_longer_than_the_shorter_of_its_clips_is_named() -> TestResult {
    let (timeline, dropped) = read(&[plan(1, 2, 25), fade(25, 25), plan(3, 4, 50)])?;
    let cut = Timecode::new(1, 1)?;
    assert_eq!(on_cut(&timeline, cut), None);
    assert_eq!(
        dropped,
        vec![Dropped {
            at: SECOND.to_owned(),
            kind: DroppedKind::Fade {
                source: TimelineError::TransitionTooLong {
                    at: cut,
                    max: Timecode::new(1, 1)?,
                },
            },
        }]
    );
    Ok(())
}

/// Un fondu **entre deux clips** est porté, et c'est ce que la correction ne
/// doit pas perdre : 6 + 6 images à 25 par seconde font `12/25` s, recopié à la
/// main, sur la coupe d'une seconde.
#[test]
fn a_fade_between_two_clips_is_carried() -> TestResult {
    let (timeline, dropped) = read(&[plan(1, 2, 25), fade(6, 6), plan(3, 4, 25)])?;
    let carried = on_cut(&timeline, Timecode::new(1, 1)?).ok_or("aucun fondu sur la coupe")?;
    assert_eq!(carried.kind, TransitionKind::CrossFade);
    assert_eq!(carried.duration, Timecode::new(12, 25)?);
    assert_eq!(dropped, Vec::new());
    Ok(())
}
