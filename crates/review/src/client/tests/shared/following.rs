//! Ce que le serveur partagé dit à la fenêtre sans qu'elle le demande, et
//! le repli qui s'en passe (SV-276, `client/outbox.rs`,
//! `client/exchange.rs`) : la notification de la ressource du projet remise
//! en [`Delivery::Changed`], une seule pour celles qui attendent ensemble,
//! aucune pour une autre adresse ; le repli qui se réabonne, puis relit sans
//! rien ouvrir.

use std::time::Duration;

use super::reading::uris;
use super::{no_project_refusal, unopened};
use crate::client::tests::bench::{Bench, TestResult, like_main, path, shared_read};
use crate::client::tests::stub::Answers;
use crate::domain::{Call, Delivery};

/// L'adresse que le serveur partagé notifie.
const PROJECT: &str = "svarog://project/current";

/// Ce qu'un réveil attend avant de conclure qu'il ne viendra pas : le
/// bouchon écrit une notification sans la retenir.
const SILENCE: Duration = Duration::from_millis(300);

/// Vrai si rien n'attend dans la file de la fenêtre au bout de
/// [`SILENCE`]. Un réveil seul n'y compte pas : celui de `Ready` peut
/// sonner après que l'épreuve a lu `Ready`, et ne remet rien.
fn silent(bench: &mut Bench) -> bool {
    std::thread::sleep(SILENCE);
    bench.link.try_recv().is_none()
}

/// Une notification sur une autre adresse ne dit rien de ce que la
/// fenêtre montre : rien n'arrive. Celle de la ressource du projet arrive
/// en `Changed`.
///
/// Les mutations qu'il tue, dans `client/outbox.rs` : l'adresse jamais
/// lue ; la notification laissée sans suite.
#[test]
fn only_a_notification_of_the_project_reaches_the_window() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(like_main), None)?;
    bench.stub.notify("svarog://render/1/log");
    assert!(silent(&mut bench), "une autre ressource remise");
    bench.stub.notify(PROJECT);
    assert_eq!(bench.next()?, Delivery::Changed);
    assert!(silent(&mut bench), "une notification remise deux fois");
    Ok(())
}

/// Trois notifications avant que la fenêtre ne lise sa file n'en font
/// qu'une : la file ne grossit pas d'une ligne par écriture de l'agent
/// pendant que la fenêtre ne dessine pas. La suivante arrive à nouveau.
///
/// La mutation qu'il tue, dans `client/outbox.rs` : chaque notification
/// déposée dans la file des réponses, qui grossit sans borne sous un agent
/// qui écrit sans pause.
#[test]
fn notifications_that_wait_together_reach_the_window_once() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(like_main), None)?;
    for _ in 0..3 {
        bench.stub.notify(PROJECT);
    }
    bench.rings.recv_timeout(SILENCE)?;
    // Les deux autres ont pu arriver après le premier réveil.
    std::thread::sleep(SILENCE);
    assert_eq!(bench.link.try_recv(), Some(Delivery::Changed));
    assert_eq!(bench.link.try_recv(), None);
    bench.stub.notify(PROJECT);
    assert_eq!(bench.next()?, Delivery::Changed);
    Ok(())
}

/// Le repli se réabonne à la ressource du projet, puis la relit, sans
/// ouvrir le projet donné quand le processus n'en tient aucun.
///
/// Les mutations qu'il tue, dans `client/exchange.rs` : le repli sans
/// réabonnement ; mené comme la lecture de l'attache, qui ouvrirait le
/// projet donné à la place de celui que l'agent va ouvrir.
#[test]
fn a_fallback_subscribes_again_then_rereads_opening_nothing() -> TestResult {
    let mut opened = Bench::shared(Answers::Each(like_main), Some(path()?))?;
    assert_eq!(opened.ask(Call::Fallback)?, shared_read()?);
    assert_eq!(opened.asked(), ["resources/subscribe", "resources/read"]);
    let project = [serde_json::json!(PROJECT)];
    assert_eq!(uris(&opened, "resources/subscribe"), project);

    let mut closed = Bench::shared(Answers::Each(unopened), Some(path()?))?;
    let refused = Delivery::Refused(no_project_refusal());
    assert_eq!(closed.ask(Call::Fallback)?, refused);
    assert_eq!(closed.asked(), ["resources/subscribe", "resources/read"]);
    Ok(())
}
