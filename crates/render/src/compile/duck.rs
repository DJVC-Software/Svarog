//! Le ducking d'une piste (SV-414) : une enveloppe de volume tirée des
//! clips de la piste qui parle, posée après le volume et le panoramique de
//! la piste qui baisse.
//!
//! ```text
//! [a7]volume=volume=1-(1-pow(10\,-12/20))*clip(
//!     clip((t-1+0.25)/0.25\,0\,1)*clip((11+0.25-t)/0.25\,0\,1)\,0\,1):eval=frame[a8]
//! ```
//!
//! Chaque clip actif de la piste qui parle, dans l'intervalle rendu, fait
//! un plateau : la piste baisse de `depth` dB pendant le clip, et y
//! descend et en remonte en [`RAMP`] — une marche nette s'entendrait comme
//! un clic. Les plateaux s'ajoutent, bornés à un. `t` est l'instant de la
//! sortie, le début de l'intervalle rendu à zéro : les bornes des clips
//! en sont décalées.
//!
//! Une piste qui parle et qu'on n'entend pas (muette, hors solo, sans son)
//! ne fait rien baisser : rien ne parle.

use svarog_timeline::{Duck, TimeRange, Track};

use crate::domain::Error;
use crate::graph::AudioLabel;

use super::time::seconds;
use super::{Builder, overflow};

/// La durée d'une descente ou d'une remontée, en secondes.
const RAMP: &str = "0.25";

impl Builder<'_> {
    /// `[label]`, le son de `track`, sous son ducking s'il en a un et que
    /// sa piste qui parle est parmi `heard` ; tel quel sinon.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si une borne sort de l'étendue des
    /// instants.
    pub(super) fn ducked(
        &mut self,
        (track, heard): (&Track, &[&Track]),
        rendered: TimeRange,
        label: AudioLabel,
    ) -> Result<AudioLabel, Error> {
        let Some(Duck { under, depth }) = track.duck else {
            return Ok(label);
        };
        let Some(voice) = heard.iter().find(|other| other.id() == under) else {
            return Ok(label);
        };
        let plateaus = plateaus(voice, rendered)?;
        if plateaus.is_empty() {
            return Ok(label);
        }
        let floor = format!("pow(10,-{}/20)", depth.value());
        let envelope = format!("1-(1-{floor})*clip({},0,1)", plateaus.join("+"));
        let args = [("volume", envelope), ("eval", "frame".to_owned())];
        Ok(self.audio_node("volume", args, label))
    }
}

/// Le plateau de chaque clip actif de `voice` dans `rendered`, en
/// expression de `t`.
fn plateaus(voice: &Track, rendered: TimeRange) -> Result<Vec<String>, Error> {
    let mut plateaus = Vec::new();
    for clip in voice.clips_in(rendered).filter(|clip| clip.enabled) {
        let span = clip.timeline_range().map_err(overflow)?;
        let from = seconds(
            span.start()
                .checked_sub(rendered.start())
                .map_err(overflow)?,
        )?;
        let to = seconds(span.end().checked_sub(rendered.start()).map_err(overflow)?)?;
        plateaus.push(format!(
            "clip((t-{from}+{RAMP})/{RAMP},0,1)*clip(({to}+{RAMP}-t)/{RAMP},0,1)"
        ));
    }
    Ok(plateaus)
}
