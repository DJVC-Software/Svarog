//! L'ouverture d'un montage (SV-460, SV-480) : ce qui se passe dans les
//! trois premières secondes, celles de l'accroche — le texte qu'on y lit,
//! une voix qui y parle, une coupe qui y tombe — et l'accroche du
//! catalogue que ce texte désigne ([`Cues`]).
//!
//! **Une seule implémentation, deux lecteurs.** Diffusion décrit une
//! vidéo publiée depuis le texte de son `.svarog`, lu sans les types du
//! projet (`review/src/insight/project/opening.rs`) ; le serveur MCP
//! décrit le brouillon ouvert depuis sa timeline ([`Opening::of`]), pour
//! le prévoir. Les deux ramènent le montage à un [`Glimpse`], et les
//! règles sont ici : un post et un brouillon qui montrent la même
//! ouverture portent les mêmes niveaux.

mod cues;
#[cfg(test)]
mod tests;

use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::TrackKind;

pub use cues::{Cues, Haystack, guess_by_cues};

/// Le texte d'ouverture gardé, en caractères.
const OPENING_MAX: usize = 200;
/// Les débuts de nom d'une piste son de voix.
const VOICE_NAMES: [&str; 4] = ["voix", "voice", "narr", "vo"];

/// Ce que montrent les trois premières secondes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opening {
    /// Titres et sous-titres qui commencent avant trois secondes, dans
    /// l'ordre où ils viennent, joints par « · ».
    pub text: String,
    /// Une piste de voix parle avant trois secondes ; rien sans piste de
    /// voix : la parole d'un clip filmé ne se voit pas dans le projet.
    pub voice: Option<bool>,
    /// Un plan commence après le début et avant trois secondes.
    pub cut: bool,
}

/// Un montage réduit à ce que l'ouverture lit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glimpse<'a> {
    /// Les titres et sous-titres : leur début, leur texte.
    pub texts: Vec<(Timecode, &'a str)>,
    /// Les clips actifs et calques des pistes de voix, début et durée ;
    /// rien sans piste de voix.
    pub voices: Option<Vec<(Timecode, Timecode)>>,
    /// Le début des clips actifs des pistes vidéo.
    pub shots: Vec<Timecode>,
}

/// Les trois secondes de l'accroche.
fn opening_end() -> Timecode {
    Timecode::new(3, 1).unwrap_or(Timecode::ZERO)
}

impl Glimpse<'_> {
    /// L'ouverture que ce montage montre. Un plan qui commence avant un
    /// vingtième de seconde commence avec la vidéo : ce n'est pas une
    /// coupe.
    #[must_use]
    pub fn opening(&self) -> Opening {
        let end = opening_end();
        let mut said: Vec<(Timecode, &str)> = (self.texts.iter())
            .map(|(start, text)| (*start, text.trim()))
            .filter(|(start, text)| *start < end && !text.is_empty())
            .collect();
        said.sort_by_key(|(start, _)| *start);
        let joined = said.iter().map(|(_, text)| *text).collect::<Vec<_>>();
        let voice = (self.voices.as_ref()).map(|spans| {
            (spans.iter()).any(|(start, length)| *start < end && *length > Timecode::ZERO)
        });
        let first = Timecode::new(1, 20).unwrap_or(Timecode::ZERO);
        Opening {
            text: joined.join(" · ").chars().take(OPENING_MAX).collect(),
            voice,
            cut: self.shots.iter().any(|at| (first..end).contains(at)),
        }
    }
}

impl Opening {
    /// L'ouverture de `timeline` : ses calques de texte, ses pistes de
    /// voix ([`is_voice_track`]) et ses pistes vidéo.
    ///
    /// # Errors
    ///
    /// `overflow` si la fin d'un clip sort de l'étendue des instants.
    pub fn of(timeline: &Timeline) -> Result<Self, Error> {
        let mut glimpse = Glimpse::default();
        let mut voices = Vec::new();
        let mut cast = false;
        for track in timeline.tracks() {
            let enabled = track.clips().values().filter(|clip| clip.enabled);
            match track.kind() {
                TrackKind::Text | TrackKind::Subtitle => {
                    (glimpse.texts).extend(track.layers().map(|l| (l.range.start(), l.content())));
                }
                TrackKind::Video => glimpse.shots.extend(enabled.map(|clip| clip.position)),
                TrackKind::Audio if is_voice_track(&track.name) => {
                    cast = true;
                    for clip in enabled {
                        let range = clip.timeline_range()?;
                        voices.push((range.start(), range.duration()));
                    }
                }
                TrackKind::Audio => {}
            }
        }
        glimpse.voices = cast.then_some(voices);
        Ok(glimpse.opening())
    }
}

/// Vrai pour une piste son de voix, d'après son nom : « Voix »,
/// « Voice over », « Narration », « VO ».
#[must_use]
pub fn is_voice_track(name: &str) -> bool {
    let name = name.to_lowercase();
    VOICE_NAMES.iter().any(|word| name.starts_with(word))
}
