//! Extraction de la piste audio d'un média par un processus `ffmpeg`
//! (docs/INGENIERIE.md § 2.5, premier temps), dans la forme que l'appelant
//! demande : la transcription veut du WAV 16 kHz mono, la synthèse rend du
//! 48 kHz.
//!
//! `ffmpeg -v error -y -i <in> -map 0:a:0 -ac <canaux> -ar <fréquence>
//! -c:a pcm_s16le|flac <out>`, lancé par `platform::process` : tableau
//! d'arguments, délai, ligne de commande journalisée et rejouable. Le flux
//! extrait est le premier flux audio dans l'ordre du conteneur, celui que
//! la timeline lit (`index/reference.rs`) ; sans `-map`, ffmpeg choisirait
//! celui qui a le plus de canaux. Les deux formats sortent en 16 bits :
//! laissé libre, l'encodeur FLAC prend 24 bits d'une source décodée en
//! flottant, trois fois plus gros pour rien.
//!
//! [`FfmpegAudioExtractor::write_audio`] écrit au chemin qu'on lui donne,
//! celui de [`crate::DiskCache::get_or_create`] sous la clé
//! [`crate::CacheCategory::Audio`] (empreinte, forme) — un extrait par
//! contenu et par forme, où que soit le fichier source et quel que soit
//! son nom, et un extrait déjà là n'est pas refait : c'est le cache qui le
//! sait, pas l'adaptateur. `launch.rs` efface ce qu'un échec ou un délai
//! dépassé a commencé, pour qu'un fichier partiel ne passe pas pour un
//! extrait.

use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::process::Command;

use crate::domain::{AudioSpec, Error, MediaFingerprint, MediaInfo, Stream};
use crate::index::MediaEntry;
use crate::journal;
use crate::launch;
use crate::port::AudioWriter;

use self::command::arguments;

mod command;

/// Extrait la piste audio d'un média, un processus `ffmpeg` par extrait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegAudioExtractor {
    ffmpeg: PathBuf,
    timeout: Duration,
}

/// Le média dont on extrait l'audio : son fichier, ce que la sonde en a
/// dit, et l'identité sous laquelle le cache nomme l'extrait
/// ([`crate::CacheKey`]).
///
/// Se construit depuis une [`MediaEntry`] de l'index. Un fichier sondé mais
/// non indexé — une synthèse à convertir (SV-099, SV-100) — se décrit à la
/// main, son empreinte venant de [`crate::fingerprint`] : c'est elle qui
/// nomme l'extrait, et deux fichiers de même contenu en partagent un.
#[derive(Debug, Clone, Copy)]
pub struct AudioSource<'a> {
    /// Fichier à lire.
    pub path: &'a Path,
    /// Ce que la sonde a décrit : c'est là qu'on regarde s'il y a du son,
    /// avant de lancer quoi que ce soit.
    pub info: &'a MediaInfo,
    /// Identité du contenu.
    pub fingerprint: &'a MediaFingerprint,
}

impl<'a> From<&'a MediaEntry> for AudioSource<'a> {
    fn from(entry: &'a MediaEntry) -> Self {
        Self {
            path: &entry.path,
            info: &entry.info,
            fingerprint: &entry.fingerprint,
        }
    }
}

impl FfmpegAudioExtractor {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué, l'extrait partiel
    /// effacé, et l'extraction rend [`Error::Timeout`].
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffmpeg: binary,
            timeout,
        }
    }

    /// Écrit en `output` la piste audio de `source` sous la forme `spec`.
    /// Le chemin vient du cache ([`crate::CacheCategory::Audio`]), dont
    /// l'extension est celle de la forme : ffmpeg y lit son muxeur.
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    /// Depuis une tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux audio ;
    /// [`Error::NotFound`] si le fichier n'est plus là ;
    /// [`Error::Unwritable`] si le dossier de `output` ne se crée pas ;
    /// [`Error::Timeout`] au-delà du délai ; [`Error::Unreadable`] avec les
    /// derniers octets de stderr quand ffmpeg refuse le fichier, ou l'échec
    /// de lancement quand c'est ffmpeg lui-même qui manque.
    pub fn write_audio(
        &self,
        source: AudioSource<'_>,
        spec: AudioSpec,
        output: &Path,
    ) -> Result<(), Error> {
        let span = journal::operation!("write_audio", source.path);
        journal::timed(&span, || {
            if !has_audio(source.info) {
                return Err(Error::Unsupported {
                    path: source.path.to_path_buf(),
                    reason: "aucun flux audio".to_owned(),
                });
            }
            launch::check_exists(source.path)?;
            let command = Command::new(
                &self.ffmpeg,
                arguments(source.path, spec, output),
                self.timeout,
            );
            launch::produce(&command, source.path, output)
        })
    }
}

impl AudioWriter for FfmpegAudioExtractor {
    fn write_audio(&self, entry: &MediaEntry, spec: AudioSpec, output: &Path) -> Result<(), Error> {
        Self::write_audio(self, AudioSource::from(entry), spec, output)
    }
}

fn has_audio(info: &MediaInfo) -> bool {
    info.streams
        .iter()
        .any(|stream| matches!(stream, Stream::Audio { .. }))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    fn sample() -> Result<MediaFingerprint, Box<dyn StdError>> {
        Ok(MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(90, 1)?,
        })
    }

    fn video() -> Stream {
        Stream::Video {
            codec: "h264".to_owned(),
            width: 1280,
            height: 720,
            frame_rate: FrameRate::FPS_25,
            pixel_format: "yuv420p".to_owned(),
            color: None,
        }
    }

    fn audio() -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate: 48_000,
            channels: 2,
            layout: Some("stereo".to_owned()),
            language: None,
        }
    }

    fn info(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn StdError>> {
        Ok(MediaInfo {
            container: "mov,mp4".to_owned(),
            duration: Timecode::new(90, 1)?,
            streams,
            sequence: None,
        })
    }

    #[test]
    fn a_media_has_audio_when_any_stream_is_audio() -> TestResult {
        assert!(has_audio(&info(vec![video(), audio()])?));
        assert!(has_audio(&info(vec![audio()])?));
        assert!(!has_audio(&info(vec![video()])?));
        Ok(())
    }

    #[test]
    fn an_index_entry_becomes_a_source_by_reference() -> TestResult {
        let entry = MediaEntry {
            path: PathBuf::from("clip.mp4"),
            fingerprint: sample()?,
            info: info(vec![audio()])?,
            proxy: None,
            imported_at: 0,
        };
        let source = AudioSource::from(&entry);
        assert_eq!(source.path, Path::new("clip.mp4"));
        assert_eq!(source.fingerprint, &entry.fingerprint);
        assert_eq!(source.info, &entry.info);
        Ok(())
    }
}
