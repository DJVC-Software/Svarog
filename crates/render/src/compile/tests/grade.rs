//! La couleur corrigée d'un clip au graphe (SV-397) : `eq` et
//! `colortemperature` sur sa seule branche, avant le `pad`.

use svarog_timeline::{ColorGrade, Level};

use super::audio::options;
use super::*;

/// `simple_cut` dont le premier clip porte `color`, compilé.
fn compiled(color: ColorGrade) -> Result<FilterGraph, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    first.color = color;
    timeline.add_clip(track, first.clone())?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Tue : un nœud posé pour un clip neutre.
#[test]
fn a_neutral_clip_adds_no_colour_node() -> TestResult {
    let graph = compiled(ColorGrade::NEUTRAL)?;
    assert!(options(&graph, "eq", "gamma").is_empty());
    assert!(options(&graph, "colortemperature", "temperature").is_empty());
    Ok(())
}

/// Tue : une valeur écrite en centièmes entiers, la température oubliée,
/// ou la correction posée après le `pad`, sur les bandes noires.
#[test]
fn a_graded_clip_writes_its_ratios_and_temperature_before_its_pad() -> TestResult {
    let graph = compiled(ColorGrade {
        brightness: Level::new(-5)?,
        saturation: Level::new(250)?,
        temperature: Level::new(4200)?,
        ..ColorGrade::NEUTRAL
    })?;
    assert_eq!(options(&graph, "eq", "brightness"), ["-0.05"]);
    assert_eq!(options(&graph, "eq", "contrast"), ["1.00"]);
    assert_eq!(options(&graph, "eq", "saturation"), ["2.50"]);
    assert_eq!(options(&graph, "colortemperature", "temperature"), ["4200"]);
    let names: Vec<&str> = graph.nodes.iter().map(|node| node.name.as_str()).collect();
    let rank = |name| names.iter().position(|n| *n == name);
    assert!(rank("colortemperature") < rank("pad"), "{names:?}");
    Ok(())
}
