//! Un clip devient une branche vidéo : son fichier ouvert comme entrée,
//! taillé à l'intervalle du segment, ramené à la résolution et à la
//! cadence de la timeline pour que `concat` (SV-072) et `xfade` (SV-075)
//! reçoivent des flux de même forme. Le fichier s'ouvre ici, une fois
//! par branche, et la branche audio du même clip (`audio.rs`) prend son
//! son de cette entrée-là.
//!
//! Un fondu voisin étend `[S, E)` de sa moitié, du côté où il mord
//! (`fade.rs`) : la branche lit alors du matériau que le monteur avait
//! laissé hors de ses points d'entrée et de sortie.
//!
//! ```text
//! [N:v:0]trim=start=S:end=E[v2];[v2]setpts=expr=PTS-STARTPTS[v3];
//! [v3]setpts=expr=PTS*den/num[v4];
//! [v4]scale=w=W:h=H:force_original_aspect_ratio=decrease[v5];
//! [v5]pad=w=W:h=H:x=(ow-iw)/2:y=(oh-ih)/2[v6];[v6]fps=fps=R[v7];
//! [v7]tpad=stop_mode=clone:stop_duration=D[v8];[v8]trim=end_frame=N[v9]
//! ```
//!
//! Un nœud par filtre, reliés par des étiquettes neuves : le graphe ne
//! connaît pas la forme en chaîne. `trim` garde les trames dont l'instant
//! est dans `[S, E)` de la source ; le premier `setpts` les ramène à
//! zéro, ce que `concat` exige de chaque branche ; le second les rejoue à
//! la vitesse du clip (`speed.rs`) et n'est là qu'à une vitesse autre
//! que 1. `scale`, `pad` et `fps` posent l'image dans le cadre et à la
//! cadence de la timeline, transformée si le clip le demande
//! (`image.rs`, SV-396) ; `tpad` et `trim` **épinglent** le
//! compte (`pin.rs`), que `fps` seul rate dès que la source a une autre
//! cadence que la timeline.
//!
//! Le `start` écrit n'est pas toujours celui des bornes de source : une
//! pièce qui ne capterait aucune trame descend à celle qui la contient
//! (`capture.rs`), sans quoi `tpad` n'aurait rien à cloner.

use svarog_timeline::{Clip, Timecode};

use crate::domain::Error;
use crate::graph::{Input, InputIndex, VideoLabel};

use super::fade::Part;
use super::sense::sensed;
use super::speed::Speed;
use super::time::seconds;
use super::{Builder, overflow};

impl Builder<'_> {
    /// Le fichier du média de `clip` ouvert comme entrée de plus, et la
    /// place qu'il y prend ; en boucle pour une image fixe (SV-401), à sa
    /// cadence pour une suite d'images (SV-433).
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas le média du
    /// clip : aucun fichier à ouvrir pour lui.
    pub(super) fn open(&mut self, clip: &Clip) -> Result<InputIndex, Error> {
        let entry = self
            .assets
            .media
            .entry(clip.media)
            .ok_or(Error::UnknownMedia { id: clip.media })?;
        let input = match entry.info.sequence {
            Some(sequence) => Input::Sequence {
                pattern: entry.path.clone(),
                sequence,
            },
            None if entry.info.is_still() => Input::Still(entry.path.clone()),
            None => Input::File(entry.path.clone()),
        };
        Ok(self.graph.add_input(input))
    }

    /// La branche vidéo de `clip` sur `part`, une pièce de la piste que
    /// le clip couvre entière, lue du fichier ouvert en `source`.
    ///
    /// # Errors
    ///
    /// [`Error::SpeedOutOfRange`] si le clip joue hors de `[1/4, 4]` ;
    /// [`Error::TimeOverflow`] si l'instant de source déborde.
    pub(super) fn clip(
        &mut self,
        clip: &Clip,
        part: Part,
        source: InputIndex,
    ) -> Result<VideoLabel, Error> {
        // Une image figée ne joue rien à aucune vitesse (SV-428, `sense.rs`).
        if clip.freeze {
            return self.frozen(clip, part, source);
        }
        let speed = Speed::new(clip.speed)?;
        let forward = source_bounds(clip, part, speed)?;
        let (start, end) = sensed(clip, forward)?;
        // Une branche qui ne capte aucune trame n'a rien à épingler.
        let start = self.captured(clip, (start, end))?;
        let steadied = self.steadied(clip, source.video(0));
        let trimmed = self.video_node(
            "trim",
            [("start", seconds(start)?), ("end", seconds(end)?)],
            steadied,
        );
        let reset = self.video_node("setpts", [("expr", "PTS-STARTPTS")], trimmed);
        let turned = self.turned(clip, reset);
        let played = match speed.pts() {
            Some(expr) => self.video_node("setpts", [("expr", expr)], turned),
            None => turned,
        };
        // Où la branche commence dans le clip, poignée et trame captée
        // comprises : ce qui cale ses images clés (SV-422). À l'envers, la
        // piste lit la source depuis sa fin : le début compté à l'endroit.
        let read = if clip.reverse { forward.0 } else { start };
        let origin = read
            .checked_sub(clip.source.start())
            .and_then(|read| read.checked_div(clip.speed))
            .map_err(overflow)?;
        self.framed_branch(played, clip, (part, origin))
    }
}

