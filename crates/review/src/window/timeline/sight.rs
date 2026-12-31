//! Ce que la vue montre d'une image à l'autre : son échelle, la tête de
//! lecture, le défilement des pistes, les points d'entrée et de sortie.

use std::sync::Arc;

use svarog_timeline::Timecode;

use crate::domain::{Stage, Viewport};
use crate::window::input::Wheel;
use crate::window::points::Points;

/// Ce que la vue montre : son échelle, l'instant de la tête de lecture, et
/// où en est le défilement des pistes ; et ce que la molette y a laissé en
/// deçà d'un pixel ou d'un cran.
#[derive(Debug, Clone, Copy)]
pub(in crate::window) struct Sight {
    /// La part de la timeline montrée, et à quelle échelle.
    pub(in crate::window) view: Viewport,
    /// L'instant de la tête de lecture, sur une trame dès qu'un clic dans
    /// la règle l'a posée : la coupe se fait là.
    pub(in crate::window) playhead: Timecode,
    /// Les points dont la bande des pistes a défilé depuis la première.
    pub(in crate::window) top: f32,
    pub(in crate::window) wheel: Wheel,
    /// Le nombre de pistes quand `+ Piste` a demandé un ajout, tant que la
    /// scène relue ne le dit pas fait (`rack.rs`) ; `None` sinon.
    pub(in crate::window) added: Option<usize>,
    /// Les points d'entrée et de sortie (SV-466).
    pub(in crate::window) points: Points,
}

impl Sight {
    /// Ce qu'un geste lit de la vue : son échelle, la tête de lecture, et
    /// les temps forts `beats` qui aimantent avec elle (SV-432).
    pub(in crate::window) fn stage(&self, beats: &Arc<[Timecode]>) -> Stage {
        Stage {
            view: self.view,
            playhead: self.playhead,
            beats: Arc::clone(beats),
        }
    }
}

impl Default for Sight {
    fn default() -> Self {
        Self {
            view: Viewport::default(),
            playhead: Timecode::ZERO,
            top: 0.0,
            wheel: Wheel::default(),
            added: None,
            points: Points::default(),
        }
    }
}
