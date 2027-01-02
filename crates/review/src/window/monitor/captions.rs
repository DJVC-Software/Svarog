//! Les répliques que le moniteur ne sait pas dessiner (SV-479), données à
//! la lecture pour que le serveur les incruste.
//!
//! **Le plan le dit** (`Beat::drawable`) : un glyphe que la police n'a pas,
//! ou une police que le poste n'a pas. La fenêtre le relit à chaque image,
//! depuis les sous-titres de la langue lue ; le modèle ne redemande la
//! lecture que si l'ensemble change (`domain/playback/served.rs`).

use crate::domain::{Desk, Phase, Served};
use crate::overlay::Overlay;
use crate::window::Window;

impl Window {
    /// Les répliques que le moniteur ne dessine pas, données à la lecture.
    pub(in crate::window) fn serve_captions(&mut self) {
        let Phase::Attached(desk) = self.review.phase() else {
            return;
        };
        // Les sous-titres sont au temps du projet, pas d'un bloc ouvert
        // (SV-551), et le serveur les y refuse.
        if self.inside.block().is_some() {
            self.review.serve(None);
            return;
        }
        let served = served(&mut self.screen.titles.overlay, desk);
        self.review.serve(served);
    }
}

/// Les répliques des sous-titres lus de `desk` que `overlay` ne dessine
/// pas ; `None` s'il les dessine toutes, ou hors incrustation.
pub(super) fn served(overlay: &mut Overlay, desk: &Desk) -> Option<Served> {
    let subtitles = desk.subtitles()?;
    let frame = desk.scene().facts().resolution;
    let plan = overlay.caption_plan(subtitles, (frame.width, frame.height))?;
    let mut cues: Vec<usize> = plan
        .beats
        .iter()
        .filter(|beat| !beat.drawable)
        .flat_map(|beat| beat.cues.clone())
        .collect();
    cues.sort_unstable();
    cues.dedup();
    (!cues.is_empty()).then(|| Served {
        language: subtitles.language().to_owned(),
        cues,
    })
}
