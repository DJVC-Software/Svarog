//! L'image et le son d'une lecture rendus à part (SV-412), contre le vrai
//! serveur : un geste sur le son ne réencode pas l'image, un geste sur
//! l'image d'un clip muet ne réencode pas le son.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use serde_json::{Value, json};

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::play::{played, renders};
use crate::{FIXTURE, test_dir};

/// Le plan sans son de `just fixtures` : cinq secondes en 720p.
const SILENT: &str = "testsrc-720p-noaudio-5s.mp4";

/// Une session sur un projet neuf de `dir`.
struct Session {
    agent: Agent,
    playback: PathBuf,
}

impl Session {
    /// Le serveur lancé sous `dir`, un projet ouvert.
    fn open(dir: &Path) -> Outcome<Self> {
        let mut agent = Agent::start(dir)?;
        agent.project(dir)?;
        let playback = dir.join("apercu.svarog.d").join("playback");
        Ok(Self { agent, playback })
    }

    /// Une piste de `kind` et, en 0, les `seconds` premières secondes de
    /// `media` : la piste et le clip.
    fn laid(&mut self, kind: &str, media: &Path, seconds: u32) -> Outcome<(String, String)> {
        let media_id = self.agent.import(media)?;
        let added = self.agent.done(
            "timeline_edit",
            &json!({ "op": "add_track", "kind": kind, "name": kind }),
        )?;
        let track = first(&added["created_track_ids"])?;
        let source =
            json!({ "media_id": media_id, "start": "0/1", "duration": format!("{seconds}/1") });
        let inserted = self.agent.done(
            "timeline_edit",
            &json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source }),
        )?;
        Ok((track, first(&inserted["created_clip_ids"])?))
    }

    /// Les fichiers finis du rendu de `side`, `picture` ou `sound`.
    fn rendered(&self, side: &str) -> Outcome<Vec<(String, SystemTime)>> {
        listing(&self.playback.join(side))
    }
}

/// Le premier identifiant d'une liste de réponse.
fn first(ids: &Value) -> Outcome<String> {
    Ok(ids[0].as_str().ok_or("identifiant absent")?.to_owned())
}

/// Les fichiers finis de `dir`, leur nom et leur date d'écriture.
fn listing(dir: &Path) -> Outcome<Vec<(String, SystemTime)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "mp4") {
            let name = path.file_name().ok_or("sans nom")?;
            files.push((
                name.to_string_lossy().into_owned(),
                fs::metadata(&path)?.modified()?,
            ));
        }
    }
    files.sort();
    Ok(files)
}

/// Le son d'une réponse `ready`.
fn sound(answer: &Value) -> Outcome<PathBuf> {
    Ok(PathBuf::from(
        answer["sound"]["file"].as_str().ok_or("son absent")?,
    ))
}

/// LE CRITÈRE : après un changement de volume, la seconde lecture ne rend
/// que le son — l'image d'avant est le même fichier, pas
/// réécrit —, et le son s'y entend six décibels plus bas.
///
/// Mutation qu'elle tue : le volume d'une piste laissé dans l'empreinte
/// de l'image (`tools/preview/play/print.rs`), ou une seule empreinte
/// pour les deux côtés.
#[test]
fn a_volume_change_renders_the_sound_and_reuses_the_picture() -> TestResult {
    let Some(machine) = machine("preview_play_volume")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-volume")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut session = Session::open(&dir)?;
    let (track, _) = session.laid("video", &media, 4)?;
    let before = played(&mut session.agent)?;
    let pictures = session.rendered("picture")?;
    // Quatre secondes : deux morceaux de l'image (SV-449).
    assert_eq!(pictures.len(), 2);
    assert_eq!(renders(&mut session.agent)?, 3);
    let volume = json!({ "op": "set_track", "track_id": track, "volume": 50 });
    session.agent.done("timeline_edit", &volume)?;
    let after = played(&mut session.agent)?;
    assert_eq!(
        session.rendered("picture")?,
        pictures,
        "l'image a été rendue à nouveau"
    );
    assert_eq!(session.rendered("sound")?.len(), 2);
    assert_eq!(renders(&mut session.agent)?, 4, "le son, rien d'autre");
    assert_eq!(after["pieces"], before["pieces"]);
    assert_eq!(machine.stream_kinds(&sound(&after)?)?, "audio");
    let drop = machine.loudness(&sound(&before)?)? - machine.loudness(&sound(&after)?)?;
    assert!(
        (drop - 6.02).abs() < 0.5,
        "le son baisse de {drop} dB, attendu 6"
    );
    session.agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Le déplacement d'un clip vidéo sans son rend les morceaux de l'image
/// qu'il touche, et reprend le son d'avant.
///
/// Mutation qu'elle tue : la position d'un clip muet gardée dans
/// l'empreinte du son (`tools/preview/play/print.rs`).
#[test]
fn moving_a_silent_clip_renders_the_picture_and_reuses_the_sound() -> TestResult {
    let Some(_machine) = machine("preview_play_silent_move")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-muet")?;
    let (media, silent) = (fixture(FIXTURE, &dir)?, fixture(SILENT, &dir)?);
    let mut session = Session::open(&dir)?;
    session.laid("video", &media, 4)?;
    let (above, clip) = session.laid("video", &silent, 1)?;
    let before = played(&mut session.agent)?;
    let sounds = session.rendered("sound")?;
    let moved = json!({ "op": "move", "clip_id": clip, "track_id": above, "at": "2/1" });
    session.agent.done("timeline_edit", &moved)?;
    let after = played(&mut session.agent)?;
    assert_eq!(
        session.rendered("sound")?,
        sounds,
        "le son a été rendu à nouveau"
    );
    // Avant : [0, 1), [1, 3), [3, 4) ; après : [0, 2), [2, 4), les
    // morceaux calés sur les coupes neuves (SV-449).
    assert_eq!(session.rendered("picture")?.len(), 5);
    assert_eq!(
        renders(&mut session.agent)?,
        4 + 2,
        "deux morceaux de l'image, rien d'autre"
    );
    assert_ne!(after["pieces"], before["pieces"]);
    assert_eq!(after["sound"], before["sound"]);
    assert_eq!(after["duration_display"], "00:00:04.000");
    session.agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// LA MESURE de SV-412, non assertée : le temps d'une seconde lecture
/// après un changement de volume, sur dix secondes en 1080p. Écrite sur
/// stderr ; la PR la rapporte, avant et après.
#[test]
fn the_play_after_a_volume_change_is_timed() -> TestResult {
    let Some(_machine) = machine("preview_play_timed")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-mesure")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut session = Session::open(&dir)?;
    let (track, _) = session.laid("video", &media, 10)?;
    let started = Instant::now();
    played(&mut session.agent)?;
    let first = started.elapsed();
    let volume = json!({ "op": "set_track", "track_id": track, "volume": 50 });
    session.agent.done("timeline_edit", &volume)?;
    let started = Instant::now();
    played(&mut session.agent)?;
    let second = started.elapsed();
    eprintln!("SV-412 : première lecture {first:?}, après un volume {second:?}");
    session.agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
