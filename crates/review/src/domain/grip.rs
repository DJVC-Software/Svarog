//! Le geste à la souris, de l'appui au relâchement (SV-242).
//!
//! Pur : ni egui, ni serveur. L'adaptateur dit ce que l'appui a pris
//! ([`Hold`]), puis à chaque image de combien de pixels le pointeur s'est
//! écarté de l'appui et au-dessus de quelle piste il est. Le geste tient
//! l'aperçu ([`Grip::preview`]) et, au relâchement, rend l'opération et sa
//! garde, ou rien ([`Grip::release`]).
//!
//! **Aucun appel pendant le geste.** Rien ici ne parle au serveur : un
//! glissé de deux cents images calcule deux cents aperçus, et ce n'est
//! qu'au relâchement qu'une opération est rendue, une seule.
//!
//! **L'écart se compte depuis l'appui**, en pixels entiers, jamais en
//! cumulant les pas d'une image à l'autre : un instant tiré reste sur la
//! grille de 1/640 s de la vue (`Viewport::span_of`), puis l'aimant le pose
//! sur une trame. L'échelle et la tête de lecture sont celles de l'appui.
//!
//! **Ce qui ne rend rien.** Un appui que la scène refuse (`edit/party.rs`) :
//! les images suivantes et le relâchement n'y changent rien. Un écart qui
//! revient, aimanté, à la place d'où le clip est parti. Échap
//! ([`Grip::cancel`]), avant le relâchement. Un écart qu'un instant
//! n'écrit plus.
//!
//! **La piste visée.** Un déplacement va sur la piste sous le pointeur ;
//! au-dessus d'une piste verrouillée, ou d'aucune, la dernière visée reste.
//! Un rognage et un fondu restent sur la piste de l'appui.
//!
//! **Une sélection se déplace ensemble** (SV-404, `flock.rs`) : le corps
//! d'un clip choisi avec d'autres les emporte tous, en un seul lot.
//!
//! **Un calque se prend comme un clip** (SV-351) : son corps le déplace,
//! un bord le rogne, mais toujours sur sa piste, qu'un `update` ne change
//! pas (`layer.rs`).
//!
//! **Un média se porte de la liste sur une piste** (SV-350) : un geste à
//! lui, qui ne prend rien de la scène à l'appui et pose un clip neuf au
//! dépôt ([`Carry`], `carry.rs`).
//!
//! **Trois gestes de précision** (SV-482) : le bord commun de deux clips
//! qui se touchent roule leur coupe (`hold.rs`, `roll.rs`) ; sous Alt, le
//! corps d'un clip en glisse le contenu, sous Alt+Maj le fait coulisser
//! (`glide.rs`). Leur écart s'arrête aux limites des sources (`room.rs`),
//! et la bulle le dit ([`Grip::readout`]).

mod carry;
mod flock;
mod glide;
mod hold;
mod layer;
mod reach;
mod readout;
mod roll;
mod room;
#[cfg(test)]
mod tests;

pub use carry::{Carry, Spot};
pub use hold::Hold;
pub use readout::{Gesture, Readout};

use std::sync::Arc;

use svarog_timeline::{Edge, Error, Timecode};

use super::edit::{self, Cut, Edit, Party, Placed, Preview, lane};
use super::scene::{ItemId, Scene, TrackId};
use super::snap::Magnet;
use super::view::Viewport;

use flock::Flock;
use glide::Gliding;
use reach::{Proposal, Pull};
use roll::Rolling;

/// Ce que la vue montre à l'appui.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// L'échelle, qui dit ce que valent les pixels du glissé.
    pub view: Viewport,
    /// La tête de lecture, qui aimante comme un bord.
    pub playhead: Timecode,
    /// Les temps forts des musiques de la timeline, en temps de piste, qui
    /// aimantent aussi (SV-432) ; vide sans musique analysée.
    pub beats: Arc<[Timecode]>,
}

/// Le geste en cours, s'il y en a un.
#[derive(Debug, Default)]
pub struct Grip {
    held: Option<Held>,
}

