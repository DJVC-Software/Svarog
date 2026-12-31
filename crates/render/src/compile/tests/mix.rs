//! Le solo et le panoramique au graphe (SV-413).

use svarog_timeline::{Pan, Track};

use super::audio::{options, voiced_index, with_voice};
use super::*;

/// La voix de [`with_voice`] et l'image, `tune` appliqué à la timeline,
/// compilées.
pub(super) fn compiled(
    tune: impl Fn(&mut Timeline) -> TestResult,
) -> Result<FilterGraph, Box<dyn StdError>> {
    let (mut timeline, voice) = with_voice()?;
    tune(&mut timeline)?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// La piste de la voix, la dernière.
pub(super) fn voice_track(timeline: &mut Timeline) -> Result<&mut Track, Box<dyn StdError>> {
    let id = timeline.tracks().last().ok_or("aucune piste")?.id();
    Ok(timeline.track_mut(id).ok_or("piste absente")?)
}

/// Tue : le solo ignoré, ou appliqué à l'image de la piste vidéo.
#[test]
fn a_solo_track_is_the_only_one_mixed() -> TestResult {
    let graph = compiled(|timeline| {
        voice_track(timeline)?.solo = true;
        Ok(())
    })?;
    assert_eq!(options(&graph, "amix", "inputs"), ["1"]);
    assert!(
        options(&graph, "scale", "w").len() >= 2,
        "l'image de la piste vidéo reste montée"
    );
    Ok(())
}

/// Tue : un panoramique perdu, ou ses canaux échangés.
#[test]
fn a_track_pan_lowers_the_opposite_channel_after_its_volume() -> TestResult {
    let graph = compiled(|timeline| {
        voice_track(timeline)?.pan = Pan::new(-70)?;
        Ok(())
    })?;
    assert_eq!(
        options(&graph, "pan", "args"),
        ["stereo|c0=1.00*c0|c1=0.30*c1"]
    );
    Ok(())
}

/// Le clip joue deux pièces : chaque branche porte son panoramique.
#[test]
fn a_clip_pan_is_on_each_branch_it_plays() -> TestResult {
    let graph = compiled(|timeline| {
        let track = voice_track(timeline)?;
        let id = track.clips().values().next().ok_or("aucun clip")?.id;
        let track = track.id();
        let mut clip = timeline.remove_clip(id).ok_or("clip absent")?;
        clip.pan = Pan::new(100)?;
        timeline.add_clip(track, clip)?;
        Ok(())
    })?;
    let right = "stereo|c0=0.00*c0|c1=1.00*c1";
    assert_eq!(options(&graph, "pan", "args"), [right, right]);
    Ok(())
}

/// Tue : un nœud posé au centre, qui changerait le graphe de tous les
/// montages d'avant.
#[test]
fn a_centered_mix_adds_no_pan_node() -> TestResult {
    let graph = compiled(|_| Ok(()))?;
    assert!(options(&graph, "pan", "args").is_empty());
    assert_eq!(options(&graph, "amix", "inputs"), ["2"]);
    Ok(())
}
