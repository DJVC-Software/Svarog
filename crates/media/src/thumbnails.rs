//! Vignettes d'un média par processus `ffmpeg` (docs/INGENIERIE.md § 2.5,
//! premier temps) : une image par média pour les listes, une bande
//! d'images équiréparties pour l'aperçu d'un intervalle.
//!
//! ```text
//! ffmpeg -v error -y -ss <t − 1 s> -i <média> -ss <1 s> -map 0:v:0 -frames:v 1
//!        -vf scale=<W>:<H> -c:v libwebp -f image2 -update 1 <sortie>
//! ffmpeg -v error -y -i <média> -map 0:v:0
//!        -vf select=<un terme par instant>,scale=<W>:<H>,tile=<n>x1 -frames:v 1
//!        -c:v libwebp -f image2 -update 1 <sortie>
//! ```
//!
//! La vignette est l'image à 10 % de la durée — passé un fondu
//! d'ouverture, avant le vif du sujet —, cherchée en deux temps comme une
//! trame (`ffmpeg_frames/seek.rs`), aux dimensions de la classe
//! `Thumbnail` (`ffmpeg_frames/geometry.rs`, `size.rs`) : 320 colonnes, la
//! hauteur au rapport de la source arrondie à l'entier pair supérieur,
//! jamais agrandie. La bande prend `count` images aux milieux de `count`
//! intervalles égaux — jamais la première image, souvent noire, ni la
//! dernière, qui peut manquer — : `select` laisse passer la première image
//! dont l'instant atteint chaque seuil, `tile` les pose côte à côte, et
//! une case reste noire quand la source n'a plus d'image à donner. Le
//! fichier est décodé en entier pour cela ; le proxy (SV-056) sera la
//! source à préférer.
//!
//! Le muxeur `image2` n'écrit rien quand aucune image ne passe — un instant
//! après la dernière image, un flux vidéo vide — : un fichier absent après
//! un code zéro est [`Error::Unsupported`], pas une entrée de cache. Il est
//! sans horodatage, donc ffmpeg passe les images telles quelles, sans
//! doubler pour combler les trous que `select` laisse.
//!
//! Le format est WebP par `libwebp`, PNG là où ffmpeg n'a pas cet encodeur
//! ([`ThumbnailFormat::preferred`]).
//!
//! [`Thumbnailer::write_thumbnail`] et [`FfmpegThumbnailer::write_strip`]
//! écrivent au chemin qu'on leur donne, celui de
//! [`crate::DiskCache::get_or_create`], qui nomme l'entrée par le format
//! ([`Thumbnailer::format`]) et, pour la bande, par son compte ; une image
//! déjà là n'est pas refaite — c'est le cache qui le sait, pas
//! l'adaptateur. `launch.rs` efface ce qu'un échec laisse.

use std::ffi::OsString;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::process::Command;
use svarog_timeline::{FrameRate, Timecode};

use crate::domain::{Error, ThumbnailFormat};
use crate::index::MediaEntry;
use crate::input;
use crate::journal;
use crate::launch;
use crate::port::Thumbnailer;

use self::command::Picture;

mod command;
mod format;
mod instants;
mod size;

/// Génère les vignettes d'un média, un processus `ffmpeg` par image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegThumbnailer {
    ffmpeg: PathBuf,
    format: ThumbnailFormat,
    timeout: Duration,
}

/// Une image à produire : la ligne de commande, et ce qu'on dit si
/// ffmpeg n'en rend aucune.
struct Job {
    arguments: Vec<OsString>,
    no_image: String,
}

impl FfmpegThumbnailer {
    /// `ffmpeg` : tel que [`crate::FfmpegBinaries::ffmpeg`] le rend ;
    /// `format` : celui que [`ThumbnailFormat::preferred`] a choisi d'après
    /// ses encodeurs ; `timeout` : au-delà, le processus est tué, l'image
    /// partielle effacée, et la demande rend [`Error::Timeout`].
    #[must_use]
    pub fn new(ffmpeg: PathBuf, format: ThumbnailFormat, timeout: Duration) -> Self {
        Self {
            ffmpeg,
            format,
            timeout,
        }
    }

