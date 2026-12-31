//! Ce qu'un aperçu refuse — et, depuis SV-289, ce qu'il ne refuse plus.
//!
//! **Ce fichier est retourné.** Il tenait le mur de SV-082 : la fenêtre
//! d'une trame était le **segment entier**, l'emprise **rendue** d'un
//! fondu le chevauchait sans y tenir, et `compile/transitions.rs` rendait
//! [`Unsupported::TransitionAcrossWindow`] — sur le segment que la coupe
//! **ouvre** comme sur celui qu'elle **ferme**, l'emprise débordant des
//! deux côtés. Sur la timeline de `faded` — coupe à 2 s, fondu d'une
//! demi-seconde, emprise du domaine `[1,75 ; 2,25)`, calée
//! `[1,72 ; 2,28)` — aucune trame ne se rendait.
//!
//! La fenêtre est maintenant le **bloc de chaîne** : ses deux bornes
//! sont des frontières de pièce hors de toute emprise
//! (`compile/single/chain.rs`), l'emprise y tient tout entière, et
//! `covers` passe par construction. Les deux tests qui portaient le
//! refus le portent encore **à l'envers**, avec l'ancien message dans
//! leur commentaire.
//!
//! **Le refus n'est pas relâché pour autant**, et c'est la distinction
//! que ce fichier garde : `svarog render --range` (SV-081) passe son
//! intervalle à `compile()` tel quel et l'atteint toujours —
//! [`an_interval_render_still_refuses_a_transition_across_its_bound`]
//! est ce qui l'empêche de disparaître avec le chemin d'aperçu.
//!
//! **Ce qui n'est pas réparé ici, et qui est antérieur.** Une trame d'un
//! segment qu'aucune emprise ne touche, sur une timeline portant un
//! fondu ailleurs, n'est pas celle du rendu entier : le bloc n'élargit
//! pas ce segment — il n'a aucune emprise à couvrir —, et le passage par
//! un `xfade` déplace les octets d'une trame qu'il ne touche pas.
//! **SV-330**. C'est pourquoi
//! [`a_segment_away_from_any_fade_still_renders`] n'assertera jamais
//! d'octets.
//!
//! [`Unsupported::TransitionAcrossWindow`]: svarog_render::Unsupported::TransitionAcrossWindow

use svarog_media::MediaIndex;
use svarog_timeline::{
    Clip, FrameRate, MediaId, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
    Transition, TransitionKind,
};

use super::common::faded;
use super::{FrameScale, Lab, StdError, TestResult, at, imported, one_clip, request};

/// La durée du fondu des deux timelines : une demi-seconde, soit une
/// emprise d'un quart de seconde de chaque côté de la coupe.
fn fade() -> Result<Transition, Box<dyn StdError>> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    })
}

/// **RETOURNÉ par SV-289** : les deux instants que ce test tenait pour
/// refusés se rendent, et ils portent leur instant.
///
/// ~~Le fondu n'est pas rendu à moitié ni ignoré : il est refusé, et le
/// message dit lequel des refus c'est — des deux côtés de la coupe.~~
///
/// **Le refus qui l'a motivé, mot pour mot**, parce qu'il a tenu de
/// SV-082 à SV-288 et qu'il ne doit pas revenir sans qu'on le sache :
/// « le compilateur ne prend pas encore en charge une transition coupée
/// par la borne de l'intervalle », soit
/// [`Unsupported::TransitionAcrossWindow`](svarog_render::Unsupported::TransitionAcrossWindow).
/// Il portait sur les **deux**
/// segments — 3 s dans celui que la coupe de 2 s ouvre, 1,68 s dans
/// celui qu'elle ferme —, l'emprise du domaine `[1,75 ; 2,25)` et sa
/// calée `[1,72 ; 2,28)` débordant l'une comme l'autre de part et
/// d'autre de la coupe.
///
/// Ce qui a changé n'est pas le refus, c'est la **fenêtre** : elle est
/// le bloc de chaîne, `[0 ; 5)` ici, et l'emprise y tient tout entière
/// (`compile/single/chain.rs`). La variante reste dans le type et
/// `svarog render --range` l'atteint encore —
/// [`an_interval_render_still_refuses_a_transition_across_its_bound`] le
/// tient.
///
/// Mutation : rétablir l'ancrage au segment ; les deux instants
/// redeviennent ce refus et les deux assertions tombent.
#[test]
fn a_frame_of_a_faded_segment_renders_and_names_its_instant() -> TestResult {
    let Some(lab) = Lab::open("trame-fondu")? else {
        return Ok(());
    };
    let (index, first, second) =
        faded::media(&lab.binaries, &lab.dir, faded::COLOURS, FrameRate::FPS_25)?;
    let timeline = faded::timeline(&index, (first, second), fade()?)?;
    for k in [75, 42] {
        let rendered = lab.frame(request((&timeline, &index), at(k)?, FrameScale::Full))?;
        assert_eq!(rendered.pts, at(k)?, "la trame {k} porte son instant");
        assert_eq!(
            (rendered.width, rendered.height),
            super::RESOLUTION,
            "la trame {k} a le cadre du projet"
        );
    }
    Ok(())
}

