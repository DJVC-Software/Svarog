//! Le centre du sujet à chaque trame d'un clip : les images du fichier de
//! suivi reprises comme le clip lit sa source (rognage, vitesse, sens),
//! les trous comblés.
//!
//! **Une trame du clip lit l'image de la source qu'elle montre** : celle
//! qui contient l'instant de la source où la trame commence, ou, à
//! l'envers, où elle finit. Une image sans le sujet est comblée en ligne
//! droite entre ses voisines, et les bords gardent le premier et le
//! dernier centre vus : le cadre ne saute pas vers le centre quand le
//! suivi perd le sujet une image.

use svarog_timeline::{Clip, Error, FrameRate, Timecode};

use crate::tools::timeline::checks::track::Centers;

/// Les instants de chaque trame du clip à `rate`, depuis son début.
///
/// # Errors
///
/// [`Error::Overflow`] sur un clip hors de l'étendue de [`Timecode`].
pub(super) fn offsets(clip: &Clip, rate: FrameRate) -> Result<Vec<Timecode>, Error> {
    let duration = clip.timeline_range()?.duration();
    let mut offsets = Vec::new();
    for frame in 0.. {
        let offset = Timecode::from_frames(frame, rate)?;
        if offset >= duration {
            break;
        }
        offsets.push(offset);
    }
    Ok(offsets)
}

/// Le centre du sujet `id` (le premier de chaque image sans lui) à chaque
/// instant `offsets` du clip, en fractions de l'image ; `None` si aucune
/// image que le clip montre n'a ce sujet.
///
/// # Errors
///
/// [`Error::Overflow`] sur une source hors de l'étendue de [`Timecode`].
pub(super) fn sampled(
    centers: &Centers,
    clip: &Clip,
    offsets: &[Timecode],
    id: Option<&str>,
) -> Result<Option<Vec<[f64; 2]>>, Error> {
    let rate = track_rate(centers.fps)?;
    let mut seen = Vec::with_capacity(offsets.len());
    for offset in offsets {
        let frame = source_frame(clip, *offset, rate)?;
        seen.push(frame.and_then(|frame| spot(centers, frame, id)));
    }
    Ok(filled(&seen))
}

/// La cadence du fichier, en [`FrameRate`].
fn track_rate(fps: Timecode) -> Result<FrameRate, Error> {
    let num = u32::try_from(fps.num()).unwrap_or(u32::MAX);
    FrameRate::new(num, fps.den().get())
}

/// L'image de la source que montre la trame du clip à `offset`.
fn source_frame(clip: &Clip, offset: Timecode, rate: FrameRate) -> Result<Option<u64>, Error> {
    let played = offset.checked_mul_ratio(clip.speed)?;
    let source = clip.source;
    let at = if clip.reverse {
        source.end().checked_sub(played)?
    } else {
        source.start().checked_add(played)?
    };
    let mut frame = at.frame_containing(rate)?;
    // À l'envers, la trame montre ce qui précède l'instant : la dernière
    // image de la source, et non celle d'après sa fin.
    if clip.reverse && Timecode::from_frames(frame, rate)? == at {
        frame -= 1;
    }
    Ok(u64::try_from(frame).ok())
}

/// Le centre du sujet `id` à l'image `frame`, en fractions.
fn spot(centers: &Centers, frame: u64, id: Option<&str>) -> Option<[f64; 2]> {
    let subjects = centers.frames.get(&frame)?;
    let subject = match id {
        Some(id) => subjects.iter().find(|s| s.id.as_deref() == Some(id))?,
        None => subjects.first()?,
    };
    Some([subject.x / 100.0, subject.y / 100.0])
}

/// `seen`, chaque trou comblé entre ses voisins vus ; `None` si rien
/// n'est vu.
fn filled(seen: &[Option<[f64; 2]>]) -> Option<Vec<[f64; 2]>> {
    let known: Vec<(usize, [f64; 2])> = seen
        .iter()
        .enumerate()
        .filter_map(|(rank, spot)| spot.map(|spot| (rank, spot)))
        .collect();
    let (first, last) = (known.first()?, known.last()?);
    let mut out = vec![first.1; seen.len()];
    for pair in known.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        for (rank, slot) in out.iter_mut().enumerate().take(to + 1).skip(from) {
            let share = count(rank - from) / count(to - from);
            *slot = [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share];
        }
    }
    for slot in out.iter_mut().skip(last.0) {
        *slot = last.1;
    }
    Some(out)
}

/// Un compte de trames en flottant ; un clip n'en a pas quatre milliards.
fn count(frames: usize) -> f64 {
    f64::from(u32::try_from(frames).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_is_bridged_in_a_straight_line_and_the_edges_hold() {
        let seen = [None, Some([0.2, 0.4]), None, Some([0.4, 0.8]), None];
        let filled = filled(&seen).unwrap_or_default();
        let expected = [[0.2, 0.4], [0.2, 0.4], [0.3, 0.6], [0.4, 0.8], [0.4, 0.8]];
        assert_eq!(filled.len(), expected.len());
        for (got, wanted) in filled.iter().zip(expected) {
            assert!((got[0] - wanted[0]).abs() < 1e-9 && (got[1] - wanted[1]).abs() < 1e-9);
        }
    }

    #[test]
    fn nothing_seen_is_no_path() {
        assert_eq!(filled(&[None, None]), None);
    }
}
