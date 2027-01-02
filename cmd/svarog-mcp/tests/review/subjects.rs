//! Le plan d'un sujet qui bouge pour le paquet Suivi de mouvement
//! (SV-545) : une mire de 64 × 64 qui traverse un fond uni, générée par
//! `ffmpeg -f lavfi`, posée dans un projet vertical 9:16 avec un badge
//! à accrocher et un titre posé sur le chemin du sujet.
//! `subject_package.rs` et `capture_subject_package.rs` s'en servent.

use std::error::Error as StdError;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::json;

use super::author::Author;
use super::{Site, TestResult};

/// La largeur et la hauteur de la source, en pixels.
pub(super) const SOURCE: (f64, f64) = (640.0, 360.0);

/// Le cadre du projet, vertical.
pub(super) const FRAME: (u32, u32) = (360, 640);

/// Le cadre de départ de la mire, « x, y, l, h » en pour cent de la
/// source, tel que l'utilisateur le tape.
pub(super) const START: &str = "9.375, 22.2, 10, 17.8";

/// Le centre de la mire à l'instant `t` de la source, en fraction de
/// l'image : elle va de gauche à droite et ondule.
pub(super) fn square_at(t: f64) -> (f64, f64) {
    (
        (60.0 + 120.0 * t + 32.0) / SOURCE.0,
        (80.0 + 40.0 * (2.0 * t).sin() + 32.0) / SOURCE.1,
    )
}

/// Vrai si `cv2` est là, en plus du SDK que `example` cherche ; sans
/// lui, faux, ou l'échec qu'exige `SVAROG_REQUIRE_OPENCV`.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(super) fn opencv(test: &str) -> Result<bool, Box<dyn StdError>> {
    let found = Command::new("python3")
        .args(["-c", "import cv2"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if found {
        return Ok(true);
    }
    if std::env::var_os("SVAROG_REQUIRE_OPENCV").is_some() {
        return Err(format!("{test} : OpenCV absent, et SVAROG_REQUIRE_OPENCV est posée").into());
    }
    eprintln!("{test} : OpenCV absent (`pip install --user opencv-python-headless`) ; non joué");
    Ok(false)
}

/// Les épreuves du paquet seul, comme son README les donne.
pub(super) fn unittest(examples: &Path) -> TestResult {
    let tested = Command::new("python3")
        .args(["-B", "-m", "unittest"])
        .current_dir(examples.join("suivi"))
        .stdin(Stdio::null())
        .output()?;
    let said = String::from_utf8_lossy(&tested.stderr);
    assert!(tested.status.success(), "{said}");
    Ok(())
}

/// La mire qui se déplace (`carre.mp4`, 4 s à 24 i/s) et le badge rouge
/// (`badge.mp4`), sous la racine de `site`.
pub(super) fn filmed(site: &Site) -> TestResult {
    let square = site.root.join("carre.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0x404850:s=640x360:r=24:d=4",
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=64x64:r=24:d=4",
        "-filter_complex",
        "[0][1]overlay=x='60+120*t':y='80+40*sin(2*t)':shortest=1,format=yuv420p",
        "-c:v",
        "libx264",
        path(&square)?,
    ])?;
    let badge = site.root.join("badge.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0xe04030:s=48x48:r=24:d=4,format=yuv420p",
        "-c:v",
        "libx264",
        path(&badge)?,
    ])
}

fn path(path: &Path) -> Result<&str, Box<dyn StdError>> {
    Ok(path.to_str().ok_or("chemin hors UTF-8")?)
}

fn ffmpeg(args: &[&str]) -> TestResult {
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("ffmpeg {args:?} en échec").into())
    }
}

/// Le projet vertical de `site` : la mire sur V1, le badge réduit sur V2, un
/// titre au milieu de l'image sur « Titres » ; les clips de la mire et du
/// badge.
pub(super) fn laid(site: &Site) -> Result<(String, String), Box<dyn StdError>> {
    let mut author = Author::start(site, "suivi.log")?;
    author.call(
        "project_new",
        &json!({
            "path": path(&site.project())?, "name": "Suivi", "frame_rate": "24/1",
            "resolution": { "width": FRAME.0, "height": FRAME.1 },
            "tracks": [{ "kind": "video", "name": "V1" }, { "kind": "video", "name": "V2" },
                       { "kind": "text", "name": "Titres" }],
        }),
    )?;
    let mut clips = Vec::new();
    for (name, track) in [("carre.mp4", "V1"), ("badge.mp4", "V2")] {
        let source = json!({ "path": path(&site.root.join(name))? });
        let op = json!({ "op": "overwrite", "track": track, "at": "0", "source": source });
        let answer = author.call("timeline_edit", &op)?;
        let id = answer["created_clip_ids"][0].as_str().ok_or("aucun clip")?;
        clips.push(id.to_owned());
    }
    // Petit, le badge laisse voir la mire ; son échelle ne change pas où
    // tombe son centre.
    let small = json!({ "op": "set_clip", "clip_id": clips[1], "transform": { "scale": 15 } });
    author.call("timeline_edit", &small)?;
    let title = json!({ "op": "create", "track": "Titres", "content": "SUJET",
        "range": { "start": "0/1", "duration": "4/1" }, "position": { "x": "1/2", "y": "1/2" },
        "style": { "font_family": "Liberation Sans", "size_px": 48, "align": "center" } });
    author.call("text_layer_edit", &title)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    let badge = clips.pop().ok_or("badge absent")?;
    Ok((clips.pop().ok_or("mire absente")?, badge))
}
