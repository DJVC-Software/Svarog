//! Ce que l'op `frame` regarde, copié sous le verrou du projet, et l'image
//! qu'elle en tire, hors de lui (SV-149).
//!
//! **Le verrou n'est tenu que le temps d'une copie.** Une trame coûte des
//! centaines de millisecondes ; rendue sous le verrou, chaque image que la
//! fenêtre demande retiendrait les appels de l'agent, et ceux de toutes
//! les sessions du serveur (ADR 0016). La timeline ne se clone pas — elle
//! porte le générateur d'identifiants — : elle s'écrit sous le verrou dans
//! la forme du fichier de projet, celle que la ressource du projet sert
//! (`resources.rs`), et se relit hors de lui, invariants prouvés. C'est
//! l'instantané de `render_start`, coupé en deux pour que la relecture,
//! qui croît avec la timeline, se fasse dehors aussi. L'index des médias
//! se copie, lui, tel quel ; d'un média seul, le chemin de sa source et
//! l'instant calé sur sa grille (`medium.rs`).
//!
//! **Un média se lit à sa source, jamais à son proxy.** Le proxy est une
//! entrée du cache, hors des racines par construction : chaque refus de
//! [`FrameSource`](svarog_media::FrameSource) — un fichier illisible, une
//! image absente à l'instant — nommerait alors un chemin hors racines,
//! ce que l'ADR 0007 interdit dans un message. La source, elle, est sous
//! une racine, sans quoi le projet ne se serait pas ouvert (SV-164), et le
//! binaire qui la lit ne s'y nomme que par son nom de fichier
//! (`media/src/launch.rs`). La trame d'une timeline lit bien le proxy
//! quand il couvre l'image (SV-287) : les refus de `render` ne portent
//! aucun chemin.

use std::path::PathBuf;
use std::sync::Arc;

use rmcp::model::ErrorData;
use serde_json::{Value, json};
use svarog_media::{Frame, FrameSize, MediaIndex};
use svarog_project::{LanguageTag, ProjectService};
use svarog_render::{FrameRequest, FrameScale, Picture, Read, Subtitles};
use svarog_timeline::{Timecode, Timeline};

use crate::error::adapter::RESPONSE_TOO_LARGE;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::render::Preview;
use crate::tools::render::subtitles::attached;

use super::medium;
use super::params::{Size, Source, Wanted};

/// Ce qu'une image pèse au plus (ADR 0007, « Taille de réponse ») : les
/// blocs image ne comptent pas dans les 64 Kio d'une réponse, ils ont le
/// leur.
const MAX_IMAGE_BYTES: usize = 256 * 1024;

/// Ce qui se regarde, copié sous le verrou, et à quel instant.
pub(super) enum Sight {
    /// La timeline, écrite dans la forme du fichier de projet, et l'index
    /// des médias qu'elle nomme.
    Timeline {
        /// Ce qui se relira en `Timeline`, hors du verrou.
        written: Value,
        /// Où sont ses médias.
        media: Box<MediaIndex>,
        /// L'instant demandé : le moteur le cale sur la trame qui le
        /// contient.
        at: Timecode,
        /// Les sous-titres de la langue que l'appel nomme, tels que le
        /// rendu les recevrait (SV-455).
        subtitles: Option<Subtitles>,
    },
    /// Un média seul.
    Media {
        /// Le fichier de sa source.
        path: PathBuf,
        /// L'instant déjà calé sur la trame de la source qui le contient.
        at: Timecode,
    },
}

/// Ce que l'appel a vu : la trame, d'où elle a été lue, et son image.
pub(super) struct Seen {
    /// La trame, son instant et ses dimensions.
    pub(super) frame: Arc<Frame>,
    /// Le fichier qui a répondu : un proxy, ou les sources.
    pub(super) read: Read,
    /// L'image qui part à l'agent.
    pub(super) picture: Picture,
}

