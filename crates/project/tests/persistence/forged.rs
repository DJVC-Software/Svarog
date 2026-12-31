//! Le projet forgé à la main sur lequel les épreuves nommées se mesurent, et
//! la chirurgie de texte qu'elles lui font subir.
//!
//! Il est bâti par l'API publique seule, comme les cas tirés, mais il est
//! fixe : chaque fait que `known.rs` et `limits.rs` épinglent porte sur un
//! octet nommé de son texte canonique, et un tirage ne garantirait pas
//! qu'il soit là. Il porte, en base 48 000 : deux clips adjacents dont les
//! positions et les sources s'écrivent non réduites, un fondu sur leur
//! coupe, une seconde piste à vitesse `3/2` liée à la première, une piste
//! texte avec un calque, deux marqueurs **au même instant en deux
//! graphies** — `48000/48000` et `1/1` —, une note vide et une note
//! absente, et une région.

use std::error::Error as StdError;

use svarog_project::{Project, ProjectMeta};
use svarog_timeline::{
    Clip, Error, FrameRate, Marker, MarkerColor, MediaRef, Ratio, Region, RegionKind, TextLayer,
    TimeRange, Timecode, Timeline, TimelineSettings, TrackKind, Transition, TransitionKind,
};

use crate::assemble::base;
use crate::dress::style;

/// `n / d` porté dans la base `den` : la seule fabrique du domaine qui rende
/// une fraction non réduite, puisque `Timecode::new` divise par le PGCD.
fn at(n: i64, d: u32, den: u32) -> Result<Timecode, Error> {
    Timecode::new(n, d)?.rescale(base(den)?)
}

fn meta() -> ProjectMeta {
    ProjectMeta {
        name: "Mesure « SV-120 » \\ é".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_001,
        app_version: "0.0.0".to_owned(),
    }
}

/// Le texte canonique du projet forgé : le point de départ de chaque
/// épreuve nommée.
pub(crate) fn canonical() -> Result<String, Box<dyn StdError>> {
    Ok(unreduced_project()?.to_json()?)
}

/// Le projet forgé. Ce que les épreuves nommées assertent de lui : son texte
/// porte les quatre graphies non réduites qu'énumère `known.rs`, `validate()`
/// n'en dit rien, et son aller-retour **en mémoire** est identique à l'octet.
/// Combien de fractions non réduites il porte en tout n'a pas été relevé, et
/// aucun projet forgé ne passe par le fichier — seuls les cas tirés empruntent
/// `oracle::through_file` (P3).
pub(crate) fn unreduced_project() -> Result<Project, Error> {
    let settings = TimelineSettings::new(base(48_000)?, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let media = MediaRef {
        id: timeline.fresh()?,
        duration: Timecode::new(10, 1)?,
        has_video: true,
        audio_channels: 2,
        frame_rate: Some(FrameRate::FPS_25),
    };
    let first = cut_track(&mut timeline, &media)?;
    let fast = fast_track(&mut timeline, &media)?;
    timeline.link(&[first, fast])?;
    text_track(&mut timeline)?;
    annotate(&mut timeline)?;
    Ok(Project::new(meta(), timeline))
}

/// Deux clips de 2 s bout à bout et un fondu d'une seconde sur leur coupe,
/// laquelle s'écrit `96000/48000` et non `2/1` : le fondu est ce que le
/// texte porte de plus fragile, sa clé étant un instant.
fn cut_track(timeline: &mut Timeline, media: &MediaRef) -> Result<svarog_timeline::ClipId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let two = at(2, 1, 48_000)?;
    let source = TimeRange::new(at(0, 1, 48_000)?, two)?;
    let first = Clip::new(timeline.fresh()?, media, source, at(0, 1, 48_000)?)?;
    let first_id = first.id;
    timeline.add_clip(track, first)?;
    let second = Clip::new(timeline.fresh()?, media, source, two)?;
    timeline.add_clip(track, second)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: at(1, 1, 48_000)?,
    };
    let handle = timeline.track_mut(track).ok_or(Error::ZeroDenominator)?;
    handle.set_transition(two, fade)?;
    Ok(first_id)
}

