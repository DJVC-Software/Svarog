//! Ce que la fenêtre relit d'elle-même (SV-276) : jointe au serveur partagé
//! que le bouchon joue, elle s'abonne à la ressource du projet avant de la
//! lire, suit ce que l'agent écrit sans clic, un quart de seconde au moins
//! après la réponse de son dernier appel, jamais sous un geste tenu, et se
//! réabonne au bout d'une minute sans nouvelle, jamais tant que les
//! notifications arrivent. Son propre serveur, elle ne le suit pas.
//!
//! Le temps est l'horloge d'egui, qu'une image du harnais avance de
//! 1/64 s : seize images font un quart de seconde, 3 840 une minute,
//! comptées ici sans rien lire de la fenêtre. Le bouchon ne notifie que
//! quand l'épreuve le lui dit, et chaque image qui compte n'est jouée
//! qu'une fois arrivé tout ce qu'elle doit lire : la notification, et la
//! réponse de la relecture en vol s'il y en a une. Ce que la fenêtre décide
//! à une image ne dépend alors que de son rang.

use std::time::Duration;

use egui::{ViewportId, vec2};
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, quiet, release, span};
use super::rereading::busy;
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::{PATIENCE, current, like_main};
use crate::client::tests::stub::{Answers, Reply};

/// L'adresse que le serveur partagé notifie.
pub(super) const PROJECT: &str = "svarog://project/current";

/// Une seconde d'images.
pub(super) const SECOND: usize = 64;

/// Ce qu'une image avance l'horloge d'egui.
pub(super) const FRAME_TIME: Duration = Duration::from_micros(15_625);

/// Plan3 posé en 7 s par l'agent, [280, 400) pixels, le fondu de sa coupe
/// d'entrée retiré avec elle.
fn seventh(state: &mut Value) {
    let v1 = &mut state["timeline"]["tracks"][0];
    v1["clips"][2]["position"] = json!("7/1");
    if let Some(fades) = v1["transitions"].as_object_mut() {
        fades.remove("6/1");
    }
}

/// Le projet de test à la lecture de l'attache, plan3 posé en 7 s par
/// l'agent ensuite.
fn written_after_attach(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    let read = seen.iter().any(|(method, _)| method == "resources/read");
    match method {
        "resources/read" if read => current(seventh),
        _ => like_main(method, params),
    }
}

/// Le nom de l'outil de chaque requête que le bouchon a reçue, ou sa
/// méthode.
pub(super) fn sent(shown: &Shown) -> Vec<String> {
    let record = shown.stub.record();
    let named =
        |(method, params): &(String, Value)| params["name"].as_str().unwrap_or(method).to_owned();
    record.requests.iter().map(named).collect()
}

/// Ce que le bouchon a reçu après ses `from` premières requêtes.
pub(super) fn sent_since(shown: &Shown, from: usize) -> Vec<String> {
    sent(shown).split_off(from)
}

/// Attend `rings` réveils de la fenêtre, puis joue l'image qui les lit.
pub(super) fn frame_after(shown: &mut Shown, rings: usize) -> TestResult {
    for _ in 0..rings {
        shown
            .rings
            .recv_timeout(PATIENCE)
            .map_err(|_| "réveil attendu, jamais venu")?;
    }
    shown.harness.step();
    Ok(())
}

/// La fenêtre montre le projet, son attache faite, et aucun réveil ne
/// reste à lire.
fn attached(shown: &mut Shown) -> TestResult {
    shown.until_shown("voix.wav")?;
    while shown.rings.try_recv().is_ok() {}
    Ok(())
}

/// L'agent écrit : une notification, l'image qui la lit, celles qui
/// mènent à la relecture — un quart de seconde au plus après la dernière
/// réponse, celle de l'attache comprise —, puis celle qui lit la réponse.
fn notified(shown: &mut Shown) -> TestResult {
    shown.stub.notify(PROJECT);
    frame_after(shown, 1)?;
    for _ in 0..SECOND / 4 {
        if busy(shown) {
            return frame_after(shown, 1);
        }
        shown.harness.step();
    }
    Err("aucune relecture un quart de seconde après la notification".into())
}

