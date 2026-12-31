//! La lecture par morceaux (SV-449, SV-454), contre le vrai serveur : une
//! retouche de l'image ne rend que les morceaux qu'elle touche, les
//! morceaux lus bout à bout n'ont ni trame perdue ni trame doublée, sous
//! un son d'un seul tenant, et le morceau sous la tête de lecture se rend
//! le premier.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{Machine, fixture, machine};
use crate::play::{piece_files, playable, played, played_within, renders};
use crate::{FIXTURE, test_dir};

/// Ce qu'attend au plus la première lecture du montage mesuré.
const PATIENCE: Duration = Duration::from_secs(600);

/// Un montage de `clips` plans de trois secondes bout à bout sur une
/// piste vidéo, sous `dir` : l'agent, et les clips dans l'ordre.
fn laid_end_to_end(dir: &Path, clips: u32) -> Outcome<(Agent, Vec<String>)> {
    let media = fixture(FIXTURE, dir)?;
    let mut agent = Agent::start(dir)?;
    agent.project(dir)?;
    let media_id = agent.import(&media)?;
    let track = json!({ "op": "add_track", "kind": "video", "name": "V1" });
    let added = agent.done("timeline_edit", &track)?;
    let track = added["created_track_ids"][0].clone();
    let mut ids = Vec::new();
    for index in 0..clips {
        let source = json!({ "media_id": media_id, "start": "0/1", "duration": "3/1" });
        let at = format!("{}/1", index * 3);
        let insert = json!({ "op": "insert", "track_id": track, "at": at, "source": source });
        let inserted = agent.done("timeline_edit", &insert)?;
        let clip = inserted["created_clip_ids"][0]
            .as_str()
            .ok_or("clip absent")?;
        ids.push(clip.to_owned());
    }
    Ok((agent, ids))
}

/// Le clip `clip` passé en gris.
fn greyed(agent: &mut Agent, clip: &str) -> Outcome<()> {
    let grey = json!({ "op": "set_clip", "clip_id": clip, "color": { "saturation": 0 } });
    agent.done("timeline_edit", &grey)?;
    Ok(())
}

/// Les morceaux finis sous `dir`, et leur date d'écriture.
fn pieces(dir: &Path) -> Outcome<Vec<(PathBuf, SystemTime)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir.join("apercu.svarog.d").join("playback").join("picture"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "mp4") {
            let written = fs::metadata(&path)?.modified()?;
            files.push((path, written));
        }
    }
    files.sort();
    Ok(files)
}

/// Le son d'une réponse.
fn sound(answer: &Value) -> Outcome<PathBuf> {
    Ok(PathBuf::from(
        answer["sound"]["file"].as_str().ok_or("son absent")?,
    ))
}

/// Le nom sans extension de `file` : celui de son rendu provisoire aussi.
fn stem(file: &Path) -> Outcome<String> {
    Ok(file
        .file_stem()
        .ok_or("fichier sans nom")?
        .to_string_lossy()
        .into_owned())
}

/// Les rendus finis de la file, dans l'ordre où ils ont été demandés : le
/// nom sans extension de chaque fichier écrit.
fn rendered_order(agent: &mut Agent) -> Outcome<Vec<String>> {
    let page = agent.done("render_status", &json!({}))?;
    let renders = page["renders"].as_array().ok_or("page sans rendus")?;
    let done = renders.iter().filter(|render| render["status"] == "done");
    done.map(|render| {
        let name = render["result"]["file_name"]
            .as_str()
            .ok_or("rendu sans fichier")?;
        stem(Path::new(name))
    })
    .collect()
}

