//! La coupe à la tête de lecture, et la scène sur laquelle chaque geste
//! s'éprouve (`grip/tests`).
//!
//! La scène est celle du projet de test, lue de sa page relevée
//! (`scene/tests/test-100.json`) : sur V1, la piste 4, plan1 (clip 6) en
//! [0, 3), plan2 (clip 7) en [3, 6), plan3 (clip 8) en [6, 9), des fondus
//! en 3 s et 6 s ; sur Voix, la piste 5, la voix (clip 9) en [1, 11) ; à
//! 24 i/s. Le projet n'a ni verrou ni lien : les épreuves les écrivent
//! dans la page, à la main, comme le serveur les rendrait. Chaque attendu
//! est écrit en secondes depuis ces nombres, jamais tiré du code éprouvé.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{Edge, TimeRange, Timecode};

use super::*;
use crate::domain::{Page, Viewport};

mod copy;
mod fades;
mod guard;
mod mixing;
mod montage;
mod shape;
pub(in crate::domain) mod title;

pub(in crate::domain) type TestResult = Result<(), Box<dyn StdError>>;

const TEST_100: &str = include_str!("../scene/tests/test-100.json");
const TEST_MEDIA: &str = include_str!("../scene/tests/test-media.json");

/// La scène du projet de test, sa page retouchée par `edit`.
pub(in crate::domain) fn scene(edit: impl FnOnce(&mut Value)) -> Result<Scene, Box<dyn StdError>> {
    let mut reply: Value = serde_json::from_str(TEST_100)?;
    edit(&mut reply);
    let page: Page = serde_json::from_value(reply)?;
    let media = serde_json::from_str(TEST_MEDIA)?;
    Ok(Scene::assemble(vec![page], vec![media])?)
}

/// La piste de rang `track` dans la page verrouillée : 0 pour V1, 1 pour
/// Voix.
pub(in crate::domain) fn lock(reply: &mut Value, track: usize) {
    reply["tracks"][track]["locked"] = Value::from(true);
}

/// Les clips de rang `clips` dans la page liés dans le groupe 17 : 0 pour
/// plan1, 1 pour plan2, 2 pour plan3, 3 pour la voix.
pub(in crate::domain) fn link(reply: &mut Value, clips: &[usize]) {
    for &clip in clips {
        reply["clips"][clip]["link_group_id"] = Value::from("17");
    }
}

/// Une troisième piste, vide et ouverte, V2, la piste 10, sous les deux
/// autres.
pub(in crate::domain) fn add_v2(reply: &mut Value) {
    let v2 = json!({
        "clip_count": 0,
        "kind": "video",
        "layer_count": 0,
        "locked": false,
        "muted": false,
        "name": "V2",
        "track_id": "10"
    });
    if let Some(tracks) = reply["tracks"].as_array_mut() {
        tracks.push(v2);
    }
}

pub(in crate::domain) fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

pub(in crate::domain) fn clip(id: &str) -> ItemId {
    ItemId(id.to_owned())
}

pub(in crate::domain) fn track(id: &str) -> TrackId {
    TrackId(id.to_owned())
}

/// Le clip `id` sur la piste `on`, en `[start, end)`.
pub(in crate::domain) fn placed(
    on: &str,
    id: &str,
    start: Timecode,
    end: Timecode,
) -> Result<Placed, Box<dyn StdError>> {
    Ok(Placed {
        track: track(on),
        clip: clip(id),
        span: TimeRange::new(start, end.checked_sub(start)?)?,
    })
}

/// Plan3 tel que la scène le place.
pub(in crate::domain) fn plan3() -> Result<Placed, Box<dyn StdError>> {
    placed("4", "8", at(6, 1)?, at(9, 1)?)
}

/// La voix telle que la scène la place.
pub(in crate::domain) fn voice() -> Result<Placed, Box<dyn StdError>> {
    placed("5", "9", at(1, 1)?, at(11, 1)?)
}

/// Les quatre valeurs du clip `placed`, lu dans son média depuis `from`, à
/// vitesse 1.
pub(in crate::domain) fn times(
    placed: &Placed,
    from: Timecode,
) -> Result<Times, Box<dyn StdError>> {
    Ok(Times {
        span: placed.span,
        source: TimeRange::new(from, placed.span.duration())?,
    })
}

/// Ce qu'un rognage de plan3 a lu de lui, en [6, 9), lu dans son média
/// depuis 1/2 s, et de `links`.
pub(in crate::domain) fn seen_plan3(
    links: Vec<(ItemId, Times)>,
) -> Result<Seen, Box<dyn StdError>> {
    Ok(Seen {
        clip: times(&plan3()?, at(1, 2)?)?,
        links,
    })
}

/// La voix, en [1, 11), lue dans son média depuis zéro, nommée comme un
/// membre.
pub(in crate::domain) fn voice_seen() -> Result<(ItemId, Times), Box<dyn StdError>> {
    Ok((clip("9"), times(&voice()?, Timecode::ZERO)?))
}

/// La coupe de plan3 en `at`, sur V1, gardée sur plan3.
fn split_plan3(at: Timecode) -> Result<Edit, Box<dyn StdError>> {
    Ok(Edit {
        op: Op::Split {
            track: track("4"),
            at,
        },
        guard: vec![plan3()?],
    })
}

