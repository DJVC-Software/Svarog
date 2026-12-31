//! Ce qu'une synthèse laisse sur disque, pareil pour chaque adaptateur : un
//! fichier nouveau sous le dossier de sortie, nommé par la voix et
//! l'instant, jamais écrasé ; et sa durée rationnelle, exacte, depuis ses
//! échantillons — le port la veut en [`Timecode`], rien ici ne lance
//! ffprobe.

use std::fs::OpenOptions;
use std::io::Write;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use svarog_timeline::Timecode;

use crate::error::Error;
use crate::voice::{Provider, VoiceId};

/// `<voix>-<instant>.<extension>` dans `dir`, créé s'il manque ; le
/// fichier est nouveau, jamais écrasé.
///
/// # Errors
///
/// [`Error::OutputUnwritable`] si le dossier ne se crée pas ou si le
/// fichier ne s'écrit pas.
pub(crate) fn write_output(
    dir: &Path,
    voice: &VoiceId,
    extension: &str,
    bytes: &[u8],
) -> Result<PathBuf, Error> {
    let unwritable = |path: &Path, source: std::io::Error| Error::OutputUnwritable {
        path: path.to_path_buf(),
        detail: source.to_string(),
    };
    std::fs::create_dir_all(dir).map_err(|source| unwritable(dir, source))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let path = dir.join(format!("{}-{stamp}.{extension}", file_stem(voice)));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|source| unwritable(&path, source))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|source| unwritable(&path, source))?;
    Ok(path)
}

/// `samples / sample_rate` secondes, exact.
///
/// # Errors
///
/// [`Error::UnexpectedResponse`] si `samples` dépasse ce qu'une durée
/// compte : plus d'échantillons qu'un flux n'en porte.
pub(crate) fn duration(
    samples: u64,
    sample_rate: NonZeroU32,
    provider: &Provider,
) -> Result<Timecode, Error> {
    let unexpected = |detail: String| Error::UnexpectedResponse {
        provider: provider.clone(),
        detail,
    };
    let samples = i64::try_from(samples)
        .map_err(|_| unexpected(format!("{samples} échantillons, plus qu'une durée")))?;
    Timecode::new(samples, sample_rate.get())
        .map_err(|source| unexpected(format!("durée : {source}")))
}

/// L'identifiant de la voix, réduit à ce qu'un nom de fichier admet
/// partout.
fn file_stem(voice: &VoiceId) -> String {
    voice
        .as_str()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || letter == '-' || letter == '_' {
                letter
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn the_file_stem_keeps_only_portable_characters() {
        assert_eq!(
            file_stem(&VoiceId::new("21m00Tcm4TlvDq8ikWAM")),
            "21m00Tcm4TlvDq8ikWAM"
        );
        assert_eq!(file_stem(&VoiceId::new("a/b:c d.é")), "a_b_c_d__");
    }

    #[test]
    fn the_duration_is_the_samples_over_the_rate_and_bounded() -> TestResult {
        let rate = NonZeroU32::try_from(48_000)?;
        assert_eq!(
            duration(96_000, rate, &Provider::GoogleTts)?,
            Timecode::new(2, 1)?
        );
        assert_eq!(
            duration(u64::MAX, rate, &Provider::GoogleTts),
            Err(Error::UnexpectedResponse {
                provider: Provider::GoogleTts,
                detail: format!("{} échantillons, plus qu'une durée", u64::MAX),
            })
        );
        Ok(())
    }

    #[test]
    fn two_outputs_for_one_voice_never_share_a_file() -> TestResult {
        let dir = std::env::temp_dir().join(format!("svarog-speech-output-{}", std::process::id()));
        let voice = VoiceId::new("sr-RS/Standard-A");
        let first = write_output(&dir, &voice, "wav", b"RIFF")?;
        let second = write_output(&dir, &voice, "wav", b"RIFF")?;
        assert_ne!(first, second);
        assert!(first.starts_with(&dir), "{}", first.display());
        assert_eq!(first.extension().and_then(|ext| ext.to_str()), Some("wav"));
        assert!(
            first
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("sr-RS_Standard-A-")),
            "{}",
            first.display()
        );
        assert_eq!(std::fs::read(&second)?, b"RIFF");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
