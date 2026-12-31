//! La vitesse variable simple (SV-428) : un clip rejoué en cinq morceaux
//! de vitesses croissantes, décroissantes, ou lente, rapide puis lente.
//!
//! **Des morceaux plutôt qu'une courbe.** Une vitesse qui varie à chaque
//! trame changerait le lien entre la piste et la source partout où le
//! domaine et le rendu le calculent — coupe, rognage, poignées, son. Cinq
//! vitesses fixes le gardent exact, et chaque morceau se rend, se coupe
//! et se règle comme tout clip. La source se coupe en cinq parts égales ;
//! chaque part dure sur la piste un nombre entier de trames, le plus
//! proche de sa part divisée par la vitesse visée, et sa vitesse exacte
//! en découle : la fin de chaque morceau reste sur la grille.
//!
//! **La durée suit.** Le clip est retiré, son trou refermé, puis ses
//! morceaux insérés l'un après l'autre à sa place : ce qui suit sur sa
//! piste avance ou recule de l'écart, les autres pistes ne bougent pas.
//! Le tout est un seul pas d'historique ([`EditKind::SetRamp`]).
//!
//! Les morceaux gardent le média, le sens, l'image et le son du clip ;
//! le fondu d'entrée reste au premier, celui de sortie au dernier, et les
//! images clés suivent leurs trames de la source, comme au changement de
//! vitesse. Ses liens et les fondus de ses coupes partent avec lui.

use crate::clip::Clip;
use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::frame_rate::FrameRate;
use crate::ids::ClipId;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Insertion;
use crate::trim::Edge;

/// Une opération du lot d'une rampe : le retrait ne crée rien, chaque
/// insertion crée un morceau.
type Step = Box<dyn FnOnce(&mut Editor) -> Result<Option<ClipId>, Error>>;

/// Le nombre de morceaux d'une rampe.
const PIECES: i64 = 5;

/// Un préréglage de vitesse variable, relatif à la vitesse du clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedRamp {
    /// Lent puis rapide : ½, ¾, 1, 1½, 2 fois la vitesse du clip.
    Rising,
    /// Rapide puis lent : l'inverse de [`SpeedRamp::Rising`].
    Falling,
    /// Lent, rapide, lent : ½, 1, 2, 1, ½.
    Montage,
}

impl SpeedRamp {
    /// Les facteurs des cinq morceaux, dans l'ordre de la piste, en
    /// quarts.
    const fn quarters(self) -> [i64; 5] {
        match self {
            Self::Rising => [2, 3, 4, 6, 8],
            Self::Falling => [8, 6, 4, 3, 2],
            Self::Montage => [2, 4, 8, 4, 2],
        }
    }
}

impl Editor {
    /// Rejoue le clip `clip` selon `ramp` : le clip remplacé par ses cinq
    /// morceaux, ce qui suit sur sa piste décalé de l'écart de durée, en
    /// un pas. Rend les identifiants des morceaux, dans l'ordre de la
    /// piste.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; ceux du retrait et des insertions — piste
    /// verrouillée, recul qui déborde — ; [`Error::Overflow`] sur un
    /// calcul hors de l'étendue de [`Timecode`]. Rien n'est écrit sur
    /// refus.
    pub fn ramp(&mut self, clip: ClipId, ramp: SpeedRamp) -> Result<Vec<ClipId>, Error> {
        let (track, whole) = self
            .timeline()
            .clip(clip)
            .map(|(track, whole)| (track, whole.clone()))
            .ok_or(Error::UnknownClip { clip })?;
        let rate = self.timeline().settings().frame_rate();
        let pieces = pieces(&whole, ramp, rate)?;
        let removed = move |editor: &mut Self| editor.ripple_delete(track, clip).map(|_| None);
        let mut edits: Vec<Step> = vec![Box::new(removed)];
        for piece in pieces {
            edits.push(Box::new(move |editor: &mut Self| {
                let at = piece.position;
                let placed = Clip {
                    id: editor.fresh()?,
                    ..piece
                };
                let insertion = Insertion {
                    track,
                    at,
                    ripple_all_tracks: false,
                };
                editor.insert(placed, insertion).map(Some)
            }));
        }
        let placed = self
            .batch_as(EditKind::SetRamp, edits)
            .map_err(|refusal| refusal.source)?;
        Ok(placed.into_iter().flatten().collect())
    }
}

/// Les cinq morceaux de `whole` rejoué selon `ramp` à la cadence `rate`,
/// posés bout à bout depuis sa position ; chacun porte encore son
/// identifiant.
///
/// # Errors
///
/// [`Error::Overflow`] sur un calcul hors de l'étendue de [`Timecode`].
fn pieces(whole: &Clip, ramp: SpeedRamp, rate: FrameRate) -> Result<Vec<Clip>, Error> {
    let part = whole
        .source
        .duration()
        .checked_div(Ratio::new(PIECES, 1)?)?;
    let mut rest = whole.clone();
    let mut cut = Vec::new();
    for _ in 1..PIECES {
        let at = rest.position.checked_add(part.checked_div(whole.speed)?)?;
        let (left, right) = rest
            .split_at(at)?
            .ok_or(Error::AtBoundary { clip: whole.id, at })?;
        cut.push(left);
        rest = right;
    }
    cut.push(rest);
    let mut at = whole.position;
    let mut played = Vec::new();
    for (piece, quarters) in cut.into_iter().zip(ramp.quarters()) {
        let base = Timecode::new(whole.speed.num(), whole.speed.den().get())?;
        let target = ratio(base.checked_mul_ratio(Ratio::new(quarters, 4)?)?)?;
        let retimed = retimed(piece, target, at, rate)?;
        at = retimed.timeline_range()?.end();
        played.push(retimed);
    }
    Ok(played)
}

/// `piece` posé en `at`, d'une durée de trames entières la plus proche de
/// celle qu'il aurait à la vitesse `target`, et de la vitesse exacte qui
/// la donne.
///
/// # Errors
///
/// [`Error::Overflow`] sur un calcul hors de l'étendue de [`Timecode`].
fn retimed(piece: Clip, target: Ratio, at: Timecode, rate: FrameRate) -> Result<Clip, Error> {
    let frame = Timecode::from_frames(1, rate)?;
    let wanted = piece.source.duration().checked_div(target)?;
    let half = frame.checked_div(Ratio::new(2, 1)?)?;
    let frames = wanted.checked_add(half)?.frame_containing(rate)?.max(1);
    let duration = Timecode::from_frames(frames, rate)?;
    let speed = ratio(piece.source.duration().checked_div(ratio(duration)?)?)?;
    let old = piece.speed;
    let clock = |key: Timecode| key.checked_mul_ratio(old)?.checked_div(speed);
    let transform = piece.transform.retimed(&clock)?;
    let video_effects = piece.video_effects.retimed(&clock)?;
    Clip {
        position: at,
        speed,
        transform,
        video_effects,
        ..piece
    }
    .with_fades_bounded(Edge::In)?
    .with_fades_bounded(Edge::Out)
}

/// Le rapport que vaut `value`, positive.
///
/// # Errors
///
/// [`Error::NegativeRatio`] si elle est négative.
fn ratio(value: Timecode) -> Result<Ratio, Error> {
    Ratio::new(value.num(), value.den().get())
}

#[cfg(test)]
mod tests;
