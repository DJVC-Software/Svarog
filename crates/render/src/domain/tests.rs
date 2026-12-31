use std::error::Error as StdError;
use std::path::PathBuf;

use svarog_timeline::{Timecode, TimelineSettings, fixtures};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// `[start, end)` en secondes entières.
fn span(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    let range = TimeRange::new(Timecode::new(start, 1)?, Timecode::new(end - start, 1)?)?;
    Ok(range)
}

fn output(path: &str) -> RenderOutput {
    RenderOutput {
        path: PathBuf::from(path),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: Fit::Exact,
    }
}

/// Tâche sur [`fixtures::simple_cut`], qui dure 5 s.
fn job(path: &str, range: Option<TimeRange>) -> Result<RenderJob, Box<dyn StdError>> {
    let timeline = Arc::new(fixtures::simple_cut()?);
    let media_index = Arc::new(MediaIndex::default());
    let job = RenderJob::new(timeline, media_index, output(path), range)?;
    Ok(job)
}

/// Message du refus ; une tâche acceptée se lit dans l'assertion.
fn refusal(path: &str, range: Option<TimeRange>) -> String {
    job(path, range).map_or_else(
        |error| error.to_string(),
        |job| format!("acceptée : {:?} {:?}", job.output, job.range),
    )
}

#[test]
fn new_keeps_the_timeline_the_index_the_output_and_the_range() -> TestResult {
    let range = span(1, 3)?;
    let job = job("out/final.mp4", Some(range))?;
    assert_eq!(job.timeline.duration(), Timecode::new(5, 1)?);
    assert_eq!(*job.media_index, MediaIndex::default());
    assert_eq!(job.output, output("out/final.mp4"));
    assert_eq!(job.range, Some(range));
    Ok(())
}

#[test]
fn new_accepts_no_range_and_a_range_that_ends_at_the_duration() -> TestResult {
    assert_eq!(job("final.mp4", None)?.range, None);
    assert_eq!(
        job("final.mp4", Some(span(0, 5)?))?.range,
        Some(span(0, 5)?)
    );
    assert_eq!(
        job("final.mp4", Some(span(2, 5)?))?.range,
        Some(span(2, 5)?)
    );
    Ok(())
}

#[test]
fn new_refuses_a_range_that_ends_after_the_timeline() -> TestResult {
    assert_eq!(
        refusal("final.mp4", Some(span(2, 6)?)),
        "intervalle [2/1, 6/1) hors de la timeline de 5/1 s"
    );
    assert_eq!(
        refusal("final.mp4", Some(span(5, 6)?)),
        "intervalle [5/1, 6/1) hors de la timeline de 5/1 s",
        "un intervalle qui commence à la durée n'a rien à rendre"
    );
    Ok(())
}

#[test]
fn new_refuses_a_range_that_starts_before_zero() -> TestResult {
    assert_eq!(
        refusal("final.mp4", Some(span(-1, 1)?)),
        "intervalle [-1/1, 1/1) hors de la timeline de 5/1 s"
    );
    Ok(())
}

#[test]
fn new_refuses_any_range_on_an_empty_timeline() -> TestResult {
    let settings = TimelineSettings::new(
        48_000.try_into()?,
        svarog_timeline::FrameRate::FPS_25,
        (1920, 1080),
    )?;
    let refused = RenderJob::new(
        Arc::new(Timeline::new(settings)),
        Arc::new(MediaIndex::default()),
        output("final.mp4"),
        Some(span(0, 1)?),
    );
    assert!(
        refused.is_err_and(|error| matches!(
            error,
            Error::RangeOutsideTimeline { duration, .. } if duration.num() == 0
        )),
        "une timeline vide dure 0 s : aucun intervalle n'y tient"
    );
    Ok(())
}

#[test]
fn new_refuses_an_empty_output_path_before_looking_at_the_range() -> TestResult {
    assert_eq!(refusal("", None), "chemin de sortie vide");
    assert_eq!(
        refusal("", Some(span(2, 6)?)),
        "chemin de sortie vide",
        "la sortie se juge avant l'intervalle"
    );
    Ok(())
}

/// UN RENDU FINAL REFUSE UN INDEX PRÉSENTÉ AILLEURS, et le refuse
/// **par son nom** (SV-287).
///
/// C'est la garde positive : elle ne dépend pas de qui appelle, et
/// elle voit l'index qu'un `crates/mcp` ou un `crates/cli` aurait
/// proxifié avant de le passer — le geste que SV-149 fera. L'index
/// de ce test est présenté exactement comme `frame/proxies.rs` le
/// présente : un chemin de plus, rien d'autre.
///
/// Mutations qui la font tomber : retirer le contrôle de
/// `RenderJob::new` ; poser le drapeau à la construction de l'index
/// plutôt qu'à la substitution (la seconde assertion tombe).
#[test]
fn new_refuses_a_media_index_presented_elsewhere() -> TestResult {
    let timeline = Arc::new(fixtures::simple_cut()?);
    let media = svarog_timeline::IdGen::new().fresh()?;
    let index = crate::compile::tests::media::index(&[(media, "a.mp4", 0)])?;
    let presented = index.presented_by(|_, _| Some(PathBuf::from("proxy-540.mp4")));
    let refused = RenderJob::new(
        Arc::clone(&timeline),
        Arc::new(presented),
        output("final.mp4"),
        None,
    );
    assert_eq!(
        refused.err().map(|error| error.to_string()),
        Some("index de médias présenté ailleurs : un rendu final lit les sources".to_owned())
    );
    // Le même index, rien de présenté : la tâche passe. Sans cette
    // moitié, refuser tout index ferait un test vert.
    RenderJob::new(timeline, Arc::new(index), output("final.mp4"), None)?;
    Ok(())
}
