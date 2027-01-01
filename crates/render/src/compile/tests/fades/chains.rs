//! Plusieurs fondus sur la même piste : la chaîne de `xfade` qu'ils
//! construisent, les offsets qu'ils portent, et l'invariant dont dépend
//! la durée du rendu.
//!
//! **Ce que rien ne tenait avant ce fichier.** Tous les `set_transition`
//! du dépôt posaient **un** fondu, si bien que `fades.len() == 1`
//! partout : l'étiquette intermédiaire de `video.rs` — celle qu'écrit un
//! repli qui n'est pas le dernier — et la seconde itération
//! d'`audio.rs` n'étaient jamais exécutées, et l'affirmation centrale du
//! module (« aucun cumul d'un fondu au suivant ») n'était que de la
//! prose.
//!
//! **L'invariant, écrit comme une assertion.** `xfade` rend
//! `offset + durée(second flux)` et `acrossfade` rend `a + b − d` : les
//! deux ne coïncident que si `offset = a − d`, où `a` est la longueur du
//! flux de **gauche**, poignées comprises. Le test le vérifie rang par
//! rang, avec et sans fenêtre, et finit par la seule conséquence qui se
//! voie à l'œil : la longueur rendue **est** celle de l'intervalle
//! demandé.
//!
//! La géométrie : trois clips de 2 s bout à bout — `[0, 2)`, `[2, 4)`,
//! `[4, 6)` —, chacun lisant sa source depuis 1 s, et **deux durées
//! différentes** sur les deux coupes : `1/2` s en 2 s, `2/5` s en 4 s.
//! Deux durées égales laisseraient passer un offset qui aurait cumulé la
//! précédente.

use svarog_media::MediaIndex;
use svarog_timeline::{FrameRate, MediaId, TrackId};

use crate::compile::transitions::{Fade, Plan, Planning, plan};
use crate::compile::{fade, window};

use super::*;

/// Un fondu d'une demi-seconde sur la coupe à 2 s, de 2/5 s sur celle
/// à 4 s.
fn fade_cuts(timeline: &mut Timeline, video: TrackId) -> Result<(), Box<dyn StdError>> {
    for (cut, num, den) in [(2, 1, 2), (4, 2, 5)] {
        let fade = svarog_timeline::Transition {
            kind: TransitionKind::CrossFade,
            duration: Timecode::new(num, den)?,
        };
        let track = timeline.track_mut(video).ok_or("piste absente")?;
        track.set_transition(Timecode::new(cut, 1)?, fade)?;
    }
    Ok(timeline.check_invariants()?)
}

/// Les trois clips et leurs deux fondus, avec l'index de leurs médias —
/// deux canaux chacun, pour que le son se monte lui aussi.
fn two_fades() -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let settings = TimelineSettings::new(48_000_u32.try_into()?, FrameRate::FPS_25, (640, 360))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let mut medias: Vec<MediaId> = Vec::with_capacity(3);
    for at in [0, 2, 4] {
        let clip = Clip {
            id: timeline.fresh()?,
            media: timeline.fresh()?,
            source: TimeRange::new(Timecode::new(1, 1)?, Timecode::new(2, 1)?)?,
            position: Timecode::new(at, 1)?,
            speed: Ratio::default(),
            enabled: true,
            volume: svarog_timeline::Volume::UNITY,
            fade_in: svarog_timeline::Timecode::ZERO,
            fade_out: svarog_timeline::Timecode::ZERO,
            pan: svarog_timeline::Pan::CENTER,
            effects: svarog_timeline::ClipEffects::NEUTRAL,
            transform: svarog_timeline::Transform::IDENTITY,
            color: svarog_timeline::ColorGrade::NEUTRAL,
            motion: svarog_timeline::Motion::STILL,
            video_effects: svarog_timeline::VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: svarog_timeline::Stabilization::OFF,
        };
        medias.push(clip.media);
        timeline.add_clip(video, clip)?;
    }
    fade_cuts(&mut timeline, video)?;
    let names = ["a.mp4", "b.mp4", "c.mp4"];
    let entries: Vec<_> = medias
        .into_iter()
        .zip(names)
        .map(|(m, n)| (m, n, 2))
        .collect();
    Ok((timeline, index(&entries)?))
}

