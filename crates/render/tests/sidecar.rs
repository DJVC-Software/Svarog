//! Le second critère de SV-079 : un rendu en `Sidecar` livre le `.srt`
//! à côté de la sortie, sous le nom de celle-ci, octet pour octet celui
//! de la demande, et laisse l'image intacte.
//!
//! Les deux moitiés se tiennent l'une l'autre. Le même rendu est joué
//! deux fois, une fois sans sous-titres et une fois avec les mêmes
//! sous-titres livrés : les deux trames extraites au même instant sont
//! identiques, octet pour octet, et c'est cela qui prouve que livrer un
//! `.srt` ne touche pas l'image — là où l'incruster la change
//! (`tests/subtitles.rs`). Sans la seconde assertion, l'égalité des
//! trames ne dirait rien ; sans la première, le fichier livré pourrait
//! accompagner n'importe quelle image.
//!
//! La timeline est petite — une seconde d'un seul clip en 320 × 240 —
//! parce que le critère ne porte ni sur la résolution ni sur le montage :
//! ceux-là sont ceux de `tests/renderer.rs`. Le média est celui de
//! `just fixtures`.
//!
//! Le ffmpeg est celui que `media` trouve et vérifie
//! ([`FfmpegBinaries::discover`]) ; sans ffmpeg utilisable sur ce poste,
//! le test le dit sur stderr et rend `Ok(())`, comme `tests/compile.rs`.

// Un rendu non joué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex, ProxyPolicy};
use svarog_render::{
    FfmpegRenderer, Launch, OutputPreset, RenderJob, RenderOutput, Renderer, SubtitleMode,
    Subtitles,
};
use svarog_timeline::{
    Clip, FrameRate, IdGen, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::Recorder;

type TestResult = Result<(), Box<dyn StdError>>;

/// Résolution de la timeline : petite, le critère ne porte pas dessus.
const RESOLUTION: (u32, u32) = (320, 240);

/// Le fichier de sous-titres de la demande, en UTF-8 et en cyrillique :
/// ce sont ces octets-là qui doivent se retrouver à côté de la sortie.
const SRT: &str = "1\n00:00:00,200 --> 00:00:00,800\nЗдраво, свете\n";

/// Une seconde du média `just fixtures`, posée à zéro.
fn timeline(
    index: &MediaIndex,
    media: svarog_timeline::MediaId,
) -> Result<Timeline, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        RESOLUTION,
    )?;
    let mut timeline = Timeline::new(settings);
    let track = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent de l'index")?;
    let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
    let clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(0, 1)?)?;
    timeline.add_clip(track, clip)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// La tâche : la petite timeline vers `output`, avec `subtitles` s'il y
/// en a.
fn job(
    binaries: &FfmpegBinaries,
    output: &Path,
    subtitles: Option<Subtitles>,
) -> Result<RenderJob, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let source = common::fixtures_dir().join("testsrc-1080p-10s.mp4");
    let mut index = MediaIndex::default();
    let media = index.import(&prober, &mut IdGen::new(), &source)?;
    let job = RenderJob::new(
        Arc::new(timeline(&index, media)?),
        Arc::new(index),
        RenderOutput {
            path: output.to_path_buf(),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: false,
            subtitles,
            fit: svarog_render::Fit::Exact,
        },
        None,
    )?;
    Ok(job)
}

/// Rend `output` et rend les octets de sa trame à 0,5 s, extraite en
/// PNG.
fn rendered_frame(
    binaries: &FfmpegBinaries,
    output: &Path,
    subtitles: Option<Subtitles>,
) -> Result<Vec<u8>, Box<dyn StdError>> {
    let runtime = common::runtime()?;
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    ));
    let sink = Arc::new(Recorder::watching());
    // L'appelant nomme son rendu depuis SV-080 ; un test n'en lance qu'un.
    let launch = Launch {
        id: common::render_id(1)?,
        job: job(binaries, output, subtitles)?,
        sink: Arc::clone(&sink) as _,
        cancel: Arc::new(sink.stop()),
    };
    let result = renderer.start(launch)?.wait()?;
    assert_eq!(result.path, output);
    frame(binaries, output)
}

/// Les octets de la trame de `video` à 0,5 s, extraite en PNG.
fn frame(binaries: &FfmpegBinaries, video: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let png = video.with_extension("png");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-ss", "0.5"]);
    command.arg("-i").arg(video);
    command.args(["-frames:v", "1", "-update", "1"]);
    command.arg(&png);
    common::run(command, "extraction de trame")?;
    Ok(fs::read(&png)?)
}

/// Le `.srt` de la demande, écrit dans `dir`.
fn srt_source(dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let path = dir.join("demande-sr.srt");
    fs::write(&path, SRT)?;
    Ok(path)
}

#[test]
fn a_delivered_srt_lands_beside_the_output_byte_for_byte_and_leaves_the_image_alone() -> TestResult
{
    let Some(binaries) = common::ffmpeg("sidecar")? else {
        return Ok(());
    };
    let dir = common::temp_dir("sidecar")?;
    let source = srt_source(&dir)?;

    // Le témoin : le même rendu, sans sous-titres.
    let plain = rendered_frame(&binaries, &dir.join("sans.mp4"), None)?;

    let delivered = dir.join("avec.mp4");
    let with_subtitles = rendered_frame(
        &binaries,
        &delivered,
        Some(Subtitles {
            source: source.clone(),
            mode: SubtitleMode::Sidecar,
        }),
    )?;

    let sidecar = delivered.with_extension("srt");
    assert!(sidecar.is_file(), "{} n'a pas été livré", sidecar.display());
    assert_eq!(
        fs::read(&sidecar)?,
        fs::read(&source)?,
        "le fichier livré n'est pas celui de la demande, octet pour octet"
    );
    assert_eq!(
        with_subtitles, plain,
        "livrés à côté, les sous-titres ont changé l'image"
    );
    assert!(
        !dir.join("sans.srt").exists(),
        "un rendu sans sous-titres n'en livre aucun"
    );

    // Le dossier ne s'efface qu'après un rendu vérifié : un échec le
    // laisse à inspecter.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
