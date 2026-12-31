//! Ce qu'une branche d'image capte de sa source, et pourquoi elle ne
//! peut pas en capter **zéro** (SV-266).
//!
//! `trim=start=S:end=E` garde les trames de la source dont l'horodatage
//! tombe dans `[S, E)`. Rien n'oblige cette fenêtre à en contenir une :
//! il suffit que la pièce soit plus courte qu'une trame de la **source**
//! et que `S` tombe entre deux d'entre elles. La branche est alors vide,
//! et l'épinglage (`pin.rs`) ne la rattrape pas — `tpad=stop_mode=clone`
//! n'a aucune trame à cloner, `trim=end_frame=N` n'en fabrique pas.
//!
//! Mesuré sur ffmpeg 9.0.1, avec le graphe exact du compilateur, sur une
//! timeline à 25 i/s de six trous et six morceaux de **deux trames** —
//! 24 trames, 0,96 s, chaque borne sur la grille de la timeline — dont
//! les morceaux lisent une source à **12 i/s** aux débuts 0,0854 /
//! 1,0854 / … :
//!
//! | source | débuts        | sans ce module | avec |
//! |--------|---------------|----------------|------|
//! | 12 i/s | 0,0854 + k    | **12** trames  | 24   |
//! | 12 i/s | entiers       | 24             | 24   |
//! | 25 i/s | 0,0854 + k    | 24             | 24   |
//!
//! Douze trames pour vingt-quatre : la moitié de l'image, et 480 ms
//! d'écart entre l'image et le son — quatre fois les 120 ms que ce
//! ticket ferme. Isolée, la branche le dit : `trim=start=0.0854:end=0.1654`
//! sur cette source rend **zéro octet**, avant comme après `tpad`.
//!
//! **La règle, et elle est conditionnelle.** Le début de lecture
//! descend au début de la trame de source qui le contient **seulement**
//! quand aucune trame de la source ne tombe dans `[S, E)`. Une branche
//! qui en capte déjà une ne bouge pas d'un octet : la convention de
//! lecture — la première trame de source **à partir de** `S` — est celle
//! d'avant ce ticket, et la rouvrir déplacerait tous les rendus, y
//! compris celui du fondu de `tests/transitions.rs`, dont les poignées
//! tombent entre deux trames de source. Ce module ne répare que le cas
//! où il n'y a rien à lire.
//!
//! **Ce qu'il ne couvre pas.** Une source à cadence variable n'a pas de
//! cadence à lire ([`MediaRef::frame_rate`] est alors `None`) et un
//! média dont les trames ne tombent pas sur `k/cadence` — un fichier au
//! premier horodatage décalé — sort de ce raisonnement : le début reste
//! ce que les bornes de source donnent.
//!
//! [`MediaRef::frame_rate`]: svarog_timeline::MediaRef::frame_rate

use svarog_timeline::{Clip, FrameRate, Timecode};

use crate::domain::Error;

use super::{Builder, overflow};

impl Builder<'_> {
    /// Le début de lecture de la branche de `clip` sur `bounds` : ses
    /// bornes de source telles quelles dès qu'une trame du média y
    /// tombe, le début de la trame qui contient `bounds.0` sinon.
    ///
    /// # Errors
    ///
    /// [`Error::TimeOverflow`] si le numéro de trame de la source ou
    /// l'instant qu'il désigne sort de l'étendue de [`Timecode`].
    pub(super) fn captured(
        &self,
        clip: &Clip,
        bounds: (Timecode, Timecode),
    ) -> Result<Timecode, Error> {
        let rate = self
            .assets
            .media
            .media_ref(clip.media)
            .and_then(|media| media.frame_rate);
        match rate {
            Some(rate) => capture_start(bounds, rate),
            None => Ok(bounds.0),
        }
    }
}

/// `bounds.0`, descendu à la trame de `rate` qui le contient quand
/// `[bounds.0, bounds.1)` n'en contient aucune.
fn capture_start(bounds: (Timecode, Timecode), rate: FrameRate) -> Result<Timecode, Error> {
    let (start, end) = bounds;
    let containing = start.frame_containing(rate).map_err(overflow)?;
    let below = Timecode::from_frames(containing, rate).map_err(overflow)?;
    if below == start {
        // `start` est lui-même une trame de la source : `trim` la garde.
        return Ok(start);
    }
    let Some(above) = containing.checked_add(1) else {
        // Une source de 2^63 trames : la trame contenante est le seul
        // début qui s'écrive encore.
        return Ok(below);
    };
    let above = Timecode::from_frames(above, rate).map_err(overflow)?;
    if above < end { Ok(start) } else { Ok(below) }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::FrameRate;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le début de lecture de `[start, end)` sur une source à `rate`,
    /// les trois temps écrits en `num/den`.
    fn reading(
        start: (i64, u32),
        end: (i64, u32),
        rate: FrameRate,
    ) -> Result<Timecode, Box<dyn StdError>> {
        let bounds = (
            Timecode::new(start.0, start.1)?,
            Timecode::new(end.0, end.1)?,
        );
        Ok(capture_start(bounds, rate)?)
    }

    #[test]
    fn a_window_that_holds_a_source_frame_keeps_its_own_start() -> TestResult {
        // 0,0854 s à 12 i/s : la trame 2, à 1/6 s, tombe dans
        // `[0,0854 ; 0,5854)`. Rien ne bouge.
        let start = Timecode::new(427, 5_000)?;
        assert_eq!(
            reading((427, 5_000), (2_927, 5_000), FrameRate::new(12, 1)?)?,
            start
        );
        Ok(())
    }

    #[test]
    fn a_window_shorter_than_a_source_frame_drops_to_the_frame_holding_it() -> TestResult {
        // La même origine, sur deux trames de timeline seulement :
        // `[0,0854 ; 0,1654)` ne contient aucun multiple de 1/12 s, et la
        // branche rendrait zéro trame. Elle descend à 1/12 s.
        assert_eq!(
            reading((427, 5_000), (827, 5_000), FrameRate::new(12, 1)?)?,
            Timecode::new(1, 12)?
        );
        Ok(())
    }

    #[test]
    fn a_start_already_on_the_source_grid_never_moves() -> TestResult {
        // Même sur une fenêtre plus courte qu'une trame de source : la
        // trame qui commence en `start` est dedans.
        assert_eq!(
            reading((1, 12), (13, 150), FrameRate::new(12, 1)?)?,
            Timecode::new(1, 12)?
        );
        Ok(())
    }

    #[test]
    fn a_dense_source_never_moves_a_start() -> TestResult {
        // 25 i/s : deux trames de timeline en contiennent deux, où que
        // le début tombe.
        let start = Timecode::new(427, 5_000)?;
        assert_eq!(
            reading((427, 5_000), (827, 5_000), FrameRate::FPS_25)?,
            start
        );
        Ok(())
    }

    #[test]
    fn a_window_at_the_end_of_the_media_still_reads_a_frame() -> TestResult {
        // Média de 8 s à 12 i/s : la dernière trame commence à 95/12 s.
        // `[7,92 ; 8)` ne contient que 8 s, qui n'existe pas ; la lecture
        // descend à 95/12 s, elle.
        assert_eq!(
            reading((198, 25), (8, 1), FrameRate::new(12, 1)?)?,
            Timecode::new(95, 12)?
        );
        Ok(())
    }
}
