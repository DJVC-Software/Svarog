//! Le moniteur dans le modèle (SV-357, `domain/monitor.rs`) : une image en
//! vol à la fois, la dernière visée retenue pendant son vol, et une scène
//! nouvelle qui fait redemander l'image du même instant.

use svarog_timeline::Timecode;

use super::{TestResult, attached, read};
use crate::domain::{Call, Delivery, Phase, Review, Said, Shot};

/// L'instant `num`/24 s, sur la grille du projet de test.
fn frame(num: i64) -> Result<Timecode, svarog_timeline::Error> {
    Timecode::new(num, 24)
}

/// Une image de deux pixels sur un, rendue à l'instant `at`.
fn shot(at: Timecode) -> Shot {
    Shot {
        at,
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
    }
}

/// L'image que le moniteur de `review` montre.
fn shown(review: &Review) -> Option<Shot> {
    let Phase::Attached(desk) = review.phase() else {
        return None;
    };
    desk.monitor().shot().map(|(shot, _)| shot.clone())
}

/// Le critère : pendant le rendu d'une image, trois déplacements de la tête
/// de lecture ne font partir qu'une image de plus, à la dernière position.
///
/// Les mutations qu'elle tue, dans `domain/monitor.rs` : chaque visée
/// envoyée pendant un vol ; la première visée retenue au lieu de la
/// dernière ; la visée retenue jamais envoyée à la réponse.
#[test]
fn three_aims_during_a_render_send_one_more_image_at_the_last() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.frame(frame(0)?), Some(Call::Frame(frame(0)?, None)));
    for num in [1, 2, 3] {
        assert_eq!(review.frame(frame(num)?), None);
    }
    let next = review.deliver(Delivery::Framed(Ok(shot(frame(0)?))))?;
    assert_eq!(next, Some(Call::Frame(frame(3)?, None)));
    assert_eq!(review.deliver(Delivery::Framed(Ok(shot(frame(3)?))))?, None);
    assert_eq!(shown(&review), Some(shot(frame(3)?)));
    Ok(())
}

/// Une image montrée ne se redemande pas ; la même visée sur une scène
/// relue, si.
///
/// Les mutations qu'elles tuent : l'image redemandée à chaque visée ; la
/// génération de la scène jamais comptée (`domain/desk.rs`).
#[test]
fn a_reread_scene_asks_again_for_the_image_of_the_same_instant() -> TestResult {
    let mut review = attached()?;
    let at = frame(36)?;
    assert_eq!(review.frame(at), Some(Call::Frame(at, None)));
    review.deliver(Delivery::Framed(Ok(shot(at))))?;
    assert_eq!(review.frame(at), None);
    assert_eq!(review.reread(), Some(Call::Reread));
    review.deliver(read(None)?)?;
    assert_eq!(review.frame(at), Some(Call::Frame(at, None)));
    Ok(())
}

/// Une image refusée laisse son constat au moniteur et garde l'image
/// d'avant ; elle ne touche pas l'appel du bureau.
///
/// La mutation qu'elle tue : le refus d'une image remis au bureau, qui le
/// rejetterait comme une réponse qu'aucun appel n'attend.
#[test]
fn a_refused_image_keeps_the_last_one_and_says_why() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.frame(frame(0)?), Some(Call::Frame(frame(0)?, None)));
    review.deliver(Delivery::Framed(Ok(shot(frame(0)?))))?;
    assert_eq!(
        review.frame(frame(48)?),
        Some(Call::Frame(frame(48)?, None))
    );
    review.deliver(Delivery::Framed(Err(Said::Unexpected)))?;
    let Phase::Attached(desk) = review.phase() else {
        return Err("plus de scène".into());
    };
    assert_eq!(desk.monitor().said(), Some(&Said::Unexpected));
    assert_eq!(shown(&review), Some(shot(frame(0)?)));
    assert!(!desk.busy());
    Ok(())
}
