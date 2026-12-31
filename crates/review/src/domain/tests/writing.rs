//! Les écritures du modèle (SV-242) : un geste proposé une fois la scène
//! montrée, une écriture en vol à la fois, et ce que sa réponse change à
//! ce que la fenêtre tient.

use serde_json::json;

use super::*;
use crate::domain::edit::tests::{at, clip, plan3, scene as edited_scene, track};

/// Plan3 déplacé en 151/24 sur V1.
pub(super) fn gesture() -> Result<Edit, Box<dyn StdError>> {
    Ok(Edit {
        op: Op::Move {
            clip: clip("8"),
            track: track("4"),
            at: at(151, 24)?,
        },
        guard: vec![plan3()?],
    })
}

/// La scène qu'une écriture relit : plan3 en 7 s.
pub(super) fn later() -> Result<Scene, Box<dyn StdError>> {
    edited_scene(|reply| reply["clips"][2]["position"] = json!("7/1"))
}

pub(super) fn desk(review: &Review) -> Result<&Desk, String> {
    match review.phase() {
        Phase::Attached(desk) => Ok(desk),
        other => Err(format!("aucune scène : {other:?}")),
    }
}

/// Une fenêtre dont une écriture est en vol.
pub(super) fn writing() -> Result<Review, Box<dyn StdError>> {
    let mut review = attached()?;
    review
        .propose(gesture()?)
        .ok_or("l'écriture n'est pas partie")?;
    Ok(review)
}

/// Les mutations qu'il tue : une écriture proposée sans regarder celle en
/// vol, deux écritures dans la file ; un geste proposé avant toute scène.
#[test]
fn a_gesture_is_proposed_once_the_scene_is_shown_and_one_at_a_time() -> TestResult {
    let mut early = reading()?;
    assert_eq!(early.propose(gesture()?), None);
    let mut review = attached()?;
    assert!(!desk(&review)?.writing());
    let expected = Call::Write(gesture()?);
    assert_eq!(review.propose(gesture()?), Some(expected));
    assert!(desk(&review)?.writing());
    assert_eq!(review.propose(gesture()?), None);
    Ok(())
}

/// La scène relue remplace la scène montrée, et un geste peut repartir.
///
/// Les mutations qu'il tue : la relecture ignorée, la scène d'avant
/// restant montrée ; l'écriture tenue pour en vol après sa réponse, et
/// plus aucun geste ne part.
#[test]
fn the_scene_a_write_rereads_replaces_the_one_shown() -> TestResult {
    let mut review = writing()?;
    let wrote = Delivery::Wrote {
        said: None,
        scene: later()?,
    };
    assert_eq!(review.deliver(wrote)?, None);
    let desk = desk(&review)?;
    assert_eq!(desk.scene(), &later()?);
    assert_eq!(desk.said(), None);
    assert!(!desk.writing());
    assert!(review.propose(gesture()?).is_some());
    Ok(())
}

/// L'agent tient le projet : l'ouverture est refusée, rien n'est relu, la
/// scène reste la dernière lue, et le refus se dit tel qu'il est écrit.
///
/// Les mutations qu'il tue : le refus d'une écriture laissé au chemin de
/// l'attache (`domain.rs`), qui ne l'attend pas ; un constat ajouté au
/// refus (`desk.rs`) ; l'écriture tenue pour en vol après sa réponse.
#[test]
fn a_refused_write_keeps_the_scene_and_says_the_refusal_as_written() -> TestResult {
    let mut review = writing()?;
    assert_eq!(review.deliver(Delivery::Refused(locked()))?, None);
    let desk = desk(&review)?;
    assert_eq!(desk.scene(), &scene()?);
    assert_eq!(desk.said(), Some(&Said::Refused(locked())));
    assert_eq!(desk.said().and_then(Said::label), None);
    assert!(!desk.writing());
    Ok(())
}

/// L'opération est passée, sa relecture non : la scène reste celle d'avant
/// le geste, et ce qui a empêché la relecture est tenu à part de ce que
/// l'écriture laisse à dire ; le geste suivant l'efface.
///
/// Les mutations qu'il tue, dans `desk.rs` : cette réponse prise pour une
/// réponse qu'aucun appel n'attend, la fenêtre en vol pour toujours ; ce
/// qui a empêché la relecture perdu ; tenu encore après le départ d'un
/// autre appel.
#[test]
fn an_unread_write_keeps_the_scene_and_says_why_apart() -> TestResult {
    let mut review = writing()?;
    let unread = Delivery::Unread {
        said: None,
        reread: Said::Refused(locked()),
    };
    assert_eq!(review.deliver(unread)?, None);
    let shown = desk(&review)?;
    assert_eq!(shown.scene(), &scene()?);
    assert_eq!(shown.said(), None);
    assert_eq!(shown.unread(), Some(&Said::Refused(locked())));
    assert!(!shown.busy());
    assert!(review.propose(gesture()?).is_some());
    assert_eq!(desk(&review)?.unread(), None);
    Ok(())
}