/// Un appui que la scène a admis, et ce que le dernier écart propose.
#[derive(Debug)]
struct Held {
    taken: Taken,
    stage: Stage,
    magnet: Magnet,
    proposal: Option<Proposal>,
    /// Ce que la bulle dit d'un roll, d'un slip ou d'un slide (SV-482).
    readout: Option<Readout>,
}

/// Ce que l'appui tient.
#[derive(Debug)]
enum Taken {
    /// Un clip à déplacer, et la piste visée.
    Body(Party, TrackId),
    /// Une sélection à déplacer, et la piste visée par le clip pris.
    Flock(Flock, TrackId),
    /// Un clip à rogner par cette borne.
    Edge(Party, Edge),
    /// Une coupe où poser un fondu.
    Cut(Cut),
    /// Un calque à déplacer sur sa piste, ou à rogner par cette borne.
    Layer(Placed, Option<Edge>),
    /// Une coupe à rouler (SV-482).
    Roll(Rolling),
    /// Un clip dont glisser le contenu, ou à faire coulisser (SV-482).
    Glide(Gliding),
}

impl Grip {
    /// Un appui sur ce que `hold` nomme dans `scene`, la vue montrant
    /// `stage`. Il remplace tout geste en cours.
    ///
    /// Un appui que la scène refuse — un clip ou une coupe qu'elle ne porte
    /// pas, une piste verrouillée, la sienne ou celle d'un membre — ne
    /// commence aucun geste.
    pub fn press(&mut self, scene: &Scene, stage: Stage, hold: Hold) {
        let magnet = Magnet::new(scene.frame_rate(), stage.view);
        self.held = Taken::of(scene, hold).map(|taken| Held {
            readout: taken.gesture().map(Readout::at_rest),
            taken,
            stage,
            magnet,
            proposal: None,
        });
    }

    /// Vrai si un appui sur ce que `hold` nomme dans `scene` commencerait
    /// un geste : ce que la vue promet au survol, et rien de plus.
    #[must_use]
    pub fn takes(scene: &Scene, hold: Hold) -> bool {
        Taken::of(scene, hold).is_some()
    }

    /// Le pointeur à `dx` pixels de l'appui, vers la fin si positif, et
    /// au-dessus de la piste `over`, s'il en survole une.
    pub fn drag(&mut self, scene: &Scene, dx: i32, over: Option<&TrackId>) {
        let Some(held) = &mut self.held else {
            return;
        };
        if let Taken::Body(_, target) | Taken::Flock(_, target) = &mut held.taken {
            let open = over
                .and_then(|track| lane(scene, track))
                .filter(|lane| !lane.locked);
            if let Some(lane) = open {
                target.clone_from(&lane.track_id);
            }
        }
        // Un écart qu'un instant n'écrit plus ne propose rien : l'aperçu
        // tombe, et le relâchement n'envoie rien.
        match held.propose(scene, dx) {
            Ok(Proposed::Free(proposal)) => held.proposal = proposal,
            Ok(Proposed::Held(glided)) => {
                held.proposal = glided.proposal;
                held.readout = Some(glided.readout);
            }
            Err(_) => held.proposal = None,
        }
    }

    /// Le relâchement : l'opération que le dernier écart propose, et le
    /// geste est fini. `None` s'il n'en propose aucune, après Échap, ou
    /// sans geste en cours.
    #[must_use]
    pub fn release(&mut self) -> Option<Edit> {
        self.held.take()?.proposal.map(|proposal| proposal.edit)
    }

    /// Échap : le geste est abandonné, et le relâchement ne rendra rien.
    pub fn cancel(&mut self) {
        self.held = None;
    }

    /// Ce que l'aperçu montre, à la place de ce que la scène porte ; `None`
    /// quand rien n'est proposé, et la scène se montre telle quelle.
    #[must_use]
    pub fn preview(&self) -> Option<&Preview> {
        let proposal = self.held.as_ref()?.proposal.as_ref()?;
        Some(&proposal.preview)
    }
}

