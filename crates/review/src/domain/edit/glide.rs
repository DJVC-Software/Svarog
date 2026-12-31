//! Rouler, glisser, faire coulisser (SV-468), au clavier comme Premiere :
//! chacun un seul appel de `timeline_edit`, qu'un seul Ctrl+Z défait.
//!
//! **Glisser** (`slip`) déplace d'une trame la part du média que le clip
//! joue, ses bords en place ; **faire coulisser** (`slide`) le déplace
//! d'une trame entre ses voisins, que le serveur rogne ou allonge
//! d'autant. Tous deux disent au serveur ce que la scène a lu (`seen`).
//!
//! **Rouler** déplace jusqu'à la tête de lecture la coupe la plus proche
//! sur la piste du clip : le clip qui y finit change de fin, celui qui y
//! commence de début, du même écart. Aucune opération du serveur ne le
//! porte seule : c'est un lot de deux `trim` en mode `plain`, joué en un
//! pas d'historique. Le clip qui raccourcit d'abord, pour que l'autre
//! s'allonge dans la place libérée ; chaque `seen` est jugé sur l'état
//! d'avant le lot.

use svarog_timeline::{Edge, Timecode};

use super::{Edit, Glide, Op, Party};
use crate::domain::scene::{ItemId, Scene};

impl Edit {
    /// Le clip `clip` glissé ou coulissé, selon `glide`, de `frames`
    /// trames à la cadence de `scene` ; `None` si le clip ne se prend pas
    /// (`party.rs`) ou sans écart.
    #[must_use]
    pub fn glide(scene: &Scene, clip: &ItemId, glide: Glide, frames: i64) -> Option<Self> {
        let delta = Timecode::from_frames(frames, scene.frame_rate()).ok()?;
        if delta == Timecode::ZERO {
            return None;
        }
        let party = Party::take(scene, clip)?;
        Some(Self::glided(&party, glide, delta))
    }

    /// La coupe la plus proche de `playhead` sur la piste du clip `clip`,
    /// roulée jusqu'à elle ; `None` si la piste n'a pas de coupe entre deux
    /// clips qui se touchent, si la coupe y est déjà, ou si l'un des deux
    /// ne se prend pas.
    #[must_use]
    pub fn roll(scene: &Scene, clip: &ItemId, playhead: Timecode) -> Option<Self> {
        let lane = scene
            .lanes()
            .iter()
            .find(|lane| lane.clips.items().iter().any(|block| block.id == *clip))?;
        let items = lane.clips.items();
        let cuts = items.iter().filter_map(|outgoing| {
            let incoming = items
                .iter()
                .find(|block| block.span.start() == outgoing.span.end())?;
            Some((outgoing.span.end(), &outgoing.id, &incoming.id))
        });
        let distance = |at: Timecode| at.checked_sub(playhead).ok().map(abs);
        let (at, outgoing, incoming) = cuts.min_by_key(|(at, ..)| distance(*at))?;
        let delta = playhead.checked_sub(at).ok()?;
        if delta == Timecode::ZERO {
            return None;
        }
        let (outgoing, incoming) = (Party::take(scene, outgoing)?, Party::take(scene, incoming)?);
        Some(Self::rolled(&outgoing, &incoming, delta))
    }

    /// Le clip `party` glissé ou coulissé, selon `glide`, de `delta` : un
    /// seul `slip` ou `slide`, qui dit ce que la scène a lu. Le clavier
    /// et la souris (SV-482) l'écrivent de même.
    pub(in crate::domain) fn glided(party: &Party, glide: Glide, delta: Timecode) -> Self {
        let op = Op::Glide {
            clip: party.piece.clip.clone(),
            glide,
            delta,
            seen: party.seen.clone(),
        };
        Self {
            op,
            guard: party.guard(),
        }
    }

    /// La coupe entre `outgoing` et `incoming` roulée de `delta` : un lot
    /// de deux `trim`, le clip qui raccourcit d'abord. Le clavier et la
    /// souris (SV-482) l'écrivent de même.
    pub(in crate::domain) fn rolled(outgoing: &Party, incoming: &Party, delta: Timecode) -> Self {
        let trim = |party: &Party, edge| Op::Trim {
            clip: party.piece.clip.clone(),
            edge,
            delta,
            seen: party.seen.clone(),
        };
        let (end, start) = (trim(outgoing, Edge::Out), trim(incoming, Edge::In));
        let ops = if delta > Timecode::ZERO {
            vec![start, end]
        } else {
            vec![end, start]
        };
        let guard = outgoing.guard().into_iter().chain(incoming.guard());
        Self::together(ops, guard.collect())
    }
}

/// La valeur absolue de `span`.
fn abs(span: Timecode) -> Timecode {
    if span < Timecode::ZERO {
        Timecode::ZERO.checked_sub(span).unwrap_or(span)
    } else {
        span
    }
}

#[cfg(test)]
mod tests {
    use svarog_timeline::{Edge, Timecode};

    use crate::domain::edit::{Edit, Glide, Op};
    use crate::domain::scene::ItemId;
    use crate::domain::scene::tests::test_scene;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Le projet de test, à 24 i/s : plan1 (clip 6) en [0, 3), plan2
    /// (clip 7) en [3, 6), plan3 (clip 8) en [6, 9), sur la piste 4.
    fn clip(id: &str) -> ItemId {
        ItemId(id.to_owned())
    }

    #[test]
    fn a_slip_moves_the_content_of_the_clip_by_one_frame() -> TestResult {
        let scene = test_scene()?;
        let edit = Edit::glide(&scene, &clip("7"), Glide::Slip, -1).ok_or("rien")?;
        let Op::Glide { glide, delta, .. } = edit.op else {
            return Err("pas un glissement".into());
        };
        assert_eq!((glide, delta), (Glide::Slip, Timecode::new(-1, 24)?));
        Ok(())
    }

    #[test]
    fn a_slide_keeps_the_clip_in_its_guard() -> TestResult {
        let scene = test_scene()?;
        let edit = Edit::glide(&scene, &clip("7"), Glide::Slide, 1).ok_or("rien")?;
        assert!(matches!(
            edit.op,
            Op::Glide {
                glide: Glide::Slide,
                ..
            }
        ));
        assert_eq!(edit.guard[0].clip, clip("7"));
        Ok(())
    }

    /// La tête en 3,5 s : la coupe la plus proche est celle de 3 s, entre
    /// plan1 et plan2 ; plan2 raccourcit d'abord, puis plan1 s'allonge.
    #[test]
    fn a_roll_to_a_later_playhead_trims_the_incoming_clip_first() -> TestResult {
        let scene = test_scene()?;
        let edit = Edit::roll(&scene, &clip("8"), Timecode::new(7, 2)?).ok_or("rien")?;
        let Op::Batch(ops) = edit.op else {
            return Err("pas un lot".into());
        };
        let trims: Vec<(String, Edge, Timecode)> = ops
            .into_iter()
            .filter_map(|op| match op {
                Op::Trim {
                    clip, edge, delta, ..
                } => Some((clip.0, edge, delta)),
                _ => None,
            })
            .collect();
        let half = Timecode::new(1, 2)?;
        let expected = [
            ("7".to_owned(), Edge::In, half),
            ("6".to_owned(), Edge::Out, half),
        ];
        assert_eq!(trims, expected);
        Ok(())
    }

    #[test]
    fn a_roll_with_the_playhead_on_the_cut_does_nothing() -> TestResult {
        let scene = test_scene()?;
        assert_eq!(Edit::roll(&scene, &clip("6"), Timecode::new(3, 1)?), None);
        Ok(())
    }
}
