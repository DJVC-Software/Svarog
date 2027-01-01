//! Les blocs imbriqués côté serveur (SV-525, ADR 0023) : quels pré-rendus
//! le projet demande, où ils se rangent, lesquels lancer.
//!
//! **Une clé par contenu** : celle que la médiathèque calcule du contenu
//! écrit, des réglages de la timeline et de l'empreinte de chaque média
//! cité ([`MediaIndex::nest_key`]). Un bloc dont un média cité n'a pas
//! encore de fichier — un autre bloc en cours de rendu, un média généré —
//! n'a pas de clé : il attend, et l'adoption de ce qu'il cite le relance.
//!
//! **Le cache du projet, au régime des médias générés** :
//! `<projet>.svarog.d/nested/<clé>.mkv`, écrit d'abord sous
//! `.<clé>.partial.mkv` puis renommé, si bien qu'un fichier nommé par sa
//! clé est toujours un rendu complet (`launch.rs`).

use std::path::{Path, PathBuf};

use svarog_media::MediaIndex;
use svarog_timeline::{MediaId, TimelineSettings};

mod launch;
mod report;
mod wait;

pub(in crate::tools) use self::wait::unrendered;

/// L'extension d'un pré-rendu.
const EXTENSION: &str = "mkv";

/// Un pré-rendu qu'un bloc demande.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Wanted {
    /// Le bloc.
    media: MediaId,
    /// La clé de son contenu.
    key: String,
}

impl Wanted {
    /// Son fichier dans le cache `dir`.
    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.{EXTENSION}", self.key))
    }

    /// Le fichier où le rendu s'écrit avant d'être renommé.
    fn partial(&self, dir: &Path) -> PathBuf {
        dir.join(format!(".{}.partial.{EXTENSION}", self.key))
    }
}

/// Les pré-rendus que les blocs de `index` demandent aux réglages
/// `settings` : ceux dont le fichier servi n'est pas celui de leur clé.
fn wanted(index: &MediaIndex, settings: TimelineSettings) -> Vec<Wanted> {
    index
        .nested_media()
        .filter_map(|(media, nested)| {
            let key = index.nest_key(media, settings)?;
            let served = nested.served.as_deref() == Some(key.as_str());
            (!served || index.entry(media).is_none()).then_some(Wanted { media, key })
        })
        .collect()
}
