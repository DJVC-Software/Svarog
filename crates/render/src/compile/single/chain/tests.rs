//! Jusqu'où la fenêtre d'aperçu s'étend, sur des montages dont chaque
//! coupe est connue : ce fichier ne rend rien, il lit une borne.
//!
//! Le rendu, lui, est éprouvé sur un vrai ffmpeg
//! (`render/tests/preview/fades.rs`).

use std::error::Error as StdError;

use svarog_timeline::{
    Clip, FrameRate, IdGen, MediaId, TimelineSettings, TrackKind, Transition, TransitionKind,
    fixtures,
};

use crate::compile::single::at;
use crate::compile::tests::media::index;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// La résolution des timelines de ce fichier ; rien ne la lit.
const RESOLUTION: (u32, u32) = (640, 360);

/// `num / den` secondes.
fn tc(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Un fondu en croix de `num / den` secondes.
fn fade(num: i64, den: u32) -> Result<Transition, Box<dyn StdError>> {
    Ok(Transition {
        kind: TransitionKind::CrossFade,
        duration: tc(num, den)?,
    })
}

/// `clips` clips d'une seconde bout à bout, à 25 i/s, avec un fondu de
/// `fade` sur chaque coupe dont la seconde est dans `cuts`.
///
/// Chaque clip lit sa source **depuis 1 s** : le fondu a ses poignées des
/// deux côtés, ce que le domaine vérifie en le posant.
fn montage(clips: i64, cuts: &[i64], fade: &Transition) -> Result<Timeline, Box<dyn StdError>> {
    let media: MediaId = IdGen::new().fresh()?;
    let media_index = index(&[(media, "a.mp4", 2)])?;
    let reference = media_index.media_ref(media).ok_or("média absent")?;
    let settings = TimelineSettings::new(48_000.try_into()?, FrameRate::FPS_25, RESOLUTION)?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    for rank in 0..clips {
        let source = TimeRange::new(tc(1, 1)?, tc(1, 1)?)?;
        let clip = Clip::new(timeline.fresh()?, &reference, source, tc(rank, 1)?)?;
        timeline.add_clip(track, clip)?;
    }
    for &cut in cuts {
        timeline
            .track_mut(track)
            .ok_or("piste absente")?
            .set_transition(tc(cut, 1)?, fade.clone())?;
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// La fenêtre que l'aperçu compile pour l'instant `num / den`, écrite
/// « [start, end) ».
fn window(timeline: &Timeline, num: i64, den: u32) -> Result<String, Box<dyn StdError>> {
    Ok(format!("{:?}", at(timeline, tc(num, den)?)?.window))
}

/// Ajoute à `timeline` une piste **audio** de `clips` clips d'une
/// seconde, et un fondu de `fade` sur chacune de ses coupes.
fn sound_faded(timeline: &mut Timeline, clips: i64, fade: &Transition) -> TestResult {
    let media: MediaId = IdGen::new().fresh()?;
    let media_index = index(&[(media, "b.mp4", 2)])?;
    let reference = media_index.media_ref(media).ok_or("média absent")?;
    let track = timeline.add_track(TrackKind::Audio, "A1")?;
    for rank in 0..clips {
        let source = TimeRange::new(tc(1, 1)?, tc(1, 1)?)?;
        let clip = Clip::new(timeline.fresh()?, &reference, source, tc(rank, 1)?)?;
        timeline.add_clip(track, clip)?;
    }
    for cut in 1..clips {
        timeline
            .track_mut(track)
            .ok_or("piste absente")?
            .set_transition(tc(cut, 1)?, fade.clone())?;
    }
    timeline.check_invariants()?;
    Ok(())
}

/// Le bloc est celui de deux coupes **nues** : on recule tant que la
/// borne tombe dans une emprise, pas jusqu'au début de la suite ni
/// jusqu'à zéro.
///
/// Huit clips d'une seconde, fondu d'une demi-seconde sur les coupes de
/// 1, 3, 5 et 7 s. L'instant de 3,5 s est dans le segment `[3 ; 4)`, que
/// la coupe à fondu de 3 s ouvre : son emprise calée `[2,72 ; 3,28)`
/// contient 3 strictement, donc la borne recule sur 2 — qui n'est dans
/// aucune emprise. En aval, 4 n'est dans aucune emprise non plus.
///
/// Mutations qui le font tomber : reculer jusqu'à zéro sans condition
/// (`[0 ; 8)`), ou s'arrêter au segment (`[3 ; 4)`).
#[test]
fn the_window_is_the_block_between_two_cuts_without_a_fade() -> TestResult {
    let timeline = montage(8, &[1, 3, 5, 7], &fade(1, 2)?)?;
    assert_eq!(window(&timeline, 7, 2)?, "[2/1, 4/1)");
    Ok(())
}

/// Un montage **entièrement** fondu n'a aucune frontière libre : le bloc
/// est le montage entier, et c'est ce que le ticket annonçait pour tous
/// les cas.
///
/// Mutation : s'arrêter au début de la suite — la compilation rendrait
/// alors `TransitionAcrossWindow`, ce que la seconde assertion nomme en
/// vérifiant qu'aucune emprise ne dépasse du bloc.
#[test]
fn a_fully_faded_montage_takes_the_whole_montage() -> TestResult {
    let timeline = montage(6, &[1, 2, 3, 4, 5], &fade(1, 2)?)?;
    assert_eq!(window(&timeline, 7, 2)?, "[0/1, 6/1)");
    Ok(())
}

/// La règle est **symétrique** : la borne aval dépasse l'emprise comme
/// la borne amont, jusqu'à la frontière de pièce suivante.
///
/// C'est le pas que le ticket n'envisage pas — il ne parle que de
/// reculer — et c'est la moitié de la règle que personne n'avait
/// écrite. L'instant de 2,5 s est dans `[2 ; 3)`, que la coupe à fondu
/// de 3 s **ferme** : la borne aval part de 3, que l'emprise calée
/// `[2,72 ; 3,28)` contient, et va jusqu'à 4.
///
/// Mutation : s'arrêter à la **fin de l'emprise** — `[2 ; 3,28)`, une
/// borne au milieu de la pièce `[3 ; 4)`. Les deux assertions tombent.
#[test]
fn the_window_never_stops_inside_a_reach() -> TestResult {
    let timeline = montage(8, &[1, 3, 5, 7], &fade(1, 2)?)?;
    let chain = Chain::of(&timeline, &timeline.segments()?)?;
    for instant in [tc(5, 2)?, tc(7, 2)?] {
        let single = at(&timeline, instant)?;
        for bound in [single.window.start(), single.window.end()] {
            assert!(!chain.inside(bound), "{bound:?} tombe dans une emprise");
        }
        // Ni 2,72 à gauche, ni 3,28 à droite : ce sont des frontières de
        // pièce, pas des bornes d'emprise.
        assert_eq!(single.window.start(), tc(2, 1)?, "{instant:?}");
        assert_eq!(single.window.end(), tc(4, 1)?, "{instant:?}");
    }
    Ok(())
}

/// Deux emprises qui se recouvrent poussent la même borne **deux fois** :
/// la marche itère, elle ne fait pas un pas.
///
/// Six clips d'une seconde, fondu d'**une seconde** — le plus long que
/// le domaine admette sur ces clips — sur les coupes de 2 et 3 s
/// seulement. La demi-emprise vaut 12,5 trames, et le calage la porte à
/// 13 : les deux emprises `[1,48 ; 2,52)` et `[2,48 ; 3,52)` se
/// **recouvrent**.
///
/// L'instant de 3,5 s est dans `[3 ; 4)`. La borne avant recule de 3 à 2,
/// que la première emprise contient encore, puis de 2 à 1 : **deux pas**.
/// Un seul la laisserait en 2, `[1,48 ; 2,52)` ne serait pas couverte et
/// `transitions.rs` rendrait `TransitionAcrossWindow` — c'est cette
/// mutation-là qui obligerait à écrire un refus conditionné à `D`, qu'il
/// ne faut pas écrire.
#[test]
fn two_overlapping_reaches_push_both_bounds_further() -> TestResult {
    let timeline = montage(6, &[2, 3], &fade(1, 1)?)?;
    assert_eq!(window(&timeline, 7, 2)?, "[1/1, 4/1)");
    Ok(())
}

/// Un segment qu'aucune emprise ne touche reste le segment entier : le
/// plancher de SV-082 ne bouge pas.
///
/// Mutation : élargir inconditionnellement. Le coût de l'aperçu est celui
/// du bloc, et un bloc élargi sans raison paierait le montage entier pour
/// une trame loin de tout fondu.
#[test]
fn a_segment_no_reach_touches_is_still_the_whole_segment() -> TestResult {
    // `simple_cut` : deux clips, coupe en 2 s, durée 5 s, aucun fondu.
    let timeline = fixtures::simple_cut()?;
    assert_eq!(window(&timeline, 1, 1)?, "[0/1, 2/1)");
    assert_eq!(window(&timeline, 3, 1)?, "[2/1, 5/1)");
    // Et avec un fondu **ailleurs** : huit clips, fondu sur la seule
    // coupe de 7 s ; le segment `[2 ; 3)` n'en sait rien.
    let timeline = montage(8, &[7], &fade(1, 2)?)?;
    assert_eq!(window(&timeline, 5, 2)?, "[2/1, 3/1)");
    Ok(())
}

/// Un fondu posé sur une piste **audio** élargit le bloc de l'**image**,
/// et jusqu'au montage entier quand il est sur chaque coupe.
///
/// C'est la propriété la plus coûteuse du module, et elle n'était tenue
/// par rien : avant ce test, restreindre les emprises de [`Chain::of`] à
/// `TrackKind::Video` laissait la suite **entièrement verte** — 443 sur
/// 443, relevé en jouant la mutation. La borne annoncée dans l'en-tête
/// (« la chaîne ininterrompue ») ne se lit donc pas sur la seule piste
/// image, et une pose ordinaire — enchaîné sonore sur chaque coupe —
/// suffit à porter le bloc à `[0 ; durée)`.
///
/// Le témoin est la **même** timeline sans les fondus du son : le bloc
/// y est le segment. La seule variable est la piste sur laquelle le
/// fondu est posé.
///
/// Mutation qui le fait tomber, et lui seul : filtrer `reaches` sur
/// `TrackKind::Video` dans [`Chain::of`].
#[test]
fn a_sound_fade_on_every_cut_widens_the_picture_block() -> TestResult {
    let mut timeline = montage(8, &[], &fade(1, 2)?)?;
    assert_eq!(
        window(&timeline, 7, 2)?,
        "[3/1, 4/1)",
        "sans fondu, le bloc est le segment"
    );
    sound_faded(&mut timeline, 8, &fade(1, 2)?)?;
    assert_eq!(
        window(&timeline, 7, 2)?,
        "[0/1, 8/1)",
        "la piste image n'a toujours aucun fondu"
    );
    Ok(())
}

/// L'index se compte du début du **bloc**, non de celui du segment.
///
/// Mutation : garder `holding.start()` pour l'ouverture — 25 trames de
/// décalage ici, et la trame rendue serait celle d'une autre seconde.
#[test]
fn the_index_counts_from_the_block_start() -> TestResult {
    let timeline = montage(8, &[1, 3, 5, 7], &fade(1, 2)?)?;
    let single = at(&timeline, tc(7, 2)?)?;
    assert_eq!(single.window.start(), tc(2, 1)?);
    // 3,5 s n'est pas sur la grille de 25 i/s : la trame qui le contient
    // est la 87ᵉ de la timeline, à 3,48 s, et la 37ᵉ de `[2 ; 4)`.
    assert_eq!(single.index, 37);
    assert_eq!(single.at, tc(87, 25)?);
    Ok(())
}
