//! `split` à une liste d'instants (SV-474) : toutes les coupes en un pas,
//! les morceaux rendus dans l'ordre de la piste, chacun une fois.

use serde_json::json;

use super::{TestResult, clips, created, cut, edit, editing, first_track, page, refusal};

/// Trois instants donnés dans le désordre, sur les deux clips de la
/// coupe (0–2 s, 2–5 s) : cinq morceaux, en un seul pas.
///
/// Tue : les instants joués dans l'ordre donné (4 avant 3 coupe un
/// morceau déjà coupé à tort), un morceau rendu deux fois, un pas par
/// coupe.
#[test]
fn a_list_of_instants_cuts_every_clip_in_one_step_and_names_each_piece() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let before = clips(&editor).len();
    let arguments = json!({ "op": "split", "track_id": track, "at": ["4", "1", "3"] });
    let response = edit(&mut editor, &catalog, arguments)?;
    let pieces = created(&response);
    assert_eq!(pieces.len(), 5, "{response}");
    let mut unique = pieces.clone();
    unique.dedup();
    assert_eq!(unique, pieces, "{response}");
    assert_eq!(clips(&editor).len(), before + 3);
    assert_eq!(response["history_position"], json!(1), "{response}");
    let page = page(&editor)?;
    let starts: Vec<_> = page["clips"]
        .as_array()
        .ok_or("clips absents")?
        .iter()
        .map(|clip| clip["position"].clone())
        .collect();
    assert_eq!(
        starts,
        [
            json!("0/1"),
            json!("1/1"),
            json!("2/1"),
            json!("3/1"),
            json!("4/1")
        ]
    );
    Ok(())
}

/// Un instant sur une coupe refuse toute la liste, sous le code du
/// domaine, et rien n'est coupé.
///
/// Tue : les coupes d'avant le refus gardées.
#[test]
fn a_list_with_one_refused_instant_cuts_nothing() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let before = page(&editor)?;
    let arguments = json!({ "op": "split", "track_id": track, "at": ["1", "2"] });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "at_boundary", "{refused:?}");
    assert_eq!(page(&editor)?, before);
    Ok(())
}

#[test]
fn an_empty_list_of_instants_is_refused_naming_at() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let arguments = json!({ "op": "split", "track_id": track, "at": [] });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "invalid_params", "{refused:?}");
    assert_eq!(refused.details, Some(json!({ "parameter": "at" })));
    Ok(())
}
