//! Les coupes que « Couper les silences » propose sur la scène montrée :
//! les silences de la source du clip, portés en temps de piste, et les
//! mots parasites des sous-titres lus.
//!
//! **Une marge autour de chaque silence** ([`MARGIN`], SV-305) : la fin
//! d'un mot et l'attaque du suivant restent, la coupe ne mange pas les
//! consonnes. **Chaque coupe tombe sur des trames**, rétrécie vers
//! l'intérieur : `extract` refuse un intervalle hors de la grille, et
//! l'arrondir vers l'extérieur rognerait un mot.
//!
//! **Un mot parasite est une réplique entière** (« euh », « heu »…) : ce
//! que `subtitles_set { words }` écrit, une réplique par mot. Une réplique
//! de plusieurs mots ne dit pas où le sien commence, et n'est pas coupée.
//! La liste est française (SV-305) ; la liste éditable par projet n'est
//! pas encore là.

use svarog_timeline::{FrameRate, TimeRange, Timecode};

use super::Hushed;
use crate::domain::scene::{Block, Scene};
use crate::domain::subtitles::Subtitles;

/// Ce qui reste de part et d'autre d'un silence coupé, en secondes
/// (`num`, `den`).
const MARGIN: (i64, u32) = (1, 10);

/// Les hésitations du français, lettres répétées réduites à une :
/// « euuuh » se lit « euh », « hmmm » se lit « hm ».
const FILLERS: [&str; 7] = ["euh", "heu", "hum", "hm", "mh", "bah", "ben"];

/// Pourquoi une coupe est proposée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Un silence de la voix.
    Silence,
    /// Un mot parasite, tel que la réplique l'écrit.
    Filler(String),
}

/// Une coupe proposée, en temps de piste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Ce qui serait retiré, sur des trames.
    pub span: TimeRange,
    /// Pourquoi.
    pub reason: Reason,
}

/// Les coupes de `hushed` sur `scene` — les silences d'au moins
/// `shortest` en temps de piste, puis les mots parasites de `subtitles`
/// que le clip joue —, dans l'ordre, sans recouvrement. Aucune si la
/// scène ne porte plus le clip, ou s'il joue sa source à l'envers.
#[must_use]
pub fn proposals(
    scene: &Scene,
    hushed: &Hushed,
    subtitles: Option<&Subtitles>,
    shortest: Timecode,
) -> Vec<Proposal> {
    let rate = scene.frame_rate();
    let Some(block) = clip(scene, hushed).filter(|block| !block.reverse) else {
        return Vec::new();
    };
    let silences = hushed
        .silences
        .iter()
        .filter_map(|silence| on_track(block, *silence))
        .filter(|silence| silence.duration() >= shortest)
        .filter_map(|silence| narrowed(silence, rate))
        .map(|span| Proposal {
            span,
            reason: Reason::Silence,
        });
    let cues = subtitles.map_or(&[][..], Subtitles::cues);
    let fillers = cues.iter().filter_map(|cue| {
        let word = filler(&cue.text)?;
        let span = inward(within(cue.span, block.span)?, rate)?;
        Some(Proposal {
            span,
            reason: Reason::Filler(word),
        })
    });
    apart(silences.chain(fillers).collect())
}

/// Le clip de `hushed` dans `scene`.
fn clip<'s>(scene: &'s Scene, hushed: &Hushed) -> Option<&'s Block> {
    let mut clips = scene.lanes().iter().flat_map(|lane| lane.clips.items());
    clips.find(|block| block.id == hushed.clip)
}

/// La part `part` de la source, en temps du média, là où le clip la joue
/// sur sa piste ; `None` s'il n'en joue rien.
fn on_track(block: &Block, part: TimeRange) -> Option<TimeRange> {
    let source = block.source?;
    let start = part.start().max(source.start());
    let end = part.end().min(source.end());
    let played = |at: Timecode| {
        let offset = at.checked_sub(source.start()).ok()?;
        let offset = match block.speed {
            Some(speed) => offset.checked_div(speed).ok()?,
            None => offset,
        };
        block.span.start().checked_add(offset).ok()
    };
    let (start, end) = (played(start)?, played(end)?);
    within(between(start, end)?, block.span)
}

/// `silence` moins sa marge de chaque côté, sur des trames.
fn narrowed(silence: TimeRange, rate: FrameRate) -> Option<TimeRange> {
    let margin = Timecode::new(MARGIN.0, MARGIN.1).ok()?;
    let start = silence.start().checked_add(margin).ok()?;
    let end = silence.end().checked_sub(margin).ok()?;
    inward(between(start, end)?, rate)
}

/// La plus grande suite de trames entières que `range` contient.
fn inward(range: TimeRange, rate: FrameRate) -> Option<TimeRange> {
    let mut first = range.start().frame_containing(rate).ok()?;
    if Timecode::from_frames(first, rate).ok()? < range.start() {
        first += 1;
    }
    let last = range.end().frame_containing(rate).ok()?;
    let start = Timecode::from_frames(first, rate).ok()?;
    between(start, Timecode::from_frames(last, rate).ok()?)
}

/// Ce que `range` a dans `bounds`.
fn within(range: TimeRange, bounds: TimeRange) -> Option<TimeRange> {
    between(
        range.start().max(bounds.start()),
        range.end().min(bounds.end()),
    )
}

/// `[start, end)`, s'il n'est pas vide.
fn between(start: Timecode, end: Timecode) -> Option<TimeRange> {
    TimeRange::new(start, end.checked_sub(start).ok()?).ok()
}

/// La réplique `text` telle qu'elle s'écrit, si c'est un mot parasite.
fn filler(text: &str) -> Option<String> {
    let mut letters: Vec<char> = text
        .chars()
        .filter(|letter| letter.is_alphabetic())
        .flat_map(char::to_lowercase)
        .collect();
    letters.dedup();
    let word: String = letters.into_iter().collect();
    FILLERS
        .contains(&word.as_str())
        .then(|| text.trim().to_owned())
}

/// `proposals` dans l'ordre, chacune qui recouvre une précédente écartée :
/// un lot d'`extract` ne retire pas deux fois le même instant.
fn apart(mut proposals: Vec<Proposal>) -> Vec<Proposal> {
    proposals.sort_by_key(|proposal| proposal.span.start());
    let mut kept: Vec<Proposal> = Vec::with_capacity(proposals.len());
    for proposal in proposals {
        let free = kept
            .last()
            .is_none_or(|last| last.span.end() <= proposal.span.start());
        if free {
            kept.push(proposal);
        }
    }
    kept
}
