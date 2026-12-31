//! Le rognage de la fenêtre jointe au serveur partagé dit ce qu'elle a lu
//! (SV-344) : `seen`, que le serveur compare sous le verrou de l'écriture
//! (SV-273). Que l'agent ait rogné le clip ou l'ait déplacé sur sa piste,
//! le rognage qu'il a précédé est refusé en `stale_clip`, sans rien écrire.
//!
//! Le projet est celui de `montage.rs`, ses abscisses celles de `hand.rs` :
//! plan3 sur [240, 360) pixels, lu dans son média depuis 1/2 s ; un appui à
//! cinq pixels de son bord d'entrée, du côté de plan3 et hors de la zone
//! de roll de sa coupe avec plan2 (SV-482), tiré de 12 pixels, le rogne
//! de 7/24 s.
//! Ce que le serveur a écrit est lu par une session de l'agent, jamais
//! dans ce que la fenêtre garde.

use std::error::Error as StdError;

use egui::vec2;
use serde_json::{Value, json};

use super::drawing::{self, from_buttons, said, told};
use super::hand::{answered, on, press, quiet, release, span};
use super::handles::link_plan3_to_the_voice;
use super::session::Session;
use super::shared::{Shared, TOOLS, open, pages};
use super::shown::Shown;
use super::written::{self, rows};
use super::{Bounded, Outcome, PATIENCE, Site, TestResult, montage, oracle};

/// L'entrée de plan3, sur V1 en 6 s, que l'agent lit, et le rang de
/// l'historique.
fn plan3(agent: &mut Session) -> Outcome<(Value, Value)> {
    let page = agent.done("timeline_inspect", &json!({ "limit": 100 }))?;
    let tracks = page["tracks"].as_array().ok_or("page sans pistes")?;
    let v1 = tracks.iter().find(|track| track["name"] == "V1");
    let v1 = &v1.ok_or("V1 absente")?["track_id"];
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    let plan3 = clips
        .iter()
        .find(|clip| clip["track_id"] == *v1 && clip["position"] == "6/1");
    let plan3 = plan3.ok_or("plan3 absent")?.clone();
    Ok((plan3, page["history_position"].clone()))
}

/// Le rognage `plain` de la borne `edge` de `clip`, de `delta`, avec
/// `seen` recopié de l'entrée `read` si elle est donnée.
fn trim(clip: &Value, edge: &str, delta: &str, read: Option<&Value>) -> Value {
    let mut trim = json!({
        "op": "trim", "clip_id": clip, "edge": edge, "delta": delta, "mode": "plain",
    });
    if let Some(read) = read {
        let source = &read["source"];
        trim["seen"] = json!({
            "position": read["position"], "duration": read["duration"],
            "source": { "start": source["start"], "duration": source["duration"] },
        });
    }
    trim
}

/// Le code puis le message du refus que porte `answer`.
fn refusal(answer: &Value) -> Result<Vec<String>, Box<dyn StdError>> {
    if answer["isError"] != true {
        return Err(format!("timeline_edit n'a pas refusé : {answer}").into());
    }
    let refusal = &answer["structuredContent"];
    ["code", "message"]
        .into_iter()
        .map(|field| Ok(oracle::string(&refusal[field])?.to_owned()))
        .collect()
}

/// La fenêtre jointe au serveur partagé de `site`, l'agent y ayant ouvert
/// le projet, et la scène montrée.
fn joined(shared: &Shared, site: &Site, runtime: &Bounded) -> Outcome<(Session, Shown)> {
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let mut shown = shared.window(runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    Ok((agent, shown))
}

/// Ce que la vue montre est ce que `agent` lit, champ pour champ.
pub fn shown_as_read(shown: &Shown, agent: &mut Session) -> TestResult {
    let (timeline, media) = pages(agent)?;
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(
        drawn.rounded(),
        oracle::drawing(&timeline, &media)?.rounded()
    );
    Ok(())
}

/// LE CRITÈRE, sur le vrai serveur partagé : un appui sur le bord d'entrée
/// de plan3, puis l'agent rogne la fin de plan3 d'une seconde, et le
/// serveur le notifie à la fenêtre ; le geste relâché, son rognage part
/// avec ce que la fenêtre avait lu, et le serveur le refuse en
/// `stale_clip` : le rang et plan3, relus par l'agent, sont ceux qu'il
/// avait laissés. La fenêtre montre le refus mot pour mot, celui que
/// l'agent obtient en rejouant le même rognage, puis l'état du serveur :
/// plan3 sur [240, 320) pixels. Sa garde, qui ne compare d'un rognage que
/// la piste, l'a laissé partir.
///
/// Les mutations qu'elle tue, dans `crates/review/src/` : `seen` jamais
/// écrit (`client/write/request.rs`), et le rognage écrit sur le plan3 de
/// l'agent ; le rognage comparé à sa place par la garde de la fenêtre
/// (`domain/edit/guard.rs`), qui dit « projet modifié » sans rien envoyer.
#[test]
fn a_trim_after_the_agent_trimmed_the_same_clip_is_refused_and_writes_nothing() -> TestResult {
    let site = Site::new("partage-perime")?;
    if !montage::write(&site, "a_trim_after_the_agent_trimmed_the_same_clip")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let runtime = Bounded::new()?;
    let (mut agent, mut shown) = joined(&shared, &site, &runtime)?;
    let before = said(&shown.harness);
    let (read, _) = plan3(&mut agent)?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    while shown.rings.try_recv().is_ok() {}
    agent.done("timeline_edit", &trim(&read["id"], "out", "-1/1", None))?;
    // Le geste tenu, aucun appel n'est en vol : ce réveil est la
    // notification. Arrivée avant le relâchement, l'écriture qui part
    // l'éteint, et aucune relecture de suivi ne la suit.
    shown
        .rings
        .recv_timeout(PATIENCE)
        .map_err(|_| "écriture de l'agent jamais notifiée")?;
    let left = plan3(&mut agent)?;
    release(&mut shown, entry + vec2(12.0, 0.0));
    answered(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(shared.received(&TOOLS), [1, 2, 0, 0]);
    assert_eq!(plan3(&mut agent)?, left);
    let replay = trim(&read["id"], "in", "7/24", Some(&read));
    let refusal = refusal(&agent.call("timeline_edit", &replay)?)?;
    assert_eq!(refusal.first().map(String::as_str), Some("stale_clip"));
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), refusal);
    assert_eq!(from_buttons(&after), from_buttons(&before));
    shown_as_read(&shown, &mut agent)?;
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 320.0));
    Ok(())
}

