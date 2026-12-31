//! Une seconde de molette sur mille clips, et un cran de zoom sur le projet
//! de test : la vue défile et zoome, et le serveur n'en sait rien.
//!
//! Le bouchon sert une timeline de la forme de `fixtures::large(1_000)` :
//! mille clips d'une seconde bout à bout sur V1, le clip n posé à n s et
//! fait du média n, par pages de cent, avec un catalogue vide, comme celui
//! de la fixture. Chaque clip se nomme donc de son média.

#![expect(clippy::float_cmp, reason = "l'abscisse attendue est exacte")]

use std::time::Duration;

use egui::accesskit::Role;
use egui::{Event, Modifiers, MouseWheelUnit, TouchPhase, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::{Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::{Mode, Reply};

/// Les pages de cent clips que le bouchon sert.
const PAGES: usize = 10;

/// `timeline_inspect` par pages de cent, et le catalogue vide ; le reste
/// comme sur `main`.
fn large(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") => match params["arguments"]["cursor"].as_str().map(str::parse) {
            None => outcome(&page(0), false),
            Some(Ok(nth)) if nth < PAGES => outcome(&page(nth), false),
            Some(_) => Reply::Error,
        },
        Some("media_list") => outcome(&json!({ "media": [], "next_cursor": null }), false),
        _ => like_main(method, params),
    }
}

/// La page `nth`, dans la forme du fil ; son curseur est le rang de la
/// suivante.
fn page(nth: usize) -> Value {
    let clips: Vec<Value> = (nth * 100..(nth + 1) * 100)
        .map(|n| {
            json!({ "id": (n + 1).to_string(), "track_id": "0", "media_id": n.to_string(),
                    "position": format!("{n}/1"), "duration": "1/1",
                    "source": { "start": "0/1", "duration": "1/1" }, "speed": "1/1" })
        })
        .collect();
    json!({
        "duration": "1000/1", "frame_rate": "25/1", "resolution": { "width": 1920, "height": 1080 },
        "tracks": [{ "track_id": "0", "kind": "video", "name": "V1", "muted": false, "locked": false }],
        "clips": clips, "layers": [], "transitions": [], "markers": [],
        "next_cursor": (nth + 1 < PAGES).then(|| (nth + 1).to_string()),
    })
}

/// Les `timeline_inspect` que le bouchon a reçus.
fn inspections(shown: &Shown) -> usize {
    let record = shown.stub.record();
    let inspect = |(_, params): &&(String, Value)| params["name"] == "timeline_inspect";
    record.requests.iter().filter(inspect).count()
}

/// Les clips de V1 que la vue montre, de gauche à droite.
fn clips(shown: &Shown) -> Result<Vec<String>, String> {
    let name = shown.harness.query_by_label("V1").ok_or("V1 absent")?;
    let lane = name.parent().ok_or("V1 sans piste")?;
    let labels = lane.query_all_by_role(Role::Label);
    Ok(labels
        .filter_map(|clip| clip.value())
        .filter(|label| label != "V1")
        .collect())
}

/// La borne : zéro appel pendant la seconde, quel qu'il soit. La scène est
/// lue entière à l'attache, en dix pages ; défiler n'en relit aucune.
///
/// Soixante-quatre images de 1/64 s, 6,25 points de molette chacune : la
/// vue avance de 400 pixels, dix secondes à 40 pixels par seconde, et son
/// bord gauche tombe sur le clip que le bouchon pose à 10 s, le média 10.
///
/// Les mutations qu'elle tue : une lecture relancée quand la vue bouge
/// (`window.rs`) ; la molette jamais lue, ou lue à l'envers, qui laisse le
/// clip 0 au bord (`window/input.rs`) ; chaque image arrondie sans garder
/// sa fraction, qui avance de 384 pixels ; l'attache qui lit une page de
/// trop, ou de moins.
#[test]
fn a_second_of_wheel_over_a_thousand_clips_asks_the_server_nothing() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, large)?;
    shown.until_shown("V1")?;
    assert_eq!(inspections(&shown), 10);
    assert_eq!(clips(&shown)?.first().map(String::as_str), Some("0"));
    let zero = shown.harness.query_by_label("00:00:00.000");
    let origin = zero.ok_or("repère 0 absent")?.rect().left();
    let asked = shown.stub.record().requests.len();
    while shown.rings.try_recv().is_ok() {}
    let row = shown
        .harness
        .query_by_label("V1")
        .ok_or("V1 absent")?
        .rect();
    shown.harness.hover_at(pos2(origin + 200.0, row.center().y));
    shown.harness.step();
    for _ in 0..64 {
        shown.harness.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -6.25),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        shown.harness.step();
    }
    // Un appel parti pendant la seconde aurait sa réponse dans les 20 ms
    // que le bouchon la retient : l'épreuve en attend dix fois plus.
    let answered = shown.rings.recv_timeout(Duration::from_millis(200));
    assert!(answered.is_err(), "une réponse sans appel de la fenêtre");
    assert_eq!(shown.stub.record().requests.len() - asked, 0);
    assert_eq!(clips(&shown)?.first().map(String::as_str), Some("10"));
    let edge = shown.harness.query_by_label("10").ok_or("clip 10 absent")?;
    assert_eq!(edge.rect().left(), origin);
    Ok(())
}

/// Un cran de molette sous Ctrl, le pointeur sur la coupe de 3 s du projet
/// de test : la vue zoome d'un cran autour de lui, et le serveur n'en sait
/// rien. Le zoom n'est éprouvé ailleurs que sur `timeline::show`, sans
/// serveur derrière.
///
/// La borne : zéro appel. La mutation qu'elle tue, dans `window.rs` : une
/// lecture relancée quand le cran change, que le défilement de l'épreuve
/// d'avant ne voit pas, son cran ne bougeant jamais.
#[test]
fn a_notch_of_zoom_over_the_window_asks_the_server_nothing() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, like_main)?;
    shown.until_shown("voix.wav")?;
    let zero = shown.harness.query_by_label("00:00:00.000");
    let origin = zero.ok_or("repère 0 absent")?.rect().left();
    let row = shown
        .harness
        .query_by_label("V1")
        .ok_or("V1 absent")?
        .rect();
    let asked = shown.stub.record().requests.len();
    while shown.rings.try_recv().is_ok() {}
    shown.harness.hover_at(pos2(origin + 120.0, row.center().y));
    shown.harness.step();
    shown.harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 1.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::CTRL,
    });
    shown.harness.run_steps(4);
    let answered = shown.rings.recv_timeout(Duration::from_millis(200));
    assert!(answered.is_err(), "une réponse sans appel de la fenêtre");
    assert_eq!(shown.stub.record().requests.len() - asked, 0);
    let plan2 = shown
        .harness
        .query_by_label("plan2.mp4")
        .ok_or("plan2 absent")?
        .rect();
    assert_eq!(
        (plan2.left() - origin, plan2.right() - origin),
        (120.0, 360.0)
    );
    Ok(())
}
