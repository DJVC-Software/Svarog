//! Un recadrage qui suit le sujet, par le protocole (SV-487) : un carré
//! blanc va et vient sur un fond gris dans une vidéo 16:9 générée par
//! lavfi, posée dans un projet vertical. Le suivi simulé dit exactement
//! où il est ; `set_clip { transform: { follow } }` doit le garder dans la
//! zone, mesuré sur le plan (les images clés relues) puis sur une image
//! rendue, sans jamais montrer de bord noir.
//!
//! **Les mesures ne relisent pas le code** : la place du sujet se calcule
//! ici depuis le modèle du rendu (image ramenée dans le cadre, échelle,
//! décalage), et sur l'image, par ses pixels blancs.

use std::fs;
use std::path::{Path, PathBuf};

use svarog_timeline::{FrameRate, Timecode, Transform};

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted};
use super::*;

mod refused;
mod rendered;

/// La cadence du projet et du suivi.
const FPS: u32 = 25;

/// La taille du carré, en pixels de la source.
const SIDE: f64 = 96.0;

/// La source : 1920 × 1080. Le cadre : 1080 × 1920. L'image ramenée dans
/// le cadre fait 1080 × 607,5.
const FITTED: (f64, f64) = (1080.0, 607.5);

/// Le bord gauche du carré à l'image `frame`, en pixels de la source.
fn left(frame: u32) -> f64 {
    912.0 + 400.0 * (std::f64::consts::PI * f64::from(frame) / f64::from(2 * FPS)).sin()
}

/// Le centre du carré à l'image `frame`, en fractions de la source.
pub(super) fn subject(frame: u32) -> (f64, f64) {
    ((left(frame) + SIDE / 2.0) / 1920.0, 0.5)
}

/// La vidéo de deux secondes : le carré blanc à `left`, centré en hauteur.
fn video(machine: &Machine, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let out = dir.join("sujet.mp4");
    let status = std::process::Command::new(machine.ffmpeg())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi"])
        .args(["-i", "color=c=0x808080:s=1920x1080:r=25:d=2", "-f", "lavfi"])
        .args(["-i", "color=c=white:s=96x96:r=25:d=2", "-filter_complex"])
        .arg("[0][1]overlay=x='912+400*sin(PI*t/2)':y=492:eval=frame,format=yuv420p")
        .args(["-c:v", "libx264"])
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("génération de la vidéo : {status}").into());
    }
    Ok(out)
}

/// Le suivi de la vidéo, image par image, écrit sous `dir`.
pub(super) fn track_file(dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let frames: Vec<Value> = (0..2 * FPS)
        .map(|frame| {
            json!({ "f": frame, "boxes": [{ "id": "carre",
                "x": left(frame) / 19.2, "y": 492.0 / 10.8,
                "w": SIDE / 19.2, "h": SIDE / 10.8 }] })
        })
        .collect();
    let path = dir.join("suivi.json");
    fs::write(&path, json!({ "fps": FPS, "frames": frames }).to_string())?;
    Ok(path)
}

/// Un projet vertical, la vidéo posée deux secondes : la session et
/// l'identifiant du clip.
pub(super) async fn framed(
    machine: &Machine,
    workspace: &Workspace,
) -> Result<(Session, Value), Box<dyn StdError>> {
    let source = video(machine, workspace.path())?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    mounted(
        &mut session,
        workspace,
        vec![laid("Vidéo", "0", &source, "2")],
    )
    .await?;
    let page = session.call("timeline_inspect", json!({})).await?;
    let clip = page["structuredContent"]["clips"][0]["id"].clone();
    Ok((session, clip))
}

/// `set_clip { transform: { follow } }` sur `clip` : la réponse.
pub(super) async fn follow(
    session: &mut Session,
    clip: &Value,
    follow: Value,
) -> Result<Value, Box<dyn StdError>> {
    let asked = json!({ "op": "set_clip", "clip_id": clip, "transform": { "follow": follow } });
    session.call("timeline_edit", asked).await
}

