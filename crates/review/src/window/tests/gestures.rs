//! Les gestes à la souris sur la fenêtre attachée au bouchon : ce que
//! chacun envoie, et ce qui n'envoie rien (SV-242).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs`. Un pixel y
//! vaut 1/40 s et une trame 1/24 s : 12 pixels depuis 6 s font 63/10 s,
//! 151,2 trames, posées sur 151/24.

#![expect(clippy::float_cmp, reason = "chaque abscisse attendue est exacte")]

use egui::accesskit::Toggled;
use egui::{Event, Key, Modifiers, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{accepts, asked, edits, on, press, quiet, rect, release, span};
use super::{Mode, Shown, TestResult};
use crate::client::tests::bench::like_main;
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// Le `move` de plan3 en 151/24 sur V1, tel que le serveur le lit.
fn move_plan3() -> Value {
    json!({ "op": "move", "clip_id": "8", "track_id": "4", "at": "151/24" })
}

/// Le critère : un glissé de 12 pixels à 40 pixels par seconde émet un
/// seul `move`, au `at` aimanté.
///
/// Les mutations qu'elle tue : l'écart compté depuis l'image d'avant et
/// non depuis l'appui, nul au relâchement immobile, qui n'émet rien
/// (`window/grip.rs`) ; l'instant brut émis au lieu de l'aimanté, 63/10
/// (`domain/grip/reach.rs`) ; l'écriture envoyée deux fois (`window.rs`),
/// que l'épreuve voit en attendant que le bouchon se taise.
#[test]
fn a_twelve_pixel_drag_sends_one_move_at_the_snapped_instant() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(edits(&shown), [move_plan3()]);
    Ok(())
}

/// Le critère : deux cents images de glissé n'écrivent rien, et le
/// relâchement écrit une fois.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : l'opération proposée à
/// chaque image où le geste en propose une, et non au relâchement, qui en
/// envoie une pendant le glissé.
#[test]
fn two_hundred_frames_of_drag_write_nothing_until_the_release() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    let path: Vec<f32> = (0..200_u16)
        .map(|nth| f32::from(nth) * 12.0 / 199.0)
        .collect();
    press(&mut shown, from, &path);
    assert!(quiet(&shown), "une réponse pendant le glissé");
    assert_eq!(asked(&shown) - before, 0);
    assert_eq!(span(&shown, "plan3.mp4")?.0.round(), 252.0);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(edits(&shown), [move_plan3()]);
    Ok(())
}

/// Le critère : un glissé abandonné par Échap n'émet aucun appel. Le
/// geste est bien parti : l'aperçu montrait plan3 une seconde plus loin.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : Échap jamais lu, et le
/// relâchement qui envoie le `move`.
#[test]
fn escape_abandons_a_drag_without_a_call() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    shown.harness.key_press(Key::Escape);
    shown.harness.step();
    release(&mut shown, from + vec2(40.0, 0.0));
    assert!(quiet(&shown), "une réponse après Échap");
    assert_eq!(asked(&shown) - before, 0);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// Le critère : un glissé commencé sur une piste verrouillée n'émet aucun
/// appel, et rien ne bouge à l'écran.
///
/// La mutation qu'elle tue, dans `domain/edit/party.rs` : le verrou de la
/// piste jamais lu, et le `move` qui part se faire refuser.
#[test]
fn a_drag_on_a_locked_track_sends_nothing() -> TestResult {
    fn locked(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| page["tracks"][0]["locked"] = json!(true)),
            _ => accepts(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, locked)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    release(&mut shown, from + vec2(40.0, 0.0));
    assert!(quiet(&shown), "une réponse après le relâchement");
    assert_eq!(asked(&shown) - before, 0);
    Ok(())
}

/// Plan3 lié à la voix : pendant le glissé, la voix bouge du même écart,
/// 7/24 s, et reste sur sa piste.
///
/// Les mutations qu'elle tue, dans `window/preview.rs` : les membres de
/// l'aperçu jamais dessinés, la voix restée en 1 s ; chaque clip de
/// l'aperçu posé sur la piste de la pièce, la voix dessinée sous V1.
#[test]
fn a_linked_member_moves_on_its_own_lane_during_the_drag() -> TestResult {
    fn linked(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => served(|page| {
                page["clips"][2]["link_group_id"] = json!("17");
                page["clips"][3]["link_group_id"] = json!("17");
            }),
            _ => accepts(method, params),
        }
    }
    let mut shown = Shown::new(Mode::Serve, linked)?;
    shown.until_shown("voix.wav")?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    let (voice, _) = span(&shown, "voix.wav")?;
    assert!((voice - 51.667).abs() < 0.01, "{voice}");
    let lane = |label: &str| {
        let node = shown.harness.query_by_label(label)?;
        Some(node.parent()?.accesskit_node().id())
    };
    assert_eq!(lane("voix.wav"), lane("Voix"));
    assert_ne!(lane("voix.wav"), lane("V1"));
    Ok(())
}

