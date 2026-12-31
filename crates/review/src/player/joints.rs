//! Le lecteur sur ffmpeg contre de vrais morceaux (SV-454) : douze
//! morceaux d'une seconde encodés chacun à part, comme le serveur les
//! rend, sous un clip son qui couvre tout le montage, mixé par la fenêtre
//! (SV-469). Chaque seconde, l'image a une trame blanche et le son un bip
//! qui commence au même instant : leurs instants, lus à la sortie du
//! lecteur, disent si l'image et le son restent calés d'une jointure à
//! l'autre. Le mix va au rythme de l'horloge : une épreuve dure ce que
//! dure son montage.
//!
//! Le haut-parleur de l'épreuve est un `ffmpeg` qui écrit le PCM reçu
//! dans un fichier. Sans ffmpeg sur le poste, rien n'est joué, sauf sous
//! `SVAROG_REQUIRE_FFMPEG`, où c'est un échec.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use svarog_timeline::{FrameRate, Timecode};

use super::fixture::{ffmpeg, one_clip};
use super::live::PRIMING;
use super::{FfmpegPlayer, Speaker};
use crate::domain::{Piece, Reel, Scene, Source};
use crate::window::{Course, Feed, Player};

type TestResult = Result<(), Box<dyn Error>>;

/// Les morceaux de l'épreuve, d'une seconde chacun.
const PIECES: i64 = 12;

/// Les octets d'une seconde de son lu : 48 kHz, stéréo, 16 bits.
pub(super) const SECOND: usize = 192_000;

/// Une trame à 25 i/s, en échantillons à 48 kHz.
const FRAME_SAMPLES: i64 = 1_920;

