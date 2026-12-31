//! Ce que l'appui prend, et la règle qui sépare le roll du rognage
//! (SV-482).
//!
//! **Le centre d'un bord commun roule, son côté se rogne**, comme dans
//! Resolve. Deux clips d'une piste se touchent quand l'un finit à
//! l'instant même où l'autre commence : leur bord commun est une coupe.
//! Pris en son centre, la bande étroite qui la chevauche, le glissé la
//! roule, allongeant l'un de ce que l'autre perd ; pris juste à
//! l'intérieur d'un des deux clips, il rogne ce clip seul, comme un bord
//! libre. Un bord qu'aucun clip de la piste ne touche, ou que sépare un
//! trou, même d'une trame, se rogne toujours. Un calque ne roule jamais :
//! seuls les clips se touchent ici.

use svarog_timeline::{Edge, Timecode};

use super::super::edit::Glide;
use super::super::scene::{Block, ItemId, Lane, TrackId};

/// Ce que l'appui a pris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    /// Le corps d'un clip ou d'un calque : le glissé le déplace.
    Body(ItemId),
    /// Le corps d'un clip choisi avec d'autres : le glissé les déplace tous
    /// (SV-404, `flock.rs`).
    Flock(ItemId, Vec<ItemId>),
    /// Un bord d'un clip ou d'un calque, libre ou pris du côté du clip :
    /// le glissé le rogne seul.
    Edge(ItemId, Edge),
    /// La coupe d'une piste à cet instant, `Alt` tenu : le glissé y pose un
    /// fondu.
    Cut(TrackId, Timecode),
    /// Le centre du bord commun de deux clips qui se touchent, la coupe de
    /// cette piste à cet instant : le glissé la roule (SV-482, `roll.rs`).
    Roll(TrackId, Timecode),
    /// Le corps d'un clip sous `Alt` : le glissé en glisse le contenu
    /// (`slip`), ou sous `Alt+Maj` le fait coulisser entre ses voisins
    /// (`slide`) (SV-482, `glide.rs`).
    Glide(ItemId, Glide),
}

impl Hold {
    /// L'instant de la coupe que le bord `edge` du clip `block` de la
    /// piste `lane` partage avec un autre clip de la piste ; `None` pour un
    /// bord libre ou un calque.
    #[must_use]
    pub fn shared(lane: &Lane, block: &Block, edge: Edge) -> Option<Timecode> {
        let clips = lane.clips.items();
        let at = match edge {
            Edge::In => block.span.start(),
            Edge::Out => block.span.end(),
        };
        let clip = clips.iter().any(|other| other.id == block.id);
        let touched = clips.iter().any(|other| {
            let facing = match edge {
                Edge::In => other.span.end(),
                Edge::Out => other.span.start(),
            };
            other.id != block.id && facing == at
        });
        (clip && touched).then_some(at)
    }

    /// Ce que prend un appui sur le bord `edge` du clip ou du calque
    /// `block` de la piste `lane` : la coupe, à rouler, si l'appui est au
    /// centre (`centred`) d'un bord qu'un autre clip de la piste touche ;
    /// le bord de ce clip seul, à rogner, sinon.
    #[must_use]
    pub fn edge(lane: &Lane, block: &Block, edge: Edge, centred: bool) -> Self {
        match Self::shared(lane, block, edge) {
            Some(at) if centred => Self::Roll(lane.track_id.clone(), at),
            _ => Self::Edge(block.id.clone(), edge),
        }
    }
}
