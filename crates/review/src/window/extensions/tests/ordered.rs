//! Le formulaire d'un outil d'extension tel que l'extension le déclare
//! (SV-549) : ses champs dans l'ordre de son schéma, et ses nombres à la
//! virgule.

use std::error::Error as StdError;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use tokio::runtime::Runtime;

use super::super::Lab;
use super::super::panel::{self, RUN};
use super::{blank, until};
use crate::client::tests::stub::Reply;
use crate::extension::tests::memory::{Launches, Mounted};
use crate::extension::{BOUNDS, Here, Status};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les champs de l'outil, dans l'ordre où le paquet Suivi de mouvement
/// déclare les siens : aucun n'est à sa place alphabétique (`box`,
/// `gain`, `smoothing`, `use`). Écrit en texte, pour que l'ordre arrive
/// tel quel.
const LISTED: &str = r#"{"tools":[{"name":"track","title":"Suivre","inputSchema":{
    "type":"object","properties":{
        "use":{"type":"string","title":"Usage","default":"recadrer"},
        "box":{"type":"string","title":"Cadre de départ"},
        "smoothing":{"type":"number","title":"Lissage (s)","default":0.2},
        "gain":{"type":"number","title":"Gain"}
    }}}]}"#;

fn script(method: &str, _params: &serde_json::Value) -> Reply {
    match method {
        "tools/list" => Reply::Text(LISTED),
        "tools/call" => Reply::Text(r#"{"content":[{"type":"text","text":"suivi"}]}"#),
        _ => Reply::Silent,
    }
}

/// L'onglet sur l'extension prête ; ce que ses lancements laissent.
fn shown() -> Result<(Harness<'static, Lab>, Launches, Runtime), Box<dyn StdError>> {
    let mounted = Mounted::new(script, BOUNDS)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches,
        runtime,
    } = mounted;
    let here = Here::default();
    let harness = Harness::new_ui_state(
        move |ui, lab: &mut Lab| blank(|looking| panel::show(ui, lab, (&here, looking))),
        Lab::new(bench),
    );
    Ok((harness, launches, runtime))
}

/// LE CRITÈRE : les champs suivent l'ordre du schéma, pas celui des
/// noms. Avant la correction, « Cadre de départ » venait avant « Usage ».
#[test]
fn the_fields_of_an_extension_tool_follow_the_order_of_its_schema() -> TestResult {
    let (mut harness, _launches, _runtime) = shown()?;
    harness.run();
    let top = |label: &str| harness.get_by_label(label).rect().min.y;
    let tops = ["Usage", "Cadre de départ", "Lissage (s)", "Gain"].map(top);
    assert!(
        tops.is_sorted(),
        "champs hors de l'ordre du schéma : {tops:?}"
    );
    Ok(())
}

/// LE CRITÈRE : le défaut d'un nombre s'affiche à la virgule, et un
/// nombre tapé à la virgule part comme au point. Avant la correction,
/// « 0.2 » s'affichait et « 0,5 » était « valeur illisible ».
#[test]
fn a_number_is_shown_and_typed_with_a_decimal_comma() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    harness.run();
    let smoothing = harness.get_by_role_and_label(Role::TextInput, "Lissage (s)");
    assert_eq!(smoothing.accesskit_node().value().as_deref(), Some("0,2"));
    let gain = harness.get_by_role_and_label(Role::TextInput, "Gain");
    gain.focus();
    gain.type_text("0,5");
    harness.run();
    harness.get_by_label(RUN).click();
    until(&mut harness, "suivi")?;
    let asked = launches.asked(0);
    let (_, params) = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun appel")?;
    assert_eq!(params["arguments"]["gain"], 0.5);
    assert_eq!(params["arguments"]["smoothing"], 0.2);
    Ok(())
}
