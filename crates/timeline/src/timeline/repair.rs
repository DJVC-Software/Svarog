//! Réparer la timeline au plus court : ce qui ne peut pas y tenir en part,
//! rien d'autre ne bouge, et chaque écriture est rapportée.
//!
//! Les pistes d'abord, chacune réparée à part (`track/repair.rs`) : un
//! clip qui chevauche ce qui joue avant lui est rogné en tête, ou retiré
//! s'il est entièrement couvert ; une transition sans coupe part, une
//! trop longue est ramenée au plus court de ses clips. L'index par
//! identifiant suit — un clip rogné y change d'instant, un clip retiré en
//! sort — et un clip retiré quitte son groupe de liens, comme par
//! [`Timeline::remove_clip`], la dissolution d'un groupe qu'il laisse
//! seul rapportée. Puis les groupes : un membre absent, ou deux sur une
//! même piste, et le groupe est dissous — le lien ne dit pas lequel
//! garder. Puis le générateur, relevé au-delà de chaque identifiant porté
//! qu'il n'a pas servi. Ce que rogner ne raccourcit pas
//! reste pour le rapport, et [`Timeline::validate`] le nomme encore
//! après : deux calques qui se chevauchent, un identifiant de calque
//! porté deux fois, une source qui sort de son média, et — depuis
//! SV-266 — **une borne de clip ou de calque hors trame**. Ce dernier cas
//! n'est pas un oubli : caler une position se décide avec la cadence, que
//! la réparation d'une piste (`track/repair.rs`) n'a pas ; caler peut
//! fabriquer un chevauchement qu'on vient de refermer ; et aucune position
//! ne répare un clip dont la durée de source ÷ vitesse est elle-même hors
//! grille. Le motif entier est dans `timeline/frames.rs`. Les pistes se
//! calculent avant que rien ne s'écrive : sur refus, la timeline est
//! intacte.

use std::collections::BTreeSet;

use crate::error::Error;
use crate::ids::{AnyId, LinkGroupId};
use crate::repair::Repair;
use crate::timeline::Timeline;
use crate::timeline::index::Placement;
use crate::timeline::links::Left;
use crate::violation::ViolationKind;

#[cfg(test)]
mod tests;

impl Timeline {
    /// Répare la timeline au plus court et rend ce qui a été fait, dans
    /// l'ordre : piste par piste dans l'ordre d'empilement — clips rognés
    /// ou retirés, transitions retirées ou raccourcies —, puis les groupes
    /// de liens dissous, ceux qu'un clip retiré a laissés seuls d'abord,
    /// puis les identifiants au-delà desquels le générateur est relevé.
    /// Vide sur une timeline que
    /// [`Timeline::validate`] ne reproche de rien de réparable.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'instant de rognage d'un clip, ramené dans
    /// sa source à sa vitesse, sort de l'étendue de
    /// [`Timecode`](crate::Timecode). Rien n'est écrit sur refus.
    pub fn repair(&mut self) -> Result<Vec<Repair>, Error> {
        let mut done = Vec::new();
        let mut tracks = Vec::with_capacity(self.tracks.len());
        for track in &self.tracks {
            let (repaired, repairs) = track.repaired()?;
            done.extend(repairs);
            tracks.push(repaired);
        }
        self.tracks = tracks;
        let dissolved = self.follow_clips(&done);
        done.extend(dissolved);
        self.dissolve_broken_links(&mut done);
        self.raise_generator(&mut done);
        debug_assert_eq!(self.index.check(&self.tracks), Ok(()));
        Ok(done)
    }

    /// L'index suit les clips que la réparation des pistes a écrits : un
    /// clip rogné en tête commence ailleurs, un clip retiré n'est plus
    /// nulle part et quitte son groupe de liens. Rend chaque groupe qu'un
    /// clip retiré a laissé seul, dissous derrière lui : c'est une écriture,
    /// elle se rapporte.
    fn follow_clips(&mut self, done: &[Repair]) -> Vec<Repair> {
        let mut dissolved = Vec::new();
        for repair in done {
            match *repair {
                Repair::ClipTrimmed { track, clip, start } => {
                    self.index.insert(clip, Placement { track, start });
                }
                Repair::ClipRemoved { clip, .. } => {
                    self.index.remove(clip);
                    if let Some(Left::Dissolved(group)) = self.links.leave(clip) {
                        dissolved.push(Repair::LinkDissolved { group });
                    }
                }
                Repair::TransitionShortened { .. }
                | Repair::TransitionRemoved { .. }
                | Repair::LinkDissolved { .. }
                | Repair::GeneratorRaised { .. } => {}
            }
        }
        dissolved
    }

    /// Dissout chaque groupe que [`Timeline::validate`] nommerait : un
    /// membre absent, ou deux membres sur une même piste. Un groupe nommé
    /// pour plusieurs fautes n'est dissous qu'une fois.
    fn dissolve_broken_links(&mut self, done: &mut Vec<Repair>) {
        let mut found = Vec::new();
        self.link_violations(&mut found);
        let broken: BTreeSet<LinkGroupId> = found
            .into_iter()
            .filter_map(|violation| match violation.kind {
                ViolationKind::BrokenLink { group } => Some(group),
                _ => None,
            })
            .collect();
        for group in broken {
            self.links.dissolve(group);
            done.push(Repair::LinkDissolved { group });
        }
    }

    /// Relève le générateur au-delà de chaque identifiant porté qu'il n'a
    /// pas servi, dans l'ordre où [`Timeline::validate`] les nomme.
    fn raise_generator(&mut self, done: &mut Vec<Repair>) {
        let unserved: Vec<AnyId> = self
            .carried_ids()
            .into_iter()
            .map(|carried| carried.id)
            .filter(|&id| !self.ids.has_served(id))
            .collect();
        for past in unserved {
            self.ids.skip_past(past);
            done.push(Repair::GeneratorRaised { past });
        }
    }
}
