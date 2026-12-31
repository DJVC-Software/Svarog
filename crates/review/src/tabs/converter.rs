//! La page Convertisseur (SV-371) : un lien collé, converti par yt-dlp
//! dans le dossier des conversions, suivi, arrêtable, puis importé dans le
//! projet ouvert d'un clic.
//!
//! **Les conversions vivent avec la fenêtre**, pas avec la page : changer
//! d'onglet ne les arrête pas, et leur liste se retrouve en revenant.

mod view;

use std::path::PathBuf;
use std::sync::Arc;

use egui::Ui;

use crate::convert::{Job, Link, Runner};
use crate::window::Reveal;

/// Les conversions de la fenêtre, et ce qu'il reste à importer.
#[derive(Debug, Default)]
pub struct Converter {
    /// `None` : le poste ne sait pas où ranger, la page le dit.
    runner: Option<Runner>,
    reveal: Option<Arc<dyn Reveal>>,
    typed: String,
    audio: bool,
    /// Le constat du dernier lien refusé.
    refused: Option<String>,
    jobs: Vec<Job>,
    imports: Vec<PathBuf>,
}

impl Converter {
    /// Les conversions que `runner` lance ; `reveal` montre leur dossier.
    #[must_use]
    pub fn new(runner: Runner, reveal: Arc<dyn Reveal>) -> Self {
        Self {
            runner: Some(runner),
            reveal: Some(reveal),
            ..Self::default()
        }
    }

    /// Les fichiers à importer depuis la dernière fois.
    pub(super) fn take_imports(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.imports)
    }

    /// La page ; vrai si un fichier vient d'être donné à importer.
    pub(super) fn show(&mut self, ui: &mut Ui) -> bool {
        let before = self.imports.len();
        view::page(ui, self);
        self.imports.len() > before
    }

    /// Lance la conversion du lien saisi, s'il est bon.
    fn submit(&mut self, ctx: &egui::Context) {
        let Some(runner) = &self.runner else { return };
        match Link::parse(&self.typed) {
            Ok(link) => {
                self.jobs
                    .insert(0, runner.start(link, self.audio, ctx.clone()));
                self.typed.clear();
                self.refused = None;
            }
            Err(error) => self.refused = Some(error.to_string()),
        }
    }

    /// Montre le dossier des conversions ; ce qui l'empêche devient le
    /// constat de la page.
    fn reveal(&mut self) {
        let (Some(runner), Some(reveal)) = (&self.runner, &self.reveal) else {
            return;
        };
        let folder = runner.folder().to_path_buf();
        // Le gestionnaire de fichiers n'ouvre pas un dossier absent.
        let shown = std::fs::create_dir_all(&folder).and_then(|()| reveal.reveal(&folder));
        if let Err(error) = shown {
            self.refused = Some(format!("le dossier ne s'ouvre pas : {error}"));
        }
    }
}
