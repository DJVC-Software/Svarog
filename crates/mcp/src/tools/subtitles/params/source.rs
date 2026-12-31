//! D'où le texte d'une attache vient, et à quel moment il est lu.
//!
//! Le jugement des paramètres et la **lecture** du fichier sont deux temps
//! séparés, et l'outil les sépare aussi : la garde des racines ne touche
//! pas le fichier visé et peut donc jouer en premier, tandis qu'ouvrir ce
//! fichier avant d'exiger un projet ouvert ferait rendre `unreadable` là
//! où c'est `no_project` qu'il faut corriger. Ce module porte le second
//! temps, et la borne de taille qui va avec.

use std::fs;

use crate::error::ToolError;
use crate::tools::paths::CheckedPath;

use super::FromTrackParams;

use super::super::{MAX_RESPONSE_BYTES, too_large};

/// D'où le texte d'une attache vient, une fois les paramètres jugés : de
/// l'appel, ou d'un fichier déjà admis sous une racine.
pub(crate) enum Source {
    /// Le texte de `srt`, tel que l'appel le porte.
    Text(String),
    /// Le fichier de `path`, sous une racine, pas encore ouvert.
    File(CheckedPath),
    /// Le texte écrit d'après les mots de `words`, une réplique par mot.
    Words(String),
    /// La piste dont le serveur trouve les mots (SV-451), avant toute
    /// lecture : `subtitles_set` la change en [`Source::Words`].
    Track(FromTrackParams),
}

impl Source {
    /// Le paramètre que l'agent a écrit, pour que le refus le nomme : un
    /// refus qui dirait `srt` à qui a donné `path` ferait corriger le
    /// mauvais champ.
    pub(crate) const fn parameter(&self) -> &'static str {
        match self {
            Self::Text(_) => "srt",
            Self::File(_) => "path",
            Self::Words(_) | Self::Track(_) => "words",
        }
    }

    /// Le texte, lu s'il le faut.
    ///
    /// # Errors
    ///
    /// `subtitles_too_large` si le fichier pèse plus que ce que le plafond
    /// de réponse laisse passer — mesuré **avant** de le charger, sans quoi
    /// un mégaoctet entrerait en mémoire pour être refusé ensuite ;
    /// `unreadable` si le fichier ne se lit pas — absent, inaccessible,
    /// hors UTF-8.
    pub(crate) fn read(self) -> Result<String, ToolError> {
        match self {
            Self::Text(text) | Self::Words(text) => Ok(text),
            Self::File(path) => read_file(&path),
            Self::Track(_) => {
                unreachable!("`subtitles_set` change la piste en mots avant de lire")
            }
        }
    }
}

/// Le contenu du fichier, sa taille jugée avant son contenu.
///
/// La taille d'abord, et par `metadata` : `read_to_string` sur un fichier
/// d'un gigaoctet le charge entier avant que quiconque puisse le refuser.
/// Le plafond est celui de la réponse, et c'est une borne haute — le texte
/// seul ne peut pas peser plus que la réponse qui le porte ; ce que
/// l'enveloppe ajoute est mesuré ensuite, sur le texte lu.
///
/// Le refus de lecture porte le code du domaine du projet, `unreadable` :
/// c'est le même état — un fichier que le serveur ne peut pas lire — et
/// lui donner ici un second code donnerait deux refus à l'agent pour une
/// seule correction.
fn read_file(path: &CheckedPath) -> Result<String, ToolError> {
    // Le chemin est sous une racine déclarée, et l'ADR 0007 n'interdit
    // dans un message qu'un chemin absolu *hors* racines.
    let unreadable = |source| {
        ToolError::from(svarog_project::Error::Unreadable {
            path: path.as_path().to_path_buf(),
            source,
        })
    };
    let bytes = fs::metadata(path.as_path()).map_err(unreadable)?.len();
    if bytes > MAX_RESPONSE_BYTES as u64 {
        return Err(too_large(bytes, "path"));
    }
    fs::read_to_string(path.as_path()).map_err(unreadable)
}
