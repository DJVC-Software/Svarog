//! Le son du compilateur : l'audio des clips, les trous en silence, les
//! pistes mélangées. Les médias de l'index déclarent ici leurs canaux —
//! un média muet n'a qu'un flux vidéo —, et c'est ce que le compilateur
//! lit pour savoir ce qui sonne.

use svarog_timeline::{Clip, TimeRange, TrackKind, Volume};

use super::*;

/// `simple_cut` et une piste audio d'un clip de 5 s, la voix qui traverse la coupe : la timeline
/// et le média de la voix (`fixtures::multitrack` sans ses titres, que le rendu refuse encore).
pub(super) fn with_voice() -> Result<(Timeline, MediaId), Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let track = timeline.add_track(TrackKind::Audio, "A1")?;
    let voice = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(5, 1)?)?,
        position: Timecode::new(0, 1)?,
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
    timeline.add_clip(track, voice.clone())?;
    Ok((timeline, voice.media))
}

/// L'index de [`with_voice`] : les deux médias de l'image et la voix, avec leurs canaux.
pub(super) fn voiced_index(
    timeline: &Timeline,
    voice: MediaId,
    channels: [u8; 3],
) -> Result<MediaIndex, Box<dyn StdError>> {
    let [first, second] = clips(timeline)?
        .iter()
        .map(|clip| clip.media)
        .filter(|media| *media != voice)
        .take(2)
        .collect::<Vec<MediaId>>()[..]
    else {
        return Err("deux médias d'image attendus".into());
    };
    index(&[
        (first, "a.mp4", channels[0]),
        (second, "b.mp4", channels[1]),
        (voice, "voice.wav", channels[2]),
    ])
}

/// Les valeurs de l'option `key` de chaque nœud `name`, dans l'ordre du graphe.
pub(super) fn options<'a>(graph: &'a FilterGraph, name: &str, key: &str) -> Vec<&'a str> {
    graph
        .nodes
        .iter()
        .filter(|node| node.name == name)
        .filter_map(|node| node.args.iter().find(|(option, _)| option == key))
        .map(|(_, value)| value.as_str())
        .collect()
}

/// Les étiquettes que chaque nœud `name` lit, écrites comme ffmpeg les
/// lit : `[0:a:0]`, `[a3]`.
fn reads(graph: &FilterGraph, name: &str) -> Vec<String> {
    graph
        .nodes
        .iter()
        .filter(|node| node.name == name)
        .flat_map(|node| node.inputs.iter().map(ToString::to_string))
        .collect()
}

#[test]
fn a_voice_track_is_mixed_with_the_sound_of_the_video_clips() -> TestResult {
    let (timeline, voice) = with_voice()?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    insta::assert_snapshot!("with_voice", lines(&graph));
    Ok(())
}

#[test]
fn the_sound_of_a_clip_is_read_from_the_input_its_picture_opened() -> TestResult {
    let (timeline, voice) = with_voice()?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    // Les deux premiers `atrim` sont ceux de la piste vidéo, dans
    // l'ordre des segments : ils lisent le son des entrées que `trim` a
    // ouvertes pour l'image. Les `trim` de l'épinglage (`pin.rs`) lisent
    // une étiquette, jamais une entrée : ils ne sont pas dans cette liste.
    let sources: Vec<String> = reads(&graph, "trim")
        .into_iter()
        .filter(|label| label.contains(':'))
        .collect();
    assert_eq!(sources, ["[0:v:0]", "[1:v:0]"]);
    assert_eq!(
        reads(&graph, "atrim"),
        ["[0:a:0]", "[1:a:0]", "[2:a:0]", "[3:a:0]"]
    );
    assert_eq!(
        graph.inputs.len(),
        4,
        "un fichier par branche : la voix couvre deux segments"
    );
    Ok(())
}

#[test]
fn a_muted_track_is_left_out_of_the_mix() -> TestResult {
    let (mut timeline, voice) = with_voice()?;
    let track = timeline.tracks().last().ok_or("aucune piste")?.id();
    timeline.track_mut(track).ok_or("piste absente")?.muted = true;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "amix", "inputs"), ["1"]);
    assert_eq!(reads(&graph, "atrim"), ["[0:a:0]", "[1:a:0]"]);
    assert_eq!(graph.inputs.len(), 2, "la voix n'est pas ouverte");
    Ok(())
}

/// La mutation qu'il tue : le volume lu d'une piste et posé sur toutes.
#[test]
fn a_volume_is_applied_to_its_track_alone() -> TestResult {
    let (mut timeline, voice) = with_voice()?;
    let track = timeline.tracks().last().ok_or("aucune piste")?.id();
    timeline.track_mut(track).ok_or("piste absente")?.volume = Volume::new(35)?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "volume", "volume"), ["0.35"]);
    Ok(())
}

#[test]
fn a_timeline_whose_medias_are_all_silent_keeps_the_timeline_wide_silence() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let files = Files::on(index_for(&timeline)?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(
        options(&graph, "anullsrc", "d"),
        ["5"],
        "la timeline entière"
    );
    let names: Vec<&str> = graph.nodes.iter().map(|node| node.name.as_str()).collect();
    assert!(!names.contains(&"amix"), "{names:?}");
    assert!(!names.contains(&"aresample"), "{names:?}");
    Ok(())
}

