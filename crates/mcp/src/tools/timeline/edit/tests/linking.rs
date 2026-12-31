//! Lier : `link`, puis ce que les liens font aux écritures qui suivent
//! (SV-272), relu sur la page que `timeline_inspect` rendrait.
//!
//! La timeline est [`fixtures::multitrack`] : sur « V1 », un plan en
//! `[0, 2)` puis un en `[2, 5)` ; sur « A1 », une voix en `[0, 5)`. Le
//! premier plan et la voix sont liés par l'outil ; le second plan, jamais.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{Editor, fixtures};

use super::{TestResult, edit, editing, page, refusal};

/// Les identifiants que l'agent écrirait : le premier plan, le second, la
/// voix, et la piste de la voix. Lus aussi par la garde d'un clip lié
/// (`seen/linked.rs`).
pub(super) struct Cast {
    pub(super) shot: String,
    pub(super) next: String,
    pub(super) voice: String,
    pub(super) audio: String,
}

/// Les clips et la piste de [`fixtures::multitrack`], en chaînes décimales.
pub(super) fn cast(editor: &Editor) -> Result<Cast, Box<dyn StdError>> {
    let tracks = editor.timeline().tracks();
    let ids = |rank: usize| -> Result<Vec<String>, Box<dyn StdError>> {
        let track = tracks.get(rank).ok_or("piste absente de la fixture")?;
        let ids = track
            .clips()
            .values()
            .map(|clip| serde_json::to_value(clip.id));
        Ok(ids
            .map(|id| id.map(|id| id.to_string()))
            .collect::<Result<_, _>>()?)
    };
    let (shots, voices) = (ids(0)?, ids(1)?);
    let audio = serde_json::to_value(tracks.get(1).ok_or("piste A1 absente")?.id())?;
    Ok(Cast {
        shot: shots.first().ok_or("V1 sans clip")?.clone(),
        next: shots.get(1).ok_or("V1 à un seul clip")?.clone(),
        voice: voices.first().ok_or("A1 sans clip")?.clone(),
        audio: audio.to_string(),
    })
}

/// L'entrée de la page qui porte l'identifiant `id`.
pub(super) fn entry<'a>(page: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    page["clips"]
        .as_array()
        .and_then(|clips| clips.iter().find(|clip| clip["id"] == json!(id)))
        .ok_or_else(|| format!("clip {id} absent de la page : {page}").into())
}

/// Lie le premier plan et la voix par l'outil.
pub(super) fn linked() -> Result<(Editor, svarog_timeline::MediaCatalog, Cast), Box<dyn StdError>> {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let cast = cast(&editor)?;
    let link = json!({ "op": "link", "clip_ids": [cast.shot, cast.voice] });
    edit(&mut editor, &catalog, link)?;
    Ok((editor, catalog, cast))
}

/// Deux clips liés par `link`, puis la voix déplacée de 5 s par `move` : le
/// plan, sur une autre piste, bouge des mêmes 5 s, et les deux portent le
/// même `link_group_id`, que le second plan ne porte pas.
///
/// Tue : `link` qui ne lierait rien, ou ne lierait que le premier clip
/// nommé ; un déplacement qui ne se propagerait pas.
#[test]
fn a_move_of_one_linked_clip_moves_the_other_by_the_same_offset() -> TestResult {
    let (mut editor, catalog, cast) = linked()?;
    let before = page(&editor)?;
    let moved = json!({ "op": "move", "clip_id": cast.voice, "track_id": cast.audio, "at": "5/1" });
    edit(&mut editor, &catalog, moved)?;
    let after = page(&editor)?;
    assert_eq!(entry(&before, &cast.voice)?["position"], json!("0/1"));
    assert_eq!(entry(&before, &cast.shot)?["position"], json!("0/1"));
    assert_eq!(
        entry(&after, &cast.voice)?["position"],
        json!("5/1"),
        "{after}"
    );
    assert_eq!(
        entry(&after, &cast.shot)?["position"],
        json!("5/1"),
        "{after}"
    );
    let group = &entry(&after, &cast.shot)?["link_group_id"];
    assert!(
        group.is_string(),
        "le plan n'est dans aucun groupe : {after}"
    );
    assert_eq!(&entry(&after, &cast.voice)?["link_group_id"], group);
    assert_eq!(entry(&after, &cast.next)?["link_group_id"], json!(null));
    Ok(())
}

/// La voix déplacée en 1 s : elle y tient sur « A1 », mais le plan qu'elle
/// emmène, en `[1, 3)`, rencontrerait le second plan de « V1 ». Le refus
/// vient du membre, et il n'écrit rien nulle part : chaque membre relu à
/// sa place, la page entière inchangée, rang compris.
///
/// Tue : un déplacement qui écrirait la voix avant de juger le plan, ou qui
/// jugerait le plan sur l'état d'après la voix.
#[test]
fn a_write_refused_on_a_linked_member_writes_nothing_on_any_member() -> TestResult {
    let (mut editor, catalog, cast) = linked()?;
    let before = page(&editor)?;
    let moved = json!({ "op": "move", "clip_id": cast.voice, "track_id": cast.audio, "at": "1/1" });
    let refused = refusal(&mut editor, &catalog, moved)?;
    let after = page(&editor)?;
    assert_eq!(refused.code, "link_failed", "{refused:?}");
    for id in [&cast.voice, &cast.shot, &cast.next] {
        assert_eq!(
            entry(&after, id)?["position"],
            entry(&before, id)?["position"],
            "clip {id}"
        );
    }
    assert_eq!(after["history_position"], json!(1), "{after}");
    assert_eq!(after, before);
    Ok(())
}

/// « A1 » verrouillée par `set_track` : `link` puis `unlink` de sa voix
/// aboutissent, comme la description de `set_track` le publie, et la piste
/// reste verrouillée.
///
/// Tue : un `link` ou un `unlink` qui jugerait le verrou ; la description
/// qui l'annoncerait sans que le domaine le fasse.
#[test]
fn a_locked_track_holds_back_neither_link_nor_unlink() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let cast = cast(&editor)?;
    let lock = json!({ "op": "set_track", "track_id": cast.audio, "locked": true });
    edit(&mut editor, &catalog, lock)?;
    let link = json!({ "op": "link", "clip_ids": [cast.shot, cast.voice] });
    edit(&mut editor, &catalog, link)?;
    let linked = page(&editor)?;
    let group = &entry(&linked, &cast.voice)?["link_group_id"];
    assert!(group.is_string(), "{linked}");
    let unlink = json!({ "op": "unlink", "clip_id": cast.voice });
    edit(&mut editor, &catalog, unlink)?;
    let after = page(&editor)?;
    assert_eq!(entry(&after, &cast.voice)?["link_group_id"], json!(null));
    assert_eq!(after["tracks"][1]["locked"], json!(true), "{after}");
    Ok(())
}