impl Sight {
    /// Ce que `service` sert de ce que `wanted` regarde, copié : la seule
    /// chose faite sous le verrou.
    ///
    /// # Errors
    ///
    /// `no_project` sans projet ouvert ; `not_a_block` pour un bloc qui
    /// n'en est pas un ; `media_unknown_media` pour un
    /// média que l'index ne connaît pas ; ceux de `medium.rs` pour un
    /// média sans image ou un instant hors de sa durée ;
    /// `unknown_subtitles` si le projet n'attache rien à `language` ;
    /// [`ToolFailure::Broken`] si la timeline ne s'écrit pas.
    pub(super) fn taken(
        service: &ProjectService,
        wanted: Wanted,
        language: Option<&LanguageTag>,
    ) -> Result<Self, ToolFailure> {
        let editor = service.editor().map_err(ToolError::from)?;
        match wanted.source {
            Source::Timeline => Ok(Self::Timeline {
                written: serde_json::to_value(editor.timeline())
                    .map_err(|error| unreadable(&error))?,
                media: Box::new(service.media().index().clone()),
                at: wanted.at,
                // Les sous-titres de l'export, par le même chemin que
                // `render_start` : la trame ne peut pas en montrer d'autres.
                subtitles: language.map(|tag| attached(service, tag)).transpose()?,
            }),
            // Le contenu d'un bloc se monte comme `timeline_inspect
            // {block}` le lit (SV-551) ; ses sous-titres seraient ceux du
            // projet, que `params.rs` refuse à côté de lui.
            Source::Block(id) => Ok(Self::Timeline {
                written: serde_json::to_value(service.block_timeline(id).map_err(ToolError::from)?)
                    .map_err(|error| unreadable(&error))?,
                media: Box::new(service.media().index().clone()),
                at: wanted.at,
                subtitles: None,
            }),
            Source::Media(id) => {
                let entry = service.media().info(id).map_err(ToolError::from)?;
                let at = medium::instant(id, entry, wanted.at)?;
                Ok(Self::Media {
                    path: entry.path.clone(),
                    at,
                })
            }
        }
    }

    /// L'image de ce qui se regarde, à la taille `size` : à jouer hors de
    /// l'exécuteur, chaque port bloquant le fil le temps d'un processus.
    ///
    /// # Errors
    ///
    /// Les refus de `render` pour la timeline, de `media` pour un média, et
    /// de l'encodage ; `response_too_large` si l'image la plus légère
    /// dépasse encore le plafond ; [`ToolFailure::Broken`] si la timeline
    /// copiée ne se relit pas.
    pub(super) fn seen(self, preview: &Preview, size: Size) -> Result<Seen, ToolFailure> {
        let (frame, read) = self.frame(preview, (size.scale(), size.class()))?;
        let picture = preview
            .encoder
            .encode(&frame, MAX_IMAGE_BYTES)
            .map_err(ToolError::from)?;
        if picture.bytes.len() > MAX_IMAGE_BYTES {
            return Err(too_large(&picture).into());
        }
        Ok(Seen {
            frame,
            read,
            picture,
        })
    }

    /// La trame de ce qui se regarde au cadre entier du projet, à
    /// enregistrer (SV-448) : aucun plafond ne la borne, elle ne part pas
    /// à l'agent.
    ///
    /// # Errors
    ///
    /// Ceux de [`Self::seen`], hors l'encodage et le plafond.
    pub(super) fn full(self, preview: &Preview) -> Result<Arc<Frame>, ToolFailure> {
        let (frame, _) = self.frame(preview, (FrameScale::Full, FrameSize::Native))?;
        Ok(frame)
    }

