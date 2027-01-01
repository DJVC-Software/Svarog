//! Ce que le compilateur monte d'un fondu : l'instantané de
//! `with_transition`, l'arité du nœud de jointure, le fondu d'une piste
//! audio, les poignées que prennent un trou et une branche muette, et la
//! forme que garde une timeline qui n'en porte aucun.
//!
//! Ce que `compile()` **transmet** au plan — la forme du fondu, la
//! cadence de la timeline — a son fichier (`wiring`) ; ce que
//! **plusieurs** fondus chaînés font des offsets et des longueurs, le
//! sien (`chains`).

use svarog_timeline::{Clip, TimeRange, TrackKind, TransitionKind};

use super::audio::options;
use super::*;

mod chains;
mod wiring;

#[test]
fn with_transition_graph_is_the_snapshot() -> TestResult {
    // Le critère d'acceptation du ticket, côté code pur : deux suites
    // d'une branche chacune, leurs `trim` élargis de la poignée du côté
    // de la coupe, et l'`xfade` qui les recolle au début de l'emprise.
    //
    // **SV-284 y a ajouté quatre nœuds** : l'emprise étant désormais
    // calée sur la trame (`transitions/grid.rs`), chaque branche vaut un
    // nombre entier de trames et `pin.rs` l'épingle — `tpad` puis
    // `trim=end_frame=57` et `82`. Avant, les deux pièces valaient 56,25
    // et 81,25 trames et passaient par la branche `Ok(None)` de
    // `pin::frames` : c'est **ici** que se voit que l'exception est
    // partie. Les poignées montent de `1/4` à `7/25` avec elle, et la
    // durée écrite dans le `xfade` de `0.5` à `0.56`.
    let timeline = fixtures::with_transition()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    insta::assert_snapshot!("with_transition", lines(&graph));
    Ok(())
}

#[test]
fn the_fade_node_reads_two_branches_and_writes_the_video_output() -> TestResult {
    // `FilterGraph::validate` ne contrôle ni l'arité d'un filtre ni la
    // provenance de ses entrées : un `xfade` à une seule entrée passerait
    // et ne tomberait qu'au lancement de ffmpeg. C'est ce test-ci, et lui
    // seul, qui tient le compte.
    let timeline = fixtures::with_transition()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    let fade = graph
        .nodes
        .iter()
        .find(|node| node.name == "xfade")
        .ok_or("aucun xfade")?;
    assert_eq!(fade.inputs.len(), 2, "{:?}", fade.inputs);
    assert_eq!(fade.outputs, vec![graph.outputs.0.into()]);
    Ok(())
}

#[test]
fn the_graphs_without_a_transition_keep_their_single_concat() -> TestResult {
    // Le repli par suites doit laisser intact ce qu'une timeline sans
    // fondu produisait : une seule suite, donc un seul `concat=n=K`. Ce
    // qu'il écrit a bougé depuis SV-283 — le nœud de grille s'intercale
    // entre lui et la sortie —, mais leur **nombre** est ce qui est en
    // cause ici. Les instantanés tiennent la forme à l'octet ; ici on la
    // fixe d'un coup, et replier par paires plutôt que par suites les
    // ferait tous tomber ensemble.
    for build in [fixtures::simple_cut, fixtures::with_text_layers] {
        let timeline = build()?;
        let files = Files::of(&timeline)?;
        let graph = compile(&timeline, files.assets(), None, None)?;
        graph.validate()?;
        let names: Vec<&str> = graph.nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(
            names.iter().filter(|name| **name == "concat").count(),
            1,
            "{names:?}"
        );
        assert!(!names.contains(&"xfade"), "{names:?}");
    }
    Ok(())
}

/// `simple_cut` et une piste audio de deux clips bout à bout — 2 s puis
/// 3 s depuis 1 s de source —, avec un fondu d'une demi-seconde sur leur
/// coupe. Rend la timeline et les deux médias de la voix.
fn voice_cut_with_a_fade() -> Result<(Timeline, [MediaId; 2]), Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let track = timeline.add_track(TrackKind::Audio, "A1")?;
    let mut medias = Vec::with_capacity(2);
    for (at, source, span) in [(0, 0, 2), (2, 1, 3)] {
        let voice = Clip {
            id: timeline.fresh()?,
            media: timeline.fresh()?,
            source: TimeRange::new(Timecode::new(source, 1)?, Timecode::new(span, 1)?)?,
            position: Timecode::new(at, 1)?,
            speed: Ratio::default(),
            enabled: true,
            volume: svarog_timeline::Volume::UNITY,
            fade_in: svarog_timeline::Timecode::ZERO,
            fade_out: svarog_timeline::Timecode::ZERO,
            pan: svarog_timeline::Pan::CENTER,
            effects: svarog_timeline::ClipEffects::NEUTRAL,
            transform: svarog_timeline::Transform::IDENTITY,
            color: svarog_timeline::ColorGrade::NEUTRAL,
            motion: svarog_timeline::Motion::STILL,
            video_effects: svarog_timeline::VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: svarog_timeline::Stabilization::OFF,
        };
        medias.push(voice.media);
        timeline.add_clip(track, voice)?;
    }
    let fade = svarog_timeline::Transition {
        kind: svarog_timeline::TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(track)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    let [first, second] = medias[..] else {
        return Err("deux médias de voix attendus".into());
    };
    Ok((timeline, [first, second]))
}

