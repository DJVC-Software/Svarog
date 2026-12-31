//! Ce que le plan retient d'un fondu, et ce qu'il en refuse.
//!
//! Chaque cas se lit sur une chaîne : la forme et l'offset de chaque
//! fondu monté, ou le message du refus. Les deux dans la même assertion,
//! pour qu'un refus qui remplace un montage se voie.
//!
//! **Toute fenêtre passe d'abord par `check_range`** ([`planned`]) : une
//! fenêtre que `compile()` refuserait ne prouve rien du plan, le plan
//! n'étant jamais atteint pour elle. À 25 i/s cela veut dire un début sur
//! la trame — les secondes rondes et les multiples de `1/25` s, non les
//! quarts ni les `1/10`.
//!
//! Ce qu'une **fenêtre** change au plan a son fichier (`windows`), ce que
//! le plan refuse d'un fondu sans matériau ou trop court le sien
//! (`refusals`) ; ce que **plusieurs** fondus font des offsets et des
//! longueurs se monte pour de bon (`compile/tests/fades/chains.rs`).

use std::error::Error as StdError;

use svarog_timeline::{Clip, Ratio, TransitionKind, Unvalidated, fixtures};

use crate::compile::tests::media::index_for;
use crate::compile::window;
use crate::domain::check_range;

use super::*;

mod refusals;
mod windows;

type TestResult = Result<(), Box<dyn StdError>>;

/// `num / den` secondes.
fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// `[start, end)` en quarts de seconde.
fn quarters(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(at(start, 4)?, at(end - start, 4)?)?)
}

/// `[start, end)` en cinquièmes de seconde : la grille des bords d'un
/// fondu de `2/5` s, et la seule de ce ticket qui tombe sur la trame à
/// 25 i/s.
fn fifths(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(at(start, 5)?, at(end - start, 5)?)?)
}

/// Ce que `timeline` planifie sur `window`, à la cadence `rate`, sur
/// l'index `media`.
///
/// La fenêtre passe d'abord par `check_range`, comme dans `compile()` :
/// un plan éprouvé sur un intervalle qu'aucun appelant ne peut demander
/// garantirait un chemin mort.
fn planned(
    timeline: &Timeline,
    window: Option<TimeRange>,
    rate: FrameRate,
    media: &MediaIndex,
) -> Result<Plan, Error> {
    let duration = timeline.duration();
    if let Some(window) = window {
        check_range(window, duration, rate)?;
    }
    let segments = timeline.segments().map_err(overflow)?;
    plan(
        timeline,
        Planning {
            pieces: window::pieces(&segments, window)?,
            rendered: window::rendered(window, duration)?,
            whole: window::rendered(None, duration)?,
            rate,
            media,
        },
    )
}

/// Les fondus de la piste d'en bas, écrits `Forme@offset`, ou le message
/// du refus.
fn read(plan: Result<Plan, Error>, track: TrackId) -> String {
    match plan {
        Ok(plan) => plan
            .fades(track)
            .iter()
            .map(|fade| format!("{:?}@{:?}", fade.kind, fade.offset))
            .collect::<Vec<_>>()
            .join(" "),
        Err(refusal) => refusal.to_string(),
    }
}

/// Le verdict de `timeline` sur `window`, à 25 i/s et sur l'index que
/// les instantanés du compilateur emploient.
fn verdict(timeline: &Timeline, window: Option<TimeRange>) -> Result<String, Box<dyn StdError>> {
    let media = index_for(timeline)?;
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    Ok(read(
        planned(timeline, window, FrameRate::FPS_25, &media),
        track,
    ))
}

/// Les clips de la première piste, par début croissant.
fn clips(timeline: &Timeline) -> Result<Vec<Clip>, Box<dyn StdError>> {
    Ok(timeline
        .tracks()
        .first()
        .ok_or("aucune piste")?
        .clips()
        .values()
        .cloned()
        .collect())
}

/// `with_transition` dont l'entrant est remplacé par `rewrite`, le fondu
/// reposé après coup — `remove_clip` emporte la transition de sa coupe.
fn with_incoming(rewrite: impl FnOnce(&mut Clip)) -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    let [_, ref mut incoming] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    rewrite(incoming);
    assert!(timeline.remove_clip(incoming.id).is_some());
    timeline.add_clip(video, incoming.clone())?;
    faded(&mut timeline, at(1, 2)?)?;
    Ok(timeline)
}

/// Repose sur la coupe de 2 s un `CrossFade` de `duration`.
fn faded(timeline: &mut Timeline, duration: Timecode) -> Result<(), Box<dyn StdError>> {
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration,
    };
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(at(2, 1)?, fade)?;
    Ok(())
}

