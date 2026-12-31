//! Ce qui ne tient qu'à la page : un historique que sa profondeur a vidé
//! se lit autrement qu'un historique neuf, et un rang qui bouge seul ne
//! périme pas le curseur.

use std::num::NonZeroUsize;

use svarog_timeline::{EditKind, Editor, TrackKind};

use super::*;

/// La page entière de `editor`, sous le rang qu'il tient.
fn read(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    Ok(inspect(
        editor.timeline(),
        &Rank::of(editor),
        &query(json!({}))?,
    )?)
}

/// Deux de profondeur, trois écritures, deux retours : rien à défaire,
/// comme sur un historique neuf, et c'est l'autre côté qui les sépare.
///
/// Tue : `redo_position` pris de `history_position`, le nom à refaire
/// omis, pris de l'autre côté, ou nommé de l'inverse que le retour a joué
/// (`remove_track` pour l'ajout).
#[test]
fn a_history_emptied_by_its_depth_reads_apart_from_an_untouched_one() -> TestResult {
    let depth = NonZeroUsize::new(2).ok_or("profondeur nulle")?;
    let mut emptied = Editor::new(fixtures::simple_cut()?, depth);
    for name in ["V2", "V3", "V4"] {
        emptied.add_track(TrackKind::Video, name)?;
    }
    emptied.undo()?;
    emptied.undo()?;
    let untouched = Editor::new(fixtures::simple_cut()?, depth);
    let expected = json!({
        "history_position": 0, "redo_position": 2,
        "next_undo": null, "next_redo": "add_track",
    });
    assert_eq!(rank(&read(&emptied)?)?, expected);
    let expected = json!({
        "history_position": 0, "redo_position": 0,
        "next_undo": null, "next_redo": null,
    });
    assert_eq!(rank(&read(&untouched)?)?, expected);
    Ok(())
}

/// Le rang n'entre pas dans l'empreinte (`cursor.rs`) : la page d'après,
/// lue sous un autre rang sur la même suite, est servie, et porte le rang
/// d'après. C'est à cette différence qu'un client peut voir qu'une
/// écriture est tombée entre ses deux pages.
///
/// Tue : le rang haché dans l'empreinte.
#[test]
fn a_rank_that_moves_alone_keeps_the_cursor_of_the_page_before() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let before = Rank {
        position: 1,
        redo_position: 0,
        undo: Some(EditKind::Trim),
        redo: None,
    };
    let after = Rank {
        position: 2,
        redo_position: 0,
        undo: Some(EditKind::Slip),
        redo: None,
    };
    let first = inspect(&timeline, &before, &query(json!({ "limit": 1 }))?)?;
    let cursor = first["next_cursor"]
        .as_str()
        .ok_or_else(|| format!("une seule page : {first}"))?;
    let next = json!({ "limit": 1, "cursor": cursor });
    let second = inspect(&timeline, &after, &query(next)?)?;
    let expected = json!({
        "history_position": 2, "redo_position": 0,
        "next_undo": "slip", "next_redo": null,
    });
    assert_eq!(rank(&second)?, expected);
    Ok(())
}
