//! Les générateurs des médias générés (SV-512, ADR 0021), sur les
//! extensions que la fenêtre a installées et activées.
//!
//! **Le serveur est un autre processus que la fenêtre** : il relit à
//! chaque demande le dossier des extensions et le fichier de la confiance
//! qu'elle écrit, dans le même répertoire de données
//! (`svarog_review::GeneratorHost`). Une extension désactivée dans
//! Réglages, ou dont le manifeste a changé depuis, n'est plus offerte dès
//! la demande suivante : c'est l'utilisateur qui l'active, jamais l'agent.
//!
//! **Une génération dure au plus trente minutes.** Un rendu Blender en
//! Cycles en prend plusieurs ; au-delà, c'est un générateur figé, arrêté
//! comme tel.

use std::time::Duration;

use svarog_mcp::{Generators, Job, Offer, Progress, Running};
use svarog_platform::paths::Paths;
use svarog_review::{GenerationDemand, GeneratorHost, run_generation};

/// Le plus longtemps qu'une génération dure.
const LIMIT: Duration = Duration::from_mins(30);

/// Les générateurs des extensions activées.
pub struct Extensions {
    host: GeneratorHost,
}

impl Extensions {
    /// Les extensions sous `paths.data`, leurs journaux sous `paths.cache`.
    pub fn new(paths: &Paths) -> Self {
        Self {
            host: GeneratorHost::new(
                paths.data.join("extensions"),
                paths.data.join("extensions.json"),
                paths.cache.join("extensions"),
            ),
        }
    }
}

impl Generators for Extensions {
    fn offer(&self, extension: &str, generator: &str) -> Result<Offer, String> {
        let offered = self
            .host
            .offer(extension, generator)
            .map_err(|error| error.to_string())?;
        Ok(Offer {
            spec: offered.spec,
            version: offered.version,
        })
    }

    fn run(&self, job: Job, progress: Progress) -> Running {
        let offered = self
            .host
            .offer(&job.recipe.extension, &job.recipe.generator);
        Box::pin(async move {
            let offered = offered.map_err(|error| error.to_string())?;
            let demand = GenerationDemand {
                command: offered.command,
                dir: offered.dir,
                journal: offered.journal,
                recipe: job.recipe,
                output: job.output,
                limit: LIMIT,
            };
            run_generation(demand, move |fraction| progress(fraction))
                .await
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// Tue : un serveur qui chercherait les extensions ailleurs que là où
    /// la fenêtre les installe, et n'en trouverait jamais aucune.
    #[test]
    fn generators_are_looked_for_where_the_window_installs_extensions() {
        let paths = Paths {
            cache: PathBuf::from("/cache-svarog-essai"),
            data: PathBuf::from("/donnees-svarog-essai"),
            logs: PathBuf::from("/journaux-svarog-essai"),
        };
        let refused = Extensions::new(&paths).offer("graphes", "courbe").err();
        assert_eq!(
            refused.as_deref(),
            Some("extension « graphes » absente du dossier des extensions")
        );
    }
}
