//! Le processus `ffmpeg` d'un ajustement : lancé en bloquant par
//! `media::launch::produce` — exécuteur, délai, queue de stderr, sortie
//! partielle effacée, tout ce que les adaptateurs de `media` partagent —
//! et son échec traduit en [`Error::FitFailed`]. La traduction lit la cause
//! sans le chemin que `media` y met déjà : `FitFailed` le nomme lui-même.

use std::path::Path;

use svarog_media::launch;
use svarog_platform::process::Command;

use crate::error::Error;

/// Lance ffmpeg pour la synthèse `path` ; un échec ne laisse pas d'`output`
/// partiel derrière lui.
pub(super) fn produce(command: &Command, path: &Path, output: &Path) -> Result<(), Error> {
    launch::produce(command, path, output).map_err(|error| Error::FitFailed {
        path: path.to_path_buf(),
        detail: detail_of(error),
    })
}

// `Unreadable` porte le lancement refusé ou la queue de stderr, `Timeout`
// n'a que le chemin ; le reste garde son message entier.
fn detail_of(error: svarog_media::Error) -> String {
    match error {
        svarog_media::Error::Unreadable { source, .. } => source.to_string(),
        svarog_media::Error::Timeout { .. } => "délai dépassé".to_owned(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::fs;
    use std::io;
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Un faux ffmpeg qui écrit un début de fichier là où on le lui demande,
    // se plaint sur stderr et termine en échec : `.cmd` sous Windows,
    // script `sh` ailleurs — aucun binaire dans le dépôt, et pas de vrai
    // ffmpeg qui échoue à coup sûr après avoir ouvert sa sortie.
    fn failing_ffmpeg(dir: &Path) -> io::Result<PathBuf> {
        let path = dir.join(if cfg!(windows) {
            "ffmpeg.cmd"
        } else {
            "ffmpeg"
        });
        if cfg!(windows) {
            fs::write(
                &path,
                "@echo off\r\necho partiel> %1\r\necho Invalid data 1>&2\r\nexit /b 1\r\n",
            )?;
        } else {
            fs::write(
                &path,
                "#!/bin/sh\necho partiel > \"$1\"\necho 'Invalid data' >&2\nexit 1\n",
            )?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
            }
        }
        Ok(path)
    }

    /// Un dossier à ce test, qui part avec lui quel que soit le verdict.
    struct Bench(PathBuf);

    impl Bench {
        fn new() -> io::Result<Self> {
            let dir =
                std::env::temp_dir().join(format!("svarog-speech-produce-{}", std::process::id()));
            fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            // Rien à rendre depuis `drop`, et un dossier temporaire qui
            // résiste à l'effacement ne change pas le verdict du test.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_failed_ffmpeg_leaves_no_partial_output_and_reports_its_stderr() -> TestResult {
        let bench = Bench::new()?;
        let output = bench.0.join("s-fit.wav");
        let command = Command::new(
            failing_ffmpeg(&bench.0)?,
            [&output],
            Duration::from_secs(30),
        );
        let result = produce(&command, Path::new("s.wav"), &output);
        match result {
            Err(Error::FitFailed { path, detail }) => {
                assert_eq!(path, Path::new("s.wav"));
                assert!(detail.contains("Invalid data"), "{detail}");
                assert!(!detail.contains("s.wav"), "{detail}");
            }
            other => return Err(format!("attendu FitFailed, obtenu {other:?}").into()),
        }
        assert!(!output.exists(), "le fichier partiel a été effacé");
        Ok(())
    }

    #[test]
    fn a_timeout_is_said_without_the_path_and_the_rest_keeps_its_message() {
        let timeout = svarog_media::Error::Timeout {
            path: PathBuf::from("s.wav"),
        };
        assert_eq!(detail_of(timeout), "délai dépassé");
        let unwritable = svarog_media::Error::Unwritable {
            path: PathBuf::from("out"),
            source: io::Error::other("disque plein"),
        };
        assert_eq!(detail_of(unwritable), "écrire out : disque plein");
    }
}
