//! Découpe d'un intervalle en deux à un instant, et l'opération inverse : le
//! recollement de deux intervalles adjacents. Puis la découpe d'un clip, qui
//! coupe son intervalle sur la piste et, à la vitesse près, sa source.
//!
//! Les deux moitiés d'une découpe sont adjacentes et se recollent en
//! l'intervalle de départ, exactement : la propriété est tenue sous `proptest`.

use crate::clip::Clip;
use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::trim::Edge;

impl TimeRange {
    /// `[start, at)` et `[at, end)`.
    ///
    /// `None` si `at` n'est pas strictement à l'intérieur : couper sur `start`
    /// ou sur `end` laisserait une moitié vide.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la durée d'une moitié sort de l'étendue de
    /// [`Timecode`] : `at` dans une base première avec celle des bornes peut
    /// donner un dénominateur qui dépasse `u32`.
    pub fn split_at(&self, at: Timecode) -> Result<Option<(Self, Self)>, Error> {
        let end = self.end();
        if at <= self.start || end <= at {
            return Ok(None);
        }
        let left = Self::between(self.start, at)?;
        let right = Self::between(at, end)?;
        Ok(Some((left, right)))
    }

    /// Un seul intervalle couvrant les deux, si l'un finit exactement où
    /// l'autre commence ; `None` sinon, y compris s'ils se chevauchent.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si la somme des deux durées sort de l'étendue de
    /// [`Timecode`].
    pub fn union_if_adjacent(&self, other: &Self) -> Result<Option<Self>, Error> {
        let (first, second) = if self.start <= other.start {
            (self, other)
        } else {
            (other, self)
        };
        if first.end() != second.start {
            return Ok(None);
        }
        let duration = first.duration.checked_add(second.duration)?;
        Self::new(first.start, duration).map(Some)
    }
}

impl Clip {
    /// Les deux moitiés du clip coupé en `at` sur la piste, `[position, at)`
    /// et `[at, fin)` : même média, même vitesse, et la source coupée en
    /// `source.start + (at − position) × speed`, exact, de sorte que les
    /// deux sources se recollent en celle du clip — depuis la fin à
    /// l'envers (SV-428, `clip/sense.rs`). Le fondu d'entrée reste à
    /// la moitié gauche, celui de sortie à la droite, chacun borné par sa
    /// moitié (SV-391). Chaque moitié garde ses images clés, et une de plus
    /// à la coupure (SV-422, `animated/cut.rs`). Les deux portent encore
    /// son identifiant : l'appelant en nomme une avant de les poser.
    ///
    /// `None` si `at` n'est pas strictement à l'intérieur de l'intervalle du
    /// clip sur la piste : couper sur une borne laisserait une moitié vide.
    ///
    /// # Errors
    ///
    /// [`Error::ZeroSpeed`] ou [`Error::Overflow`] si le clip n'a pas
    /// d'intervalle sur la piste ; [`Error::Overflow`] si l'instant de coupe
    /// dans la source, ou la durée d'une moitié, sort de l'étendue de
    /// [`Timecode`].
    pub(crate) fn split_at(&self, at: Timecode) -> Result<Option<(Self, Self)>, Error> {
        let Some((played_left, played_right)) = self.timeline_range()?.split_at(at)? else {
            return Ok(None);
        };
        let (left_source, right_source) = self.source_halves(played_left.duration())?;
        let (left_look, right_look) = self.transform.split(played_left.duration())?;
        let (left_effects, right_effects) = self.video_effects.split(played_left.duration())?;
        let left = Self {
            source: left_source,
            fade_out: Timecode::ZERO,
            transform: left_look,
            video_effects: left_effects,
            ..self.clone()
        };
        let right = Self {
            source: right_source,
            position: played_right.start(),
            fade_in: Timecode::ZERO,
            transform: right_look,
            video_effects: right_effects,
            ..self.clone()
        };
        let left = left.with_fades_bounded(Edge::Out)?;
        let right = right.with_fades_bounded(Edge::In)?;
        Ok(Some((left, right)))
    }
}

#[cfg(test)]
mod tests;
