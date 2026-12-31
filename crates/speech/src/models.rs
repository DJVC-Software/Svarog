//! Le magasin des modèles whisper (SV-095) : un dossier où chaque
//! [`ModelSize`] a son fichier ggml, téléchargé une fois depuis Hugging
//! Face, vérifié contre la somme SHA-256 de la table (`catalog.rs`), et
//! rendu par son chemin à chaque demande suivante sans réseau ni
//! relecture.
//!
//! ```text
//! <dir>/
//!   ggml-tiny.bin           un modèle, entier et vérifié
//!   ggml-tiny.bin.sha256    son marqueur : la somme vérifiée, au format de sha256sum
//!   ggml-base.bin.tmp       en cours de téléchargement : pas un modèle
//! ```
//!
//! [`ModelStore::ensure`] rend le chemin d'un modèle présent et vérifié —
//! le marqueur porte la somme de la table et la taille est la sienne
//! (`verify.rs`) ; un fichier là sans marqueur est relu une fois, marqué
//! s'il est bon, [`Error::ModelRejected`] et laissé sinon — le magasin ne
//! l'a pas écrit, il ne le retire pas, l'erreur nomme le chemin à retirer
//! à la main. Un modèle absent se télécharge (`download.rs`, feature
//! `remote`) : en flux vers `<fichier>.tmp` avec la somme calculée au fil
//! de l'eau, puis renommé et marqué ; une somme fausse est
//! [`Error::ChecksumMismatch`] et le provisoire est effacé, rien n'atteint
//! le nom final qui n'ait la somme attendue. Hôte, domaines de redirection
//! et délais sont fixés (docs/INGENIERIE.md § 7).
//!
//! Hors ligne ([`Network::Offline`]), un modèle absent est
//! [`Error::ModelMissing`] sans que le réseau soit tenté. C'est le
//! câblage qui le choisit, d'après `Config::offline` de
//! `platform::config` — `SVAROG_OFFLINE=1`, lue avec les autres
//! `SVAROG_*` : le crate ne lit pas l'environnement. Sans la feature
//! `remote`, [`Network::Online`] n'existe pas — le magasin sert ce qu'il
//! a, et le dit.
//!
//! Pas le `DiskCache` de `media` (SV-062) : un modèle n'est pas une entrée
//! de cache reconstructible qu'un plafond évince — `large-v3` pèse 3 Go,
//! six fois le plafond de 512 Mo de docs/INGENIERIE.md § 4.2, et il va
//! sous `Paths::data`, « à conserver », pas sous le cache. Ce qui en est
//! repris : le provisoire, le renommage, rien de partiel sous le nom
//! final. Ce qui ne l'est pas : le balayage à l'ouverture — un
//! `<fichier>.tmp` qu'un arrêt brutal a laissé reste jusqu'au prochain
//! téléchargement du même modèle, qui l'écrase ; hors ligne, il reste.
//!
//! Un `ensure` à la fois par modèle : deux fils qui voudraient le même
//! écriraient le même provisoire, le second attend et trouve le fichier
//! marqué ; deux modèles différents ne se gênent pas, `ensure(Tiny)`
//! n'attend pas un téléchargement de 3 Go. Le dossier appartient à un
//! processus, comme le cache de `media` ; deux processus sur le même
//! dossier ne sont pas couverts.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::error::Error;
use crate::port::ModelSize;

use self::catalog::Model;
#[cfg(feature = "remote")]
use self::download::{Download, Endpoint};

mod catalog;
#[cfg(feature = "remote")]
mod download;
#[cfg(test)]
mod tests;
mod verify;

/// Si le magasin peut sortir sur le réseau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    /// Télécharger ce qui manque depuis l'hôte fixé.
    #[cfg(feature = "remote")]
    Online,
    /// Ne rien télécharger : un modèle absent est [`Error::ModelMissing`].
    /// Ce que `SVAROG_OFFLINE=1` (`Config::offline`) demande.
    Offline,
}

/// Les modèles whisper sous un dossier, téléchargés et vérifiés une fois.
#[derive(Debug)]
pub struct ModelStore {
    dir: PathBuf,
    catalog: fn(ModelSize) -> Model,
    #[cfg(feature = "remote")]
    endpoint: Option<Endpoint>,
    locks: Locks,
}

