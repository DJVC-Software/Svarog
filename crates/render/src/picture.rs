//! Ce que le moteur veut d'une trame qu'on montre hors de lui : une
//! **image**, dans un format qu'un client sait lire, sous un poids que
//! l'appelant impose (SV-149).
//!
//! Une trame d'aperçu ([`Previewed`](crate::Previewed)) ou celle d'un média
//! ([`FrameSource`](svarog_media::FrameSource)) est du RGBA brut : huit
//! mébioctets en 1080p, trois et demi en 1280 × 720. L'outil `preview` du
//! serveur MCP la donne à l'agent en bloc image, plafonné à 256 Kio
//! (ADR 0007) : il faut l'encoder, et avec perte pour tenir. **WebP** quand
//! le ffmpeg du poste sait l'écrire, à la meilleure qualité qui tienne sous
//! le plafond ; **PNG** sinon, sans perte et donc sans réglage. C'est la
//! paire des vignettes ([`ThumbnailFormat`]), pour la même raison : `libwebp`
//! est une bibliothèque externe que toutes les constructions de ffmpeg
//! n'embarquent pas.
//!
//! **Un port à part**, et non une méthode de
//! [`FramePreview`](crate::FramePreview) : deux sources de trames en ont
//! besoin — la timeline montée et le média seul —, et la même image doit
//! en sortir, encodée de la même façon.
//!
//! **Le plafond est à l'appelant, la qualité à l'adaptateur.** Le port rend
//! la meilleure image qui tienne, ou la plus légère s'il n'y en a aucune :
//! refuser ce qui dépasse, et sous quel code, appartient à qui a posé le
//! plafond.

use svarog_media::{Frame, ThumbnailFormat};

use crate::domain::Error;

/// Une trame encodée en image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Ce qu'elle est.
    pub format: ThumbnailFormat,
    /// La qualité WebP qui l'a faite, sur 100 ; `None` en PNG, sans perte.
    pub quality: Option<u8>,
    /// Ses octets, tels qu'un fichier de ce format les porte.
    pub bytes: Vec<u8>,
}

/// Encode une trame en image.
///
/// `Send + Sync`, comme [`FramePreview`](crate::FramePreview) : le port se
/// partage en `Arc<dyn FrameEncoder>` depuis les binaires asynchrones, qui
/// l'appellent hors de l'exécuteur — l'appel bloque le fil.
pub trait FrameEncoder: Send + Sync {
    /// `frame` encodée à la meilleure qualité qui tienne en `ceiling`
    /// octets, ou à la plus basse si aucune n'y tient : l'image rendue
    /// peut dépasser `ceiling`, et c'est à l'appelant de le voir.
    ///
    /// # Errors
    ///
    /// [`Error::Spawn`] si le processus ne se lance pas ou dépasse son
    /// délai ; [`Error::Ffmpeg`] s'il refuse la trame ; [`Error::Follow`]
    /// si le fil qui l'attend s'interrompt.
    fn encode(&self, frame: &Frame, ceiling: usize) -> Result<Picture, Error>;
}
