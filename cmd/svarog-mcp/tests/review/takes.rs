//! Les prises d'une même scène pour le paquet Multicaméra (SV-536) :
//! deux caméras et un micro générés par `ffmpeg -f lavfi`, partis à des
//! instants différents, et le projet où ils sont posés avant d'être
//! synchronisés. `multicam.rs` et `capture_multicam.rs` s'en servent.

use std::error::Error as StdError;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::json;

use super::author::Author;
use super::{Site, TestResult};

/// Les prises, et l'instant de la scène où chacune commence.
const TAKES: [(&str, &str, f64); 3] = [
    ("camA.mp4", "testsrc=size=320x180:rate=24", 0.0),
    ("camB.mp4", "testsrc2=size=320x180:rate=24", 1.3),
    ("micro.wav", "", 0.6),
];

/// Vrai si numpy est là, en plus du SDK que `example` cherche.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(super) fn numpy(test: &str) -> bool {
    let probe = Command::new("python3")
        .args(["-c", "import numpy"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let found = probe.is_ok_and(|status| status.success());
    if !found {
        eprintln!("{test} : numpy absent (`pip install --user numpy`) ; non joué");
    }
    found
}

/// Les épreuves du paquet seul, comme son README les donne.
pub(super) fn unittest(examples: &Path) -> TestResult {
    let tested = Command::new("python3")
        .args(["-B", "-m", "unittest"])
        .current_dir(examples.join("multicam"))
        .stdin(Stdio::null())
        .output()?;
    let said = String::from_utf8_lossy(&tested.stderr);
    assert!(tested.status.success(), "{said}");
    Ok(())
}

/// La scène, 10 s de bruit rose, puis chaque prise qui en part à son
/// instant, sous la racine de `site`.
pub(super) fn filmed(site: &Site) -> TestResult {
    let scene = site.dir.join("scene.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "anoisesrc=d=10:c=pink:seed=5:a=0.5",
        path(&scene)?,
    ])?;
    for (name, picture, start) in TAKES {
        let out = site.root.join(name);
        let start = format!("{start}");
        let mut args = Vec::new();
        if !picture.is_empty() {
            args.extend(["-f", "lavfi", "-i", picture]);
        }
        args.extend(["-ss", &start, "-i", path(&scene)?, "-t", "7"]);
        if !picture.is_empty() {
            args.extend([
                "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-pix_fmt", "yuv420p",
            ]);
        }
        args.push(path(&out)?);
        ffmpeg(&args)?;
    }
    Ok(())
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

/// Le projet de `site` : les deux caméras bout à bout sur V1, le micro
/// sur A1, comme on les pose avant de les synchroniser ; leurs clips.
pub(super) fn laid(site: &Site) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut author = Author::start(site, "multicam.log")?;
    author.call(
        "project_new",
        &json!({
            "path": path(&site.project())?, "name": "Multicam", "frame_rate": "24/1",
            "resolution": { "width": 320, "height": 180 },
            "tracks": [{ "kind": "video", "name": "V1" }, { "kind": "audio", "name": "A1" }],
        }),
    )?;
    let mut clips = Vec::new();
    for ((name, _, _), (track, at)) in TAKES.iter().zip([("V1", "0"), ("V1", "8"), ("A1", "0")]) {
        let source = json!({ "path": path(&site.root.join(name))? });
        let op = json!({ "op": "overwrite", "track": track, "at": at, "source": source });
        let answer = author.call("timeline_edit", &op)?;
        clips.push(
            answer["created_clip_ids"][0]
                .as_str()
                .ok_or("aucun clip")?
                .to_owned(),
        );
    }
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    Ok(clips)
}
