//! Le bloc de vignettes d'un panneau (SV-536, ADR 0024), mené au clic et
//! au clavier : chaque vignette appelle l'outil de l'extension avec ses
//! arguments ; l'instant qu'elle montre suit la tête de lecture.

use std::error::Error as StdError;
use std::time::{Duration, Instant};

use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use svarog_timeline::{Ratio, TimeRange, Timecode};
use tokio::runtime::Runtime;

use super::super::frames::glanced;
use super::super::{Lab, page};
use super::blank;
use crate::client::tests::stub::{Answers, Reply};
use crate::domain::{Block, ItemId};
use crate::extension::tests::drawing::PANEL;
use crate::extension::tests::memory::{Launches, Mounted, PATIENCE};
use crate::extension::{BOUNDS, Here, RENDER, Status};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'extension : trois angles, le premier à l'antenne ; le troisième
/// appelle un outil qu'elle ne publie pas.
fn angles(method: &str, params: &Value, _seen: &[(String, Value)]) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [
            { "name": RENDER, "inputSchema": { "type": "object" } },
            { "name": "cut", "inputSchema": { "type": "object" } },
        ]})),
        ("tools/call", Some("panel_render")) => {
            let blocks = json!({ "blocks": [
                { "type": "text", "text": "Trois angles", "style": "title" },
                { "type": "frames", "frames": [
                    { "clip_id": "1", "label": "Angle 1", "tool": "cut",
                      "arguments": { "angle": 1 }, "key": "1", "chosen": true },
                    { "clip_id": "2", "label": "Angle 2", "tool": "cut",
                      "arguments": { "angle": 2 }, "key": "2" },
                    { "clip_id": "3", "label": "Angle 3", "tool": "nowhere", "key": "3" },
                ]},
            ]});
            Reply::Result(json!({ "structuredContent": blocks, "content": [] }))
        }
        ("tools/call", Some("cut")) => Reply::Result(json!({
            "content": [{ "type": "text", "text": "coupé" }],
        })),
        _ => Reply::Error,
    }
}

fn shown() -> Result<(Harness<'static, Lab>, Launches, Runtime), Box<dyn StdError>> {
    let mounted = Mounted::with(Answers::Seeing(angles), BOUNDS, (PANEL, "plans"))?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches,
        runtime,
    } = mounted;
    let harness = Harness::new_ui_state(
        |ui, lab: &mut Lab| blank(|looking| page::tab(ui, lab, 0, (&Here::default(), looking))),
        Lab::new(bench),
    );
    Ok((harness, launches, runtime))
}

/// Dessine jusqu'à ce que `label` paraisse.
fn until(harness: &mut Harness<'_, Lab>, label: &str) -> TestResult {
    let deadline = Instant::now() + PATIENCE;
    while harness.query_by_label_contains(label).is_none() {
        if Instant::now() > deadline {
            return Err(format!("« {label} » attendu en vain").into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    Ok(())
}

/// Les arguments de chaque appel de `cut`, dans l'ordre, l'objet `svarog`
/// retiré.
fn cuts(launches: &Launches) -> Vec<Value> {
    launches
        .asked(0)
        .into_iter()
        .filter(|(method, params)| method == "tools/call" && params["name"] == "cut")
        .map(|(_, params)| {
            let mut arguments = params["arguments"].clone();
            if let Some(object) = arguments.as_object_mut() {
                object.remove("svarog");
            }
            arguments
        })
        .collect()
}

/// Dessine jusqu'à ce que `count` coupes soient parties.
fn until_cut(harness: &mut Harness<'_, Lab>, launches: &Launches, count: usize) -> TestResult {
    let deadline = Instant::now() + PATIENCE;
    while cuts(launches).len() < count {
        if Instant::now() > deadline {
            return Err(format!("{count} coupe(s) attendue(s) en vain").into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    Ok(())
}

/// LE CRITÈRE : un clic sur une vignette appelle son outil avec ses
/// arguments ; la vignette marquée le dit en toutes lettres.
///
/// Les mutations qu'il tue : une vignette qui n'appelle rien, ou avec les
/// arguments d'une autre ; l'angle à l'antenne dit par la seule couleur.
#[test]
fn a_click_on_a_frame_calls_its_tool_with_its_arguments() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    until(&mut harness, "Trois angles")?;
    assert!(
        harness
            .query_by_label("1 · Angle 1 · à l'antenne")
            .is_some()
    );
    harness.get_by_label("2 · Angle 2").click();
    until_cut(&mut harness, &launches, 1)?;
    assert_eq!(cuts(&launches), [json!({ "angle": 2 })]);
    Ok(())
}

/// LE CRITÈRE : la touche d'une vignette l'appelle, sans modificateur ;
/// celle d'un outil que l'extension ne publie pas n'appelle rien, et sa
/// vignette est grisée.
///
/// Les mutations qu'il tue : des touches décalées d'un rang ; une touche
/// qui passe outre la liste des outils.
#[test]
fn the_key_of_a_frame_calls_its_tool_and_an_unknown_tool_is_greyed() -> TestResult {
    let (mut harness, launches, _runtime) = shown()?;
    until(&mut harness, "Trois angles")?;
    assert!(
        harness
            .get_by_label("3 · Angle 3")
            .accesskit_node()
            .is_disabled()
    );
    harness.key_press(Key::Num3);
    harness.run_steps(4);
    harness.key_press(Key::Num1);
    until_cut(&mut harness, &launches, 1)?;
    assert_eq!(cuts(&launches), [json!({ "angle": 1 })]);
    Ok(())
}

fn seconds(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Un clip posé de 10 s à 20 s, qui lit sa source depuis 5 s à `speed`.
fn clip(speed: Ratio) -> Result<Block, Box<dyn StdError>> {
    let ten = seconds(10, 1)?;
    Ok(Block {
        id: ItemId("1".to_owned()),
        span: TimeRange::new(ten, ten)?,
        label: "angle.mp4".to_owned(),
        link: None,
        source: Some(TimeRange::new(
            seconds(5, 1)?,
            ten.checked_mul_ratio(speed)?,
        )?),
        speed: Some(speed),
        sound: None,
        media: Some("4".to_owned()),
        transform: None,
        color: None,
        title: None,
        motion: None,
        video_effects: None,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
        enabled: true,
    })
}

/// LE CRITÈRE : la vignette montre l'instant de la source sous la tête de
/// lecture, vitesse comprise, à la demi-seconde d'en dessous ; rien hors
/// du clip.
///
/// Les mutations qu'il tue : la position du clip oubliée ; la vitesse
/// oubliée ; un arrondi au-dessus ; une image montrée hors du plan.
#[test]
fn a_frame_shows_the_source_under_the_playhead_to_the_half_second() -> TestResult {
    let once = clip(Ratio::new(1, 1)?)?;
    // 5 + (12,7 − 10) = 7,7 s, soit 7,5.
    assert_eq!(glanced(&once, seconds(127, 10)?), Some(seconds(15, 2)?));
    let twice = clip(Ratio::new(2, 1)?)?;
    // 5 + 2,7 × 2 = 10,4 s, soit 10.
    assert_eq!(glanced(&twice, seconds(127, 10)?), Some(seconds(10, 1)?));
    assert_eq!(glanced(&once, seconds(20, 1)?), None);
    assert_eq!(glanced(&once, seconds(9, 1)?), None);
    Ok(())
}
