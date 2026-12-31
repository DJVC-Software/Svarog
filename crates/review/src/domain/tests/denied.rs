//! L'attache que la porte du serveur partagé refuse (SV-240, ADR 0016) :
//! le refus montré tel qu'elle l'écrit, et rien ne le reprend.

use super::*;

/// Le refus de la porte de `svarog-mcp` à un jeton absent ou faux.
fn door() -> Refusal {
    Refusal {
        code: "401".to_owned(),
        message: "jeton absent ou refusé".to_owned(),
    }
}

/// Les mutations qu'il tue : le constat « serveur perdu » au lieu du
/// refus ; « Relire » qui reprendrait l'attache refusée comme un refus
/// d'outil, avec le même jeton.
#[test]
fn a_denied_attach_shows_the_door_refusal_and_never_calls() {
    let mut review = Review::new();
    assert!(matches!(review.deliver(Delivery::Denied(door())), Ok(None)));
    assert_eq!(review.phase(), &Phase::Denied(door()));
    assert_eq!(review.phase().label(), None);
    assert_eq!(review.reread(), None);
    assert_eq!(review.phase(), &Phase::Denied(door()));
}

/// La porte ne refuse qu'avant `initialize` : après, son refus ne répond à
/// aucun appel.
#[test]
fn a_denial_after_initialize_is_unsolicited() -> TestResult {
    let mut review = Review::new();
    review.deliver(Delivery::Ready)?;
    assert!(review.deliver(Delivery::Denied(door())).is_err());
    assert_eq!(review.phase(), &Phase::Attaching(Call::ListTools));
    Ok(())
}
