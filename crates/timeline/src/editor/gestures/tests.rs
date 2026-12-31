//! Ce que chaque geste fait d'une piste ou d'un clip : ce que `split_all`
//! laisse, ce que les deux retraits d'une sélection ôtent et déplacent, et
//! ce qu'ils refusent. Le pas unique de `split_all` est dans `step.rs`,
//! celui des sélections dans `group/tests.rs`.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use serde_json::json;

use crate::editor::Editor;
use crate::editor::tests::{editor, seconds, seconds_at, shape};
use crate::error::{Error, GridError};
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

mod step;

type TestResult = Result<(), Error>;

/// Un retrait de sélection.
type Removal = fn(&mut Editor, &[ClipId]) -> Result<(), Error>;

/// Une piste `name` et les clips posés à `at` secondes, de `seconds`
/// secondes chacun.
fn track_of(
    editor: &mut Editor,
    name: &str,
    clips: &[(i64, i64)],
) -> Result<(TrackId, Vec<ClipId>), Error> {
    let track = editor.add_track(TrackKind::Video, name)?;
    let mut ids = Vec::new();
    for &(at, seconds) in clips {
        let clip = seconds_at(editor, at, seconds)?;
        editor.add_clip(track, clip.clone())?;
        ids.push(clip.id);
    }
    Ok((track, ids))
}

/// Les positions, en secondes, des clips de `track`.
fn positions(editor: &Editor, track: TrackId) -> Vec<Timecode> {
    editor
        .timeline()
        .track(track)
        .map_or_else(Vec::new, |track| {
            track.clips().values().map(|clip| clip.position).collect()
        })
}

/// En 2 s : la première piste a un clip qui traverse l'instant, la deuxième
/// est vide, la troisième y a sa coupe. Seule la première est coupée.
#[test]
fn a_track_with_nothing_crossing_the_instant_is_left_alone() -> TestResult {
    let mut editor = editor()?;
    let (whole, _) = track_of(&mut editor, "V1", &[(0, 5)])?;
    let (empty, _) = track_of(&mut editor, "V2", &[])?;
    let (cut, _) = track_of(&mut editor, "V3", &[(0, 2), (2, 3)])?;
    let halves = editor.split_all(&[whole, empty, cut], seconds(2)?)?;
    assert_eq!(halves.len(), 1, "{halves:?}");
    assert_eq!(positions(&editor, whole), [seconds(0)?, seconds(2)?]);
    assert_eq!(positions(&editor, empty), []);
    assert_eq!(positions(&editor, cut), [seconds(0)?, seconds(2)?]);
    Ok(())
}

/// Un clip lié se coupe avec son membre : la piste du membre, nommée
/// ensuite, n'a plus rien à couper, et n'est pas coupée deux fois.
#[test]
fn a_linked_member_is_cut_once_with_its_clip() -> TestResult {
    let mut editor = editor()?;
    let (video, shots) = track_of(&mut editor, "V1", &[(0, 5)])?;
    let (sound, voices) = track_of(&mut editor, "A1", &[(0, 5)])?;
    editor.link(&[shots[0], voices[0]])?;
    let halves = editor.split_all(&[video, sound], seconds(1)?)?;
    assert_eq!(halves.len(), 1, "le membre n'est pas rendu : {halves:?}");
    for track in [video, sound] {
        assert_eq!(positions(&editor, track), [seconds(0)?, seconds(1)?]);
    }
    Ok(())
}

/// Un instant entre deux trames, ou une piste que rien ne porte, sont
/// refusés même là où il n'y a rien à couper, et l'instant même sans
/// aucune piste nommée.
#[test]
fn the_instant_and_the_tracks_are_judged_even_where_nothing_crosses() -> TestResult {
    let mut editor = editor()?;
    let (empty, _) = track_of(&mut editor, "V1", &[])?;
    let between = Timecode::new(1, 50)?;
    for tracks in [&[empty][..], &[]] {
        let refused = editor.split_all(tracks, between);
        assert!(
            matches!(refused, Err(Error::Grid(GridError::OffFrame { .. }))),
            "{tracks:?} : {refused:?}"
        );
    }
    let ghost: TrackId = editor.fresh()?;
    let refused = editor.split_all(&[empty, ghost], seconds(1)?);
    assert_eq!(refused, Err(Error::UnknownTrack { track: ghost }));
    Ok(())
}

