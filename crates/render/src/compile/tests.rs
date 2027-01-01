//! Le compilateur sur les timelines de référence : ce qu'il produit
//! d'une piste vidéo — l'instantané de `simple_cut`, les entrées, les
//! trous, les coupes de source —, ce qu'il pose par-dessus (`overlays`)
//! et ce qu'il refuse (`refusals`). Le son et le mélange ont leur propre
//! fichier (`audio`), les fondus le leur (`fades`), l'index des médias
//! le sien (`media`).

use std::error::Error as StdError;
use std::path::Path;

use svarog_timeline::{Clip, MediaId, Ratio, Timecode, fixtures};

use crate::graph::Input;

use self::media::{index, index_for};
use super::*;

mod audio;
mod blend;
mod camera;
mod cutout;
mod effects;
mod fades;
mod grade;
mod image;
mod level;
pub(crate) mod media;
mod mix;
mod overlays;
mod picture;
mod refusals;
mod shot;
mod stack;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les clips de la piste, dans l'ordre des segments.
fn clips(timeline: &Timeline) -> Result<Vec<Clip>, Box<dyn StdError>> {
    let mut clips = Vec::new();
    for segment in timeline.segments()? {
        clips.extend(
            timeline
                .clips_at(segment.range.start())
                .map(|(_, clip)| clip.clone()),
        );
    }
    Ok(clips)
}

/// Les fichiers que le compilateur lit : l'index des médias du test, et
/// la police que les calques des fixtures nomment, résolue vers un chemin
/// fixe — un instantané ne dépend pas des polices du poste.
pub(super) struct Files {
    media: MediaIndex,
    fonts: FontIndex,
}

impl Files {
    /// Sur l'index de médias donné.
    pub(in crate::compile) fn on(media: MediaIndex) -> Self {
        Self {
            media,
            fonts: [("DejaVu Sans", "/polices/DejaVuSans.ttf")]
                .into_iter()
                .collect(),
        }
    }

    /// Sur les médias de `timeline`, nommés `a.mp4`, `b.mp4`…
    pub(super) fn of(timeline: &Timeline) -> Result<Self, Box<dyn StdError>> {
        Ok(Self::on(index_for(timeline)?))
    }

    pub(super) fn assets(&self) -> Assets<'_> {
        Assets {
            media: &self.media,
            fonts: &self.fonts,
            effects: crate::EffectBook::none(),
        }
    }
}

/// Le texte du graphe, un nœud par ligne : les `;` du texte de
/// `-filter_complex` sont les seuls sauts de ligne ajoutés, le texte se
/// recompose en les retirant.
pub(super) fn lines(graph: &FilterGraph) -> String {
    graph.to_string().replace(';', ";\n")
}

/// Repose les deux clips de `simple_cut` à `first_at` et `second_at`
/// secondes, sur leur piste.
fn moved(first_at: (i64, u32), second_at: (i64, u32)) -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, ref mut second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    assert!(timeline.remove_clip(second.id).is_some());
    first.position = Timecode::new(first_at.0, first_at.1)?;
    second.position = Timecode::new(second_at.0, second_at.1)?;
    timeline.add_clip(track, first.clone())?;
    timeline.add_clip(track, second.clone())?;
    Ok(timeline)
}

/// `simple_cut` dont le premier clip joue à `num/den`. Plus vite que 1
/// seulement : plus lentement, il s'allongerait sur le second et la
/// timeline refuserait de le reposer.
fn at_speed(num: i64, den: u32) -> Result<Timeline, Box<dyn StdError>> {
    let mut timeline = fixtures::simple_cut()?;
    let [ref mut first, _] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(first.id).is_some());
    first.speed = Ratio::new(num, den)?;
    timeline.add_clip(track, first.clone())?;
    Ok(timeline)
}

#[test]
fn simple_cut_graph_is_the_snapshot() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    insta::assert_snapshot!("simple_cut", lines(&graph));
    Ok(())
}

#[test]
fn simple_cut_window_graph_is_the_snapshot() -> TestResult {
    // La contrepartie exacte du test ci-dessus pour le chemin fenêtré.
    // La convention du crate est que le graphe est fixé à la lettre
    // (`compile.rs`), et les assertions par option ne disent ni le nombre
    // de branches de `concat`, ni la présence de `fps`, `scale`, `pad`,
    // `setpts` : sur un poste sans ffmpeg, c'est tout ce qui garde la
    // forme du graphe d'une fenêtre.
    //
    // `[1, 4)` traverse la coupe de 2 s : une pièce taillée des deux
    // côtés du premier clip, une taillée du second.
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let window = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(3, 1)?)?;
    let graph = compile(&timeline, files.assets(), Some(window), None)?;
    graph.validate()?;
    insta::assert_snapshot!("simple_cut_window", lines(&graph));
    Ok(())
}

