//! Ce que le modèle relit de lui-même (SV-276) : la notification ne fait
//! rien partir seule ; la relecture part au premier instant où ni appel en
//! vol ni geste tenu ne la gênent, un quart de seconde au moins après la
//! réponse du dernier appel ; une lecture partie après la notification la
//! lit ; le repli, après une minute sans nouvelle, et au retour d'un long
//! silence ; ce qu'un geste a dit survit à une relecture de suivi.
//!
//! Le rythme est celui que l'épreuve écrit ici, [`PACE`], pas celui de
//! l'attache partagée : ce sont les règles qui sont jugées, contre des
//! instants écrits à la main.

use std::time::Duration;

use super::rereading::{no_project, rereading};
use super::writing::{desk, gesture, later, writing};
use super::*;

// Le délai d'une relecture et le retour d'un long silence.
mod spacing;
// Le geste fait pendant une relecture de suivi (SV-531).
mod yielding;

/// Un quart de seconde entre deux relectures, une minute avant le repli.
const PACE: Pace = Pace {
    spacing: Duration::from_millis(250),
    fallback: Duration::from_secs(60),
};

/// L'instant `ms` millisecondes après l'origine de l'horloge.
const fn at(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// La lecture de suivi en vol, ou la scène qu'elle n'a pas encore rendue.
fn following(review: &Review) -> Result<bool, String> {
    let desk = desk(review)?;
    Ok(desk.flying() && !desk.writing())
}

/// Les mutations qu'il tue, dans `domain.rs` : la notification prise pour
/// une réponse, refusée en `Unsolicited`. Dans `domain/follow.rs` : la
/// notification jamais relue.
#[test]
fn a_notification_calls_nothing_and_the_next_moment_rereads() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.deliver(Delivery::Changed)?, None);
    assert!(!desk(&review)?.busy());
    assert_eq!(review.follow(at(0), PACE, false), Some(Call::Reread));
    assert!(following(&review)?);
    assert_eq!(review.follow(at(0), PACE, false), None);
    Ok(())
}

/// La notification arrive pendant la lecture de l'attache, ou pendant une
/// écriture : son écriture a pu suivre la lecture en vol, et elle est
/// relue une fois la réponse là, un quart de seconde après elle.
///
/// Les mutations qu'il tue : dans `domain/follow.rs`, la notification
/// tenue pour lue par la réponse de l'appel en vol ; dans `domain.rs`, la
/// notification qui rend l'appel que la phase attend, et le double.
#[test]
fn a_notification_during_a_call_is_reread_once_the_call_is_answered() -> TestResult {
    let mut attaching = reading()?;
    assert_eq!(attaching.deliver(Delivery::Changed)?, None);
    assert_eq!(attaching.follow(at(0), PACE, false), None);
    attaching.deliver(read(None)?)?;
    assert_eq!(attaching.follow(at(0), PACE, false), None);
    assert_eq!(attaching.follow(at(250), PACE, false), Some(Call::Reread));

    let mut wrote = writing()?;
    wrote.deliver(Delivery::Changed)?;
    let scene = later()?;
    wrote.deliver(Delivery::Wrote { said: None, scene })?;
    assert_eq!(wrote.follow(at(0), PACE, false), Some(Call::Reread));
    Ok(())
}

/// Une lecture partie après la notification la lit : la lecture de
/// l'attache, « Relire », une écriture, chacune relit le projet après
/// l'écriture notifiée. Rien ne part ensuite.
///
/// Les mutations qu'il tue : la notification gardée par chacun de ces
/// départs (`domain.rs`, `domain/ask.rs`), et une relecture de trop après
/// eux.
#[test]
fn a_read_that_leaves_after_a_notification_reads_what_it_announced() -> TestResult {
    let mut listing = Review::new();
    listing.deliver(Delivery::Ready)?;
    listing.deliver(Delivery::Changed)?;
    listing.deliver(Delivery::Listed(Listing::default()))?;
    listing.deliver(read(None)?)?;
    assert_eq!(listing.follow(at(0), PACE, false), None);

    let mut clicked = attached()?;
    clicked.deliver(Delivery::Changed)?;
    assert_eq!(clicked.reread(), Some(Call::Reread));
    clicked.deliver(read(None)?)?;
    assert_eq!(clicked.follow(at(0), PACE, false), None);

    let mut gestured = attached()?;
    gestured.deliver(Delivery::Changed)?;
    assert!(gestured.propose(gesture()?).is_some());
    let scene = later()?;
    gestured.deliver(Delivery::Wrote { said: None, scene })?;
    assert_eq!(gestured.follow(at(0), PACE, false), None);
    Ok(())
}

