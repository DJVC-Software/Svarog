//! Un projet par processus, partagé par toutes les sessions (SV-275).
//!
//! Les deux critères du ticket, par deux sessions HTTP distinctes du même
//! binaire. Le premier est la seule assertion qui départage les deux
//! lignes de fabrique : une fabrique qui reconstruirait le service
//! donnerait à la seconde session un serveur sans projet ouvert, et son
//! `timeline_inspect` serait refusé par `no_project`.
//!
//! Et le rang d'historique que `timeline_inspect` porte au résumé
//! (SV-269) : celui du projet du processus, qu'une session qui n'a rien
//! écrit lit comme celle qui a écrit.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;

use serde_json::{Value, json};

use crate::served::{Served, site};
use crate::session::Session;
use crate::{Outcome, TestResult};

/// Le média du premier critère, l'un de ceux de `just fixtures` : une
/// piste audio suffit à porter un clip, et se sonde vite.
const FIXTURE: &str = "sine-440-10s.wav";

/// Le média de `just fixtures`, recopié sous `root` ; `None` s'il manque et
/// que l'épreuve peut ne pas être jouée.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
pub fn fixture(root: &Path) -> Outcome<Option<PathBuf>> {
    let source = std::env::var_os("FIXTURES_DIR")
        .map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
            PathBuf::from,
        )
        .join(FIXTURE);
    if !source.is_file() {
        let said = format!("{} absent, lancer `just fixtures`", source.display());
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(said.into());
        }
        eprintln!("{said} ; non joué");
        return Ok(None);
    }
    let copy = root.join(FIXTURE);
    fs::copy(&source, &copy)?;
    Ok(Some(copy))
}

/// Un projet neuf, `partage.svarog` sous `root`, ouvert par `session`.
pub fn project_new(session: &mut Session, root: &Path) -> Outcome<Value> {
    session.done(
        "project_new",
        &json!({
            "path": root.join("partage.svarog").to_string_lossy(),
            "name": "Partage",
            "frame_rate": "25/1",
            "resolution": { "width": 1920, "height": 1080 },
        }),
    )
}

/// Le premier identifiant d'une liste d'identifiants créés.
fn created(report: &Value, field: &str) -> Outcome<String> {
    report[field][0]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{field} vide : {report}").into())
}