/// La transformation du clip, relue par `timeline_inspect`.
pub(super) async fn transform(session: &mut Session) -> Result<Transform, Box<dyn StdError>> {
    let page = session.call("timeline_inspect", json!({})).await?;
    let mut written = page["structuredContent"]["clips"][0]["transform"].clone();
    // `at_display` double chaque instant pour l'agent ; le domaine ne le lit pas.
    if let Value::Object(members) = &mut written {
        for member in members.values_mut() {
            let keys = member.get_mut("keys").and_then(Value::as_array_mut);
            for key in keys.into_iter().flatten() {
                key.as_object_mut().map(|key| key.remove("at_display"));
            }
        }
    }
    Ok(serde_json::from_value(written)?)
}

/// Où tombe le centre du sujet de l'image `frame` sous `transform`, en
/// fractions du cadre ; et vrai si aucun bord noir ne se voit.
pub(super) fn landing(
    transform: &Transform,
    frame: u32,
) -> Result<((f64, f64), bool), Box<dyn StdError>> {
    let rate = FrameRate::new(FPS, 1)?;
    let pose = transform.at(Timecode::from_frames(i64::from(frame), rate)?)?;
    let scale = f64::from(pose.scale.value()) / 100.0;
    let (x, y) = (f64::from(pose.x.value()), f64::from(pose.y.value()));
    let (u, v) = subject(frame);
    let shown = (FITTED.0 * scale, FITTED.1 * scale);
    let landed = (
        (540.0 + x + (u - 0.5) * shown.0) / 1080.0,
        (960.0 + y + (v - 0.5) * shown.1) / 1920.0,
    );
    let covered = shown.0 >= 1080.0 + 2.0 * x.abs() && shown.1 >= 1920.0 + 2.0 * y.abs();
    Ok((landed, covered))
}

/// Vrai si `at` est dans `[low, high]` à 2 % près.
pub(super) fn within(at: f64, (low, high): (f64, f64)) -> bool {
    at >= low - 0.02 && at <= high + 0.02
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_subject_center_stays_in_the_default_zone_on_every_frame_of_the_plan() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let path = track_file(workspace.path())?;
    let answer = follow(&mut session, &clip, json!({ "track_file": path })).await?;
    assert_ne!(answer["isError"], json!(true), "{answer}");
    let followed = &answer["structuredContent"]["followed"][0];
    assert_eq!(followed["outside_zone"], json!([]), "{answer}");
    let transform = transform(&mut session).await?;
    session.end().await?;
    assert!(transform.x.keys().len() > 1, "le cadre suit le sujet");
    for frame in 0..2 * FPS {
        let ((x, y), covered) = landing(&transform, frame)?;
        assert!(
            within(x, (0.45, 0.55)) && within(y, (0.45, 0.55)),
            "image {frame} : {x}, {y}"
        );
        assert!(covered, "image {frame} : un bord noir se voit");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_zone_off_the_center_holds_the_subject_there() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let path = track_file(workspace.path())?;
    let zone = json!({ "x": 25, "y": 40, "w": 10, "h": 20 });
    let asked = json!({ "track_file": path, "id": "carre", "zone": zone, "smoothing": "0.5" });
    let answer = follow(&mut session, &clip, asked).await?;
    assert_ne!(answer["isError"], json!(true), "{answer}");
    let transform = transform(&mut session).await?;
    session.end().await?;
    for frame in 0..2 * FPS {
        let ((x, y), covered) = landing(&transform, frame)?;
        assert!(
            within(x, (0.25, 0.35)) && within(y, (0.4, 0.6)),
            "image {frame} : {x}, {y}"
        );
        assert!(covered, "image {frame}");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_undo_takes_the_whole_framing_back() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let path = track_file(workspace.path())?;
    follow(&mut session, &clip, json!({ "track_file": path })).await?;
    let undone = session.call("timeline_undo", json!({})).await?;
    assert_ne!(undone["isError"], json!(true), "{undone}");
    let page = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert!(
        page["structuredContent"]["clips"][0]
            .get("transform")
            .is_none(),
        "{page}"
    );
    Ok(())
}