/// `[start, end)` de la source que `part` joue : la source du clip,
/// avancée d'autant que la pièce commence après le clip, puis élargie de
/// ses poignées. Le décalage, la durée et les poignées sont du temps de
/// piste, que la vitesse ramène dans la source — à `2`, une seconde de
/// piste en prend deux.
///
/// L'image et le son du clip lisent les mêmes bornes : `trim` et `atrim`
/// coupent la même part de la source, **poignées comprises**. C'est la
/// quatrième garantie d'alignement entre les deux passes (`audio.rs`),
/// et c'est aussi elle qui fait que `xfade` et `acrossfade` mélangent les
/// mêmes instants. Une seule chose l'entame, bornée à une trame de
/// source, et `capture.rs` dit laquelle et pourquoi.
///
/// Une poignée que le média n'a pas se refuse avant d'arriver ici
/// (`transitions.rs`) : sans ce refus, `trim` lirait au-delà du fichier
/// et ffmpeg rendrait la bonne durée sans le fondu, en silence.
pub(super) fn source_bounds(
    clip: &Clip,
    part: Part,
    speed: Speed,
) -> Result<(Timecode, Timecode), Error> {
    let offset = part
        .range
        .start()
        .checked_sub(clip.position)
        .map_err(overflow)?;
    let mut start = clip
        .source
        .start()
        .checked_add(speed.source(offset)?)
        .map_err(overflow)?;
    let mut end = start
        .checked_add(speed.source(part.range.duration())?)
        .map_err(overflow)?;
    if let Some(head) = part.head {
        start = start.checked_sub(speed.source(head)?).map_err(overflow)?;
    }
    if let Some(tail) = part.tail {
        end = end.checked_add(speed.source(tail)?).map_err(overflow)?;
    }
    Ok((start, end))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{ClipId, IdGen, MediaId, Ratio, TimeRange};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;
    type Bounds = Result<(Timecode, Timecode), Box<dyn StdError>>;

    fn at(num: i64, den: u32) -> Result<Timecode, Box<dyn StdError>> {
        Ok(Timecode::new(num, den)?)
    }

    /// Les bornes de source de `range`, sans poignée, le clip joué à
    /// `num/den`.
    fn bounds(clip: &Clip, range: TimeRange, speed: (i64, u32)) -> Bounds {
        widened(clip, Part::whole(range), speed)
    }

    /// Les bornes de source de `part`, poignées comprises.
    fn widened(clip: &Clip, part: Part, speed: (i64, u32)) -> Bounds {
        let speed = Speed::new(Ratio::new(speed.0, speed.1)?)?;
        Ok(source_bounds(clip, part, speed)?)
    }

    /// Clip de source `[3/2, 7/2)` posé à 1 s.
    fn clip() -> Result<Clip, Box<dyn StdError>> {
        let mut ids = IdGen::new();
        let id: ClipId = ids.fresh()?;
        let media: MediaId = ids.fresh()?;
        Ok(Clip {
            id,
            media,
            source: TimeRange::new(at(3, 2)?, at(2, 1)?)?,
            position: at(1, 1)?,
            speed: Ratio::default(),
            enabled: true,
            volume: svarog_timeline::Volume::UNITY,
            fade_in: Timecode::ZERO,
            fade_out: Timecode::ZERO,
            pan: svarog_timeline::Pan::CENTER,
            effects: svarog_timeline::ClipEffects::NEUTRAL,
            transform: svarog_timeline::Transform::IDENTITY,
            color: svarog_timeline::ColorGrade::NEUTRAL,
            motion: svarog_timeline::Motion::STILL,
            video_effects: svarog_timeline::VideoEffects::NEUTRAL,
            reverse: false,
            freeze: false,
            extension_effects: Vec::new(),
            stabilization: svarog_timeline::Stabilization::OFF,
        })
    }

    #[test]
    fn a_segment_that_starts_with_the_clip_plays_the_source_from_its_start() -> TestResult {
        let range = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
        assert_eq!(bounds(&clip()?, range, (1, 1))?, (at(3, 2)?, at(7, 2)?));
        Ok(())
    }

    #[test]
    fn a_segment_inside_the_clip_advances_the_source_by_the_same_offset() -> TestResult {
        let range = TimeRange::new(at(7, 4)?, at(1, 2)?)?;
        assert_eq!(bounds(&clip()?, range, (1, 1))?, (at(9, 4)?, at(11, 4)?));
        Ok(())
    }

    #[test]
    fn a_faster_clip_takes_more_source_than_the_segment_lasts() -> TestResult {
        // À vitesse 2 le clip n'occupe qu'une seconde de piste, et cette
        // seconde prend ses deux secondes de source.
        let whole = TimeRange::new(at(1, 1)?, at(1, 1)?)?;
        assert_eq!(bounds(&clip()?, whole, (2, 1))?, (at(3, 2)?, at(7, 2)?));
        // Un quart de seconde après le début : une demi-seconde de source.
        let inside = TimeRange::new(at(5, 4)?, at(1, 2)?)?;
        assert_eq!(bounds(&clip()?, inside, (2, 1))?, (at(2, 1)?, at(3, 1)?));
        Ok(())
    }

    #[test]
    fn a_slower_clip_takes_less_source_than_the_segment_lasts() -> TestResult {
        // À vitesse 1/2 les deux secondes de source occupent quatre
        // secondes de piste.
        let whole = TimeRange::new(at(1, 1)?, at(4, 1)?)?;
        assert_eq!(bounds(&clip()?, whole, (1, 2))?, (at(3, 2)?, at(7, 2)?));
        let inside = TimeRange::new(at(2, 1)?, at(1, 1)?)?;
        assert_eq!(bounds(&clip()?, inside, (1, 2))?, (at(2, 1)?, at(5, 2)?));
        Ok(())
    }

    #[test]
    fn a_source_bound_beyond_the_type_is_an_overflow() -> TestResult {
        let mut clip = clip()?;
        clip.source = TimeRange::new(at(i64::MAX - 1, 1)?, at(1, 1)?)?;
        let range = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
        let part = Part::whole(range);
        let refused = source_bounds(&clip, part, Speed::new(Ratio::default())?);
        assert!(
            matches!(refused, Err(Error::TimeOverflow { .. })),
            "{refused:?}"
        );
        Ok(())
    }

    #[test]
    fn a_handle_widens_the_source_bounds_on_its_own_side() -> TestResult {
        // Clip de source `[3/2, 7/2)` posé à 1 s, lu tout entier.
        let range = TimeRange::new(at(1, 1)?, at(2, 1)?)?;
        let head = Part {
            range,
            head: Some(at(1, 4)?),
            tail: None,
        };
        assert_eq!(widened(&clip()?, head, (1, 1))?, (at(5, 4)?, at(7, 2)?));
        let tail = Part {
            range,
            head: None,
            tail: Some(at(1, 4)?),
        };
        assert_eq!(widened(&clip()?, tail, (1, 1))?, (at(3, 2)?, at(15, 4)?));
        Ok(())
    }

    #[test]
    fn handles_are_taken_in_source_time_not_timeline_time() -> TestResult {
        // À vitesse 2, un quart de seconde de piste prend une
        // **demi**-seconde de source. Un calcul en temps de piste
        // donnerait `5/4` et `15/4`.
        let both = Part {
            range: TimeRange::new(at(1, 1)?, at(1, 1)?)?,
            head: Some(at(1, 4)?),
            tail: Some(at(1, 4)?),
        };
        assert_eq!(widened(&clip()?, both, (2, 1))?, (at(1, 1)?, at(4, 1)?));
        Ok(())
    }
}