#[test]
fn simple_cut_opens_one_file_per_clip_in_track_order() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    assert_eq!(
        graph.inputs,
        [
            Input::File(Path::new("a.mp4").to_path_buf()),
            Input::File(Path::new("b.mp4").to_path_buf()),
        ]
    );
    Ok(())
}

#[test]
fn the_same_media_in_two_clips_is_opened_twice() -> TestResult {
    let mut timeline = fixtures::simple_cut()?;
    let [ref first, ref second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let mut again = second.clone();
    again.media = first.media;
    assert!(timeline.remove_clip(second.id).is_some());
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    timeline.add_clip(track, again)?;
    let files = Files::on(index(&[(first.media, "a.mp4", 0)])?);
    let graph = compile(&timeline, files.assets(), None, None)?;
    assert_eq!(graph.inputs.len(), 2, "une entrée par clip, pas par média");
    Ok(())
}

#[test]
fn gaps_before_and_between_clips_are_black_of_their_duration() -> TestResult {
    // Une seconde de trou devant, un cinquième de seconde entre les deux :
    // une demi-seconde y mettrait la seconde coupe entre deux trames, que
    // la timeline refuse (SV-266).
    let timeline = moved((1, 1), (16, 5))?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    let black: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "color")
        .filter_map(|node| node.args.iter().find(|(key, _)| key == "d"))
        .map(|(_, duration)| duration.as_str())
        .collect();
    assert_eq!(black, ["1", "0.2"]);
    let concat = graph
        .nodes
        .iter()
        .find(|node| node.name == "concat")
        .ok_or("aucun concat")?;
    assert_eq!(concat.inputs.len(), 4, "trou, clip, trou, clip");
    Ok(())
}

#[test]
fn a_clip_whose_source_starts_late_is_trimmed_from_there() -> TestResult {
    // Sur une seule piste, un segment est un clip entier : la source
    // s'écrit de son début à sa fin, ici `[1,5 s ; 4,5 s)`.
    let mut timeline = fixtures::simple_cut()?;
    let [_, ref mut second] = clips(&timeline)?[..] else {
        return Err("deux clips attendus".into());
    };
    let track = timeline.tracks().first().ok_or("aucune piste")?.id();
    assert!(timeline.remove_clip(second.id).is_some());
    second.source = TimeRange::new(Timecode::new(3, 2)?, Timecode::new(3, 1)?)?;
    timeline.add_clip(track, second.clone())?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    // Les `trim` de l'épinglage (`pin.rs`) ne portent pas de borne de
    // source : ce test ne juge que celles-là.
    let trims: Vec<&[(String, String)]> = graph
        .nodes
        .iter()
        .filter(|node| node.name == "trim")
        .map(|node| node.args.as_slice())
        .filter(|args| args.iter().any(|(key, _)| key == "start"))
        .collect();
    let arg = |key: &str, value: &str| (key.to_owned(), value.to_owned());
    assert_eq!(
        trims,
        [
            &[arg("start", "0"), arg("end", "2")][..],
            &[arg("start", "1.5"), arg("end", "4.5")][..],
        ]
    );
    Ok(())
}

#[test]
fn a_single_clip_still_goes_through_concat() -> TestResult {
    let timeline = fixtures::large(1)?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    let concat = graph
        .nodes
        .iter()
        .find(|node| node.name == "concat")
        .ok_or("aucun concat")?;
    assert_eq!(concat.args[0], ("n".to_owned(), "1".to_owned()));
    Ok(())
}

#[test]
fn a_clip_at_double_speed_keeps_its_source_and_halves_the_place_it_takes() -> TestResult {
    // Le premier clip garde ses deux secondes de source et ne tient plus
    // qu'une seconde de piste : la seconde qu'il libère devient un trou
    // devant le second clip, que rien n'a déplacé.
    let timeline = at_speed(2, 1)?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    insta::assert_snapshot!("double_speed", lines(&graph));
    Ok(())
}

#[test]
fn text_layers_graph_is_the_snapshot() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, None)?;
    graph.validate()?;
    insta::assert_snapshot!("text_layers", lines(&graph));
    Ok(())
}
