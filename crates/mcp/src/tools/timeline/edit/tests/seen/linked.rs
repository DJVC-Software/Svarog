//! `seen` d'un clip lié : `trim` et `slip` déplacent chaque membre de son
//! groupe du même écart, et `links` dit ce que l'appelant en a lu. Un lien
//! posé depuis la lecture, un membre changé seul, un lien défait : la
//! garde refuse chacun, et le refus porte le clip et ses membres tels
//! qu'ils sont.
//!
//! La timeline est [`fixtures::multitrack`] : le premier plan de « V1 » et
//! la voix de « A1 », liés ou non par l'outil (`linking.rs`).

use serde_json::{Value, json};
use svarog_timeline::{Editor, fixtures};

use super::super::linking::{cast, entry, linked};
use super::super::{TestResult, edit, editing, page};
use super::{guarded, linked_seen, relative, seen_of};

/// Les refus de la garde pour les trois opérations sur `clip` avec
/// `seen`, chacun devant être `stale_clip` : leurs détails.
fn refused(editor: &Editor, clip: &str, seen: &Value) -> Result<Vec<Value>, String> {
    let mut details = Vec::new();
    for op in relative(clip, seen) {
        let refused = match guarded(editor, op) {
            Ok(Err(refused)) => refused,
            Ok(Ok(())) => return Err(format!("garde passée : {seen}")),
            Err(error) => return Err(error.to_string()),
        };
        if refused.code != "stale_clip" {
            return Err(format!("{refused:?}"));
        }
        details.push(refused.details.unwrap_or_default());
    }
    Ok(details)
}

/// Le cas que la garde de la fenêtre laisse au serveur : A lit le plan
/// seul, puis la voix lui est liée. Son `seen`, sans `links`, est exact
/// pour le plan, mais un rognage ou un glissement déplacerait aussi la
/// voix, qu'il n'a pas lue : refusé, le refus portant le plan, lié, et la
/// voix.
#[test]
fn a_link_posed_since_the_read_refuses_the_clip_read_alone() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let cast = cast(&editor)?;
    let read = seen_of(entry(&page(&editor)?, &cast.shot)?, "");
    for op in relative(&cast.shot, &read) {
        assert_eq!(guarded(&editor, op)?, Ok(()));
    }
    let link = json!({ "op": "link", "clip_ids": [cast.shot, cast.voice] });
    edit(&mut editor, &catalog, link)?;
    let now = page(&editor)?;
    let shot = entry(&now, &cast.shot)?;
    assert!(shot["link_group_id"].is_string(), "{now}");
    for details in refused(&editor, &cast.shot, &read)? {
        assert_eq!(details["found"], *shot, "{details}");
        assert_eq!(details["links"], json!([entry(&now, &cast.voice)?]));
    }
    Ok(())
}

/// Le plan et la voix liés, lus tous deux ; la voix seule ralentie, ce
/// que `set_clip` ne propage pas. Le plan est tel que A l'a lu, mais
/// l'écart s'appliquerait à une voix qui n'est plus celle qu'il a vue :
/// refusé, le refus portant la voix telle qu'elle est.
#[test]
fn a_member_changed_alone_refuses_the_clip_it_follows() -> TestResult {
    let (mut editor, catalog, cast) = linked()?;
    let before = page(&editor)?;
    let read = linked_seen(&before, entry(&before, &cast.shot)?);
    assert_eq!(read["links"].as_array().map(Vec::len), Some(1), "{read}");
    for op in relative(&cast.shot, &read) {
        assert_eq!(guarded(&editor, op)?, Ok(()));
    }
    let slowed = json!({ "op": "set_clip", "clip_id": cast.voice, "speed": "1/2" });
    edit(&mut editor, &catalog, slowed)?;
    let now = page(&editor)?;
    assert_eq!(entry(&now, &cast.shot)?, entry(&before, &cast.shot)?);
    for details in refused(&editor, &cast.shot, &read)? {
        assert_eq!(details["found"], *entry(&now, &cast.shot)?);
        assert_eq!(details["links"], json!([entry(&now, &cast.voice)?]));
    }
    Ok(())
}

/// Le plan et la voix lus liés, puis la voix déliée : l'écart ne la
/// suivrait plus. Refusé, le refus portant le plan seul.
#[test]
fn an_unlink_since_the_read_refuses_the_clip_read_linked() -> TestResult {
    let (mut editor, catalog, cast) = linked()?;
    let before = page(&editor)?;
    let read = linked_seen(&before, entry(&before, &cast.shot)?);
    let unlink = json!({ "op": "unlink", "clip_id": cast.voice });
    edit(&mut editor, &catalog, unlink)?;
    let now = page(&editor)?;
    for details in refused(&editor, &cast.shot, &read)? {
        assert_eq!(details["found"], *entry(&now, &cast.shot)?);
        assert_eq!(details["found"]["link_group_id"], json!(null));
        assert_eq!(details["links"], json!([]));
    }
    Ok(())
}

/// Un groupe de trois — le plan, la voix, et un clip posé sur une seconde
/// piste son — lu dans `links` par identifiant décroissant : c'est le même
/// groupe, et il passe la garde des trois opérations.
#[test]
fn links_in_any_order_describe_the_same_group() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let cast = cast(&editor)?;
    let media = entry(&page(&editor)?, &cast.voice)?["media_id"].clone();
    let track = json!({ "op": "add_track", "kind": "audio", "name": "A2" });
    let track = edit(&mut editor, &catalog, track)?["created_track_ids"][0].clone();
    let source = json!({ "media_id": media, "start": "0/1", "duration": "2/1" });
    let insert = json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source });
    let third = edit(&mut editor, &catalog, insert)?["created_clip_ids"][0].clone();
    let link = json!({ "op": "link", "clip_ids": [cast.shot, cast.voice, third] });
    edit(&mut editor, &catalog, link)?;
    let now = page(&editor)?;
    let mut read = linked_seen(&now, entry(&now, &cast.shot)?);
    let links = read["links"].as_array_mut().ok_or("links absent")?;
    assert_eq!(links.len(), 2, "{now}");
    links.sort_by_key(|link| {
        let id = link["clip_id"]
            .as_str()
            .and_then(|id| id.parse::<u64>().ok());
        std::cmp::Reverse(id)
    });
    for op in relative(&cast.shot, &read) {
        assert_eq!(guarded(&editor, op)?, Ok(()), "{read}");
    }
    Ok(())
}

/// `links` qui nomme deux fois la voix, ou le plan lui-même, ne décrit
/// aucun groupe que la timeline porte : refusé comme un groupe changé, le
/// refus disant le groupe tel qu'il est.
#[test]
fn links_naming_a_member_twice_or_the_clip_itself_describe_no_group() -> TestResult {
    let (editor, _, cast) = linked()?;
    let now = page(&editor)?;
    let read = linked_seen(&now, entry(&now, &cast.shot)?);
    let voice = read["links"][0].clone();
    let mut shot = seen_of(entry(&now, &cast.shot)?, "");
    shot["clip_id"] = json!(cast.shot);
    for links in [json!([voice, voice]), json!([voice, shot])] {
        let mut seen = read.clone();
        seen["links"] = links;
        for details in refused(&editor, &cast.shot, &seen)? {
            assert_eq!(details["links"], json!([entry(&now, &cast.voice)?]));
        }
    }
    Ok(())
}
