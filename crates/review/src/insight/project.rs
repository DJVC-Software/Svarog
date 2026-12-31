//! Ce qu'une vidéo contient, lu dans le texte de son `.svarog` (SV-435) :
//! durée, plans et cadence des coupes, texte des trois premières
//! secondes, sous-titres, musique, part de voix, format.
//!
//! **Une lecture tolérante** : le texte est parcouru en JSON brut, sans
//! les types du projet, que la fenêtre ne prend pas (SV-240). Un champ
//! absent ou d'une autre forme laisse sa mesure vide sans perdre les
//! autres, et un schéma futur se lit tant qu'il garde les noms
//! d'aujourd'hui (ADR 0005 : `timeline.tracks[].clips[]`, `layers[]`,
//! temps rationnels `"num/den"`). Les secondes sont des `f64` : elles ne
//! servent qu'à des statistiques et à l'affichage, jamais au montage.

mod moments;
mod opening;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use svarog_timeline::{MomentKind, is_music_track, is_voice_track};

/// Le cadre d'une vidéo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Frame {
    Vertical,
    Horizontal,
    Square,
    #[default]
    Unknown,
}

/// Ce que la vidéo d'un projet contient.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Video {
    /// Le `.svarog` lu.
    pub project: PathBuf,
    /// La série : le dossier du projet.
    pub series: String,
    pub seconds: f64,
    /// Les plans : les clips actifs des pistes vidéo.
    pub shots: u32,
    pub cuts_per_minute: f64,
    /// Titres et sous-titres qui commencent dans les trois premières
    /// secondes.
    pub opening: String,
    /// Une piste de voix parle avant trois secondes (SV-460) ; rien sans
    /// piste de voix, ou pour une vidéo lue avant que Svarog le mesure.
    pub opening_voice: Option<bool>,
    /// Un plan commence entre le début et trois secondes (SV-460).
    pub opening_cut: Option<bool>,
    pub subtitles: bool,
    /// Le fichier de la musique, sans son extension.
    pub music: Option<String>,
    /// Son tempo, quand le projet le porte (SV-432).
    pub tempo: Option<f64>,
    /// La part de la durée où une piste de voix parle, de 0 à 1.
    pub voice: Option<f64>,
    pub frame: Frame,
    /// Les coupes, titres, musiques et silences, en secondes depuis le
    /// début (SV-464) ; vide pour une vidéo lue avant que Svarog les
    /// relève.
    pub moments: Vec<(f64, MomentKind)>,
}

/// Un clip ou un calque : où il commence et combien il dure, en
/// secondes.
struct Span {
    start: f64,
    length: f64,
}

/// La vidéo que décrit `bytes`, le texte d'un `.svarog` ; rien s'il n'est
/// pas un projet.
pub(crate) fn video(bytes: &[u8]) -> Option<Video> {
    let root: Value = serde_json::from_slice(bytes).ok()?;
    let tracks = root.pointer("/timeline/tracks")?.as_array()?;
    let seconds = tracks.iter().flat_map(spans).map(|s| s.start + s.length);
    let seconds = seconds.fold(0.0, f64::max);
    let shots = tracks
        .iter()
        .filter(|track| kind(track) == "Video")
        .flat_map(|track| clips(track).filter(|clip| enabled(clip)))
        .count();
    let shots = u32::try_from(shots).unwrap_or(u32::MAX);
    let minutes = seconds / 60.0;
    let cuts = if minutes > 0.0 {
        f64::from(shots.saturating_sub(1)) / minutes
    } else {
        0.0
    };
    let (music, tempo) = music(&root, tracks);
    let opened = opening::opening(tracks);
    Some(Video {
        seconds,
        shots,
        cuts_per_minute: cuts,
        opening: opened.text,
        opening_voice: opened.voice,
        opening_cut: Some(opened.cut),
        subtitles: subtitles(&root, tracks),
        music,
        tempo,
        voice: voice(tracks, seconds),
        frame: frame(&root),
        moments: moments::moments(tracks),
        ..Video::default()
    })
}

/// La nature d'une piste : `Video`, `Audio`, `Subtitle` ou `Text`.
fn kind(track: &Value) -> &str {
    track["kind"].as_str().unwrap_or_default()
}

/// Le nom d'une piste, en minuscules.
fn name(track: &Value) -> String {
    track["name"].as_str().unwrap_or_default().to_lowercase()
}

fn clips(track: &Value) -> impl Iterator<Item = &Value> {
    track["clips"].as_array().into_iter().flatten()
}

fn layers(track: &Value) -> impl Iterator<Item = &Value> {
    track["layers"].as_array().into_iter().flatten()
}

