//! Le moteur de rendu que le binaire câble : la file (SV-080), et ce qui
//! fait voir une trame (SV-149, [`Preview`]), construits ensemble au
//! premier besoin et jamais avant.
//!
//! Un port, et non une [`RenderQueue`] passée toute faite, parce que la
//! construire coûte le poste entier. [`RenderQueue::new`] ne sonde rien,
//! mais le seul [`Renderer`](svarog_render::Renderer) livré, lui, sonde
//! tout : `FfmpegBinaries::discover` lance trois processus et échoue de
//! cinq façons, et `FfmpegRenderer::new` sonde les encodeurs matériels —
//! jusqu'à cinq secondes par candidat — puis lit les polices du poste.
//! C'est exactement ce que `cmd/svarog-mcp/src/project.rs` a refusé de
//! mettre devant `initialize`, dont le budget est de 100 ms : un serveur
//! qui ne démarrerait plus là où il démarre aujourd'hui.
//!
//! Le port sépare donc deux questions que le serveur pose séparément :
//! [`RenderEngine::queue`] construit s'il le faut — c'est `render_start`,
//! qui accepte d'attendre et de refuser —, [`RenderEngine::built`] ne
//! construit jamais — c'est `render_status` et `render_cancel`, dont la
//! réponse sur un poste sans ffmpeg est « aucun rendu », pas « ffmpeg
//! manque » : répondre ffmpeg à une question qui n'en parle pas serait
//! mentir.
//!
//! **L'aperçu naît avec la file**, par [`RenderEngine::preview`] : la
//! trame d'une timeline se compose par le même moteur que celui qui rend
//! (`FfmpegRenderer`, SV-082), et c'est sa construction qui coûte la sonde
//! du poste. Construire l'un sans l'autre la paierait deux fois ; le premier
//! des deux appels la paie pour les deux. L'image d'un média seul et
//! l'encodage de l'une ou l'autre en image partent du même ffmpeg, trouvé
//! une fois.
//!
//! Le port garde `svarog-platform` hors de ce crate : la configuration qui
//! dit où chercher ffmpeg appartient au câblage, et ce crate n'en importe
//! rien. `svarog-media`, lui, en est bien une dépendance de production —
//! `error/media.rs` en tient la table des codes —, et ce n'est donc pas ce
//! qui justifie l'énumération miroir [`Unavailable`] : les cinq causes
//! d'une détection ratée appartiennent à la *détection des médias*, pas au
//! port de rendu, et c'est le câblage qui possède la question « où est
//! ffmpeg ». Le `match` sans joker qui les nomme vit donc là où la question
//! se pose.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::json;
use svarog_media::FrameSource;
use svarog_render::{FrameEncoder, FramePreview, RenderQueue};

use crate::error::adapter::NO_FFMPEG;
use crate::error::{ToolError, tool_error};
use crate::steady::Steadier;

/// La file de rendu du serveur, construite à la demande.
pub trait RenderEngine: Send + Sync {
    /// La file, construite au premier appel et la même ensuite.
    ///
    /// Sonde le poste la première fois, ce qui peut prendre plusieurs
    /// secondes ; un échec ne fige rien, et l'appel suivant réessaie.
    ///
    /// # Errors
    ///
    /// [`EngineError`] : le poste n'a pas de ffmpeg utilisable, ou la
    /// file n'a pas obtenu ses fils.
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>>;

    /// La file si elle existe déjà, `None` sinon. Ne sonde rien, ne lance
    /// rien, ne bloque pas.
    fn built(&self) -> Option<Arc<RenderQueue>>;

    /// Ce qui fait voir une trame, construit avec la file au premier appel
    /// de l'une ou de l'autre, et le même ensuite.
    ///
    /// # Errors
    ///
    /// Celles de [`RenderEngine::queue`] : c'est la même construction.
    fn preview(&self) -> Pin<Box<dyn Future<Output = Result<Preview, EngineError>> + Send + '_>>;
}

