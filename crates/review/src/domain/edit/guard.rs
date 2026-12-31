//! La garde d'une écriture : ce que l'échange relit sous le verrou avant
//! d'écrire, et comment il juge que la scène dit encore vrai (SV-242).
//!
//! **Une lecture par piste.** La garde nomme le clip pris et les membres de
//! son groupe, ou les deux clips d'une coupe ; l'échange relit chaque piste
//! qu'ils occupent sur l'intervalle qui les couvre
//! (`timeline_inspect { track_id, range }`). Le domaine refuse deux membres
//! d'un groupe sur une même piste (`LinkError::SameTrackLink`) : une piste
//! de la garde porte donc un seul clip gardé, ou les deux clips d'une
//! coupe, bout à bout. Tant que rien n'a bougé, l'intervalle qui les
//! couvre ne contient qu'eux, et la première page de la relecture les
//! porte, les clips y venant avant les calques et les fondus
//! (`tools/timeline/entries.rs` du serveur).
//!
//! **Un calque se garde comme un clip** (SV-351) : l'intervalle qu'un
//! geste ou l'inspecteur lui écrit est absolu, calculé sur la place que la
//! scène montre. Sa piste de titres ne porte que des calques, qui ne se
//! chevauchent pas : l'intervalle qui le couvre ne rend que lui.
//!
//! **Un rognage n'y compare que la piste** (SV-344). Sa place et sa
//! source, et celles de ses membres, son `seen` les dit au serveur, qui
//! les compare sous le verrou même de l'écriture et refuse en `stale_clip`
//! sans rien écrire. Les comparer ici aussi ne garderait rien de plus, et
//! ferait dire un même état périmé de deux façons selon que l'agent a
//! écrit avant la relecture ou après elle : « projet modifié », ou le refus
//! du serveur. La piste, elle, est ce que `seen` ne dit pas (Écarts de
//! SV-273) : un clip passé sur une autre piste au même instant y garde ses
//! quatre valeurs.
//!
//! **Puis, d'un rognage, la piste entière.** La relecture d'une piste ne
//! rend que ce qui chevauche l'intervalle relu (`Track::clips_in` du
//! domaine) : un clip que l'agent a déplacé hors de lui, sur sa piste, n'y
//! paraît pas. La garde dirait alors « projet modifié » d'un clip que
//! `seen` ferait refuser en `stale_clip`, comme un clip rogné sur place.
//! L'échange relit donc entière la piste d'un clip gardé que l'intervalle
//! ne rend pas ([`Edit::strays`]) : seul un clip qui n'y est plus, passé
//! sur une autre piste ou retiré, fait tomber la garde. Cette seconde
//! lecture ne part que sur un état déjà changé.
//!
//! **Ce que la garde ne voit pas.** La place où le geste dépose un clip :
//! un clip posé là depuis la lecture n'est pas dans la garde, et c'est le
//! serveur qui refuse le geste, en `collision`. Ni le groupe de liens des
//! clips gardés : un lien posé depuis la lecture ferait bouger au serveur
//! un membre que l'aperçu n'a pas montré ; seul `seen` le voit, pour un
//! rognage. Ni ce qui change entre la relecture et l'écriture, deux prises
//! du verrou : la garde rétrécit la course, `seen` seul la ferme.

use svarog_timeline::{Error, TimeRange};

use super::{Edit, Op, Placed};
use crate::domain::scene::{Page, TrackId};

/// Une piste de la garde, et l'intervalle qui couvre les clips gardés
/// qu'elle porte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    /// La piste relue.
    pub track: TrackId,
    /// L'intervalle relu : du début du premier clip gardé de la piste à la
    /// fin du dernier.
    pub range: TimeRange,
}

impl Edit {
    /// Ce que l'échange relit avant d'écrire : une piste par piste de la
    /// garde, dans l'ordre où la garde les nomme.
    ///
    /// # Errors
    ///
    /// Un intervalle qu'un instant n'écrit plus : les clips d'une piste
    /// trop loin l'un de l'autre pour qu'une seule fraction couvre leur
    /// écart.
    pub fn watches(&self) -> Result<Vec<Watch>, Error> {
        let mut watches: Vec<Watch> = Vec::new();
        for placed in &self.guard {
            match watches.iter_mut().find(|watch| watch.track == placed.track) {
                Some(watch) => watch.range = cover(watch.range, placed.span)?,
                None => watches.push(Watch {
                    track: placed.track.clone(),
                    range: placed.span,
                }),
            }
        }
        Ok(watches)
    }

    /// Les pistes qu'un rognage relit entières après celles de
    /// [`Edit::watches`] : celle de chaque clip gardé que `pages` ne
    /// portent pas sur sa piste, une fois chacune, dans l'ordre de la
    /// garde. Aucune pour une autre opération, que la place lue juge seule.
    #[must_use]
    pub fn strays(&self, pages: &[Page]) -> Vec<TrackId> {
        let mut tracks: Vec<TrackId> = Vec::new();
        if !matches!(self.op, Op::Trim { .. }) {
            return tracks;
        }
        let lost = self
            .guard
            .iter()
            .filter(|placed| !found(pages, placed, true));
        for placed in lost {
            if !tracks.contains(&placed.track) {
                tracks.push(placed.track.clone());
            }
        }
        tracks
    }

    /// Vrai si chaque clip de la garde est, dans l'une de `pages`, sur sa
    /// piste et, sauf pour un rognage, à l'intervalle où la scène le
    /// plaçait.
    #[must_use]
    pub fn holds(&self, pages: &[Page]) -> bool {
        let anywhere = matches!(self.op, Op::Trim { .. });
        self.guard
            .iter()
            .all(|placed| found(pages, placed, anywhere))
    }
}

/// Vrai si `placed` est, dans l'une de `pages`, sur sa piste et, sauf
/// `anywhere`, à l'intervalle où la scène le plaçait.
fn found(pages: &[Page], placed: &Placed, anywhere: bool) -> bool {
    pages
        .iter()
        .flat_map(Page::placed)
        .any(|(track, clip, span)| {
            let there = anywhere || span == placed.span;
            *track == placed.track && *clip == placed.clip && there
        })
}

/// Le plus court intervalle qui couvre `a` et `b`.
fn cover(a: TimeRange, b: TimeRange) -> Result<TimeRange, Error> {
    let start = a.start().min(b.start());
    let end = a.end().max(b.end());
    TimeRange::new(start, end.checked_sub(start)?)
}
