//! Un geste de la fenêtre pendant qu'un autre client écrit le projet
//! (SV-242) : l'auteur, un second `svarog-mcp` mené comme l'agent le mène,
//! écrit entre l'appui et le relâchement, ou tient le projet ouvert au
//! relâchement. La fenêtre ne tient aucun verrou pendant le geste : seul
//! l'échange d'écriture le prend, au relâchement.
//!
//! L'affichage qui suit est jugé contre le serveur relu en seconde session
//! (`oracle.rs`), et le refus contre celui qu'une seconde session obtient
//! en rejouant la même demande.

use std::error::Error as StdError;
use std::fs;

use egui::vec2;
use serde_json::{Value, json};

use super::author::Author;
use super::drawing::{self, from_buttons, said, told};
use super::hand::{self, answered, count, counted, on, press, release, span};
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage, oracle};

/// Les identifiants que la première page du projet de test donne : V1,
/// plan3, et le média de plan2.
pub struct Ids {
    pub v1: Value,
    pub plan3: Value,
    pub plan2_media: Value,
}

/// Une session de l'auteur sur le projet de `site`, ouverte, et les
/// identifiants qu'elle y lit.
fn open(site: &Site, journal: &str) -> Result<(Author, Ids), Box<dyn StdError>> {
    let mut author = Author::start(site, journal)?;
    author.call("project_open", &json!({ "path": oracle::path(site)? }))?;
    let page = author.call("timeline_inspect", &json!({ "limit": 100 }))?;
    let tracks = page["tracks"].as_array().ok_or("page sans pistes")?;
    let v1 = tracks.iter().find(|track| track["name"] == "V1");
    let v1 = v1.ok_or("V1 absente")?["track_id"].clone();
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    let at = |position: &str| {
        let clip = clips
            .iter()
            .find(|clip| clip["track_id"] == v1 && clip["position"] == position);
        clip.ok_or(format!("aucun clip de V1 en {position}"))
    };
    let ids = Ids {
        plan3: at("6/1")?["id"].clone(),
        plan2_media: at("3/1")?["media_id"].clone(),
        v1,
    };
    Ok((author, ids))
}

/// L'auteur écrit `edit` dans le projet de `site`, le sauve, le ferme.
fn author_writes(site: &Site, edit: impl FnOnce(&Ids) -> Value) -> TestResult {
    let (mut author, ids) = open(site, "auteur-concurrent.log")?;
    author.call("timeline_edit", &edit(&ids))?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Le refus qu'une seconde session obtient en demandant `edit` : son code,
/// puis son message. Elle ferme sans sauver ; refusée, la demande n'a rien
/// écrit.
pub fn refusal_of(
    site: &Site,
    edit: impl FnOnce(&Ids) -> Value,
) -> Result<Vec<String>, Box<dyn StdError>> {
    let (mut second, ids) = open(site, "rejoue.log")?;
    let answer = second.answer("timeline_edit", &edit(&ids))?;
    second.call("project_close", &json!({}))?;
    second.finish()?;
    if answer["isError"] != true {
        return Err(format!("timeline_edit n'a pas refusé : {answer}").into());
    }
    let refusal = &answer["structuredContent"];
    ["code", "message"]
        .into_iter()
        .map(|field| Ok(oracle::string(&refusal[field])?.to_owned()))
        .collect()
}

/// Le critère : un glissé de plan3 de 120 pixels, 3 s, relâché sur une
/// place qu'un autre client a prise entre l'appui et le relâchement — un
/// clip d'une seconde posé en 9 s sur V1. Le domaine refuse, la fenêtre
/// montre son refus mot pour mot, celui qu'une seconde session obtient en
/// rejouant le même `move`, puis l'état du serveur, sans fantôme : plan3
/// une fois, à sa place.
///
/// Les mutations qu'elle tue : la relecture sautée quand `timeline_edit`
/// refuse (`client/write.rs`), où la vue garde sa scène d'avant, sans le
/// clip que l'autre client a posé ; l'aperçu relâché gardé après la réponse
/// (`window/grip.rs`), le fantôme de plan3 en 9 s.
#[test]
fn a_place_taken_during_the_drag_is_refused_and_the_view_returns_to_the_server() -> TestResult {
    let site = Site::new("concurrent")?;
    if !montage::write(&site, "a_place_taken_during_the_drag")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[40.0, 80.0, 120.0]);
    author_writes(&site, |ids| {
        let source = json!({ "media_id": ids.plan2_media, "start": "1/2", "duration": "1/1" });
        json!({ "op": "insert", "track_id": ids.v1, "at": "9/1", "source": source })
    })?;
    release(&mut shown, from + vec2(120.0, 0.0));
    answered(&mut shown)?;
    let written = refusal_of(
        &site,
        |ids| json!({ "op": "move", "clip_id": ids.plan3, "track_id": ids.v1, "at": "9/1" }),
    )?;
    assert_eq!(written.first().map(String::as_str), Some("command"));
    let shown_said = said(&shown.harness);
    // Les boutons de la barre s'ouvrent sur « Exporter » (SV-410).
    let buttons = shown_said.iter().position(|label| label == "Exporter");
    let told = buttons.and_then(|at| shown_said.get(at.checked_sub(written.len())?..at));
    assert_eq!(told, Some(written.as_slice()), "{shown_said:?}");
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    assert_eq!(count(&shown, "plan3.mp4"), 1);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// L'agent tient le projet ouvert au relâchement : l'ouverture de
/// l'écriture est refusée en `locked`, que la fenêtre montre mot pour mot
/// au-dessus de la scène, comme une seconde session le lit ; la scène reste
/// la dernière lue, et le fichier n'a pas bougé. C'est un écart : jusqu'à
/// SV-166 et SV-275, un agent qui tient le projet fait refuser tout geste.
///
/// La mutation qu'elle tue, dans `domain/desk.rs` : le refus d'une
/// écriture jamais dit, la vue muette sur un geste qui n'a rien écrit.
#[test]
fn the_agent_holding_the_project_refuses_the_gesture_word_for_word() -> TestResult {
    let site = Site::new("agent-tient")?;
    if !montage::write(&site, "the_agent_holding_the_project")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let (before, view) = (said(&shown.harness), drawing::of_window(&shown.harness)?);
    let bytes = fs::read(site.project())?;
    let mut agent = Author::start(&site, "agent.log")?;
    agent.call("project_open", &json!({ "path": oracle::path(&site)? }))?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    answered(&mut shown)?;
    let written = oracle::refusal(&site)?;
    agent.call("project_close", &json!({}))?;
    agent.finish()?;
    assert_eq!(written.first().map(String::as_str), Some("locked"));
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), written);
    assert_eq!(from_buttons(&after), from_buttons(&before));
    assert_eq!(drawing::of_window(&shown.harness)?, view);
    assert_eq!(fs::read(site.project())?, bytes);
    Ok(())
}

