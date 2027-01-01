//! Ce qu'une page de `timeline_inspect` demande, une fois jugé.

use svarog_timeline::{MediaId, Timeline};

use crate::error::ToolError;
use crate::tools::timeline::entries::Filter;

/// Ce qu'un appel demande, une fois jugé.
pub(in crate::tools::timeline) struct Query {
    /// La piste et l'intervalle à lire.
    pub(in crate::tools::timeline) filter: Filter,
    /// La page demandée, absente pour la première.
    pub(in crate::tools::timeline) cursor: Option<String>,
    /// Le nombre d'éléments de la page.
    pub(in crate::tools::timeline) limit: usize,
    /// La piste nommée par son nom, que l'état seul résout.
    pub(in crate::tools::timeline) named: Option<String>,
    /// Le bloc dont le contenu se lit (SV-526) ; `None` pour la timeline
    /// du projet.
    pub(in crate::tools::timeline) block: Option<MediaId>,
}

impl Query {
    /// La piste nommée par son nom, trouvée sur `timeline` (SV-430).
    ///
    /// # Errors
    ///
    /// `unknown_track_name` et `ambiguous_track_name` du domaine.
    pub(in crate::tools::timeline) fn resolve(
        &mut self,
        timeline: &Timeline,
    ) -> Result<(), ToolError> {
        if let Some(name) = &self.named {
            self.filter.track = Some(timeline.track_named(name)?);
        }
        Ok(())
    }
}