#[test]
fn the_audio_output_lasts_the_window_not_the_timeline() -> TestResult {
    // Le seul temps absolu du côté son. Mesuré sur ffmpeg 9.0.1 : un
    // `anullsrc` de dix secondes contre deux secondes d'image donne un
    // conteneur de dix secondes — la sortie mentirait sur sa durée.
    let timeline = fixtures::simple_cut()?;
    let files = Files::on(index_for(&timeline)?);
    let window = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(2, 1)?)?;
    let graph = compile(&timeline, files.assets(), Some(window), None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "anullsrc", "d"), ["2"], "la fenêtre");
    // Une seule pièce, `[2, 4)`, prise dans le clip posé en 2 s : sa
    // source est lue de son début sur deux secondes.
    assert_eq!(options(&graph, "trim", "start"), ["0"]);
    assert_eq!(options(&graph, "trim", "end"), ["2"]);
    Ok(())
}

#[test]
fn the_sound_of_a_window_is_cut_at_the_same_source_bounds_as_its_picture() -> TestResult {
    // Un `atrim` de la bonne **longueur** mais au mauvais **décalage**
    // rendrait le son d'ailleurs, et ni la durée du conteneur ni les
    // empreintes d'image du test d'acceptation ne le verraient : ce sont
    // les bornes de source qui s'assertent, jamais la seule longueur.
    //
    // `with_voice` : l'image coupe en 2 s, la voix couvre `[0, 5)` depuis
    // le début de sa source. Fenêtre `[3, 4)` : l'image lit le second
    // clip une seconde après son début, la voix lit sa source à 3 s.
    let (timeline, voice) = with_voice()?;
    let files = Files::on(voiced_index(&timeline, voice, [2, 2, 1])?);
    let window = TimeRange::new(Timecode::new(3, 1)?, Timecode::new(1, 1)?)?;
    let graph = compile(&timeline, files.assets(), Some(window), None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "trim", "start"), ["1"]);
    assert_eq!(options(&graph, "trim", "end"), ["2"]);
    assert_eq!(
        options(&graph, "atrim", "start"),
        ["1", "3"],
        "le son du clip d'image, puis celui de la voix"
    );
    assert_eq!(options(&graph, "atrim", "end"), ["2", "4"]);
    Ok(())
}

#[test]
fn a_clip_whose_media_is_silent_is_silence_inside_a_track_that_sounds() -> TestResult {
    let (timeline, voice) = with_voice()?;
    // Le second clip de l'image est muet : sa branche audio est du
    // silence de ses trois secondes, la première garde son `atrim`.
    let files = Files::on(voiced_index(&timeline, voice, [2, 0, 1])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "anullsrc", "d"), ["3"]);
    assert_eq!(reads(&graph, "atrim"), ["[0:a:0]", "[2:a:0]", "[3:a:0]"]);
    assert_eq!(options(&graph, "amix", "inputs"), ["2"]);
    Ok(())
}

#[test]
fn a_gap_on_a_sounding_track_is_silence_of_its_duration() -> TestResult {
    // Une seconde de trou devant, un cinquième de seconde entre les deux
    // (SV-266 : une demi-seconde n'est pas sur la grille de 25 i/s).
    let timeline = moved((1, 1), (16, 5))?;
    let medias: Vec<(MediaId, &str, u8)> = clips(&timeline)?
        .iter()
        .zip(["a.mp4", "b.mp4"])
        .map(|(clip, name)| (clip.media, name, 2))
        .collect();
    let files = Files::on(index(&medias)?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "color", "d"), ["1", "0.2"]);
    assert_eq!(options(&graph, "anullsrc", "d"), ["1", "0.2"]);
    Ok(())
}

#[test]
fn a_clip_played_faster_writes_one_atempo_stage() -> TestResult {
    let timeline = at_speed(2, 1)?;
    let medias: Vec<(MediaId, &str, u8)> = clips(&timeline)?
        .iter()
        .zip(["a.mp4", "b.mp4"])
        .map(|(clip, name)| (clip.media, name, 2))
        .collect();
    let files = Files::on(index(&medias)?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "atempo", "tempo"), ["2/1"]);
    assert_eq!(
        options(&graph, "setpts", "expr"),
        [
            "PTS-STARTPTS",
            "PTS*1/2",
            "PTS-STARTPTS",
            // Celui de la suite, qui la repose sur la grille (SV-283,
            // `compile/concat.rs`) : un par `concat` d'image, jamais par
            // branche.
            "if(N,max(PTS,PREV_OUTPTS+(1/25)/TB),PTS)",
        ],
        "l'image du même clip est rejouée par son setpts, le second clip non"
    );
    Ok(())
}

#[test]
fn the_slowest_clip_writes_two_atempo_stages() -> TestResult {
    let mut timeline = fixtures::large(1)?;
    let [ref mut only] = clips(&timeline)?[..] else {
        return Err("un seul clip attendu".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(only.id).is_some());
    only.speed = Ratio::new(1, 4)?;
    timeline.add_clip(track, only.clone())?;
    let files = Files::on(index(&[(only.media, "a.mp4", 2)])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    assert_eq!(options(&graph, "atempo", "tempo"), ["1/2", "1/2"]);
    assert_eq!(
        options(&graph, "atrim", "end"),
        ["1"],
        "une seconde de source"
    );
    Ok(())
}

#[test]
fn a_clip_on_an_audio_track_whose_media_is_unknown_is_refused() -> TestResult {
    let (timeline, voice) = with_voice()?;
    let medias: Vec<(MediaId, &str, u8)> = clips(&timeline)?
        .iter()
        .map(|clip| clip.media)
        .filter(|media| *media != voice)
        .zip(["a.mp4", "b.mp4"])
        .map(|(media, name)| (media, name, 2))
        .collect();
    let files = Files::on(index(&medias)?);
    let refused = compile(&timeline, files.assets(), None, None);
    assert!(
        matches!(refused, Err(Error::UnknownMedia { id }) if id == voice),
        "{refused:?}"
    );
    Ok(())
}
