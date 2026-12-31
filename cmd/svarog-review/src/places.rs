//! Les répertoires de la fenêtre : ceux que le serveur prendrait lui
//! aussi, et les dossiers qu'elle donne pour racines à chaque serveur.

use std::collections::BTreeMap;
use std::env;
use std::path;

use svarog_platform::config::{Config, Sources};
use svarog_platform::paths::Paths;

use crate::error::Error;
use crate::recents::{self, Recents};
use crate::{conversions, library};

/// Les récents de l'accueil, dans le répertoire de données que le serveur
/// prendrait lui aussi : celui de l'OS, ou celui que `SVAROG_DATA_DIR`
/// nomme (`crates/platform/src/config.rs`).
pub(crate) fn recents() -> Result<Recents, Error> {
    Ok(Recents::read(data_dir()?.join(recents::FILE)))
}

/// Le dossier du Convertisseur, racine de plus de chaque serveur (`conversions.rs`).
pub(crate) fn conversions() -> Result<path::PathBuf, Error> {
    conversions::made(&data_dir()?).map_err(Error::Conversions)
}

/// La bibliothèque de sons et de médias (`library.rs`).
pub(crate) fn library() -> Result<path::PathBuf, Error> {
    library::made(&data_dir()?).map_err(Error::Library)
}

/// Les dossiers de la fenêtre que chaque serveur qu'elle lance a pour
/// racines de plus : les conversions, puis la bibliothèque.
pub(crate) fn outside() -> Result<Vec<path::PathBuf>, Error> {
    Ok(vec![conversions()?, library()?])
}

/// Le répertoire de données que le serveur prendrait lui aussi, où la
/// fenêtre garde ses récents, ses onglets et ses secrets.
pub(crate) fn data_dir() -> Result<path::PathBuf, Error> {
    Ok(paths()?.data)
}

/// Les répertoires que le serveur prendrait lui aussi ; leur cache garde
/// celui de l'album de la timeline (SV-395).
pub(crate) fn paths() -> Result<Paths, Error> {
    let config = Config::load(&Sources {
        env: environment(),
        file: None,
    })?;
    Ok(Paths::resolve(&config.paths)?)
}

/// L'environnement de la fenêtre, lu avec perte comme `svarog-mcp` lit le
/// sien : une valeur qui n'est pas de l'Unicode ne l'arrête pas.
fn environment() -> BTreeMap<String, String> {
    env::vars_os()
        .map(|(name, value)| {
            let name = name.to_string_lossy().into_owned();
            (name, value.to_string_lossy().into_owned())
        })
        .collect()
}