/// `frames` images où rien ne part.
pub(super) fn idle_for(shown: &mut Shown, frames: usize) -> TestResult {
    for frame in 0..frames {
        shown.harness.step();
        if busy(shown) {
            return Err(format!("un appel parti à l'image {frame} sur {frames}").into());
        }
    }
    Ok(())
}

/// LE CRITÈRE : la fenêtre s'abonne avant sa première lecture ; l'agent
/// écrit, et la scène le montre sans clic, d'une seule lecture de plus ;
/// sans notification, rien ne relit.
///
/// Les mutations qu'il tue : dans `client/outbox.rs`, la notification
/// laissée sans suite ; dans `window.rs`, la relecture du modèle jamais
/// demandée ; dans `domain/follow.rs`, une relecture à chaque image, sans
/// notification.
#[test]
fn the_window_follows_what_the_agent_wrote_without_a_click() -> TestResult {
    let mut shown = Shown::sharing(Answers::Seeing(written_after_attach))?;
    attached(&mut shown)?;
    let attach = ["tools/list", "resources/subscribe", "resources/read"];
    assert_eq!(sent(&shown), attach);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    idle_for(&mut shown, SECOND)?;
    notified(&mut shown)?;
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    assert_eq!(sent_since(&shown, attach.len()), ["resources/read"]);
    Ok(())
}

/// Une notification par image pendant une seconde : chaque relecture part
/// seize images après celle qui a lu la réponse de l'appel d'avant, la
/// lecture de l'attache d'abord, lue à l'image d'avant la première ; une
/// réponse se lit à l'image qui suit le départ, et les relectures sont
/// donc à dix-sept images l'une de l'autre. La dernière notification est
/// relue de même, puis plus rien.
///
/// Les mutations qu'il tue, dans `domain/follow.rs` : le rythme retiré, une
/// relecture à chaque image où rien n'est en vol ; une relecture à chaque
/// instant libre, notifié ou non ; le délai compté depuis le départ de la
/// relecture précédente, à seize images l'une de l'autre.
#[test]
fn a_burst_of_notifications_rereads_a_quarter_second_after_each_answer() -> TestResult {
    let mut shown = Shown::sharing(Answers::Each(like_main))?;
    attached(&mut shown)?;
    let before = sent(&shown).len();
    let mut started = Vec::new();
    for frame in 0..SECOND {
        let in_flight = busy(&shown);
        shown.stub.notify(PROJECT);
        frame_after(&mut shown, 1 + usize::from(in_flight))?;
        if busy(&shown) {
            started.push(frame);
        }
    }
    assert_eq!(started, [15, 32, 49]);
    let mut waited = 0;
    while !busy(&shown) && waited < SECOND {
        shown.harness.step();
        waited += 1;
    }
    assert_eq!(
        waited, 3,
        "la dernière notification relue ailleurs qu'à l'image 66"
    );
    frame_after(&mut shown, 1)?;
    idle_for(&mut shown, SECOND)?;
    assert_eq!(sent_since(&shown, before), ["resources/read"; 4]);
    Ok(())
}

/// Le délai qu'egui demande avant l'image suivante, après la dernière.
pub(super) fn repaint_delay(shown: &Shown) -> Option<Duration> {
    let viewports = &shown.harness.output().viewport_output;
    viewports
        .get(&ViewportId::ROOT)
        .map(|root| root.repaint_delay)
}

