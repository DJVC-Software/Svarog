//! Ce que le pipeline de localisation attend d'un moteur de transcription.
//!
//! Le port appartient à l'appelant (docs/INGENIERIE.md § 2.2) : il demande
//! des segments horodatés au mot et une langue, en [`Transcript`], et ne
//! nomme aucun moteur. L'adaptateur (SV-096) traduit son format et ses
//! erreurs vers ceux d'ici ; le domaine ne voit ni ses centisecondes, ni ses
//! probabilités flottantes.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::language::LanguageTag;
use crate::transcript::Transcript;

/// Moteur de transcription : d'un fichier audio vers un [`Transcript`].
///
/// `Send + Sync` : le port se partage en `Arc<dyn Transcriber>` depuis les
/// binaires asynchrones, qui appellent `transcribe` — synchrone et long —
/// hors de l'exécuteur.
pub trait Transcriber: Send + Sync {
    /// Transcrit le fichier `audio` selon `opts`. Le format admis (conteneur,
    /// fréquence, canaux) est celui de l'adaptateur.
    ///
    /// # Errors
    ///
    /// Les variantes de [`Error`] que l'adaptateur traduit depuis son moteur.
    fn transcribe(&self, audio: &Path, opts: TranscribeOptions) -> Result<Transcript, Error>;
}

/// Réglages d'une transcription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranscribeOptions {
    /// Langue de l'audio ; `None` : le moteur la détecte et la rend dans
    /// [`Transcript::language`].
    pub language: Option<LanguageTag>,
    /// Taille du modèle : le compromis entre vitesse et qualité.
    pub model: ModelSize,
    /// Horodater chaque mot, pas seulement chaque segment.
    pub word_timestamps: bool,
}

/// Taille du modèle de reconnaissance, du plus rapide au plus précis.
///
/// Les noms sont ceux des familles de modèles ; le fichier, l'URL et la
/// somme de contrôle de chacun appartiennent au magasin de modèles (SV-095).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModelSize {
    /// Le plus petit : un aperçu, sur n'importe quelle machine.
    Tiny,
    /// Rapide, assez précis pour repérer les segments.
    Base,
    /// Le compromis du budget de performance (docs/INGENIERIE.md § 4.2).
    Small,
    /// Précis, lent sur CPU.
    Medium,
    /// Le plus précis ; demande une carte graphique ou de la patience.
    Large,
}

#[cfg(test)]
pub(crate) mod tests {
    use std::error::Error as StdError;
    use std::sync::Arc;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Rend toujours la même transcription : la forme d'un adaptateur, sans
    /// moteur. L'alignement (`align.rs`) se teste dessus.
    pub(crate) struct Fixed(pub(crate) Transcript);

    impl Transcriber for Fixed {
        fn transcribe(&self, _audio: &Path, _opts: TranscribeOptions) -> Result<Transcript, Error> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn the_port_is_shared_as_a_trait_object() -> TestResult {
        let transcript = Transcript {
            language: LanguageTag::parse("sr-Latn")?,
            segments: vec![],
        };
        let transcriber: Arc<dyn Transcriber> = Arc::new(Fixed(transcript.clone()));
        let opts = TranscribeOptions {
            language: None,
            model: ModelSize::Small,
            word_timestamps: true,
        };
        assert_eq!(
            transcriber.transcribe(Path::new("voice.wav"), opts)?,
            transcript
        );
        Ok(())
    }

    #[test]
    fn options_name_every_field_and_round_trip() -> TestResult {
        let detect = TranscribeOptions {
            language: None,
            model: ModelSize::Small,
            word_timestamps: true,
        };
        let json = serde_json::to_string(&detect)?;
        assert_eq!(
            json,
            r#"{"language":null,"model":"Small","word_timestamps":true}"#
        );
        assert_eq!(serde_json::from_str::<TranscribeOptions>(&json)?, detect);
        let forced = TranscribeOptions {
            language: Some(LanguageTag::parse("fr")?),
            ..detect
        };
        let json = serde_json::to_string(&forced)?;
        assert!(json.starts_with(r#"{"language":"fr","#), "{json}");
        assert_eq!(serde_json::from_str::<TranscribeOptions>(&json)?, forced);
        Ok(())
    }

    #[test]
    fn every_model_size_round_trips_through_json() -> TestResult {
        for size in [
            ModelSize::Tiny,
            ModelSize::Base,
            ModelSize::Small,
            ModelSize::Medium,
            ModelSize::Large,
        ] {
            let json = serde_json::to_string(&size)?;
            assert_eq!(serde_json::from_str::<ModelSize>(&json)?, size, "{json}");
        }
        assert_eq!(serde_json::to_string(&ModelSize::Tiny)?, "\"Tiny\"");
        Ok(())
    }

    #[test]
    fn options_refuse_an_invalid_language_and_an_unknown_field() {
        let refused = |json: &str| {
            serde_json::from_str::<TranscribeOptions>(json).map_err(|error| error.to_string())
        };
        // serde_json ajoute la position derrière un message imbriqué.
        assert!(
            refused(r#"{"language":"xx-YY-zz","model":"Small","word_timestamps":true}"#)
                .is_err_and(|message| {
                    message.starts_with("« xx-YY-zz » n'est pas une étiquette de langue")
                }),
            "la règle de l'étiquette vaut pour une option lue d'un fichier"
        );
        assert!(
            refused(r#"{"language":null,"model":"Small","word_timestamps":true,"threads":4}"#)
                .is_err_and(|message| message.starts_with("unknown field `threads`")),
            "les fils d'exécution se règlent à la construction de l'adaptateur"
        );
    }
}
