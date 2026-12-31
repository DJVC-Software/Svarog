//! Deux lecteurs ouverts à la fois (SV-504) : le décodage de l'un ne
//! touche jamais ce que l'autre écrit.

use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::{Stems, decoded};
use crate::player::fixture::ffmpeg;
use crate::player::{FfmpegPlayer, Speaker};

type TestResult = Result<(), Box<dyn Error>>;

/// Un lecteur comme la fenêtre l'ouvre.
fn player() -> FfmpegPlayer {
    FfmpegPlayer::new(
        PathBuf::from("ffmpeg"),
        Speaker::ffplay(PathBuf::from("ffplay")),
    )
}

#[test]
fn a_stem_decoded_by_one_player_leaves_the_part_another_is_writing() -> TestResult {
    let work = std::env::temp_dir().join(format!("svarog-tiges-deux-{}", std::process::id()));
    fs::create_dir_all(&work)?;
    let rendered = work.join("rendu.wav");
    let made = ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:duration=0.2",
        rendered.to_str().ok_or("chemin")?,
    ])?;
    if !made {
        return Ok(());
    }
    let (one, two) = (player(), player());
    let stems = |player: &FfmpegPlayer| Stems {
        ffmpeg: PathBuf::from("ffmpeg"),
        stash: Arc::clone(&player.stems),
    };
    let writing = stems(&two).stash.dir()?.join("autre.part");
    fs::write(&writing, b"en cours")?;
    let mine = stems(&one).stash.dir()?.join("mien.part");
    fs::write(&mine, b"en cours")?;
    let target = decoded(&stems(&one), &rendered, None)?;
    assert!(target.is_file());
    assert!(
        writing.is_file(),
        "le décodage de l'un efface le .part de l'autre"
    );
    assert!(mine.is_file(), "le ménage efface un .part du lecteur même");
    fs::remove_dir_all(&work)?;
    Ok(())
}