/// La tête de lecture en 15/2 s, dans plan3, le coupe là. Sur son début,
/// 6 s, ou sur sa fin, 9 s, la coupe part aussi : le serveur la refuse en
/// `at_boundary`, et c'est ce refus que la fenêtre montre. Hors de plan3,
/// en 5 s dans plan2 ou en 10 s après lui, rien : la coupe nommerait plan2,
/// ou aucun clip. Un clip que la scène ne porte pas ne se coupe pas.
///
/// Les mutations qu'il tue : l'intervalle ouvert au début ou à la fin, qui
/// tait la coupe sur une borne au lieu de la laisser juger ; hors de
/// l'intervalle, la coupe proposée, qui couperait plan2 ; la piste d'un
/// autre clip que le clip coupé.
#[test]
fn the_playhead_on_or_inside_the_clip_proposes_the_cut() -> TestResult {
    let scene = scene(|_| {})?;
    for touched in [at(6, 1)?, at(15, 2)?, at(9, 1)?] {
        let cut = Some(split_plan3(touched)?);
        assert_eq!(Edit::split(&scene, &clip("8"), touched), cut);
    }
    for outside in [at(5, 1)?, at(10, 1)?] {
        assert_eq!(
            Edit::split(&scene, &clip("8"), outside),
            None,
            "{outside:?}"
        );
    }
    assert_eq!(Edit::split(&scene, &clip("99"), at(15, 2)?), None);
    Ok(())
}

/// Plan3 lié à la voix : la coupe garde les deux, que le serveur coupe au
/// même instant. V1 verrouillée, ou Voix seule, et rien ne se coupe : le
/// serveur refuserait en `track_locked`.
///
/// Les mutations qu'il tue, dans `edit/party.rs` : le verrou de la piste
/// du clip non lu ; celui d'un membre non lu ; les membres absents de la
/// garde.
#[test]
fn a_split_on_a_locked_track_or_member_sends_nothing() -> TestResult {
    let linked = scene(|reply| link(reply, &[2, 3]))?;
    let both = Edit {
        op: Op::Split {
            track: track("4"),
            at: at(15, 2)?,
        },
        guard: vec![plan3()?, voice()?],
    };
    assert_eq!(Edit::split(&linked, &clip("8"), at(15, 2)?), Some(both));
    let own = scene(|reply| lock(reply, 0))?;
    let member = scene(|reply| {
        link(reply, &[2, 3]);
        lock(reply, 1);
    })?;
    for locked in [own, member] {
        assert_eq!(Edit::split(&locked, &clip("8"), at(15, 2)?), None);
    }
    Ok(())
}

/// La vue par défaut, la tête de lecture en `playhead`.
fn stage(playhead: Timecode) -> Stage {
    Stage {
        view: Viewport::default(),
        playhead,
        beats: std::sync::Arc::default(),
    }
}

/// La coupe de toutes les pistes en `at`, sans garde.
fn cut_all(at: Timecode) -> Edit {
    Edit {
        op: Op::SplitAll { at },
        guard: Vec::new(),
    }
}

/// La tête de lecture en 63/10 s, 151,2 trames à 24 i/s : la coupe de
/// toutes les pistes part en 151/24, la trame la plus proche ; en 15/2 s,
/// déjà sur la trame 180, elle part là. Sans garde : l'instant est la tête
/// de lecture, pas un clip lu ; V1 verrouillée, sans lien, n'y change rien,
/// le serveur la laissant de lui-même.
///
/// La mutation qu'il tue : la tête de lecture envoyée telle quelle, que le
/// serveur refuserait hors trame (`off_frame`).
#[test]
fn split_all_cuts_at_the_frame_nearest_the_playhead() -> TestResult {
    let locked = scene(|reply| lock(reply, 0))?;
    for (playhead, at) in [(at(63, 10)?, at(151, 24)?), (at(15, 2)?, at(15, 2)?)] {
        assert_eq!(
            Edit::split_all(&locked, &stage(playhead)),
            Some(cut_all(at))
        );
    }
    Ok(())
}

/// Plan1 lié à la voix, Voix verrouillée : en 3/2 s, la coupe de toutes
/// les pistes traverse plan1 sur V1, que le serveur couperait avec la voix
/// sur sa piste verrouillée, et rien ne part ; en 15/2 s, elle ne traverse
/// sur V1 que plan3, sans lien, et part. Plan3 lié à la voix, V1
/// verrouillée : en 15/2 s, la voix, sur sa piste ouverte, entraînerait
/// plan3, et rien ne part.
///
/// La mutation qu'il tue, dans `edit.rs` : les clips traversés jamais
/// pris, où la coupe part en 3/2 s, et le serveur coupe la voix sur sa
/// piste verrouillée.
#[test]
fn split_all_sends_nothing_when_a_crossed_clip_has_a_member_on_a_locked_track() -> TestResult {
    let voice_locked = scene(|reply| {
        link(reply, &[0, 3]);
        lock(reply, 1);
    })?;
    assert_eq!(Edit::split_all(&voice_locked, &stage(at(3, 2)?)), None);
    let in_plan3 = at(15, 2)?;
    let cut = Some(cut_all(in_plan3));
    assert_eq!(Edit::split_all(&voice_locked, &stage(in_plan3)), cut);
    let v1_locked = scene(|reply| {
        link(reply, &[2, 3]);
        lock(reply, 0);
    })?;
    assert_eq!(Edit::split_all(&v1_locked, &stage(in_plan3)), None);
    Ok(())
}
