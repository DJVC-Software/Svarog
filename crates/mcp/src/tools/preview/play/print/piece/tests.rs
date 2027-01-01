//! L'empreinte d'un morceau, sur des timelines bâties par le domaine : une
//! retouche ne change que les morceaux qu'elle touche.

use std::error::Error as StdError;
use std::path::PathBuf;

use svarog_media::MediaIndex;
use svarog_timeline::{ColorGrade, Level, TimeRange, Timeline, fixtures};

use super::super::tests::{index, retouched, seconds};
use super::super::{Montage, piece_print};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les empreintes des morceaux `[0, 2)`, `[2, 4)` et `[4, 5)` de
/// `timeline` sur `media` : ceux que `cuts.rs` tire de ces fixtures.
fn prints(timeline: &Timeline, media: &MediaIndex) -> Result<Vec<String>, Box<dyn StdError>> {
    let written = serde_json::to_value(timeline)?;
    let montage = Montage {
        written: &written,
        duration: timeline.duration(),
        media,
    };
    let mut prints = Vec::new();
    for (start, length) in [(0, 2), (2, 2), (4, 1)] {
        let range = TimeRange::new(seconds(start)?, seconds(length)?)?;
        prints.push(piece_print(&montage, timeline, range)?);
    }
    Ok(prints)
}

#[test]
fn a_color_change_changes_only_the_pieces_of_its_clip() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    retouched(&mut timeline, (0, 3), |clip| {
        clip.color = ColorGrade {
            saturation: Level::new(0)?,
            ..ColorGrade::NEUTRAL
        };
        Ok(())
    })?;
    let after = prints(&timeline, &media)?;
    assert_eq!(after[0], before[0], "le premier clip n'a pas changé");
    assert_ne!(after[1], before[1]);
    assert_ne!(after[2], before[2]);
    Ok(())
}

#[test]
fn a_title_changes_only_the_pieces_it_shows_in() -> TestResult {
    let mut timeline = fixtures::with_text_layers()?;
    let media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    let two = seconds(2)?;
    let mut layer = timeline
        .tracks()
        .iter()
        .flat_map(svarog_timeline::Track::layers)
        .find(|layer| layer.range.start() == two)
        .ok_or("calque absent")?
        .clone();
    layer.set_content("Autre titre")?;
    timeline.replace_layer(layer)?;
    let after = prints(&timeline, &media)?;
    assert_eq!(after[0], before[0], "le titre de [0, 2) n'a pas changé");
    assert_ne!(after[1], before[1]);
    assert_ne!(after[2], before[2]);
    Ok(())
}

#[test]
fn a_fade_is_in_the_print_of_the_piece_it_touches() -> TestResult {
    let mut timeline = fixtures::with_transition()?;
    let media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    let video = timeline.tracks()[0].id();
    let track = timeline.track_mut(video).ok_or("piste V1")?;
    track.remove_transition(seconds(2)?).ok_or("fondu absent")?;
    let after = prints(&timeline, &media)?;
    // L'emprise [1,75 ; 2,25) touche les deux premiers morceaux, pas le
    // dernier.
    assert_ne!(after[0], before[0]);
    assert_ne!(after[1], before[1]);
    assert_eq!(after[2], before[2]);
    Ok(())
}

#[test]
fn a_proxy_and_the_media_a_piece_does_not_show_leave_its_print() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let mut media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    let second = timeline.tracks()[0]
        .clip_at(seconds(3)?)
        .ok_or("clip absent")?
        .media;
    media.set_proxy(second, PathBuf::from("cache").join("b-540.mp4"))?;
    assert_eq!(prints(&timeline, &media)?, before);
    let mut fewer = media.clone();
    fewer.remove(second)?;
    let after = prints(&timeline, &fewer)?;
    assert_eq!(
        after[0], before[0],
        "le premier morceau ne montre pas ce média"
    );
    assert_ne!(after[1], before[1]);
    Ok(())
}

/// Une analyse de stabilisation finie (SV-522) change l'image du clip
/// qui la lit : les morceaux rendus avant elle ne servent plus.
#[test]
fn a_finished_analysis_changes_the_pieces_of_its_media() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    retouched(&mut timeline, (0, 3), |clip| {
        clip.stabilization.enabled = true;
        Ok(())
    })?;
    let media = index(&timeline, &[])?;
    let before = prints(&timeline, &media)?;
    let clip = timeline.tracks()[0]
        .clips()
        .values()
        .nth(1)
        .ok_or("clip absent")?;
    let media = media.with_steadied((clip.media, 5), "analyse.trf".to_owned());
    let after = prints(&timeline, &media)?;
    assert_ne!(after[1], before[1]);
    assert_ne!(after[2], before[2]);
    Ok(())
}
