//! Ce que la fenêtre montre d'une écriture partie : l'aperçu jusqu'à la
//! réponse, puis la scène du serveur, et ce que la réponse laisse à dire
//! au-dessus d'elle (SV-242).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs`. Chaque geste
//! tire plan3 de 12 pixels, que le geste pose en 151/24 s, à 251,67
//! pixels du bord gauche du temps.

use egui::vec2;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, edits, on, press, release, span};
use super::{Mode, Shown, TestResult, said, telling};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::{after, edited, served};

/// Plan3 en 7 s : là où le serveur le relit, autre part que l'aperçu.
fn elsewhere(page: &mut Value) {
    page["clips"][2]["position"] = json!("7/1");
}

/// Plan3 tiré de 12 pixels depuis son milieu, puis relâché.
fn drag_plan3(shown: &mut Shown) -> TestResult {
    let from = on(shown, "V1", 300.0)?;
    press(shown, from, &[6.0, 12.0]);
    release(shown, from + vec2(12.0, 0.0));
    Ok(())
}

/// Le nombre de nœuds qui portent `label`.
fn count(shown: &Shown, label: &str) -> usize {
    shown.harness.query_all_by_label(label).count()
}

/// Le critère : la zone du refus porte son code puis son message, et rien
/// d'autre ne s'ajoute à l'arbre ; l'affichage revient à l'état du
/// serveur, sans fantôme de l'aperçu.
///
/// Les mutations qu'elle tue, dans `window.rs` : le refus d'une écriture
/// jamais montré ; un mot ajouté au refus ; le message seul. Dans
/// `window/grip.rs` : l'aperçu gardé après la réponse, plan3 resté en
/// 251,67.
#[test]
fn a_refused_write_shows_its_code_and_message_and_the_server_scene() -> TestResult {
    fn blocked(method: &str, params: &Value) -> Reply {
        let refusal = json!({
            "code": "command",
            "details": null,
            "message": "commande refusée : clip ClipId(8) : le voisin ClipId(9) bloque",
        });
        match params["name"].as_str() {
            Some("timeline_edit") => outcome(&refusal, true),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, blocked)?;
    shown.until_shown("voix.wav")?;
    let before = said(&shown);
    drag_plan3(&mut shown)?;
    shown.until_answered()?;
    let message = "commande refusée : clip ClipId(8) : le voisin ClipId(9) bloque";
    let expected = telling(&before, &["command", message]);
    assert_eq!(said(&shown), expected);
    assert_eq!(count(&shown, "plan3.mp4"), 1);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// L'écriture passe, sa relecture est refusée : la fenêtre dit « non relu »
/// puis le refus de la relecture, tel que le serveur l'écrit, et rien qui
/// dise le geste refusé ; la scène reste celle d'avant le geste, sans
/// fantôme de l'aperçu, jusqu'à « Relire ».
///
/// Les mutations qu'elle tue, dans `window.rs` : « non relu » jamais
/// montré, le refus de la relecture se lisant comme celui du geste ; ce
/// qui a empêché la relecture jamais montré.
#[test]
fn a_write_whose_reread_is_refused_says_non_relu_then_why() -> TestResult {
    fn unread(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let refusal = json!({
            "code": "no_project",
            "details": null,
            "message": "aucun projet ouvert",
        });
        match params["name"].as_str() {
            Some("timeline_inspect") if after(seen, "timeline_edit") => outcome(&refusal, true),
            _ => accepts(method, params),
        }
    }
    let mut shown = Shown::seeing(unread)?;
    shown.until_shown("voix.wav")?;
    let before = said(&shown);
    drag_plan3(&mut shown)?;
    shown.until_answered()?;
    let expected = telling(&before, &["non relu", "no_project", "aucun projet ouvert"]);
    assert_eq!(said(&shown), expected);
    assert_eq!(count(&shown, "plan3.mp4"), 1);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// L'aperçu relâché reste jusqu'à la réponse, et aucun geste ne prend
/// pendant ce temps ; puis la scène du serveur le remplace, plan3 là où le
/// serveur le relit et nulle part ailleurs.
///
/// Les mutations qu'elle tue, dans `window/grip.rs` : l'aperçu lâché au
/// relâchement, plan3 revenu en 240 avant la réponse ; un geste commencé
/// pendant l'écriture, plan1 tiré à l'écran ; l'aperçu gardé après la
/// réponse.
#[test]
fn the_preview_stays_until_the_answer_then_the_server_scene_replaces_it() -> TestResult {
    fn moves(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") if after(seen, "timeline_edit") => served(elsewhere),
            _ => accepts(method, params),
        }
    }
    let mut shown = Shown::seeing(moves)?;
    shown.until_shown("voix.wav")?;
    drag_plan3(&mut shown)?;
    let (preview, _) = span(&shown, "plan3.mp4")?;
    assert!((preview - 251.667).abs() < 0.01, "{preview}");
    let plan1 = on(&shown, "V1", 60.0)?;
    press(&mut shown, plan1, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan1.mp4")?, (0.0, 120.0));
    // Lu pendant l'écriture, sinon l'épreuve ne dit rien : la réponse
    // demande sept allers et retours de 20 ms au bouchon.
    assert!(shown.writing(), "la réponse est arrivée avant la lecture");
    release(&mut shown, plan1 + vec2(40.0, 0.0));
    shown.until_answered()?;
    assert_eq!(count(&shown, "plan3.mp4"), 1);
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    assert_eq!(span(&shown, "plan1.mp4")?, (0.0, 120.0));
    assert_eq!(edits(&shown).len(), 1);
    Ok(())
}

/// Plan3 a bougé depuis la lecture : la garde le voit, rien n'est écrit,
/// la scène relue le montre, et « projet modifié » est dit au-dessus
/// d'elle, seul.
///
/// Les mutations qu'elle tue, dans `window.rs` : le constat de la fenêtre
/// jamais montré ; montré à la place du refus et du constat à la fois.
#[test]
fn a_stale_scene_writes_nothing_and_says_projet_modifie() -> TestResult {
    fn changed(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let opened = seen
            .iter()
            .filter(|(_, params)| params["name"] == "project_open")
            .count();
        match params["name"].as_str() {
            Some("timeline_inspect") if opened >= 2 => served(elsewhere),
            Some("timeline_edit") => edited(1),
            _ => like_main(method, params),
        }
    }
    let mut shown = Shown::seeing(changed)?;
    shown.until_shown("voix.wav")?;
    let before = said(&shown);
    drag_plan3(&mut shown)?;
    shown.until_answered()?;
    assert_eq!(edits(&shown), Vec::<Value>::new());
    let mut expected = telling(&before, &["projet modifié"]);
    // Plan3 parti ailleurs, la coupe de 6 s n'est plus, ni sa prise
    // (SV-444).
    expected.retain(|label| label != "Coupe de V1 à 00:00:06.000");
    assert_eq!(said(&shown), expected);
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    Ok(())
}