#[test]
fn two_fades_build_a_chain_whose_second_reads_the_first() -> TestResult {
    let (timeline, media) = two_fades()?;
    let files = Files::on(media);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    // Trois suites d'une branche chacune, donc trois `concat` par sortie,
    // et deux replis par sortie.
    let names: Vec<&str> = graph.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names.iter().filter(|name| **name == "concat").count(), 6);
    assert_eq!(names.iter().filter(|name| **name == "xfade").count(), 2);
    assert_eq!(
        names.iter().filter(|name| **name == "acrossfade").count(),
        2
    );
    // Les deux offsets, comptés de zéro et **jamais cumulés** : le début
    // de chaque emprise calée, `43/25` et `19/5`. Un offset cumulé
    // écrirait `4.02` au second.
    //
    // Les deux fondus se lisent ensemble : `D1 = 1/2` s vaut 12,5 trames
    // et sa demi-emprise 6,25, que `grid.rs` monte à 7 — l'offset passe
    // de `1.75` à `1.72`, la durée rendue de `0.5` à `0.56`. `D2 = 2/5`
    // s vaut dix trames, sa demi-emprise cinq : **rien n'y bouge**. Le
    // calage n'élargit que ce qui n'était pas déjà sur la grille.
    assert_eq!(options(&graph, "xfade", "offset"), ["1.72", "3.8"]);
    assert_eq!(options(&graph, "xfade", "duration"), ["0.56", "0.4"]);
    assert_eq!(options(&graph, "acrossfade", "d"), ["0.56", "0.4"]);
    // La chaîne : le second repli lit la sortie du premier à gauche, la
    // troisième suite à droite. C'est l'étiquette intermédiaire que le
    // cas à un seul fondu n'écrivait jamais.
    let fades: Vec<&FilterNode> = graph.nodes.iter().filter(|n| n.name == "xfade").collect();
    let [first, second] = fades[..] else {
        return Err("deux xfade attendus".into());
    };
    assert_eq!(second.inputs.first(), first.outputs.first());
    assert_eq!(second.outputs, vec![graph.outputs.0.into()]);
    assert_ne!(
        first.outputs.first(),
        Some(&graph.outputs.0.into()),
        "seul le dernier repli écrit la sortie"
    );
    Ok(())
}

#[test]
fn the_middle_run_carries_a_handle_at_each_end() -> TestResult {
    // La suite du milieu est bordée des deux côtés : `7/25` de tête pour
    // le premier fondu, `1/5` de queue pour le second. Les `trim` le
    // disent, et l'image et le son lisent les mêmes bornes.
    //
    // **Avant que SV-284 ne cale l'emprise, la tête valait `1/4`** :
    // `["1", "0.75", "0.8"]` et `["3.25", "3.2", "3"]`. La queue du
    // second fondu, elle, ne bouge pas — `D2/2` vaut cinq trames pleines.
    let (timeline, media) = two_fades()?;
    let files = Files::on(media);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    // Source `[1, 3)` : la première n'a qu'une queue de `7/25`, la
    // deuxième une tête de `7/25` et une queue de `1/5`, la troisième une
    // tête de `1/5`.
    assert_eq!(options(&graph, "trim", "start"), ["1", "0.72", "0.8"]);
    assert_eq!(options(&graph, "trim", "end"), ["3.28", "3.2", "3"]);
    assert_eq!(options(&graph, "atrim", "start"), ["1", "0.72", "0.8"]);
    assert_eq!(options(&graph, "atrim", "end"), ["3.28", "3.2", "3"]);
    Ok(())
}