impl Taken {
    /// Ce qu'un appui sur ce que `hold` nomme prend dans `scene` ; `None`
    /// si la scène le refuse (`edit/party.rs`). Un identifiant qu'aucun
    /// clip ne porte peut être celui d'un calque.
    fn of(scene: &Scene, hold: Hold) -> Option<Self> {
        let layer =
            |id: &ItemId, edge| edit::layer(scene, id).map(|(placed, _)| Self::Layer(placed, edge));
        match hold {
            Hold::Body(id) => match Party::take(scene, &id) {
                Some(party) => {
                    let own = party.piece.track.clone();
                    Some(Self::Body(party, own))
                }
                None => layer(&id, None),
            },
            Hold::Edge(id, edge) => match Party::take(scene, &id) {
                Some(party) => Some(Self::Edge(party, edge)),
                None => layer(&id, Some(edge)),
            },
            Hold::Cut(track, at) => Cut::take(scene, &track, at).map(Self::Cut),
            Hold::Flock(lead, others) => Flock::take(scene, &lead, &others).map(|flock| {
                let own = flock.lead.piece.track.clone();
                Self::Flock(flock, own)
            }),
            Hold::Roll(track, at) => Rolling::take(scene, &track, at).map(Self::Roll),
            Hold::Glide(id, glide) => Gliding::take(scene, &id, glide).map(Self::Glide),
        }
    }

    /// Le geste de précision que l'appui tient, s'il en tient un.
    const fn gesture(&self) -> Option<Gesture> {
        match self {
            Self::Roll(_) => Some(Gesture::Roll),
            Self::Glide(gliding) => Some(gliding.gesture()),
            _ => None,
        }
    }
}

/// Ce que propose un écart : l'opération d'un geste ordinaire, ou celle
/// d'un geste de précision avec ce que sa bulle en dit.
enum Proposed {
    Free(Option<Proposal>),
    Held(readout::Glided),
}

impl Held {
    /// Ce que propose un écart de `dx` pixels depuis l'appui.
    fn propose(&self, scene: &Scene, dx: i32) -> Result<Proposed, Error> {
        let pull = Pull {
            shift: self.stage.view.span_of(dx),
            magnet: self.magnet,
            playhead: self.stage.playhead,
            beats: Arc::clone(&self.stage.beats),
            frame: Timecode::from_frames(1, scene.frame_rate())?,
            rate: scene.frame_rate(),
        };
        match &self.taken {
            Taken::Roll(rolling) => match lane(scene, rolling.track()) {
                Some(lane) => roll::rolled(rolling, lane, &pull).map(Proposed::Held),
                None => Ok(Proposed::Free(None)),
            },
            Taken::Glide(gliding) => glide::glided(gliding, scene, &pull).map(Proposed::Held),
            _ => self.plain(scene, &pull).map(Proposed::Free),
        }
    }

    /// Ce que propose `pull` à un geste ordinaire : déplacer, rogner, fondre.
    fn plain(&self, scene: &Scene, pull: &Pull) -> Result<Option<Proposal>, Error> {
        match &self.taken {
            Taken::Body(party, target) => match lane(scene, target) {
                Some(lane) => reach::moved(party, lane, pull, &[]),
                None => Ok(None),
            },
            Taken::Flock(flock, target) => match lane(scene, target) {
                Some(lane) => flock::moved(flock, scene, lane, pull),
                None => Ok(None),
            },
            Taken::Edge(party, edge) => match lane(scene, &party.piece.track) {
                Some(lane) => reach::trimmed(party, *edge, lane, pull),
                None => Ok(None),
            },
            Taken::Cut(cut) => reach::faded(cut, pull),
            Taken::Layer(placed, edge) => match lane(scene, &placed.track) {
                Some(lane) => layer::pulled(placed, *edge, lane, pull),
                None => Ok(None),
            },
            Taken::Roll(_) | Taken::Glide(_) => Ok(None),
        }
    }
}