/// Un clip désactivé ne se voit pas ; un clip sans le champ, si.
fn enabled(clip: &Value) -> bool {
    clip["enabled"].as_bool().unwrap_or(true)
}

/// Un temps rationnel `"num/den"`, en secondes.
fn seconds(value: &Value) -> Option<f64> {
    let text = value.as_str()?;
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let (num, den) = (
        num.trim().parse::<f64>().ok()?,
        den.trim().parse::<f64>().ok()?,
    );
    (den != 0.0).then(|| num / den)
}

/// Où commence un clip et combien il dure, sa vitesse comprise.
fn clip_span(clip: &Value) -> Option<Span> {
    let start = seconds(&clip["position"])?;
    let length = seconds(&clip["source"]["duration"])?;
    let speed = seconds(&clip["speed"]).filter(|speed| *speed > 0.0);
    Some(Span {
        start,
        length: length / speed.unwrap_or(1.0),
    })
}

/// Où commence un calque et combien il dure.
fn layer_span(layer: &Value) -> Option<Span> {
    Some(Span {
        start: seconds(&layer["range"]["start"])?,
        length: seconds(&layer["range"]["duration"])?,
    })
}

/// Ce qu'occupent les clips actifs et les calques d'une piste.
fn spans(track: &Value) -> Vec<Span> {
    let clips = clips(track)
        .filter(|clip| enabled(clip))
        .filter_map(clip_span);
    clips.chain(layers(track).filter_map(layer_span)).collect()
}

/// Des sous-titres : une piste de sous-titres non vide, ou un réglage de
/// sous-titres dans le projet.
fn subtitles(root: &Value, tracks: &[Value]) -> bool {
    let track = tracks
        .iter()
        .any(|track| kind(track) == "Subtitle" && !spans(track).is_empty());
    let set = root["subtitles"]
        .as_object()
        .is_some_and(|set| !set.is_empty());
    track || set
}

/// Vrai si une piste son porte la musique, d'après son nom : la règle
/// des gestes (`svarog_timeline::is_music_track`).
fn is_music(track: &Value) -> bool {
    kind(track) == "Audio" && is_music_track(&name(track))
}

/// Le fichier de la musique, sans extension, et son tempo s'il est écrit
/// sur le clip ou sur le média.
fn music(root: &Value, tracks: &[Value]) -> (Option<String>, Option<f64>) {
    let found = tracks
        .iter()
        .filter(|track| is_music(track))
        .find_map(|track| Some((track, clips(track).next()?)));
    let Some((track, clip)) = found else {
        return (None, None);
    };
    let id = clip["media"].to_string();
    let entry = root.pointer(&format!("/media/entries/{}", id.trim_matches('"')));
    let path = entry.and_then(|entry| entry["path"].as_str());
    let stem = path.map(|path| {
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        file.rsplit_once('.')
            .map_or(file, |(stem, _)| stem)
            .to_owned()
    });
    let tempo = ["tempo", "bpm"].iter().find_map(|field| {
        clip[*field]
            .as_f64()
            .or_else(|| entry.and_then(|entry| entry[*field].as_f64()))
    });
    // Sans chemin lisible, le nom de la piste dit encore qu'il y a une
    // musique.
    (
        stem.or_else(|| track["name"].as_str().map(str::to_owned)),
        tempo,
    )
}

/// Vrai pour une piste son de voix, d'après son nom : la règle de
/// l'ouverture (`svarog_timeline::is_voice_track`).
fn is_voice(track: &Value) -> bool {
    kind(track) == "Audio" && is_voice_track(track["name"].as_str().unwrap_or_default())
}

/// La part de la durée que couvrent les pistes son nommées voix.
fn voice(tracks: &[Value], seconds: f64) -> Option<f64> {
    let voices: Vec<&Value> = tracks.iter().filter(|track| is_voice(track)).collect();
    if voices.is_empty() || seconds <= 0.0 {
        return None;
    }
    let spoken: f64 = voices
        .iter()
        .flat_map(|track| spans(track))
        .map(|s| s.length)
        .sum();
    Some((spoken / seconds).min(1.0))
}

/// Le cadre, d'après la résolution de la timeline.
fn frame(root: &Value) -> Frame {
    let size = root
        .pointer("/timeline/settings/resolution")
        .and_then(Value::as_array);
    let edge = |rank: usize| size.and_then(|size| size.get(rank)?.as_u64());
    match (edge(0), edge(1)) {
        (Some(width), Some(height)) if width < height => Frame::Vertical,
        (Some(width), Some(height)) if width > height => Frame::Horizontal,
        (Some(_), Some(_)) => Frame::Square,
        _ => Frame::Unknown,
    }
}