/// Une piste dont le clip porte une vitesse `3/2` et n'est pas activé :
/// l'axe des rationnels de `Clip::speed`, que `known.rs` éprouve à part.
/// Trois secondes de source pour deux de timeline : deux secondes en
/// dureraient `4/3`, 33,3 trames à 25 i/s, une fin que `add_clip` refuse
/// depuis SV-266.
fn fast_track(timeline: &mut Timeline, media: &MediaRef) -> Result<svarog_timeline::ClipId, Error> {
    let track = timeline.add_track(TrackKind::Video, "V2")?;
    let source = TimeRange::new(at(0, 1, 48_000)?, at(3, 1, 48_000)?)?;
    let mut clip = Clip::new(timeline.fresh()?, media, source, at(0, 1, 48_000)?)?;
    clip.speed = Ratio::new(3, 2)?;
    clip.enabled = false;
    let id = clip.id;
    timeline.add_clip(track, clip)?;
    Ok(id)
}

/// Un calque de dix trames à partir d'une seconde : une demi-seconde, 12,5
/// trames à 25 i/s, est une fin que `add_layer` refuse depuis SV-266.
fn text_track(timeline: &mut Timeline) -> Result<(), Error> {
    let track = timeline.add_track(TrackKind::Text, "T1")?;
    let layer = TextLayer::new(
        timeline.fresh()?,
        TimeRange::new(at(1, 1, 48_000)?, at(2, 5, 48_000)?)?,
        "Titre « é » \\ fin",
        style(),
    )?;
    timeline.add_layer(track, layer)
}

/// Deux marqueurs au même instant en deux graphies, une note vide et une
/// note absente, et une région. C'est le couple de marqueurs qui prouve que
/// le texte canonique d'un projet n'est pas unique (`limits.rs`).
fn annotate(timeline: &mut Timeline) -> Result<(), Error> {
    let id = timeline.fresh()?;
    timeline.markers_mut().insert(Marker {
        id,
        at: at(1, 1, 48_000)?,
        label: "repère".to_owned(),
        color: MarkerColor::Red,
        note: Some(String::new()),
    })?;
    let id = timeline.fresh()?;
    timeline.markers_mut().insert(Marker {
        id,
        at: Timecode::new(1, 1)?,
        label: String::new(),
        color: MarkerColor::White,
        note: None,
    })?;
    let id = timeline.fresh()?;
    timeline.regions_mut().insert(Region {
        id,
        range: TimeRange::new(at(0, 1, 48_000)?, at(3, 2, 48_000)?)?,
        label: "chapitre".to_owned(),
        kind: RegionKind::Chapter,
    })?;
    Ok(())
}

/// Le texte sans la première ligne qui contient `needle`, la virgule de la
/// ligne précédente rattrapée si la ligne retirée était la dernière de son
/// objet. `None` : le motif n'y est pas, et l'épreuve doit le dire plutôt
/// que de passer sur un texte qu'elle n'a pas modifié.
pub(crate) fn drop_line(text: &str, needle: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let found = lines.iter().position(|line| line.contains(needle))?;
    let trailing = lines[found].trim_end().ends_with(',');
    lines.remove(found);
    // La virgule ne s'écrase pas en place : `stripped` emprunte encore
    // `lines`, d'où le détour par une valeur.
    if !trailing
        && found > 0
        && let Some(stripped) = lines[found - 1].trim_end().strip_suffix(',')
    {
        let without_comma = stripped.to_owned();
        lines[found - 1] = without_comma;
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

/// Le texte avec `"next": n` à la place du générateur écrit.
pub(crate) fn replace_next(text: &str, next: u64) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let found = lines
        .iter()
        .position(|line| line.trim_start().starts_with("\"next\":"))?;
    let indent = " ".repeat(lines[found].len() - lines[found].trim_start().len());
    lines[found] = format!("{indent}\"next\": {next}");
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}
