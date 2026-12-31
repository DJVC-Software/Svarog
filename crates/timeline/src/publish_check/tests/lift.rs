//! Les sous-titres qui s'écartent d'un sujet qui bouge (SV-486).
//!
//! Une réplique normale occupe x 10 à 90, y 85 à 90 ; le sujet descend
//! image par image vers le bas de l'image.

use super::*;
use crate::mix_check::Defect;
use crate::publish_check::{Area, Avoid, Caption, Lift, caption_alerts, lift};

/// La place d'une réplique à sa marge normale.
const NORMAL: Area = Area {
    x: 10,
    y: 85,
    w: 80,
    h: 5,
};

/// Une réplique sur `[from, to)`, en dixièmes.
fn caption((from, to): (i64, i64)) -> Result<Caption, Error> {
    Ok(Caption {
        range: TimeRange::new(at(from)?, at(to - from)?)?,
        block: NORMAL,
    })
}

/// Le sujet à `top` %, haut de 20 %, pendant `[from, to)` en dixièmes.
fn subject(top: i64, (from, to): (i64, i64)) -> Result<Avoid, Error> {
    Ok(Avoid {
        area: Area {
            x: 30,
            y: top,
            w: 40,
            h: 20,
        },
        clip: None,
        during: Some(TimeRange::new(at(from)?, at(to - from)?)?),
    })
}

#[test]
fn a_caption_far_from_the_subject_keeps_its_place() -> TestResult {
    let lifts = lift(
        &timeline()?,
        &[caption((0, 10))?],
        &[subject(10, (0, 10))?],
        None,
    );
    assert_eq!(lifts[0].bottom, 90);
    assert!(lifts[0].clear);
    Ok(())
}

#[test]
fn a_caption_clears_every_frame_of_the_subject_it_spans_at_one_height() -> TestResult {
    // Le sujet descend de 50 à 78 % pendant la réplique : elle doit
    // éviter les deux images à la fois, d'une seule hauteur.
    let avoid = [subject(50, (0, 5))?, subject(78, (5, 10))?];
    let lifts = lift(&timeline()?, &[caption((0, 10))?], &avoid, None);
    let Lift { bottom, clear, .. } = lifts[0];
    assert!(clear);
    let placed = Area {
        y: bottom - NORMAL.h,
        ..NORMAL
    };
    assert!(avoid.iter().all(|zone| !placed.overlaps(&zone.area)));
    // Entre les deux images (70 à 78 %), la place libre la plus proche.
    assert_eq!(bottom, 78);
    Ok(())
}

#[test]
fn a_subject_outside_the_caption_time_does_not_move_it() -> TestResult {
    let lifts = lift(
        &timeline()?,
        &[caption((0, 10))?],
        &[subject(80, (10, 20))?],
        None,
    );
    assert_eq!(lifts[0].bottom, 90);
    Ok(())
}

#[test]
fn a_caption_stays_inside_the_network_safe_zone() -> TestResult {
    // TikTok couvre les 20 % du bas : la réplique remonte à 80 % sans
    // sujet du tout.
    let lifts = lift(
        &timeline()?,
        &[caption((0, 10))?],
        &[],
        Some(Network::TikTok),
    );
    assert_eq!(lifts[0].bottom, 80);
    assert!(lifts[0].clear);
    Ok(())
}

#[test]
fn a_subject_filling_the_safe_zone_keeps_the_least_covering_place_and_says_so() -> TestResult {
    let whole = Avoid {
        area: Area {
            x: 0,
            y: 5,
            w: 100,
            h: 80,
        },
        ..subject(0, (0, 10))?
    };
    let lifts = lift(
        &timeline()?,
        &[caption((0, 10))?],
        &[whole],
        Some(Network::TikTok),
    );
    assert!(!lifts[0].clear);
    assert!(
        (10..=80).contains(&(lifts[0].bottom - NORMAL.h)),
        "dans les marges"
    );
    Ok(())
}

#[test]
fn a_caption_over_a_moving_subject_is_alerted_for_its_own_time() -> TestResult {
    let captions = [caption((0, 10))?, caption((10, 20))?];
    let alerts = caption_alerts(&timeline()?, &captions, &[subject(80, (12, 14))?]);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].defect, Defect::SubtitlesOverSubject);
    assert_eq!(alerts[0].range, captions[1].range);
    Ok(())
}