/// Un verrou par [`ModelSize`] : il ne garde rien, il sérialise les
/// `ensure` d'un même modèle, et d'eux seuls.
#[derive(Debug, Default)]
struct Locks([Mutex<()>; 5]);

impl Locks {
    fn of(&self, size: ModelSize) -> &Mutex<()> {
        // Un motif plutôt qu'un indice : une taille de plus ne compile pas
        // sans son verrou, et rien ici ne peut sortir du tableau.
        let [tiny, base, small, medium, large] = &self.0;
        match size {
            ModelSize::Tiny => tiny,
            ModelSize::Base => base,
            ModelSize::Small => small,
            ModelSize::Medium => medium,
            ModelSize::Large => large,
        }
    }
}

impl ModelStore {
    /// Le magasin en `dir`, créé au premier téléchargement ; rien n'est
    /// lu ni écrit ici.
    #[must_use]
    pub fn new(dir: PathBuf, network: Network) -> Self {
        // Sans `remote`, `Offline` est la seule variante : le motif est
        // irréfutable et consomme `network`, pour que `new` garde la même
        // signature avec ou sans la feature.
        #[cfg(not(feature = "remote"))]
        let Network::Offline = network;
        Self {
            dir,
            catalog: catalog::whisper,
            #[cfg(feature = "remote")]
            endpoint: match network {
                Network::Online => Some(Endpoint::production()),
                Network::Offline => None,
            },
            locks: Locks::default(),
        }
    }

    /// Où `size` est, ou serait : `<dir>/ggml-<taille>.bin`.
    #[must_use]
    pub fn path(&self, size: ModelSize) -> PathBuf {
        self.dir.join((self.catalog)(size).file)
    }

    /// Le fichier de `size`, présent et vérifié : tel quel s'il l'est déjà,
    /// relu et marqué s'il est là sans marqueur, téléchargé sinon.
    ///
    /// Synchrone et long : depuis une tâche tokio, l'appeler par
    /// `spawn_blocking`, comme tout port ; le client bloquant est de toute
    /// façon tenu hors de l'exécuteur.
    ///
    /// # Errors
    ///
    /// [`Error::ModelMissing`] si le fichier est absent et que le magasin
    /// est hors ligne ; [`Error::ModelRejected`] si un fichier là n'a pas
    /// la somme de la table — laissé ; [`Error::ChecksumMismatch`] si un
    /// téléchargement ne l'a pas — effacé ; [`Error::ModelUnreadable`] si
    /// un fichier là ne se lit pas ; [`Error::OutputUnwritable`] si le
    /// dossier, le provisoire, le fichier ou le marqueur ne s'écrivent
    /// pas ; et, en ligne, [`Error::ModelDownloadFailed`] et
    /// [`Error::RedirectRefused`].
    pub fn ensure(&self, size: ModelSize) -> Result<PathBuf, Error> {
        let model = (self.catalog)(size);
        let path = self.dir.join(model.file);
        // Empoisonné, le verrou ne l'est que par un bogue dans un autre
        // fil ; rien ici n'est laissé à moitié sous lui.
        let _guard = self
            .locks
            .of(size)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if path.is_file() {
            return verify::present(&path, size, &model).map(|()| path);
        }
        self.download(size, &model, &path)?;
        Ok(path)
    }

    #[cfg(feature = "remote")]
    fn download(&self, size: ModelSize, model: &Model, path: &Path) -> Result<(), Error> {
        let Some(endpoint) = &self.endpoint else {
            return Err(Error::ModelMissing {
                size,
                path: path.to_path_buf(),
            });
        };
        let download = Download {
            endpoint,
            size,
            model,
        };
        // Le client bloquant refuse un fil d'exécuteur tokio : déporté,
        // comme les adaptateurs distants.
        crate::http::off_the_runtime(|| download.run(path))
    }

    #[cfg(not(feature = "remote"))]
    #[expect(
        clippy::unused_self,
        reason = "même forme que la version en ligne : `ensure` ne change pas avec la feature"
    )]
    fn download(&self, size: ModelSize, _model: &Model, path: &Path) -> Result<(), Error> {
        Err(Error::ModelMissing {
            size,
            path: path.to_path_buf(),
        })
    }
}
