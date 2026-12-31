//! Les pistes vidéo superposées au graphe (SV-401) : la piste du dessus
//! posée sur celle du dessous par un `overlay`, sur un fond transparent,
//! et rien de changé quand elle ne montre rien.

use svarog_timeline::{TimeRange, TrackKind};

use super::audio::options;
use super::*;

/// `simple_cut` et une piste « V2 » au-dessus, dont `upper` dit s'il y
/// a un clip — une seconde du média du second clip, posée à 1 s.
fn stacked(upper: bool) -> Result<(Timeline, MediaIndex), Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref first, ref second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let media = index(&[(first.media, "a.mp4", 2), (second.media, "b.mp4", 2)])?;
    let track = timeline.add_track(TrackKind::Video, "V2")?;
    if upper {
        let reference = media.media_ref(second.media).ok_or("b absent")?;
        let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
        let clip = Clip::new(timeline.fresh()?, &reference, source, Timecode::new(1, 1)?)?;
        timeline.add_clip(track, clip)?;
    }
    Ok((timeline, media))
}

fn compiled(timeline: &Timeline, media: MediaIndex) -> Result<FilterGraph, Box<dyn StdError>> {
    let files = Files::on(media);
    let graph = compile(timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Tue : une piste vide montée quand même, qui changerait le graphe — et
/// le coût d'aperçu — de tout montage où l'on a ajouté une piste.
#[test]
fn an_empty_upper_track_leaves_the_graph_unchanged() -> TestResult {
    let (timeline, media) = stacked(false)?;
    let alone = fixtures::simple_cut()?;
    let with_empty = compiled(&timeline, media.clone())?;
    assert_eq!(lines(&with_empty), lines(&compiled(&alone, media)?));
    Ok(())
}

/// Tue : la pile posée à l'envers, ou une sortie écrite par autre chose
/// que la pose du dessus.
#[test]
fn the_upper_track_is_laid_over_the_bottom_one_into_the_output() -> TestResult {
    let (timeline, media) = stacked(true)?;
    let graph = compiled(&timeline, media)?;
    let laid: Vec<&FilterNode> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "overlay" && node.inputs.len() == 2)
        .filter(|node| options_of(node, "eof_action") == Some("pass"))
        .collect();
    let [laid] = laid[..] else {
        return Err(format!("une pose attendue : {}", lines(&graph)).into());
    };
    assert_eq!(laid.outputs, [graph.outputs.0.into()]);
    // Le dessous est écrit par le montage de V1, avant tout nœud de V2 :
    // sa première branche lit la première entrée.
    let below = graph
        .nodes
        .iter()
        .position(|node| node.outputs.first() == laid.inputs.first())
        .ok_or("dessous introuvable")?;
    let first_upper = graph
        .nodes
        .iter()
        .position(|node| node.args.iter().any(|(_, value)| value == "black@0"))
        .ok_or("aucun fond transparent")?;
    assert!(below < first_upper, "{}", lines(&graph));
    Ok(())
}

/// Tue : un trou ou une bande du dessus en noir opaque, qui masquerait
/// toute la piste du dessous.
#[test]
fn the_gaps_and_bars_of_an_upper_track_are_transparent() -> TestResult {
    let (timeline, media) = stacked(true)?;
    let graph = compiled(&timeline, media)?;
    let blacks = options(&graph, "color", "c");
    // V1 : trois pièces, trois clips, aucun trou. V2 : deux trous.
    assert_eq!(blacks, ["black@0", "black@0"], "{}", lines(&graph));
    assert_eq!(options(&graph, "pad", "color"), ["black@0"]);
    assert_eq!(options(&graph, "pad", "x").len(), 4);
    Ok(())
}

/// Tue : le son du clip du dessus lu sur l'entrée d'un clip du dessous.
#[test]
fn the_sound_of_an_upper_clip_is_read_from_its_own_input() -> TestResult {
    let (timeline, media) = stacked(true)?;
    let graph = compiled(&timeline, media)?;
    let pictures: Vec<String> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "trim")
        .flat_map(|node| node.inputs.iter().map(ToString::to_string))
        .filter(|label| label.contains(':'))
        .collect();
    let sounds: Vec<String> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "atrim")
        .flat_map(|node| node.inputs.iter().map(ToString::to_string))
        .collect();
    let as_sound: Vec<String> = pictures.iter().map(|l| l.replace(":v:", ":a:")).collect();
    assert_eq!(sounds, as_sound, "{}", lines(&graph));
    assert_eq!(graph.inputs.len(), 4, "trois pièces de V1, une de V2");
    Ok(())
}

/// Tue : les titres posés sous la piste du dessus.
#[test]
fn text_layers_are_drawn_over_every_video_track() -> TestResult {
    let (mut timeline, media) = stacked(true)?;
    let titles = fixtures::with_text_layers()?;
    let text = titles
        .tracks()
        .iter()
        .find(|track| track.kind() == TrackKind::Text)
        .ok_or("piste texte absente")?;
    let track = timeline.add_track(TrackKind::Text, "Titres")?;
    for layer in text.layers() {
        timeline.add_layer(track, layer.clone())?;
    }
    let graph = compiled(&timeline, media)?;
    let laid = graph
        .nodes
        .iter()
        .position(|node| options_of(node, "eof_action") == Some("pass"))
        .ok_or("aucune pose")?;
    let drawn = graph
        .nodes
        .iter()
        .position(|node| node.name == "drawtext")
        .ok_or("aucun titre")?;
    assert!(laid < drawn);
    Ok(())
}

/// La valeur de l'option `key` de `node`.
fn options_of<'a>(node: &'a FilterNode, key: &str) -> Option<&'a str> {
    node.args
        .iter()
        .find(|(option, _)| option == key)
        .map(|(_, value)| value.as_str())
}
