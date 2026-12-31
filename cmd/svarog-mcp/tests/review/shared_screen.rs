//! L'écran de montage sur la fenêtre jointe au serveur partagé (SV-349) :
//! « Annuler » et « Rétablir » mènent l'historique que l'agent a écrit, les
//! médias se décrivent d'un clic, et l'inspecteur montre du clip choisi ce
//! que l'agent relit. Chaque attendu vient d'une seconde session, celle de
//! l'agent, jamais de la fenêtre.
//!
//! Le projet est celui de `montage.rs`, ouvert par l'agent dans le
//! processus avant que la fenêtre ne le joigne.

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::hand::{answered, quiet};
use super::patience::patiently;
use super::session::Session;
use super::shared::{Shared, open, pages};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Les deux outils de l'historique, dans l'ordre où le journal les compte.
const WALKS: [&str; 2] = ["timeline_undo", "timeline_redo"];

/// Le résumé de la première page de l'agent, et le clip de V1 posé en
/// `at`.
fn clip_at(agent: &mut Session, at: &str) -> Outcome<(Value, Value)> {
    let (timeline, _) = pages(agent)?;
    let first = timeline.first().ok_or("aucune page")?.clone();
    let mut clips = timeline.iter().filter_map(|page| page["clips"].as_array());
    let clip = clips.find_map(|page| page.iter().find(|clip| clip["position"] == at));
    let clip = clip.ok_or_else(|| format!("aucun clip en {at}"))?;
    Ok((first, clip.clone()))
}

/// Le rang d'historique que l'agent relit.
fn rank(agent: &mut Session) -> Outcome<Value> {
    Ok(clip_at(agent, "0/1")?.0["history_position"].clone())
}

/// Un clic sur le bouton `label` de la barre, puis la réponse de
/// l'écriture qu'il fait partir.
fn press(shown: &mut Shown, label: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    answered(shown)
}

/// LE CRITÈRE de l'historique : l'agent déplace plan3 de 6 s à 7 s ;
/// « Annuler » dans la fenêtre envoie un `timeline_undo`, et l'agent relit
/// plan3 en 6 s, son rang reculé d'un pas ; « Rétablir » le rejoue, plan3
/// relu en 7 s ; « Rétablir », inactif ensuite, n'envoie plus rien.
///
/// Les mutations qu'elle tue, dans `crates/review/src/` : l'annulation
/// envoyée comme une opération de `timeline_edit`
/// (`client/write/request.rs`) ; l'historique de la ressource jamais lu,
/// les deux boutons inactifs (`domain/scene/current.rs`).
#[test]
fn annuler_takes_back_the_agents_last_write_and_retablir_replays_it() -> TestResult {
    let site = Site::new("partage-historique")?;
    if !montage::write(&site, "annuler_takes_back_the_agents_last_write")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let (summary, plan3) = clip_at(&mut agent, "6/1")?;
    let track = summary["tracks"][0]["track_id"].clone();
    let shift = json!({ "op": "move", "clip_id": plan3["id"], "track_id": track, "at": "7/1" });
    agent.done("timeline_edit", &shift)?;
    let moved = rank(&mut agent)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    press(&mut shown, "Annuler")?;
    assert_eq!(shared.received(&WALKS), [1, 0]);
    assert_eq!(clip_at(&mut agent, "6/1")?.1["id"], plan3["id"]);
    assert_eq!(rank(&mut agent)?, json!(moved.as_u64().ok_or("rang")? - 1));
    press(&mut shown, "Rétablir")?;
    assert_eq!(shared.received(&WALKS), [1, 1]);
    assert_eq!(clip_at(&mut agent, "7/1")?.1["id"], plan3["id"]);
    assert_eq!(rank(&mut agent)?, moved);
    shown.harness.get_by_label("Rétablir").click();
    shown.harness.step();
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(shared.received(&WALKS), [1, 1]);
    Ok(())
}

