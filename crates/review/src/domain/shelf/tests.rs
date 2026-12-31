//! La pose d'un fichier de la bibliothèque (`shelf.rs`), sur la scène du
//! projet de test : V1, la piste 4, puis Voix, la piste 5, où la voix est
//! le clip 9 ; au catalogue, voix.wav, le média 3, dure 10 s ; à 24 i/s.
//! Chaque attendu est écrit à la main depuis ces nombres.

use serde_json::{Value, json};
use svarog_timeline::{TimeRange, Timecode};

use super::{Shelf, Shelved};
use crate::domain::edit::tests::{TestResult, add_v2, at, clip, lock, scene, track};
use crate::domain::{Edit, Op};

/// Une piste de son ouverte et vide, `name`, la piste `id`, posée au rang
/// `rank` des pistes de la page.
fn audio(reply: &mut Value, rank: usize, name: &str, id: &str) {
    let added = json!({
        "clip_count": 0, "kind": "audio", "layer_count": 0,
        "locked": false, "muted": false, "name": name, "track_id": id
    });
    if let Some(tracks) = reply["tracks"].as_array_mut() {
        tracks.insert(rank, added);
    }
}

/// voix.wav, rangé sous `shelf`, la tête de lecture en `at`.
fn shelved(shelf: Shelf, at: Timecode) -> Shelved {
    Shelved {
        shelf,
        name: "voix.wav".to_owned(),
        at,
        track: None,
    }
}

/// L'insertion de voix.wav entier, ses 10 s, sur la piste `on` en `at`.
fn laid(on: &str, at: Timecode) -> Result<Edit, Box<dyn std::error::Error>> {
    Ok(Edit {
        op: Op::Insert {
            track: track(on),
            at,
            media: "3".to_owned(),
            source: TimeRange::new(Timecode::ZERO, Timecode::new(10, 1)?)?,
        },
        guard: Vec::new(),
    })
}

/// Une musique sans piste « Musique » va sur la première piste de son,
/// entière, à la trame la plus proche de la tête de lecture : 1/10 s,
/// 2,4 trames, la trame 2, 1/12 s.
///
/// Les mutations qu'elle tue : la tête de lecture hors trame ; une piste
/// d'images prise pour un son.
#[test]
fn a_sound_goes_whole_to_the_first_audio_track_at_the_playhead_frame() -> TestResult {
    let scene = scene(|_| {})?;
    let edit = shelved(Shelf::Music, at(1, 10)?).edit(&scene, None);
    assert_eq!(edit, Some(laid("5", at(1, 12)?)?));
    Ok(())
}

/// La mutation qu'elle tue : le nom de la catégorie ignoré, la voix posée
/// sur la première piste de son, « Ambiance ».
#[test]
fn a_track_named_like_the_category_comes_before_the_first_audio_track() -> TestResult {
    let scene = scene(|reply| audio(reply, 1, "Ambiance", "10"))?;
    let edit = shelved(Shelf::Voices, Timecode::ZERO).edit(&scene, None);
    assert_eq!(edit, Some(laid("5", Timecode::ZERO)?));
    Ok(())
}

/// La mutation qu'elle tue : la piste au nom de la catégorie préférée à
/// celle du clip que l'humain a choisi.
#[test]
fn the_track_of_the_chosen_clip_comes_first() -> TestResult {
    let scene = scene(|reply| audio(reply, 1, "Musique", "10"))?;
    let edit = shelved(Shelf::Music, Timecode::ZERO).edit(&scene, Some(&clip("9")));
    assert_eq!(edit, Some(laid("5", Timecode::ZERO)?));
    Ok(())
}

/// La mutation qu'elle tue : un son posé sur V1 parce que le clip choisi
/// y est.
#[test]
fn a_chosen_clip_on_a_video_track_does_not_take_a_sound() -> TestResult {
    let scene = scene(|_| {})?;
    let edit = shelved(Shelf::Effects, Timecode::ZERO).edit(&scene, Some(&clip("6")));
    assert_eq!(edit, Some(laid("5", Timecode::ZERO)?));
    Ok(())
}

/// La mutation qu'elle tue : une image posée sur une piste de son.
#[test]
fn an_image_goes_to_a_video_track() -> TestResult {
    let scene = scene(|_| {})?;
    let edit = shelved(Shelf::Images, Timecode::ZERO).edit(&scene, None);
    assert_eq!(edit, Some(laid("4", Timecode::ZERO)?));
    Ok(())
}

/// La mutation qu'elle tue : la piste verrouillée proposée, que le
/// serveur refuserait en `track_locked`.
#[test]
fn a_locked_track_receives_nothing() -> TestResult {
    let scene = scene(|reply| lock(reply, 1))?;
    assert_eq!(
        shelved(Shelf::Music, Timecode::ZERO).edit(&scene, None),
        None
    );
    Ok(())
}

/// La mutation qu'elle tue : un autre média du catalogue pris à la place
/// du fichier qui n'est pas entré.
#[test]
fn a_file_the_project_does_not_carry_is_not_laid() -> TestResult {
    let scene = scene(|_| {})?;
    let mut missing = shelved(Shelf::Music, Timecode::ZERO);
    missing.name = "absent.wav".to_owned();
    assert_eq!(missing.edit(&scene, None), None);
    Ok(())
}

/// voix.wav glissé de Musique et lâché sur « Ambiance », la piste 10, à
/// 1/10 s : il s'y pose, à la trame 2, et non sur la première piste de son.
///
/// La mutation qu'elle tue : la piste du lâcher ignorée, la règle de
/// `Ajouter` appliquée.
#[test]
fn a_dropped_file_lands_on_the_track_under_the_pointer() -> TestResult {
    let scene = scene(|reply| audio(reply, 1, "Ambiance", "10"))?;
    let mut dropped = shelved(Shelf::Music, at(1, 10)?);
    dropped.track = Some(track("10"));
    assert_eq!(dropped.edit(&scene, None), Some(laid("10", at(1, 12)?)?));
    Ok(())
}

/// Un son lâché sur V1, une piste d'images, va sur la première piste de
/// son, la piste 5, à l'instant du lâcher.
///
/// La mutation qu'elle tue : la piste du lâcher prise sans juger sa nature,
/// un son posé sur une piste d'images.
#[test]
fn a_sound_dropped_on_a_video_track_goes_where_add_would_send_it() -> TestResult {
    let scene = scene(|_| {})?;
    let mut dropped = shelved(Shelf::Effects, Timecode::new(2, 1)?);
    dropped.track = Some(track("4"));
    assert_eq!(
        dropped.edit(&scene, None),
        Some(laid("5", Timecode::new(2, 1)?)?)
    );
    Ok(())
}

/// Une image lâchée sur V2, la piste vidéo du dessus, y est posée, et non
/// sur V1, la première piste d'images (SV-401).
///
/// La mutation qu'elle tue : la piste du dépôt ignorée pour une image.
#[test]
fn an_image_dropped_on_the_upper_video_track_is_laid_there() -> TestResult {
    let scene = scene(add_v2)?;
    let dropped = Shelved {
        shelf: Shelf::Images,
        name: "plan1.mp4".to_owned(),
        at: Timecode::ZERO,
        track: Some(track("10")),
    };
    let expected = Edit {
        op: Op::Insert {
            track: track("10"),
            at: Timecode::ZERO,
            media: "0".to_owned(),
            source: TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?,
        },
        guard: Vec::new(),
    };
    assert_eq!(dropped.edit(&scene, None), Some(expected));
    Ok(())
}