    /// Écrit en `output` la bande de `count` vignettes de `entry`, une
    /// image aux milieux de `count` intervalles égaux, côte à côte. Le
    /// chemin vient du cache ([`crate::CacheCategory::Strip`]).
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout` :
    /// le fichier est décodé en entier. Depuis une tâche tokio, passer par
    /// `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// Celles de [`Thumbnailer::write_thumbnail`] ; [`Error::Unsupported`]
    /// aussi quand la bande dépasserait 16 383 pixels de large.
    pub fn write_strip(
        &self,
        entry: &MediaEntry,
        count: NonZeroU8,
        output: &Path,
    ) -> Result<(), Error> {
        let span = journal::operation!("write_strip", entry.path, count = %count);
        journal::timed(&span, || {
            let (width, height) = size::cell(entry)?;
            size::check_strip_width(&entry.path, width, count)?;
            let marks = instants::midpoints(readable(entry), count)
                .map_err(|source| size::duration_error(entry, &source))?;
            let arguments = Picture {
                input: &entry.path,
                still: entry.info.is_still(),
                sequence: entry.info.sequence,
                width,
                height,
                format: self.format,
                output,
            }
            .strip_arguments(&marks);
            self.produce(
                entry,
                Job {
                    arguments,
                    no_image: format!("aucune image pour une bande de {count} vignettes"),
                },
                output,
            )
        })
    }

    /// Lance ffmpeg sur `entry`, qui doit écrire `output`.
    fn produce(&self, entry: &MediaEntry, job: Job, output: &Path) -> Result<(), Error> {
        input::check_exists(&entry.path, &entry.info)?;
        let command = Command::new(&self.ffmpeg, job.arguments, self.timeout);
        launch::produce(&command, &entry.path, output)?;
        if output.is_file() {
            Ok(())
        } else {
            Err(Error::Unsupported {
                path: entry.path.clone(),
                reason: job.no_image,
            })
        }
    }
}

/// La durée où se prennent les vignettes de `entry` : la sienne, ou la
/// seconde pendant laquelle une image fixe est lue en boucle — sa durée
/// nominale ferait décoder des heures d'une même image.
fn readable(entry: &MediaEntry) -> Timecode {
    if entry.info.is_still() {
        Timecode::from_frames(25, FrameRate::FPS_25).unwrap_or(entry.info.duration)
    } else {
        entry.info.duration
    }
}

impl Thumbnailer for FfmpegThumbnailer {
    fn format(&self) -> ThumbnailFormat {
        self.format
    }

    /// La vignette : 320 colonnes, l'image à 10 % de la durée. Bloque le
    /// fil appelant le temps du processus, au plus `timeout`. Depuis une
    /// tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux vidéo, ou si
    /// ffmpeg ne rend aucune image à cet instant ; [`Error::NotFound`] si
    /// le fichier n'est plus là ; [`Error::Unwritable`] si le dossier de
    /// `output` ne se crée pas ; [`Error::Timeout`] au-delà du délai ;
    /// [`Error::Unreadable`] avec les derniers octets de stderr quand
    /// ffmpeg refuse le fichier, ou l'échec de lancement quand c'est ffmpeg
    /// lui-même qui manque.
    fn write_thumbnail(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error> {
        let span = journal::operation!("write_thumbnail", entry.path);
        journal::timed(&span, || {
            let (width, height) = size::cell(entry)?;
            let t = instants::tenth(readable(entry))
                .map_err(|source| size::duration_error(entry, &source))?;
            let arguments = Picture {
                input: &entry.path,
                still: entry.info.is_still(),
                sequence: entry.info.sequence,
                width,
                height,
                format: self.format,
                output,
            }
            .thumbnail_arguments(t);
            self.produce(
                entry,
                Job {
                    arguments,
                    no_image: format!("aucune image à l'instant {t}"),
                },
                output,
            )
        })
    }
}
