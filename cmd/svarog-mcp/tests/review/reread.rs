//! « Relire » contre le vrai `svarog-mcp`, en attache enfant (SV-240) :
//! lancée pendant que l'agent tient le projet, la fenêtre voit son attache
//! refusée en `locked` ; l'agent le ferme, et la relecture montre la
//! scène, sans relancer la fenêtre ni son serveur.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::author::Author;
use super::drawing;
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage, oracle};

/// Le critère : refusée à l'attache tant que l'agent tient le projet, la
/// fenêtre montre après « Relire » ce que le serveur rend à une seconde
/// session, et le refus n'y est plus.
///
/// Les mutations qu'elle tue : le refus d'attache montré sans « Relire »
/// (`crates/review/src/window.rs`) ; le refus d'attache sans relecture au
/// modèle (`crates/review/src/domain/ask.rs`), qui laisse le refus montré.
#[test]
fn relire_shows_the_scene_once_the_agent_has_closed_the_project() -> TestResult {
    let site = Site::new("relire")?;
    if !montage::write(&site, "relire_shows_the_scene_once_the_agent_has_closed")? {
        return Ok(());
    }
    let mut agent = Author::start(&site, "agent-relire.log")?;
    agent.call("project_open", &json!({ "path": oracle::path(&site)? }))?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("locked")?;
    agent.call("project_close", &json!({}))?;
    agent.finish()?;
    let button = shown.harness.query_by_label("Relire");
    button.ok_or("« Relire » absent")?.click();
    shown.until_shown("Voix")?;
    assert!(!shown.shows("locked"), "{:?}", shown.harness.root());
    assert_eq!(drawing::of_window(&shown.harness)?, oracle::read(&site)?);
    Ok(())
}
