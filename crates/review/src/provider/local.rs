//! La voix locale : Piper, le moteur que le serveur prend par défaut
//! (`SVAROG_TTS`, SV-099), s'il est installé sur le poste. Rien ne part sur
//! le réseau, aucune clé n'est demandée.
//!
//! D'après l'aide de Piper (dépôt rhasspy/piper) : le texte se lit sur
//! l'entrée standard, `--model` nomme le fichier `.onnx` de la voix,
//! `--output_file` le WAV écrit. La voix d'une demande est donc ce chemin.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::Duration;

use super::error::ProviderError;
use super::kind::{Capability, Media, SoundAsk};
use super::port::{Probe, Provider, Reply};
use super::program;

/// Le nom du programme dans le `PATH`.
pub(crate) const PROGRAM: &str = "piper";
/// Ce qu'une phrase a pour se dire.
const PATIENCE: Duration = Duration::from_secs(120);

/// La voix locale, si le programme est trouvé.
#[derive(Debug)]
pub(crate) struct LocalVoice {
    program: Option<PathBuf>,
    /// Où le WAV s'écrit avant d'être lu.
    scratch: PathBuf,
}

impl LocalVoice {
    /// Le programme `program`, s'il est trouvé ; ses WAV passent par
    /// `scratch`.
    pub(crate) const fn new(program: Option<PathBuf>, scratch: PathBuf) -> Self {
        Self { program, scratch }
    }

    fn program(&self) -> Result<&PathBuf, ProviderError> {
        self.program
            .as_ref()
            .ok_or_else(|| ProviderError::Missing(format!("{PROGRAM} absent du PATH")))
    }

    async fn speak(&self, ask: &SoundAsk) -> Result<Media, ProviderError> {
        if ask.kind != Capability::Voice {
            return Err(ProviderError::Unsupported);
        }
        if ask.reference.is_some() {
            return Err(ProviderError::NoExample);
        }
        let program = self.program()?;
        let model = ask.voice.as_deref().ok_or_else(|| {
            ProviderError::Incomplete("choisir le fichier .onnx de la voix".into())
        })?;
        std::fs::create_dir_all(&self.scratch)
            .map_err(|error| ProviderError::Unreadable(error.to_string()))?;
        let wav = self
            .scratch
            .join(format!("voix-{}.wav", std::process::id()));
        let args = [
            OsStr::new("--model"),
            OsStr::new(model),
            OsStr::new("--output_file"),
            wav.as_os_str(),
        ];
        let ran = program::run(program, &args, ask.prompt.as_bytes(), PATIENCE)
            .await
            .map_err(|error| ProviderError::Missing(error.to_string()))?;
        if !ran.success {
            return Err(ProviderError::Unreadable(ran.stderr));
        }
        let bytes =
            std::fs::read(&wav).map_err(|error| ProviderError::Unreadable(error.to_string()));
        // Lu ou non, le fichier n'a plus d'usage.
        let _ = std::fs::remove_file(&wav);
        Ok(Media {
            bytes: bytes?,
            mime: "audio/wav".into(),
        })
    }
}

impl Provider for LocalVoice {
    fn probe(&self) -> Reply<'_, Probe> {
        Box::pin(async move {
            let program = self.program()?;
            let ran = program::run(program, &[OsStr::new("--version")], &[], PATIENCE)
                .await
                .map_err(|error| ProviderError::Missing(error.to_string()))?;
            let version = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
            Ok(Probe {
                said: format!("{} {version}", program.display()),
                tools: Vec::new(),
            })
        })
    }

    fn sound<'a>(&'a self, ask: &'a SoundAsk) -> Reply<'a, Media> {
        Box::pin(self.speak(ask))
    }
}
