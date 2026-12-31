//! Le découpage en pages : ce qu'un curseur reprend, et ce que l'ensemble
//! des pages couvre.

use svarog_timeline::{ClipId, Ratio};

use super::*;

/// Le curseur d'une page, ou `None` sur la dernière.
fn next_cursor(page: &Value) -> Option<String> {
    page["next_cursor"].as_str().map(str::to_owned)
}

#[test]
fn a_page_stops_at_the_limit_and_the_next_call_resumes_where_it_stopped() -> TestResult {
    let timeline = fixtures::large(7)?;
    let first = page(&timeline, json!({ "limit": 3 }))?;
    assert_eq!(clip_ids(&first).len(), 3);
    let cursor = next_cursor(&first).ok_or("curseur attendu")?;
    let second = page(&timeline, json!({ "limit": 3, "cursor": cursor }))?;
    let resumed = clip_ids(&second);
    assert_eq!(resumed.len(), 3);
    assert!(
        clip_ids(&first).iter().all(|seen| !resumed.contains(seen)),
        "aucun clip lu deux fois : {first} {second}"
    );
    Ok(())
}

/// Le résumé est de la timeline filtrée, non de la page : l'agent sait ce
/// qui lui reste à lire sans additionner les pages.
#[test]
fn the_summary_counts_the_whole_filter_on_every_page() -> TestResult {
    let timeline = fixtures::large(7)?;
    let first = page(&timeline, json!({ "limit": 3 }))?;
    let cursor = next_cursor(&first).ok_or("curseur attendu")?;
    let second = page(&timeline, json!({ "limit": 3, "cursor": cursor }))?;
    assert_eq!(first["tracks"][0]["clip_count"], json!(7));
    assert_eq!(second["tracks"], first["tracks"]);
    assert_eq!(second["duration"], first["duration"]);
    Ok(())
}

/// Sans curseur, l'agent rappellerait l'outil pour une page vide, ou
/// croirait qu'il lui reste à lire.
#[test]
fn the_last_page_carries_no_cursor() -> TestResult {
    let timeline = fixtures::large(4)?;
    let whole = page(&timeline, json!({ "limit": 4 }))?;
    assert_eq!(whole["next_cursor"], Value::Null, "{whole}");
    let short = page(&timeline, json!({ "limit": 3 }))?;
    assert_ne!(short["next_cursor"], Value::Null, "{short}");
    let cursor = next_cursor(&short).ok_or("curseur attendu")?;
    let last = page(&timeline, json!({ "limit": 3, "cursor": cursor }))?;
    assert_eq!(clip_ids(&last).len(), 1);
    assert_eq!(last["next_cursor"], Value::Null, "{last}");
    Ok(())
}

/// Le contrat de la pagination : les pages mises bout à bout redonnent la
/// timeline, chaque élément une fois et une seule.
#[test]
fn the_pages_of_a_timeline_cover_each_of_its_clips_exactly_once() -> TestResult {
    let timeline = fixtures::large(23)?;
    let whole = page(&timeline, json!({ "limit": 100 }))?;
    let expected = clip_ids(&whole);
    assert_eq!(expected.len(), 23);
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let arguments = match &cursor {
            Some(cursor) => json!({ "limit": 5, "cursor": cursor }),
            None => json!({ "limit": 5 }),
        };
        let page = page(&timeline, arguments)?;
        seen.extend(clip_ids(&page));
        cursor = next_cursor(&page);
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen, expected);
    Ok(())
}

/// Les quatre listes sont une seule suite : une page peut finir au milieu
/// des clips, et la suivante ne porter que ce qui vient après.
#[test]
fn a_page_may_hold_only_one_nature_of_element() -> TestResult {
    let timeline = annotated()?;
    let first = page(&timeline, json!({ "limit": 3 }))?;
    assert_eq!(clip_ids(&first).len(), 3);
    assert_eq!(first["layers"], json!([]));
    assert_eq!(first["markers"], json!([]));
    let cursor = next_cursor(&first).ok_or("curseur attendu")?;
    let second = page(&timeline, json!({ "limit": 3, "cursor": cursor }))?;
    assert_eq!(clip_ids(&second), Vec::<String>::new());
    assert_eq!(second["layers"].as_array().map(Vec::len), Some(2));
    assert_eq!(second["markers"].as_array().map(Vec::len), Some(1));
    Ok(())
}

/// Un lien posé entre deux pages périme le curseur : servie, la seconde
/// rendrait la voix dans un groupe dont la première a rendu l'autre membre
/// nul, un groupe d'un seul membre (`cursor.rs`). Relue depuis la première
/// page, la suite rend les deux membres dans le même groupe.
///
/// Tue : le groupe retiré de l'empreinte, qui servirait la seconde page.
#[test]
fn a_link_written_between_two_pages_makes_the_cursor_stale() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let first = page(&timeline, json!({ "limit": 1 }))?;
    assert_eq!(first["clips"][0]["link_group_id"], Value::Null, "{first}");
    let cursor = next_cursor(&first).ok_or("curseur attendu")?;
    // Le premier plan de « V1 » et la voix de « A1 ».
    let members: Vec<ClipId> = timeline
        .tracks()
        .iter()
        .take(2)
        .filter_map(|track| track.clips().values().next().map(|clip| clip.id))
        .collect();
    let group = json!(serde_json::to_string(&timeline.link(&members)?)?);
    let stale = refusal(&timeline, json!({ "limit": 100, "cursor": cursor }))?;
    assert_eq!(stale.code, "invalid_cursor");
    let again = page(&timeline, json!({ "limit": 100 }))?;
    let groups: Vec<&Value> = again["clips"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|clip| &clip["link_group_id"])
        .collect();
    assert_eq!(groups, [&group, &Value::Null, &group], "{again}");
    Ok(())
}

/// Désactivé et accéléré entre deux pages, un clip ne périme pas le
/// curseur : `enabled` et `speed` sont du contenu, que l'entrée porte
/// seule (`cursor.rs`), comme le nom d'un marqueur. La seconde page rend
/// le clip tel qu'il est devenu.
///
/// Tue : `enabled` ou `speed` haché dans l'empreinte, qui refuserait la
/// seconde page en `invalid_cursor`.
#[test]
fn a_clip_disabled_and_sped_up_between_two_pages_keeps_the_cursor() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let first = page(&timeline, json!({ "limit": 1 }))?;
    let cursor = next_cursor(&first).ok_or("curseur attendu")?;
    // Le second plan de « V1 », 3 s en [2, 5), que la première page ne
    // montre pas : à triple vitesse, il tient en [2, 3).
    let video = timeline.tracks()[0].id();
    let id = timeline.tracks()[0]
        .clips()
        .values()
        .nth(1)
        .ok_or("second plan attendu")?
        .id;
    let mut changed = timeline.remove_clip(id).ok_or("second plan absent")?;
    changed.enabled = false;
    changed.speed = Ratio::new(3, 1)?;
    timeline.add_clip(video, changed)?;
    let second = page(&timeline, json!({ "limit": 1, "cursor": cursor }))?;
    let read = &second["clips"][0];
    assert_eq!(read["id"], json!(serde_json::to_string(&id)?), "{second}");
    assert_eq!(read["enabled"], json!(false), "{second}");
    assert_eq!(read["speed"], json!("3/1"), "{second}");
    Ok(())
}
