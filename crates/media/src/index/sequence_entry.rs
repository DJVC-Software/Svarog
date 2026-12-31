//! Ce que l'index fait d'une entrée, qu'elle soit un fichier ou une suite
//! d'images (SV-433) : l'admettre sous son empreinte, la réidentifier, la
//! dire présente.
//!
//! Une suite se compte avant d'être sondée : la sonde ne lit que ce
//! qu'on lui donne, premier numéro et cadence compris.
//!
//! Une suite n'est pas le fichier que son chemin nomme — `%05d.png`
//! n'existe pas — : son empreinte se calcule sur son compte
//! (`sequence/print.rs`), et sa présence se juge à sa première image.

use std::path::{Path, PathBuf};

use svarog_timeline::{FrameRate, IdGen, MediaId};

use crate::domain::{Error, ImageSequence, MediaFingerprint, MediaInfo};
use crate::fingerprint::fingerprint;
use crate::port::Prober;
use crate::{input, sequence};

use super::{MediaEntry, MediaIndex, unix_now};

/// Une suite comptée et sondée là où on l'a trouvée.
pub(crate) struct Counted {
    /// Son motif, que l'entrée garde comme chemin.
    pub(crate) pattern: PathBuf,
    pub(crate) info: MediaInfo,
    pub(crate) print: MediaFingerprint,
}

/// La suite que `path` désigne — motif ou dossier —, comptée sans trou,
/// sondée à `rate` et identifiée.
pub(crate) fn count(
    prober: &(impl Prober + ?Sized),
    path: &Path,
    rate: FrameRate,
) -> Result<Counted, Error> {
    let pattern = sequence::resolve(path)?;
    let listing = sequence::scan(&pattern)?;
    let frames = u32::try_from(listing.sizes.len()).map_err(|_| Error::Unsupported {
        path: pattern.clone(),
        reason: "plus d'images qu'une suite n'en compte".to_owned(),
    })?;
    let wanted = ImageSequence {
        first: listing.first,
        frames,
        rate,
    };
    let info = prober.probe_sequence(&pattern, wanted)?;
    let print = sequence::fingerprint(&listing, info.duration)?;
    Ok(Counted {
        pattern,
        info,
        print,
    })
}

impl MediaIndex {
    /// Compte la suite d'images que `path` désigne — son motif,
    /// `…/frames/%05d.png`, ou son dossier —, la sonde à `rate`,
    /// l'identifie et rend son identifiant, comme [`MediaIndex::import`]
    /// pour un fichier. L'entrée prend le motif pour chemin.
    ///
    /// # Errors
    ///
    /// [`Error::SequenceGap`] avec le numéro de la première image qui
    /// manque ; [`Error::Unsupported`] pour un dossier sans images
    /// numérotées ou qui en porte plusieurs familles ; [`Error::NotFound`]
    /// si rien ne porte le motif ; celles de [`Prober::probe_sequence`] ;
    /// [`Error::IdsExhausted`].
    pub fn import_sequence(
        &mut self,
        prober: &(impl Prober + ?Sized),
        ids: &mut IdGen,
        (path, rate): (&Path, FrameRate),
    ) -> Result<MediaId, Error> {
        let counted = count(prober, path, rate)?;
        self.admit(ids, &counted.pattern, (counted.info, counted.print))
    }

    /// Inscrit le média en `path`, décrit et identifié, et rend son
    /// identifiant — celui du contenu s'il est déjà indexé, qui prend ce
    /// chemin (voir [`MediaIndex::import`]).
    pub(super) fn admit(
        &mut self,
        ids: &mut IdGen,
        path: &Path,
        (info, print): (MediaInfo, MediaFingerprint),
    ) -> Result<MediaId, Error> {
        if let Some((id, entry)) = self
            .entries
            .iter_mut()
            // Un média généré n'est pas un fichier qu'on importe : un
            // fichier du même contenu reste un média à lui, et ne prend
            // pas le chemin de celui du cache.
            .find(|(id, entry)| entry.fingerprint == print && !self.generated.contains_key(id))
        {
            entry.path = path.to_path_buf();
            return Ok(*id);
        }
        let id = ids.fresh().map_err(|source| Error::IdsExhausted {
            path: path.to_path_buf(),
            source,
        })?;
        let entry = MediaEntry {
            path: path.to_path_buf(),
            fingerprint: print,
            info,
            proxy: None,
            imported_at: unix_now(),
        };
        self.entries.insert(id, entry);
        Ok(id)
    }
}

/// Le chemin que l'entrée `entry` prendrait en `path`, et l'empreinte de
/// ce qui s'y trouve, à la durée gardée à l'import : `path` lui-même pour
/// un fichier, le motif de la suite que `path` désigne sinon — un dossier
/// donne le sien.
pub(super) fn identify(
    path: &Path,
    entry: &MediaEntry,
) -> Result<(PathBuf, MediaFingerprint), Error> {
    let duration = entry.fingerprint.duration;
    if entry.info.sequence.is_none() {
        return Ok((path.to_path_buf(), fingerprint(path, duration)?));
    }
    let pattern = sequence::resolve(path)?;
    let listing = sequence::scan(&pattern)?;
    Ok((pattern, sequence::fingerprint(&listing, duration)?))
}

impl MediaEntry {
    /// Le média est-il là où l'entrée le dit ? Un fichier, ou la première
    /// image d'une suite : le motif n'est le nom d'aucun fichier, et c'est
    /// ce que le chargement d'un projet demande avant de le chercher
    /// ailleurs.
    #[must_use]
    pub fn is_on_disk(&self) -> bool {
        match self.info.sequence {
            Some(seq) => input::first_image(&self.path, seq).is_some_and(|image| image.is_file()),
            None => self.path.is_file(),
        }
    }
}
