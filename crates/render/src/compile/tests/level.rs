//! Le son propre d'un clip au graphe (SV-391) : son volume et ses fondus
//! posés sur sa branche seule, multipliés par le volume de sa piste.

use svarog_timeline::Volume;

use super::audio::{options, voiced_index, with_voice};
use super::*;

/// La voix de [`with_voice`], réglée par `tune`, compilée.
fn compiled(tune: impl Fn(&mut Clip)) -> Result<FilterGraph, Box<dyn StdError>> {
    let (mut timeline, voice) = with_voice()?;
    let track = timeline.tracks().last().ok_or("aucune piste")?.id();
    let placed = timeline.tracks().last().ok_or("aucune piste")?;
    let id = placed.clips().values().next().ok_or("aucun clip")?.id;
    let mut clip = timeline.remove_clip(id).ok_or("clip absent")?;
    tune(&mut clip);
    timeline.add_clip(track, clip)?;
    timeline.track_mut(track).ok_or("piste absente")?.volume = Volume::new(200)?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    Ok(graph)
}

/// La voix traverse la coupe de l'image : elle joue deux pièces, et chaque
/// branche porte le volume du clip avant celui de la piste.
///
/// Tue : le volume du clip oublié sur une pièce, ou posé à la place de
/// celui de la piste.
#[test]
fn a_clip_volume_is_chained_with_its_track_volume() -> TestResult {
    let graph = compiled(|clip| clip.volume = Volume::new(25).unwrap_or_default())?;
    assert_eq!(
        options(&graph, "volume", "volume"),
        ["0.25", "0.25", "2.00"]
    );
    Ok(())
}

/// Seule la première pièce couvre le fondu d'entrée.
///
/// Tue : un fondu écrit sur une pièce qu'il ne couvre pas, ou sans sa
/// durée, qu'`afade` remplacerait par une seconde.
#[test]
fn a_clip_fade_is_an_afade_on_its_own_branch() -> TestResult {
    let graph = compiled(|clip| clip.fade_in = Timecode::new(1, 2).unwrap_or(Timecode::ZERO))?;
    assert_eq!(options(&graph, "afade", "t"), ["in"]);
    assert_eq!(options(&graph, "afade", "d"), ["0.5"]);
    Ok(())
}

/// Tue : un nœud posé pour un clip sans réglage, qui changerait le graphe
/// de tous les montages d'avant.
#[test]
fn a_clip_without_sound_settings_adds_no_node() -> TestResult {
    let graph = compiled(|_| {})?;
    assert_eq!(options(&graph, "volume", "volume"), ["2.00"]);
    assert!(options(&graph, "afade", "t").is_empty());
    Ok(())
}
