//! Ce qui change une entrée après l'import : la relier à un autre
//! chemin, la retirer.
//!
//! Relier re-sonde. [`crate::MediaIndex::relink`] ne lit que les octets
//! du fichier, avec la durée gardée à l'import ; ici, le fichier est
//! d'abord décrit par le port — c'est le moteur qui doit savoir le lire là
//! où il est maintenant — et c'est la durée qu'il rend qui entre dans
//! l'empreinte : un fichier aux mêmes bouts mais d'une autre durée n'est
//! pas ce média, et l'index seul l'aurait accepté.
//!
//! Retirer ne vérifie pas les références : l'index ne sait pas qui
//! nomme un média, c'est `project`, qui voit la timeline, qui appelle avec
//! la liste. Le proxy et la vignette restent dans le cache — un autre
//! projet du même poste peut porter le même contenu — et l'identifiant ne
//! ressert jamais, le générateur ne recule pas.

use std::path::{Path, PathBuf};

use svarog_timeline::MediaId;

use crate::domain::{Error, MediaFingerprint};
use crate::fingerprint::fingerprint;
use crate::index::{MediaEntry, count};
use crate::journal;

use super::MediaService;

impl MediaService {
    /// Donne au média `id` le chemin `path`, si le fichier qui s'y trouve
    /// se sonde et a son contenu. Le proxy reste valable : le contenu n'a
    /// pas changé.
    ///
    /// Bloque le fil appelant le temps de la sonde.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// la sonde et de l'empreinte si `path` ne se lit pas ;
    /// [`Error::FingerprintMismatch`] si le fichier n'a pas le contenu du
    /// média — autre durée sondée, autre taille, autres bouts. L'entrée ne
    /// change pas dans ces cas.
    pub fn relink(&mut self, id: MediaId, path: &Path) -> Result<(), Error> {
        let span = journal::operation!("relink", path, media_id = ?id);
        journal::timed(&span, || {
            let entry = self.info(id)?;
            let expected = entry.fingerprint;
            // Une suite se resonde à la cadence de son import (SV-433) :
            // c'est elle qui fait sa durée.
            if let Some(sequence) = entry.info.sequence {
                let counted = count(self.prober.as_ref(), path, sequence.rate)?;
                if counted.info.duration != expected.duration {
                    return Err(mismatch(id, counted.pattern, expected, counted.print));
                }
                return self.index.relink(id, path);
            }
            let info = self.prober.probe(path)?;
            if info.duration != expected.duration {
                let found = fingerprint(path, info.duration)?;
                return Err(mismatch(id, path.to_path_buf(), expected, found));
            }
            // Même durée : l'index recalcule l'empreinte avec elle, et c'est
            // lui qui compare taille et bouts.
            self.index.relink(id, path)
        })
    }

    /// Retire le média `id` du projet et rend ce que l'index en savait,
    /// sauf si `referenced` — les médias que la timeline nomme, tels que
    /// l'appelant les voit — le contient.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ;
    /// [`Error::Referenced`] s'il est dans `referenced`. Rien ne change
    /// dans les deux cas.
    pub fn remove(&mut self, id: MediaId, referenced: &[MediaId]) -> Result<MediaEntry, Error> {
        let entry = self.info(id)?;
        if referenced.contains(&id) {
            return Err(Error::Referenced {
                id,
                path: entry.path.clone(),
            });
        }
        self.index.remove(id)
    }
}

fn mismatch(
    id: MediaId,
    path: PathBuf,
    expected: MediaFingerprint,
    found: MediaFingerprint,
) -> Error {
    Error::FingerprintMismatch {
        id,
        path,
        expected: Box::new(expected),
        found: Box::new(found),
    }
}
