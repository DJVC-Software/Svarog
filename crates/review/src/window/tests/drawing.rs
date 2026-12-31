//! Ce que la fenêtre dessine de ce que son serveur lui a dit (SV-240) :
//! la scène lue, le nom du projet, un refus tel qu'il est écrit, la perte
//! du serveur ; et le réveil, qui lui fait relire sa file.

use egui::{Context, RawInput};
use serde_json::{Value, json};

use super::{Mode, Shown, TestResult, said};
use crate::client::Wake;
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;

/// La fenêtre dessine la scène que son serveur a lue : chaque piste par
/// son nom, chaque clip par le nom de son média, et plus le tableau des
/// pistes de SV-240.
///
/// La mutation qu'il tue, dans `window.rs` : la scène lue jamais dessinée.
#[test]
fn the_window_draws_the_scene_its_server_read() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    let names = ["V1", "Voix", "plan1.mp4", "plan2.mp4", "plan3.mp4"];
    for label in names {
        assert!(shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    for label in ["Piste", "Clips"] {
        assert!(!shown.shows(label), "{label} : {:?}", shown.harness.root());
    }
    Ok(())
}

/// Les mutations qu'il tue : aucune commande de titre, et une commande à
/// chaque image, que la liste compterait autant de fois.
#[test]
fn the_title_becomes_the_name_project_open_rendered_once() -> TestResult {
    fn named(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_open") => outcome(&json!({ "name": "Vidéo de test" }), false),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, named)?;
    shown.until_shown("Voix")?;
    assert_eq!(shown.titles, ["Vidéo de test"]);
    Ok(())
}

/// Le refus se montre tel que le serveur l'écrit : son code, son message,
/// et rien d'autre dans tout l'arbre que « Relire », qui le reprend.
///
/// Les mutations qu'elle tue, dans `window.rs` et `domain/phase.rs` : le
/// code seul, sans le message qui dit quel refus ; le constat « appel
/// refusé » remis au-dessus ; tout libellé ajouté au refus, règle ou
/// piste vide comprises ; « Relire » retiré de sous le refus.
#[test]
fn a_refusal_adds_to_the_tree_only_its_code_its_message_and_relire() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        let refusal = json!({
            "code": "locked",
            "details": { "by_pid": "10964", "since": "1790718498" },
            "message": "projet déjà ouvert par le processus 10964 depuis 1790718498",
        });
        match params["name"].as_str() {
            Some("project_open") => outcome(&refusal, true),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, locked)?;
    shown.until_shown("locked")?;
    let message = "projet déjà ouvert par le processus 10964 depuis 1790718498";
    assert_eq!(said(&shown), ["locked", message, "Relire"]);
    Ok(())
}

/// La mutation qu'il tue : le constat de la phase jamais dessiné.
#[test]
fn a_server_gone_shows_serveur_perdu() -> TestResult {
    let mut shown = Shown::new(Mode::LeaveAfterInitialized, like_main)?;
    shown.until_shown("serveur perdu")
}

/// La mutation qu'il tue, dans `window.rs` : un réveil qui ne demande
/// aucune image, et une réponse qui attend le prochain mouvement de
/// souris.
#[test]
fn waking_the_window_asks_egui_for_another_frame() {
    let ctx = Context::default();
    // Les images qu'egui demande de lui-même au départ, jouées d'abord ;
    // ce qu'elles dessinent ne dit rien du réveil, et leurs textures, que
    // nul ne charge, se jettent : epaint panique sur un delta non traité.
    for _ in 0..4 {
        if !ctx.has_requested_repaint() {
            break;
        }
        ctx.run_ui(RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }
    assert!(!ctx.has_requested_repaint(), "egui redessine sans fin");
    ctx.wake();
    assert!(ctx.has_requested_repaint());
}
