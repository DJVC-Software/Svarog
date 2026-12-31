//! La couverture de `render_start` (SV-488), par le protocole.
//!
//! **Les refus** se jouent sur une file scriptée : ils tombent avant que
//! la file ou l'aperçu ne soient demandés, et la file reste vide.
//!
//! **Les pixels** se jouent sur le ffmpeg du poste, contre un oracle qui
//! ne passe pas par le titre : l'image que `preview {output}` écrit au
//! même instant, sans perte, de la même timeline. Le média est une mire
//! verticale de lavfi en `ffv1`, sans perte elle aussi : ce qui diffère
//! entre les deux images est le titre, et lui seul. La zone sûre de
//! `TikTok` est recopiée de ses gabarits : le haut à 10 %, le bas à 20 %,
//! le bord droit à 15 % — x de 918 à 1080, y de 0 à 192 et de 1536 à 1920.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use crate::testing::{self, Machine, Session, TestResult, Workspace};

use super::{CANCEL, Outcome, START, STATUS, Script, bench, finished, refusal, scripted, success};

/// Le cadre vertical, en pixels.
const WIDTH: usize = 1_080;
const HEIGHT: usize = 1_920;

/// `render_start` vers `rendu.mp4` sous `preset`, avec `cover`.
fn covered(workspace: &Workspace, preset: &str, cover: &Value) -> Value {
    let output = workspace.path().join("rendu.mp4");
    json!({ "output": output.to_string_lossy(), "preset": preset, "cover": cover })
}

/// Un modèle inconnu est refusé sous son code, avec la liste des modèles,
/// et rien n'entre dans la file.
#[tokio::test]
async fn an_unknown_title_preset_is_refused_with_the_known_ones() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let renderer = scripted(&script, Vec::new(), Outcome::Done(finished()?));
    let mut session = bench(&workspace, renderer).await?;
    let cover = json!({ "at": "0/1", "title": "Titre", "preset": "fluo" });
    let refused = session
        .call(START, covered(&workspace, "youtube_1080p", &cover))
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("unknown_title_preset"), "{refused}");
    assert_eq!(refused["details"]["preset"], json!("fluo"), "{refused}");
    let presets = refused["details"]["presets"].as_array().ok_or("presets")?;
    assert_eq!(presets.len(), 8, "{refused}");
    assert!(presets.contains(&json!("badge")), "{refused}");
    let listed = session.call(STATUS, json!({})).await?;
    assert_eq!(success(&listed)?["renders"], json!([]), "{listed}");
    session.end().await?;
    Ok(())
}

/// Un instant hors de la timeline — ici vide — est refusé comme l'aperçu
/// le refuse, et rien n'entre dans la file ; un instant illisible l'est
/// sous le nom du paramètre.
#[tokio::test]
async fn an_instant_outside_the_timeline_is_refused_before_the_queue() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let renderer = scripted(&script, Vec::new(), Outcome::Done(finished()?));
    let mut session = bench(&workspace, renderer).await?;
    let cover = json!({ "at": "5/1" });
    let refused = session
        .call(START, covered(&workspace, "youtube_1080p", &cover))
        .await?;
    let code = &refusal(&refused)?["code"];
    assert_eq!(code, &json!("range_outside_timeline"), "{refused}");
    let cover = json!({ "at": "demain" });
    let refused = session
        .call(START, covered(&workspace, "youtube_1080p", &cover))
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("invalid_time"), "{refused}");
    assert_eq!(refused["details"]["parameter"], json!("cover.at"));
    let listed = session.call(STATUS, json!({})).await?;
    assert_eq!(success(&listed)?["renders"], json!([]), "{listed}");
    session.end().await?;
    Ok(())
}

/// Une mire verticale de deux secondes, sans perte, sous `dir`.
fn pattern(ffmpeg: &Path, dir: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let out = dir.join("mire.mkv");
    let status = std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
        .args(["-i", "testsrc2=size=1080x1920:rate=25:duration=2"])
        .args(["-c:v", "ffv1"])
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("génération de la mire : {status}").into());
    }
    Ok(out)
}