/// Ni sous un geste tenu, ni pendant un appel en vol : la relecture
/// attend, puis part.
///
/// Les mutations qu'il tue : dans `domain/follow.rs`, le geste tenu
/// ignoré ; dans `domain/desk.rs`, l'appel en vol ignoré au départ d'un
/// autre, deux appels en vol à la fois.
#[test]
fn nothing_is_reread_under_a_held_gesture_or_a_call_in_flight() -> TestResult {
    let mut held = attached()?;
    held.deliver(Delivery::Changed)?;
    assert_eq!(held.follow(at(0), PACE, true), None);
    assert_eq!(held.follow(at(10), PACE, false), Some(Call::Reread));

    let mut busy = rereading()?;
    busy.deliver(Delivery::Changed)?;
    assert_eq!(busy.follow(at(0), PACE, false), None);
    busy.deliver(read(None)?)?;
    assert_eq!(busy.follow(at(10), PACE, false), None);
    assert_eq!(busy.follow(at(260), PACE, false), Some(Call::Reread));
    Ok(())
}

/// Le repli part une minute après la dernière nouvelle, une notification
/// ou un appel en vol, et se réabonne ; il est lui-même une nouvelle, et
/// le suivant attend une minute de plus. L'échéance le dit.
///
/// Les mutations qu'il tue, dans `domain/follow.rs` : le repli compté
/// depuis la dernière relecture de suivi seulement, sous un « Relire » ;
/// le repli qui ne compte pas son propre départ, et repart à l'instant
/// d'après si sa réponse est déjà là ; jamais fait ; fait par une relecture
/// qui ne se réabonne pas.
#[test]
fn the_fallback_leaves_a_minute_after_the_last_news() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.follow(at(0), PACE, false), None);
    assert_eq!(review.due(PACE), Some(at(60_000)));
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(30_000), PACE, false), Some(Call::Reread));
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(89_999), PACE, false), None);
    assert_eq!(review.reread(), Some(Call::Reread));
    assert_eq!(review.follow(at(89_999), PACE, false), None);
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(90_000), PACE, false), None);
    assert_eq!(review.due(PACE), Some(at(149_999)));
    let fallback = review.follow(at(149_999), PACE, false);
    assert_eq!(fallback, Some(Call::Fallback));
    assert!(following(&review)?);
    review.deliver(read(None)?)?;
    assert_eq!(review.follow(at(150_000), PACE, false), None);
    assert_eq!(review.due(PACE), Some(at(209_999)));
    Ok(())
}

/// Après un refus d'attache, sur le serveur partagé : la notification de
/// l'agent qui ouvre fait relire sans rien ouvrir, et la scène se montre.
/// Le repli aussi reprend l'attache.
///
/// La mutation qu'il tue, dans `domain/follow.rs` : la reprise menée comme
/// celle de « Relire », la lecture de l'attache, qui ouvrirait le projet
/// donné sur la notification d'un `project_close` de l'agent.
#[test]
fn a_refused_attach_follows_by_a_read_that_opens_nothing() -> TestResult {
    let mut review = reading()?;
    review.deliver(Delivery::Refused(no_project()))?;
    review.deliver(Delivery::Changed)?;
    assert_eq!(review.follow(at(0), PACE, false), Some(Call::Reread));
    assert_eq!(review.phase(), &Phase::Attaching(Call::Reread));
    review.deliver(read(None)?)?;
    assert_eq!(review.phase(), &Phase::Attached(Desk::new(scene()?)));

    let mut silent = reading()?;
    silent.deliver(Delivery::Refused(no_project()))?;
    assert_eq!(silent.follow(at(0), PACE, false), None);
    assert_eq!(silent.follow(at(60_000), PACE, false), Some(Call::Fallback));
    silent.deliver(read(None)?)?;
    assert_eq!(silent.phase(), &Phase::Attached(Desk::new(scene()?)));
    Ok(())
}

