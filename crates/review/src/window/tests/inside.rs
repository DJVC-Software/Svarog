//! Travailler dans un bloc ouvert (SV-551) : le moniteur et la lecture
//! demandent son contenu, l'inspecteur et le menu Montage y écrivent par
//! `batch {block}`, comme les gestes de la timeline (SV-526), et la tête
//! de lecture du projet revient au retour.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`), plan2 (média 1)
//! fait « Bloc 1 », dont le contenu est trois secondes de plan1 sur V1
//! (`nesting.rs`). L'écran est large : moniteur et inspecteur y sont.

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::fusing;
use super::mouse::edits;
use super::nesting::blocked;
use super::screen::{calls, ranked};
use super::selection::key;
use super::{Shown, TestResult};
use crate::client::tests::stub::Reply;

/// [`blocked`], l'historique ayant un pas à défaire.
fn undoable(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect" | "timeline_undo" | "timeline_redo") => {
            let rank = json!({ "history_position": 1, "next_undo": "batch" });
            ranked(method, params, &rank)
        }
        _ => blocked(method, params),
    }
}

/// La fenêtre large sur le projet au bloc, une fois le bloc montré.
fn project() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(undoable)?;
    shown.until(|shown| timeline_node(shown, "Bloc 1").is_some())?;
    Ok(shown)
}

/// La même, le bloc ouvert d'un double-clic.
fn opened() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = project()?;
    open(&mut shown)?;
    Ok(shown)
}

/// Deux clics sur le pavé du bloc, jusqu'à son fil d'Ariane.
fn open(shown: &mut Shown) -> TestResult {
    for _ in 0..2 {
        timeline_node(shown, "Bloc 1")
            .ok_or("« Bloc 1 » absent")?
            .click();
        shown.harness.step();
    }
    shown.until_shown("Projet")?;
    shown.harness.run_steps(3);
    Ok(())
}

/// Le nœud `label` de la timeline : le plus à droite de ceux qui le
/// nomment, la ligne de son média étant à gauche.
fn timeline_node<'s>(shown: &'s Shown, label: &'s str) -> Option<egui_kittest::Node<'s>> {
    let left = |node: &egui_kittest::Node<'_>| node.rect().left();
    let nodes = shown.harness.query_all_by_label(label);
    nodes.max_by(|a, b| left(a).total_cmp(&left(b)))
}

/// Un clic sur le clip `label` de la timeline.
fn choose_clip(shown: &mut Shown, label: &str) -> TestResult {
    timeline_node(shown, label)
        .ok_or_else(|| format!("« {label} » absent"))?
        .click();
    shown.harness.run_steps(2);
    Ok(())
}

/// Le seul lot écrit, qui doit viser le bloc 1 : ses opérations.
fn batched(shown: &Shown) -> Result<Vec<Value>, String> {
    let written = edits(shown);
    let [edit] = written.as_slice() else {
        return Err(format!("un seul timeline_edit attendu : {written:?}"));
    };
    if edit["op"] != "batch" || edit["block"] != "1" {
        return Err(format!("un lot du bloc 1 attendu : {edit}"));
    }
    Ok(edit["ops"].as_array().cloned().unwrap_or_default())
}

/// L'entrée `entry` du menu Montage de la barre, la tête de lecture
/// posée d'abord à `at` secondes ; puis la réponse de l'écriture qui
/// part peut-être. Le rail a aussi son « Montage » : le menu est le plus
/// haut.
fn montage_at(shown: &mut Shown, at: i64, entry: &str) -> TestResult {
    if let Some(window) = shown.harness.state_mut() {
        window.sight.playhead = Timecode::new(at, 1)?;
    }
    montage(shown, entry)
}

/// L'entrée `entry` du menu Montage de la barre, puis la réponse.
fn montage(shown: &mut Shown, entry: &str) -> TestResult {
    let menu = shown.harness.query_all_by_label("Montage");
    let top = menu.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    top.ok_or("aucun menu Montage")?.click();
    shown.harness.run_steps(2);
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
    shown.until_answered()
}

/// La tête de lecture de la fenêtre.
fn playhead(shown: &Shown) -> Option<Timecode> {
    Some(shown.harness.state().as_ref()?.sight.playhead)
}

