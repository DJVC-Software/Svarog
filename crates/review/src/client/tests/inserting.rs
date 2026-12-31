//! L'insertion d'un média porté de la liste sur une piste (SV-350) :
//! `timeline_edit` dans la forme que l'outil lit, sauvegardé puis relu
//! comme tout geste (`client/write.rs`).
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`) : V1 est la
//! piste 4, plan2 le média 1, de 4 s au catalogue. Le bouchon répond à
//! l'écriture sans juger : seule la forme du fil est éprouvée ici.

use serde_json::{Value, json};
use svarog_timeline::{TimeRange, Timecode};

use super::bench::{Bench, TestResult, like_main, outcome};
use super::stub::Reply;
use super::writing::edited;
use crate::domain::{Call, Edit, Op, TrackId};

/// `timeline_edit` et la sauvegarde aboutissent ; chaque lecture rend le
/// projet de test.
fn inserting(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_edit") => edited(1),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// Plan2 inséré sur V1 en 4 s, lu de zéro sur ses 4 s : `op` `insert`, la
/// piste et le média tels que le serveur les a écrits, l'instant et la
/// source en `"num/den"`, sans `ripple_all_tracks` ; puis la sauvegarde,
/// la relecture et la fermeture, dans la même session.
///
/// La mutation qu'elle tue, dans `client/write/request.rs` : la source
/// écrite par sa fin, `end` pour `duration`, que le serveur refuse.
#[test]
fn an_insert_leaves_in_the_form_timeline_edit_reads() -> TestResult {
    let mut bench = Bench::ready(inserting)?;
    let op = Op::Insert {
        track: TrackId("4".to_owned()),
        at: Timecode::new(4, 1)?,
        media: "1".to_owned(),
        source: TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?,
    };
    let edit = Edit {
        op,
        guard: Vec::new(),
    };
    bench.ask(Call::Write(edit))?;
    let source = json!({ "media_id": "1", "start": "0/1", "duration": "4/1" });
    let wire = json!({ "op": "insert", "track_id": "4", "at": "4/1", "source": source });
    assert_eq!(bench.arguments("timeline_edit"), [wire]);
    let session = [
        "project_open",
        "timeline_edit",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}
