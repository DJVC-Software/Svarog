//! Répertoires de cache, de données et de journaux : conventions de l'OS via
//! `directories`, surchargeables un par un depuis la configuration. Le
//! répertoire des binaires ffmpeg se surcharge de la même façon ; son défaut
//! est le `PATH`, résolu par `media`, pas ici.

use std::path::PathBuf;

use directories::ProjectDirs;
use serde::Deserialize;

const APP_NAME: &str = "svarog";

/// Surcharges, table `[paths]` de [`crate::config::Config`] ; `None` = convention de l'OS.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PathOverrides {
    /// `SVAROG_CACHE_DIR` ou `cache = "…"`.
    pub cache: Option<PathBuf>,
    /// `SVAROG_DATA_DIR` ou `data = "…"`.
    pub data: Option<PathBuf>,
    /// `SVAROG_LOG_DIR` ou `logs = "…"`.
    pub logs: Option<PathBuf>,
    /// `SVAROG_FFMPEG_DIR` ou `ffmpeg = "…"` : répertoire qui porte `ffmpeg`
    /// et `ffprobe`, cherché avant le `PATH`.
    pub ffmpeg: Option<PathBuf>,
}

/// Répertoires résolus. Rien n'est créé sur le disque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Proxys, vignettes, trames : reconstructible, effaçable.
    pub cache: PathBuf,
    /// Modèles, projets : à conserver.
    pub data: PathBuf,
    /// Journaux.
    pub logs: PathBuf,
}

/// Échec de résolution.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Aucun répertoire personnel connu : un défaut manque et rien ne le remplace.
    #[error("répertoire personnel introuvable, aucun défaut pour les chemins non surchargés")]
    HomeUnavailable,
}

impl Paths {
    /// Applique les surcharges, complète le reste par les conventions de l'OS.
    ///
    /// # Errors
    ///
    /// [`Error::HomeUnavailable`] si un répertoire non surchargé n'a pas de défaut.
    pub fn resolve(overrides: &PathOverrides) -> Result<Self, Error> {
        let defaults = ProjectDirs::from("", "", APP_NAME);
        let pick = |chosen: &Option<PathBuf>, default: fn(&ProjectDirs) -> PathBuf| match chosen {
            Some(path) => Ok(path.clone()),
            None => defaults.as_ref().map(default).ok_or(Error::HomeUnavailable),
        };
        Ok(Self {
            cache: pick(&overrides.cache, |dirs| dirs.cache_dir().to_path_buf())?,
            data: pick(&overrides.data, |dirs| dirs.data_dir().to_path_buf())?,
            logs: pick(&overrides.logs, default_logs)?,
        })
    }
}

// `directories` n'a pas de notion de journaux : XDG les range dans l'état
// (`~/.local/state`) ; Windows et macOS n'ont pas d'équivalent, d'où un
// sous-dossier des données locales.
fn default_logs(dirs: &ProjectDirs) -> PathBuf {
    dirs.state_dir()
        .unwrap_or_else(|| dirs.data_local_dir())
        .join("logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_override_replaces_only_its_directory() -> Result<(), Error> {
        let chosen = PathBuf::from("/srv/svarog-cache");
        let overrides = PathOverrides {
            cache: Some(chosen.clone()),
            ..PathOverrides::default()
        };
        let paths = Paths::resolve(&overrides)?;
        assert_eq!(paths.cache, chosen);
        assert_ne!(paths.data, chosen);
        assert_ne!(paths.logs, chosen);
        Ok(())
    }

    #[test]
    fn defaults_are_three_distinct_directories_named_after_the_application() -> Result<(), Error> {
        let paths = Paths::resolve(&PathOverrides::default())?;
        assert_ne!(paths.cache, paths.data);
        assert_ne!(paths.data, paths.logs);
        assert_ne!(paths.cache, paths.logs);
        for path in [&paths.cache, &paths.data, &paths.logs] {
            assert!(
                path.to_string_lossy().contains("svarog"),
                "{}",
                path.display()
            );
        }
        assert!(paths.logs.ends_with("logs"), "{}", paths.logs.display());
        Ok(())
    }
}
