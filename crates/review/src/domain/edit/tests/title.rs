//! Les écritures d'un titre (`edit/title.rs`), et leur garde, sur la scène
//! du projet de test (`edit/tests.rs`) à laquelle la page ajoute, comme le
//! serveur la rendrait, la piste Titres, la piste 10, sous les deux autres,
//! et sur elle « Titre », le calque 12, en [0, 2), et « Fin », le calque
//! 11, en [8, 10) ; à 24 i/s. Chaque attendu est écrit en secondes depuis
//! ces nombres.

use super::*;
use crate::domain::edit::{LayerChange, LayerOp, TimeField};

/// La police d'un titre des épreuves : aucun poste ne la porte, et une
/// famille écrite en dur dans le code ne s'y confondrait pas.
const FAMILY: &str = "Famille d'épreuve";

/// La piste de titres `id`, nommée `name`, ajoutée sous les autres.
pub(in crate::domain) fn titles_track(reply: &mut Value, id: &str, name: &str) {
    let titles = json!({
        "clip_count": 0, "kind": "text", "layer_count": 0,
        "locked": false, "muted": false, "name": name, "track_id": id,
    });
    if let Some(tracks) = reply["tracks"].as_array_mut() {
        tracks.push(titles);
    }
}

/// La piste Titres et ses deux calques, ajoutés à la page.
pub(in crate::domain) fn titled(reply: &mut Value) {
    titles_track(reply, "10", "Titres");
    let layer = |id: &str, content: &str, start: &str| {
        json!({
            "content": content, "id": id, "track_id": "10",
            "range": { "start": start, "duration": "2/1" },
        })
    };
    reply["layers"] = json!([layer("12", "Titre", "0/1"), layer("11", "Fin", "8/1")]);
}

/// « Titre » tel que la scène le place.
pub(in crate::domain) fn titre() -> Result<Placed, Box<dyn StdError>> {
    placed("10", "12", Timecode::ZERO, at(2, 1)?)
}

/// La page titrée, « Titre » hors trame comme un projet écrit avant
/// SV-266 le porte : de 3/10 s, 7,2 trames à 24 i/s, sur 19/10 s, 45,6
/// trames ; sa fin en 11/5 s, 52,8 trames.
pub(in crate::domain) fn off_frame(reply: &mut Value) {
    titled(reply);
    reply["layers"][0]["range"] = json!({ "start": "3/10", "duration": "19/10" });
}

/// L'écriture de `op` sur un calque, gardée par `guard`.
fn layered(op: LayerOp, guard: Vec<Placed>) -> Edit {
    Edit {
        op: Op::Layer(op),
        guard,
    }
}

/// Le titre que `Titre` pose sur la piste 10, en `[start, start + length)`.
fn posed(start: Timecode, length: Timecode) -> Result<Edit, Box<dyn StdError>> {
    let create = LayerOp::Create {
        track: track("10"),
        span: TimeRange::new(start, length)?,
        content: "Titre".to_owned(),
        family: FAMILY.to_owned(),
        preset: None,
    };
    Ok(layered(create, Vec::new()))
}

/// La tête de lecture en 63/10 s, 151,2 trames à 24 i/s : le titre part
/// en 151/24 sur Titres, la première piste de titres, une seconde, Titres
/// bis, venant après elle ; trois secondes y font 72 trames. À 30000/1001
/// i/s, trois secondes font 89,91 trames : la durée part sur 90 trames,
/// 3003/1000 s. Sans piste de titres, rien ne part.
///
/// Les mutations qu'elle tue, dans `edit/title.rs` : la durée envoyée
/// telle quelle, que le serveur refuserait hors trame à 30000/1001 i/s ;
/// la dernière piste de titres prise pour la première.
#[test]
fn titre_poses_three_seconds_at_the_playhead_on_the_first_title_track() -> TestResult {
    let two = scene(|reply| {
        titled(reply);
        titles_track(reply, "13", "Titres bis");
    })?;
    let posed_at = Edit::title(&two, at(63, 10)?, FAMILY);
    assert_eq!(posed_at, Some(posed(at(151, 24)?, at(3, 1)?)?));
    let ntsc = scene(|reply| {
        titled(reply);
        reply["frame_rate"] = json!("30000/1001");
    })?;
    let ntsc_title = Edit::title(&ntsc, Timecode::ZERO, FAMILY);
    assert_eq!(ntsc_title, Some(posed(Timecode::ZERO, at(3003, 1000)?)?));
    let bare = scene(|_| {})?;
    assert_eq!(Edit::title(&bare, Timecode::ZERO, FAMILY), None);
    Ok(())
}

/// Un texte neuf part en un `update` de son seul texte, sans garde ; le
/// même texte, ou un identifiant de clip, ne part pas.
///
/// La mutation qu'elle tue, dans `edit/title.rs` : le texte comparé à
/// rien, et le même texte réécrit.
#[test]
fn a_new_text_is_one_update_and_the_same_text_none() -> TestResult {
    let scene = scene(titled)?;
    let update = LayerOp::Update {
        layer: clip("12"),
        change: LayerChange::Content("Bonjour".to_owned()),
    };
    let expected = Some(layered(update, Vec::new()));
    assert_eq!(Edit::retext(&scene, &clip("12"), "Bonjour"), expected);
    assert_eq!(Edit::retext(&scene, &clip("12"), "Titre"), None);
    assert_eq!(Edit::retext(&scene, &clip("8"), "Bonjour"), None);
    Ok(())
}

