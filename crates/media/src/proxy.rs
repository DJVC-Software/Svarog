//! Proxy de travail d'un média par un processus `ffmpeg`
//! (docs/INGENIERIE.md § 2.5, premier temps ; § 4.3, levier 1) : aperçu
//! et transcription lisent le proxy, seul le rendu final touche la source.
//!
//! ```text
//! ffmpeg -v error -y -i <média> -map 0:v:0 -map 0:a:0? -vf scale=-2:540
//!        -c:v libx264 -preset veryfast -crf 28 -pix_fmt yuv420p
//!        -c:a copy | -c:a aac -b:a 128k
//!        -movflags +faststart <cache>/<empreinte>/proxy-540.mp4
//! ```
//!
//! Ce qu'est un proxy — sa hauteur, son encodage, ce qu'on fait du son —
//! est une [`ProxyPolicy`], reçue par construction ; la ligne de commande
//! est celle de `command.rs`, fixée à la lettre. Le premier flux vidéo est
//! réduit à la hauteur de la politique, largeur au rapport de la source ;
//! le premier flux audio, s'il existe, est recopié ou réencodé en AAC
//! ([`ProxyAudio`]).
//!
//! L'adaptateur ne juge pas si la source mérite un proxy : c'est
//! l'[`crate::ImportPolicy`] du service d'import qui l'a décidé sur la
//! sonde, avant tout lancement — sur les lignes, pas les colonnes, une
//! source verticale de 540 × 960 n'en a pas trop —, et un média sans image
//! n'en a jamais, la transcription lit l'extrait audio (`ffmpeg_audio.rs`).
//! [`ProxyMaker::write_proxy`] écrit au chemin qu'on lui donne, celui de
//! [`crate::DiskCache::get_or_create`], qui nomme l'entrée par
//! [`ProxyMaker::max_height`] : la politique est celle du moteur, en
//! changer la hauteur change le nom, et un proxy déjà là n'est pas refait —
//! c'est le cache qui le sait, pas l'adaptateur. Une source qui a moins de
//! lignes que la politique — [`crate::ProxyRule::Always`], pour un codec
//! lourd à décoder — est réencodée à sa hauteur : un proxy ne s'agrandit
//! pas, il coûterait plus que la source. `launch.rs` efface ce qu'un échec
//! laisse.
//!
//! L'appel bloque le temps de l'encodage, comme les autres adaptateurs
//! d'ici : la tâche de fond et sa progression (`-progress pipe:2`, dont le
//! parseur est celui du rendu, SV-078) reviennent au service d'import,
//! qui enregistre le chemin rendu par [`crate::MediaIndex::set_proxy`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::process::Command;

use crate::domain::Error;
use crate::index::MediaEntry;
use crate::input;
use crate::journal;
use crate::launch;
use crate::port::ProxyMaker;

pub use self::policy::{ProxyAudio, ProxyPolicy};
// SV-287 : `index/proxy_view.rs` redérive la hauteur d’un proxy déjà écrit.
pub(crate) use self::command::proxy_height;

mod command;
mod policy;

/// Génère le proxy d'un média, un processus `ffmpeg` par proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegProxyMaker {
    ffmpeg: PathBuf,
    policy: ProxyPolicy,
    timeout: Duration,
}

impl FfmpegProxyMaker {
    /// `ffmpeg` : tel que [`crate::FfmpegBinaries::ffmpeg`] le rend ;
    /// `policy` : ce qu'est un proxy ; `timeout` : au-delà, le processus
    /// est tué, le proxy partiel effacé, et la demande rend
    /// [`Error::Timeout`]. Le média est décodé en entier : le délai se
    /// compte en durée de média.
    #[must_use]
    pub fn new(ffmpeg: PathBuf, policy: ProxyPolicy, timeout: Duration) -> Self {
        Self {
            ffmpeg,
            policy,
            timeout,
        }
    }
}

impl ProxyMaker for FfmpegProxyMaker {
    fn max_height(&self) -> u32 {
        self.policy.max_height
    }

    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    /// Depuis une tâche tokio, passer par `spawn_blocking`. Une source qui
    /// a moins de lignes que la politique garde les siennes : un proxy ne
    /// s'agrandit pas.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] sans flux vidéo, avant tout processus ;
    /// [`Error::NotFound`] si le fichier n'est plus là ;
    /// [`Error::Unwritable`] si le dossier de `output` ne se crée pas ;
    /// [`Error::Timeout`] au-delà du délai ; [`Error::Unreadable`] avec les
    /// derniers octets de stderr quand ffmpeg refuse le fichier — ou son
    /// audio, que MP4 n'admet pas tel quel ([`ProxyAudio::Copy`]) —, ou
    /// l'échec de lancement quand c'est ffmpeg lui-même qui manque.
    fn write_proxy(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error> {
        let span = journal::operation!("write_proxy", entry.path);
        journal::timed(&span, || {
            let Some(source_height) = entry.info.video_height() else {
                return Err(Error::Unsupported {
                    path: entry.path.clone(),
                    reason: "aucun flux vidéo".to_owned(),
                });
            };
            input::check_exists(&entry.path, &entry.info)?;
            let encode = command::Encode {
                input: &entry.path,
                sequence: entry.info.sequence,
                policy: &self.policy,
                height: command::proxy_height(self.policy.max_height, source_height),
                output,
            };
            let command = Command::new(&self.ffmpeg, encode.arguments(), self.timeout);
            launch::produce(&command, &entry.path, output)
        })
    }
}
