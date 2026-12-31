//! Les coups d'œil de la timeline (SV-395) : l'image d'un média à un
//! instant, pour la bande d'un clip vidéo, et ses pics audio, pour la forme
//! d'onde d'un clip audio, et ses temps forts (SV-432). La fenêtre ne connaît aucun chemin de média :
//! c'est le serveur qui les rend, `preview` pour l'image, `media_analyze`
//! pour les pics.
//!
//! **Hors du bureau, comme l'image du moniteur** (`monitor.rs`) : un coup
//! d'œil n'écrit rien et ne change pas la scène, et un geste n'a pas à
//! l'attendre. **Un seul en vol** : le client fait partir les appels dans
//! l'ordre, et une écriture proposée pendant un coup d'œil part après lui ;
//! un seul la retarde d'un seul échange.
//!
//! **La dernière liste gagne.** À chaque image, la fenêtre redit tout ce
//! qui lui manque, dans l'ordre où elle le veut ; la liste précédente est
//! oubliée. Un clip sorti de la vue, ou un zoom qui change la grille, ne
//! laisse pas derrière lui des demandes que plus rien ne montrera.
//!
//! **Ce qui arrive attend la fenêtre** : elle le reprend à l'image
//! suivante ([`Review::glanced`]) pour le garder dans son cache. Un refus y
//! arrive aussi, pour qu'elle ne redemande pas sans fin ce que le serveur
//! ne sait pas rendre.

use std::collections::VecDeque;
use std::mem;

use svarog_timeline::Timecode;

use super::{Call, Phase, Review, Said, Shot};

/// Ce qu'on regarde d'un média, nommé par l'identifiant que le catalogue
/// lui donne.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Glance {
    /// Son image à un instant de sa source.
    Still {
        /// L'identifiant du média.
        media: String,
        /// L'instant de sa source.
        at: Timecode,
    },
    /// Ses pics audio, sur tout le média, en ce nombre de seaux.
    Wave {
        /// L'identifiant du média.
        media: String,
        /// Le nombre de seaux.
        buckets: u32,
    },
    /// Ses temps forts, débuts de mesure, en temps de sa source (SV-432).
    Bars {
        /// L'identifiant du média.
        media: String,
    },
    /// Tous ses temps, en temps de sa source, que l'aimant prend
    /// (SV-452) ; l'album les garde comme des temps forts.
    Beats {
        /// L'identifiant du média.
        media: String,
    },
}

/// Minimum, maximum et valeur efficace d'un seau, en millièmes de la
/// pleine échelle : le serveur les arrondit déjà au millième, et des
/// entiers laissent une réponse se comparer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peak {
    /// L'échantillon le plus bas.
    pub min: i16,
    /// L'échantillon le plus haut.
    pub max: i16,
    /// L'énergie du seau.
    pub rms: i16,
}

/// Ce qu'un coup d'œil a rendu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sight {
    /// L'image demandée.
    Still(Shot),
    /// Les pics demandés.
    Wave(Vec<Peak>),
    /// Les temps forts, ou les temps, demandés, dans l'ordre.
    Bars(Vec<Timecode>),
}

/// Un coup d'œil répondu : ce qu'on regardait, et ce qu'on a vu ou ce qui
/// l'a empêché.
pub type Glanced = (Glance, Result<Sight, Said>);

/// Les coups d'œil d'une fenêtre : celui en vol, ceux qui attendent, et les
/// réponses que la fenêtre n'a pas encore reprises.
#[derive(Debug)]
pub(super) struct Glances {
    flying: Option<Glance>,
    waiting: VecDeque<Glance>,
    landed: Vec<Glanced>,
}

impl Glances {
    pub(super) const fn new() -> Self {
        Self {
            flying: None,
            waiting: VecDeque::new(),
            landed: Vec::new(),
        }
    }

    /// Le prochain qui attend, mis en vol s'il n'y en a aucun.
    fn launch(&mut self) -> Option<Call> {
        if self.flying.is_some() {
            return None;
        }
        let next = self.waiting.pop_front()?;
        self.flying = Some(next.clone());
        Some(Call::Glance(next))
    }
}

impl Review {
    /// `wanted`, tout ce qui manque à la fenêtre dans l'ordre où elle le
    /// veut, remplace la liste précédente : rend l'appel à envoyer si aucun
    /// coup d'œil n'est en vol. Celui en vol n'est pas redemandé ; rien ne
    /// part hors d'une scène montrée.
    #[must_use]
    pub fn glance(&mut self, wanted: Vec<Glance>) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        let glances = &mut self.glances;
        let flying = glances.flying.as_ref();
        glances.waiting = wanted
            .into_iter()
            .filter(|glance| Some(glance) != flying)
            .collect();
        glances.launch()
    }

    /// Les réponses arrivées depuis la dernière reprise.
    pub fn glanced(&mut self) -> Vec<Glanced> {
        mem::take(&mut self.glances.landed)
    }

    /// La réponse du coup d'œil en vol, gardée pour la fenêtre ; rend le
    /// suivant qui attend.
    pub(super) fn looked(&mut self, seen: Result<Sight, Said>) -> Option<Call> {
        let glances = &mut self.glances;
        if let Some(glance) = glances.flying.take() {
            glances.landed.push((glance, seen));
        }
        glances.launch()
    }
}
