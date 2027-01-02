//! Ce que `compile()` transmet au plan, et que rien ne tenait : la
//! **forme** du fondu et la **cadence** de la timeline.
//!
//! Les deux sont des câblages d'une seule ligne, et les deux passaient la
//! suite entière une fois figés — `kind: TransitionKind::CrossFade` dans
//! `transitions.rs`, `FrameRate::FPS_25` dans `compile.rs`. `named()` et
//! la garde de trame étaient bien éprouvées, mais en isolation : ce qui
//! manquait, c'est qu'on leur donne la bonne valeur.

use svarog_timeline::{Clip, FrameRate, TimeRange, TrackKind, TransitionKind};

use super::*;

/// `with_transition` dont la coupe porte un fondu de `kind`, même durée.
fn shaped(kind: TransitionKind) -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    let dip = svarog_timeline::Transition {
        kind,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, dip)?;
    Ok(timeline)
}

#[test]
fn each_kind_reaches_the_xfade_of_the_compiled_graph() -> TestResult {
    // La deuxième étape du ticket, câblée de bout en bout. `named()` est
    // éprouvée en isolation (`fade/tests.rs`), mais rien ne tenait le
    // **câblage** : figer `kind: TransitionKind::CrossFade` dans
    // `transitions.rs` passait la suite entière, et aucun graphe compilé
    // ne portait jamais `transition=fadeblack`.
    for (kind, named) in [
        (TransitionKind::CrossFade, "fade"),
        (TransitionKind::DipToBlack, "fadeblack"),
        (TransitionKind::DipToWhite, "fadewhite"),
    ] {
        let timeline = shaped(kind.clone())?;
        let files = Files::of(&timeline)?;
        let graph = compile(&timeline, files.assets(), None, None)?;
        graph.validate()?;
        assert_eq!(options(&graph, "xfade", "transition"), [named], "{kind:?}");
        // La forme ne change rien au son : `acrossfade` dans les trois
        // cas — ici la piste image est muette, donc rien à mélanger.
        assert!(!options(&graph, "xfade", "duration").is_empty());
    }
    Ok(())
}

/// Deux clips d'une seconde bout à bout à la cadence `rate`, coupe en
/// 1 s, fondu de `1/50` s : une trame pleine à 50 i/s, une demi-trame à
/// 25. Chacun lit sa source depuis 1 s, de quoi donner sa poignée.
fn at_rate(rate: FrameRate) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    faded_at_rate(rate, Timecode::new(1, 50)?)
}

/// Le même montage, la durée du fondu donnée : c'est elle, et non la
/// cadence, qui décide de ce que le calage ajoute.
fn faded_at_rate(
    rate: FrameRate,
    duration: Timecode,
) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let settings = TimelineSettings::new(48_000.try_into()?, rate, (640, 360))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let mut medias = Vec::with_capacity(2);
    for at in [0, 1] {
        let clip = Clip {
            id: timeline.fresh()?,
            media: timeline.fresh()?,
            source: TimeRange::new(Timecode::new(1, 1)?, Timecode::new(1, 1)?)?,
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
    let fade = svarog_timeline::Transition {
        kind: TransitionKind::CrossFade,
        duration,
    };
    let track = timeline.track_mut(video).ok_or("piste absente")?;
    track.set_transition(Timecode::new(1, 1)?, fade)?;
    let [first, second] = medias[..] else {
        return Err("deux médias attendus".into());
    };
    let index = index(&[(first, "a.mp4", 0), (second, "b.mp4", 0)])?;
    Ok((timeline, index))
}

#[test]
fn the_frame_rate_of_the_timeline_reaches_the_fade_guard() -> TestResult {
    // Le câblage, non la garde : `plan` reçoit-il bien la cadence de la
    // **timeline** ? Le même fondu d'un cinquantième de seconde passe à
    // 50 i/s et se refuse à 25. Figer `FrameRate::FPS_25` dans
    // `compile.rs` — toutes les fixtures y sont — ne faisait tomber
    // aucun test avant celui-ci.
    let (timeline, media) = at_rate(FrameRate::new(50, 1)?)?;
    let files = Files::on(media);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    // La durée écrite est celle de l'emprise **calée** : `D = 1/50` s
    // vaut une trame à 50 i/s, et sa demi-emprise une **demi**-trame,
    // que `grid.rs` monte à une de chaque côté — deux trames rendues
    // pour la trame posée. **Avant SV-284 : `0.02`.** C'est le cas d'une
    // trame pleine, et **non** le pire cas du calage : l'excès y vaut
    // exactement une trame, quand la borne publiée en annonce deux.
    // `the_worst_case_of_the_snapping_is_just_above_an_even_count` le
    // mesure.
    assert_eq!(options(&graph, "xfade", "duration"), ["0.04"]);
    assert_eq!(options(&graph, "fps", "fps"), ["50/1", "50/1"]);
    let (timeline, media) = at_rate(FrameRate::FPS_25)?;
    let files = Files::on(media);
    let refused = compile(&timeline, files.assets(), None, None);
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some("transition en 1/1 s : durée sous la trame de 1/25 s".to_owned())
    );
    Ok(())
}

/// La borne publiée — « jusqu'à deux trames de plus que le `D` posé » —
/// et l'exemple qui l'atteint pour de bon.
///
/// Avec `C` sur la grille, la largeur rendue vaut `2 · ceil(d/2)` trames
/// pour un `D` de `d` trames : l'excès `2 · ceil(d/2) − d` est nul pour
/// `d` pair, vaut une trame pour `d` impair, et **tend vers deux juste
/// au-dessus d'un compte pair**. `D = 1/50` s à 50 i/s, que
/// [`the_frame_rate_of_the_timeline_reaches_the_fade_guard`] lit et que
/// le backlog donnait pour le pire cas, est un `d = 1` : il n'excède
/// `D` que d'une trame.
///
/// `D = 21/250` s à 25 i/s vaut 2,1 trames — légale, la garde n'en
/// exigeant qu'une —, sa demi-emprise 1,05 trame, que `grid.rs` monte à
/// 2 de chaque côté : **quatre trames rendues pour 2,1 posées, soit
/// 1,9 trame d'excès**. Le `xfade` en porte la largeur.
#[test]
fn the_worst_case_of_the_snapping_is_just_above_an_even_count() -> TestResult {
    let (timeline, media) = faded_at_rate(FrameRate::FPS_25, Timecode::new(21, 250)?)?;
    let files = Files::on(media);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    // Emprise `[479/500 ; 521/500)`, calée `[23/25 ; 27/25)` : 0,16 s de
    // large, pour les 0,084 s posées.
    assert_eq!(options(&graph, "xfade", "duration"), ["0.16"]);
    assert_eq!(options(&graph, "xfade", "offset"), ["0.92"]);
    Ok(())
}
