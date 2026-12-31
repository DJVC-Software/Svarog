//! Le temps de chaque mot dit, d'un média ou d'une piste (SV-451) : ce que
//! `media_analyze { op: "words" }` rend et ce que `subtitles_set { words:
//! { from_track } }` écrit, par un seul chemin.
//!
//! **Rien n'est réécrit.** L'audio d'un média est extrait une fois par le
//! cache des médias (`MediaService::audio`, WAV 16 kHz mono), transcrit au
//! mot par le [`Transcriber`] que le binaire câble — whisper.cpp, SV-096,
//! ses modèles dans le magasin de SV-095 —, et un texte attendu est posé
//! sur cette transcription par l'aligneur de SV-104
//! ([`Aligner::align_transcript`]) : le texte rendu est alors celui
//! attendu, pas celui que le moteur a cru entendre.
//!
//! **Une piste est ses clips bout à bout** (`plan.rs`) : chaque média
//! n'est transcrit qu'une fois par appel, même découpé en vingt clips, et
//! chaque clip en garde la part qu'il joue, portée au temps de la piste
//! par sa position et sa vitesse (`timing.rs`). Un texte unique s'aligne
//! sur la piste entière ; une liste de textes, un par clip, chacun sur le
//! sien. Un média seul rend ses mots en temps du média.
//!
//! **La transcription bloque**, des secondes par minute de voix : elle
//! tourne hors de l'exécuteur, le verrou du projet relâché. Seule
//! l'extraction de l'audio, qui écrit le cache, se fait sous le verrou.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::pin::Pin;

use rmcp::model::CallToolResult;

use svarog_speech::{Aligner, LanguageTag, ModelSize, Word};
use svarog_timeline::{MediaId, Ratio, TimeRange, Timecode};

use crate::error::{ToolError, ToolFailure};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;
use crate::tools::tracks::TrackRef;

pub(in crate::tools) use self::params::{ModelParam, texts};
pub(in crate::tools) use self::report::columns;

mod params;
mod plan;
mod report;
#[cfg(test)]
mod tests;
mod timing;

/// Ce que rend un outil asynchrone : un futur boxé, ce que l'adaptateur
/// asynchrone de `rmcp` exige.
pub(in crate::tools) type Answer<'a> =
    Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

/// Ce dont on veut les mots.
#[derive(Debug, Clone)]
pub(in crate::tools) enum Scope {
    /// Un média, sur `range` en temps du média ou en entier.
    Media {
        /// Le média.
        id: MediaId,
        /// La part à transcrire ; absente, tout le média.
        range: Option<TimeRange>,
    },
    /// Une piste, ses clips actifs bout à bout.
    Track(TrackRef),
}

/// Le texte attendu, s'il est connu.
#[derive(Debug, Clone)]
pub(in crate::tools) enum Texts {
    /// Aucun : les mots sont ceux que le moteur entend.
    Heard,
    /// Un texte pour tout ce qui est transcrit.
    Whole(String),
    /// Un texte par clip de la piste, dans l'ordre des clips.
    PerClip(Vec<String>),
}

/// Une demande de mots, jugée.
#[derive(Debug, Clone)]
pub(in crate::tools) struct WordsRequest {
    /// De quoi.
    pub(in crate::tools) scope: Scope,
    /// Le texte attendu.
    pub(in crate::tools) texts: Texts,
    /// La langue dite ; absente, le moteur la détecte.
    pub(in crate::tools) language: Option<LanguageTag>,
    /// Le modèle whisper.
    pub(in crate::tools) model: ModelSize,
}

/// Une part d'un média jouée sur la piste : sa source, où elle commence
/// sur la piste, et à quelle vitesse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tools) struct Piece {
    media: MediaId,
    source: TimeRange,
    position: Timecode,
    speed: Ratio,
}

/// Ce que l'appel transcrit : les parts, dans l'ordre, et l'audio extrait
/// de chaque média.
#[derive(Debug)]
struct Plan {
    pieces: Vec<Piece>,
    audio: BTreeMap<MediaId, PathBuf>,
}

impl SvarogServer {
    /// Les mots de `request`, dans l'ordre, au temps de la piste — ou du
    /// média pour un média seul.
    ///
    /// # Errors
    ///
    /// `no_transcriber` si le serveur ne transcrit pas ; `no_project` ;
    /// les refus de la piste, du média et de l'extraction ;
    /// `invalid_params` quand les textes par clip ne sont pas un par
    /// clip ; ceux du moteur et du magasin de modèles — `model_missing`
    /// dit comment obtenir le modèle.
    pub(in crate::tools) async fn words(
        &self,
        request: WordsRequest,
    ) -> Result<Vec<Word>, ToolFailure> {
        let transcriber = self.speech().transcriber()?;
        let plan = self.plan(&request)?;
        off_the_executor(move || timing::words(transcriber.as_ref(), &plan, &request)).await
    }
}

/// Le texte `text` aligné sur `heard`, dans `language` ou celle que le
/// moteur a reconnue.
fn aligned(
    heard: &svarog_speech::Transcript,
    text: &str,
    language: Option<&LanguageTag>,
) -> Result<Vec<Word>, ToolError> {
    let language = language.unwrap_or(&heard.language);
    Ok(Aligner::align_transcript(heard, text, language)?)
}