#[test]
fn a_fade_on_an_audio_track_fades_that_track_only() -> TestResult {
    // `xfade` est un filtre vidéo et une piste `Audio` n'a pas de
    // branche image : son fondu tombe du même repli, côté son seulement.
    // Le ticket ne parle que de l'image ; refuser ce cas coûterait du
    // code pour interdire ce qui marche.
    let (timeline, voices) = voice_cut_with_a_fade()?;
    let images: Vec<MediaId> = clips(&timeline)?
        .iter()
        .map(|clip| clip.media)
        .filter(|media| !voices.contains(media))
        .collect();
    let [first, second] = images[..] else {
        return Err("deux médias d'image attendus".into());
    };
    let files = Files::on(index(&[
        (first, "a.mp4", 0),
        (second, "b.mp4", 0),
        (voices[0], "voice-a.wav", 1),
        (voices[1], "voice-b.wav", 1),
    ])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    let names: Vec<&str> = graph.nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(
        names.iter().filter(|name| **name == "acrossfade").count(),
        1,
        "{names:?}"
    );
    assert!(!names.contains(&"xfade"), "l'image ne porte aucun fondu");
    // `d` porte la largeur de l'emprise **calée**, non le `D` posé
    // (SV-284, `transitions/grid.rs`) : `ceil(6,25) × 2 = 14` trames.
    // **Avant le calage : `0.5`.**
    assert_eq!(options(&graph, "acrossfade", "d"), ["0.56"]);
    // La piste image reste une seule suite : son `concat` compte ses deux
    // branches, et l'audio en a deux, une par suite.
    assert_eq!(options(&graph, "concat", "n"), ["2", "1", "1"]);
    // Les poignées sont sur le son seul : l'entrant lit sa source depuis
    // `1 − 7/25`, le sortant jusqu'à `2 + 7/25`. **Avant le calage :
    // `0.75` et `2.25`, la poignée valant `D/2`.**
    assert_eq!(options(&graph, "atrim", "start"), ["0", "0.72"]);
    assert_eq!(options(&graph, "atrim", "end"), ["2.28", "4"]);
    Ok(())
}

#[test]
fn a_gap_beside_a_fade_is_black_for_its_handle_too() -> TestResult {
    // Le sortant désactivé : sa pièce devient un trou, et le fondu lui
    // prend sa poignée comme il la prendrait à un clip. `color=d=` vaut
    // donc `2 + 7/25` — **`2.25` avant que SV-284 ne cale l'emprise**,
    // la poignée valant alors `D/2`. Revenir à `part.range.duration()` dans `gap.rs`
    // rendrait un `xfade` dont la branche gauche est trop courte de
    // `D/2` : la sortie raccourcit en silence, exactement la faute que
    // `TransitionWithoutHandle` empêche côté clip.
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks().first().ok_or("aucune piste")?.id();
    let [ref first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let mut off = first.clone();
    off.enabled = false;
    assert!(timeline.remove_clip(off.id).is_some());
    timeline.add_clip(video, off.clone())?;
    let fade = svarog_timeline::Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "color", "d"), ["2.28"]);
    assert_eq!(options(&graph, "xfade", "offset"), ["1.72"]);
    Ok(())
}

#[test]
fn a_silent_branch_beside_a_fade_lasts_its_handle_too() -> TestResult {
    // Le même défaut côté son (`silence.rs`) : la voix sortante
    // désactivée laisse une branche muette que le fondu allonge de sa
    // poignée. `anullsrc=d=` vaut `2.28`, et `acrossfade` recolle là où
    // il faut. **Avant que SV-284 ne cale l'emprise : `2.25` et `0.5`.**
    let (mut timeline, voices) = voice_cut_with_a_fade()?;
    let voice_track = timeline.tracks().last().ok_or("aucune piste")?.id();
    let mut off = timeline
        .track(voice_track)
        .ok_or("piste absente")?
        .clips()
        .values()
        .next()
        .ok_or("aucun clip de voix")?
        .clone();
    off.enabled = false;
    assert!(timeline.remove_clip(off.id).is_some());
    timeline.add_clip(voice_track, off)?;
    let fade = svarog_timeline::Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(voice_track)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    let images: Vec<MediaId> = clips(&timeline)?
        .iter()
        .map(|clip| clip.media)
        .filter(|media| !voices.contains(media))
        .collect();
    let [first, second] = images[..] else {
        return Err("deux médias d'image attendus".into());
    };
    let files = Files::on(index(&[
        (first, "a.mp4", 0),
        (second, "b.mp4", 0),
        (voices[0], "voice-a.wav", 1),
        (voices[1], "voice-b.wav", 1),
    ])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "anullsrc", "d"), ["2.28"]);
    assert_eq!(options(&graph, "acrossfade", "d"), ["0.56"]);
    Ok(())
}
