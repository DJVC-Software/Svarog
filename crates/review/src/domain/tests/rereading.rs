//! Les relectures du modèle (SV-240) : demandées par la fenêtre sur une
//! scène montrée sans appel en vol, ou après un refus d'attache, une à la
//! fois ; et ce que leur réponse change à ce que la fenêtre tient.

use super::writing::{desk, gesture, later, writing};
use super::*;

/// `no_project`, ce que le serveur partagé rend quand l'agent a fermé le
/// projet entre deux lectures.
pub(super) fn no_project() -> Refusal {
    Refusal {
        code: "no_project".to_owned(),
        message: "aucun projet ouvert".to_owned(),
    }
}

/// Une fenêtre dont la relecture est en vol, la scène du projet de test
/// montrée.
pub(super) fn rereading() -> Result<Review, Box<dyn StdError>> {
    let mut review = attached()?;
    review.reread().ok_or("la relecture n'est pas partie")?;
    Ok(review)
}

/// La scène reste montrée jusqu'à la réponse, qui la remplace ; une seule
/// relecture à la fois, et une autre peut repartir ensuite. C'est une
/// relecture, pas la lecture de l'attache : sur le serveur partagé, elle
/// n'ouvre rien.
///
/// Les mutations qu'il tue, dans `domain/desk.rs` : la relecture jamais
/// tenue pour en vol, et une seconde part derrière la première ; la scène
/// lue ignorée ; la relecture tenue pour en vol après sa réponse. Dans
/// `domain/ask.rs` : la scène montrée relue par la lecture de l'attache,
/// qui rouvrirait le projet donné à la place de celui que l'agent ouvre.
#[test]
fn a_shown_scene_rereads_once_and_the_read_replaces_it() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.reread(), Some(Call::Reread));
    assert!(desk(&review)?.busy());
    assert!(!desk(&review)?.writing());
    assert_eq!(review.reread(), None);
    assert_eq!(desk(&review)?.scene(), &scene()?);
    let read = Delivery::Read {
        name: None,
        scene: later()?,
    };
    assert_eq!(review.deliver(read)?, None);
    let desk_read = desk(&review)?;
    assert_eq!(desk_read.scene(), &later()?);
    assert_eq!(desk_read.said(), None);
    assert!(!desk_read.busy());
    assert_eq!(review.reread(), Some(Call::Reread));
    Ok(())
}

/// Un appel en vol à la fois, lecture ou écriture : aucun geste ne part
/// pendant une relecture, aucune relecture pendant une écriture.
///
/// La mutation qu'il tue, dans `domain/desk.rs` : un appel refusé
/// seulement derrière un appel de la même sorte.
#[test]
fn no_gesture_leaves_during_a_reread_and_no_reread_during_a_write() -> TestResult {
    let mut reading = rereading()?;
    assert_eq!(reading.propose(gesture()?), None);
    assert!(!desk(&reading)?.writing());
    let mut wrote = writing()?;
    assert_eq!(wrote.reread(), None);
    assert!(desk(&wrote)?.writing());
    Ok(())
}

/// Une relecture refusée, ou illisible, garde la scène et dit au-dessus
/// d'elle ce qui l'a empêchée : le refus tel que le serveur l'écrit, ou
/// « réponse inattendue ».
///
/// Les mutations qu'il tue, dans `domain/desk.rs` : le refus d'une
/// relecture refusé comme une réponse qu'aucun appel n'attend, la fenêtre
/// restant en vol pour toujours ; la réponse illisible d'une relecture
/// refusée de même ; un constat ajouté au refus.
#[test]
fn a_refused_reread_keeps_the_scene_and_says_why() -> TestResult {
    let mut refused = rereading()?;
    assert_eq!(refused.deliver(Delivery::Refused(no_project()))?, None);
    let desk_refused = desk(&refused)?;
    assert_eq!(desk_refused.scene(), &scene()?);
    assert_eq!(desk_refused.said(), Some(&Said::Refused(no_project())));
    assert_eq!(desk_refused.said().and_then(Said::label), None);
    assert!(!desk_refused.busy());
    let mut garbled = rereading()?;
    garbled.deliver(Delivery::Unexpected)?;
    let desk_garbled = desk(&garbled)?;
    assert_eq!(desk_garbled.scene(), &scene()?);
    let said = desk_garbled.said().and_then(Said::label);
    assert_eq!(said, Some("réponse inattendue"));
    Ok(())
}

/// Une relecture qui a vu la timeline bouger à chaque reprise garde la
/// scène et dit « projet modifié » au-dessus d'elle.
///
/// La mutation qu'il tue, dans `domain/desk.rs` : cette réponse prise pour
/// une réponse qu'aucun appel n'attend, la fenêtre en vol pour toujours.
#[test]
fn a_reread_that_saw_the_timeline_move_keeps_the_scene_and_says_projet_modifie() -> TestResult {
    let mut moved = rereading()?;
    assert_eq!(moved.deliver(Delivery::Moved)?, None);
    let desk_moved = desk(&moved)?;
    assert_eq!(desk_moved.scene(), &scene()?);
    assert_eq!(
        desk_moved.said().and_then(Said::label),
        Some("projet modifié")
    );
    assert!(!desk_moved.busy());
    Ok(())
}