/// Ce qui fait voir une trame (SV-149) : la trame composée d'un instant
/// de la timeline, celle d'un média seul, et l'image qui encode l'une ou
/// l'autre.
///
/// Trois ports partagés, que l'outil `preview` appelle hors de
/// l'exécuteur : chacun bloque le fil le temps d'un processus.
#[derive(Clone)]
pub struct Preview {
    /// La trame de la timeline montée, telle que le rendu la produirait.
    pub timeline: Arc<dyn FramePreview>,
    /// L'image d'un média à un instant, sans montage.
    pub media: Arc<dyn FrameSource>,
    /// L'encodage d'une trame en image, sous un plafond.
    pub encoder: Arc<dyn FrameEncoder>,
    /// L'analyse des médias à stabiliser (SV-522), par les mêmes
    /// binaires.
    pub steady: Arc<dyn Steadier>,
}

/// Ce qui empêche la file de naître.
#[derive(Debug, Clone, thiserror::Error)]
pub enum EngineError {
    /// Le poste n'a pas de ffmpeg utilisable, sous la cause que la
    /// détection a nommée.
    #[error("ffmpeg inutilisable sur ce poste : {0}")]
    NoFfmpeg(Unavailable),
    /// La file elle-même a refusé de démarrer ses fils.
    #[error("{0}")]
    Queue(#[from] svarog_render::Error),
}

/// Pourquoi ffmpeg n'est pas utilisable, une valeur par cause de la
/// détection des binaires.
///
/// Une valeur et non l'erreur de la détection : le message de sa première
/// cause énumère les répertoires du poste (docs/INGENIERIE.md § 7), et ses
/// cinq variantes n'ont ni module d'exemplaires ni table de codes. Le
/// `match` sans joker qui la nomme vit dans le câblage, à qui appartient
/// la question « où est ffmpeg » ; l'erreur entière va au journal, une
/// fois, à la frontière.
///
/// **Ces cinq valeurs sont du vocabulaire publié** — elles sortent sous
/// `details.reason` de `no_ffmpeg` — et c'est le seul du serveur posé hors
/// de `error/`, donc hors de portée des garde-fous qui gardent les cinq
/// tables (`CODES`, `taken_by_a_domain`). Ce qui les garde est le `match`
/// sans joker du câblage, que son test éprouve cause par cause
/// (`cmd/svarog-mcp/src/render.rs`). SV-163, qui relit l'ensemble des
/// tables, doit voir celle-ci aussi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// Aucun répertoire parcouru ne porte à la fois `ffmpeg` et `ffprobe`.
    NotFound,
    /// Le ffmpeg trouvé est antérieur à la version minimale exigée.
    TooOld,
    /// Un filtre que le rendu emploie manque à cette construction.
    MissingFilter,
    /// `ffmpeg -version` n'a pas rendu de version lisible.
    Unparseable,
    /// Le binaire trouvé ne s'est pas laissé interroger.
    Launch,
}

impl Unavailable {
    /// La cause en `snake_case`, telle que `details.reason` la porte.
    pub(crate) const fn reason(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::TooOld => "too_old",
            Self::MissingFilter => "missing_filter",
            Self::Unparseable => "unparseable",
            Self::Launch => "launch",
        }
    }
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "ni ffmpeg ni ffprobe sur ce poste",
            Self::TooOld => "le ffmpeg trouvé est trop ancien",
            Self::MissingFilter => "un filtre du rendu manque à ce ffmpeg",
            Self::Unparseable => "la version du ffmpeg trouvé ne se lit pas",
            Self::Launch => "le ffmpeg trouvé ne répond pas",
        })
    }
}

impl From<EngineError> for ToolError {
    fn from(error: EngineError) -> Self {
        let message = error.to_string();
        match error {
            // La cause en détails, et rien du poste : ce que l'agent peut
            // corriger est l'installation, pas son appel.
            EngineError::NoFfmpeg(cause) => {
                tool_error(NO_FFMPEG, message).with_details(json!({ "reason": cause.reason() }))
            }
            // Un fil de rendu qui ne se crée pas a déjà son code dans la
            // table du domaine : `worker`.
            EngineError::Queue(source) => Self::from(source),
        }
    }
}

#[cfg(test)]
mod tests;
