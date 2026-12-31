//! Le banc des épreuves de `seen` : deux sessions sur un projet où des
//! clips sont posés d'un média importé, et ce qu'elles lisent et écrivent.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::server::SvarogServer;
use crate::testing::{self, Session, TestResult, Workspace};

use super::super::super::EDIT;

/// Le média des clips : dix secondes de son, qui se sondent vite.
const FIXTURE: &str = "sine-440-10s.wav";

/// Le média de `just fixtures`, ou `None` s'il manque et que l'épreuve
/// peut ne pas être jouée ; sous `SVAROG_REQUIRE_FFMPEG`, son absence est
/// une erreur.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub(super) fn fixture() -> Result<Option<PathBuf>, Box<dyn StdError>> {
    let media = testing::fixtures_dir().join(FIXTURE);
    if media.is_file() {
        return Ok(Some(media));
    }
    let said = format!("{} absent, lancer `just fixtures`", media.display());
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(said.into());
    }
    eprintln!("{said} ; non joué");
    Ok(None)
}

/// Un clip à poser : l'instant sur la piste, puis le début et la durée de
/// sa source, en secondes entières.
type Piece = (i64, i64, i64);

/// Deux sessions sur un même projet, une piste son, et les clips posés.
pub(super) struct Bench {
    pub(super) server: SvarogServer,
    pub(super) a: Session,
    pub(super) b: Session,
    pub(super) track: Value,
    pub(super) clips: Vec<Value>,
}

impl Bench {
    /// Le projet que `a` crée dans `workspace`, le média importé, une
    /// piste son, et `pieces` posés dans l'ordre.
    pub(super) async fn new(
        workspace: &Workspace,
        media: &Path,
        pieces: &[Piece],
    ) -> Result<Self, Box<dyn StdError>> {
        let server = testing::server(workspace.path())?;
        let (mut a, b) = (
            Session::serve(server.clone()),
            Session::serve(server.clone()),
        );
        let project = json!({
            "path": workspace.path().join("perime.svarog").to_string_lossy(),
            "name": "Périmé", "frame_rate": "25/1",
            "resolution": { "width": 1920, "height": 1080 },
        });
        done(&mut a, "project_new", project).await?;
        let imported = json!({ "path": media.to_string_lossy() });
        let media_id = done(&mut a, "media_import", imported).await?["media_id"].clone();
        let track = json!({ "op": "add_track", "kind": "audio", "name": "A1" });
        let track = done(&mut a, EDIT, track).await?["created_track_ids"][0].clone();
        let mut clips = Vec::new();
        for (at, start, duration) in pieces {
            let source = json!({
                "media_id": media_id, "start": format!("{start}/1"),
                "duration": format!("{duration}/1"),
            });
            let insert = json!({
                "op": "insert", "track_id": track, "at": format!("{at}/1"), "source": source,
            });
            clips.push(done(&mut a, EDIT, insert).await?["created_clip_ids"][0].clone());
        }
        Ok(Self {
            server,
            a,
            b,
            track,
            clips,
        })
    }

    /// Ferme les deux sessions.
    pub(super) async fn end(self) -> TestResult {
        self.a.end().await?;
        self.b.end().await
    }
}

/// La réponse de `tool`, refusée ou non rendue étant une erreur.
pub(super) async fn done(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] == json!(true) {
        return Err(format!("{tool} refusé : {result}").into());
    }
    structured(&result)
}

/// Le refus de `tool`, une réponse acceptée étant une erreur.
pub(super) async fn refusal(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] != json!(true) {
        return Err(format!("{tool} accepté : {result}").into());
    }
    structured(&result)
}

fn structured(result: &Value) -> Result<Value, Box<dyn StdError>> {
    result
        .get("structuredContent")
        .cloned()
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// La page entière que `session` lit, et l'entrée du clip `clip` sur elle.
pub(super) async fn read(
    session: &mut Session,
    clip: &Value,
) -> Result<(Value, Value), Box<dyn StdError>> {
    let page = done(session, "timeline_inspect", json!({})).await?;
    let entry = page["clips"]
        .as_array()
        .and_then(|clips| clips.iter().find(|entry| entry["id"] == *clip))
        .cloned()
        .ok_or_else(|| format!("clip {clip} absent : {page}"))?;
    Ok((page, entry))
}

/// `seen` recopié d'une entrée de `timeline_inspect`, champ pour champ.
pub(super) fn seen(entry: &Value) -> Value {
    json!({
        "position": entry["position"],
        "duration": entry["duration"],
        "source": { "start": entry["source"]["start"], "duration": entry["source"]["duration"] },
    })
}