/// Le critère : la première session ouvre et insère, la seconde voit le
/// clip sans rien ouvrir.
#[test]
fn a_second_session_sees_the_clip_the_first_inserted_without_opening_anything() -> TestResult {
    let root = site("partage")?;
    let Some(media_path) = fixture(&root)? else {
        return Ok(());
    };
    let served = Served::start(&root, &[])?;
    let mut first = served.session()?;
    let mut second = served.session()?;
    assert_ne!(first.id(), second.id(), "deux sessions distinctes");

    project_new(&mut first, &root)?;
    let media = first.done(
        "media_import",
        &json!({ "path": media_path.to_string_lossy() }),
    )?;
    let media_id = media["media_id"].as_str().ok_or("media_id absent")?;
    let track = first.done(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": "audio", "name": "A1" }),
    )?;
    let source = json!({ "media_id": media_id, "start": "0/1", "duration": "2/1" });
    let insert = json!({
        "op": "insert", "track_id": created(&track, "created_track_ids")?,
        "at": "0/1", "source": source,
    });
    let clip = created(&first.done("timeline_edit", &insert)?, "created_clip_ids")?;

    let seen = second.done("timeline_inspect", &json!({}))?;
    let clips = seen["clips"].as_array().ok_or("clips absents")?;
    let found = clips.iter().find(|shown| shown["id"] == json!(clip));
    let found = found.ok_or_else(|| format!("clip {clip} absent : {seen}"))?;
    assert_eq!(found["media_id"], json!(media_id), "{found}");
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

/// Une écriture lancée par une session sur un fil à elle, au signal commun.
///
/// L'erreur revient en texte : celle du client n'est pas `Send`, et ne
/// traverserait pas la jonction du fil.
fn edit_at_the_signal(
    mut session: Session,
    name: &'static str,
    start: Arc<Barrier>,
) -> thread::JoinHandle<Result<u64, String>> {
    thread::spawn(move || {
        start.wait();
        let added = json!({ "op": "add_track", "kind": "audio", "name": name });
        let report = session
            .done("timeline_edit", &added)
            .map_err(|error| error.to_string())?;
        report["history_position"]
            .as_u64()
            .ok_or_else(|| format!("history_position absent : {report}"))
    })
}

/// Les noms des pistes que `session` lit, dans l'ordre.
fn track_names(session: &mut Session) -> Outcome<Vec<String>> {
    let page = session.done("timeline_inspect", &json!({}))?;
    Ok(page["tracks"]
        .as_array()
        .ok_or("pistes absentes")?
        .iter()
        .filter_map(|track| track["name"].as_str().map(str::to_owned))
        .collect())
}

/// Le critère : deux `timeline_edit` en parallèle, de deux sessions. Les
/// deux réussissent, l'historique avance d'exactement deux, et la timeline
/// est celle de l'un des deux ordres sériels — celui que les positions
/// rendues disent.
///
/// Ce que cette épreuve départage, c'est la fabrique : sur un service
/// neuf par session, la seconde n'aurait pas de projet. Elle ne force pas
/// le chevauchement des deux appels dans le serveur — chaque requête y
/// arrive par sa propre connexion, et l'écriture tient en microsecondes
/// sous le verrou —, si bien qu'un entrelacement n'y tomberait qu'au
/// hasard. L'exclusion elle-même est éprouvée là où elle se provoque :
/// huit sessions sur quatre fils, dans
/// `crates/mcp/src/tools/project/tests/sessions.rs`.
#[test]
fn two_parallel_edits_from_two_sessions_land_in_one_serial_order() -> TestResult {
    let root = site("parallele")?;
    let served = Served::start(&root, &[])?;
    let mut first = served.session()?;
    let second = served.session()?;
    project_new(&mut first, &root)?;
    let before = first.done(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": "video", "name": "V1" }),
    )?;
    let before = before["history_position"]
        .as_u64()
        .ok_or("position absente")?;

    let start = Arc::new(Barrier::new(2));
    let by_first = edit_at_the_signal(first, "de-A", Arc::clone(&start));
    let by_second = edit_at_the_signal(second, "de-B", start);
    let at_a = by_first.join().map_err(|_| "fil de A")??;
    let at_b = by_second.join().map_err(|_| "fil de B")??;
    let mut positions = [at_a, at_b];
    positions.sort_unstable();
    assert_eq!(positions, [before + 1, before + 2], "A {at_a}, B {at_b}");

    // Une troisième session lit : ni l'une ni l'autre des deux qui ont
    // écrit.
    let names = track_names(&mut served.session()?)?;
    let serial = if at_a < at_b {
        ["V1", "de-A", "de-B"]
    } else {
        ["V1", "de-B", "de-A"]
    };
    assert_eq!(names, serial, "A à {at_a}, B à {at_b}");
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

/// Les quatre champs du rang d'une page, chacun exigé : un champ absent
/// serait lu `null` par l'index, comme un côté vide.
fn rank(page: &Value) -> Outcome<Value> {
    let mut rank = serde_json::Map::new();
    for field in [
        "history_position",
        "redo_position",
        "next_undo",
        "next_redo",
    ] {
        let value = page
            .get(field)
            .ok_or_else(|| format!("{field} absent du résumé : {page}"))?;
        rank.insert(field.to_owned(), value.clone());
    }
    Ok(Value::Object(rank))
}

/// Le critère de SV-269 en serveur partagé : la première session ajoute
/// deux pistes, retire la seconde, puis défait le retrait ; la seconde, qui
/// n'a rien écrit, lit au résumé le même rang et les mêmes deux noms.
#[test]
fn a_second_session_reads_the_history_rank_the_first_left() -> TestResult {
    let root = site("rang")?;
    let served = Served::start(&root, &[])?;
    let mut first = served.session()?;
    let mut second = served.session()?;
    project_new(&mut first, &root)?;
    let added = |name: &str| json!({ "op": "add_track", "kind": "video", "name": name });
    first.done("timeline_edit", &added("V1"))?;
    let spare = first.done("timeline_edit", &added("V2"))?["created_track_ids"][0].clone();
    let removed = json!({ "op": "remove_track", "track_id": spare });
    first.done("timeline_edit", &removed)?;
    first.done("timeline_undo", &json!({}))?;

    let by_first = rank(&first.done("timeline_inspect", &json!({}))?)?;
    let by_second = rank(&second.done("timeline_inspect", &json!({}))?)?;
    let expected = json!({
        "history_position": 2, "redo_position": 1,
        "next_undo": "add_track", "next_redo": "remove_track",
    });
    assert_eq!(by_second, expected);
    assert_eq!(by_first, by_second);
    drop(served);
    // Un répertoire d'épreuve resté sur le disque ne fausse aucune mesure :
    // `site` le vide avant de le rendre.
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
