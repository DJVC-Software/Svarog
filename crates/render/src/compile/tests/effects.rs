//! Les effets d'un clip et le ducking d'une piste au graphe (SV-414).

use svarog_timeline::{ClipEffects, Duck, Level, Track};

use super::audio::options;
use super::mix::{compiled, voice_track};
use super::*;

/// La voix de la dernière piste, ses effets réglés par `tune`.
fn affected(
    tune: impl Fn(&mut ClipEffects) -> TestResult,
) -> Result<FilterGraph, Box<dyn StdError>> {
    compiled(|timeline| {
        let track = voice_track(timeline)?;
        let id = track.clips().values().next().ok_or("aucun clip")?.id;
        let track = track.id();
        let mut clip = timeline.remove_clip(id).ok_or("clip absent")?;
        tune(&mut clip.effects)?;
        timeline.add_clip(track, clip)?;
        Ok(())
    })
}

/// Tue : un effet neutre qui ajouterait un nœud, changeant le graphe de
/// tous les montages d'avant.
#[test]
fn neutral_effects_add_no_node() -> TestResult {
    let graph = affected(|_| Ok(()))?;
    for filter in [
        "afftdn",
        "highpass",
        "equalizer",
        "bass",
        "treble",
        "acompressor",
    ] {
        assert!(!graph.to_string().contains(filter), "{filter}");
    }
    Ok(())
}

/// Tue : une bande posée sur une autre fréquence, ou son gain perdu.
#[test]
fn each_band_is_its_filter_at_its_gain() -> TestResult {
    let graph = affected(|effects| {
        effects.low = Level::new(6)?;
        effects.mid = Level::new(-3)?;
        effects.high = Level::new(12)?;
        Ok(())
    })?;
    assert_eq!(options(&graph, "bass", "g"), ["6", "6"]);
    assert_eq!(options(&graph, "equalizer", "f"), ["1000", "1000"]);
    assert_eq!(options(&graph, "equalizer", "g"), ["-3", "-3"]);
    assert_eq!(options(&graph, "treble", "f"), ["8000", "8000"]);
    Ok(())
}

/// Tue : la force du compresseur ou de la réduction de bruit mal
/// traduite, ou la voix claire sans son passe-haut.
#[test]
fn the_strengths_and_the_clear_voice_become_their_filters() -> TestResult {
    let graph = affected(|effects| {
        effects.compress = Level::new(50)?;
        effects.denoise = Level::new(50)?;
        effects.clear_voice = true;
        Ok(())
    })?;
    assert_eq!(
        options(&graph, "acompressor", "threshold"),
        ["-20dB", "-20dB"]
    );
    assert_eq!(options(&graph, "acompressor", "ratio"), ["4.50", "4.50"]);
    assert_eq!(options(&graph, "acompressor", "makeup"), ["7dB", "7dB"]);
    assert_eq!(options(&graph, "afftdn", "nr"), ["20", "20"]);
    assert_eq!(options(&graph, "highpass", "f"), ["80", "80"]);
    Ok(())
}

/// La piste vidéo baisse sous la voix : un nœud `volume` évalué à chaque
/// trame, dont l'enveloppe nomme la profondeur et les bornes du clip.
///
/// Tue : le ducking ignoré, posé sur la piste qui parle, ou sans ses
/// bornes.
#[test]
fn a_ducked_track_gets_an_envelope_over_the_voice_clips() -> TestResult {
    let graph = compiled(|timeline| {
        let voice = timeline.tracks().last().ok_or("aucune piste")?.id();
        let video: &mut Track = {
            let id = timeline.tracks().first().ok_or("aucune piste")?.id();
            timeline.track_mut(id).ok_or("piste absente")?
        };
        video.duck = Some(Duck {
            under: voice,
            depth: Level::new(12)?,
        });
        Ok(())
    })?;
    let envelopes = options(&graph, "volume", "volume");
    let envelope = envelopes.iter().find(|v| v.contains("pow(10"));
    let envelope = envelope.ok_or("aucune enveloppe")?;
    assert!(
        envelope.starts_with("1-(1-pow(10,-12/20))*clip("),
        "{envelope}"
    );
    assert_eq!(options(&graph, "volume", "eval"), ["frame"]);
    Ok(())
}
