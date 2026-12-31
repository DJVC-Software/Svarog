//! Les gestes d'un montage, à leur instant (SV-464) : une coupe, un texte
//! qui apparaît, une musique qui entre ou change, un silence de la voix.
//! Ce sont les instants que l'analyse croise avec la courbe de rétention
//! d'un post publié, pour dire quels gestes vont avec des départs.
//!
//! **Une seule implémentation, deux lecteurs**, comme l'ouverture
//! ([`crate::Glimpse`]) : Diffusion ramène le texte d'un `.svarog` publié à
//! un [`Gestures`], la fenêtre la timeline ouverte ([`Gestures::of`]), et les
//! règles sont ici.
//!
//! **Le silence se lit dans le projet, pas dans le son.** Un trou d'au
//! moins 0,7 s entre deux répliques des sous-titres, calées sur les mots
//! (SV-451), ou à défaut entre deux clips d'une piste de voix : la pause
//! d'un locuteur que le montage a gardée. Un silence au milieu d'un clip
//! de voix sans sous-titres ne se voit pas ici ; le détecteur de silences
//! (SV-429) demanderait le son, que ni Diffusion ni le domaine ne lisent.

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::opening::is_voice_track;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

/// Les mots d'un nom de piste son qui portent la musique.
const MUSIC_NAMES: [&str; 3] = ["musi", "music", "bgm"];

/// Ce qu'un geste du montage fait à son instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MomentKind {
    /// Un plan commence : une coupe.
    Cut,
    /// Un titre apparaît.
    Text,
    /// Une musique entre, ou en remplace une autre.
    Music,
    /// La voix se tait au moins 0,7 s.
    Silence,
}

impl MomentKind {
    /// Tous les gestes, dans l'ordre où l'analyse les dit.
    pub const ALL: [Self; 4] = [Self::Cut, Self::Text, Self::Music, Self::Silence];
}

/// Un geste du montage et son instant, en temps de timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    /// L'instant du geste.
    pub at: Timecode,
    /// Ce qu'il fait.
    pub kind: MomentKind,
}

/// Un montage réduit à ce que ses gestes lisent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gestures {
    /// Le début des clips actifs des pistes vidéo.
    pub shots: Vec<Timecode>,
    /// Le début des calques des pistes de texte (pas des sous-titres, qui
    /// changent à chaque réplique).
    pub texts: Vec<Timecode>,
    /// Le début des clips actifs des pistes de musique.
    pub music: Vec<Timecode>,
    /// Les répliques des sous-titres, sinon les clips des pistes de voix :
    /// leur début et leur durée.
    pub speech: Vec<(Timecode, Timecode)>,
}

/// En deçà, un plan, un titre ou une musique commence avec la vidéo : ce
/// n'est pas un geste au fil de la vidéo.
fn first() -> Timecode {
    Timecode::new(1, 20).unwrap_or(Timecode::ZERO)
}

/// La pause la plus courte qui compte pour un silence : en deçà, une
/// respiration entre deux phrases.
fn pause() -> Timecode {
    Timecode::new(7, 10).unwrap_or(Timecode::ZERO)
}

impl Gestures {
    /// Les gestes de ce montage, dans l'ordre du temps ; deux gestes du
    /// même genre au même instant n'en font qu'un (deux pistes vidéo
    /// coupées ensemble).
    #[must_use]
    pub fn moments(&self) -> Vec<Moment> {
        let starts = [
            (MomentKind::Cut, &self.shots),
            (MomentKind::Text, &self.texts),
            (MomentKind::Music, &self.music),
        ];
        let mut moments: Vec<Moment> = starts
            .into_iter()
            .flat_map(|(kind, at)| at.iter().map(move |at| Moment { at: *at, kind }))
            .filter(|moment| moment.at >= first())
            .collect();
        moments.extend(self.silences());
        moments.sort();
        moments.dedup();
        moments
    }

    /// Le début de chaque pause d'au moins 0,7 s entre deux répliques.
    fn silences(&self) -> Vec<Moment> {
        let mut spans: Vec<(Timecode, Timecode)> = (self.speech.iter())
            .filter_map(|(start, length)| Some((*start, start.checked_add(*length).ok()?)))
            .collect();
        spans.sort();
        let mut said: Option<Timecode> = None;
        let mut silences = Vec::new();
        for (start, end) in spans {
            if let Some(quiet) = said
                && let Ok(gap) = start.checked_sub(quiet)
                && gap >= pause()
            {
                silences.push(Moment {
                    at: quiet,
                    kind: MomentKind::Silence,
                });
            }
            said = Some(said.map_or(end, |said| said.max(end)));
        }
        silences
    }

    /// Le montage de `timeline` : ses pistes vidéo, de texte, de musique
    /// ([`is_music_track`]), et ses sous-titres s'il en a, sinon ses
    /// pistes de voix ([`is_voice_track`]).
    ///
    /// # Errors
    ///
    /// `overflow` si la fin d'un clip sort de l'étendue des instants.
    pub fn of(timeline: &Timeline) -> Result<Self, Error> {
        let mut outline = Self::default();
        let (mut cues, mut voices) = (Vec::new(), Vec::new());
        for track in timeline.tracks() {
            let enabled = track.clips().values().filter(|clip| clip.enabled);
            match track.kind() {
                TrackKind::Video => outline.shots.extend(enabled.map(|clip| clip.position)),
                TrackKind::Text => outline
                    .texts
                    .extend(track.layers().map(|l| l.range.start())),
                TrackKind::Subtitle => {
                    cues.extend(
                        track
                            .layers()
                            .map(|l| (l.range.start(), l.range.duration())),
                    );
                }
                TrackKind::Audio if is_music_track(&track.name) => {
                    outline.music.extend(enabled.map(|clip| clip.position));
                }
                TrackKind::Audio if is_voice_track(&track.name) => {
                    for clip in enabled {
                        let range = clip.timeline_range()?;
                        voices.push((range.start(), range.duration()));
                    }
                }
                TrackKind::Audio => {}
            }
        }
        outline.speech = if cues.is_empty() { voices } else { cues };
        Ok(outline)
    }
}

/// Vrai pour une piste son de musique, d'après son nom : « Musique »,
/// « Music bed », « BGM ».
#[must_use]
pub fn is_music_track(name: &str) -> bool {
    let name = name.to_lowercase();
    MUSIC_NAMES.iter().any(|word| name.contains(word))
}
