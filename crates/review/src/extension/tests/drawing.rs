//! Le panneau d'une extension mené par le banc (SV-498) : `panel_render`
//! rend les blocs, un outil appelé les redemande, un refus se dit.

use std::error::Error as StdError;

use serde_json::{Map, Value, json};

use crate::client::tests::stub::{Answers, Reply};
use crate::extension::tests::memory::Mounted;
use crate::extension::{BOUNDS, Block, Drawn, Here, RENDER, Request, Status};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un manifeste qui déclare un onglet.
pub(crate) const PANEL: &str = "name = \"plans\"\ntitle = \"Plans\"\nversion = \"1\"\n\
     command = [\"plans\"]\nprovides = [\"tools\", \"panel\"]\n\n[panel]\n\
     title = \"Plans\"\nglyph = \"P\"\ncolor = \"#3a7bd5\"\nplace = \"tab\"\n";

/// L'extension : `panel_render` dit combien de fois `bump` a été appelé,
/// avec un bouton qui l'appelle ; `broken` rend une erreur.
pub(crate) fn plans(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    let bumps = seen
        .iter()
        .filter(|(method, params)| method == "tools/call" && params["name"] == "bump")
        .count();
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [
            { "name": RENDER, "inputSchema": { "type": "object" } },
            { "name": "bump", "title": "Compter", "inputSchema": { "type": "object" } },
        ]})),
        ("tools/call", Some("panel_render")) => {
            let blocks = json!({ "blocks": [
                { "type": "text", "text": format!("{bumps} appel(s)"), "style": "title" },
                { "type": "buttons", "buttons": [
                    { "label": "Compter", "tool": "bump", "primary": true },
                    { "label": "Absent", "tool": "nowhere" },
                ]},
            ]});
            Reply::Result(json!({
                "content": [{ "type": "text", "text": blocks.to_string() }],
                "structuredContent": blocks,
            }))
        }
        ("tools/call", Some("bump")) => Reply::Result(json!({
            "content": [{ "type": "text", "text": "compté" }],
        })),
        _ => Reply::Error,
    }
}

fn mounted() -> Result<Mounted, Box<dyn StdError>> {
    let mounted = Mounted::with(Answers::Seeing(plans), BOUNDS, (PANEL, "plans"))?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    Ok(mounted)
}

fn call(mounted: &Mounted, tool: &str) {
    let request = Request {
        tool: tool.into(),
        arguments: Map::new(),
    };
    mounted.bench.call(0, request, &Here::default());
}

fn title(drawn: &Drawn) -> Option<String> {
    let Drawn::Shown(blocks) = drawn else {
        return None;
    };
    blocks.iter().find_map(|block| match block {
        Block::Text { text, .. } => Some(text.clone()),
        _ => None,
    })
}

/// LE CRITÈRE : le panneau est voulu dès que l'extension est prête ;
/// `panel_render` le remplit ; un outil appelé le rend voulu de nouveau,
/// et la réponse suivante dit ce qui a changé.
///
/// Les mutations qu'il tue : des blocs jamais redemandés après un bouton ;
/// la réponse de `panel_render` montrée comme celle d'un outil.
#[test]
fn render_fills_the_panel_and_a_tool_call_wants_it_again() -> TestResult {
    let mounted = mounted()?;
    assert_eq!(mounted.bench.reports()[0].1.drawn, Drawn::Wanted);
    call(&mounted, RENDER);
    assert_eq!(mounted.bench.reports()[0].1.drawn, Drawn::Asked);
    let shown = mounted.until(|standing| matches!(standing.drawn, Drawn::Shown(_)))?;
    assert_eq!(title(&shown.drawn).as_deref(), Some("0 appel(s)"));
    assert_eq!(shown.last, None);
    call(&mounted, "bump");
    let bumped =
        mounted.until(|standing| standing.status == Status::Ready && standing.last.is_some())?;
    assert_eq!(bumped.drawn, Drawn::Wanted);
    call(&mounted, RENDER);
    let again = mounted.until(|standing| matches!(standing.drawn, Drawn::Shown(_)))?;
    assert_eq!(title(&again.drawn).as_deref(), Some("1 appel(s)"));
    Ok(())
}

/// LE CRITÈRE : une extension qui ne publie pas `panel_render` voit son
/// panneau refusé, avec la raison, et sert encore ses outils.
#[test]
fn a_missing_render_tool_refuses_the_panel_and_the_extension_keeps_serving() -> TestResult {
    let script: crate::client::tests::stub::Script = |method, params| match method {
        "tools/list" => Reply::Result(json!({ "tools": [] })),
        _ if params["name"] == RENDER => Reply::Error,
        _ => Reply::Result(json!({ "content": [] })),
    };
    let mounted = Mounted::with(Answers::Each(script), BOUNDS, (PANEL, "plans"))?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    call(&mounted, RENDER);
    let refused = mounted.until(|standing| matches!(standing.drawn, Drawn::Refused(_)))?;
    assert_eq!(refused.status, Status::Ready);
    Ok(())
}
