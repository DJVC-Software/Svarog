//! La couverture d'un rendu (SV-488) : `render_start {cover}` écrit en
//! plus l'image de la timeline à un instant, au cadre du projet, en PNG à
//! côté de la sortie — `<sortie sans extension>.cover.png`, la forme des
//! variantes et des pistes séparées (`variants.rs`) —, un titre posé
//! dessus si l'appel en donne un.
//!
//! **Le titre est un calque de plus sur l'instantané du rendu**, sur une
//! piste de texte posée au sommet le temps d'une trame : il se dessine par
//! le même chemin que tout titre (`render/src/compile/text.rs`), habillé
//! par le modèle nommé. Sa place et son corps sont ceux du domaine
//! ([`cover_title`]) : dans la zone sûre du réseau du préréglage
//! d'export, jamais sous l'interface de `TikTok`, Reels ou Shorts. Le
//! projet n'est pas touché.
//!
//! **L'image est celle de `preview {output}`** (`preview/still.rs`) : la
//! trame qui contient l'instant, au cadre entier, sans perte, par le même
//! tour d'aperçu. Les sous-titres n'y sont pas, incrustés ou non : une
//! couverture porte son titre, pas une réplique.
//!
//! **Tout se juge avant d'écrire, et l'image s'écrit avant la file** :
//! un modèle inconnu, un instant hors de la timeline ou une image qui ne
//! s'écrit pas refusent l'appel sans qu'aucun rendu n'y entre.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmcp::model::ErrorData;
use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::Frame;
use svarog_render::{Error as RenderError, FontIndex, FrameRequest, FrameScale, RenderJob};
use svarog_timeline::{
    COVER_FONTS, Cover, Glyphs, Network, TextPreset, TimeRange, Timecode, Timeline, TrackKind,
    cover_title,
};

use crate::error::adapter::UNKNOWN_TITLE_PRESET;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::render::Preview;
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;
use crate::tools::preview::closed;
use crate::tools::preview::still::written;
use crate::tools::text_layer::preset_name;
use crate::tools::time;

/// Le nom de la piste du titre, sur l'instantané seul.
const TRACK: &str = "Couverture";

/// La couverture demandée.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CoverParams {
    /// Instant de l'image, « num/den » ou « HH:MM:SS.mmm » : la trame qui
    /// le contient, sur la grille de la timeline.
    at: String,
    /// Titre posé sur l'image ; absent ou vide, l'image seule. Un saut de
    /// ligne y force une ligne ; les autres se coupent pour tenir.
    #[serde(default)]
    title: Option<String>,
    /// Modèle du titre, comme `text_layer_edit` : `tiktok` (défaut),
    /// `neon`, `classic_subtitle`, `youtube_title`, `minimal`, `episode`,
    /// `badge`, `pill`.
    #[serde(default)]
    preset: Option<String>,
}

/// La couverture jugée : sa trame, son titre et son fichier.
struct Planned {
    held: TimeRange,
    title: Option<(String, TextPreset)>,
    path: PathBuf,
}

impl SvarogServer {
    /// La couverture que `asked` demande du rendu `job`, sous le
    /// préréglage d'export `preset`, écrite ; ce que la réponse en dit.
    ///
    /// # Errors
    ///
    /// `unknown_title_preset`, `invalid_time`, `range_outside_timeline`
    /// avant tout processus ; `no_ffmpeg`, les refus de la trame et
    /// `image_unwritable` ensuite.
    pub(super) async fn cover(
        &self,
        asked: Option<&CoverParams>,
        job: &RenderJob,
        preset: &str,
    ) -> Result<Option<Value>, ToolFailure> {
        let Some(asked) = asked else {
            return Ok(None);
        };
        let planned = planned(asked, job)?;
        let network = Network::from_preset(preset);
        let (snapshot, media) = (Arc::clone(&job.timeline), Arc::clone(&job.media_index));
        let preview = self.renders().preview().await.map_err(ToolError::from)?;
        let turn = self
            .previews()
            .acquire_owned()
            .await
            .map_err(|_| closed())?;
        let path = planned.path.clone();
        let frame = off_the_executor(move || {
            // Le tour se rend quand l'image est écrite, sur le fil qui
            // l'écrit ; les polices se lisent sur ce fil aussi.
            let _turn = turn;
            let timeline = titled(&snapshot, &planned, network)?;
            let request = FrameRequest {
                timeline: &timeline,
                media: &media,
                at: planned.held.start(),
                size: FrameScale::Full,
                subtitles: None,
            };
            drawn(&preview, request, &planned.path)
        })
        .await?;
        let mut fields = Map::new();
        fields.insert("output".to_owned(), json!(path.to_string_lossy()));
        time::write(&mut fields, "at", frame.pts);
        fields.insert("width".to_owned(), json!(frame.width));
        fields.insert("height".to_owned(), json!(frame.height));
        Ok(Some(Value::Object(fields)))
    }
}

