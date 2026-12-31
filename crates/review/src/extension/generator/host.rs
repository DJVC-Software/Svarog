//! Le générateur qu'une recette nomme, parmi les extensions installées et
//! activées dans Réglages (SV-512, ADR 0019).
//!
//! **Relu à chaque demande** : le dossier des extensions et le fichier de
//! la confiance sont ceux que la fenêtre écrit, et le serveur est un autre
//! processus qu'elle. Une extension désactivée, ou dont le manifeste a
//! changé depuis son activation, est refusée dès la demande suivante,
//! sans rien redémarrer ; c'est le geste de l'utilisateur qui l'a
//! activée, jamais celui de l'agent.

use std::fs;
use std::path::PathBuf;

use svarog_media::generated::GeneratorSpec;

use crate::extension::catalog::scan;
use crate::extension::trust::Trust;

/// Où trouver les extensions et la confiance qu'on leur donne.
#[derive(Clone, Debug)]
pub struct Host {
    root: PathBuf,
    trust: PathBuf,
    journals: PathBuf,
}

/// Un générateur trouvé, et de quoi le lancer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    /// Ce que le manifeste en dit.
    pub spec: GeneratorSpec,
    /// La version de l'extension, que la clé de cache hache.
    pub version: String,
    /// Sa commande, telle que le manifeste l'écrit.
    pub command: Vec<String>,
    /// Le dossier de l'extension, d'où la commande se lance.
    pub dir: PathBuf,
    /// Le fichier où sa sortie d'erreur s'écrit.
    pub journal: PathBuf,
}

/// Pourquoi une recette ne trouve pas son générateur.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    /// Aucune extension de ce nom n'est installée.
    #[error("extension « {0} » absente du dossier des extensions")]
    Missing(String),
    /// Elle est installée, mais pas activée sous son manifeste actuel.
    #[error("extension « {0} » inactive : l'activer dans Réglages › Extensions de la fenêtre")]
    Inactive(String),
    /// Son manifeste est refusé.
    #[error("extension « {name} » refusée : {reason}")]
    Refused {
        /// L'extension.
        name: String,
        /// Ce que le manifeste enfreint.
        reason: String,
    },
    /// Elle ne fournit pas ce générateur.
    #[error("extension « {extension} » : aucun générateur « {generator} »")]
    NoGenerator {
        /// L'extension.
        extension: String,
        /// Le générateur demandé.
        generator: String,
    },
}

impl Host {
    /// Les extensions du dossier `root`, la confiance du fichier `trust`,
    /// les journaux sous `journals`.
    #[must_use]
    pub const fn new(root: PathBuf, trust: PathBuf, journals: PathBuf) -> Self {
        Self {
            root,
            trust,
            journals,
        }
    }

    /// Le générateur `generator` de l'extension `extension`, si elle est
    /// installée, valide et activée.
    ///
    /// # Errors
    ///
    /// [`HostError`] dit lequel des quatre manque.
    pub fn offer(&self, extension: &str, generator: &str) -> Result<Offered, HostError> {
        let found = scan(&self.root)
            .into_iter()
            .find(|found| found.folder == extension)
            .ok_or_else(|| HostError::Missing(extension.to_owned()))?;
        let manifest = found.manifest.clone().map_err(|error| HostError::Refused {
            name: extension.to_owned(),
            reason: error.to_string(),
        })?;
        // Absent ou illisible, le fichier ne fait confiance à rien.
        let trust = Trust::read(&fs::read(&self.trust).unwrap_or_default());
        if !trust.active(&found) {
            return Err(HostError::Inactive(extension.to_owned()));
        }
        let spec = manifest
            .generators
            .into_iter()
            .find(|spec| spec.id == generator)
            .ok_or_else(|| HostError::NoGenerator {
                extension: extension.to_owned(),
                generator: generator.to_owned(),
            })?;
        Ok(Offered {
            spec,
            version: manifest.version,
            command: manifest.command,
            dir: found.dir,
            journal: self.journals.join(format!("{extension}.generate.log")),
        })
    }
}