/// La fin de plan3 rognée d'une seconde par l'auteur, en 8 s.
fn plan3_trimmed_by_the_author(ids: &Ids) -> Value {
    json!({ "op": "trim", "clip_id": ids.plan3, "edge": "out", "delta": "-1/1", "mode": "plain" })
}

/// L'auteur rogne plan3 d'une seconde après la lecture de la fenêtre ; un
/// glissé de plan3, calculé sur la scène périmée, n'écrit rien : la garde
/// relit plan3 ailleurs, le journal du serveur de la fenêtre ne compte
/// aucun `timeline_edit`, la vue montre ce qu'une seconde session relit, et
/// le constat « projet modifié » est dit au-dessus d'elle. Un déplacement
/// n'a pas `seen` : sa garde est la seule (SV-344).
///
/// La mutation qu'elle tue, dans `domain/edit/guard.rs` : la garde qui
/// tient toujours, et le déplacement écrit sur un plan3 que la vue
/// montrait plus long.
#[test]
fn a_move_on_a_stale_view_writes_nothing_and_says_projet_modifie() -> TestResult {
    let site = Site::new("perime")?;
    if !montage::write(&site, "a_move_on_a_stale_view")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let before = said(&shown.harness);
    author_writes(&site, plan3_trimmed_by_the_author)?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    answered(&mut shown)?;
    assert_eq!(hand::received(&site, &["timeline_edit"])?, [0]);
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), ["projet modifié"]);
    assert_eq!(from_buttons(&after), from_buttons(&before));
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 320.0));
    Ok(())
}

/// L'auteur rogne plan3 d'une seconde après la lecture de la fenêtre ; un
/// rognage de son début, calculé sur la scène périmée, part avec ce que la
/// fenêtre a lu de plan3, et son serveur le refuse en `stale_clip` sans
/// rien écrire : aucune sauvegarde, le fichier resté à l'octet celui de
/// l'auteur. La fenêtre montre ce refus mot pour mot, celui qu'une seconde
/// session obtient en rejouant le même rognage, puis ce qu'elle relit.
///
/// Les mutations qu'elle tue : `seen` jamais écrit
/// (`client/write/request.rs`), et le rognage écrit sur le plan3 de
/// l'auteur ; le rognage comparé à sa place par la garde de la fenêtre
/// (`domain/edit/guard.rs`), qui dit « projet modifié » sans rien envoyer.
#[test]
fn a_trim_on_a_stale_view_is_refused_stale_clip_and_writes_nothing() -> TestResult {
    let site = Site::new("perime-rogne")?;
    if !montage::write(&site, "a_trim_on_a_stale_view")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let before = said(&shown.harness);
    author_writes(&site, plan3_trimmed_by_the_author)?;
    let bytes = fs::read(site.project())?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    release(&mut shown, entry + vec2(12.0, 0.0));
    answered(&mut shown)?;
    let tools = ["timeline_edit", "project_save"];
    assert_eq!(hand::received(&site, &tools)?, [1, 0]);
    assert_eq!(fs::read(site.project())?, bytes);
    let written = refusal_of(&site, |ids| {
        let seen = json!({ "position": "6/1", "duration": "3/1",
                           "source": { "start": "1/2", "duration": "3/1" } });
        json!({ "op": "trim", "clip_id": ids.plan3, "edge": "in",
                "delta": "7/24", "mode": "plain", "seen": seen })
    })?;
    assert_eq!(written.first().map(String::as_str), Some("stale_clip"));
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), written);
    assert_eq!(from_buttons(&after), from_buttons(&before));
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 320.0));
    Ok(())
}
