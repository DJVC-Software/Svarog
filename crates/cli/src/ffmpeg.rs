//! Les binaires ffmpeg d'une commande qui en a besoin : trouvés et vérifiés
//! une fois par `media`, quand la commande le demande — `svarog schema` ou
//! `svarog completions` n'ont pas à trouver ffmpeg pour s'exécuter, ni à
//! échouer s'il manque.
//!
//! `FfmpegBinaries::discover` est asynchrone et la CLI ne l'est pas : la
//! détection bloque sur un exécuteur `current_thread` créé pour elle, la
//! recette de `media::launch`. Il se construit en microsecondes et meurt
//! avec la détection.

use svarog_media::FfmpegBinaries;
use svarog_platform::config::Config;

use crate::error::Error;

/// Cherche `ffmpeg` et `ffprobe` (`SVAROG_FFMPEG_DIR`, puis le `PATH`) et
/// vérifie leur version et leurs filtres.
///
/// # Errors
///
/// [`Error::Runtime`] si l'exécuteur ne démarre pas ; [`Error::Binaries`]
/// avec ce que `media` a trouvé à redire, code 3 dans les deux cas.
pub(crate) fn binaries(config: &Config) -> Result<FfmpegBinaries, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|source| Error::Runtime { source })?;
    Ok(runtime.block_on(FfmpegBinaries::discover(config))?)
}