/// La lecture de l'attache a vu la timeline bouger à chaque reprise : le
/// constat « projet modifié », et la relecture reprend l'attache à sa
/// lecture.
///
/// Les mutations qu'il tue, dans `domain.rs` et `domain/ask.rs` : cette
/// réponse refusée en pleine attache ; la phase sans relecture, la fenêtre
/// à relancer.
#[test]
fn an_attach_that_saw_the_timeline_move_says_projet_modifie_and_rereads() -> TestResult {
    let mut review = reading()?;
    assert_eq!(review.deliver(Delivery::Moved)?, None);
    assert_eq!(review.phase(), &Phase::Moved);
    assert_eq!(review.phase().label(), Some("projet modifié"));
    assert_eq!(review.reread(), Some(Call::Read));
    assert_eq!(review.phase(), &Phase::Attaching(Call::Read));
    Ok(())
}

/// Une relecture n'accepte qu'une lecture, une écriture qu'une écriture :
/// l'autre réponse est refusée, et rien ne change.
///
/// La mutation qu'il tue, dans `domain/desk.rs` : la réponse acceptée sans
/// regarder l'appel qu'elle termine, et la scène d'une écriture prise pour
/// celle d'une relecture.
#[test]
fn each_call_accepts_only_its_own_answer() -> TestResult {
    let mut reading = rereading()?;
    let wrote = Delivery::Wrote {
        said: None,
        scene: later()?,
    };
    assert!(reading.deliver(wrote).is_err());
    assert_eq!(desk(&reading)?.scene(), &scene()?);
    assert!(desk(&reading)?.busy());
    let mut written = writing()?;
    let read = Delivery::Read {
        name: None,
        scene: later()?,
    };
    assert!(written.deliver(read).is_err());
    assert_eq!(desk(&written)?.scene(), &scene()?);
    assert!(desk(&written)?.writing());
    Ok(())
}

/// Ce qui était dit concernait l'écriture d'avant : la relecture le tait.
///
/// La mutation qu'il tue, dans `domain/desk.rs` : le refus d'hier montré
/// au-dessus de la scène relue.
#[test]
fn a_reread_clears_what_the_last_write_said() -> TestResult {
    let mut review = writing()?;
    review.deliver(Delivery::Refused(locked()))?;
    assert!(review.reread().is_some());
    assert_eq!(desk(&review)?.said(), None);
    Ok(())
}

/// L'agent tenait le projet à l'attache : la relecture reprend l'attache à
/// sa lecture, celle qui ouvre le projet donné, et montre la scène.
///
/// Les mutations qu'il tue, dans `domain/ask.rs` : le refus d'attache sans
/// relecture, la fenêtre à relancer ; l'attache reprise par la relecture
/// qui n'ouvre rien, et le projet donné jamais ouvert.
#[test]
fn a_refused_attach_rereads_and_shows_the_scene() -> TestResult {
    let mut review = reading()?;
    review.deliver(Delivery::Refused(locked()))?;
    assert_eq!(review.reread(), Some(Call::Read));
    assert_eq!(review.phase(), &Phase::Attaching(Call::Read));
    assert_eq!(review.phase().label(), Some("ouverture"));
    assert_eq!(review.reread(), None);
    assert_eq!(review.deliver(read(Some("Vidéo de test"))?)?, None);
    assert_eq!(review.phase(), &Phase::Attached(Desk::new(scene()?)));
    assert_eq!(review.title(), "Vidéo de test");
    Ok(())
}

/// Rien à relire avant la première scène, l'attache ayant sa lecture ; ni
/// après une réponse illisible ou la perte du serveur.
///
/// La mutation qu'il tue, dans `domain/ask.rs` : toute phase sans scène
/// reprise à la lecture de l'attache, qui doublerait celle en vol.
#[test]
fn nothing_rereads_before_the_scene_or_after_an_unreadable_attach_or_a_loss() -> TestResult {
    let mut listing = Review::new();
    listing.deliver(Delivery::Ready)?;
    let mut unexpected = reading()?;
    unexpected.deliver(Delivery::Unexpected)?;
    let mut lost = attached()?;
    lost.deliver(Delivery::Lost)?;
    for mut review in [Review::new(), listing, reading()?, unexpected, lost] {
        let before = review.phase().clone();
        assert_eq!(review.reread(), None, "{before:?}");
        assert_eq!(review.phase(), &before);
    }
    Ok(())
}

/// Le titre est le dernier nom qu'une lecture a rendu : une relecture qui
/// n'en rend aucun le laisse, une qui en rend un le remplace.
///
/// Les mutations qu'il tue, dans `domain.rs` : le nom de la relecture
/// recopié tel quel, le titre revenu à « Svarog » ; le nom de la relecture
/// ignoré.
#[test]
fn a_reread_retitles_only_when_it_names_the_project() -> TestResult {
    let mut review = reading()?;
    review.deliver(read(Some("Vidéo de test"))?)?;
    review.reread().ok_or("la relecture n'est pas partie")?;
    review.deliver(read(None)?)?;
    assert_eq!(review.title(), "Vidéo de test");
    review.reread().ok_or("la relecture n'est pas partie")?;
    review.deliver(read(Some("Montage"))?)?;
    assert_eq!(review.title(), "Montage");
    Ok(())
}
