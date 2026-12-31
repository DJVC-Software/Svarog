//! Les mouvements de caméra d'un clip au graphe (SV-431) : rien pour ce
//! qui ne tombe pas sur la branche, un terme par événement qui y tombe.

use svarog_timeline::{Level, Motion, Pulse, Punch};

use super::audio::options;
use super::*;

/// `simple_cut` dont le premier clip, en `[0, 2)`, porte `motion`,
/// compilé.
fn compiled(motion: Motion) -> Result<FilterGraph, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    first.motion = motion;
    timeline.add_clip(track, first.clone())?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(num, den)?)
}

/// Tue : une caméra posée sur un clip que son mouvement ne touche pas,
/// qui changerait le graphe sans rien changer à l'image.
#[test]
fn a_motion_off_the_clip_leaves_its_graph_as_a_still_clip() -> TestResult {
    let late = Motion {
        punch: vec![Punch {
            at: at(3, 1)?,
            strength: Level::new(14)?,
        }],
        ..Motion::STILL
    };
    let still = compiled(Motion::STILL)?.to_string();
    assert_eq!(compiled(late)?.to_string(), still);
    Ok(())
}

/// Tue : un instant de la pulsation hors du clip écrit quand même, ou
/// une rotation posée sans tremblement.
#[test]
fn a_pulse_writes_one_bump_per_instant_on_the_clip_and_no_rotation() -> TestResult {
    let pulse = Pulse {
        strength: Level::new(4)?,
        at: vec![at(0, 1)?, at(1, 1)?, at(4, 1)?],
    };
    let graph = compiled(Motion {
        pulse: Some(pulse),
        ..Motion::STILL
    })?;
    let widths = options(&graph, "scale", "w");
    let zoomed: Vec<&&str> = widths.iter().filter(|w| w.contains("exp(")).collect();
    assert_eq!(zoomed.len(), 1, "{widths:?}");
    assert_eq!(zoomed[0].matches("exp(").count(), 2, "{}", zoomed[0]);
    assert!(options(&graph, "rotate", "a").is_empty());
    Ok(())
}
