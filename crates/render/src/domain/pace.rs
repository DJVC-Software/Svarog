//! L'allure de l'encodeur logiciel (SV-449) : le réglage de x264 et x265
//! qui échange du poids contre du temps, pour une tâche et non pour une
//! sortie. `render_start` ne le publie pas : un envoi garde le réglage
//! par défaut de l'encodeur.
//!
//! **Pourquoi une lecture le change.** Un morceau de lecture dure deux
//! secondes, et le réglage par défaut (`medium`) coûte surtout à son
//! démarrage. Mesuré sur ffmpeg 9.0.3, poste chargé (charge 28 sur 12
//! cœurs), deux secondes de 1080p à CRF 28 : 3,27 s en `medium`, 1,47 s
//! en `veryfast`, 0,80 s en `ultrafast`. Le fichier pèse plus lourd, ce
//! qu'un moniteur ne voit pas.

use super::RenderJob;

/// L'allure de l'encodeur logiciel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pace {
    /// Le réglage par défaut de l'encodeur : ce qu'un envoi demande.
    #[default]
    Delivery,
    /// Le plus rapide (`ultrafast`) : ce qu'une lecture de contrôle
    /// demande, au prix du poids.
    Draft,
}

impl RenderJob {
    /// La même tâche, encodée à l'allure `pace`.
    #[must_use]
    pub fn with_pace(self, pace: Pace) -> Self {
        Self { pace, ..self }
    }
}