/// Le domaine refuse l'opération : la scène relue après le refus se
/// montre, et le refus se dit tel qu'il est écrit, sans un constat de la
/// fenêtre. Ce que la relecture rend peut différer de la scène d'avant :
/// un autre client a pu écrire entre la lecture et l'écriture.
///
/// La mutation qu'il tue, dans `desk.rs` : la scène gardée quand
/// l'écriture rend un refus, la vue restant sur un état qui n'est plus
/// celui du serveur.
#[test]
fn a_refused_operation_shows_the_scene_reread_under_its_refusal() -> TestResult {
    let mut review = writing()?;
    let refusal = Refusal {
        code: "command".to_owned(),
        message: "commande refusée : clip ClipId(8) : le voisin ClipId(9) bloque".to_owned(),
    };
    let wrote = Delivery::Wrote {
        said: Some(Said::Refused(refusal.clone())),
        scene: later()?,
    };
    assert_eq!(review.deliver(wrote)?, None);
    let desk = desk(&review)?;
    assert_eq!(desk.scene(), &later()?);
    assert_eq!(desk.said(), Some(&Said::Refused(refusal)));
    assert!(!desk.writing());
    Ok(())
}

/// La garde a vu le projet changer : la scène relue se montre, et la
/// fenêtre le constate. Une réponse illisible laisse la scène et le dit.
///
/// Les mutations qu'il tue : un autre constat pour la garde ; la scène
/// relue ignorée ; la réponse illisible d'une écriture laissée au chemin
/// de l'attache (`domain.rs`), qui ne l'attend pas.
#[test]
fn what_a_write_says_is_a_short_constat_over_the_scene() -> TestResult {
    let mut stale = writing()?;
    let wrote = Delivery::Wrote {
        said: Some(Said::Stale),
        scene: later()?,
    };
    stale.deliver(wrote)?;
    let desk_stale = desk(&stale)?;
    assert_eq!(desk_stale.scene(), &later()?);
    assert_eq!(
        desk_stale.said().and_then(Said::label),
        Some("projet modifié")
    );
    let mut garbled = writing()?;
    garbled.deliver(Delivery::Unexpected)?;
    let desk_garbled = desk(&garbled)?;
    assert_eq!(desk_garbled.scene(), &scene()?);
    let said = desk_garbled.said().and_then(Said::label);
    assert_eq!(said, Some("réponse inattendue"));
    Ok(())
}

/// Ce qui était dit concernait l'écriture d'avant : une nouvelle le tait.
///
/// La mutation qu'il tue : le refus d'hier montré au-dessus du geste
/// d'aujourd'hui.
#[test]
fn a_new_write_clears_what_the_last_one_said() -> TestResult {
    let mut review = writing()?;
    review.deliver(Delivery::Refused(locked()))?;
    assert!(review.propose(gesture()?).is_some());
    assert_eq!(desk(&review)?.said(), None);
    Ok(())
}

/// Une écriture qu'aucun appel n'attend ne change rien.
///
/// La mutation qu'elle tue : la réponse d'une écriture acceptée sans
/// écriture en vol, qui remplace la scène par une relecture que la
/// fenêtre n'a pas demandée.
#[test]
fn a_write_no_call_awaits_changes_nothing() -> TestResult {
    let mut review = attached()?;
    let wrote = Delivery::Wrote {
        said: None,
        scene: later()?,
    };
    assert!(review.deliver(wrote).is_err());
    assert_eq!(review.phase(), &Phase::Attached(Desk::new(scene()?)));
    Ok(())
}

/// Le serveur meurt pendant l'écriture : la fenêtre le sait, et la
/// réponse partie avant sa mort est absorbée.
///
/// La mutation qu'il tue, dans `domain.rs` : la perte remise au bureau,
/// qui ne l'attend pas, au lieu de faire perdre la fenêtre.
#[test]
fn a_server_lost_during_a_write_is_lost_for_good() -> TestResult {
    let mut review = writing()?;
    assert_eq!(review.deliver(Delivery::Lost)?, None);
    let late = Delivery::Wrote {
        said: None,
        scene: later()?,
    };
    assert_eq!(review.deliver(late)?, None);
    assert_eq!(review.phase(), &Phase::Lost);
    Ok(())
}