/// Une relecture que son rythme retient demande à egui l'image où elle
/// partira ; le repli de même, une minute après la dernière nouvelle. Une
/// fenêtre immobile ne dessine pas : la notification attendrait sinon le
/// prochain mouvement de souris. egui avance chaque demande d'une image,
/// pour ne pas la dépasser.
///
/// La mutation qu'il tue, dans `window.rs` : aucune image demandée, et
/// sous eframe la relecture ne part qu'au geste suivant du propriétaire.
#[test]
fn a_reread_held_back_asks_egui_for_the_frame_it_will_leave_at() -> TestResult {
    let mut shown = Shown::sharing(Answers::Each(like_main))?;
    attached(&mut shown)?;
    notified(&mut shown)?;
    shown.stub.notify(PROJECT);
    frame_after(&mut shown, 1)?;
    assert!(!busy(&shown), "relue avant son quart de seconde");
    assert_eq!(repaint_delay(&shown), Some(FRAME_TIME * 14));
    let mut waited = 0;
    while !busy(&shown) && waited < 16 {
        shown.harness.step();
        waited += 1;
    }
    assert_eq!(waited, 15, "relue ailleurs qu'à l'image demandée");
    frame_after(&mut shown, 1)?;
    assert_eq!(repaint_delay(&shown), Some(FRAME_TIME * 3_838));
    Ok(())
}

/// Le repli : une notification à 0 s, puis une autre à 40 s ; la fenêtre
/// ne se réabonne qu'à 100 s, une minute après la dernière, puis relit.
///
/// Les mutations qu'il tue, dans `domain/follow.rs` : le délai du repli
/// compté depuis l'attache, et la fenêtre se réabonne à 60 s, sous les
/// notifications ; le repli jamais fait. Dans `client/exchange.rs` : le
/// repli sans réabonnement, une relecture de plus qui ne reprend rien.
#[test]
fn the_fallback_waits_a_minute_without_news_then_subscribes_and_rereads() -> TestResult {
    let mut shown = Shown::sharing(Answers::Each(like_main))?;
    attached(&mut shown)?;
    let before = sent(&shown).len();
    notified(&mut shown)?;
    idle_for(&mut shown, 40 * SECOND - 2)?;
    notified(&mut shown)?;
    idle_for(&mut shown, 60 * SECOND - 2)?;
    shown.harness.step();
    assert!(busy(&shown), "aucun repli une minute après la notification");
    frame_after(&mut shown, 1)?;
    let expected = [
        "resources/read",
        "resources/read",
        "resources/subscribe",
        "resources/read",
    ];
    assert_eq!(sent_since(&shown, before), expected);
    Ok(())
}

/// Un geste tenu : la notification ne relit rien tant qu'il l'est. Le
/// relâchement écrit, et la relecture de l'écriture lit ce que la
/// notification annonçait : rien d'autre ne part ensuite.
///
/// Les mutations qu'il tue, dans `window.rs` : le geste tenu ignoré, la
/// scène relue sous lui. Dans `domain/ask.rs` : l'écriture qui part sans
/// éteindre la notification, et une relecture de trop.
#[test]
fn a_held_gesture_puts_off_the_reread_and_its_write_reads_what_was_notified() -> TestResult {
    let mut shown = Shown::sharing(Answers::Each(accepts))?;
    attached(&mut shown)?;
    let before = sent(&shown).len();
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    shown.stub.notify(PROJECT);
    frame_after(&mut shown, 1)?;
    idle_for(&mut shown, SECOND)?;
    release(&mut shown, from + vec2(12.0, 0.0));
    assert!(busy(&shown), "le geste n'a rien écrit");
    while busy(&shown) {
        frame_after(&mut shown, 1)?;
    }
    idle_for(&mut shown, SECOND)?;
    let write = ["timeline_inspect", "timeline_edit", "resources/read"];
    assert_eq!(sent_since(&shown, before), write);
    assert_eq!(edits(&shown).len(), 1);
    Ok(())
}

/// En attache enfant, rien n'est suivi : une minute et une seconde sans
/// appel, et ni abonnement ni lecture.
///
/// La mutation qu'il tue, dans `client/tenure.rs` : le rythme du serveur
/// partagé donné à l'attache enfant, dont le repli rouvrirait le fichier
/// chaque minute, sous le verrou que l'agent attend.
#[test]
fn the_window_s_own_server_is_never_followed() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    attached(&mut shown)?;
    let before = sent(&shown).len();
    idle_for(&mut shown, 61 * SECOND)?;
    assert!(quiet(&shown), "une réponse sans appel");
    assert_eq!(sent_since(&shown, before), Vec::<String>::new());
    Ok(())
}
