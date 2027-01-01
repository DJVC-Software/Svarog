//! Le lecteur sur ffmpeg en boucle, en arrière et accéléré (SV-481),
//! contre les douze morceaux de `joints.rs` : une trame blanche et un bip
//! à chaque seconde pile. Les rangs et les instants des trames reçues
//! disent si le chemin est suivi à la trame près ; les bips reçus par le
//! haut-parleur de l'épreuve, un fichier, disent où le son en est.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use svarog_timeline::{FrameRate, Timecode};

use super::joints::{beeps, dir, montage, played, player};
use crate::domain::Shuttle;
use crate::window::{Course, Feed, Player};

type TestResult = Result<(), Box<dyn Error>>;

/// Les rangs et les trames, à 25 i/s, des `count` premières images que
/// `feed` donne.
fn walked(feed: &Feed, count: usize) -> Result<Vec<(i64, i64)>, Box<dyn Error>> {
    let rate = FrameRate::new(25, 1)?;
    let mut walked = Vec::new();
    while walked.len() < count {
        match feed.stills.recv_timeout(Duration::from_secs(10)) {
            Ok(ranked) => walked.push((ranked.step, ranked.shot.at.frames_at(rate)?)),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(walked)
}

/// Les fichiers sous `dir` qu'un processus tient encore ouverts, lus dans
/// `/proc` : la lecture finie, aucun ne doit l'être. Sous Windows, le
/// `remove_dir_all` qui suit le dit seul, par l'erreur 32 qu'il rend sur
/// un morceau qu'un décodeur lit encore (SV-520) ; ailleurs, effacer un
/// fichier ouvert réussit, d'où cette lecture.
#[cfg(target_os = "linux")]
fn held(dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mine = std::process::id().to_string();
    let mut held = Vec::new();
    for process in fs::read_dir("/proc")? {
        let process = process?;
        // Le nôtre garde `son.wav` ouvert pour le mix, et Windows laisse
        // effacer ce qu'un fichier de Rust tient : seul un autre processus
        // y fait obstacle.
        let name = process.file_name();
        let pid = name
            .to_str()
            .filter(|pid| pid.bytes().all(|b| b.is_ascii_digit()));
        // `self` et `thread-self` sont le nôtre sous un autre nom.
        if pid.is_none_or(|pid| pid == mine) {
            continue;
        }
        // Un processus qui finit, ou celui d'un autre, ne se lit pas.
        let Ok(fds) = fs::read_dir(process.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            if let Ok(target) = fs::read_link(fd.path())
                && target.starts_with(dir)
            {
                held.push(target);
            }
        }
    }
    Ok(held)
}

#[cfg(not(target_os = "linux"))]
// La signature de la lecture de `/proc`, pour un seul appel des deux côtés.
#[allow(clippy::unnecessary_wraps)]
fn held(_dir: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    Ok(Vec::new())
}

/// La façon de lire de `shuttle`, en boucle sur `span`, en secondes.
fn course(shuttle: Shuttle, span: Option<(i64, i64)>) -> Result<Course, Box<dyn Error>> {
    let span = match span {
        Some((start, end)) => Some((Timecode::new(start, 1)?, Timecode::new(end, 1)?)),
        None => None,
    };
    Ok(Course {
        rate: FrameRate::new(25, 1)?,
        shuttle,
        span,
    })
}

/// LE CRITÈRE de la boucle sur le vrai lecteur : l'entrée à 2 s, la
/// sortie à 4 s, la trame qui suit la 99 est la 50, à chaque tour, sans
/// trame sautée ; et le son revient au bip de l'entrée pile à son heure :
/// le raccord, mesuré, ne décale ni ne tait le moindre échantillon.
///
/// Les mutations qu'elle tue : le décodeur de l'entrée jamais rouvert au
/// tour (`player/picture.rs`), un son qui file au-delà de la sortie ou
/// reprend en retard (`player/tread.rs`).
#[test]
// Le raccord mesuré se dit au journal de test : la PR le rapporte.
#[allow(clippy::print_stderr)]
fn the_loop_comes_back_to_its_entry_frame_and_beep_on_time() -> TestResult {
    let dir = dir("boucle")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let file = dir.join("entendu.pcm");
    let looping = course(Shuttle::FORWARD, Some((2, 4)))?;
    let feed = player(&file).play(&reel, Timecode::new(2, 1)?, looping)?;
    feed.tape.mix(&scene);
    let walked = walked(&feed, 150)?;
    let pcm = played(&file, 5)?;
    drop(feed);
    let expected: Vec<(i64, i64)> = (0..150).map(|step| (step, 50 + step % 50)).collect();
    assert_eq!(walked, expected);
    let onsets = beeps(&pcm);
    assert!(onsets.len() >= 5, "{onsets:?}");
    let mut widest = 0;
    let first = onsets[0];
    for (second, onset) in onsets.iter().enumerate().take(5) {
        let gap = (onset - first - i64::try_from(second)? * 48_000).abs();
        widest = widest.max(gap);
    }
    assert_eq!(widest, 0, "bips à {onsets:?}");
    eprintln!("SV-481 : raccord de boucle, 2 tours : {widest} échantillon de décalage");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// LE CRITÈRE de l'image en arrière sur le vrai lecteur : partie de 6 s,
/// les trames viennent de la 149 à la 90, une par une, à travers la
/// jointure de 5 s, décodées par fenêtres en remontant.
///
/// Les mutations qu'elle tue : une fenêtre donnée dans l'ordre où elle se
/// décode, un morceau d'avant jamais ouvert, une trame de la jointure
/// sautée (`player/picture.rs`, `player/picture/batch.rs`).
#[test]
fn backward_frames_come_down_one_by_one_across_a_joint() -> TestResult {
    let dir = dir("arriere")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let feed = player(&dir.join("entendu.pcm")).play(
        &reel,
        Timecode::new(6, 1)?,
        course(Shuttle::toward(true), None)?,
    )?;
    feed.tape.mix(&scene);
    let walked = walked(&feed, 60)?;
    drop(feed);
    let expected: Vec<(i64, i64)> = (0..60).map(|step| (step, 149 - step)).collect();
    assert_eq!(walked, expected);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Une lecture en arrière arrêtée ne laisse aucun morceau ouvert : la
/// fin attend le fil de l'image, qui tue et attend ses décodeurs
/// (SV-520). Sous Windows, le `remove_dir_all` qui suivait tombait sur
/// l'erreur 32, un décodeur lisant encore son morceau.
///
/// Un décodeur tient un morceau avant l'arrêt — le lot suivant, lancé à
/// la première image —, sans quoi l'épreuve ne prouverait rien. Avant la
/// correction, elle ne tombait pas sous Linux, où le fil se défait vite :
/// la course n'y était pas assez large pour se voir.
///
/// La mutation qu'elle tue : une fin qui n'attend pas le fil
/// (`player/running.rs`).
#[test]
fn a_stopped_backward_reading_leaves_no_piece_open() -> TestResult {
    let dir = dir("arret")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let feed = player(&dir.join("entendu.pcm")).play(
        &reel,
        Timecode::new(6, 1)?,
        course(Shuttle::toward(true), None)?,
    )?;
    feed.tape.mix(&scene);
    assert_eq!(walked(&feed, 1)?.len(), 1, "aucune image");
    let mut waited = 0;
    while held(&dir)?.is_empty() && waited < 500 {
        std::thread::sleep(Duration::from_millis(10));
        waited += 1;
    }
    assert!(
        !held(&dir)?.is_empty() || cfg!(not(target_os = "linux")),
        "aucun décodeur ouvert"
    );
    drop(feed);
    assert_eq!(
        held(&dir)?,
        Vec::<PathBuf>::new(),
        "morceaux encore ouverts"
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Une lecture arrêtée ne laisse rien de ce que son haut-parleur a lancé
/// (SV-528). Le haut-parleur est un lanceur, comme le `ffmpeg.exe` de
/// Chocolatey : un shell, en test seulement, dont un `sleep` de trente
/// secondes tient un fichier du dossier. Tué seul, le lanceur laissait ce
/// fichier tenu ; sous Windows, le `remove_dir_all` qui suit tombait sur
/// l'erreur 32 (`backward_frames_come_down_one_by_one_across_a_joint`).
///
/// Le fichier est l'entrée du `sleep` : un processus qui meurt ferme ses
/// descripteurs dans l'ordre, et celui-ci se ferme avant la sortie dont
/// l'arrêt attend la fin. Un morceau lu après le tube, lui, s'attend de
/// lui-même (`decoder.rs`).
///
/// La mutation qu'elle tue : un haut-parleur tué sans son arbre
/// (`player/speaker.rs`).
#[cfg(target_os = "linux")]
#[test]
fn a_stopped_reading_leaves_nothing_its_speaker_launched() -> TestResult {
    let dir = dir("lanceur")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let kept = dir.join("tenu");
    fs::write(&kept, b"")?;
    let script = "sleep 30 <\"$0\" & cat >/dev/null; :";
    let args = ["-c".into(), script.into(), kept.clone().into_os_string()];
    let speaker = super::Speaker::new(PathBuf::from("sh"), args.into());
    let player = super::FfmpegPlayer::new(PathBuf::from("ffmpeg"), speaker);
    let feed = player.play(&reel, Timecode::ZERO, course(Shuttle::FORWARD, None)?)?;
    feed.tape.mix(&scene);
    assert_eq!(walked(&feed, 1)?.len(), 1, "aucune image");
    let mut waited = 0;
    while !held(&dir)?.contains(&kept) && waited < 500 {
        std::thread::sleep(Duration::from_millis(10));
        waited += 1;
    }
    assert!(held(&dir)?.contains(&kept), "le lancé ne tient rien");
    drop(feed);
    assert_eq!(held(&dir)?, Vec::<PathBuf>::new(), "fichier encore tenu");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Accéléré à ×4, une trame sur quatre se décode et se montre, au rang
/// qu'elle a sur le chemin.
///
/// La mutation qu'elle tue : chaque trame donnée, ou datée d'un compte
/// au lieu de son rang (`player/picture.rs`).
#[test]
fn at_four_one_frame_in_four_is_shown_at_its_step() -> TestResult {
    let dir = dir("quatre")?;
    let Some((reel, scene)) = montage(&dir, |_| true)? else {
        return Ok(());
    };
    let fast = Shuttle::FORWARD.faster(false).faster(false);
    let feed = player(&dir.join("entendu.pcm")).play(&reel, Timecode::ZERO, course(fast, None)?)?;
    feed.tape.mix(&scene);
    let walked = walked(&feed, 20)?;
    drop(feed);
    let expected: Vec<(i64, i64)> = (0..20).map(|rank| (rank * 4, rank * 4)).collect();
    assert_eq!(walked, expected);
    fs::remove_dir_all(&dir)?;
    Ok(())
}
