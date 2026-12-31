//! Ce qu'un rendu tait du mélange, et les pistes qu'il écrit à part
//! (SV-484).
//!
//! Un champ de la tâche, et non de la timeline : le projet n'est pas
//! touché, et le muet d'une piste dans la fenêtre reste le sien. Ce qui
//! est tu quitte le mélange et sa mesure par le master (SV-475) ; son
//! image reste, et ce qui baisse sous lui baisse encore
//! (`compile/shot.rs`). Une piste guide, elle, n'entre dans aucun rendu
//! qui ne soit pas une lecture (SV-485).

use std::path::PathBuf;

use svarog_timeline::TrackId;

use super::RenderJob;

/// Ce que le rendu tait, et ce qu'il écrit à part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mixdown {
    /// Les pistes que le mélange de ce rendu ne garde pas.
    pub silenced: Vec<TrackId>,
    /// Les pistes séparées à écrire avant le fichier.
    pub stems: Vec<Stem>,
    /// Vrai pour le son d'une lecture (SV-485) : les pistes guide s'y
    /// entendent. Faux à l'export, et le master ne les mesure jamais.
    pub audition: bool,
}

/// Une piste séparée : son seul son, gains, fondus et ducking compris,
/// sans master, en WAV flottant 32 bits, aligné sur le début de
/// l'intervalle rendu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stem {
    /// La piste à écrire.
    pub track: TrackId,
    /// Le fichier WAV.
    pub path: PathBuf,
}

impl RenderJob {
    /// La même tâche, sous `mixdown`.
    #[must_use]
    pub fn with_mixdown(self, mixdown: Mixdown) -> Self {
        Self { mixdown, ..self }
    }
}
