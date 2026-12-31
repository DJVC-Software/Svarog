//! La propriété de l'historique, tenue sous `proptest` : après toute
//! séquence d'opérations tirées au sort — chaque opération de l'éditeur,
//! les gestes groupés (SV-274), des retours en arrière et des refaits
//! mêlés —, défaire tout ce qui peut l'être rend la timeline à sa forme
//! initiale, pistes, marqueurs, régions et liens, et refaire tout rend, en
//! autant de pas, la forme d'après la séquence une fois tout refait. Les
//! invariants passent à chaque pas, un refus n'écrit rien, même celui d'un
//! geste dont une commande a déjà écrit, et aucun tirage ne pose plus d'un
//! pas : un geste de plusieurs commandes en pose un. La révision avance
//! exactement quand la forme change : un geste qui écrit sans qu'elle
//! avance, ou qu'elle compte sans rien écrire, ferait taire ou parler pour
//! rien ce que le serveur partagé dira aux autres sessions (SV-276).
//!
//! Mille cas, chacun trois pistes — vidéo, audio, titres — d'un à quatre
//! clips du même média et un à douze gestes : des milliers de gestes sur
//! des pistes petites, où les coupes et leurs fondus, les liens, les
//! calques, les bornes du média et les verrous se rencontrent souvent. La forme se compare
//! sans le générateur d'identifiants, qui ne remonte jamais.

use std::num::NonZeroUsize;

use proptest::prelude::*;

use crate::editor::Editor;
use crate::editor::tests::{fade, layer, marker, media, region, seconds_at, settings, shape};
use crate::error::{Error, HistoryError};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

use self::draw::draw;
use self::play::play;

mod draw;
mod gesture;
mod play;

/// Un clip par `(écart avant lui, début de sa source, secondes de source)`.
type Spans = Vec<(i64, i64, i64)>;

fn spans() -> impl Strategy<Value = Spans> {
    prop::collection::vec((0..=2i64, 0..=2i64, 1..=3i64), 1..5)
}

/// Pose les clips bout à bout sur une piste neuve de nature `kind`, tous
/// de `media`, un fondu d'un quart de seconde sur chaque coupe ; une piste
/// de titres reçoit aussi un calque sous chaque clip.
fn build(
    timeline: &mut Timeline,
    media: &MediaRef,
    kind: TrackKind,
    spans: &Spans,
) -> Result<(), Error> {
    let track = timeline.add_track(kind, "piste")?;
    let mut position = Timecode::new(0, 1)?;
    for (rank, &(gap, start, seconds)) in spans.iter().enumerate() {
        let mut clip = seconds_at(timeline, 0, seconds)?;
        clip.media = media.id;
        clip.source = TimeRange::new(Timecode::new(start, 1)?, clip.source.duration())?;
        clip.position = position.checked_add(Timecode::new(gap, 1)?)?;
        timeline.add_clip(track, clip.clone())?;
        // Sans fondu de départ, une écriture qui en emporte un — une
        // vitesse, un rognage — ne le rencontre que s'il a été tiré avant
        // elle, sur la même coupe : son retour n'est presque jamais joué.
        if rank > 0 && gap == 0 {
            timeline
                .track_mut(track)
                .ok_or(Error::UnknownTrack { track })?
                .set_transition(clip.position, fade(1, 4)?)?;
        }
        if kind == TrackKind::Text {
            let layer = layer(timeline, clip.position, clip.source.duration())?;
            timeline
                .track_mut(track)
                .ok_or(Error::UnknownTrack { track })?
                .add_layer(layer)?;
        }
        position = clip.timeline_range()?.end();
    }
    Ok(())
}

/// L'éditeur de la timeline initiale — les trois pistes bâties, deux
/// marqueurs au même instant, une région —, qui n'a encore rien à défaire,
/// et le média de tous les clips.
fn initial(spans: &[Spans; 3]) -> Result<(Editor, MediaRef), Error> {
    let mut timeline = Timeline::new(settings()?);
    let media = media(timeline.fresh()?, 10)?;
    let kinds = [TrackKind::Video, TrackKind::Audio, TrackKind::Text];
    for (kind, spans) in kinds.into_iter().zip(spans) {
        build(&mut timeline, &media, kind, spans)?;
    }
    // Deux au même instant : le retour qui reposerait le premier retiré
    // derrière le second ne se voit que sur des marqueurs de départ, ceux
    // posés en route étant retirés par les retours avant la comparaison.
    for _ in 0..2 {
        let marker = marker(&mut timeline, Timecode::new(1, 1)?)?;
        timeline.markers_mut().insert(marker)?;
    }
    let region = region(&mut timeline, Timecode::new(0, 1)?, Timecode::new(3, 1)?)?;
    timeline.regions_mut().insert(region)?;
    timeline.check_invariants()?;
    let limit = NonZeroUsize::new(1_000).ok_or(Error::ZeroDenominator)?;
    Ok((Editor::new(timeline, limit), media))
}

/// Défait tout ce qui peut l'être et rend combien de fois.
fn undo_all(editor: &mut Editor) -> Result<usize, Error> {
    let mut undone = 0;
    loop {
        match editor.undo() {
            Ok(_) => undone += 1,
            Err(Error::History(HistoryError::NothingToUndo)) => return Ok(undone),
            Err(error) => return Err(error),
        }
    }
}

/// Refait tout ce qui peut l'être et rend combien de fois.
fn redo_all(editor: &mut Editor) -> Result<usize, Error> {
    let mut redone = 0;
    loop {
        match editor.redo() {
            Ok(_) => redone += 1,
            Err(Error::History(HistoryError::NothingToRedo)) => return Ok(redone),
            Err(error) => return Err(error),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn undoing_everything_gives_the_initial_timeline_back_and_redoing_the_final_one(
        spans in [spans(), spans(), spans()],
        draws in prop::collection::vec(draw(), 1..=12),
    ) {
        let (mut editor, media) = initial(&spans)?;
        let start = shape(editor.timeline());
        let mut accepted = 0;
        for draw in draws {
            let before = shape(editor.timeline());
            let (rank, revision) = (editor.history_position(), editor.revision());
            let played = play(&mut editor, &media, draw)?;
            let after = shape(editor.timeline());
            if played.is_ok() {
                accepted += 1;
            } else {
                prop_assert_eq!(&after, &before, "rien d'écrit sur refus");
            }
            prop_assert!(editor.history_position() <= rank + 1, "{draw:?} : plus d'un pas");
            prop_assert_eq!(
                editor.revision() != revision,
                after != before,
                "{:?} : la révision avance exactement quand la forme change",
                draw
            );
            prop_assert_eq!(editor.timeline().check_invariants(), Ok(()));
        }
        // Une séquence qui finit sur des retours laisse de quoi refaire :
        // la forme finale est celle où tout a été refait.
        redo_all(&mut editor)?;
        let end = shape(editor.timeline());
        let undone = undo_all(&mut editor)?;
        prop_assert!(undone <= accepted, "{undone} retours pour {accepted} gestes");
        prop_assert_eq!(shape(editor.timeline()), start, "défaire tout rend l'initiale");
        prop_assert_eq!(editor.timeline().check_invariants(), Ok(()));
        let redone = redo_all(&mut editor)?;
        prop_assert_eq!(redone, undone, "autant à refaire qu'à défaire");
        prop_assert_eq!(shape(editor.timeline()), end, "refaire tout rend la finale");
        prop_assert_eq!(editor.timeline().check_invariants(), Ok(()));
    }
}
