//! Les réglages d'un [`SvarogServer`] avant qu'il serve : ce que le
//! binaire branche (bruitages, prévisions, générateurs, effets, délais).

use std::path::PathBuf;
use std::sync::Arc;

use svarog_render::EffectBook;

use super::{Deadlines, SvarogServer};
use crate::generate::Generator;
use crate::recipes::Generators;
use crate::sfx::SfxLibrary;

impl SvarogServer {
    /// Le même serveur, avec la bibliothèque de bruitages que `add_sfx` lit
    /// (SV-476). Sans elle, `add_sfx` est refusé en `sfx_unavailable`.
    #[must_use]
    pub fn with_sfx(mut self, library: SfxLibrary) -> Self {
        self.sfx = Some(Arc::new(library));
        self
    }

    /// Le même serveur, avec le fichier de prévision que Diffusion écrit
    /// (SV-463) : `timeline_inspect` avec `checks` et `network` y lit de
    /// quoi prévoir le brouillon. Sans lui, la prévision se tait.
    #[must_use]
    pub fn with_forecasts(mut self, path: PathBuf) -> Self {
        self.forecasts = Some(Arc::new(path));
        self
    }

    /// Le même serveur, avec ce qui génère les sons de
    /// `media_import {generate}` (SV-472). Sans lui, une génération est
    /// refusée en `no_generator`.
    #[must_use]
    pub fn with_generator(mut self, generator: Arc<dyn Generator>) -> Self {
        self.generator = Some(generator);
        self
    }

    /// Le même serveur, avec les générateurs des médias générés (SV-512) ;
    /// sans eux, une recette est refusée en `no_generator`.
    #[must_use]
    pub fn with_generators(mut self, generators: Arc<dyn Generators>) -> Self {
        self.recipes.generators = Some(generators);
        self
    }

    /// Le même serveur, qui juge les effets d'extension contre `effects`
    /// (SV-510) ; le moteur de rendu les reçoit de son côté.
    #[must_use]
    pub fn with_effects(mut self, effects: EffectBook) -> Self {
        self.effects = Arc::new(effects);
        self
    }

    /// Le même serveur, sous d'autres délais limites que ceux de
    /// [`Deadlines::default`].
    #[must_use]
    pub fn with_deadlines(mut self, deadlines: Deadlines) -> Self {
        self.deadlines = deadlines;
        self
    }
}