    /// La trame de ce qui se regarde, à l'échelle d'une timeline ou à la
    /// classe d'un média, et le fichier qui a répondu.
    fn frame(
        self,
        preview: &Preview,
        (scale, class): (FrameScale, FrameSize),
    ) -> Result<(Arc<Frame>, Read), ToolFailure> {
        match self {
            Self::Timeline {
                written,
                media,
                at,
                subtitles,
            } => {
                let timeline: Timeline =
                    serde_json::from_value(written).map_err(|error| unreadable(&error))?;
                let request = FrameRequest {
                    timeline: &timeline,
                    media: &media,
                    at,
                    size: scale,
                    subtitles: subtitles.as_ref(),
                };
                let previewed = preview
                    .timeline
                    .render_frame(request)
                    .map_err(ToolError::from)?;
                Ok((previewed.frame, previewed.read))
            }
            Self::Media { path, at } => {
                let frame = preview
                    .media
                    .frame_at(&path, at, class)
                    .map_err(ToolError::from)?;
                Ok((frame, Read::Source))
            }
        }
    }
}

/// Le refus d'une image qui ne tient pas sous le plafond : jamais une
/// image tronquée. Une taille moindre y tiendra.
///
/// Le port rend la plus légère de ses images quand aucune ne tient : en
/// WebP, la qualité qu'il dit est la plus basse qu'il ait essayée ; un PNG
/// n'en a aucune à céder, et le refus ne lui en prête pas.
fn too_large(picture: &Picture) -> ToolError {
    let bytes = picture.bytes.len();
    let made = match picture.quality {
        Some(quality) => format!(" à la qualité {quality}"),
        None => ", sans perte".to_owned(),
    };
    let format = picture.format.extension();
    tool_error(
        RESPONSE_TOO_LARGE,
        format!("image {format} de {bytes} octets{made}, au plus {MAX_IMAGE_BYTES}"),
    )
    .with_details(json!({ "bytes": bytes, "maximum": MAX_IMAGE_BYTES }))
}

/// La timeline du projet ne fait pas l'aller-retour de sa forme écrite.
///
/// L'éditeur tient une timeline qui satisfait ses invariants, et le
/// fichier de projet l'écrit et la relit par la même forme : ce n'est pas
/// un appel à corriger mais le serveur à réparer, ce que l'ADR 0007 range
/// en `-32603` — comme `render_start`, pour le même instantané.
fn unreadable(error: &serde_json::Error) -> ToolFailure {
    // Le détail ne dirait rien à l'agent, et `rmcp` journalise l'erreur
    // rendue : c'est elle qui porte le diagnostic.
    let _ = error;
    ToolFailure::Broken(ErrorData::internal_error(
        "l'instantané de la timeline ne se relit pas",
        None,
    ))
}

#[cfg(test)]
mod tests {
    use svarog_media::ThumbnailFormat;

    use super::*;

    /// Une image trop lourde de 300 000 octets, au format et à la qualité
    /// donnés.
    fn heavy(format: ThumbnailFormat, quality: Option<u8>) -> Picture {
        Picture {
            format,
            quality,
            bytes: vec![0; 300_000],
        }
    }

    /// Un PNG n'a essayé aucune qualité : son refus ne lui en prête pas.
    #[test]
    fn a_png_too_heavy_is_refused_without_a_quality_it_never_had() {
        let refusal = too_large(&heavy(ThumbnailFormat::Png, None));
        assert_eq!(refusal.code, "response_too_large");
        assert_eq!(
            refusal.message,
            "image png de 300000 octets, sans perte, au plus 262144"
        );
        let said = json!({ "bytes": 300_000, "maximum": 262_144 });
        assert_eq!(refusal.details, Some(said));
    }

    /// Un WebP dit la qualité à laquelle il dépasse encore.
    #[test]
    fn a_webp_too_heavy_says_the_quality_it_was_made_at() {
        let refusal = too_large(&heavy(ThumbnailFormat::WebP, Some(25)));
        assert_eq!(
            refusal.message,
            "image webp de 300000 octets à la qualité 25, au plus 262144"
        );
    }
}
