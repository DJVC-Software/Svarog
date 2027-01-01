//! Les modes de fusion au graphe (SV-521) : un clip fondu se mêle à la
//! piste du dessous par `blend`, sur ses seules trames ; sur la piste du
//! fond, ou en mode normal, rien ne change.

use svarog_timeline::{Blend, TimeRange, TrackKind, Transform};

use super::*;

/// La valeur de l'option `key` de `node`.
fn options_of<'a>(node: &'a FilterNode, key: &str) -> Option<&'a str> {
    node.args
        .iter()
        .find(|(option, _)| option == key)
        .map(|(_, value)| value.as_str())
}

/// `simple_cut`, dont le premier clip prend `bottom`, et une piste « V2 »
/// où une seconde du second média est posée à 1 s en mode `upper`.
fn blended(bottom: Blend, upper: Blend) -> Result<FilterGraph, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref first, ref second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let media = index(&[(first.media, "a.mp4", 2), (second.media, "b.mp4", 2)])?;
    let (first_id, second_media) = (first.id, second.media);
    let bottom_track = timeline
        .tracks()
        .iter()
        .find(|track| track.clips().values().any(|clip| clip.id == first_id))
        .map(svarog_timeline::Track::id)
        .ok_or("piste du fond absente")?;
    let track = timeline.add_track(TrackKind::Video, "V2")?;
    let reference = media.media_ref(second_media).ok_or("b absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &reference, source, Timecode::new(1, 1)?)?;
    clip.transform.blend = upper;
    timeline.add_clip(track, clip)?;
    let mut below = timeline
        .remove_clip(first_id)
        .ok_or("premier clip absent")?;
    below.transform = Transform {
        blend: bottom,
        ..Transform::IDENTITY
    };
    timeline.add_clip(bottom_track, below)?;
    let files = Files::on(media);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// Tue : un mode joué sur la piste du fond, ou qui pousse son clip dans
/// la chaîne d'une image transformée.
#[test]
fn a_mode_on_the_bottom_track_leaves_the_graph_as_normal() -> TestResult {
    let normal = blended(Blend::Normal, Blend::Normal)?;
    let screened = blended(Blend::Screen, Blend::Normal)?;
    assert_eq!(lines(&screened), lines(&normal));
    Ok(())
}

/// Tue : un mode perdu en route, posé hors des trames de son clip, ou
/// un dessous passé en seconde entrée de `blend`.
#[test]
fn an_upper_mode_blends_on_the_frames_of_its_clip_only() -> TestResult {
    let graph = blended(Blend::Normal, Blend::Multiply)?;
    let blends: Vec<&FilterNode> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "blend")
        .collect();
    let [blend] = blends[..] else {
        return Err(format!("un blend attendu : {}", lines(&graph)).into());
    };
    assert_eq!(options_of(blend, "c0_mode"), Some("multiply"));
    assert_eq!(options_of(blend, "c3_mode"), Some("multiply"));
    // V2 joue de 1 à 2 s, à 25 i/s : les trames 25 à 49.
    assert_eq!(options_of(blend, "enable"), Some("gte(n,25)*lt(n,50)"));
    let normal = graph
        .nodes
        .iter()
        .find(|node| options_of(node, "enable") == Some("not(gte(n,25)*lt(n,50))"))
        .ok_or("pose normale introuvable")?;
    // Le dessous de la pose normale et la première entrée de `blend`
    // sortent du même `split`, la seconde par un `format`.
    let converted = graph
        .nodes
        .iter()
        .find(|node| node.outputs.first() == blend.inputs.first())
        .ok_or("conversion introuvable")?;
    let split = graph
        .nodes
        .iter()
        .find(|node| node.name == "split" && node.outputs.contains(&converted.inputs[0]))
        .ok_or("split introuvable")?;
    assert!(
        split.outputs.contains(&normal.inputs[0]),
        "{}",
        lines(&graph)
    );
    Ok(())
}
