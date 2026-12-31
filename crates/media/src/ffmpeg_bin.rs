//! Détection et vérification des binaires ffmpeg au démarrage, pas au rendu.
//!
//! `ffmpeg` et `ffprobe` sont cherchés ensemble, d'abord dans
//! `SVAROG_FFMPEG_DIR` (table `[paths]`, clé `ffmpeg`), puis dans chaque
//! répertoire du `PATH` : le premier qui porte les deux gagne, pour ne
//! jamais apparier deux installations. Puis `ffmpeg -version` fixe la
//! version, `-filters` et `-encoders` remplissent deux catalogues gardés en
//! mémoire : le rendu consulte [`FfmpegBinaries::has_filter`] et
//! [`FfmpegBinaries::has_encoder`] sans relancer de processus.
//!
//! Le tableau des filtres requis, et la version minimale qu'il justifie,
//! sont documentés sur [`REQUIRED_FILTERS`] : ce module est privé, la
//! constante est publique.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::config::Config;
use svarog_platform::process::Command;

use crate::launch;

pub use self::error::Error;

mod catalog;
mod error;
mod locate;
mod parts;
mod version;

pub use self::parts::Parts;
pub use self::version::Version;

/// Plus ancienne version acceptée : la plus ancienne de la matrice de
/// compatibilité (SV-236), la seule sur laquelle les options et la sortie
/// des [`REQUIRED_FILTERS`] sont vérifiées. Les filtres existent avant, mais
/// leur comportement n'y est pas garanti (`xfade`, `loudnorm` et `-progress`
/// ont changé d'une version à l'autre) : on refuse au démarrage plutôt que
/// d'échouer au rendu.
pub const MIN_VERSION: Version = Version { major: 7, minor: 0 };

/// Filtres sans lesquels le moteur ne rend rien. Chacun doit figurer dans
/// `ffmpeg -filters`, sans quoi la construction est refusée d'emblée.
///
/// | Filtre          | Usage                                           | Ticket         |
/// |-----------------|-------------------------------------------------|----------------|
/// | `xfade`         | fondu vidéo sur une coupe                       | SV-075         |
/// | `acrossfade`    | fondu audio sur une coupe                       | SV-075         |
/// | `drawtext`      | calques texte                                   | SV-076         |
/// | `subtitles`     | sous-titres incrustés                           | SV-077         |
/// | `loudnorm`      | normalisation de sonie EBU R128, deux passes    | SV-084         |
/// | `scdet`         | détection de scènes                             | SV-060         |
/// | `silencedetect` | détection de silences                           | SV-059         |
/// | `concat`        | enchaînement des clips d'une piste              | SV-071, SV-074 |
/// | `amix`          | mixage des pistes audio                         | SV-074         |
///
/// Les encodeurs ne sont pas exigés : le rendu choisit parmi ceux présents
/// (SV-083).
pub const REQUIRED_FILTERS: [&str; 9] = [
    "xfade",
    "acrossfade",
    "drawtext",
    "subtitles",
    "loudnorm",
    "scdet",
    "silencedetect",
    "concat",
    "amix",
];

// `-version`, `-filters` et `-encoders` rendent en quelques millisecondes ;
// le délai n'absorbe qu'un premier lancement sur disque froid ou derrière un
// antivirus.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Les binaires trouvés, leur version et ce qu'ils savent faire.
///
/// Une valeur construite est une valeur vérifiée : version au moins
/// [`MIN_VERSION`], tous les [`REQUIRED_FILTERS`] présents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegBinaries {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    version: Version,
    filters: BTreeSet<String>,
    encoders: BTreeSet<String>,
}

impl FfmpegBinaries {
    /// Cherche les binaires, lit la version et les catalogues.
    ///
    /// Trois lancements de `ffmpeg`, aucun de `ffprobe` : les deux viennent
    /// du même répertoire, donc de la même construction. Chacun laisse sa
    /// ligne de commande, son code de sortie et sa durée dans le journal,
    /// comme les processus des adaptateurs (SV-065, `launch/traced.rs`).
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si aucun répertoire ne porte les deux binaires,
    /// [`Error::Launch`] si `ffmpeg` ne se lance pas ou dépasse le délai,
    /// [`Error::Unparseable`] si `-version` ne donne pas de version,
    /// [`Error::TooOld`] sous [`MIN_VERSION`], [`Error::MissingFilter`] pour
    /// le premier des [`REQUIRED_FILTERS`] absent de `-filters`.
    pub async fn discover(config: &Config) -> Result<Self, Error> {
        let (ffmpeg, ffprobe) = Self::locate(config)?;
        Self::probe(ffmpeg, ffprobe).await
    }

    /// Chemin de `ffmpeg`, tel que trouvé.
    #[must_use]
    pub fn ffmpeg(&self) -> &Path {
        &self.ffmpeg
    }

    /// Chemin de `ffprobe`, dans le même répertoire que `ffmpeg`.
    #[must_use]
    pub fn ffprobe(&self) -> &Path {
        &self.ffprobe
    }

    /// Version lue dans `ffmpeg -version`, au moins [`MIN_VERSION`].
    #[must_use]
    pub fn version(&self) -> Version {
        self.version
    }
}

async fn stdout_of(program: &Path, args: &[&str]) -> Result<String, Error> {
    let command = Command::new(program, args, PROBE_TIMEOUT);
    let output = launch::traced::run(&command)
        .await
        .map_err(|source| Error::Launch { source })?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
