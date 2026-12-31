//! La zone sûre et les zones à éviter (SV-477, SV-478).
//!
//! L'image est verticale, 1080 × 1920. « Au centre » à 48 px est estimé à
//! 36 + 8 × 28 = 260 px de large, 25 % de l'image, et 57 px de haut,
//! 3 % : ancré en son centre à (50, 50), il occupe x 38 à 63, y 49 à 52.

use super::*;
use crate::mix_check::Defect;
use crate::publish_check::{Area, Avoid, Spot, SubtitleBand, subject_alerts};

/// Le sujet, au milieu de l'image : x 30 à 70, y 40 à 60.
const SUBJECT: Area = Area {
    x: 30,
    y: 40,
    w: 40,
    h: 20,
};

#[test]
fn a_title_over_the_subject_is_moved_to_the_nearest_free_place() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    let layer = title(&mut timeline, text, (0, 10), ("Au centre", 50, 50))?;
    let avoid = [Avoid {
        area: SUBJECT,
        clip: None,
        during: None,
    }];
    let mut aimed = brief(Network::TikTok);
    aimed.avoid = &avoid;
    let tip = advice(&timeline, &aimed, Topic::SafeZone)?;
    assert_eq!(tip.verdict, Verdict::Review);
    // Descendre de 11 % suffit (haut à 60) ; monter en demanderait 12.
    assert_eq!(
        tip.spots,
        [Spot {
            layer: Some(layer),
            x: 50,
            y: 61
        }]
    );
    Ok(())
}

#[test]
fn a_zone_of_one_shot_counts_only_while_that_shot_plays() -> TestResult {
    let mut timeline = timeline()?;
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    let shot = lay(&mut timeline, video, media, (0, 10))?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (20, 30), ("Au centre", 50, 50))?;
    let avoid = [Avoid {
        area: SUBJECT,
        clip: Some(shot),
        during: None,
    }];
    let mut aimed = brief(Network::TikTok);
    aimed.avoid = &avoid;
    let tip = advice(&timeline, &aimed, Topic::SafeZone)?;
    assert_eq!((tip.verdict, tip.spots.len()), (Verdict::Good, 0));
    assert!(subject_alerts(&timeline, &avoid, None).is_empty());
    Ok(())
}

#[test]
fn subtitles_under_the_interface_are_raised_above_it() -> TestResult {
    let timeline = timeline()?;
    let mut aimed = brief(Network::TikTok);
    // 100 px du bas : le bas à 94 %, sous les 20 % de TikTok.
    aimed.subtitles = Some(SubtitleBand {
        size_px: 48,
        margin_px: 100,
    });
    let tip = advice(&timeline, &aimed, Topic::SafeZone)?;
    assert_eq!(
        tip.spots,
        [Spot {
            layer: None,
            x: 50,
            y: 80
        }]
    );
    Ok(())
}

#[test]
fn a_title_over_the_subject_raises_an_alert_naming_it() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    let layer = title(&mut timeline, text, (0, 10), ("Au centre", 50, 50))?;
    title(&mut timeline, text, (10, 20), ("En haut", 50, 20))?;
    let avoid = [Avoid {
        area: SUBJECT,
        clip: None,
        during: None,
    }];
    let alerts = subject_alerts(&timeline, &avoid, None);
    let defects: Vec<Defect> = alerts.iter().map(|alert| alert.defect).collect();
    assert_eq!(defects, [Defect::TextOverSubject { layer }]);
    assert_eq!(alerts[0].tracks, [text]);
    Ok(())
}

#[test]
fn subtitles_over_the_subject_raise_an_alert_for_the_whole_video() -> TestResult {
    let mut timeline = timeline()?;
    let text = timeline.add_track(TrackKind::Text, "Titres")?;
    title(&mut timeline, text, (0, 20), ("En haut", 50, 20))?;
    // 900 px du bas : le bas des sous-titres à 53 %, dans le sujet.
    let band = SubtitleBand {
        size_px: 48,
        margin_px: 900,
    };
    let avoid = [Avoid {
        area: SUBJECT,
        clip: None,
        during: None,
    }];
    let alerts = subject_alerts(&timeline, &avoid, Some(band));
    let defects: Vec<Defect> = alerts.iter().map(|alert| alert.defect).collect();
    assert_eq!(defects, [Defect::SubtitlesOverSubject]);
    assert_eq!(alerts[0].range.end(), timeline.duration());
    Ok(())
}