/// `with_transition` dont le fondu dure `2/5` s : son emprise
/// `[9/5, 11/5)` a ses **deux** bords sur la trame à 25 i/s — 45 et 55 —,
/// et c'est la seule géométrie dont les fenêtres affleurantes soient
/// demandables.
fn on_the_frame_grid() -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = fixtures::with_transition()?;
    faded(&mut timeline, at(2, 5)?)?;
    Ok(timeline)
}

#[test]
fn a_fade_contained_in_the_render_is_planned_with_its_offset() -> TestResult {
    // `with_transition` : coupe en 2 s, fondu d'une demi-seconde, donc
    // emprise `[7/4, 9/4)` du domaine, que `grid.rs` cale sur
    // `[43/25, 57/25)` — 6,25 trames de demi-emprise, montées à 7 — et
    // offset `43/25`. **Avant SV-284 : `CrossFade@7/4`.**
    let timeline = fixtures::with_transition()?;
    assert_eq!(verdict(&timeline, None)?, "CrossFade@43/25");
    Ok(())
}

#[test]
fn a_footprint_that_leaves_the_timeline_does_not_name_a_window() -> TestResult {
    // `set_transition` refuse une durée plus longue que le plus court des
    // deux clips ; un fichier relu sans ses règles la porte, et la
    // relecture ne fait que la **rapporter** (`project/src/io/load.rs`).
    // Elle arrive donc jusqu'ici, et le refus doit dire ce qu'il en est —
    // un fondu plus long que ses clips — au lieu de renvoyer le monteur
    // vers la borne d'un intervalle qu'il n'a pas donné.
    let timeline = beyond_the_timeline()?;
    let refused = "transition en 2/1 s : son emprise sort de la timeline";
    assert_eq!(verdict(&timeline, None)?, refused);
    // Et sous une fenêtre qui contiendrait l'emprise si la timeline
    // l'avait : c'est toujours la timeline qu'on nomme.
    assert_eq!(verdict(&timeline, Some(quarters(0, 20)?))?, refused);
    Ok(())
}

/// `with_transition` relu **sans ses règles**, son fondu porté à 5 s :
/// l'emprise devient `[-1/2, 9/2)` et sort de la timeline par la gauche.
/// C'est le seul chemin par lequel un tel état entre dans le domaine, et
/// c'est celui qu'un fichier emprunte.
fn beyond_the_timeline() -> Result<Timeline, Box<dyn StdError>> {
    let written = serde_json::to_string(&fixtures::with_transition()?)?;
    let broken = written.replace(
        r#""kind":"CrossFade","duration":"1/2""#,
        r#""kind":"CrossFade","duration":"5/1""#,
    );
    assert_ne!(broken, written, "la transition écrite n'a pas été trouvée");
    let relu: Unvalidated = serde_json::from_str(&broken)?;
    let timeline = Timeline::try_from(relu)?;
    assert_eq!(
        timeline.validate().len(),
        1,
        "la relecture rapporte la violation sans la corriger"
    );
    Ok(timeline)
}

#[test]
fn a_muted_track_plans_no_fade() -> TestResult {
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    timeline.track_mut(video).ok_or("piste absente")?.muted = true;
    assert_eq!(verdict(&timeline, None)?, "");
    Ok(())
}

#[test]
fn a_cut_no_piece_starts_on_plans_no_fade() -> TestResult {
    // Les deux clips désactivés : la coupe n'est plus une borne de
    // segment, la piste est un trou d'un seul tenant, et il n'y a rien à
    // mélanger. Un seul des deux désactivé, en revanche, garde la coupe
    // et le fondu se monte depuis ou vers le noir.
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    let [ref first, ref second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let mut off = first.clone();
    off.enabled = false;
    assert!(timeline.remove_clip(off.id).is_some());
    timeline.add_clip(video, off.clone())?;
    faded(&mut timeline, at(1, 2)?)?;
    // **Avant SV-284 : `CrossFade@7/4`.**
    assert_eq!(
        verdict(&timeline, None)?,
        "CrossFade@43/25",
        "le sortant désactivé est un trou, qui a toutes les poignées"
    );
    let mut off = second.clone();
    off.enabled = false;
    assert!(timeline.remove_clip(off.id).is_some());
    timeline.add_clip(video, off.clone())?;
    faded(&mut timeline, at(1, 2)?)?;
    assert_eq!(verdict(&timeline, None)?, "");
    Ok(())
}

#[test]
fn a_timeline_without_a_transition_plans_nothing() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    assert_eq!(verdict(&timeline, None)?, "");
    assert_eq!(verdict(&timeline, Some(quarters(0, 8)?))?, "");
    Ok(())
}
