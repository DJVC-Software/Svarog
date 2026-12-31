//! Le temps des mots (SV-451) sur un faux transcripteur : une
//! transcription écrite à la main, en temps du média, que le faux rend
//! pour tout audio et en comptant ses appels. L'audio, lui, est vrai : un
//! la de quatre secondes généré par `lavfi`, que le cache des médias
//! extrait en WAV 16 kHz — sans ffmpeg, les épreuves de session se
//! taisent, comme celles des autres ops de `media_analyze`.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use svarog_speech::{
    Confidence, Error, LanguageTag, Segment, TranscribeOptions, Transcriber, Transcript, Word,
};
use svarog_timeline::{Ratio, TimeRange, Timecode};

use crate::testing::{Session, TestResult, Workspace, server_speaking, unshipped};

use super::Piece;
use super::timing::excerpt;

mod sessions;

/// Rend la même transcription pour tout audio, et compte ses appels.
struct Fixed {
    transcript: Transcript,
    calls: AtomicUsize,
}

impl Transcriber for Fixed {
    fn transcribe(&self, audio: &Path, _opts: TranscribeOptions) -> Result<Transcript, Error> {
        assert!(
            audio.is_file(),
            "l'audio extrait manque : {}",
            audio.display()
        );
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.transcript.clone())
    }
}

/// `[start, end)` en dixièmes de seconde.
fn tenths(start: i64, end: i64) -> Result<TimeRange, Box<dyn StdError>> {
    Ok(TimeRange::new(
        Timecode::new(start, 10)?,
        Timecode::new(end - start, 10)?,
    )?)
}

fn word(text: &str, start: i64, end: i64) -> Result<Word, Box<dyn StdError>> {
    Ok(Word {
        range: tenths(start, end)?,
        text: text.to_owned(),
        confidence: Confidence::new(Ratio::new(9, 10)?)?,
    })
}

/// « un deux trois quatre », en temps du média : deux segments, un mot
/// par seconde.
fn heard() -> Result<Transcript, Box<dyn StdError>> {
    let sure = Confidence::new(Ratio::new(9, 10)?)?;
    Ok(Transcript {
        language: LanguageTag::parse("fr")?,
        segments: vec![
            Segment::new(
                tenths(5, 20)?,
                "un deux",
                vec![word(" un", 5, 9)?, word(" deux", 15, 20)?],
                sure,
            )?,
            Segment::new(
                tenths(25, 38)?,
                "trois quatre",
                vec![word(" trois", 25, 30)?, word(" quatre", 33, 38)?],
                sure,
            )?,
        ],
    })
}

fn texts(words: &[Word]) -> Vec<&str> {
    words.iter().map(|word| word.text.trim()).collect()
}

fn starts(words: &[Word]) -> Vec<Timecode> {
    words.iter().map(|word| word.range.start()).collect()
}

#[test]
fn a_clip_keeps_the_words_its_source_plays_at_its_place_on_the_track() -> TestResult {
    // La source [1,8 s ; 3,4 s) à 10 s sur la piste, jouée deux fois plus
    // vite : « deux » (1,5 s) commence avant elle, « quatre » (3,3 s)
    // dépasse sa fin et y est rogné.
    let piece = Piece {
        media: serde_json::from_value(json!(1))?,
        source: tenths(18, 34)?,
        position: Timecode::new(10, 1)?,
        speed: Ratio::new(2, 1)?,
    };
    let part = excerpt(&heard()?, &piece)?;
    let words: Vec<Word> = part
        .segments
        .iter()
        .flat_map(|segment| segment.words().to_vec())
        .collect();
    assert_eq!(texts(&words), ["trois", "quatre"]);
    // trois : 10 + (2,5 − 1,8) / 2 = 10,35 ; quatre : 10 + 1,5 / 2 = 10,75,
    // fini à 10 + 1,6 / 2 = 10,8 au lieu de 11.
    assert_eq!(
        starts(&words),
        [Timecode::new(1035, 100)?, Timecode::new(1075, 100)?]
    );
    assert_eq!(words[1].range.end(), Timecode::new(108, 10)?);
    assert_eq!(part.segments.len(), 1);
    Ok(())
}

#[test]
fn a_clip_that_plays_no_word_keeps_no_segment() -> TestResult {
    let piece = Piece {
        media: serde_json::from_value(json!(1))?,
        source: tenths(39, 40)?,
        position: Timecode::ZERO,
        speed: Ratio::new(1, 1)?,
    };
    assert!(excerpt(&heard()?, &piece)?.segments.is_empty());
    Ok(())
}

/// Un la à 440 Hz de quatre secondes, en WAV sous `dir` ; `None` sans
/// ffmpeg.
fn voice(dir: &Path) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    let installed = process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok();
    if !installed {
        return Ok(None);
    }
    let output = dir.join("voix.wav");
    let status = process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .args(["sine=frequency=440:sample_rate=48000:duration=4"])
        .arg(&output)
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg a refusé la voix : {status}").into());
    }
    Ok(Some(output))
}

/// Un projet ouvert avec une piste audio « Voix », sur un serveur qui
/// transcrit par `transcriber` — ou ne transcrit pas.
async fn opened(
    workspace: &Workspace,
    transcriber: Option<Arc<Fixed>>,
) -> Result<Session, Box<dyn StdError>> {
    let mut speech = unshipped();
    if let Some(transcriber) = transcriber {
        speech = speech.with_transcriber(transcriber);
    }
    let mut session = Session::serve(server_speaking(workspace.path(), speech)?);
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Mots",
        "frame_rate": "25/1",
        "resolution": { "width": 1280, "height": 720 },
        "tracks": [{ "kind": "audio", "name": "Voix" }],
    });
    answer(&session.call("project_new", params).await?)?;
    Ok(session)
}

/// Le contenu structuré d'une réponse sans refus.
fn answer(result: &Value) -> Result<Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus inattendu : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// Le contenu structuré d'un refus.
fn refusal(result: &Value) -> Result<Value, Box<dyn StdError>> {
    if result["isError"] != json!(true) {
        return Err(format!("résultat sans refus : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// Le faux transcripteur, et son compteur d'appels partagé.
fn fixed() -> Result<Arc<Fixed>, Box<dyn StdError>> {
    Ok(Arc::new(Fixed {
        transcript: heard()?,
        calls: AtomicUsize::new(0),
    }))
}
