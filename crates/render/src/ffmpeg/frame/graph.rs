//! Le graphe d'aperçu et sa ligne de commande : ce qui se pose derrière
//! le montage pour n'en garder qu'une trame, et les arguments que ffmpeg
//! lit pour l'écrire sur sa sortie standard.
//!
//! Le graphe du compilateur n'est pas touché : deux nœuds s'ajoutent
//! **derrière** sa sortie vidéo, avec des étiquettes que
//! `FilterGraph::labels` numérote après les siennes.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::compile::subtitles;
use crate::domain::{Error, RenderFile};
use crate::graph::{FilterGraph, FilterNode, VideoLabel};

use super::Wanted;
use crate::ffmpeg::{command, file_error};

/// Pose derrière la sortie vidéo de `graph` de quoi n'en garder qu'une
/// trame, et rend l'étiquette à donner à `-map`.
///
/// `select` d'abord, `scale` ensuite : mettre à l'échelle avant de
/// choisir redimensionnerait toutes les trames de la fenêtre — mesuré,
/// 423 ms contre 370 sur la fixture 1080p à `t = 9 s` en 480 × 270
/// (`docs/perf/render.md`).
///
/// Les sous-titres incrustés (SV-455) se posent entre les deux : sur la
/// seule trame choisie, que libass dessine donc une fois et non pour
/// toute la fenêtre, et au cadre du projet, comme au rendu, où le script
/// est mis en page. Ce chemin-ci les pose lui-même, après la trame
/// choisie, avec l'horodatage qu'elle porte dans le rendu entier.
///
/// # Errors
///
/// Celles des nœuds de `compile/subtitles.rs`.
pub(super) fn previewed(graph: &mut FilterGraph, wanted: &Wanted) -> Result<VideoLabel, Error> {
    let mut labels = graph.labels();
    let montage = graph.outputs.0;
    let mut chosen = labels.video();
    graph.nodes.push(FilterNode::new(
        "select",
        [("expr", format!("eq(n,{})", wanted.single.index))],
        [montage.into()],
        [chosen.into()],
    ));
    if let Some(ass) = &wanted.burn_in {
        let rebased = labels.video();
        let origin = wanted.single.window.start();
        graph
            .nodes
            .push(subtitles::rebased(origin, chosen, rebased)?);
        chosen = labels.video();
        graph.nodes.push(subtitles::burnt(ass, rebased, chosen)?);
    }
    let (width, height) = (wanted.layout.width, wanted.layout.height);
    if (width, height) == wanted.resolution {
        return Ok(chosen);
    }
    let sized = labels.video();
    graph.nodes.push(FilterNode::new(
        "scale",
        [("w", width.to_string()), ("h", height.to_string())],
        [chosen.into()],
        [sized.into()],
    ));
    Ok(sized)
}

/// Écrit le graphe dans `dir` et rend le chemin du script.
///
/// Par un fichier, jamais par la ligne de commande, pour la raison de
/// `prepare.rs` : un graphe de quelques dizaines de clips écrit des
/// milliers de caractères.
pub(super) fn script_of(graph: &FilterGraph, dir: &Path) -> Result<PathBuf, Error> {
    let script = dir.join("filters.txt");
    let text = graph.to_string();
    fs::write(&script, &text)
        .map_err(|error| file_error(RenderFile::FilterScript, &script, &error))?;
    tracing::debug!(script = %script.display(), graph = %text, "graphe d'aperçu compilé");
    Ok(script)
}