/// Le rendu d'**intervalle** (SV-081), lui, refuse toujours : c'est
/// `ffmpeg/prepare.rs` qui passe `job.range` à `compile()`, et rien dans
/// ce ticket ne relâche `transitions::refused`.
///
/// Sans ce test, plus rien ne garderait la variante en vie une fois que
/// l'aperçu ne l'atteint plus. Mutation : retirer
/// `covers(planning.rendered, reach)` de `transitions::refused`.
#[test]
fn an_interval_render_still_refuses_a_transition_across_its_bound() -> TestResult {
    let Some(lab) = Lab::open("intervalle-fondu")? else {
        return Ok(());
    };
    let (index, first, second) =
        faded::media(&lab.binaries, &lab.dir, faded::COLOURS, FrameRate::FPS_25)?;
    let timeline = faded::timeline(&index, (first, second), fade()?)?;
    // `[2 ; 5)` commence sur la coupe : l'emprise calée `[1,72 ; 2,28)`
    // la traverse.
    let window = TimeRange::new(at(50)?, at(75)?)?;
    let refused = faded::graph_of(&timeline, &index, Some(window));
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some(
            "le compilateur ne prend pas encore en charge une transition coupée par la borne de \
             l'intervalle"
                .to_owned()
        )
    );
    Ok(())
}

/// Le bloc de chaîne n'élargit **rien** là où aucune emprise ne touche :
/// un segment loin de tout fondu reste le segment, et c'est lui qui
/// garde le plancher de latence de SV-082.
///
/// Trois clips, une seule coupe à fondu — celle de 4 s, d'emprise calée
/// `[3,72 ; 4,28)`, `[3,75 ; 4,25)` dans le domaine. Le premier segment,
/// `[0, 2)`, en est loin.
///
/// **La boucle `across` est retournée** : les deux instants que
/// l'emprise touchait — 3 s et 4,4 s — se rendent désormais, leur bloc
/// étant `[2 ; 5)`. Elle **n'acquiert aucune assertion d'octets**, et ce
/// n'est pas un oubli : sur la fenêtre `[0 ; 2)`, qu'aucune emprise ne
/// touche, la trame rendue **n'est pas** celle du rendu entier dès que
/// la piste porte un fondu ailleurs. Ce que la mesure de l'arbitrage
/// donne est **1/25** trames identiques, là où la même géométrie sans
/// aucun fondu en rend 25/25 ; le chiffre et son protocole appartiennent
/// à **SV-330**, qui les porte, et ne sont pas relevés ici. Le défaut est
/// antérieur à ce ticket et vaut aussi pour `--range` (SV-081).
///
/// **Ce test ne porte aucune assertion de fenêtre** : il n'asserte que
/// `pts`, l'instant **calé** issu de la demande, qui reste vrai quelle
/// que soit la fenêtre compilée. Élargir la fenêtre sans condition le
/// laisserait donc vert. Ce qui tient cette propriété-là est
/// `compile/single/chain/tests.rs::a_segment_no_reach_touches_is_still_the_whole_segment`,
/// dont l'assertion `[2/1, 3/1)` tombe sous cette mutation — relevé en
/// la jouant, avec seize autres épreuves du crate, et **sans** celle-ci.
#[test]
fn a_segment_away_from_any_fade_still_renders() -> TestResult {
    let Some(lab) = Lab::open("trame-fondu-loin")? else {
        return Ok(());
    };
    let (index, first, second) =
        faded::media(&lab.binaries, &lab.dir, faded::COLOURS, FrameRate::FPS_25)?;
    let timeline = three_clips(&index, (first, second), fade()?)?;
    let rendered = lab.frame(request((&timeline, &index), at(25)?, FrameScale::Full))?;
    assert_eq!(rendered.pts, at(25)?, "1 s est loin de l'emprise de 4 s");
    // Et les deux segments que l'emprise touche se rendent aussi
    // désormais : leur bloc est `[2 ; 5)`.
    for k in [75, 110] {
        let rendered = lab.frame(request((&timeline, &index), at(k)?, FrameScale::Full))?;
        assert_eq!(rendered.pts, at(k)?, "la trame {k}");
    }
    Ok(())
}

/// Trois clips bout à bout — coupes à 2 s et à 4 s — et un fondu sur la
/// **seconde** coupe seulement.
///
/// Les points d'entrée tardifs donnent au fondu les poignées qu'il
/// réclame : le clip sortant a de la source au-delà de 4 s, l'entrant en
/// a avant son point d'entrée.
fn three_clips(
    index: &MediaIndex,
    medias: (MediaId, MediaId),
    fade: Transition,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, super::RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    for (media, from, span, position) in [
        (medias.0, 0, 2, 0),
        (medias.1, 1, 2, 2),
        (medias.0, 1, 1, 4),
    ] {
        let media = index.media_ref(media).ok_or("média absent de l'index")?;
        let source = TimeRange::new(Timecode::new(from, 1)?, Timecode::new(span, 1)?)?;
        let clip = Clip::new(
            timeline.fresh()?,
            &media,
            source,
            Timecode::new(position, 1)?,
        )?;
        timeline.add_clip(track, clip)?;
    }
    timeline
        .track_mut(track)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(4, 1)?, fade)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Hors de `[0, durée)`, l'aperçu refuse en nommant la trame demandée et
/// la durée : la dernière trame rendable est `[durée − 1/R, durée)`.
#[test]
fn an_instant_past_the_last_frame_is_refused_with_the_duration() -> TestResult {
    let Some(lab) = Lab::open("trame-hors-bornes")? else {
        return Ok(());
    };
    let (index, media) = imported(&lab.binaries, &lab.dir, "25", super::RESOLUTION)?;
    let timeline = one_clip(&index, media, super::RESOLUTION)?;
    let refused = lab.frame(request((&timeline, &index), at(50)?, FrameScale::Full));
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some("intervalle [2/1, 51/25) hors de la timeline de 2/1 s".to_owned())
    );
    // La trame juste avant, elle, se rend.
    let last = lab.frame(request((&timeline, &index), at(49)?, FrameScale::Full))?;
    assert_eq!(last.pts, at(49)?);
    Ok(())
}
