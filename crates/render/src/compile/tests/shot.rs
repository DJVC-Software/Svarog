//! Les pistes que le mélange d'un rendu garde (SV-484) : taire une
//! piste la retire du seul mélange, et ce qui baisse sous elle baisse
//! encore.

use svarog_timeline::{Duck, Level};

use super::audio::{options, voiced_index, with_voice};
use super::*;

/// La voix de [`with_voice`] et l'image, sous laquelle l'image baisse,
/// compilées sous `mixing`, qui reçoit les pistes vidéo et voix.
fn compiled(
    mixing: impl Fn([svarog_timeline::TrackId; 2]) -> Vec<svarog_timeline::TrackId>,
    only: bool,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let (mut timeline, voice) = with_voice()?;
    let ids: Vec<_> = timeline
        .tracks()
        .iter()
        .map(svarog_timeline::Track::id)
        .collect();
    let (picture, speech) = (ids[0], ids[ids.len() - 1]);
    let under = Duck {
        under: speech,
        depth: Level::new(12)?,
    };
    timeline.track_mut(picture).ok_or("piste absente")?.duck = Some(under);
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let chosen = mixing([picture, speech]);
    let mixing = match (only, chosen.first()) {
        (true, Some(kept)) => Mixing::Only(*kept),
        _ => Mixing::Without(&chosen),
    };
    let shot = Shot {
        range: None,
        burn_in: None,
        mixing,
        audition: false,
        clear: false,
    };
    let graph = compile_shot(&timeline, files.assets(), shot)?;
    graph.validate()?;
    Ok(graph)
}

/// Tue : la voix tue qui reste au mélange, ou qui emporte l'image, ou
/// dont le silence fait remonter ce qui baissait sous elle.
#[test]
fn a_silenced_track_leaves_the_mix_but_keeps_its_ducking() -> TestResult {
    let graph = compiled(|[_, speech]| vec![speech], false)?;
    assert_eq!(options(&graph, "amix", "inputs"), ["1"]);
    assert!(options(&graph, "scale", "w").len() >= 2, "l'image reste");
    let envelope = options(&graph, "volume", "eval");
    assert_eq!(envelope, ["frame"], "l'image baisse encore sous la voix");
    Ok(())
}

#[test]
fn a_stem_keeps_one_track_and_its_ducking() -> TestResult {
    let graph = compiled(|[picture, _]| vec![picture], true)?;
    assert_eq!(options(&graph, "amix", "inputs"), ["1"]);
    assert_eq!(options(&graph, "volume", "eval"), ["frame"]);
    Ok(())
}

/// Tue : un mélange vide qui écrirait un `amix` sans entrée.
#[test]
fn silencing_every_track_leaves_silence() -> TestResult {
    let graph = compiled(|tracks| tracks.to_vec(), false)?;
    assert!(options(&graph, "amix", "inputs").is_empty());
    Ok(())
}