/// L'agent déplace plan3 de 6 s à 12 s sur V1 pendant que la fenêtre en
/// tient le bord d'entrée : la relecture de sa garde, sur [6, 9), ne le
/// rend plus, et V1 relue entière le porte encore. Le rognage part avec
/// ce que la fenêtre avait lu, et le serveur le refuse en `stale_clip`,
/// comme celui que l'agent a précédé sur place : rien n'est écrit, la
/// fenêtre dit le refus que l'agent obtient en rejouant le même rognage,
/// puis montre plan3 sur [480, 600) pixels.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write.rs` : la
/// piste du clip jamais relue entière, où la fenêtre dit « projet
/// modifié » sans rien envoyer.
#[test]
fn a_trim_after_the_agent_moved_the_clip_along_its_track_is_refused_stale_clip() -> TestResult {
    let site = Site::new("partage-glisse")?;
    if !montage::write(&site, "a_trim_after_the_agent_moved_the_clip")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let runtime = Bounded::new()?;
    let (mut agent, mut shown) = joined(&shared, &site, &runtime)?;
    let before = said(&shown.harness);
    let (read, _) = plan3(&mut agent)?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    while shown.rings.try_recv().is_ok() {}
    let along = json!({
        "op": "move", "clip_id": read["id"], "track_id": read["track_id"], "at": "12/1",
    });
    agent.done("timeline_edit", &along)?;
    shown
        .rings
        .recv_timeout(PATIENCE)
        .map_err(|_| "écriture de l'agent jamais notifiée")?;
    let left = pages(&mut agent)?;
    release(&mut shown, entry + vec2(12.0, 0.0));
    answered(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(shared.received(&TOOLS), [1, 2, 0, 0]);
    assert_eq!(pages(&mut agent)?, left);
    let replay = trim(&read["id"], "in", "7/24", Some(&read));
    let refusal = refusal(&agent.call("timeline_edit", &replay)?)?;
    assert_eq!(refusal.first().map(String::as_str), Some("stale_clip"));
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), refusal);
    // Plan3 parti en 12 s, la coupe de 6 s n'est plus, ni sa prise
    // (SV-444).
    let mut kept = from_buttons(&before).to_vec();
    kept.retain(|label| label != "Coupe de V1 à 00:00:06.000");
    assert_eq!(from_buttons(&after), kept);
    shown_as_read(&shown, &mut agent)?;
    assert_eq!(span(&shown, "plan3.mp4")?, (480.0, 600.0));
    Ok(())
}

/// LE CRITÈRE, l'écriture à jour : plan3 lié à la voix dans le fichier, la
/// fenêtre rogne le début de plan3 de 12 pixels sur la scène qu'elle vient
/// de lire. Son `seen` dit plan3 et la voix tels que le serveur les tient :
/// le rognage passe, le rang avance d'un, et l'agent relit plan3 en
/// [151/24, 9), la voix rognée du même écart en [31/24, 11), et le fondu
/// de la coupe de 6 s retiré ; ce que la vue montre ensuite.
///
/// Les mutations qu'elle tue, dans `crates/review/src/domain/edit/party.rs`
/// : les membres absents de `seen`, que le serveur lit comme un lien posé
/// depuis la lecture ; la place du clip donnée pour sa source.
#[test]
fn a_trim_of_a_linked_clip_on_the_scene_just_read_is_written() -> TestResult {
    let site = Site::new("partage-lie")?;
    if !montage::write(&site, "a_trim_of_a_linked_clip_on_the_scene_just_read")? {
        return Ok(());
    }
    link_plan3_to_the_voice(&site)?;
    let shared = Shared::start(&site, &[])?;
    let runtime = Bounded::new()?;
    let (mut agent, mut shown) = joined(&shared, &site, &runtime)?;
    let (_, rank) = plan3(&mut agent)?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    release(&mut shown, entry + vec2(12.0, 0.0));
    answered(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);
    let (timeline, media) = pages(&mut agent)?;
    let rank = rank.as_u64().ok_or("rang illisible")?;
    let first = timeline.first().ok_or("aucune page")?;
    assert_eq!(first["history_position"], json!(rank + 1), "{first}");
    let written = written::of_pages(&timeline, &media)?;
    let trimmed = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "151/24", "9/1"],
        ["Voix", "voix.wav", "31/24", "11/1"],
    ]);
    assert_eq!(written.clips, trimmed);
    assert_eq!(written.fades, rows(&[["V1", "3/1", "1/2"]]));
    shown_as_read(&shown, &mut agent)?;
    Ok(())
}