/// Le plan de `timeline` sur `window`, à 25 i/s.
fn planned(
    timeline: &Timeline,
    media: &MediaIndex,
    window: Option<TimeRange>,
) -> Result<Plan, Box<dyn StdError>> {
    let duration = timeline.duration();
    let segments = timeline.segments()?;
    Ok(plan(
        timeline,
        Planning {
            pieces: window::pieces(&segments, window)?,
            rendered: window::rendered(window, duration)?,
            whole: window::rendered(None, duration)?,
            rate: FrameRate::FPS_25,
            media,
        },
    )?)
}

/// Ce que chaque repli a devant lui, rang par rang : la longueur de la
/// première suite, puis `offset_k + longueur(suite k+1)` — ce que `xfade`
/// rend — pour chaque rang. Le dernier élément est donc la longueur
/// rendue.
fn folded(pieces: &[TimeRange], fades: &[Fade]) -> Result<Vec<Timecode>, Box<dyn StdError>> {
    let runs = fade::runs(pieces, fades);
    let mut lengths = Vec::with_capacity(runs.len());
    for run in &runs {
        let mut total = Timecode::ZERO;
        for part in &run.parts {
            total = total.checked_add(part.duration()?)?;
        }
        lengths.push(total);
    }
    let mut left = vec![*lengths.first().ok_or("aucune suite")?];
    for (rank, fade) in fades.iter().enumerate() {
        let next = lengths.get(rank + 1).ok_or("suite absente")?;
        left.push(fade.offset.checked_add(*next)?);
    }
    Ok(left)
}

/// `offset_k + D_k` tombe-t-il sur la longueur du flux de gauche, à
/// chaque rang, et le repli fini dure-t-il l'intervalle demandé ?
fn holds(plan: &Plan, track: TrackId) -> Result<(), Box<dyn StdError>> {
    let fades = plan.fades(track);
    assert_eq!(fades.len(), 2, "deux fondus attendus");
    let left = folded(&plan.pieces, fades)?;
    for (rank, fade) in fades.iter().enumerate() {
        let reached = fade.offset.checked_add(fade.duration)?;
        assert_eq!(
            reached, left[rank],
            "repli {rank} : le mélange ne finit pas où le flux de gauche finit"
        );
    }
    assert_eq!(
        left[fades.len()],
        plan.rendered.duration(),
        "le rendu ne dure pas l'intervalle demandé"
    );
    Ok(())
}

#[test]
fn no_fade_accumulates_onto_the_next_and_the_render_lasts_what_was_asked() -> TestResult {
    // L'identité `offset = a − d` d'`acrossfade`, tenue par l'image
    // autant que par le son : sans elle, le `xfade` et l'`acrossfade`
    // d'un même fondu recollent à deux instants différents, et le
    // décalage passe sous toute sonde de durée dès le second fondu.
    let (timeline, media) = two_fades()?;
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    let whole = planned(&timeline, &media, None)?;
    assert_eq!(whole.rendered.duration(), Timecode::new(6, 1)?);
    holds(&whole, track)?;
    // Et sous une fenêtre, où l'offset se compte de son bord : les
    // longueurs des suites extrêmes changent, l'identité tient quand
    // même. C'est le seul endroit qui lie la place du mélange image à
    // celle du mélange son sous une fenêtre.
    let window = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(4, 1)?)?;
    let part = planned(&timeline, &media, Some(window))?;
    holds(&part, track)?;
    let offsets: Vec<String> = part
        .fades(track)
        .iter()
        .map(|fade| format!("{:?}", fade.offset))
        .collect();
    // **Avant que SV-284 ne cale l'emprise : `["3/4", "14/5"]`** ; seul
    // le premier fondu bouge, sa demi-emprise étant hors grille.
    assert_eq!(offsets, ["18/25", "14/5"], "comptés du bord de la fenêtre");
    Ok(())
}
