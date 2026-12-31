//! L'op `frame` avec `output` (SV-448) : la trame de la timeline au cadre
//! entier du projet, écrite en PNG au chemin donné — la miniature d'une
//! vidéo, l'image à envoyer.
//!
//! **Le PNG s'écrit ici, pas par ffmpeg.** La trame est déjà en RGBA en
//! mémoire ; l'encodeur de l'aperçu ([`FrameEncoder`](svarog_render::FrameEncoder))
//! choisit le WebP quand le poste l'écrit et vise un plafond, deux choses
//! qu'une image à garder ne veut pas. Le PNG est sans perte, et rien ne le
//! borne : il ne part pas à l'agent, la réponse dit seulement où il est.
//!
//! **Le tour de l'aperçu est le même** : une image à la fois sur le
//! serveur, enregistrée ou montrée (`preview.rs`).

use std::fs;
use std::path::{Path, PathBuf};

use rmcp::model::{CallToolResult, ErrorData};
use serde_json::{Map, Value, json};
use svarog_media::{Frame, PixelFormat};
use svarog_project::LanguageTag;

use crate::error::adapter::IMAGE_UNWRITABLE;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;
use crate::tools::time;

use super::closed;
use super::params::Wanted;

impl SvarogServer {
    /// La trame de la timeline que `wanted` désigne, sous-titres de
    /// `language` compris, écrite en PNG dans `output`.
    pub(super) async fn still(
        &self,
        wanted: Wanted,
        language: Option<&LanguageTag>,
        output: PathBuf,
    ) -> Result<CallToolResult, ToolFailure> {
        let sight = self.sight(wanted, language)?;
        let preview = self.renders().preview().await.map_err(ToolError::from)?;
        let turn = self
            .previews()
            .acquire_owned()
            .await
            .map_err(|_| closed())?;
        let shown = output.to_string_lossy().into_owned();
        let frame = off_the_executor(move || {
            let _turn = turn;
            let frame = sight.full(&preview)?;
            written(&frame, &output)?;
            Ok::<_, ToolFailure>(frame)
        })
        .await?;
        let mut fields = Map::new();
        fields.insert("media_id".to_owned(), Value::Null);
        time::write(&mut fields, "at", frame.pts);
        fields.insert("width".to_owned(), json!(frame.width));
        fields.insert("height".to_owned(), json!(frame.height));
        fields.insert("format".to_owned(), json!("png"));
        fields.insert("output".to_owned(), json!(shown));
        Ok(CallToolResult::structured(Value::Object(fields)))
    }
}

/// `frame`, en PNG RGBA, dans le fichier `path`.
///
/// # Errors
///
/// `image_unwritable` si le fichier ne s'écrit pas ;
/// [`ToolFailure::Broken`] pour une trame qui n'est pas en RGBA, que la
/// timeline ne rend jamais.
pub(in crate::tools) fn written(frame: &Frame, path: &Path) -> Result<(), ToolFailure> {
    if frame.format != PixelFormat::Rgba8 {
        return Err(ToolFailure::Broken(ErrorData::internal_error(
            "la trame de la timeline n'est pas en RGBA",
            None,
        )));
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, frame.width, frame.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&frame.data));
    if written.is_err() {
        // Des octets à la taille de la trame, que `Frame::new` garantit :
        // l'encodeur n'a rien d'autre à refuser.
        return Err(ToolFailure::Broken(ErrorData::internal_error(
            "la trame ne s'encode pas en PNG",
            None,
        )));
    }
    fs::write(path, &bytes).map_err(|error| {
        tool_error(
            IMAGE_UNWRITABLE,
            format!("output : l'image ne s'écrit pas ({})", error.kind()),
        )
        .with_details(json!({ "parameter": "output" }))
        .into()
    })
}
