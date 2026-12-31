//! Où une voix rendue vit : dans `voix/`, à côté du fichier de projet,
//! sous un nom que la requête seule donne (`name.rs`).
//!
//! **À côté du projet, pas dans le cache.** Le moteur rend sous
//! `<cache>/synth`, hors des racines par construction : importer de là
//! serait refusé, et le cache n'appartient pas au projet. Le fichier est
//! donc déplacé sous le dossier du projet ; le projet écrit alors son
//! chemin relatif à son répertoire (`project/io/paths.rs`), et la voix
//! voyage avec lui.
//!
//! **Le dossier se prépare avant le moteur** ([`Shelf::ready`]). Créé
//! après la synthèse, un `voix/` qui ne peut pas naître — un fichier de ce
//! nom, un dossier de projet devenu inaccessible — ferait refuser l'appel
//! *après* paiement, et chaque nouvel essai repaierait la même phrase.
//! Créé avant, il fait refuser l'appel sans que rien ne soit facturé.
//!
//! **Un fichier n'apparaît sous son nom qu'entier.** Sur un même volume, le
//! déplacement est un renommage, atomique. D'un volume à l'autre, la copie
//! se fait sous un nom provisoire à ce seul appel, renommé une fois écrite
//! (`copy.rs`) : un nom final ne désigne jamais une copie interrompue, que
//! la phrase suivante resservirait pour une voix complète.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use svarog_speech::{AudioFormat, Provider, SynthOutput, SynthRequest};

use self::copy::{copy_new, moved_by_copy};
use self::name::{extension, stem};

mod copy;
mod name;
#[cfg(test)]
mod tests;

/// Le dossier des voix, à côté du fichier de projet ; le conseil avant
/// publication y reconnaît une voix de synthèse (SV-439).
pub(in crate::tools) const DIR: &str = "voix";

/// Les formes qu'un moteur peut rendre : celles sous lesquelles une phrase
/// déjà rangée se cherche.
const FORMATS: [AudioFormat; 3] = [AudioFormat::Wav, AudioFormat::Flac, AudioFormat::Mp3];

/// La place d'une phrase : le dossier, et le nom sans extension.
pub(super) struct Shelf {
    dir: PathBuf,
    stem: String,
}

impl Shelf {
    /// La place de `request`, dite par le moteur `provider`, à côté du
    /// fichier de projet `project`.
    pub(super) fn beside(project: &Path, provider: &Provider, request: &SynthRequest) -> Self {
        // Un fichier de projet a toujours un parent : il a été jugé
        // strictement sous une racine. Sans parent, `voix` resterait
        // relatif, et la garde des racines le refuserait.
        let parent = project.parent().unwrap_or(Path::new(""));
        Self {
            dir: parent.join(DIR),
            stem: stem(provider, request),
        }
    }

    /// Le dossier des voix, que la garde des racines juge avant tout accès.
    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Le fichier de la phrase, s'il est déjà rangé, sous l'une des formes
    /// qu'un moteur rend.
    ///
    /// `is_file` suit les liens : ce qui est rendu ici n'est pas jugé, et
    /// l'outil le juge au chemin exact avant de l'importer.
    pub(super) fn existing(&self) -> Option<PathBuf> {
        FORMATS
            .into_iter()
            .map(|format| self.named(format))
            .find(|path| path.is_file())
    }

    /// Le dossier prêt à recevoir la phrase : créé s'il manque. À appeler
    /// avant le moteur, pour qu'un dossier impossible coûte un refus et pas
    /// une synthèse.
    ///
    /// # Errors
    ///
    /// Celle du système si le dossier ne se crée pas.
    pub(super) fn ready(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)
    }

    /// Range le fichier que le moteur a rendu sous le nom de la phrase, et
    /// rend son chemin.
    ///
    /// # Errors
    ///
    /// Celle du système si le fichier ne se déplace ni ne se copie.
    pub(super) fn shelve(&self, output: &SynthOutput) -> io::Result<PathBuf> {
        let target = self.named(output.spec.format);
        // D'un volume à l'autre, le renommage échoue : la copie prend le
        // relais.
        if fs::rename(&output.path, &target).is_err() {
            moved_by_copy(&output.path, &target, copy_new)?;
        }
        Ok(target)
    }

    /// Le fichier de la phrase sous la forme `format`.
    fn named(&self, format: AudioFormat) -> PathBuf {
        self.dir
            .join(format!("{}.{}", self.stem, extension(format)))
    }
}