/// Une session sur le poste, un projet vertical où la mire est posée.
async fn mounted(
    machine: &Machine,
    workspace: &Workspace,
) -> Result<Session, Box<dyn std::error::Error>> {
    let media = pattern(machine.ffmpeg(), workspace.path())?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    let project = json!({
        "path": workspace.path().join("couverture.svarog").to_string_lossy(),
        "name": "Couverture", "frame_rate": "25/1",
        "resolution": { "width": WIDTH, "height": HEIGHT },
        "tracks": [{ "kind": "video", "name": "Vidéo" }],
    });
    let created = session.call("project_new", project).await?;
    success(&created)?;
    let laid = json!({ "op": "overwrite", "track": "Vidéo", "at": "0",
        "source": { "path": media.to_string_lossy(), "duration": "2" } });
    let laid = session.call("timeline_edit", laid).await?;
    success(&laid)?;
    Ok(session)
}

/// Des pixels RGBA et leurs dimensions.
type Pixels = (Vec<u8>, (u32, u32));

/// Les pixels RGBA du PNG `path`, et ses dimensions.
fn pixels(path: &Path) -> Result<Pixels, Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;
    let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info()?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("PNG sans taille")?];
    let info = reader.next_frame(&mut data)?;
    data.truncate(info.buffer_size());
    Ok((data, (info.width, info.height)))
}

/// La couverture que `render_start` écrit sous `cover`, le rendu arrêté ;
/// ce que la réponse en dit.
async fn written(
    session: &mut Session,
    workspace: &Workspace,
    cover: Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let started = session
        .call(START, covered(workspace, "tiktok", &cover))
        .await?;
    let started = success(&started)?.clone();
    let id = started["render_id"].as_str().ok_or("render_id")?;
    session.call(CANCEL, json!({ "render_id": id })).await?;
    Ok(started["cover"].clone())
}

/// L'image nue à 1 s, que l'aperçu écrit.
async fn bare(
    session: &mut Session,
    workspace: &Workspace,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = workspace.path().join("nue.png");
    let ask = json!({ "op": "frame", "at": "1/1", "output": path.to_string_lossy() });
    let saved = session.call("preview", ask).await?;
    success(&saved)?;
    Ok(pixels(&path)?.0)
}

/// Les lignes et colonnes où `cover` diffère de `bare` : le titre.
fn changed(cover: &[u8], bare: &[u8]) -> Vec<(usize, usize)> {
    cover
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bare.as_chunks::<4>().0)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(rank, _)| (rank % WIDTH, rank / WIDTH))
        .collect()
}

/// LE CRITÈRE : la couverture est un PNG 1080 × 1920, la trame de 1 s
/// hors du titre, le titre posé dans le quart haut de la zone sûre de
/// `TikTok` et jamais sous son interface ; sans titre, l'image seule.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_cover_is_the_frame_with_its_title_inside_the_safe_area() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = mounted(&machine, &workspace).await?;
    let ask = json!({ "at": "1/1", "title": "Trois astuces de montage", "preset": "badge" });
    let said = written(&mut session, &workspace, ask).await?;
    let path = workspace.path().join("rendu.cover.png");
    assert_eq!(said["output"], json!(path.to_string_lossy()), "{said}");
    assert_eq!(
        (&said["width"], &said["height"]),
        (&json!(WIDTH), &json!(HEIGHT))
    );
    let (cover, size) = pixels(&path)?;
    assert_eq!(size, (1_080, 1_920));
    let bare = bare(&mut session, &workspace).await?;
    let title = changed(&cover, &bare);
    assert!(
        title.len() > 10_000,
        "titre absent : {} pixels",
        title.len()
    );
    for &(x, y) in &title {
        assert!(
            x < 918 && (192..1_536).contains(&y),
            "sous l'interface : ({x}, {y})"
        );
    }
    let lowest = title.iter().map(|&(_, y)| y).max().unwrap_or(0);
    assert!(lowest < 960, "le titre descend à {lowest}");
    let ask = json!({ "at": "1/1" });
    written(&mut session, &workspace, ask).await?;
    let (alone, _) = pixels(&path)?;
    session.end().await?;
    assert!(
        alone == bare,
        "sans titre, la couverture n'est pas la trame"
    );
    Ok(())
}
