//! La lecture d'un fichier de suivi (SV-486) : la forme de Blender, les
//! boîtes élargies au pour cent, et les refus typés.

use std::error::Error as StdError;
use std::fs;

use serde_json::{Value, json};
use svarog_timeline::{Area, Timecode};

use super::*;
use crate::testing::Workspace;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le suivi `written` lu depuis un fichier de `workspace`.
fn read_back(workspace: &Workspace, written: &Value) -> Result<Track, ToolError> {
    let path = workspace.path().join("suivi.json");
    fs::write(&path, written.to_string()).map_err(|_| invalid("écriture", None))?;
    read(&path)
}

/// Le code d'un refus.
fn code(refused: Result<Track, ToolError>) -> Option<String> {
    refused.err().map(|error| error.code.to_owned())
}

#[test]
fn the_blender_form_reads_its_boxes_widened_to_the_whole_percent() -> TestResult {
    let workspace = Workspace::new()?;
    let written = json!({ "fps": 24, "width": 1080, "height": 1920, "frames": [
        { "f": 0, "boxes": [{ "id": "tete", "x": 41.2, "y": 22.5, "w": 18.3, "h": 10.4 }] },
        { "f": 2, "boxes": [] }] });
    let track = read_back(&workspace, &written)?;
    assert_eq!(track.fps, Timecode::new(24, 1)?);
    let widened = Area {
        x: 41,
        y: 22,
        w: 19,
        h: 11,
    };
    assert_eq!(
        track.frames,
        [(0, vec![widened])],
        "une image vide ne montre rien"
    );
    Ok(())
}

#[test]
fn a_file_of_the_wrong_shape_is_refused_as_invalid() -> TestResult {
    let workspace = Workspace::new()?;
    for written in [
        json!({ "frames": [] }),
        json!({ "fps": 0, "frames": [] }),
        json!({ "fps": 24, "frames": [{ "f": 0, "boxes": [] }, { "f": 0, "boxes": [] }] }),
        json!({ "fps": 24, "frames": [], "keys": [] }),
        json!("pas un suivi"),
    ] {
        assert_eq!(
            code(read_back(&workspace, &written)).as_deref(),
            Some("invalid_track_file"),
            "{written}"
        );
    }
    Ok(())
}

#[test]
fn a_box_outside_the_picture_is_refused_as_out_of_bounds() -> TestResult {
    let workspace = Workspace::new()?;
    for (x, w) in [(-1.0, 10.0), (95.0, 10.0)] {
        let written = json!({ "fps": 24, "frames": [
            { "f": 3, "boxes": [{ "id": "tete", "x": x, "y": 10, "w": w, "h": 10 }] }] });
        let refused = read_back(&workspace, &written);
        let Err(error) = refused else {
            return Err("une boîte hors de l'image est admise".into());
        };
        assert_eq!(error.code, "track_out_of_bounds");
        assert_eq!(error.details.ok_or("détails")?["frame"], json!(3));
    }
    Ok(())
}

#[test]
fn a_missing_file_is_refused_as_invalid() -> TestResult {
    let workspace = Workspace::new()?;
    let refused = read(&workspace.path().join("absent.json"));
    assert_eq!(code(refused).as_deref(), Some("invalid_track_file"));
    Ok(())
}
