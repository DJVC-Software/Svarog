//! Le port des générateurs de médias (SV-512, ADR 0021) : ce que le
//! serveur demande pour juger une recette et la faire générer.
//!
//! **Le trait est ici, chez celui qui le consomme** ; le binaire
//! l'implémente sur les extensions installées et activées dans la fenêtre
//! (`svarog_review::GeneratorHost`), comme il implémente les sons générés
//! sur ses fournisseurs (`generate.rs`). Ce crate ne lance aucun
//! programme, ne lit aucun manifeste : il juge des valeurs contre le
//! générateur qu'on lui offre, et confie la génération au port.
//!
//! **Le code vient toujours d'une extension installée** (ADR 0021,
//! point 2). Un agent choisit un générateur et des valeurs, jugées contre
//! le manifeste ; il ne peut faire lancer que ce que l'utilisateur a
//! activé dans Réglages, sous l'empreinte de son manifeste.

use std::collections::BTreeSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use svarog_media::MediaIndex;
use svarog_media::generated::{GeneratorSpec, Recipe};

pub(crate) use self::jobs::{Jobs, Status};

/// Ce que le serveur tient des médias générés : les générateurs que le
/// binaire a câblés, et les générations en cours, que toutes les sessions
/// partagent.
#[derive(Clone, Default)]
pub(crate) struct Recipes {
    /// Les générateurs ; aucun si le binaire ne les a pas câblés.
    pub(crate) generators: Option<Arc<dyn Generators>>,
    /// Les générations en cours.
    pub(crate) jobs: Arc<Jobs>,
}

mod jobs;

/// Un générateur que le port offre : ce que son manifeste en dit, et la
/// version de son extension, que la clé de cache hache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Le générateur, jugé.
    pub spec: GeneratorSpec,
    /// La version de l'extension.
    pub version: String,
}

/// Une génération à mener : une recette, et le dossier vide où l'écrire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// Ce qu'il faut générer.
    pub recipe: Recipe,
    /// Le dossier, vide, où la génération écrit.
    pub output: PathBuf,
}

/// Ce qu'une progression dit : une fraction, de 0 à 1.
pub type Progress = Arc<dyn Fn(f32) + Send + Sync>;

/// Ce qu'une génération rend, un jour. Lâché, le futur arrête le
/// processus du générateur : c'est ainsi qu'on annule.
pub type Running = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Ce qui offre et mène les générateurs pour le serveur.
pub trait Generators: Send + Sync + 'static {
    /// Le générateur `generator` de l'extension `extension`.
    ///
    /// # Errors
    ///
    /// Pourquoi il n'est pas offert, en clair : extension absente,
    /// inactive, refusée, ou sans ce générateur.
    fn offer(&self, extension: &str, generator: &str) -> Result<Offer, String>;

    /// La génération `job`, dont chaque progression va à `progress`. Le
    /// futur rend la raison d'un échec, en clair.
    fn run(&self, job: Job, progress: Progress) -> Running;
}

/// Les clés que les recettes d'`index` citent encore, pour un projet
/// rangé dans `dir` : celle du fichier que chaque média sert, et celle de
/// sa recette quand son générateur est là pour la calculer — un fichier
/// généré pour la recette d'un projet fermé avant son adoption l'attend
/// sous celle-là (`launch.rs`). Ce que le ménage du cache garde (SV-518).
pub(crate) fn cited(
    generators: Option<&dyn Generators>,
    index: &MediaIndex,
    dir: &Path,
) -> BTreeSet<String> {
    let mut cited = BTreeSet::new();
    for (_, generated) in index.generated_media() {
        cited.extend(generated.served.clone());
        let recipe = &generated.recipe;
        let offer = generators.and_then(|g| g.offer(&recipe.extension, &recipe.generator).ok());
        if let Some(key) = offer.and_then(|offer| recipe.key(&offer.spec, &offer.version, dir).ok())
        {
            cited.insert(key);
        }
    }
    cited
}