/// Chaque trame décodée de l'image de `file` : son instant, en trames, et
/// l'empreinte de ses pixels, que `framemd5` écrit.
fn frames(machine: &Machine, file: &Path) -> Outcome<Vec<(i64, String)>> {
    let output = Command::new(machine.binaries().ffmpeg())
        .args(["-hide_banner", "-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(["-map", "0:v", "-f", "framemd5", "-"])
        .stdin(Stdio::null())
        .output()?;
    let mut frames = Vec::new();
    for line in String::from_utf8(output.stdout)?.lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let (Some(pts), Some(sum)) = (fields.get(2), fields.get(5)) else {
            return Err(format!("ligne framemd5 illisible : {line}").into());
        };
        frames.push((pts.parse()?, (*sum).to_owned()));
    }
    Ok(frames)
}

/// La durée du son de `file`, en secondes, que ffprobe lit.
fn heard(machine: &Machine, file: &Path) -> Outcome<f64> {
    let output = Command::new(machine.binaries().ffprobe())
        .args(["-v", "error", "-select_streams", "a:0"])
        .args(["-show_entries", "stream=duration", "-of", "csv=p=0"])
        .arg(file)
        .stdin(Stdio::null())
        .output()?;
    Ok(String::from_utf8(output.stdout)?.trim().parse()?)
}

/// LE CRITÈRE : la couleur d'un clip de trois secondes changée, la
/// lecture ne rend que ses deux morceaux — les autres
/// morceaux sont les mêmes fichiers, pas réécrits, et le son n'est pas
/// rendu à nouveau. Relire sans retouche ne rend rien.
///
/// Mutation qu'elle tue : l'empreinte d'un morceau tirée de toute la
/// timeline (`tools/preview/play/print/piece.rs`).
#[test]
fn a_color_change_renders_only_the_pieces_of_its_clip() -> TestResult {
    let Some(_machine) = machine("preview_play_pieces_color")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-morceaux")?;
    let (mut agent, clips) = laid_end_to_end(&dir, 4)?;
    let before = played(&mut agent)?;
    let first = pieces(&dir)?;
    // Deux morceaux par clip : [3k, 3k + 2) et [3k + 2, 3k + 3).
    assert_eq!(first.len(), 8);
    let rendered = renders(&mut agent)?;
    assert_eq!(rendered, 8 + 1, "les morceaux et le son");
    greyed(&mut agent, clips.get(2).ok_or("clip absent")?)?;
    let after = played(&mut agent)?;
    assert_ne!(after["pieces"], before["pieces"]);
    assert_eq!(after["sound"], before["sound"]);
    let second = pieces(&dir)?;
    let kept = second.iter().filter(|piece| first.contains(piece)).count();
    assert_eq!((second.len(), kept), (10, 8), "deux morceaux neufs");
    assert_eq!(renders(&mut agent)?, rendered + 2, "deux morceaux");
    let again = agent.done("preview", &json!({ "op": "play" }))?;
    assert_eq!(again, after);
    assert_eq!(renders(&mut agent)?, rendered + 2, "rien de plus");
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// LE CRITÈRE de la jointure : les morceaux lus bout à bout, comme la
/// fenêtre les lit, portent chaque trame une fois — chacun autant de
/// trames que son intervalle en compte, à la suite, 300 pour douze
/// secondes à 25 i/s, et deux trames voisines de la mire, d'un morceau à
/// l'autre compris, ne se ressemblent jamais —, et le son dure ce que
/// dure l'image.
///
/// Mutation qu'elle tue : un morceau qui finit une trame après le début
/// du suivant (`tools/preview/play/cuts.rs`), ou une borne de morceau
/// mal dite dans la réponse (`tools/preview/play/answer.rs`).
#[test]
fn the_pieces_read_end_to_end_hold_every_frame_once_under_one_sound() -> TestResult {
    let Some(machine) = machine("preview_play_pieces_joints")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-jointures")?;
    let (mut agent, _) = laid_end_to_end(&dir, 4)?;
    let answer = played(&mut agent)?;
    let pieces = answer["pieces"].as_array().ok_or("réponse sans morceaux")?;
    let mut all = Vec::new();
    for (piece, file) in pieces.iter().zip(piece_files(&answer)?) {
        let start: svarog_timeline::Timecode = serde_json::from_value(piece["start"].clone())?;
        let end: svarog_timeline::Timecode = serde_json::from_value(piece["end"].clone())?;
        let rate = svarog_timeline::FrameRate::new(25, 1)?;
        let expected = end.frames_at(rate)? - start.frames_at(rate)?;
        let frames = frames(&machine, &file)?;
        let instants: Vec<i64> = frames.iter().map(|(at, _)| *at).collect();
        let count = i64::try_from(frames.len())?;
        assert_eq!(count, expected, "{}", file.display());
        assert_eq!(
            instants,
            (0..expected).collect::<Vec<_>>(),
            "{}",
            file.display()
        );
        all.extend(frames.into_iter().map(|(_, sum)| sum));
    }
    assert_eq!(all.len(), 300);
    for (index, pair) in all.windows(2).enumerate() {
        assert_ne!(pair[0], pair[1], "la trame {index} est répétée");
    }
    let sound = heard(&machine, &sound(&answer)?)?;
    assert!(
        (sound - 12.0).abs() <= 0.04,
        "son de {sound} s pour 12 s d'image"
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// LE CRITÈRE de l'ordre : une lecture demandée à six secondes rend le
/// morceau qui les montre, puis le son, puis les morceaux qui suivent,
/// puis ceux d'avant.
///
/// Mutation qu'elle tue : les morceaux lancés dans l'ordre du montage
/// (`tools/preview/play.rs`).
#[test]
fn the_piece_under_the_playhead_renders_first_then_the_sound_then_what_follows() -> TestResult {
    let Some(_machine) = machine("preview_play_pieces_order")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-ordre")?;
    let (mut agent, _) = laid_end_to_end(&dir, 4)?;
    // Les morceaux : [0, 2), [2, 3), [3, 5), [5, 6), [6, 8), [8, 9),
    // [9, 11), [11, 12) ; six secondes tombent dans le cinquième.
    let mut answer = agent.done("preview", &json!({ "op": "play", "from": "6/1" }))?;
    while answer["status"] != "ready" {
        std::thread::sleep(Duration::from_millis(50));
        answer = agent.done("preview", &json!({ "op": "play", "from": "6/1" }))?;
    }
    let files = piece_files(&answer)?;
    let mut expected = vec![stem(&files[4])?, stem(&sound(&answer)?)?];
    for index in [5, 6, 7, 0, 1, 2, 3] {
        expected.push(stem(&files[index])?);
    }
    assert_eq!(rendered_order(&mut agent)?, expected);
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une lecture redemandée ailleurs pendant que la première se rend passe
/// devant elle : ce qui attendait encore son tour quitte la file, et le
/// morceau de la nouvelle tête de lecture se rend juste après ce qui
/// tournait déjà.
///
/// Mutation qu'elle tue : les rendus en attente laissés dans leur ordre
/// (`tools/preview/play/order.rs`).
#[test]
fn a_play_asked_elsewhere_moves_its_piece_to_the_front() -> TestResult {
    let Some(_machine) = machine("preview_play_pieces_reorder")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-reordre")?;
    let (mut agent, _) = laid_end_to_end(&dir, 4)?;
    agent.done("preview", &json!({ "op": "play", "from": "0/1" }))?;
    let answer = playable(&mut agent, "9/1")?;
    let head = stem(&piece_files(&answer)?[6])?;
    let order = rendered_order(&mut agent)?;
    let place = order.iter().position(|name| *name == head);
    // Le premier morceau tournait déjà, et le son a pu être pris par la
    // file entre les deux appels.
    assert!(place.is_some_and(|place| place <= 2), "{order:?}");
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// LA MESURE du ticket, non assertée : sur un montage de soixante
/// secondes, le moteur lancé comme la fenêtre le lance (l'image du
/// moniteur), le temps jusqu'à ce que la fenêtre puisse lire (le son et le
/// morceau sous la tête de lecture finis) à la première lecture, puis
/// après le changement de couleur d'un clip de trois secondes, la tête de
/// lecture sur ce clip ; puis le temps d'un appel sans retouche. Écrite
/// sur stderr ; la PR la rapporte, avant et après.
#[test]
fn the_play_after_a_color_change_is_timed() -> TestResult {
    let Some(_machine) = machine("preview_play_color_timed")? else {
        return Ok(());
    };
    let dir = test_dir("lecture-couleur")?;
    let (mut agent, clips) = laid_end_to_end(&dir, 20)?;
    // La fenêtre demande l'image du moniteur avant toute lecture : le
    // moteur, et la sonde du poste qu'il coûte, sont déjà là quand
    // Espace est pressé.
    let started = Instant::now();
    agent.done("preview", &json!({ "op": "frame", "at": "0/1" }))?;
    let engine = started.elapsed();
    let started = Instant::now();
    playable(&mut agent, "0/1")?;
    let first = started.elapsed();
    played_within(&mut agent, PATIENCE)?;
    let whole = started.elapsed();
    greyed(&mut agent, clips.get(10).ok_or("clip absent")?)?;
    let started = Instant::now();
    playable(&mut agent, "30/1")?;
    let second = started.elapsed();
    played(&mut agent)?;
    let started = Instant::now();
    agent.done("preview", &json!({ "op": "play", "from": "30/1" }))?;
    let third = started.elapsed();
    eprintln!(
        "SV-454 : moteur et première image {engine:?}, première lecture lisible {first:?} \
         (tout rendu {whole:?}), après une couleur {second:?}, un appel sans retouche {third:?}"
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
