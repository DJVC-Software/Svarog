//! La fenêtre jointe au serveur partagé suit l'agent sans clic (SV-276,
//! ADR 0017) : abonnée à la ressource du projet dès sa lecture d'attache,
//! elle relit quand le serveur lui notifie ce qu'une autre session a
//! changé, et rien d'autre ne la fait relire.
//!
//! Le projet est celui de `montage.rs`, écrit et fermé avant que le serveur
//! ne démarre ; l'agent l'ouvre, puis y insère le quatrième plan de
//! `shared_view.rs`. Ce que la fenêtre montre est jugé contre ce qu'une
//! seconde session de l'agent lit ; ce qu'elle demande, contre le journal
//! du serveur (`shared.rs`).

use super::drawing;
use super::hand::quiet;
use super::shared::{RESOURCE_READ, SUBSCRIBE, Shared, TOOLS, open};
use super::shared_view::{insert_a_fourth_shot, refusal, shows_the_fourth_shot};
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage};

/// Ce que le journal compte de la fenêtre : ses abonnements, puis ses
/// lectures de la ressource du projet.
const READS: [&str; 2] = [SUBSCRIBE, RESOURCE_READ];

/// Vrai si V1 porte, dans ce que la fenêtre montre, le plan que l'agent a
/// inséré : plan2 sur [360, 440) pixels.
fn inserted(shown: &Shown) -> bool {
    let inserted = ("plan2.mp4".to_owned(), 360.0, 440.0);
    let Ok(drawn) = drawing::of_window(&shown.harness) else {
        return false;
    };
    drawn
        .lanes
        .first()
        .is_some_and(|v1| v1.blocks.contains(&inserted))
}

/// Une seconde d'images, sans réponse ni requête de la fenêtre au
/// serveur ; ce qu'elle a demandé jusque-là.
fn a_quiet_second(shared: &Shared, shown: &mut Shown) -> Vec<usize> {
    let before = shared.received(&READS);
    for _ in 0..64 {
        shown.harness.step();
    }
    assert!(quiet(shown), "une réponse sans nouvelle du serveur");
    assert_eq!(shared.received(&READS), before);
    before
}

/// LE CRITÈRE, sur le vrai serveur : jointe avant que l'agent n'ouvre
/// rien, la fenêtre s'abonne puis montre `no_project` tel qu'une session de
/// l'agent le lit, et rien ne relit. L'agent ouvre le projet : la fenêtre
/// le montre sans clic. Il y insère un plan : elle le montre sans clic,
/// champ pour champ ce qu'une seconde session lit. Puis plus rien ne
/// relit, et elle ne s'est abonnée qu'une fois ; ni ouverture, ni
/// sauvegarde, ni fermeture de sa part.
///
/// Les mutations qu'elle tue, dans `crates/review/src/` : l'abonnement
/// retiré de la lecture de l'attache (`client/shared.rs`), et rien n'est
/// notifié ; la notification laissée sans suite (`client/outbox.rs`) ;
/// une relecture relancée à chaque image sous un refus (`window.rs`), que
/// la première seconde compte.
#[test]
fn the_window_follows_what_the_agent_opens_then_inserts_without_a_click() -> TestResult {
    let site = Site::new("partage-suivi")?;
    if !montage::write(&site, "the_window_follows_what_the_agent_opens")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, None)?;
    shown.until_shown("no_project")?;
    let mut agent = shared.agent()?;
    let written = refusal(&mut agent)?;
    let expected: Vec<String> = written.into_iter().chain(["Relire".to_owned()]).collect();
    assert_eq!(drawing::said(&shown.harness), expected);
    assert_eq!(a_quiet_second(&shared, &mut shown), [1, 1]);

    open(&mut agent, &site)?;
    shown.until(|shown| shown.shows("Voix"))?;
    insert_a_fourth_shot(&mut agent)?;
    shown.until(inserted)?;
    shows_the_fourth_shot(&shared, &shown)?;
    let reads = a_quiet_second(&shared, &mut shown);
    assert_eq!(reads.first(), Some(&1), "{reads:?}");
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);
    Ok(())
}
