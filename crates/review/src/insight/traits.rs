//! Les posts gardés réduits à leurs facteurs (SV-436) : l'instant à
//! Paris, le texte, les hashtags, ce que la vidéo contient quand le post
//! vient de Svarog, et les étiquettes retenues (main, agent, indices).

use std::collections::BTreeSet;

use super::archive::{Archive, Entry};
use super::catalog::Catalog;
use super::engine::bands::{CUTS, DURATIONS, band};
use super::engine::clock::{BANDS, DAYS, place};
use super::engine::{Factor, Maturity, Reading, Sample, Seen, Trace, Trait};
use super::guess::resolved;
use super::labels::Axis;
use super::project::Video;
use crate::buffer::{Account, Media};

/// Les mots gardés d'un texte, au plus.
const WORDS: usize = 30;
/// Les mots trop communs pour dire quoi que ce soit, d'au moins cinq
/// lettres (les plus courts ne sont pas gardés).
const COMMON: [&str; 40] = [
    "alors", "avant", "après", "aussi", "avoir", "comme", "cette", "celle", "celui", "encore",
    "faire", "leurs", "notre", "votre", "quand", "toute", "toutes", "parce", "depuis", "entre",
    "juste", "jamais", "rien", "quoi", "there", "their", "about", "which", "would", "these",
    "those", "where", "while", "after", "before", "other", "could", "should", "really", "every",
];

/// Les posts de `archive`, sur les comptes `accounts`, étiquetés avec
/// `catalog`.
pub(crate) fn samples(archive: &Archive, accounts: &[Account], catalog: &Catalog) -> Vec<Sample> {
    archive
        .entries
        .iter()
        .map(|entry| {
            let post = &entry.post;
            let network = accounts
                .iter()
                .find(|account| account.id == post.account)
                .map(|account| account.network.clone())
                .unwrap_or_default();
            let niche = archive.labels.niches.get(&post.account).cloned();
            let video = archive.video_of(&entry.key);
            Sample {
                key: entry.key.clone(),
                account: post.account.clone(),
                network,
                at: post.at,
                views: post.harvest.views,
                readings: entry
                    .points
                    .iter()
                    .map(|point| Reading {
                        at: point.at,
                        views: point.views,
                    })
                    .collect(),
                week: None,
                maturity: Maturity::default(),
                forecast: None,
                engagement: post.harvest.engagement(),
                relative: None,
                seen: seen(archive, &entry.key, video),
                trace: trace(archive, &entry.key, video),
                traits: traits(archive, catalog, entry, video),
                niche,
            }
        })
        .collect()
}

/// Ce que l'export du post dit, en nombres, sa vidéo connue (SV-460).
fn seen(archive: &Archive, key: &str, video: Option<&Video>) -> Seen {
    archive
        .watch
        .get(key)
        .map(|watch| watch.seen(video.map(|video| video.seconds)))
        .unwrap_or_default()
}

/// Les facteurs d'un post, sa niche et sa vidéo connues.
fn traits(
    archive: &Archive,
    catalog: &Catalog,
    entry: &Entry,
    video: Option<&Video>,
) -> Vec<Trait> {
    let mut traits = Vec::new();
    let mut put = |factor, level: String| traits.push(Trait { factor, level });
    let (day, band) = place(entry.post.at);
    put(Factor::Weekday, DAYS[day].to_owned());
    put(Factor::Hour, BANDS[band].to_owned());
    put(Factor::Slot, format!("{} {}", DAYS[day], BANDS[band]));
    let sheet = &entry.post.sheet;
    if let Some(media) = media(sheet.media) {
        put(Factor::Media, media.to_owned());
    }
    if !sheet.id.is_empty() || !sheet.text.is_empty() {
        put(
            Factor::Length,
            length(sheet.text.chars().count()).to_owned(),
        );
        let tags = sheet.hashtags();
        put(Factor::HashtagCount, hashtag_count(tags.len()).to_owned());
        for tag in tags {
            put(Factor::Hashtag, format!("#{tag}"));
        }
        for word in words(&sheet.text) {
            put(Factor::Word, word);
        }
    }
    if let Some(video) = video {
        video_traits(video, &mut put);
    }
    if let Some(watch) = archive.watch.get(&entry.key) {
        watch.traits(entry.post.harvest.views, &mut put);
    }
    for (axis, label) in resolved(archive, catalog, entry) {
        put(factor_of(axis), label.id);
    }
    traits
}

/// Ce que la vidéo d'un post publié depuis Svarog ajoute.
fn video_traits(video: &Video, put: &mut impl FnMut(Factor, String)) {
    put(Factor::Duration, duration(video.seconds).to_owned());
    put(Factor::Cuts, cuts(video.cuts_per_minute).to_owned());
    let with = |yes: bool| if yes { "avec" } else { "sans" }.to_owned();
    put(Factor::Subtitles, with(video.subtitles));
    put(Factor::Music, with(video.music.is_some()));
    if !video.series.is_empty() {
        put(Factor::Series, video.series.clone());
    }
    put(Factor::OpeningText, with(!video.opening.trim().is_empty()));
    if let Some(voice) = video.opening_voice {
        put(Factor::OpeningVoice, with(voice));
    }
    if let Some(cut) = video.opening_cut {
        put(Factor::OpeningCut, with(cut));
    }
}

const fn factor_of(axis: Axis) -> Factor {
    match axis {
        Axis::Hook => Factor::Hook,
        Axis::Format => Factor::Format,
        Axis::Tone => Factor::Tone,
        Axis::Cta => Factor::Cta,
        Axis::Structure => Factor::Structure,
        Axis::Topic => Factor::Topic,
    }
}

const fn media(media: Media) -> Option<&'static str> {
    match media {
        Media::Video => Some("vidéo"),
        Media::Image => Some("image"),
        Media::Text => Some("texte"),
        Media::Unknown => None,
    }
}

/// La tranche de durée d'une vidéo de `seconds` (`engine/bands.rs`).
pub(crate) fn duration(seconds: f64) -> &'static str {
    band(&DURATIONS, seconds)
}

fn cuts(per_minute: f64) -> &'static str {
    band(&CUTS, per_minute)
}

const fn length(chars: usize) -> &'static str {
    match chars {
        0..80 => "court (moins de 80 caractères)",
        80..300 => "moyen (80 à 300 caractères)",
        _ => "long (plus de 300 caractères)",
    }
}

const fn hashtag_count(count: usize) -> &'static str {
    match count {
        0 => "aucun",
        1..=3 => "1 à 3",
        4..=7 => "4 à 7",
        _ => "8 et plus",
    }
}

/// Les mots d'au moins cinq lettres d'un texte, hors hashtags et mots
/// communs, en minuscules, une fois chacun.
fn words(text: &str) -> Vec<String> {
    let mut kept = BTreeSet::new();
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '#') {
        if word.starts_with('#') || word.chars().count() < 5 {
            continue;
        }
        let word = word.to_lowercase();
        if word.chars().all(char::is_alphabetic) && !COMMON.contains(&word.as_str()) {
            kept.insert(word);
        }
    }
    kept.into_iter().take(WORDS).collect()
}

/// La courbe importée du post `key` et les gestes de sa vidéo (SV-464).
fn trace(archive: &Archive, key: &str, video: Option<&Video>) -> Option<Trace> {
    Some(Trace {
        curve: archive.curves.get(key)?.clone(),
        moments: video.map(|video| video.moments.clone()).unwrap_or_default(),
    })
}
