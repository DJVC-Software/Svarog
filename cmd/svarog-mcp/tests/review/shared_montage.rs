//! Monter sans l'agent sur le serveur partagé (SV-364) : Suppr et
//! Maj+Suppr retirent le clip choisi, sa vitesse se change dans
//! l'inspecteur, une piste s'ajoute, se tait, se verrouille et se retire,
//! et « Annuler » défait chaque écriture. Chaque attendu vient de la
//! session de l'agent, jamais de la fenêtre : le bouchon de
//! `crates/review` ne juge pas les requêtes, le vrai serveur si.
//!
//! Le projet est celui de `montage.rs` : sur V1, plan1 de 0 à 3 s, plan2
//! de 3 à 6 s, plan3 de 6 à 9 s ; sur Voix, la voix de 1 à 11 s ; à 40
//! pixels par seconde depuis le repère de l'instant zéro de la règle.

use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::Value;
use svarog_review::SystemFont;

use super::hand::{press, release};
use super::patience::{answered, rendered};
use super::session::Session;
use super::shared::{Shared, open, pages};
use super::shared_title::{button, retype, ruler_zero};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Un clip que l'agent relit : sa piste, par son nom, son début, sa durée
/// et sa vitesse, en `"num/den"`.
pub type Read = (String, String, String, String);

/// Une piste que l'agent relit : son nom, muette, verrouillée.
type Lane = (String, bool, bool);

/// Le serveur partagé du projet de test, ouvert par l'agent, et la fenêtre
/// jointe sur un écran large, qui le montre.
pub fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let mut shown = shared.wide_window(runtime, site.project())?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    Ok((shared, agent, shown))
}

/// Chaque piste que l'agent relit, dans l'ordre de la pile.
fn lanes(agent: &mut Session) -> Outcome<Vec<Lane>> {
    let (timeline, _) = pages(agent)?;
    let first = timeline.first().ok_or("aucune page")?;
    let tracks = first["tracks"].as_array().ok_or("pistes absentes")?;
    let lane = |track: &Value| {
        let name = track["name"].as_str()?.to_owned();
        Some((name, track["muted"].as_bool()?, track["locked"].as_bool()?))
    };
    let read: Option<Vec<Lane>> = tracks.iter().map(lane).collect();
    Ok(read.ok_or("piste illisible")?)
}

/// Chaque clip que l'agent relit, par piste puis par début.
pub fn clips(agent: &mut Session) -> Outcome<Vec<Read>> {
    let (timeline, _) = pages(agent)?;
    let first = timeline.first().ok_or("aucune page")?;
    let tracks = first["tracks"].as_array().ok_or("pistes absentes")?;
    let name = |id: &Value| {
        let track = tracks.iter().find(|track| track["track_id"] == *id)?;
        Some(track["name"].as_str()?.to_owned())
    };
    let mut read = Vec::new();
    for clip in timeline
        .iter()
        .flat_map(|page| page["clips"].as_array().into_iter().flatten())
    {
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let fields = (
            name(&clip["track_id"]),
            text(&clip["position"]),
            text(&clip["duration"]),
            text(&clip["speed"]),
        );
        match fields {
            (Some(lane), Some(at), Some(duration), Some(speed)) => {
                read.push((lane, at, duration, speed));
            }
            _ => return Err(format!("clip illisible : {clip}").into()),
        }
    }
    Ok(read)
}

/// Un clip attendu, écrit à la main.
pub fn clip(lane: &str, at: &str, duration: &str, speed: &str) -> Read {
    let owned = str::to_owned;
    (owned(lane), owned(at), owned(duration), owned(speed))
}

/// Un clic sur la piste `lane`, `x` pixels après le bord gauche du temps,
/// qui choisit le clip qui s'y trouve.
fn choose(shown: &mut Shown, lane: &str, x: f32) -> TestResult {
    let row = shown.harness.get_by_label(lane).rect();
    let at = egui::pos2(ruler_zero(shown)?.left() + x, row.center().y);
    press(shown, at, &[]);
    release(shown, at);
    answered(shown)
}

/// `modifiers`+Suppr, puis la réponse.
fn delete(shown: &mut Shown, modifiers: Modifiers) -> TestResult {
    shown.harness.key_press_modifiers(modifiers, Key::Delete);
    shown.harness.step();
    answered(shown)
}

