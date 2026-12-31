//! Le nom de la prochaine annulation après un `trim`, et du prochain
//! refait après son retour : le critère du ticket, sur un clip posé par
//! `timeline_edit`, donc sur un média importé, donc avec ffmpeg et les
//! fixtures de `just fixtures`.

use std::path::{Path, PathBuf};

use super::*;

/// Le média du clip : une piste audio suffit à porter un clip, et se sonde
/// vite.
const FIXTURE: &str = "sine-440-10s.wav";

/// Le média de `just fixtures`, ou `None` s'il manque et que l'épreuve
/// peut ne pas être jouée ; sous `SVAROG_REQUIRE_FFMPEG`, son absence est
/// une erreur.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn fixture() -> Result<Option<PathBuf>, Box<dyn StdError>> {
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

/// Une piste son et, dessus, deux secondes du média en zéro : rend le
/// clip posé.
async fn placed(session: &mut Session, media: &Path) -> Result<Value, Box<dyn StdError>> {
    let imported = json!({ "path": media.to_string_lossy() });
    let media_id = done(session, "media_import", imported).await?["media_id"].clone();
    let track = json!({ "op": "add_track", "kind": "audio", "name": "A1" });
    let track_id = done(session, "timeline_edit", track).await?["created_track_ids"][0].clone();
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "2/1" });
    let insert = json!({ "op": "insert", "track_id": track_id, "at": "0/1", "source": source });
    Ok(done(session, "timeline_edit", insert).await?["created_clip_ids"][0].clone())
}

/// Après `trim`, la prochaine annulation se nomme `trim` ; après son
/// retour, `trim` est le prochain refait et `insert`, l'écriture d'avant,
/// la prochaine annulation. Chaque nom lu est ensuite celui que le retour
/// et le refait rendent.
///
/// Tue : les deux côtés échangés, un nom figé, le refait nommé de ce qui
/// reste à défaire. Ne tue pas le nom de l'inverse joué : un trim se
/// défait en remettant la pile entière, qui n'a pas de nom. Ce sont
/// `a_page_of_one_carries_the_rank` et
/// `paged::a_history_emptied_by_its_depth_reads_apart_from_an_untouched_one`
/// qui le tiennent, sur l'ajout de piste.
#[tokio::test]
async fn after_a_trim_the_next_undo_is_trim_and_after_its_undo_the_next_redo_is_trim() -> TestResult
{
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = created(&workspace).await?;
    let clip_id = placed(&mut session, &media).await?;
    let trim = json!({
        "op": "trim", "clip_id": clip_id, "edge": "out", "delta": "-1/1", "mode": "plain",
    });
    let trimmed = done(&mut session, "timeline_edit", trim).await?;
    let read = done(&mut session, "timeline_inspect", json!({})).await?;
    let expected = json!({
        "history_position": 3, "redo_position": 0,
        "next_undo": "trim", "next_redo": null,
    });
    assert_eq!(rank(&read)?, expected);
    assert_eq!(read["history_position"], trimmed["history_position"]);
    let undone = done(&mut session, "timeline_undo", json!({})).await?;
    assert_eq!(undone["undone"], json!(["trim"]), "{undone}");
    let read = done(&mut session, "timeline_inspect", json!({})).await?;
    let expected = json!({
        "history_position": 2, "redo_position": 1,
        "next_undo": "insert", "next_redo": "trim",
    });
    assert_eq!(rank(&read)?, expected);
    let redone = done(&mut session, "timeline_redo", json!({})).await?;
    session.end().await?;
    assert_eq!(redone["redone"], json!(["trim"]), "{redone}");
    Ok(())
}