/// LE CRITÈRE des panneaux : la liste des médias n'ajoute aucun appel à
/// la lecture de la ressource ; choisir voix.wav appelle `media_info` une
/// fois et montre son codec et sa fréquence, tels que l'agent les lit ;
/// plan2 choisi sur la timeline, l'inspecteur montre sa fin et sa source
/// telles que l'agent les relit par `timeline_inspect`.
///
/// Les mutations qu'elle tue, dans `crates/review/src/` : la description
/// demandée à chaque relecture (`window.rs`) ; le flux jamais montré
/// (`window/library.rs`) ; la source d'un autre clip montrée
/// (`window/inspector.rs`).
#[test]
fn the_panels_describe_a_medium_once_and_show_the_chosen_clip_as_the_agent_reads_it() -> TestResult
{
    let site = Site::new("partage-ecran")?;
    if !montage::write(&site, "the_panels_describe_a_medium_once")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.wide_window(&runtime, site.project())?;
    shown.until_shown("Médias")?;
    assert_eq!(shared.received(&["media_list", "media_info"]), [0, 0]);
    let probe = probe_the_voice(&mut agent)?;
    pick(&mut shown, "voix.wav", true)?;
    // L'inspecteur demande après l'image en vol, qu'un poste chargé rend
    // en plus de dix secondes (SV-379).
    patiently(&mut shown, |shown| shown.shows("Conteneur"))?;
    assert_eq!(shared.received(&["media_list", "media_info"]), [1, 2]);
    let stream = &probe["info"]["streams"][0];
    for part in [
        stream["codec"].as_str().ok_or("codec")?.to_owned(),
        format!("{} Hz", stream["sample_rate"]),
    ] {
        let shown_part = shown.harness.query_by_label_contains(&part).is_some();
        assert!(shown_part, "{part} : {:?}", shown.harness.root());
    }
    the_inspector_shows_plan2_as_the_agent_reads_it(&mut shown, &mut agent)
}

/// Ce que `media_info` dit à l'agent de voix.wav, nommée par son
/// catalogue.
fn probe_the_voice(agent: &mut Session) -> Outcome<Value> {
    let (_, media) = pages(agent)?;
    let mut rows = media.iter().filter_map(|page| page["media"].as_array());
    let voice = rows.find_map(|page| page.iter().find(|row| row["file_name"] == "voix.wav"));
    let voice = voice.ok_or("voix.wav absente du catalogue")?;
    agent.done("media_info", &json!({ "media_id": voice["id"] }))
}

/// Plan2 choisi sur la timeline, l'inspecteur montre sa fin et sa source
/// telles que l'agent les relit.
fn the_inspector_shows_plan2_as_the_agent_reads_it(
    shown: &mut Shown,
    agent: &mut Session,
) -> TestResult {
    let (_, plan2) = clip_at(agent, "3/1")?;
    pick(shown, "plan2.mp4", false)?;
    let source = &plan2["source"];
    let range = format!(
        "{} – {}",
        source["start_display"].as_str().ok_or("début")?,
        source["end_display"].as_str().ok_or("fin")?
    );
    let end = plan2["end_display"]
        .as_str()
        .ok_or("fin du clip")?
        .to_owned();
    patiently(shown, |shown| shown.shows(&range))?;
    assert!(shown.shows(&end), "{end} : {:?}", shown.harness.root());
    Ok(())
}

/// Un clic sur le nœud `label` le plus à gauche (`left`), la ligne d'un
/// média, ou le plus à droite, son clip sur la timeline.
fn pick(shown: &mut Shown, label: &str, left: bool) -> TestResult {
    let nodes = shown.harness.query_all_by_label(label);
    let x = |node: &egui_kittest::Node<'_>| node.rect().left();
    let node = if left {
        nodes.min_by(|a, b| x(a).total_cmp(&x(b)))
    } else {
        nodes.max_by(|a, b| x(a).total_cmp(&x(b)))
    };
    node.ok_or_else(|| format!("« {label} » absent"))?.click();
    shown.harness.step();
    Ok(())
}
