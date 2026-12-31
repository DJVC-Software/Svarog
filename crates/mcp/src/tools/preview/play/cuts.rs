//! Le découpage d'une lecture en morceaux (SV-449) : des intervalles de
//! la timeline d'au plus [`LONGEST`] secondes, rendus chacun à part, pour qu'une
//! retouche ne réencode que ceux qu'elle touche.
//!
//! **Sur les coupes quand c'est possible.** Un morceau finit sur la
//! dernière coupe qu'il atteint — début ou fin d'un clip actif — pourvu
//! qu'elle tombe au moins [`SHORTEST`] après son début ; sinon il finit
//! à [`LONGEST`]. Un clip retouché ne touche alors que ses propres
//! morceaux, et une coupe déplacée ne change que ceux qui l'entourent :
//! le découpage se recale à la coupe suivante.
//!
//! **Jamais à travers un fondu.** Le rendu d'un intervalle refuse une
//! borne qui traverse l'emprise d'une transition
//! (`Unsupported::TransitionAcrossWindow`, `render/compile/transitions.rs`).
//! Une borne qui tomberait dedans recule à son début ou, trop près du
//! début du morceau, avance à sa fin ; l'emprise est élargie à la trame
//! des deux côtés.
//!
//! **Tout se compte en trames** : depuis SV-266 toute borne de clip tombe
//! sur la trame, et le rendu d'un intervalle exige ses deux bornes sur
//! elle (`render/domain/range.rs`). Une timeline dont la durée sort de
//! la grille — relue d'un fichier d'avant SV-266 — se lit d'un seul
//! morceau, rendu sans intervalle.

use std::collections::BTreeSet;

use svarog_timeline::{Error, FrameRate, TimeRange, Timecode, Timeline};

/// La durée au plus d'un morceau, en secondes : ce qu'une retouche rend
/// au moins.
const LONGEST: i64 = 2;

/// La durée au moins d'un morceau fini sur une coupe, en secondes : en
/// deçà, la coupe suivante est prise, pour ne pas multiplier les rendus.
const SHORTEST: i64 = 1;

/// Ce que le découpage lit d'une timeline, en trames.
#[derive(Debug, Default)]
struct Grid {
    /// La durée.
    length: i64,
    /// Les coupes, triées.
    cuts: BTreeSet<i64>,
    /// Les emprises des fondus, disjointes et triées : `[début, fin)`.
    fades: Vec<(i64, i64)>,
    /// La durée au plus d'un morceau.
    longest: i64,
    /// La durée au moins d'un morceau fini sur une coupe.
    shortest: i64,
}

