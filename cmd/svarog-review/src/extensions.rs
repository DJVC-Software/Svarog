//! Les extensions (SV-407, ADR 0019), sur le disque : leur dossier
//! `extensions/` des données, créé au lancement comme la bibliothèque
//! (`library.rs`) pour que l'utilisateur sache où les déposer, et le
//! fichier de la confiance donnée dans Réglages, à côté des clés Buffer
//! et comme elles lisible de son seul propriétaire (`private.rs`).
//!
//! **Les extensions actives se lisent une fois, au lancement** : c'est là
//! que la fenêtre choisit de servir son projet en HTTP. Une extension
//! activée ensuite attend la prochaine ouverture d'un projet ; Réglages le
//! dit. Son connecteur, lui, se branche dès Recharger (SV-507).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use svarog_review::{
    Bench, Catalog, DEFAULT_PACKAGE_INDEX, Found, Outlets, Packages, Session, TRUST, Trust, Wake,
};
use tokio::runtime::Handle;

use crate::private::PrivateFile;

/// Le dossier des extensions, dans le répertoire de données.
const DIR: &str = "extensions";

/// Les extensions trouvées au lancement, et le fichier de leur confiance.
pub struct Shelf {
    pub catalog: Catalog,
    pub trust: PrivateFile,
    /// Où va la sortie d'erreur de chaque extension.
    journals: PathBuf,
}

/// Ce que la fenêtre lance pour le projet qu'elle ouvre : les extensions
/// actives au lancement, et où va leur sortie d'erreur.
#[derive(Clone)]
pub struct Mount {
    actives: Vec<Found>,
    journals: PathBuf,
}

impl Shelf {
    /// Les extensions du répertoire de données `data`, leur dossier créé
    /// s'il manque ; la sortie d'erreur de chacune ira sous `journals`.
    pub fn read(data: &Path, journals: PathBuf) -> io::Result<Self> {
        let root = data.join(DIR);
        fs::create_dir_all(&root)?;
        let trust = PrivateFile::new(data.join(TRUST));
        // L'index du catalogue (SV-529) : le dépôt public, sauf si
        // `SVAROG_PACKAGES_INDEX` en nomme un autre. Il n'est lu qu'à
        // l'ouverture de l'onglet.
        let index = std::env::var("SVAROG_PACKAGES_INDEX")
            .unwrap_or_else(|_| DEFAULT_PACKAGE_INDEX.to_owned());
        let catalog =
            Catalog::new(root, Trust::read(&trust.read())).with_packages(Packages::new(index));
        Ok(Self {
            catalog,
            trust,
            journals,
        })
    }

    /// Les connecteurs que les extensions actives fournissent à Diffusion
    /// (SV-498) : leurs processus appartiennent à la fenêtre, lancés au
    /// premier besoin.
    pub fn outlets(&self) -> Outlets {
        Outlets::new(&self.catalog.actives(), &self.journals)
    }

    /// Ce qu'un projet ouvert lancera.
    pub fn mount(&self) -> Mount {
        Mount {
            actives: self.catalog.actives(),
            journals: self.journals.clone(),
        }
    }
}

impl Mount {
    /// Les extensions que Recharger a relues (SV-498) : celles que le
    /// prochain projet ouvert lancera.
    pub fn replace(&mut self, actives: &[Found]) {
        actives.clone_into(&mut self.actives);
    }

    /// Vrai si au moins une extension est active : le projet se sert
    /// alors en HTTP.
    pub fn any(&self) -> bool {
        !self.actives.is_empty()
    }

    /// Les extensions actives lancées sur `runtime`, montant par
    /// `session`, réveillant `ctx` ; aucune s'il n'y en a pas.
    pub fn bench(&self, runtime: &Handle, session: Session, ctx: &egui::Context) -> Option<Bench> {
        if !self.any() {
            return None;
        }
        let wake: Arc<dyn Wake> = Arc::new(ctx.clone());
        let actives = self.actives.clone();
        Some(Bench::start(
            runtime,
            actives,
            &self.journals,
            (session, wake),
        ))
    }
}
