//! L'exemple d'un onglet fait de blocs (`examples/extensions/plans`,
//! SV-498) contre le vrai `svarog-mcp` : la fenêtre sert le projet en
//! HTTP et lance l'extension ; ses blocs disent les plans de la timeline,
//! et son bouton pose un marqueur sur chacun, que la fenêtre voit.
//!
//! **Sans Python ou sans le SDK MCP**, l'épreuve n'est pas jouée et le dit
//! sur stderr.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};

use serde_json::Map;
use svarog_review::{
    Action, Bench, Call, Delivery, Drawn, Here, PanelBlock, RENDER, Request, Session, Status, Wake,
    attach_served,
};

use super::example::{Asleep, example, only, served, until};
use super::{Bell, Bounded, Site, TestResult, montage, next};

/// L'exemple `plans` de `examples`, lancé sur `runtime`, montant par
/// `session`.
fn launched(
    runtime: &tokio::runtime::Handle,
    examples: &Path,
    journals: &Path,
    session: Session,
) -> Result<Bench, Box<dyn StdError>> {
    let actives = only(examples, "plans");
    if actives.is_empty() {
        return Err("exemple absent".into());
    }
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    Ok(Bench::start(runtime, actives, journals, (session, wake)))
}

/// Les blocs que `panel_render` rend, une fois rendus ; le journal de
/// l'extension dit pourquoi sinon.
fn drawn(bench: &Bench, journals: &Path) -> Result<Vec<PanelBlock>, Box<dyn StdError>> {
    let request = Request {
        tool: RENDER.into(),
        arguments: Map::new(),
    };
    bench.call(0, request, &Here::default());
    let standing = until(bench, |standing| {
        matches!(standing.drawn, Drawn::Shown(_) | Drawn::Refused(_))
    })?;
    let log = fs::read_to_string(journals.join("plans.log")).unwrap_or_default();
    match standing.drawn {
        Drawn::Shown(blocks) => Ok(blocks),
        other => Err(format!("{other:?}\n{log}").into()),
    }
}

/// Le bouton de `blocks`, son outil et ses arguments.
fn button(blocks: &[PanelBlock]) -> Option<Action> {
    blocks.iter().find_map(|block| match block {
        PanelBlock::Buttons(actions) => actions.first().cloned(),
        _ => None,
    })
}

/// LE CRITÈRE : l'exemple d'un onglet rend des blocs tirés du projet (un
/// tableau d'une ligne par plan vidéo, un graphique, un bouton) ; son
/// bouton appelle l'outil de l'extension, qui pose un marqueur sur chaque
/// plan long par le serveur ; la fenêtre le voit.
///
/// Les mutations qu'il tue : des blocs qui ne lisent pas le projet ; un
/// bouton vers un outil que l'extension ne publie pas ; un marqueur écrit
/// hors du serveur, que la fenêtre ne verrait pas.
#[test]
fn the_tab_example_draws_the_shots_and_its_button_marks_them() -> TestResult {
    let Some(examples) = example("the_tab_example_draws_the_shots") else {
        return Ok(());
    };
    let site = Site::new("exemple-plans")?;
    if !montage::write(&site, "the_tab_example_draws_the_shots")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let handle = runtime.runtime()?.handle();
    let (bell, rings) = mpsc::channel();
    let attached = attach_served(handle, served(&site)?, Bell(bell))?;
    let mut link = attached.link;
    assert_eq!(next(&mut link, &rings)?, Delivery::Ready);
    link.send(Call::Read);
    assert!(matches!(next(&mut link, &rings)?, Delivery::Read { .. }));
    let journals = site.dir.join("journaux");
    let bench = launched(handle, &examples, &journals, attached.session)?;
    until(&bench, |standing| standing.status == Status::Ready)?;
    let blocks = drawn(&bench, &journals)?;
    shows_the_shots(&blocks);
    pressed(&bench, &blocks)?;
    seen_by_the_window(&mut link, &rings)
}

/// Le bouton de `blocks` pressé, son seuil ramené à 2 s : les trois plans
/// de 3 s sont marqués.
fn pressed(bench: &Bench, blocks: &[PanelBlock]) -> TestResult {
    let mut action = button(blocks).ok_or("aucun bouton")?;
    let tools = bench.reports().remove(0).1.tools;
    assert!(tools.iter().any(|tool| tool.name == action.tool));
    action.arguments.insert("seconds".into(), 2.into());
    let request = Request {
        tool: action.tool,
        arguments: action.arguments,
    };
    bench.call(0, request, &Here::default());
    let standing = until(bench, |standing| standing.last.is_some())?;
    let said = format!("{:?}", standing.last);
    assert!(said.contains("3 marqueur(s)"), "{standing:?}");
    Ok(())
}

/// Les blocs disent les trois plans du montage : une ligne chacun, et un
/// graphique.
fn shows_the_shots(blocks: &[PanelBlock]) {
    let rows = blocks.iter().find_map(|block| match block {
        PanelBlock::Table { rows, .. } => Some(rows.len()),
        _ => None,
    });
    assert_eq!(rows, Some(3), "{blocks:?}");
    assert!(
        blocks
            .iter()
            .any(|block| matches!(block, PanelBlock::Chart(_)))
    );
}

/// La fenêtre voit les trois marqueurs que le bouton a fait poser.
fn seen_by_the_window(link: &mut svarog_review::Link, rings: &mpsc::Receiver<()>) -> TestResult {
    assert_eq!(next(link, rings)?, Delivery::Changed);
    link.send(Call::Reread);
    let Delivery::Read { scene, .. } = next(link, rings)? else {
        return Err("relecture sans scène".into());
    };
    assert_eq!(format!("{scene:?}").matches("Plan long").count(), 3);
    Ok(())
}
