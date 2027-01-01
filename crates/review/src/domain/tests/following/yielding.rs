//! Un geste fait pendant une relecture de suivi (SV-531,
//! `domain/desk/yielded.rs`) : il part derrière elle, la scène qu'elle rend
//! se montre, et le geste reste en vol jusqu'à sa propre réponse.

use super::*;

/// Une relecture de suivi en vol.
fn followed() -> Result<Review, Box<dyn StdError>> {
    let mut review = attached()?;
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(0), PACE, false), Some(Call::Reread));
    Ok(review)
}

/// LE CRITÈRE : la relecture de suivi ne tient pas le bureau ; le geste
/// part, la réponse de la relecture montre sa scène sans rien faire
/// partir, puis celle du geste le rend.
///
/// Les mutations qu'il tue, dans `domain/desk.rs` : le geste refusé tant
/// que la relecture vole ; la réponse de la relecture prise pour celle du
/// geste, qui ne serait plus attendu ; sa scène jetée.
#[test]
fn a_gesture_leaves_behind_a_follow_reread() -> TestResult {
    let mut review = followed()?;
    assert!(!desk(&review)?.busy());
    let edit = gesture()?;
    assert_eq!(review.propose(edit.clone()), Some(Call::Write(edit)));
    assert!(desk(&review)?.busy());
    let relisted = Delivery::Read {
        name: None,
        scene: later()?,
    };
    assert_eq!(review.deliver(relisted)?, None);
    assert_eq!(desk(&review)?.scene(), &later()?);
    assert!(desk(&review)?.writing());
    review.deliver(Delivery::Wrote {
        said: None,
        scene: scene()?,
    })?;
    assert!(!desk(&review)?.flying());
    assert_eq!(desk(&review)?.scene(), &scene()?);
    Ok(())
}

/// Une seule relecture cède : un second geste attend la réponse du
/// premier, et la relecture ne repart pas derrière lui.
///
/// La mutation qu'elle tue, dans `domain/desk.rs` : tout appel admis
/// derrière la relecture, trois en file.
#[test]
fn only_the_follow_yields_and_only_once() -> TestResult {
    let mut review = followed()?;
    assert!(review.propose(gesture()?).is_some());
    assert_eq!(review.propose(gesture()?), None);
    assert_eq!(review.reread(), None);
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(500), PACE, false), None);
    Ok(())
}

/// Le refus de la relecture qui a cédé se tait : le geste parti après
/// elle l'aurait tu, et c'est sa réponse qui parle.
///
/// La mutation qu'elle tue, dans `domain/desk/yielded.rs` : le refus de la
/// relecture montré au-dessus du geste en vol, puis resté après une
/// description qui ne dit rien.
#[test]
fn what_a_yielding_follow_says_is_silenced() -> TestResult {
    let mut review = followed()?;
    assert!(review.describe("1").is_some());
    review.deliver(Delivery::Refused(locked()))?;
    assert_eq!(desk(&review)?.said(), None);
    assert!(desk(&review)?.busy());
    Ok(())
}
