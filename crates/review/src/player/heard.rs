//! LE CRITÈRE de latence du mix en direct (SV-469) : une scène changée
//! pendant la lecture — ici un volume porté à zéro — s'entend moins de
//! 100 ms après, sans que rien ne s'arrête. Le temps se compte de
//! l'instant que l'horloge disait entendu au changement jusqu'au premier
//! échantillon que le haut-parleur reçoit changé : c'est l'avance du mix
//! sur ce qui s'entend. Le tampon propre au haut-parleur (celui de SDL
//! sous `ffplay`, ~43 ms) s'y ajoute sur un vrai poste ; l'épreuve, qui
//! écrit le son dans un fichier, ne l'a pas.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use svarog_timeline::{FrameRate, Timecode};

use super::fixture::{ffmpeg, one_clip_at};
use super::live::PRIMING;
use super::{FfmpegPlayer, Speaker};
use crate::domain::{Piece, Reel, Source, samples};
use crate::window::{Course, Player, Tape};

type TestResult = Result<(), Box<dyn Error>>;

/// La durée de l'épreuve, en secondes.
const SECONDS: i64 = 4;

/// Le montage de l'épreuve sous `dir` : un plan noir, et un son continu ;
/// `None` sans ffmpeg.
fn montage(dir: &Path) -> Result<Option<Reel>, Box<dyn Error>> {
    let sound = dir.join("la.wav").to_string_lossy().into_owned();
    let tone = format!("sine=f=440:r=48000:d={SECONDS}");
    let decoded = ["-ac", "2", "-c:a", "pcm_s16le", &sound];
    if !ffmpeg(&[&["-f", "lavfi", "-i", &tone][..], &decoded[..]].concat())? {
        return Ok(None);
    }
    let picture = dir.join("noir.mp4").to_string_lossy().into_owned();
    let black = format!("color=c=black:s=160x90:r=25:d={SECONDS},format=yuv420p");
    let encoded = ["-c:v", "libx264", "-preset", "ultrafast", &picture];
    ffmpeg(&[&["-f", "lavfi", "-i", &black][..], &encoded[..]].concat())?;
    let (_, media) = one_clip_at(SECONDS, 100)?;
    let seconds = Timecode::new(SECONDS, 1)?;
    let piece = Piece {
        file: picture,
        start: Timecode::ZERO,
        end: seconds,
        ready: true,
    };
    let sources = vec![Source {
        media,
        file: Some(sound),
    }];
    let (width, height) = (160, 90);
    Ok(Some(Reel {
        pieces: vec![piece],
        sources,
        stem: None,
        texts: None,
        captions: Vec::new(),
        duration: seconds,
        width,
        height,
    }))
}

/// Le lecteur de l'épreuve, son haut-parleur écrivant dans `heard`.
///
/// Sans `-probesize 32`, que `Speaker::ffplay` pose aussi, ffmpeg 8.0
/// sonde 5 Mo de son avant d'écrire quoi que ce soit, soit plus que les
/// quatre secondes de l'épreuve : le fichier n'existait pas encore à sa
/// lecture (SV-509). ffmpeg 9 n'attend pas.
fn player(heard: &Path) -> FfmpegPlayer {
    let args = [
        "-y",
        "-v",
        "error",
        "-probesize",
        "32",
        "-analyzeduration",
        "0",
        "-f",
        "s16le",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-i",
        "pipe:0",
    ];
    let mut args: Vec<_> = args.into_iter().map(Into::into).collect();
    args.extend(["-flush_packets", "1", "-f", "s16le"].map(Into::into));
    args.push(heard.as_os_str().to_owned());
    FfmpegPlayer::new("ffmpeg".into(), Speaker::new("ffmpeg".into(), args))
}

/// Le rang du premier échantillon tu de `pcm` à partir de `from`.
fn first_silent(pcm: &[u8], from: usize) -> Option<usize> {
    let frames = pcm.as_chunks::<4>().0;
    let silent = |frame: &[u8; 4]| i16::from_le_bytes([frame[0], frame[1]]) == 0;
    // Le la passe par zéro : tu, c'est tu sur une trame entière.
    (from..frames.len()).find(|&at| {
        frames
            .get(at..at + 1_920)
            .is_some_and(|run| run.iter().all(silent))
    })
}

/// Le premier instant de l'horloge de `tape` passé `change`, guetté à la
/// milliseconde.
fn reached(tape: &dyn Tape, change: Timecode) -> Result<Timecode, Box<dyn Error>> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(at) = tape.clock().filter(|at| *at >= change) {
            return Ok(at);
        }
        if Instant::now() > deadline {
            return Err("l'horloge n'avance pas".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
// La latence mesurée se dit au journal de test : la PR la rapporte.
#[allow(clippy::print_stderr)]
fn a_volume_change_while_playing_is_heard_within_a_hundred_milliseconds() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-heard-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let Some(reel) = montage(&dir)? else {
        return Ok(());
    };
    let (loud, _) = one_clip_at(SECONDS, 100)?;
    let (quiet, _) = one_clip_at(SECONDS, 0)?;
    let file = dir.join("entendu.pcm");
    let feed = player(&file).play(
        &reel,
        Timecode::ZERO,
        Course::forward(FrameRate::new(25, 1)?),
    )?;
    feed.tape.mix(&loud);
    let heard = reached(&*feed.tape, Timecode::new(3, 2)?)?;
    feed.tape.mix(&quiet);
    // Lu avant l'arrêt, qui tue le haut-parleur sans qu'il vide ses
    // tampons ; une demi-seconde après, il a écrit bien plus loin.
    std::thread::sleep(Duration::from_millis(1_000));
    let pcm = fs::read(&file)?;
    drop(feed);
    let heard = usize::try_from(samples(heard).ok_or("instant")?)?;
    let silent = first_silent(&pcm, PRIMING + heard).ok_or("le volume n'a pas changé")? - PRIMING;
    let lag = f64::from(u32::try_from(silent - heard)?) / 48.0;
    eprintln!("SV-469 : volume changé → entendu {lag:.1} ms après (avance du mix)");
    assert!(lag < 100.0, "entendu {lag:.1} ms après");
    assert!(
        first_silent(&pcm, PRIMING).is_some_and(|at| at >= PRIMING + heard),
        "tu avant le changement"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}
