//! Le niveau de chaque facteur que porte le brouillon, lu dans le banc de
//! son réseau ; « inconnu », la moyenne du réseau, quand rien ne le dit.
//!
//! **L'accroche** (SV-480) se devine comme Diffusion la devine sur un
//! post publié : les indices des accroches du banc, cherchés dans le
//! texte des trois premières secondes puis la première ligne de la
//! légende (`svarog_timeline::Haystack::opening`). Une accroche sans
//! colonne prend celle des accroches rares ; aucune accroche devinée,
//! celle des posts qui n'en ont pas.

use svarog_timeline::{Haystack, guess_by_cues};

use super::bench::{Bench, Knob, Level};
use super::draft::Draft;
use super::slot::Slot;

/// Ce que l'on sait du brouillon : le montage, et ce que l'auteur dit.
pub(super) struct Said<'a> {
    pub(super) draft: &'a Draft,
    pub(super) caption: &'a str,
    pub(super) slot: Option<Slot>,
}

/// Le niveau de `knob` du banc `bench` que porte le brouillon `said`.
pub(super) fn chosen<'a>(bench: &Bench, knob: &'a Knob, said: &Said<'_>) -> Option<&'a Level> {
    let levels = &knob.levels;
    let draft = said.draft;
    let inside = |value: f64| levels.iter().find(|level| within(level, value));
    let either = |value: bool| levels.iter().find(|level| level.value == Some(value));
    let opening = &draft.opening;
    let found = match knob.knob.as_str() {
        "duration" => inside(draft.seconds),
        "cuts" => inside(draft.cuts),
        "subtitles" => either(draft.subtitles),
        "music" => either(draft.music),
        "opening_text" => either(!opening.text.trim().is_empty()),
        "opening_voice" => opening.voice.and_then(either),
        "opening_cut" => either(opening.cut),
        "hook" => hooked(bench, levels, said),
        "slot" => said.slot.and_then(|slot| {
            (levels.iter())
                .find(|level| level.day == Some(slot.day) && within(level, f64::from(slot.hour)))
        }),
        "series" => (levels.iter())
            .find(|level| level.name.is_some() && level.name == draft.series)
            .or_else(|| levels.iter().find(|level| level.rest)),
        _ => None,
    };
    found.or_else(|| levels.iter().find(|level| level.unknown()))
}

/// Vrai si `value` tombe dans la tranche de `level`.
fn within(level: &Level, value: f64) -> bool {
    level.min.is_some_and(|min| value >= min) && level.max.is_none_or(|max| value < max)
}

/// Le niveau de l'accroche que l'ouverture de `said` désigne.
fn hooked<'a>(bench: &Bench, levels: &'a [Level], said: &Said<'_>) -> Option<&'a Level> {
    match guessed(bench, said) {
        Some(id) => (levels.iter())
            .find(|level| level.name.as_deref() == Some(id))
            .or_else(|| levels.iter().find(|level| level.rest)),
        None => levels.iter().find(|level| level.absent),
    }
}

/// L'accroche du banc que l'ouverture de `said` désigne.
pub(super) fn guessed<'a>(bench: &'a Bench, said: &Said<'_>) -> Option<&'a str> {
    let entries: Vec<(&String, &_)> = (bench.hooks.iter())
        .map(|hook| (&hook.id, &hook.cues))
        .collect();
    let text = Haystack::opening(&said.draft.opening.text, said.caption);
    guess_by_cues(&entries, &text).map(String::as_str)
}

/// Le nom d'une accroche `id` du banc ; l'identifiant même s'il n'y est
/// pas.
pub(super) fn hook_name<'a>(bench: &'a Bench, id: &'a str) -> &'a str {
    (bench.hooks.iter())
        .find(|hook| hook.id == id)
        .map_or(id, |hook| hook.name.as_str())
}
