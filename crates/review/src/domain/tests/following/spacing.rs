//! Le délai d'une relecture de suivi, compté depuis la réponse du dernier
//! appel, et la fenêtre qui revient d'un long silence (SV-276,
//! `domain/follow.rs`).

use super::*;

/// Une relecture de suivi part un quart de seconde au moins après la
/// réponse de la précédente, datée de l'image qui la lit ; l'échéance le
/// dit.
///
/// Les mutations qu'il tue, dans `domain/follow.rs` : le rythme retiré ;
/// l'échéance de la notification qui attend remplacée par celle du repli,
/// et la fenêtre immobile ne la relit qu'une minute plus tard.
#[test]
fn rereads_on_notification_leave_a_quarter_second_after_the_last_answer() -> TestResult {
    let mut review = attached()?;
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(1_000), PACE, false), Some(Call::Reread));
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(1_100), PACE, false), None);
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(1_149), PACE, false), None);
    assert_eq!(review.due(PACE), Some(at(1_399)));
    assert_eq!(review.follow(at(1_398), PACE, false), None);
    assert_eq!(review.follow(at(1_399), PACE, false), Some(Call::Reread));
    Ok(())
}

/// Une relecture lente : partie à 0, sa réponse lue à 300 ms, une
/// notification arrivée pendant qu'elle était en vol. La suivante ne part
/// qu'un quart de seconde après la réponse, pas dans l'image qui la lit :
/// sous un agent qui écrit sans pause, la fenêtre rend le verrou du projet
/// entre deux lectures, quelle que soit leur durée.
///
/// La mutation qu'il tue, dans `domain/follow.rs` : le délai compté
/// depuis le départ de la relecture précédente.
#[test]
fn a_slow_reread_is_followed_a_quarter_second_after_its_answer() -> TestResult {
    let mut review = attached()?;
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(0), PACE, false), Some(Call::Reread));
    review.deliver(Delivery::Changed)?;
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(300), PACE, false), None);
    assert_eq!(review.due(PACE), Some(at(550)));
    assert_eq!(review.follow(at(549), PACE, false), None);
    assert_eq!(review.follow(at(550), PACE, false), Some(Call::Reread));
    Ok(())
}

/// Une fenêtre réduite ne dessine rien, et ne demande rien : trois minutes
/// et plus sans image, une notification arrivée avant que le serveur ne
/// retire son abonnement. Rouverte, elle se réabonne en relisant, au lieu
/// d'une relecture qui la laisserait sourde jusqu'au repli suivant.
///
/// La mutation qu'il tue, dans `domain/follow.rs` : le silence jugé après
/// la notification que l'image lit, qui le remet à zéro.
#[test]
fn a_window_back_from_a_long_silence_subscribes_again_as_it_rereads() -> TestResult {
    let mut review = attached()?;
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(1_000), PACE, false), Some(Call::Reread));
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(1_100), PACE, false), None);
    review.deliver(Delivery::Changed)?;
    assert_eq!(
        review.follow(at(200_000), PACE, false),
        Some(Call::Fallback)
    );
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(200_100), PACE, false), None);
    Ok(())
}
