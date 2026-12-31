//! Poser et couper : `insert`, `overwrite`, `split`, `trim`.
//!
//! Chaque opération tire l'identifiant du clip qu'elle crée, trouve son
//! média au catalogue, et appelle la méthode de l'éditeur : ce sont ses
//! règles qui décident, jamais les nôtres.

use svarog_timeline::{
    Clip, ClipId, Editor, Error, Insertion, MediaCatalog, MediaRef, Ratio, TimeRange, Timecode,
    Trim,
};

use crate::tools::tracks::TrackRef;

use super::params::{Pending, Span};
use super::report::Created;

/// Pose le clip de `pending` sur `track` et recule ce qui suit — sur
/// toutes les pistes si `ripple_all_tracks`.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste ; [`Error::UnknownMedia`]
/// si le catalogue ne connaît pas le média ; ce que le domaine refuse de
/// l'insertion.
pub(super) fn insert(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    pending: &Pending,
    (track, ripple_all_tracks): (&TrackRef, bool),
) -> Result<Created, Error> {
    let insertion = Insertion {
        track: track.resolve(editor.timeline())?,
        at: pending.at,
        ripple_all_tracks,
    };
    let clip = pending.clip(editor, catalog)?;
    Ok(Created::clip(editor.insert(clip, insertion)?))
}

/// Pose le clip de `pending` sur `track`, par-dessus ce qui l'occupe.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste ; [`Error::UnknownMedia`]
/// si le catalogue ne connaît pas le média ; ce que le domaine refuse du
/// recouvrement.
pub(super) fn overwrite(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    pending: &Pending,
    track: &TrackRef,
) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    let clip = pending.clip(editor, catalog)?;
    let at = pending.at;
    Ok(Created::clip(editor.overwrite(track, at, clip)?))
}

/// Coupe sur `track` le clip que traverse chacun de `ats`, rangés : une
/// coupe seule en un pas `split`, plusieurs en un lot (SV-474). Rend les
/// morceaux dans l'ordre de la piste, chacun une fois : la moitié gauche
/// d'une coupe garde l'identifiant du clip coupé, qui peut être la moitié
/// droite de la précédente.
///
/// # Errors
///
/// Ce que le domaine refuse du nom de la piste ; ce que le domaine refuse
/// d'une coupe : aucun clip en un instant, ou une de ses bornes. Rien
/// n'est alors coupé.
pub(super) fn split(
    editor: &mut Editor,
    track: &TrackRef,
    ats: Vec<Timecode>,
) -> Result<Created, Error> {
    let track = track.resolve(editor.timeline())?;
    let halves = match ats.as_slice() {
        [at] => vec![editor.split(track, *at)?],
        _ => editor
            .batch(
                ats.into_iter()
                    .map(|at| move |editor: &mut Editor| editor.split(track, at)),
            )
            .map_err(|refusal| refusal.source)?,
    };
    let mut pieces: Vec<ClipId> = Vec::with_capacity(halves.len() + 1);
    for (left, right) in halves {
        if pieces.last() != Some(&left) {
            pieces.push(left);
        }
        pieces.push(right);
    }
    Ok(Created::pieces(pieces))
}

/// Déplace une borne de `clip` selon `trim`.
///
/// # Errors
///
/// Ce que le domaine refuse du rognage : clip inconnu, média inconnu,
/// source épuisée, voisin dans le chemin.
pub(super) fn trim(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    clip: ClipId,
    trim: Trim,
) -> Result<Created, Error> {
    editor.trim(clip, trim, catalog)?;
    Ok(Created::nothing())
}

impl Pending {
    /// Le clip à poser, son identifiant tiré et son média trouvé.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] si le générateur est épuisé ;
    /// [`Error::UnknownMedia`] si le catalogue ne connaît pas le média ;
    /// [`Error::SourceExhausted`] si la part jouée déborde du média ;
    /// [`Error::EmptyRange`] si ce qui reste du média depuis `start` tient
    /// en moins d'une trame.
    fn clip(&self, editor: &mut Editor, catalog: &MediaCatalog) -> Result<Clip, Error> {
        let id: ClipId = editor.fresh()?;
        let media = catalog.get(self.media).ok_or(Error::UnknownMedia {
            clip: id,
            media: self.media,
        })?;
        let source = self.source.range(media, editor)?;
        let mut clip = Clip::new(id, media, source, self.at)?;
        self.sound.apply(&mut clip);
        if let Span::Frozen(_, hold) = self.source {
            // La trame tenue `hold` : sa vitesse est leur rapport (SV-428).
            let held = Ratio::new(hold.num(), hold.den().get())?;
            let speed = source.duration().checked_div(held)?;
            clip.speed = Ratio::new(speed.num(), speed.den().get())?;
            clip.freeze = true;
        }
        Ok(clip)
    }
}

impl Span {
    /// La part jouée de `media` : celle que l'appel écrit, ou le reste du
    /// média depuis `start`, sur un nombre entier de trames de la timeline
    /// d'`editor` (SV-430).
    ///
    /// La trame d'en dessous, jamais la plus proche : un clip qui
    /// déborderait du média d'une fraction de trame serait refusé en
    /// `source_exhausted`, et l'agent qui demande « tout le média » ne
    /// demande pas un refus.
    ///
    /// # Errors
    ///
    /// [`Error::EmptyRange`] si le reste tient en moins d'une trame ;
    /// [`Error::Overflow`] sur un calcul hors de l'étendue de `Timecode`.
    fn range(&self, media: &MediaRef, editor: &Editor) -> Result<TimeRange, Error> {
        match *self {
            Self::Written(range) => Ok(range),
            Self::Frozen(start, _) => {
                let rate = editor.timeline().settings().frame_rate();
                TimeRange::new(start, Timecode::from_frames(1, rate)?)
            }
            Self::Rest(start) => {
                let start = start.unwrap_or(Timecode::ZERO);
                let rate = editor.timeline().settings().frame_rate();
                let rest = media.duration.checked_sub(start)?;
                let frames = rest.frame_containing(rate)?;
                TimeRange::new(start, Timecode::from_frames(frames, rate)?)
            }
        }
    }
}