/// Les morceaux de `timeline`, bout à bout de zéro à sa durée ; `None`,
/// un seul morceau rendu sans intervalle, si sa durée sort de la grille.
/// Vide si la timeline l'est.
///
/// # Errors
///
/// [`Error::Overflow`] d'une borne qui sort de l'étendue des trames.
pub(super) fn pieces(timeline: &Timeline) -> Result<Option<Vec<TimeRange>>, Error> {
    let rate = timeline.settings().frame_rate();
    let Ok(length) = timeline.duration().frames_at(rate) else {
        return Ok(None);
    };
    let grid = Grid {
        length,
        cuts: cuts(timeline, rate)?,
        fades: fades(timeline, rate)?,
        longest: Timecode::new(LONGEST, 1)?.frame_containing(rate)?.max(1),
        shortest: Timecode::new(SHORTEST, 1)?.frame_containing(rate)?.max(1),
    };
    grid.spans()
        .into_iter()
        .map(|(start, end)| {
            let length = Timecode::from_frames(end - start, rate)?;
            TimeRange::new(Timecode::from_frames(start, rate)?, length)
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// Les coupes de `timeline` qui tombent sur la trame : les bornes de ses
/// segments.
fn cuts(timeline: &Timeline, rate: FrameRate) -> Result<BTreeSet<i64>, Error> {
    Ok(timeline
        .segments()?
        .iter()
        .filter_map(|segment| segment.range.start().frames_at(rate).ok())
        .collect())
}

/// Les emprises des fondus de `timeline`, élargies à la trame, puis
/// fusionnées quand elles se touchent.
fn fades(timeline: &Timeline, rate: FrameRate) -> Result<Vec<(i64, i64)>, Error> {
    let mut reaches = Vec::new();
    for track in timeline.tracks() {
        for (cut, transition) in track.transitions() {
            let Ok(reach) = transition.footprint(*cut) else {
                continue;
            };
            let start = reach.start().frame_containing(rate)?;
            let end = reach.end().frame_containing(rate)?;
            let end = if reach.end().frames_at(rate).is_ok() {
                end
            } else {
                end + 1
            };
            reaches.push((start, end));
        }
    }
    reaches.sort_unstable();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (start, end) in reaches {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    Ok(merged)
}

impl Grid {
    /// Les morceaux, `[début, fin)` en trames, de zéro à la durée.
    fn spans(&self) -> Vec<(i64, i64)> {
        let mut spans = Vec::new();
        let mut start = 0;
        while start < self.length {
            let end = self.end_from(start);
            spans.push((start, end));
            start = end;
        }
        spans
    }

    /// Où finit le morceau qui commence en `start`.
    fn end_from(&self, start: i64) -> i64 {
        let limit = (start + self.longest).min(self.length);
        if limit == self.length {
            return limit;
        }
        let on_cut = self
            .cuts
            .range(start + self.shortest..=limit)
            .rev()
            .find(|cut| self.crossed(**cut).is_none());
        if let Some(cut) = on_cut {
            return *cut;
        }
        match self.crossed(limit) {
            None => limit,
            Some((fade_start, _)) if fade_start > start => fade_start,
            Some((_, fade_end)) => fade_end.min(self.length),
        }
    }

    /// L'emprise de fondu que traverserait une borne en `frame`.
    fn crossed(&self, frame: i64) -> Option<(i64, i64)> {
        self.fades
            .iter()
            .copied()
            .find(|(start, end)| *start < frame && frame < *end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une grille de `length` trames, morceaux de 50 au plus et de 25 au
    /// moins sur une coupe : 2 s et 1 s à 25 i/s.
    fn grid(length: i64, cuts: &[i64], fades: &[(i64, i64)]) -> Grid {
        Grid {
            length,
            cuts: cuts.iter().copied().collect(),
            fades: fades.to_vec(),
            longest: 50,
            shortest: 25,
        }
    }

    #[test]
    fn without_cuts_the_pieces_are_as_long_as_allowed_and_the_last_is_what_remains() {
        assert_eq!(
            grid(120, &[], &[]).spans(),
            [(0, 50), (50, 100), (100, 120)]
        );
    }

    #[test]
    fn a_piece_ends_on_the_last_cut_it_reaches() {
        // Des clips de 3 s : chacun tient en deux morceaux, qui finissent
        // sur sa fin.
        let spans = grid(225, &[0, 75, 150], &[]).spans();
        assert_eq!(
            spans,
            [
                (0, 50),
                (50, 75),
                (75, 125),
                (125, 150),
                (150, 200),
                (200, 225)
            ]
        );
    }

    #[test]
    fn a_cut_too_close_to_the_start_is_passed() {
        assert_eq!(grid(100, &[10], &[]).spans(), [(0, 50), (50, 100)]);
    }

    #[test]
    fn a_bound_never_falls_inside_a_fade() {
        // Le fondu couvre [40, 60) : la borne de 50 recule à 40.
        assert_eq!(
            grid(100, &[], &[(40, 60)]).spans(),
            [(0, 40), (40, 90), (90, 100)]
        );
        // Une coupe dans l'emprise n'est pas prise non plus.
        assert_eq!(
            grid(100, &[50], &[(45, 55)]).spans(),
            [(0, 45), (45, 95), (95, 100)]
        );
    }

    #[test]
    fn a_fade_that_starts_the_piece_pushes_its_end_past_the_fade() {
        assert_eq!(
            grid(200, &[], &[(0, 70)]).spans(),
            [(0, 70), (70, 120), (120, 170), (170, 200)]
        );
    }

    #[test]
    fn an_empty_timeline_has_no_piece() {
        assert!(grid(0, &[], &[]).spans().is_empty());
    }
}
