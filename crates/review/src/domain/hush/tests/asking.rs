//! La demande au serveur : partie du bureau comme une description, gardée
//! à côté de la scène, retirée par la scène suivante.

use super::*;
use crate::domain::tests::{attached, read};
use crate::domain::{Delivery, Edit, Said};

fn ask() -> Result<Hush, Box<dyn StdError>> {
    Ok(Hush {
        clip: clip("9"),
        media: "3".to_owned(),
        source: span((0, 1), (10, 1))?,
        level: -40,
    })
}

fn desk(review: &Review) -> Result<&Desk, Box<dyn StdError>> {
    match review.phase() {
        Phase::Attached(desk) => Ok(desk),
        other => Err(format!("aucune scène : {other:?}").into()),
    }
}

/// La mutation qu'il tue : une seconde demande partie pendant la première.
#[test]
fn the_silences_are_asked_once_and_kept_beside_the_scene() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.hush(ask()?), Some(Call::Hush(ask()?)));
    assert_eq!(review.hush(ask()?), None, "une demande en vol");
    let found = hushed(vec![span((2, 1), (7, 2))?]);
    review.deliver(Delivery::Hushed(found.clone()))?;
    assert_eq!(desk(&review)?.hushed(), Some(&found));
    assert!(!desk(&review)?.busy());
    Ok(())
}

/// La mutation qu'il tue : une proposition restée sur une scène que
/// l'écriture a changée, ses coupes calculées sur l'ancienne.
#[test]
fn the_next_scene_drops_the_proposal() -> TestResult {
    let mut review = attached()?;
    let _ = review.hush(ask()?);
    review.deliver(Delivery::Hushed(hushed(Vec::new())))?;
    let _ = review.propose(Edit::undo());
    let Delivery::Read { scene, .. } = read(None)? else {
        return Err("lecture attendue".into());
    };
    review.deliver(Delivery::Wrote { said: None, scene })?;
    assert_eq!(desk(&review)?.hushed(), None);
    Ok(())
}

#[test]
fn a_refused_search_says_so_and_keeps_no_proposal() -> TestResult {
    let mut review = attached()?;
    let _ = review.hush(ask()?);
    review.deliver(Delivery::Unexpected)?;
    assert_eq!(desk(&review)?.hushed(), None);
    assert_eq!(desk(&review)?.said(), Some(&Said::Unexpected));
    Ok(())
}
