//! Ce que le fil de l'image décode, et dans quel ordre (SV-481) : le
//! chemin de la lecture coupé en tronçons, chacun lu d'un seul morceau,
//! dans un seul sens, sans tour ; un tronçon coupé en lots, chacun décodé
//! par un `ffmpeg`.
//!
//! **En avant, un lot est le tronçon** : `ffmpeg` le décode du début vers
//! la fin, et ses trames vont à la fenêtre à mesure.
//!
//! **En arrière, un lot est une fenêtre du tronçon**, d'au plus
//! [`CACHE`] octets de trames : décodée en avant depuis sa plus basse,
//! gardée entière, puis donnée de la plus haute à la plus basse ; puis la
//! fenêtre d'avant. Le cache de l'arrière est ce lot, et rien d'autre :
//! sa taille est bornée quelle que soit la longueur du morceau.
//!
//! **Accéléré, une trame sur `speed`** : seuls les rangs multiples de la
//! vitesse se montrent, et `ffmpeg` ne rend qu'eux (`framestep`).

use svarog_timeline::{FrameRate, Timecode};

use super::super::gate::State;
use crate::domain::{Piece, Route};

/// Les octets de trames qu'un lot de l'arrière garde au plus : 32 Mio,
/// une seconde et demie à 25 i/s en 640 × 360.
pub(in crate::player) const CACHE: usize = 32 << 20;

/// Où la lecture de l'image en est : le rang du premier pas d'un
/// tronçon, et le rang de la première trame montrée qu'il reste à lire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::player) struct Cursor {
    pub(in crate::player) step: i64,
    pub(in crate::player) shown: i64,
}

/// Un lot : des trames d'un tronçon, montrées de `from` à `to` exclu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::player) struct Batch {
    /// Le rang du premier pas du tronçon.
    pub(in crate::player) step: i64,
    /// La première unité du tronçon, et combien il en lit.
    pub(in crate::player) unit: i64,
    pub(in crate::player) count: i64,
    /// Le morceau qui le montre, et la trame où celui-ci commence.
    pub(in crate::player) piece: Piece,
    pub(in crate::player) start: i64,
    /// Les rangs des trames montrées, parmi celles du tronçon.
    pub(in crate::player) from: i64,
    pub(in crate::player) to: i64,
}

/// Ce que la lecture trouve au curseur.
pub(in crate::player) enum Turn {
    /// Un lot dont le morceau est prêt.
    Ready(Batch),
    /// Plus rien : la lecture est au bout de son chemin.
    End,
}

/// Comment couper le chemin : lui, sa vitesse, sa cadence, et les trames
/// d'un lot de l'arrière.
#[derive(Debug, Clone, Copy)]
pub(in crate::player) struct Plan {
    pub(in crate::player) route: Route,
    pub(in crate::player) speed: i64,
    pub(in crate::player) rate: FrameRate,
    pub(in crate::player) window: i64,
    pub(in crate::player) backward: bool,
}

impl Plan {
    /// Le lot au curseur `cursor` dans `state` ; `None` tant que son
    /// morceau se rend.
    pub(in crate::player) fn at(&self, state: &State, cursor: Cursor) -> Option<Turn> {
        let Some((unit, run)) = self.route.stretch(cursor.step) else {
            return Some(Turn::End);
        };
        let at = Timecode::from_frames(unit, self.rate).ok()?;
        let Some(index) = state.reel.piece_at(at) else {
            return Some(Turn::End);
        };
        let piece = state.reel.pieces.get(index)?;
        if !piece.ready {
            return None;
        }
        let start = piece.start.frame_containing(self.rate).ok()?;
        let end = piece.end.frame_containing(self.rate).ok()?;
        let room = if self.backward {
            unit - start + 1
        } else {
            end - unit
        };
        let count = run.min(room).max(1);
        let mut batch = Batch {
            step: cursor.step,
            unit,
            count,
            piece: piece.clone(),
            start,
            from: cursor.shown,
            to: 0,
        };
        let shown = self.shown(&batch);
        batch.to = if self.backward {
            shown.min(cursor.shown + self.window)
        } else {
            shown
        };
        Some(Turn::Ready(batch))
    }

    /// Le curseur après `batch` : la suite du tronçon, ou le suivant.
    pub(in crate::player) fn next(&self, batch: &Batch) -> Cursor {
        if batch.to < self.shown(batch) {
            return Cursor {
                step: batch.step,
                shown: batch.to,
            };
        }
        Cursor {
            step: batch.step + batch.count,
            shown: 0,
        }
    }

    /// Le rang sur le chemin de la `shown`-ième trame montrée du tronçon.
    pub(in crate::player) fn step_of(&self, batch: &Batch, shown: i64) -> i64 {
        self.first(batch) + shown * self.speed
    }

    /// L'unité de la `shown`-ième trame montrée du tronçon.
    pub(in crate::player) fn unit_of(&self, batch: &Batch, shown: i64) -> i64 {
        let offset = self.step_of(batch, shown) - batch.step;
        if self.backward {
            batch.unit - offset
        } else {
            batch.unit + offset
        }
    }

    /// Combien de trames du tronçon se montrent.
    fn shown(&self, batch: &Batch) -> i64 {
        let (first, past) = (self.first(batch), batch.step + batch.count);
        if first >= past {
            0
        } else {
            (past - 1 - first) / self.speed + 1
        }
    }

    /// Le premier rang du tronçon qui se montre : le premier multiple de
    /// la vitesse.
    fn first(&self, batch: &Batch) -> i64 {
        let speed = self.speed.max(1);
        batch.step + (speed - batch.step.rem_euclid(speed)) % speed
    }
}

#[cfg(test)]
mod tests;
