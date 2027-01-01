//! Le port de l'analyse de stabilisation (SV-522) : ce que le serveur
//! demande pour qu'un média stabilisé ait son fichier de mouvements.
//!
//! **Le trait est ici, chez celui qui le consomme** ; l'analyse par
//! ffmpeg ([`FfmpegSteadier`]) l'implémente ci-dessous, et le moteur de
//! rendu la livre avec l'aperçu ([`Preview::steady`](crate::Preview)),
//! parce qu'elle part des mêmes binaires, trouvés une fois.
//!
//! **Le régime des médias générés** (`recipes.rs`) : une analyse par
//! média à la fois, deux sur tout le serveur, suivies par les mêmes
//! `Jobs` (`recipes/jobs.rs`) ; le résultat dans le cache du projet,
//! sous une clé, écrit à côté puis renommé (`tools/steady/`).

use std::sync::Arc;

use svarog_render::{Detect, FfmpegSteadier};

use crate::recipes::{Jobs, Progress, Running};

/// Ce qui analyse un média à stabiliser.
pub trait Steadier: Send + Sync + 'static {
    /// Vrai si l'analyse et la transformation sont là : libvidstab n'est
    /// pas dans toutes les constructions de ffmpeg.
    fn detects(&self) -> bool;

    /// L'analyse `detect`, dont chaque progression va à `progress`. Le
    /// futur rend la raison d'un échec, en clair ; lâché, il arrête le
    /// processus.
    fn analyze(&self, detect: Detect, progress: Progress) -> Running;
}

impl Steadier for FfmpegSteadier {
    fn detects(&self) -> bool {
        FfmpegSteadier::detects(self)
    }

    fn analyze(&self, detect: Detect, progress: Progress) -> Running {
        let steadier = self.clone();
        Box::pin(async move {
            let report = move |percent: svarog_render::Percent| {
                progress(f32::from(percent.value()) / 100.0);
            };
            steadier
                .detect(&detect, report)
                .await
                .map_err(|error| error.to_string())
        })
    }
}

/// Les analyses du serveur, que toutes les sessions partagent.
#[derive(Clone, Default)]
pub(crate) struct Steady {
    /// Les analyses en cours et celles qui ont échoué, par média.
    pub(crate) jobs: Arc<Jobs>,
}