/// LE CRITÈRE : bloc ouvert, le moniteur demande l'image du contenu du
/// bloc (`preview {block}`) ; le bouton de lecture en demande la lecture.
///
/// La mutation qu'elle tue, dans `window/frame.rs` : le bloc ouvert
/// jamais dit au modèle, l'image et la lecture restées celles du projet.
#[test]
fn the_monitor_and_the_play_ask_for_the_content_of_the_open_block() -> TestResult {
    let mut shown = opened()?;
    let inside = |call: &Value| call["op"] == "frame" && call["block"] == "1";
    shown.until(|shown| calls(shown, "preview").iter().any(inside))?;
    shown
        .harness
        .get_by_label(super::super::monitor::PLAY)
        .click();
    shown.until(|shown| {
        let asked = calls(shown, "preview");
        asked.iter().any(|call| call["op"] == "play")
    })?;
    let plays = calls(&shown, "preview");
    let play = plays.iter().find(|call| call["op"] == "play");
    let play = play.ok_or_else(|| format!("aucune lecture : {plays:?}"))?;
    assert_eq!(play["block"], "1", "{play}");
    assert!(play.get("subtitle_language").is_none(), "{play}");
    Ok(())
}

/// LE CRITÈRE : l'inspecteur règle le clip choisi dans le bloc : le mode
/// de fusion part en un lot du bloc, et Ctrl+Z le défait d'un
/// `timeline_undo`, l'historique étant celui du projet.
///
/// La mutation qu'elle tue, dans `window/panes.rs` : l'inspecteur qui
/// lit la scène du projet, où le clip du bloc n'existe pas, et n'écrit
/// rien ; ou son écriture partie sur la timeline du projet.
#[test]
fn the_inspector_tunes_the_clip_chosen_in_the_open_block() -> TestResult {
    let mut shown = opened()?;
    choose_clip(&mut shown, "plan1.mp4")?;
    fusing::choose(&mut shown, "Lumière douce")?;
    shown.until_answered()?;
    let ops = batched(&shown)?;
    let [op] = ops.as_slice() else {
        return Err(format!("une opération attendue : {ops:?}").into());
    };
    assert_eq!(op["op"], "set_clip", "{op}");
    assert_eq!(op["transform"]["blend"], "soft_light", "{op}");
    key(&mut shown, Modifiers::COMMAND, Key::Z)?;
    assert_eq!(calls(&shown, "timeline_undo").len(), 1);
    Ok(())
}

/// LE CRITÈRE : « Couper à la tête de lecture » du menu Montage coupe le
/// clip du bloc, à la tête de lecture du bloc, en un lot du bloc.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : la commande qui
/// lit la scène du projet et coupe à sa place.
#[test]
fn the_montage_menu_splits_in_the_open_block() -> TestResult {
    let mut shown = opened()?;
    choose_clip(&mut shown, "plan1.mp4")?;
    if let Some(window) = shown.harness.state_mut() {
        window.sight.playhead = Timecode::new(1, 1)?;
    }
    montage(&mut shown, "Couper à la tête de lecture S")?;
    let ops = batched(&shown)?;
    let [op] = ops.as_slice() else {
        return Err(format!("une opération attendue : {ops:?}").into());
    };
    assert_eq!(op["op"], "split", "{op}");
    assert_eq!(op["at"], json!("1/1"), "{op}");
    Ok(())
}

/// LE CRITÈRE : l'entrée et la sortie posées par le menu dans le bloc,
/// « Extraire entre les points » retire cet intervalle du contenu du
/// bloc, en un lot du bloc.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : les points lus
/// sur la scène du projet, l'extraction partie sur sa timeline.
#[test]
fn the_points_of_the_montage_menu_extract_from_the_open_block() -> TestResult {
    let mut shown = opened()?;
    montage_at(&mut shown, 1, "Poser l'entrée I")?;
    montage_at(&mut shown, 2, "Poser la sortie O")?;
    montage(&mut shown, "Extraire entre les points '")?;
    let ops = batched(&shown)?;
    let [op] = ops.as_slice() else {
        return Err(format!("une opération attendue : {ops:?}").into());
    };
    assert_eq!(op["op"], "extract", "{op}");
    assert_eq!(op["range"]["start"], json!("1/1"), "{op}");
    Ok(())
}

/// LE CRITÈRE : le bloc a son temps à lui : ouvert, la tête part de zéro ;
/// au retour, celle du projet revient où elle était.
///
/// La mutation qu'elle tue, dans `window/inside.rs` : la tête du projet
/// lue dans le bloc, ou perdue au retour.
#[test]
fn the_playhead_of_the_project_comes_back_from_the_block() -> TestResult {
    let mut shown = project()?;
    if let Some(window) = shown.harness.state_mut() {
        window.sight.playhead = Timecode::new(2, 1)?;
    }
    shown.harness.step();
    let project = playhead(&shown);
    assert_eq!(project, Some(Timecode::new(2, 1)?));
    open(&mut shown)?;
    assert_eq!(playhead(&shown), Some(Timecode::ZERO));
    shown.harness.get_by_label("Projet").click();
    shown.harness.run_steps(3);
    assert_eq!(playhead(&shown), project);
    Ok(())
}