/// Plan3 tiré de 12 pixels puis descendu sur la rangée de la voix : le
/// `move` vise la piste 5, et l'aperçu y dessine plan3. La nature de la
/// piste est au jugement du serveur ; la fenêtre ne l'anticipe pas.
///
/// Les mutations qu'elle tue, dans `window/lanes.rs` : la piste sous le
/// pointeur jamais lue, le `move` resté sur la piste 4 ; les rangées lues
/// une plus bas qu'elles ne sont dessinées, qui vise V1.
#[test]
fn a_drag_onto_another_lane_moves_the_clip_to_its_track() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let from = on(&shown, "V1", 300.0)?;
    let below = on(&shown, "Voix", 312.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    shown.harness.hover_at(below);
    shown.harness.step();
    let lane = |label: &str| {
        let node = shown.harness.query_by_label(label)?;
        Some(node.parent()?.accesskit_node().id())
    };
    assert_eq!(lane("plan3.mp4"), lane("Voix"));
    release(&mut shown, below);
    shown.until_answered()?;
    let moved = json!({ "op": "move", "clip_id": "8", "track_id": "5", "at": "151/24" });
    assert_eq!(edits(&shown), [moved]);
    Ok(())
}

/// Alt tenu, un appui sur le bord d'entrée de plan2, la coupe de 3 s : un
/// glissé de 12 pixels pose un fondu de deux fois 7/24 s.
///
/// Les mutations qu'elle tue, dans `window/grip.rs` : Alt jamais lu, qui
/// rogne plan2 ; le bord d'entrée pris pour la coupe de sortie, qui pose
/// le fondu en 6 s.
#[test]
fn alt_on_a_cut_sends_a_cross_fade_of_whole_frames() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let from = on(&shown, "V1", 121.0)?;
    shown.harness.event(Event::ModifiersChanged(Modifiers::ALT));
    press(&mut shown, from, &[6.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown
        .harness
        .event(Event::ModifiersChanged(Modifiers::NONE));
    shown.until_answered()?;
    let fade = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                       "kind": "cross_fade", "duration": "7/12" });
    assert_eq!(edits(&shown), [fade]);
    Ok(())
}

/// Un appui à cinq pixels du bord d'entrée de plan3, du côté de plan3 et
/// hors de la zone de roll de sa coupe avec plan2 (SV-482), puis à un
/// pixel du bord de sortie :
/// chaque glissé rogne ce bord, en mode `plain`, de 7/24 s, et dit ce que
/// la scène a lu de plan3, en [6, 9) et lu depuis 1/2 s, sans membre.
///
/// Les mutations qu'elle tue, dans `window/grip.rs` : un bord jamais
/// reconnu, qui déplace plan3 ; les deux bords confondus. Dans
/// `domain/grip/reach.rs`, `seen` jamais porté par le rognage.
#[test]
fn a_drag_on_either_edge_sends_a_plain_trim() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    release(&mut shown, entry + vec2(12.0, 0.0));
    shown.until_answered()?;
    let exit = on(&shown, "V1", 359.0)?;
    press(&mut shown, exit, &[-6.0, -12.0]);
    release(&mut shown, exit + vec2(-12.0, 0.0));
    shown.until_answered()?;
    let seen = json!({
        "position": "6/1", "duration": "3/1",
        "source": { "start": "1/2", "duration": "3/1" }, "links": [],
    });
    let trim = |edge: &str, delta: &str| {
        json!({ "op": "trim", "clip_id": "8", "edge": edge,
                "delta": delta, "mode": "plain", "seen": seen })
    };
    assert_eq!(edits(&shown), [trim("in", "7/24"), trim("out", "-7/24")]);
    Ok(())
}

/// Un clic choisit plan3, un clic dans la règle à 300 pixels pose la tête
/// de lecture en 7,5 s, la trame 180, et COMMAND+B coupe plan3 là ; ni le
/// clic ni la règle n'émettent rien.
///
/// Les mutations qu'elle tue : le clic jamais retenu, et rien ne se coupe
/// (`window/grip.rs`) ; la règle qui ne pose pas la tête de lecture, et la
/// coupe refusée en zéro (`window/timeline.rs`).
#[test]
fn a_click_chooses_a_clip_and_command_b_cuts_it_at_the_playhead() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let middle = on(&shown, "V1", 300.0)?;
    press(&mut shown, middle, &[]);
    release(&mut shown, middle);
    let toggled = |label: &str| {
        let node = shown.harness.query_by_label(label)?;
        node.accesskit_node().toggled()
    };
    assert_eq!(toggled("plan3.mp4"), Some(Toggled::True));
    assert_eq!(toggled("plan1.mp4"), Some(Toggled::False));
    let ruler = rect(&shown, "00:00:00.000")?.center().y;
    let tick = pos2(middle.x, ruler);
    press(&mut shown, tick, &[]);
    release(&mut shown, tick);
    assert!(quiet(&shown), "une réponse au clic");
    assert_eq!(asked(&shown) - before, 0);
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::B);
    shown.harness.step();
    shown.until_answered()?;
    let cut = json!({ "op": "split", "track_id": "4", "at": "15/2" });
    assert_eq!(edits(&shown), [cut]);
    Ok(())
}

/// Le relâchement d'un glissé vide ne propose rien : un appui tenu puis
/// lâché sur place n'écrit pas.
///
/// La mutation qu'elle tue : le seul relâchement pris pour un geste, sans
/// regarder l'écart (`domain/grip/reach.rs`).
#[test]
fn a_drag_back_to_its_start_sends_nothing() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    let before = asked(&shown);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[20.0, 0.0]);
    release(&mut shown, from);
    assert!(quiet(&shown), "une réponse après le relâchement");
    assert_eq!(asked(&shown) - before, 0);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}
