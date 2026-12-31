//! Le son d'une lecture le long de son chemin (SV-481) : ce que le fil du
//! mix écrit, bloc par bloc, en avant, en arrière, accéléré, en boucle.
//!
//! **Le mix se lit par rang** : les rangs `[k, k + n)` du chemin
//! ([`Route`]) se coupent en morceaux d'affilée — jusqu'au tour de la
//! boucle, jusqu'au bout —, chacun mixé d'un appel ([`Mix::summed`]) et
//! posé tel quel en avant, retourné en arrière. Le tour d'une boucle se
//! passe donc à l'intérieur d'un bloc, sans un échantillon de trop ni de
//! moins : la dernière unité d'un tour est suivie de la première.
//!
//! **Comme les monteurs usuels** : à ×1, en avant comme en arrière, le
//! son est le mix lui-même, retourné en arrière ; accéléré en avant, et
//! à ×2 en arrière, étiré (`stretch.rs`) ; au-delà de ×2 en arrière,
//! coupé, l'horloge courant quand même.
//!
//! **Rien ne s'alloue après [`Tread::new`]** : le mix lu, l'étirement et
//! le bloc rendu travaillent dans les tampons pris là.

use super::mix::{Buffers, Mix};
use super::stretch::{HOP, Input, SEEK, Stretch, WINDOW};
use crate::domain::{Route, Shuttle};

/// Comment le son se fait entendre à une vitesse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hearing {
    /// Le mix tel quel, ou retourné.
    Plain,
    /// Étiré.
    Stretched,
    /// Coupé.
    Mute,
}

/// Le son le long d'un chemin, et ses tampons.
pub(super) struct Tread {
    route: Route,
    speed: i64,
    hearing: Hearing,
    stretch: Stretch,
    reader: Reader,
    /// Le bloc rendu, en flottant.
    block: Vec<f32>,
}

/// Ce qui lit le mix par rang : le chemin, et les tampons d'un appel.
struct Reader {
    route: Route,
    backward: bool,
    chunk: Buffers,
    frames: usize,
}

/// Le mix lu par un [`Reader`].
struct Reading<'a> {
    reader: &'a mut Reader,
    mix: &'a Mix,
}

impl Tread {
    /// Le son de `route`, en échantillons, comme `shuttle` le lit, par
    /// blocs d'au plus `block` échantillons.
    pub(super) fn new(route: Route, shuttle: Shuttle, block: usize) -> Self {
        let speed = i64::from(shuttle.speed());
        let hearing = match (shuttle.backward(), speed) {
            (_, 1) => Hearing::Plain,
            (true, 3..) => Hearing::Mute,
            _ => Hearing::Stretched,
        };
        Self {
            route,
            speed,
            hearing,
            stretch: Stretch::new(speed, block),
            reader: Reader {
                route,
                backward: shuttle.backward(),
                chunk: Buffers::new(block),
                frames: block,
            },
            block: vec![0.0; block * 2],
        }
    }

    /// Les `frames` échantillons de la sortie qui suivent les `written`
    /// déjà écrits, faits de `mix`.
    pub(super) fn block(&mut self, mix: &Mix, written: u64, frames: usize) -> &[f32] {
        let out = &mut self.block[..frames * 2];
        let mut reading = Reading {
            reader: &mut self.reader,
            mix,
        };
        match self.hearing {
            Hearing::Plain => reading.read(i64::try_from(written).unwrap_or(i64::MAX), out),
            Hearing::Stretched => self.stretch.pull(out, &mut reading),
            Hearing::Mute => out.fill(0.0),
        }
        out
    }

    /// Les échantillons de la sortie qui peuvent s'écrire quand le chemin
    /// n'est ouvert que jusqu'au rang `limit` : de quoi ne rien lire
    /// au-delà, étirement compris.
    pub(super) fn reach(&self, limit: i64) -> u64 {
        let reach = match self.hearing {
            Hearing::Plain => limit,
            Hearing::Mute => limit / self.speed,
            Hearing::Stretched => {
                let margin = i64::try_from(WINDOW / 2 + SEEK).unwrap_or(0);
                let tail = i64::try_from(HOP + WINDOW / 2).unwrap_or(0);
                (limit - margin) / self.speed - tail
            }
        };
        u64::try_from(reach).unwrap_or(0)
    }

    /// Les échantillons de la sortie jusqu'au bout du chemin ; `None` en
    /// boucle.
    pub(super) fn total(&self) -> Option<u64> {
        let remaining = self.route.remaining()?;
        let out = (remaining + self.speed - 1) / self.speed;
        Some(u64::try_from(out).unwrap_or(0))
    }
}

#[cfg(test)]
impl Tread {
    /// La place et la taille de chaque tampon, que la lecture ne doit
    /// jamais changer.
    pub(super) fn footprint(&self) -> Vec<(usize, usize)> {
        let mut kept = self.stretch.footprint();
        let chunk = &self.reader.chunk;
        kept.push((chunk.sum.as_ptr().addr(), chunk.sum.capacity()));
        kept.push((chunk.read.as_ptr().addr(), chunk.read.capacity()));
        kept.push((self.block.as_ptr().addr(), self.block.capacity()));
        kept
    }
}

impl Input for Reading<'_> {
    fn read(&mut self, k: i64, out: &mut [f32]) {
        let wanted = i64::try_from(out.len() / 2).unwrap_or(0);
        let mut done = 0;
        while done < wanted {
            let at = usize::try_from(done).unwrap_or(0) * 2;
            let Some((unit, run)) = self.reader.route.stretch(k + done) else {
                // Avant le départ, ou au-delà du bout : le silence ; avant
                // le départ, le rang suivant peut encore se lire.
                let gap = if k + done < 0 {
                    -(k + done)
                } else {
                    wanted - done
                };
                let gap = gap.min(wanted - done);
                let end = at + usize::try_from(gap).unwrap_or(0) * 2;
                out[at..end].fill(0.0);
                done += gap;
                continue;
            };
            let limit = i64::try_from(self.reader.frames).unwrap_or(1);
            let take = run.min(wanted - done).min(limit);
            let count = usize::try_from(take).unwrap_or(0);
            let backward = self.reader.backward;
            let first = if backward { unit - take + 1 } else { unit };
            let mixed = self.mix.summed(first, count, &mut self.reader.chunk);
            laid(&mut out[at..at + count * 2], mixed, backward);
            done += take;
        }
    }
}

/// `mixed` posé dans `place`, retourné échantillon par échantillon si
/// `backward`.
fn laid(place: &mut [f32], mixed: &[f32], backward: bool) {
    if !backward {
        place.copy_from_slice(mixed);
        return;
    }
    let pairs = mixed.as_chunks::<2>().0.iter().rev();
    for (pair, mixed) in place.as_chunks_mut::<2>().0.iter_mut().zip(pairs) {
        *pair = *mixed;
    }
}

#[cfg(test)]
mod tests;
