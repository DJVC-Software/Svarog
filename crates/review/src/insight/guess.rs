//! Les étiquettes devinées d'un post (SV-438), par les règles d'indices
//! du catalogue : l'accroche dans l'ouverture, le reste dans tout le
//! texte.

use svarog_timeline::{Haystack, guess_by_cues};

use super::archive::{Archive, Entry as Kept};
use super::catalog::{Catalog, Entry};
use super::labels::{Axis, Label, Tags};

/// Ce qu'un post dit : son texte, et le texte des trois premières
/// secondes de sa vidéo quand on le connaît.
pub(crate) struct Said<'a> {
    pub text: &'a str,
    pub opening: &'a str,
}

/// Les étiquettes que les indices du catalogue, avec la niche `niche`,
/// désignent pour `said`.
pub(crate) fn guess(catalog: &Catalog, niche: Option<&str>, said: &Said<'_>) -> Tags {
    let opening = Haystack::opening(said.opening, said.text);
    let whole = Haystack::new(&format!("{} {}", said.opening, said.text));
    let pick = |entries: &[Entry]| {
        let entries: Vec<(&Entry, &_)> = entries.iter().map(|e| (e, &e.cues)).collect();
        guess_by_cues(&entries, &whole).map(|entry| entry.id.clone())
    };
    let hooks: Vec<(&Entry, &_)> = (catalog.hooks_of(niche).into_iter())
        .map(|entry| (entry, &entry.cues))
        .collect();
    let mut tags = Tags::default();
    tags.set(
        Axis::Hook,
        guess_by_cues(&hooks, &opening).map(|entry| entry.id.clone()),
    );
    tags.set(Axis::Format, pick(&catalog.formats));
    tags.set(Axis::Tone, pick(&catalog.tones));
    tags.set(Axis::Cta, pick(&catalog.ctas));
    tags.set(Axis::Structure, pick(&catalog.structures));
    tags.set(Axis::Topic, topic(catalog, niche, &whole));
    tags
}

/// Les étiquettes retenues d'un post, axe par axe, avec leur source.
pub(crate) fn resolved(archive: &Archive, catalog: &Catalog, entry: &Kept) -> Vec<(Axis, Label)> {
    let niche = archive
        .labels
        .niches
        .get(&entry.post.account)
        .map(String::as_str);
    let opening = archive
        .video_of(&entry.key)
        .map_or("", |video| video.opening.as_str());
    let said = Said {
        text: &entry.post.sheet.text,
        opening,
    };
    let guessed = guess(catalog, niche, &said);
    Axis::ALL
        .into_iter()
        .filter_map(|axis| Some((axis, archive.labels.resolve(&entry.key, axis, &guessed)?)))
        .collect()
}

/// Le sujet de la niche dont le plus de mots se trouvent dans le texte.
fn topic(catalog: &Catalog, niche: Option<&str>, text: &Haystack) -> Option<String> {
    let topics = catalog.niche(niche)?.topics.iter();
    let scored = topics.map(|topic| (topic, text.count(&topic.words)));
    let best =
        scored
            .filter(|(_, found)| *found > 0)
            .fold(None, |best, (topic, found)| match best {
                Some((_, top)) if top >= found => best,
                _ => Some((topic, found)),
            });
    best.map(|(topic, _)| topic.id.clone())
}