/// Le premier plan de « V1 » et la voix de « A1 » retirés d'un geste :
/// chaque trou se referme sur sa piste, et les autres clips avancent.
#[test]
fn a_ripple_delete_of_a_selection_closes_each_gap_on_its_track() -> TestResult {
    let mut editor = editor()?;
    let (video, shots) = track_of(&mut editor, "V1", &[(0, 2), (2, 2), (4, 2)])?;
    let (sound, voices) = track_of(&mut editor, "A1", &[(0, 3), (3, 3)])?;
    editor.ripple_delete_clips(&[shots[0], voices[0]])?;
    assert_eq!(positions(&editor, video), [seconds(0)?, seconds(2)?]);
    assert_eq!(positions(&editor, sound), [seconds(0)?]);
    Ok(())
}

/// Le premier et le dernier plan de « V1 » levés d'un geste : leurs trous
/// restent, le plan du milieu ne bouge pas.
#[test]
fn a_lift_of_a_selection_leaves_each_gap() -> TestResult {
    let mut editor = editor()?;
    let (video, shots) = track_of(&mut editor, "V1", &[(0, 2), (2, 2), (4, 2)])?;
    editor.lift_clips(&[shots[0], shots[2]])?;
    assert_eq!(positions(&editor, video), [seconds(2)?]);
    Ok(())
}

/// Une sélection dont un clip est sur une piste verrouillée, ou qui nomme
/// deux fois le même, est refusée entière : rien n'est retiré.
#[test]
fn a_selection_refused_on_one_clip_removes_none() -> TestResult {
    let mut editor = editor()?;
    let (_, shots) = track_of(&mut editor, "V1", &[(0, 2), (2, 2)])?;
    let (locked, voices) = track_of(&mut editor, "A1", &[(0, 4)])?;
    editor.set_locked(locked, true)?;
    let before = shape(editor.timeline());
    let refused = editor.ripple_delete_clips(&[shots[0], voices[0]]);
    assert_eq!(refused, Err(Error::TrackLocked { track: locked }));
    assert_eq!(shape(editor.timeline()), before, "verrou");
    let twice = editor.lift_clips(&[shots[0], shots[1], shots[0]]);
    assert_eq!(twice, Err(Error::UnknownClip { clip: shots[0] }));
    assert_eq!(shape(editor.timeline()), before, "deux fois le même");
    Ok(())
}

/// Un plan relu hors trame, comme un projet d'avant SV-266 le porte :
/// `[0, 1/2)`, douze trames et demie à 25 i/s. Nommé par son identifiant,
/// il se lève comme il se retire en refermant, sans que la trame juge une
/// borne que l'appelant n'a pas écrite.
#[test]
fn a_clip_off_the_frame_is_lifted_as_it_is_ripple_deleted() -> Result<(), Box<dyn StdError>> {
    let mut editor = editor()?;
    let (video, shots) = track_of(&mut editor, "V1", &[(0, 1), (2, 1)])?;
    let mut written = serde_json::to_value(editor.timeline())?;
    written["tracks"][0]["clips"][0]["source"]["duration"] = json!("1/2");
    let depth = NonZeroUsize::new(100).ok_or("profondeur nulle")?;
    let removals: [(Removal, Timecode); 2] = [
        (Editor::lift_clips, seconds(2)?),
        (Editor::ripple_delete_clips, Timecode::new(3, 2)?),
    ];
    for (removal, kept) in removals {
        let timeline: Timeline = serde_json::from_value(written.clone())?;
        assert_eq!(timeline.validate().len(), 1, "la fin du plan, hors trame");
        let mut editor = Editor::new(timeline, depth);
        removal(&mut editor, &[shots[0]])?;
        assert_eq!(positions(&editor, video), [kept]);
    }
    Ok(())
}
