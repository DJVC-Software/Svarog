//! Ce que la fenêtre fait d'un clip choisi et d'une piste sans la souris
//! (SV-364, `clip.rs`, `track.rs`), sur la scène du projet de test.

use svarog_timeline::{Ratio, TrackKind};

use super::*;

/// L'opération que propose `edit`, sans sa garde, toujours vide ici.
fn op(edit: Option<Edit>) -> Result<Op, String> {
    let edit = edit.ok_or("aucune opération")?;
    if !edit.guard.is_empty() {
        return Err(format!("une garde : {:?}", edit.guard));
    }
    Ok(edit.op)
}

#[test]
fn delete_closes_the_gap_and_shift_delete_leaves_it() -> TestResult {
    let scene = scene(|_| {})?;
    for gap in [Gap::Close, Gap::Leave] {
        let scrap = op(Edit::scrap(&scene, &[clip("7")], gap))?;
        assert_eq!(
            scrap,
            Op::Scrap {
                clips: vec![clip("7")],
                gap
            }
        );
    }
    Ok(())
}

/// Un membre de son groupe sur une piste verrouillée n'arrête pas le
/// retrait : le serveur ne retire que le clip nommé.
#[test]
fn a_clip_on_a_locked_track_is_not_removed_but_one_linked_to_it_is() -> TestResult {
    let locked = scene(|reply| lock(reply, 0))?;
    assert_eq!(Edit::scrap(&locked, &[clip("8")], Gap::Close), None);
    let member = scene(|reply| {
        lock(reply, 1);
        link(reply, &[2, 3]);
    })?;
    let scrap = op(Edit::scrap(&member, &[clip("8")], Gap::Leave))?;
    assert_eq!(
        scrap,
        Op::Scrap {
            clips: vec![clip("8")],
            gap: Gap::Leave
        }
    );
    assert_eq!(Edit::scrap(&member, &[clip("404")], Gap::Leave), None);
    Ok(())
}

#[test]
fn a_typed_speed_changes_the_clip_and_its_own_speed_sends_nothing() -> TestResult {
    let plain = scene(|_| {})?;
    let speed = op(Edit::speed(&plain, &clip("6"), "0,5"))?;
    let half = Ratio::new(1, 2)?;
    assert_eq!(
        speed,
        Op::Speed {
            clip: clip("6"),
            speed: half
        }
    );
    assert_eq!(Edit::speed(&plain, &clip("6"), "1"), None);
    assert_eq!(Edit::speed(&plain, &clip("6"), "vite"), None);
    let locked = scene(|reply| lock(reply, 0))?;
    assert_eq!(Edit::speed(&locked, &clip("6"), "2"), None);
    Ok(())
}

/// Le projet porte une piste vidéo, V1, et une audio, Voix : l'audio
/// neuve est la deuxième de sa nature, la piste de titres la première.
#[test]
fn a_new_track_is_named_by_its_kind_and_its_rank_among_them() -> TestResult {
    let scene = scene(|_| {})?;
    let named = |kind| match Edit::add_track(&scene, kind).map(|edit| edit.op) {
        Some(Op::AddTrack { name, .. }) => name,
        other => format!("{other:?}"),
    };
    assert_eq!(named(TrackKind::Audio), "Audio 2");
    assert_eq!(named(TrackKind::Text), "Titres 1");
    Ok(())
}

#[test]
fn an_open_track_is_removed_and_a_locked_one_is_not() -> TestResult {
    let scene = scene(|reply| lock(reply, 1))?;
    let removed = op(Edit::remove_track(&scene, &track("4")))?;
    assert_eq!(removed, Op::RemoveTrack { track: track("4") });
    assert_eq!(Edit::remove_track(&scene, &track("5")), None);
    assert_eq!(Edit::remove_track(&scene, &track("404")), None);
    Ok(())
}

/// Voix verrouillée : la taire part, la verrouiller encore ne part pas,
/// la déverrouiller part.
#[test]
fn a_track_setting_sends_only_a_change() -> TestResult {
    let scene = scene(|reply| lock(reply, 1))?;
    let voix = track("5");
    let set = |setting| Edit::set_track(&scene, &voix, setting);
    let muted = op(set(TrackSetting::Muted(true)))?;
    let setting = TrackSetting::Muted(true);
    assert_eq!(
        muted,
        Op::SetTrack {
            track: voix.clone(),
            setting
        }
    );
    assert_eq!(set(TrackSetting::Muted(false)), None);
    assert_eq!(set(TrackSetting::Locked(true)), None);
    let open = op(set(TrackSetting::Locked(false)))?;
    let setting = TrackSetting::Locked(false);
    assert_eq!(
        open,
        Op::SetTrack {
            track: voix,
            setting
        }
    );
    Ok(())
}

/// Le rendu superpose les pistes vidéo (SV-401) : le projet de test en
/// porte une, et une seconde se propose et se nomme « Vidéo 2 » ; une
/// piste de sous-titres ne s'ajoute pas par ce choix.
#[test]
fn a_second_video_track_is_offered_and_named_by_its_rank() -> TestResult {
    let with_v1 = scene(|_| {})?;
    let video = Edit::add_track(&with_v1, TrackKind::Video).map(|edit| edit.op);
    let name = "Vidéo 2".to_owned();
    assert_eq!(
        video,
        Some(Op::AddTrack {
            kind: TrackKind::Video,
            name
        })
    );
    assert_eq!(Edit::add_track(&with_v1, TrackKind::Subtitle), None);
    Ok(())
}