/// Un clic sur la commande `label` de la piste `lane`, puis la réponse.
fn command(shown: &mut Shown, lane: &str, label: &str) -> TestResult {
    let row = |node: &egui_kittest::Node<'_>| Some(node.parent()?.accesskit_node().id());
    let lane = row(&shown.harness.get_by_label(lane));
    {
        let mut commands = shown.harness.query_all_by_label(label);
        let target = commands.find(|node| row(node) == lane).ok_or(label)?;
        target.click();
    }
    shown.harness.step();
    answered(shown)
}

/// LE CRITÈRE du retrait : plan2 choisi, Suppr, et l'agent relit plan3
/// avancé à 3 s ; plan1 choisi, Maj+Suppr, et plan3 reste à 3 s ; deux
/// « Annuler » rendent les trois plans.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write/request/setting.rs` :
/// les identifiants écrits sous `clip_id`, que le serveur refuse.
#[test]
fn delete_and_shift_delete_are_reread_by_the_agent_and_undone() -> TestResult {
    let site = Site::new("partage-retrait")?;
    if !montage::write(&site, "delete_and_shift_delete_are_reread_by_the_agent")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let before = clips(&mut agent)?;
    choose(&mut shown, "V1", 180.0)?;
    delete(&mut shown, Modifiers::NONE)?;
    let voice = clip("Voix", "1/1", "10/1", "1/1");
    let closed = [
        clip("V1", "0/1", "3/1", "1/1"),
        clip("V1", "3/1", "3/1", "1/1"),
        voice.clone(),
    ];
    assert_eq!(clips(&mut agent)?, closed);
    choose(&mut shown, "V1", 60.0)?;
    delete(&mut shown, Modifiers::SHIFT)?;
    assert_eq!(clips(&mut agent)?, [clip("V1", "3/1", "3/1", "1/1"), voice]);
    button(&mut shown, "Annuler")?;
    button(&mut shown, "Annuler")?;
    assert_eq!(clips(&mut agent)?, before);
    assert_eq!(shared.received(&["timeline_edit"]), [2]);
    rendered(&shared, &mut shown)
}

/// LE CRITÈRE de la vitesse : la voix choisie, sa vitesse tapée « 2 »
/// dans l'inspecteur, et l'agent la relit à `2/1`, de 1 s à 6 s.
#[test]
fn a_speed_typed_in_the_inspector_is_reread_by_the_agent() -> TestResult {
    let site = Site::new("partage-vitesse")?;
    if !montage::write(&site, "a_speed_typed_in_the_inspector")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    choose(&mut shown, "Voix", 200.0)?;
    retype(&mut shown, "Vitesse", "2")?;
    let read = clips(&mut agent)?;
    assert_eq!(read.last(), Some(&clip("Voix", "1/1", "5/1", "2/1")));
    rendered(&shared, &mut shown)
}

/// LE CRITÈRE des pistes : Voix se tait, V1 se verrouille, `+ Piste`
/// puis « Audio » ajoute « Audio 2 », puis « Audio 2 » se retire ; l'agent
/// relit chaque pas, et un « Annuler » la rend. La bande des pistes de
/// l'écran large n'en montre que trois : elle défile jusqu'à « Audio 2 »,
/// dont les commandes se cliquent alors.
#[test]
fn a_track_is_added_muted_locked_and_removed_as_the_agent_rereads() -> TestResult {
    let site = Site::new("partage-pistes")?;
    if !montage::write(&site, "a_track_is_added_muted_locked_and_removed")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let lane = |name: &str, muted, locked| (name.to_owned(), muted, locked);
    // Les commandes, comme toute écriture, attendent qu'aucun appel ne
    // soit en vol : l'image du moniteur que la fenêtre demande en
    // s'ouvrant, ou en ouvrant le menu.
    answered(&mut shown)?;
    command(&mut shown, "Voix", "Muette")?;
    command(&mut shown, "V1", "Verrouillée")?;
    shown.harness.get_by_label("+ Piste").click();
    shown.harness.step();
    answered(&mut shown)?;
    shown.harness.get_by_label("Audio").click();
    shown.harness.step();
    answered(&mut shown)?;
    let set = [
        lane("V1", false, true),
        lane("Voix", true, false),
        lane("Titres", false, false),
        lane("Audio 2", false, false),
    ];
    assert_eq!(lanes(&mut agent)?, set);
    command(&mut shown, "Audio 2", "Retirer la piste")?;
    assert_eq!(lanes(&mut agent)?, set[..3]);
    button(&mut shown, "Annuler")?;
    assert_eq!(lanes(&mut agent)?, set);
    rendered(&shared, &mut shown)
}
