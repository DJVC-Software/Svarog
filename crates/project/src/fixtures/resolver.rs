//! Le port de résolution des médias, en double : une table de chemins, un
//! compteur d'appels, et pas une ligne qui touche au disque.
//!
//! Le critère de SV-117 exige que l'aller-retour d'un montage soit jouable
//! **sans réseau** et sans média sur le disque, et il exige la preuve que
//! l'import ne sonde rien de sa propre initiative : mesuré,
//! `to_otio(fixtures::multitrack())` n'écrit pas un `target_url`, donc son
//! import ne doit demander aucune identité. Une épreuve qui ne compterait pas
//! les appels ne pourrait pas tomber sur un import qui sonde « au cas où » —
//! d'où le compteur, et d'où le fait que les appels soient rendus **avec leurs
//! chemins**, pour qu'une épreuve puisse les recopier à la main.
//!
//! Le double ne remplace pas le vrai port : celui de l'appelant tient l'index
//! du projet et son générateur d'identifiants
//! ([`MediaIndex::import`](svarog_media::MediaIndex::import)), sonde le
//! fichier et l'identifie par son contenu. Ici, une table dit ce que l'index
//! est censé porter, et [`Resolutions::otherwise`] dit ce qu'il répond du
//! reste : les quatre refus d'[`Unresolved`] se jouent ainsi sans qu'aucun
//! fichier existe.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use svarog_timeline::MediaId;

use crate::port::{MediaResolver, Unresolved};

/// Ce qu'un appelant répond à l'import, et ce que l'import lui a demandé.
#[derive(Debug)]
pub struct Resolutions {
    /// Les chemins dont l'index porte le contenu, et sous quelle identité.
    answers: BTreeMap<PathBuf, MediaId>,
    /// Ce qu'elle répond d'un chemin absent de la table.
    otherwise: Unresolved,
    /// Les chemins reçus, dans l'ordre, y compris deux fois le même : c'est
    /// leur nombre qui dit si l'import a mémoïsé, et leur contenu qui dit
    /// contre quoi il a résolu une URL.
    calls: Vec<PathBuf>,
}

impl Default for Resolutions {
    /// Un index vide qui n'a aucun des médias qu'on lui présente.
    fn default() -> Self {
        Self {
            answers: BTreeMap::new(),
            otherwise: Unresolved::Missing,
            calls: Vec::new(),
        }
    }
}

impl Resolutions {
    /// Le même double, sachant que le contenu de `path` est le média `id`.
    #[must_use]
    pub fn knows(mut self, path: impl Into<PathBuf>, id: MediaId) -> Self {
        self.answers.insert(path.into(), id);
        self
    }

    /// Le même double, refusant `failure` pour tout chemin qu'il ne connaît
    /// pas.
    #[must_use]
    pub fn otherwise(mut self, failure: Unresolved) -> Self {
        self.otherwise = failure;
        self
    }

    /// Les chemins que l'import a présentés, dans l'ordre.
    #[must_use]
    pub fn calls(&self) -> &[PathBuf] {
        &self.calls
    }
}

impl MediaResolver for Resolutions {
    fn resolve(&mut self, path: &Path) -> Result<MediaId, Unresolved> {
        self.calls.push(path.to_path_buf());
        self.answers.get(path).copied().ok_or(self.otherwise)
    }
}