/// Un répertoire neuf pour l'épreuve `name`.
pub(super) fn dir(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("svarog-joints-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le montage de l'épreuve sous `dir`, ses morceaux prêts selon `ready`,
/// et la scène qui le fait entendre : `None` sans ffmpeg.
pub(super) fn montage(
    dir: &Path,
    ready: impl Fn(usize) -> bool,
) -> Result<Option<(Reel, Scene)>, Box<dyn Error>> {
    let sound = dir.join("son.wav");
    let beeps = "aevalsrc='if(lt(mod(t,1),0.04),0.8*sin(2*PI*1000*t),0)':s=48000:d=12";
    let sound_text = sound.to_string_lossy().into_owned();
    let decoded = ["-ac", "2", "-c:a", "pcm_s16le", &sound_text];
    if !ffmpeg(&[&["-f", "lavfi", "-i", beeps][..], &decoded[..]].concat())? {
        return Ok(None);
    }
    let mut pieces = Vec::new();
    for index in 0..PIECES {
        let file = dir.join(format!("{index}.mp4"));
        let flash = format!(
            "color=c=black:s=160x90:r=25:d=1,format=yuv420p,\
             geq=lum='if(eq(mod(N+{},25),0),235,16)':cb=128:cr=128",
            index * 25
        );
        let file_text = file.to_string_lossy().into_owned();
        let encode = ["-c:v", "libx264", "-preset", "ultrafast", &file_text];
        ffmpeg(&[&["-f", "lavfi", "-i", flash.as_str()][..], &encode[..]].concat())?;
        pieces.push(Piece {
            file: file_text,
            start: Timecode::new(index, 1)?,
            end: Timecode::new(index + 1, 1)?,
            ready: ready(usize::try_from(index)?),
        });
    }
    let (scene, media) = one_clip(PIECES)?;
    let reel = Reel {
        pieces,
        sources: vec![Source {
            media,
            file: Some(sound_text),
        }],
        stem: None,
        texts: None,
        captions: Vec::new(),
        duration: Timecode::new(PIECES, 1)?,
        width: 160,
        height: 90,
    };
    Ok(Some((reel, scene)))
}

/// Le lecteur de l'épreuve, son haut-parleur écrivant dans `heard`.
pub(super) fn player(heard: &Path) -> FfmpegPlayer {
    let args = [
        "-y", "-v", "error", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i", "pipe:0",
    ];
    let mut args: Vec<_> = args.into_iter().map(Into::into).collect();
    args.extend(["-f".into(), "s16le".into(), heard.as_os_str().to_owned()]);
    FfmpegPlayer::new(
        PathBuf::from("ffmpeg"),
        Speaker::new(PathBuf::from("ffmpeg"), args),
    )
}

/// Les instants, en trames à 25 i/s, des trames blanches que `feed`
/// donne, jusqu'à ce qu'il se taise `quiet`.
fn flashes(feed: &Feed, quiet: Duration) -> Result<(Vec<i64>, i64), Box<dyn Error>> {
    let rate = FrameRate::new(25, 1)?;
    let (mut flashes, mut count) = (Vec::new(), 0);
    loop {
        match feed.stills.recv_timeout(quiet) {
            Ok(ranked) => {
                let shot = ranked.shot;
                count += 1;
                let bright = shot.rgba.chunks(4).filter(|pixel| pixel[0] > 128).count();
                if bright * 2 > shot.rgba.len() / 4 {
                    flashes.push(shot.at.frames_at(rate)?);
                }
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                return Ok((flashes, count));
            }
        }
    }
}

/// Le son reçu par le haut-parleur, une fois `bytes` octets arrivés.
pub(super) fn heard(file: &Path, bytes: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let pcm = fs::read(file).unwrap_or_default();
        if pcm.len() >= bytes || Instant::now() > deadline {
            return Ok(pcm);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Le premier échantillon de chaque bip du canal gauche de `pcm`.
pub(super) fn beeps(pcm: &[u8]) -> Vec<i64> {
    let mut onsets = Vec::new();
    let mut last: Option<i64> = None;
    for (index, frame) in pcm.as_chunks::<4>().0.iter().enumerate() {
        let sample = i16::from_le_bytes([frame[0], frame[1]]);
        let at = i64::try_from(index).unwrap_or(i64::MAX);
        if sample.unsigned_abs() > 3_000 && last.is_none_or(|last| at - last > 24_000) {
            onsets.push(at);
            last = Some(at);
        }
    }
    onsets
}

/// Ce que le haut-parleur a reçu après l'amorce, une fois `seconds`
/// secondes de son arrivées : ce qui se joue depuis l'instant de départ.
pub(super) fn played(file: &Path, seconds: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let primed = PRIMING * 4;
    let pcm = heard(file, primed + seconds * SECOND)?;
    Ok(pcm.get(primed..).unwrap_or_default().to_vec())
}

/// LE CRITÈRE du calage : lus bout à bout, les douze morceaux donnent
/// une trame blanche à chaque seconde pile, et le son mixé un bip au même
/// instant, à une trame près — aussi après dix jointures.
///
/// Les mutations qu'elle tue : les trames datées par un compte depuis le
/// départ plutôt que par leur morceau, un morceau sauté, le son mixé
/// décalé de la source ou de l'instant de départ (`player/picture.rs`,
/// `player/live.rs`, `player/mix.rs`).
#[test]
// L'écart mesuré se dit au journal de test : la PR le rapporte.
#[allow(clippy::print_stderr)]
fn picture_and_sound_stay_within_a_frame_after_ten_joints() -> TestResult {
    let dir = dir("calage")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let file = dir.join("entendu.pcm");
    let feed = player(&file).play(
        &reel,
        Timecode::ZERO,
        Course::forward(FrameRate::new(25, 1)?),
    )?;
    feed.tape.mix(&scene);
    let (flashes, count) = flashes(&feed, Duration::from_secs(5))?;
    let pcm = played(&file, 11)?;
    drop(feed);
    assert_eq!(count, 300, "chaque trame une fois");
    assert_eq!(
        flashes,
        (0..12).map(|second| second * 25).collect::<Vec<_>>()
    );
    let beeps = beeps(&pcm);
    assert!(beeps.len() >= 11, "{} bips", beeps.len());
    let mut widest = 0;
    for (second, onset) in beeps.iter().enumerate() {
        let expected = i64::try_from(second)? * 48_000;
        let gap = (onset - expected).abs();
        assert!(
            gap <= FRAME_SAMPLES,
            "bip de la seconde {second} décalé de {gap} échantillons"
        );
        widest = widest.max(gap);
    }
    eprintln!(
        "SV-469 : écart image-son le plus large, 11 jointures : {widest} échantillons à 48 kHz"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// LE CRITÈRE de l'attente : le second morceau pas prêt, l'image s'arrête
/// à la fin du premier, l'horizon y reste, et le son n'est pas mixé
/// au-delà ; dit prêt, la lecture reprend où elle s'était arrêtée, sans
/// trame ni échantillon sauté : les bips qui suivent tombent à leur
/// instant.
///
/// Les mutations qu'elle tue : le son mixé sans regarder l'horizon, un
/// morceau pas prêt lu quand même, l'attente jamais levée
/// (`player/live.rs`, `player/picture.rs`).
#[test]
fn a_piece_not_ready_holds_picture_and_sound_until_it_is() -> TestResult {
    let dir = dir("attente")?;
    let Some((mut reel, scene)) = montage(&dir, |index| index != 1)? else {
        return Ok(());
    };
    let file = dir.join("entendu.pcm");
    let feed = player(&file).play(
        &reel,
        Timecode::ZERO,
        Course::forward(FrameRate::new(25, 1)?),
    )?;
    feed.tape.mix(&scene);
    let (_, count) = flashes(&feed, Duration::from_secs(2))?;
    assert_eq!(count, 25, "le premier morceau seul");
    assert_eq!(feed.tape.horizon(), Some(Timecode::new(1, 1)?));
    std::thread::sleep(Duration::from_millis(1_500));
    let held = fs::read(&file).unwrap_or_default().len();
    assert!(
        held <= SECOND + PRIMING * 4,
        "{held} octets de son, au-delà d'une seconde"
    );
    for piece in &mut reel.pieces {
        piece.ready = true;
    }
    feed.tape.ready(&reel);
    let (flashes, count) = flashes(&feed, Duration::from_secs(5))?;
    assert_eq!(count, 275, "tout le reste");
    assert_eq!(flashes.first(), Some(&25));
    let beeps = beeps(&played(&file, 4)?);
    drop(feed);
    let third = beeps.get(3).ok_or("pas de bip à trois secondes")?;
    assert!(
        (third - 3 * 48_000).abs() <= FRAME_SAMPLES,
        "bip de trois secondes à {third}"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Partie du milieu d'un morceau, la lecture date sa première trame à
/// l'instant de départ et le son part du même instant : la trame blanche
/// et le bip de chaque seconde qui suit restent ensemble.
///
/// Les mutations qu'elle tue : le premier morceau décodé depuis son
/// début, ou ses trames datées depuis lui plutôt que depuis le départ
/// (`player/picture.rs`), le mix parti du début (`player/live.rs`).
#[test]
fn a_reading_from_inside_a_piece_starts_both_at_that_instant() -> TestResult {
    let dir = dir("milieu")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let file = dir.join("entendu.pcm");
    let from = Timecode::new(7, 1)?;
    let feed = player(&file).play(&reel, from, Course::forward(FrameRate::new(25, 1)?))?;
    feed.tape.mix(&scene);
    let (flashes, count) = flashes(&feed, Duration::from_secs(5))?;
    let pcm = played(&file, 4)?;
    drop(feed);
    assert_eq!(count, 125, "de sept secondes au bout");
    assert_eq!(flashes.first(), Some(&(7 * 25)));
    let beeps = beeps(&pcm);
    assert!(beeps.len() >= 4, "{} bips", beeps.len());
    for (second, onset) in beeps.iter().enumerate().take(4) {
        let expected = i64::try_from(second)? * 48_000;
        assert!(
            (onset - expected).abs() <= FRAME_SAMPLES,
            "bip {second} à {onset}"
        );
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}