/// Ce qu'un geste a laissé à dire reste au-dessus de la scène qu'une
/// relecture de suivi lit ; ce qu'une lecture a dit, et « non relu », se
/// taisent quand elle lit, et son refus remplace le reste.
///
/// Les mutations qu'il tue, dans `domain/desk.rs` : la relecture de suivi
/// qui tait le refus d'un geste à son départ, le refus ne restant pas une
/// image sous un agent qui écrit sans pause ; à sa réponse ; qui garde
/// `no_project` au-dessus d'un projet relu ; qui garde « non relu ».
#[test]
fn what_a_gesture_said_outlives_a_follow_and_what_a_read_said_does_not() -> TestResult {
    let refused = Said::Refused(locked());
    let mut gestured = writing()?;
    gestured.deliver(Delivery::Refused(locked()))?;
    gestured.deliver(Delivery::Changed)?;
    assert!(gestured.follow(at(0), PACE, false).is_some());
    assert_eq!(desk(&gestured)?.said(), Some(&refused));
    gestured.deliver(Delivery::Read {
        name: None,
        scene: later()?,
    })?;
    assert_eq!(desk(&gestured)?.scene(), &later()?);
    assert_eq!(desk(&gestured)?.said(), Some(&refused));
    gestured.deliver(Delivery::Changed)?;
    assert!(gestured.follow(at(250), PACE, false).is_none());
    assert!(gestured.follow(at(500), PACE, false).is_some());
    gestured.deliver(Delivery::Refused(no_project()))?;
    assert_eq!(desk(&gestured)?.said(), Some(&Said::Refused(no_project())));

    let mut unread = writing()?;
    let reread = Said::Refused(no_project());
    unread.deliver(Delivery::Unread { said: None, reread })?;
    unread.deliver(Delivery::Changed)?;
    assert!(unread.follow(at(0), PACE, false).is_some());
    unread.deliver(read(None)?)?;
    assert_eq!(
        (desk(&unread)?.said(), desk(&unread)?.unread()),
        (None, None)
    );

    let mut closed = rereading()?;
    closed.deliver(Delivery::Refused(no_project()))?;
    closed.deliver(Delivery::Changed)?;
    assert!(closed.follow(at(0), PACE, false).is_some());
    closed.deliver(read(None)?)?;
    assert_eq!(desk(&closed)?.said(), None);
    Ok(())
}

/// Avant la première réponse, après une réponse illisible, la perte du
/// serveur ou le refus de sa porte : la notification est reçue sans rien
/// changer, rien n'est relu, ni sur elle ni au repli, et aucune échéance
/// n'est demandée.
///
/// Les mutations qu'il tue, dans `domain/follow.rs` : une relecture dans
/// une phase sans rien à relire ; une échéance demandée pour elle.
#[test]
fn nothing_is_reread_where_nothing_can_be() -> TestResult {
    let mut unreadable = reading()?;
    unreadable.deliver(Delivery::Unexpected)?;
    let mut lost = attached()?;
    lost.deliver(Delivery::Lost)?;
    let mut denied = Review::new();
    denied.deliver(Delivery::Denied(locked()))?;
    for mut review in [Review::new(), unreadable, lost, denied] {
        let before = format!("{:?}", review.phase());
        assert_eq!(review.deliver(Delivery::Changed)?, None, "{before}");
        assert_eq!(review.follow(at(0), PACE, false), None, "{before}");
        assert_eq!(review.follow(at(120_000), PACE, false), None, "{before}");
        assert_eq!(review.due(PACE), None, "{before}");
        assert_eq!(format!("{:?}", review.phase()), before);
    }
    Ok(())
}
