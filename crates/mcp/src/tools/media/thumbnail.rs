//! La vignette d'un média, telle que `media_info` la sert : **un bloc
//! image du protocole**, à côté de l'objet de réponse, jamais du base64
//! dans cet objet (ADR 0007).
//!
//! Le plafond est celui que l'ADR fixe à une vignette, 32 Kio : les blocs
//! image ne comptent pas dans les 64 Kio d'une réponse, ils ont le leur, et
//! c'est l'outil qui le pose. Une vignette de 320 colonnes pèse quelques
//! kibioctets en WebP comme en PNG ; au-delà du plafond, l'image ne part
//! pas et la réponse le dit (`thumbnail`), plutôt que de faire passer à
//! l'agent une image qu'il paierait au prix d'une page entière.
//!
//! Le type MIME vient du port qui a écrit la vignette
//! ([`svarog_media::Thumbnail::format`]), jamais de l'extension du
//! fichier : un client qui décode lit ce qu'on lui annonce.

use std::fs;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::model::ContentBlock;
use svarog_media::{Thumbnail as MediaThumbnail, ThumbnailFormat};
use svarog_timeline::MediaId;

use crate::error::adapter::THUMBNAIL_UNREADABLE;
use crate::error::{ToolError, text, tool_error};

/// Ce qu'une vignette pèse au plus pour partir en bloc image : 32 Kio
/// (ADR 0007, « Taille de réponse »).
const MAX_BYTES: u64 = 32 * 1024;

/// L'état de la vignette d'un média, tel que la réponse le nomme et tel
/// que le bloc image suit — ou ne suit pas.
pub(super) enum Thumbnail {
    /// L'image part dans un bloc image, à côté de l'objet de réponse. En
    /// boîte : un bloc de contenu pèse deux cents octets de plus que les
    /// deux autres variantes, que tout média sans image porte.
    Attached(Box<ContentBlock>),
    /// Le média n'a pas d'image : un son, un sous-titre seul.
    NoImage,
    /// L'image existe mais dépasse le plafond : elle ne part pas.
    TooLarge,
}

impl Thumbnail {
    /// Ce que la réponse écrit sous `thumbnail` : une énumération en
    /// chaîne `snake_case` (ADR 0007).
    pub(super) const fn state(&self) -> &'static str {
        match self {
            Self::Attached(_) => "attached",
            Self::NoImage => "no_image",
            Self::TooLarge => "too_large",
        }
    }

    /// Le bloc image à joindre au résultat, s'il y en a un.
    pub(super) fn block(self) -> Option<ContentBlock> {
        match self {
            Self::Attached(block) => Some(*block),
            Self::NoImage | Self::TooLarge => None,
        }
    }
}

/// La vignette du média `id`, lue là où le cache la tient.
///
/// # Errors
///
/// `thumbnail_unreadable` si le fichier que le cache vient de rendre ne se
/// lit pas : ce n'est pas un média sans vignette, c'est une vignette perdue
/// entre sa production et sa lecture, et l'agent qui rappellera la verra
/// refaite. Le code est celui de l'adaptateur, jamais le
/// `media_unreadable` du domaine : celui-là dit un fichier **source**
/// illisible, dont il faut changer, et les deux refus n'appellent pas la
/// même suite.
pub(super) fn read(id: MediaId, thumbnail: Option<MediaThumbnail>) -> Result<Thumbnail, ToolError> {
    let Some(thumbnail) = thumbnail else {
        return Ok(Thumbnail::NoImage);
    };
    let weight = fs::metadata(&thumbnail.path).map_err(|source| unreadable(id, &source))?;
    if weight.len() > MAX_BYTES {
        return Ok(Thumbnail::TooLarge);
    }
    let bytes = fs::read(&thumbnail.path).map_err(|source| unreadable(id, &source))?;
    let image = ContentBlock::image(STANDARD.encode(bytes), mime(thumbnail.format));
    Ok(Thumbnail::Attached(Box::new(image)))
}

/// Le type MIME du format que le port a écrit.
///
/// L'image d'aperçu (SV-149) a les mêmes deux formats, et l'annonce de la
/// même table : deux tables finiraient par diverger.
pub(in crate::tools) const fn mime(format: ThumbnailFormat) -> &'static str {
    match format {
        ThumbnailFormat::WebP => "image/webp",
        ThumbnailFormat::Png => "image/png",
    }
}

/// Le refus d'une vignette illisible : le média qu'elle montrait et ce que
/// le système en dit, jamais le chemin du cache. Les racines sont déclarées
/// depuis SV-164, mais le cache vit **hors** d'elles par construction — le
/// nommer serait publier un chemin absolu hors racines, ce que l'ADR 0007
/// interdit nommément dans un `message`.
fn unreadable(id: MediaId, source: &std::io::Error) -> ToolError {
    tool_error(
        THUMBNAIL_UNREADABLE,
        format!("lire la vignette du média : {source}"),
    )
    .with_details(serde_json::json!({ "id": text(id) }))
}