/// La trame de `request`, écrite en PNG dans `path`.
fn drawn(
    preview: &Preview,
    request: FrameRequest<'_>,
    path: &Path,
) -> Result<Arc<Frame>, ToolFailure> {
    let previewed = preview
        .timeline
        .render_frame(request)
        .map_err(ToolError::from)?;
    written(&previewed.frame, path)?;
    Ok(previewed.frame)
}

/// `asked` jugé contre la timeline et la sortie de `job`.
fn planned(asked: &CoverParams, job: &RenderJob) -> Result<Planned, ToolError> {
    let preset = preset(asked.preset.as_deref())?;
    let at = time::read(&asked.at, "cover.at")?;
    let held = held(&job.timeline, at)?;
    let title = asked
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(|title| (title.to_owned(), preset));
    Ok(Planned {
        held,
        title,
        path: beside(&job.output.path),
    })
}

/// La trame de `timeline` qui contient `at`, refusée hors de la timeline
/// comme `preview` la refuse (`render/src/compile/single.rs`).
fn held(timeline: &Timeline, at: Timecode) -> Result<TimeRange, ToolError> {
    let rate = timeline.settings().frame_rate();
    let frame = Timecode::from_frames(1, rate)?;
    let start = Timecode::from_frames(at.frame_containing(rate)?, rate)?;
    let held = TimeRange::new(start, frame)?;
    let duration = timeline.duration();
    if start.num() < 0 || duration < held.end() {
        return Err(RenderError::RangeOutsideTimeline {
            range: held,
            duration,
        }
        .into());
    }
    Ok(held)
}

/// Le modèle que `named` nomme ; `tiktok` sans nom.
fn preset(named: Option<&str>) -> Result<TextPreset, ToolError> {
    let Some(named) = named else {
        return Ok(TextPreset::Tiktok);
    };
    let known = TextPreset::ALL
        .into_iter()
        .find(|preset| preset_name(*preset) == named);
    known.ok_or_else(|| {
        let presets: Vec<&str> = TextPreset::ALL.into_iter().map(preset_name).collect();
        tool_error(
            UNKNOWN_TITLE_PRESET,
            format!(
                "cover.preset « {named} » : aucun modèle de titre de ce nom, parmi {}",
                presets.join(", ")
            ),
        )
        .with_details(json!({ "preset": named, "presets": presets }))
    })
}

/// L'instantané `timeline` relu, le titre de `planned` posé au sommet
/// pour sa seule trame, à la place que `network` laisse libre, dans une
/// police du poste. Bloquant : les polices se lisent.
fn titled(
    timeline: &Timeline,
    planned: &Planned,
    network: Option<Network>,
) -> Result<Timeline, ToolFailure> {
    let mut timeline: Timeline = serde_json::to_value(timeline)
        .and_then(serde_json::from_value)
        .map_err(|_| {
            ToolFailure::Broken(ErrorData::internal_error(
                "l'instantané de la timeline ne se relit pas",
                None,
            ))
        })?;
    let Some((title, preset)) = &planned.title else {
        return Ok(timeline);
    };
    let installed = FontIndex::detect();
    let font = font(&installed);
    let face = installed.metrics(font, title);
    let cover = Cover {
        title,
        preset: *preset,
        font,
        glyphs: face.as_ref().map(|face| Glyphs {
            units_per_em: face.units_per_em,
            advances: &face.advances,
        }),
        network,
        frame: timeline.settings().resolution(),
    };
    let track = timeline
        .add_track(TrackKind::Text, TRACK)
        .map_err(ToolError::from)?;
    let id = timeline.fresh().map_err(ToolError::from)?;
    let layer = cover_title(&cover, id, planned.held).map_err(ToolError::from)?;
    timeline.add_layer(track, layer).map_err(ToolError::from)?;
    Ok(timeline)
}

/// La première des [`COVER_FONTS`] que le poste porte ; la première sans
/// aucune, que le rendu refusera par `font_not_found`.
fn font(installed: &FontIndex) -> &'static str {
    COVER_FONTS
        .into_iter()
        .find(|family| installed.resolve(family).is_some())
        .unwrap_or(COVER_FONTS[0])
}

/// `<sortie sans extension>.cover.png`, dans le dossier de la sortie.
fn beside(output: &Path) -> PathBuf {
    let base = output
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    output.with_file_name(format!("{base}.cover.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cover_sits_beside_the_output_as_a_png() {
        assert_eq!(
            beside(Path::new("/ep/ep12.mp4")),
            Path::new("/ep/ep12.cover.png")
        );
        assert_eq!(
            beside(Path::new("/ep/brut")),
            Path::new("/ep/brut.cover.png")
        );
    }
}
