//! Ce que la fenêtre jointe au serveur partagé montre du projet de l'agent,
//! et ce qu'elle lui en laisse (SV-240, ADR 0016).
//!
//! Le projet est celui de `montage.rs`, écrit et fermé avant que le serveur
//! partagé ne démarre. L'agent l'y ouvre, puis y insère un quatrième plan :
//! plan2 lu de 0,5 s à 2,5 s, posé en 9 s sur V1, après plan3, soit
//! [360, 440) pixels à 40 pixels par seconde. Ce que la fenêtre montre est
//! jugé contre ce qu'une seconde session de l'agent lit du projet du
//! processus (`shared.rs`), et contre ce littéral.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::drawing::{self, Drawing};
use super::session::Session;
use super::shared::{Shared, TOOLS, open, pages};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage, oracle};

/// L'agent pose plan2 en 9 s sur V1, après plan3.
pub fn insert_a_fourth_shot(agent: &mut Session) -> TestResult {
    let page = agent.done("timeline_inspect", &json!({ "limit": 100 }))?;
    let tracks = page["tracks"].as_array().ok_or("page sans pistes")?;
    let v1 = tracks.iter().find(|track| track["name"] == "V1");
    let v1 = &v1.ok_or("V1 absente")?["track_id"];
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    let plan2 = clips
        .iter()
        .find(|clip| clip["track_id"] == *v1 && clip["position"] == "3/1");
    let source = json!({
        "media_id": plan2.ok_or("plan2 absent")?["media_id"],
        "start": "1/2",
        "duration": "2/1",
    });
    let insert = json!({ "op": "insert", "track_id": v1, "at": "9/1", "source": source });
    agent.done("timeline_edit", &insert)?;
    Ok(())
}

/// Ce que la fenêtre montre, une fois jugé que V1 y porte le plan inséré
/// et que c'est, champ pour champ, ce qu'une seconde session de l'agent
/// lit.
pub fn shows_the_fourth_shot(shared: &Shared, shown: &Shown) -> Outcome<Drawing> {
    let drawn = drawing::of_window(&shown.harness)?;
    let v1 = &drawn.lanes.first().ok_or("aucune piste montrée")?.blocks;
    let inserted = ("plan2.mp4".to_owned(), 360.0, 440.0);
    assert!(v1.contains(&inserted), "{v1:?}");
    let (timeline, media) = pages(&mut shared.agent()?)?;
    assert_eq!(drawn, oracle::drawing(&timeline, &media)?);
    Ok(drawn)
}

/// Les critères : l'agent ouvre le projet et y insère ; la fenêtre jointe
/// au même serveur voit le plan inséré sans rien ouvrir, pas même le projet
/// qu'on lui donne, et montre champ pour champ ce qu'une seconde session de
/// l'agent lit ; fermée, elle laisse le projet ouvert à l'agent, qui le lit
/// encore. Le journal du serveur ne compte que l'ouverture et l'insertion
/// de l'agent, avant comme après la fermeture : aucune sauvegarde, aucun
/// `project_close`. La fermeture est jugée une fois la session de la
/// fenêtre finie côté serveur, pour qu'une requête de départ y soit déjà
/// comptée.
///
/// Les mutations qu'elle tue, dans `crates/review/src/client/` : une
/// lecture partagée qui ouvre le projet donné avant de lire
/// (`shared.rs`), et le journal compte deux ouvertures ; une attache qui
/// envoie `project_close` en partant (`client.rs`, à la fin de la file),
/// et l'agent lit `no_project`.
#[test]
fn the_window_sees_what_the_agent_inserted_and_leaves_it_the_project_open() -> TestResult {
    let site = Site::new("partage-vue")?;
    if !montage::write(&site, "the_window_sees_what_the_agent_inserted")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    insert_a_fourth_shot(&mut agent)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    shows_the_fourth_shot(&shared, &shown)?;
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);

    let before = shared.ended();
    *shown.harness.state_mut() = None;
    shared.until_ended(before)?;
    let page = agent.done("timeline_inspect", &json!({}))?;
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    assert_eq!(clips.len(), 5, "{page}");
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);
    Ok(())
}

/// Le code et le message du refus que `session` lit sur `timeline_inspect`.
pub fn refusal(session: &mut Session) -> Outcome<Vec<String>> {
    let answer = session.call("timeline_inspect", &json!({}))?;
    if answer["isError"] != true {
        return Err(format!("timeline_inspect n'a pas refusé : {answer}").into());
    }
    let refused = &answer["structuredContent"];
    let field = |name: &str| refused[name].as_str().map(str::to_owned);
    let said: Option<Vec<String>> = ["code", "message"].into_iter().map(field).collect();
    said.ok_or_else(|| format!("refus illisible : {answer}").into())
}

/// Un projet est donné à la fenêtre, que l'agent tient déjà. L'agent le
/// ferme, comme pour en ouvrir un autre ; « Relire » montre `no_project`
/// et n'ouvre rien, si bien que l'ouverture suivante de l'agent aboutit au
/// lieu d'être refusée par `already_open`. Le journal compte les deux
/// ouvertures de l'agent et sa fermeture, rien de la fenêtre. Le clic est
/// lu à la première image après la fermeture, avant la relecture que sa
/// notification ferait partir à la même image (SV-276) : c'est « Relire »
/// qui relit.
///
/// La mutation qu'elle tue : « Relire » mené comme la lecture de l'attache,
/// qui rouvre le projet donné dès que le processus n'en tient aucun
/// (`crates/review/src/domain/ask.rs`, `client/tenure.rs`).
#[test]
fn relire_never_reopens_the_project_the_agent_closed() -> TestResult {
    let site = Site::new("partage-refermer")?;
    if !montage::write(&site, "relire_never_reopens_the_project_the_agent_closed")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    agent.done("project_close", &json!({}))?;

    let button = shown.harness.query_by_label("Relire");
    button.ok_or("« Relire » absent")?.click();
    shown.until_shown("no_project")?;
    open(&mut agent, &site)?;
    let counted = shared.received(&["project_open", "project_close"]);
    assert_eq!(counted, [2, 1]);
    Ok(())
}

/// Le critère « couper le serveur », sur le serveur partagé : tué sous la
/// fenêtre au repos, il ne s'apprend qu'à l'appel suivant. « Relire »
/// échoue alors sur la connexion refusée, et la fenêtre dit « serveur
/// perdu », sans panique ; elle répond encore aux images qui suivent.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/decode.rs` :
/// l'échec du transport rendu en réponse inattendue, qui dirait
/// « réponse inattendue » d'un serveur qui n'est plus là.
#[test]
fn a_killed_shared_server_is_lost_at_the_next_call() -> TestResult {
    let site = Site::new("partage-perdu")?;
    if !montage::write(&site, "a_killed_shared_server_is_lost_at_the_next_call")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    open(&mut shared.agent()?, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, None)?;
    shown.until_shown("Voix")?;
    drop(shared);

    let button = shown.harness.query_by_label("Relire");
    button.ok_or("« Relire » absent")?.click();
    shown.until_shown("serveur perdu")?;
    for _ in 0..8 {
        shown.harness.step();
    }
    assert!(shown.shows("serveur perdu"), "{:?}", shown.harness.root());
    Ok(())
}
