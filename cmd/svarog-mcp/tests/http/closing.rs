//! `project_close` d'une session pendant qu'une autre travaille (SV-275),
//! sur le binaire et deux sessions HTTP : la fermeture vaut pour tout le
//! processus, la session qui travaillait reçoit `no_project`, et rouvre.

use std::fs;

use serde_json::json;

use crate::TestResult;
use crate::served::{Served, site};
use crate::sharing::project_new;

#[test]
fn a_close_from_one_session_leaves_the_other_with_no_project_until_it_reopens() -> TestResult {
    let root = site("fermeture")?;
    let served = Served::start(&root, &[])?;
    let mut worker = served.session()?;
    let mut closer = served.session()?;
    project_new(&mut worker, &root)?;
    let added = json!({ "op": "add_track", "kind": "video", "name": "V1" });
    worker.done("timeline_edit", &added)?;
    worker.done("project_save", &json!({}))?;

    closer.done("project_close", &json!({}))?;
    let refused = worker.call("timeline_inspect", &json!({}))?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(
        refused["structuredContent"]["code"], "no_project",
        "{refused}"
    );

    let path = root.join("partage.svarog");
    worker.done("project_open", &json!({ "path": path.to_string_lossy() }))?;
    let seen = closer.done("timeline_inspect", &json!({}))?;
    assert_eq!(seen["tracks"][0]["name"], "V1", "{seen}");
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
