//! « Relire » sur la fenêtre attachée au bouchon (SV-240) : un clic, une
//! lecture ; aucune pendant un appel en vol ou un geste tenu ; la scène
//! relue, ou le refus dit au-dessus de la scène gardée ; l'attache refusée
//! reprise.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs`. La fenêtre y a
//! son propre serveur : une lecture y est `project_open`, la page de
//! `timeline_inspect`, celle de `media_list`, puis `project_close`, chaque
//! réponse retenue 20 ms par le bouchon.

use egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, asked, edits, on, press, quiet, release, span};
use super::{Mode, Shown, TestResult, said, telling};
use crate::client::tests::bench::{PATIENCE, like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::{after, served};
use crate::domain::Phase;

/// Les outils d'une lecture, en attache enfant.
const READ: [&str; 4] = [
    "project_open",
    "timeline_inspect",
    "media_list",
    "project_close",
];

/// Le message du refus d'un projet que l'agent tient.
const HELD: &str = "projet déjà ouvert par le processus 10964 depuis 1790718498";

/// Le refus du `project_open` d'un projet que l'agent tient.
fn held() -> Reply {
    let refusal = json!({
        "code": "locked",
        "details": { "by_pid": "10964", "since": "1790718498" },
        "message": HELD,
    });
    outcome(&refusal, true)
}

/// Le nom de chaque outil que le bouchon a reçu après ses `from`
/// premières requêtes.
fn tools_since(shown: &Shown, from: usize) -> Vec<String> {
    let record = shown.stub.record();
    let name = |(_, params): &(String, Value)| params["name"].as_str().map(str::to_owned);
    record.requests.iter().skip(from).filter_map(name).collect()
}

/// « Relire » cliqué à la souris, lu à l'image suivante.
fn click_reread(shown: &mut Shown) -> TestResult {
    let button = shown.harness.query_by_label("Relire");
    button.ok_or("« Relire » absent")?.click();
    shown.harness.step();
    Ok(())
}

/// Vrai si la dernière image a dessiné « Relire » inactif.
fn inactive(shown: &Shown) -> Result<bool, String> {
    let button = shown.harness.query_by_label("Relire");
    Ok(button
        .ok_or("« Relire » absent")?
        .accesskit_node()
        .is_disabled())
}

/// Vrai tant qu'un appel de la fenêtre attend sa réponse, lecture,
/// écriture ou relecture de suivi.
pub(super) fn busy(shown: &Shown) -> bool {
    let window = shown.harness.state().as_ref();
    let phase = window.map(|window| window.review.phase());
    matches!(phase, Some(Phase::Attached(desk)) if desk.flying())
}

/// Une image à chaque réponse, jusqu'à ce qu'aucun appel ne soit en vol.
fn until_idle(shown: &mut Shown) -> TestResult {
    loop {
        shown.harness.step();
        if !busy(shown) {
            return Ok(());
        }
        shown
            .rings
            .recv_timeout(PATIENCE)
            .map_err(|_| "appel jamais répondu")?;
    }
}

/// Le projet tel que le serveur le rend, plan3 déplacé en 7 s par l'agent
/// après la lecture de l'attache.
fn moved_by_the_agent(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    let opened = seen
        .iter()
        .filter(|(_, params)| params["name"] == "project_open")
        .count();
    match params["name"].as_str() {
        Some("timeline_inspect") if opened >= 2 => {
            served(|page| page["clips"][2]["position"] = json!("7/1"))
        }
        _ => like_main(method, params),
    }
}

/// Le critère : rien ne relit sans clic ; chaque clic sur « Relire » est
/// une lecture, une seule, et la scène qu'elle lit remplace celle montrée.
///
/// Les mutations qu'elle tue, dans `window.rs` : le clic jamais lu, plan3
/// resté en 240 ; la relecture envoyée deux fois, que l'épreuve voit en
/// attendant que le bouchon se taise.
#[test]
fn each_click_on_relire_sends_one_read_and_shows_what_it_reads() -> TestResult {
    let mut shown = Shown::seeing(moved_by_the_agent)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    assert!(quiet(&shown), "un appel sans clic");
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    click_reread(&mut shown)?;
    until_idle(&mut shown)?;
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    click_reread(&mut shown)?;
    until_idle(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    let twice: Vec<&str> = READ.iter().chain(READ.iter()).copied().collect();
    assert_eq!(tools_since(&shown, before), twice);
    Ok(())
}

/// Une écriture en vol : « Relire » est inactif, et un clic n'envoie rien ;
/// la réponse de l'écriture porte déjà la scène relue.
///
/// La mutation qu'elle tue, dans `window.rs` : le bouton actif pendant
/// l'écriture, qui promet une relecture que le modèle ne rend pas.
#[test]
fn relire_is_inactive_and_sends_nothing_while_a_write_is_in_flight() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    click_reread(&mut shown)?;
    // Lu pendant l'écriture, sinon l'épreuve ne dit rien : la réponse
    // demande sept allers et retours de 20 ms au bouchon.
    assert!(shown.writing(), "la réponse est arrivée avant le clic");
    assert!(inactive(&shown)?);
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    let write = [
        "project_open",
        "timeline_inspect",
        "timeline_edit",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(tools_since(&shown, before), write);
    Ok(())
}

/// Une relecture en vol : « Relire » est inactif, et un second clic
/// n'envoie rien.
///
/// La mutation qu'elle tue, dans `window.rs` : le bouton inactif pendant
/// une écriture seulement.
#[test]
fn relire_is_inactive_and_sends_nothing_while_a_read_is_in_flight() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    click_reread(&mut shown)?;
    click_reread(&mut shown)?;
    assert!(busy(&shown), "la relecture a répondu avant le second clic");
    assert!(inactive(&shown)?);
    until_idle(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(tools_since(&shown, before), READ);
    Ok(())
}

/// Un geste tenu : « Relire » est inactif, et un clic par l'arbre
/// d'accessibilité, qui atteint le bouton sans lâcher le geste, n'envoie
/// rien ; le relâchement écrit le geste.
///
/// La mutation qu'elle tue, dans `window.rs` : le geste tenu ignoré, et
/// une relecture qui part sous le geste, puis fait tomber son écriture.
#[test]
fn relire_sends_nothing_while_a_gesture_is_held() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    assert!(inactive(&shown)?);
    let button = shown.harness.query_by_label("Relire");
    button.ok_or("« Relire » absent")?.click_accesskit();
    shown.harness.step();
    assert!(quiet(&shown), "une réponse sous le geste");
    assert_eq!(asked(&shown) - before, 0);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert_eq!(edits(&shown).len(), 1);
    Ok(())
}

/// Une relecture en vol : un glissé ne prend pas, plan1 reste à sa place,
/// et rien n'est écrit.
///
/// La mutation qu'elle tue, dans `window.rs` : la main gelée par une
/// écriture seulement, et un geste qui part pendant la relecture, puis
/// retombe sans rien écrire.
#[test]
fn a_drag_takes_nothing_while_a_read_is_in_flight() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    click_reread(&mut shown)?;
    let plan1 = on(&shown, "V1", 60.0)?;
    press(&mut shown, plan1, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan1.mp4")?, (0.0, 120.0));
    assert!(busy(&shown), "la relecture a répondu avant le glissé");
    release(&mut shown, plan1 + vec2(40.0, 0.0));
    until_idle(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}

/// L'agent tient le projet à la relecture : son refus est dit mot pour
/// mot au-dessus de la scène gardée, et rien d'autre ne change.
///
/// La mutation qu'elle tue, dans `domain/desk.rs` : le refus d'une
/// relecture pris pour une réponse qu'aucun appel n'attend, la fenêtre en
/// vol pour toujours.
#[test]
fn a_refused_reread_says_the_refusal_word_for_word_over_the_kept_scene() -> TestResult {
    fn held_later(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("project_open") if after(seen, "project_open") => held(),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::seeing(held_later)?;
    shown.until_shown("voix.wav")?;
    let before = said(&shown);
    click_reread(&mut shown)?;
    until_idle(&mut shown)?;
    let expected = telling(&before, &["locked", HELD]);
    assert_eq!(said(&shown), expected);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// L'agent tenait le projet à l'attache, puis l'a fermé : « Relire », sous
/// le refus, montre la scène, sans relancer la fenêtre.
///
/// La mutation qu'elle tue, dans `window.rs` : le refus d'attache montré
/// sans « Relire », la fenêtre à relancer.
#[test]
fn relire_after_a_refused_attach_shows_the_scene() -> TestResult {
    fn held_once(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("project_open") if !after(seen, "project_open") => held(),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::seeing(held_once)?;
    shown.until_shown("locked")?;
    click_reread(&mut shown)?;
    shown.until_shown("voix.wav")?;
    assert!(!shown.shows("locked"), "{:?}", shown.harness.root());
    Ok(())
}