/// Un début tapé déplace « Titre », gardé sur sa place ; une durée de
/// 0,1 s, 2,4 trames, part sur 2 trames ; un texte illisible, une durée
/// nulle, ou le début qu'il a déjà, ne partent pas.
///
/// La mutation qu'elle tue, dans `edit/title.rs` : l'instant tapé envoyé
/// sans passer à la trame, 1/10 s que le serveur refuserait.
#[test]
fn a_typed_start_or_duration_moves_the_layer_on_the_frame_grid() -> TestResult {
    let scene = scene(titled)?;
    let range = |start, length| -> Result<Edit, Box<dyn StdError>> {
        let update = LayerOp::Update {
            layer: clip("12"),
            change: LayerChange::Range(TimeRange::new(start, length)?),
        };
        Ok(layered(update, vec![titre()?]))
    };
    let typed = |field, text| Edit::retime(&scene, &clip("12"), field, text);
    let later = typed(TimeField::Start, "00:00:01.000");
    assert_eq!(later, Some(range(at(1, 1)?, at(2, 1)?)?));
    let shorter = typed(TimeField::Duration, "00:00:00.100");
    assert_eq!(shorter, Some(range(Timecode::ZERO, at(1, 12)?)?));
    for (field, text) in [
        (TimeField::Start, "1 s"),
        (TimeField::Duration, "00:00:00.000"),
        (TimeField::Start, "00:00:00.000"),
    ] {
        assert_eq!(typed(field, text), None, "{field:?} {text}");
    }
    Ok(())
}

/// « Titre » hors trame (`off_frame`) : un début tapé en 1 s garde sa
/// durée posée sur 46 trames, sa fin en 70/24 s ; une durée d'une seconde
/// part depuis son début posé sur 7/24 s. Les deux bornes sur la grille,
/// que le serveur juge toutes deux dès que l'intervalle bouge.
///
/// La mutation qu'elle tue, dans `edit/title.rs` : l'autre champ gardé tel
/// que la scène le porte, hors trame, que le serveur refuserait.
#[test]
fn a_typed_bound_puts_both_bounds_of_an_off_frame_layer_on_the_grid() -> TestResult {
    let scene = scene(off_frame)?;
    let titre = placed("10", "12", at(3, 10)?, at(11, 5)?)?;
    let range = |start, length| -> Result<Option<Edit>, Box<dyn StdError>> {
        let update = LayerOp::Update {
            layer: clip("12"),
            change: LayerChange::Range(TimeRange::new(start, length)?),
        };
        Ok(Some(layered(update, vec![titre.clone()])))
    };
    let typed = |field, text| Edit::retime(&scene, &clip("12"), field, text);
    let later = typed(TimeField::Start, "00:00:01.000");
    assert_eq!(later, range(at(1, 1)?, at(23, 12)?)?);
    let shorter = typed(TimeField::Duration, "00:00:01.000");
    assert_eq!(shorter, range(at(7, 24)?, at(1, 1)?)?);
    Ok(())
}

/// « Titre » hors trame (`off_frame`) : son début et sa durée validés tels
/// que l'inspecteur les montre, « 00:00:00.300 » et « 00:00:01.900 », ne
/// partent pas.
///
/// La mutation qu'elle tue, dans `edit/title.rs` : le champ jamais comparé
/// à ce qu'il montrait ; le début inchangé passe à la trame la plus proche,
/// 7/24 s, et l'`update` part.
#[test]
fn a_field_validated_as_it_showed_the_scene_sends_nothing() -> TestResult {
    let scene = scene(off_frame)?;
    let typed = |field, text| Edit::retime(&scene, &clip("12"), field, text);
    assert_eq!(typed(TimeField::Start, "00:00:00.300"), None);
    assert_eq!(typed(TimeField::Duration, "00:00:01.900"), None);
    Ok(())
}

/// `Retirer` retire un calque que la scène porte, sans garde ; ni un clip,
/// ni un calque absent.
///
/// La mutation qu'elle tue, dans `edit/title.rs` : le calque jamais
/// cherché, et plan3 retiré comme un calque.
#[test]
fn retirer_removes_a_layer_the_scene_carries() -> TestResult {
    let scene = scene(titled)?;
    let delete = LayerOp::Delete { layer: clip("12") };
    assert_eq!(
        Edit::remove(&scene, &clip("12")),
        Some(layered(delete, Vec::new()))
    );
    for other in ["8", "99"] {
        assert_eq!(Edit::remove(&scene, &clip(other)), None, "{other}");
    }
    Ok(())
}

/// Un début tapé se garde sur « Titre » : relu sur Titres en [0, 2), la
/// garde tient tant qu'il y est, et tombe s'il est passé en 1 s.
///
/// La mutation qu'elle tue, dans `scene/page.rs` : les calques absents de
/// ce que la garde relit, et la garde qui ne tient jamais.
#[test]
fn a_typed_range_is_guarded_on_the_place_of_its_layer() -> TestResult {
    let scene = scene(titled)?;
    let edit = Edit::retime(&scene, &clip("12"), TimeField::Start, "00:00:01.000");
    let edit = edit.ok_or("rien ne part")?;
    let watched = Watch {
        track: track("10"),
        range: TimeRange::new(Timecode::ZERO, at(2, 1)?)?,
    };
    assert_eq!(edit.watches()?, [watched]);
    let read = |moved: bool| -> Result<Page, Box<dyn StdError>> {
        let mut reply: Value = serde_json::from_str(TEST_100)?;
        titled(&mut reply);
        if moved {
            reply["layers"][0]["range"]["start"] = json!("1/1");
        }
        Ok(serde_json::from_value(reply)?)
    };
    assert!(edit.holds(&[read(false)?]));
    assert!(!edit.holds(&[read(true)?]));
    Ok(())
}
