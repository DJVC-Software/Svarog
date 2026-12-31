//! Ports `Transcriber`/`Synthesizer`, adaptateurs whisper, `ElevenLabs`, Google TTS, Piper, ajustement de durée par ffmpeg
//!
//! Voir `docs/INGENIERIE.md`. Le port [`Transcriber`] rend un
//! [`Transcript`] : une [`LanguageTag`] BCP 47 et des [`Segment`] horodatés
//! dans le temps rationnel de `timeline`, chacun découpé en [`Word`] qui
//! tiennent dans leur segment ; chaque niveau porte une [`Confidence`],
//! une probabilité rationnelle. [`TranscribeOptions`] dit la langue, si on
//! la connaît, la [`ModelSize`] et si les mots sont horodatés.
//!
//! Le port [`Synthesizer`] fait le chemin inverse : un catalogue de
//! [`Voice`] par langue, chacune désignée par un [`VoiceId`] opaque, puis un
//! fichier audio pour une [`SynthRequest`] — texte borné, voix, vitesse en
//! [`svarog_timeline::Ratio`], [`AudioSpec`] — rendu en [`SynthOutput`] avec
//! la forme qu'il a vraiment, sa durée et, si le moteur facture, un
//! [`Cost`]. Le [`Provider`] d'une voix nomme qui la sert, parce que son
//! identifiant n'a de sens que chez lui ; rien d'autre ici ne nomme un
//! moteur : c'est à l'adaptateur de traduire. Deux services distants le
//! font, derrière des features actives par défaut : [`ElevenLabsSynthesizer`]
//! (`elevenlabs`) rend du MP3, [`GoogleTtsSynthesizer`] (`google-tts`) un
//! WAV à 48 kHz ; la clé d'API leur arrive du câblage en `SecretString` et
//! ne sort jamais — absente, [`Error::MissingCredential`] nomme la
//! variable où elle manque —, ils partagent le fil vers le service —
//! délai, plafond, reprise — et traduisent ce que celui-ci répond en
//! variantes d'[`Error`]. Une transcription s'écrit en sous-titres SRT,
//! VTT et ASS — celui-ci avec un [`AssStyle`] — et se relit depuis un SRT
//! corrigé à la main. Le serbe s'écrit dans les deux alphabets :
//! [`transliterate`] passe un texte de l'un à l'autre selon la table
//! officielle, [`Script`] nomme l'écriture visée, et
//! [`Transcript::in_script_of`] comme
//! [`SynthRequest::in_script_of`] l'appliquent d'après une étiquette — celle
//! visée par l'export de sous-titres, celle de la [`Voice`] avant la
//! synthèse. Le [`Glossary`] du projet nomme les termes que la traduction ne
//! touche pas et que la synthèse prononce juste : chaque [`Occurrence`] dit
//! où un terme est dit dans une transcription, et
//! [`Glossary::apply_to_synth`] écrit chaque terme comme il se prononce. Le
//! glossaire se désérialise ; le fichier qui le porte et son format sont à
//! l'appelant.
//!
//! Une phrase serbe ne dure pas le temps de la phrase française :
//! [`FfmpegFitter`] (feature `ffmpeg`, active par défaut) fait tenir une
//! [`SynthOutput`] dans son segment selon une [`FitPolicy`] — accélérée
//! par `atempo` jusqu'à dix pour cent, par `rubberband` jusqu'à un quart
//! quand ffmpeg l'a, complétée de silence quand elle est plus courte — et
//! rend un [`FitOutput`] : le WAV ajusté, ou `Overflow` avec le rapport
//! quand la voix devrait aller trop vite, pour que l'appelant reformule
//! ou décale.
//!
//! Un texte connu se pose sur l'audio qui le dit : [`Aligner`] demande au
//! [`Transcriber`] une transcription au mot dans la langue du texte, apparie
//! les mots attendus aux mots reconnus par distance d'édition, et rend
//! chaque mot attendu en [`Word`] ; celui que la transcription ne confirme
//! pas a une confiance nulle et un intervalle pris entre ses voisins.
//!
//! Les modèles whisper vivent dans un [`ModelStore`] : un dossier où
//! chaque [`ModelSize`] se télécharge une fois depuis Hugging Face
//! (feature `remote`), vérifié contre la somme SHA-256 de sa table, et
//! d'où [`ModelStore::ensure`] rend ensuite le chemin sans réseau ;
//! [`Network::Offline`] — ce que `SVAROG_OFFLINE=1` demande au câblage —
//! ne télécharge rien et dit le modèle absent.
//!
//! `WhisperTranscriber` (feature `whisper`, hors de `default` : elle
//! compile whisper.cpp) transcrit en local avec ces modèles : un WAV PCM
//! 16 bits mono à 16 kHz, tel que `media` l'extrait, devient un
//! [`Transcript`] horodaté au mot, la langue détectée quand on ne la
//! donne pas.
//!
//! Le crate expose aussi un exemplaire de chaque variante d'[`Error`],
//! `fixtures::errors`, derrière la feature `fixtures` : ce sur quoi la
//! table des codes du serveur MCP se prouve exhaustive (ADR 0007).

mod align;
mod confidence;
#[cfg(feature = "elevenlabs")]
mod elevenlabs;
mod error;
#[cfg(feature = "ffmpeg")]
mod ffmpeg_fit;
mod fit;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod glossary;
#[cfg(feature = "google-tts")]
mod google_tts;
#[cfg(feature = "remote")]
mod http;
mod language;
mod models;
#[cfg(feature = "remote")]
mod output;
mod port;
mod segment;
mod serbian;
mod subtitles;
mod synth;
mod synth_request;
mod transcript;
mod voice;
#[cfg(feature = "whisper")]
mod whisper;

pub use align::Aligner;
pub use confidence::Confidence;
#[cfg(feature = "elevenlabs")]
pub use elevenlabs::{ElevenLabsConfig, ElevenLabsSynthesizer};
pub use error::Error;
#[cfg(feature = "ffmpeg")]
pub use ffmpeg_fit::FfmpegFitter;
pub use fit::{FitOutput, FitPolicy};
pub use glossary::{Glossary, GlossaryEntry, Occurrence};
#[cfg(feature = "google-tts")]
pub use google_tts::{GoogleTtsConfig, GoogleTtsSynthesizer};
pub use language::LanguageTag;
pub use models::{ModelStore, Network};
pub use port::{ModelSize, TranscribeOptions, Transcriber};
pub use segment::{Segment, Word};
pub use serbian::{Script, transliterate};
pub use subtitles::AssStyle;
pub use synth::{Cost, CostUnit, SynthOutput, Synthesizer};
pub use synth_request::{AudioFormat, AudioSpec, SynthRequest};
pub use transcript::Transcript;
pub use voice::{Gender, Provider, Voice, VoiceId};
#[cfg(feature = "whisper")]
pub use whisper::WhisperTranscriber;
