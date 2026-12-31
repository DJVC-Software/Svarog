//! Les coups d'œil de la timeline dans le modèle (SV-395,
//! `domain/glance.rs`) : un seul en vol, la dernière liste gagne, et la
//! réponse attend que la fenêtre la reprenne.

use super::{TestResult, attached};
use crate::domain::{Call, Delivery, Glance, Peak, Review, Said, Sight};

fn wave(media: &str) -> Glance {
    Glance::Wave {
        media: media.to_owned(),
        buckets: 10,
    }
}

fn peaks() -> Sight {
    Sight::Wave(vec![Peak {
        min: -125,
        max: 125,
        rms: 88,
    }])
}

#[test]
fn nothing_is_glanced_before_a_scene_is_shown() {
    let mut review = Review::new();
    assert_eq!(review.glance(vec![wave("1")]), None);
}

#[test]
fn one_glance_flies_at_a_time_and_the_next_leaves_at_its_answer() -> TestResult {
    let mut review = attached()?;
    assert_eq!(
        review.glance(vec![wave("1"), wave("2")]),
        Some(Call::Glance(wave("1")))
    );
    assert_eq!(review.glance(vec![wave("1"), wave("2")]), None);
    let next = review.deliver(Delivery::Glanced(Ok(peaks())))?;
    assert_eq!(next, Some(Call::Glance(wave("2"))));
    Ok(())
}

/// Ce que la fenêtre ne demande plus — un clip sorti de la vue — ne part
/// pas à la réponse de celui en vol.
#[test]
fn the_last_list_replaces_what_waited() -> TestResult {
    let mut review = attached()?;
    let _ = review.glance(vec![wave("1"), wave("2")]);
    assert_eq!(review.glance(vec![wave("3")]), None);
    let next = review.deliver(Delivery::Glanced(Ok(peaks())))?;
    assert_eq!(next, Some(Call::Glance(wave("3"))));
    Ok(())
}

/// Un refus aussi revient à la fenêtre : elle ne redemandera pas sans fin
/// ce que le serveur ne sait pas rendre.
#[test]
fn an_answer_waits_for_the_window_refusals_included() -> TestResult {
    let mut review = attached()?;
    let _ = review.glance(vec![wave("1")]);
    review.deliver(Delivery::Glanced(Err(Said::Unexpected)))?;
    let _ = review.glance(vec![wave("2")]);
    review.deliver(Delivery::Glanced(Ok(peaks())))?;
    let landed = review.glanced();
    assert_eq!(
        landed,
        [(wave("1"), Err(Said::Unexpected)), (wave("2"), Ok(peaks()))]
    );
    assert!(review.glanced().is_empty(), "reprises une seule fois");
    Ok(())
}