/// La ligne de commande : les `-i` du graphe, son script, la trame sur
/// stdout, et la sortie audio jetée — voir l'en-tête pour le pourquoi de
/// la seconde.
pub(super) fn arguments(graph: &FilterGraph, script: &Path, image: VideoLabel) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-v", "error"]
        .iter()
        .map(OsString::from)
        .collect();
    args.extend(command::inputs(graph));
    args.push("-/filter_complex".into());
    args.push(script.into());
    args.extend(["-map".into(), OsString::from(image.to_string())]);
    let one_frame = [
        "-frames:v",
        "1",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "pipe:1",
    ];
    args.extend(one_frame.iter().map(OsString::from));
    args.extend(["-map".into(), OsString::from(graph.outputs.1.to_string())]);
    // `-frames:a 1` n'est pas décoratif : sans lui, la sortie audio tire
    // le son du segment entier, le démultiplexeur lit tout le fichier et
    // le décodeur vidéo décode tout avec lui, `-frames:v 1` ou non.
    // Mesuré sur la fixture 1080p, segment de 10 s : 625 ms à `t = 1 s`
    // sans, 190 avec (`docs/perf/render.md`).
    args.extend(
        ["-frames:a", "1", "-f", "null", "-"]
            .iter()
            .map(OsString::from),
    );
    args
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;

    use svarog_timeline::{Timecode, fixtures};

    use svarog_platform::process::Command;

    use crate::compile::tests::media::index_for;
    use crate::compile::{Assets, compile, single};
    use crate::ffmpeg::frame::TIMEOUT;
    use crate::fonts::FontIndex;
    use crate::preview::FrameScale;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Le graphe d'aperçu de `simple_cut` à `at` secondes, à l'échelle
    /// `size`, et l'étiquette que `-map` prendra.
    fn previewed_graph(
        at: (i64, u32),
        size: FrameScale,
    ) -> Result<(FilterGraph, VideoLabel), Box<dyn StdError>> {
        let timeline = fixtures::simple_cut()?;
        let media = index_for(&timeline)?;
        let fonts = FontIndex::default();
        let resolution = timeline.settings().resolution();
        let wanted = Wanted {
            single: single::at(&timeline, Timecode::new(at.0, at.1)?)?,
            layout: size.layout(resolution)?,
            resolution,
            burn_in: None,
        };
        let assets = Assets {
            media: &media,
            fonts: &fonts,
            effects: crate::EffectBook::none(),
        };
        let window = Some(wanted.single.window);
        let mut graph = compile(&timeline, assets, window, None)?;
        let image = previewed(&mut graph, &wanted)?;
        Ok((graph, image))
    }

    #[test]
    fn the_preview_chain_selects_the_frame_and_leaves_the_graph_alone() -> TestResult {
        let (graph, image) = previewed_graph((3, 1), FrameScale::Full)?;
        assert_eq!(
            graph.to_string().rsplit(';').next(),
            Some("[v1]select=expr=eq(n\\,25)[v10]"),
            "le montage entre dans `select`, et rien ne le redimensionne"
        );
        // La branche a numéroté jusqu'à `[v9]` : l'étiquette neuve reprend
        // après elle, là où un générateur neuf aurait réécrit `[v1]`.
        assert_eq!(image.to_string(), "[v10]");
        graph.validate()?;
        Ok(())
    }

    #[test]
    fn a_narrower_frame_adds_a_scale_after_the_select() -> TestResult {
        let width = FrameScale::Width(NonZeroU32::new(480).ok_or("largeur nulle")?);
        let (graph, image) = previewed_graph((3, 1), width)?;
        let text = graph.to_string();
        let last: Vec<&str> = text.split(';').rev().take(2).collect();
        assert_eq!(
            last,
            [
                "[v10]scale=w=480:h=270[v11]",
                "[v1]select=expr=eq(n\\,25)[v10]",
            ],
            "`select` d'abord, `scale` ensuite"
        );
        assert_eq!(image.to_string(), "[v11]");
        Ok(())
    }

    #[test]
    fn the_command_line_maps_both_outputs_and_asks_one_raw_rgba_frame() -> TestResult {
        let (graph, image) = previewed_graph((3, 1), FrameScale::Full)?;
        let script = Path::new("filters.txt");
        let line = Command::new("ffmpeg", arguments(&graph, script, image), TIMEOUT);
        assert_eq!(
            line.to_string(),
            "ffmpeg -hide_banner -nostdin -v error -i b.mp4 -/filter_complex filters.txt \
             -map [v10] -frames:v 1 -f rawvideo -pix_fmt rgba pipe:1 \
             -map [a1] -frames:a 1 -f null -",
            "sans la seconde sortie, ffmpeg refuse de lier le graphe ; sans son \
             `-frames:a`, il décode tout le segment"
        );
        Ok(())
    }
}
