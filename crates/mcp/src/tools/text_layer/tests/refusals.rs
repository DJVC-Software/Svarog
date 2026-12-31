//! Ce que le domaine refuse, sous quel code, et la preuve que le refus n'a
//! rien écrit (`refused`, dans `tests.rs`, relit l'état après chacun).
//!
//! Les codes sont ceux que `apply` rend, nus ; l'agent les lit nichés sous
//! `command` (`session/refusals.rs`).

use serde_json::{Value, json};
use svarog_timeline::{Editor, TrackKind};

use super::{
    TestResult, create_on, edit, editing, layer, layer_saying, refused, track_of, written,
};

/// Deux mille un caractères : un de plus que ce que le domaine admet.
fn too_long() -> String {
    "x".repeat(2_001)
}

/// Chaque appel de `cases` refusé sous son code, sans rien écrire.
fn refused_by(editor: &mut Editor, cases: Vec<(Value, &str)>) -> TestResult {
    for (arguments, code) in cases {
        let named = arguments.to_string();
        let refusal = refused(editor, arguments)?;
        assert_eq!(refusal.code, code, "{named} : {refusal:?}");
    }
    Ok(())
}

#[test]
fn a_create_refused_by_the_domain_names_its_rule_and_writes_nothing() -> TestResult {
    let mut editor = editing()?;
    let video = written(track_of(&editor, TrackKind::Video)?)?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let out_of_image = json!({ "position": { "x": "1/2", "y": "3/2" } });
    refused_by(
        &mut editor,
        vec![
            (create_on(&video, "5/1", &json!({})), "wrong_track_kind"),
            (create_on("9999", "5/1", &json!({})), "unknown_track"),
            // Le titre occupe [0, 2) : [1, 2) empiète.
            (create_on(&text, "1/1", &json!({})), "layer_overlap"),
            (
                create_on(&text, "5/1", &json!({ "content": too_long() })),
                "text_too_long",
            ),
            (
                create_on(&text, "5/1", &out_of_image),
                "position_out_of_image",
            ),
        ],
    )
}

#[test]
fn an_update_or_delete_refused_by_the_domain_names_its_rule_and_writes_nothing() -> TestResult {
    let mut editor = editing()?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let update = |field: &str, value: Value| {
        let mut arguments = json!({ "op": "update", "layer_id": title });
        arguments[field] = value;
        arguments
    };
    refused_by(
        &mut editor,
        vec![
            (
                json!({ "op": "update", "layer_id": "9999", "content": "Rien" }),
                "unknown_layer",
            ),
            (
                json!({ "op": "delete", "layer_id": "9999" }),
                "unknown_layer",
            ),
            (update("content", json!(too_long())), "text_too_long"),
            (
                update("position", json!({ "x": "11/10", "y": "0/1" })),
                "position_out_of_image",
            ),
            // Le tiers inférieur occupe [2, 5) : y étirer le titre empiète.
            (
                update("range", json!({ "start": "0/1", "duration": "3/1" })),
                "layer_overlap",
            ),
        ],
    )
}

/// Ce que les refus nomment : la piste et le calque en place d'un
/// chevauchement, l'identifiant d'un calque inconnu.
///
/// `b`, lui, nomme l'identifiant tiré pour le calque refusé, que la piste
/// juge une fois qu'il le porte : aucun calque ne le porte ensuite, et le
/// `create` suivant en prend un autre. C'est l'écart que `write.rs`
/// assume ; l'épreuve le tient pour ce qu'il est.
#[test]
fn an_overlap_names_the_track_and_the_layer_in_place() -> TestResult {
    let mut editor = editing()?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let overlap = refused(&mut editor, create_on(&text, "1/1", &json!({})))?;
    let details = overlap.details.ok_or("chevauchement sans détails")?;
    assert_eq!(details["track"], json!(text), "{details}");
    assert_eq!(details["a"], json!(title), "{details}");

    let drawn = details["b"].clone();
    let orphan = refused(
        &mut editor,
        json!({ "op": "delete", "layer_id": drawn.clone() }),
    )?;
    assert_eq!(orphan.code, "unknown_layer", "{details}");
    let next = edit(&mut editor, create_on(&text, "5/1", &json!({})))?;
    assert_ne!(next["created_layer_ids"], json!([drawn]), "{next}");

    let unknown = refused(&mut editor, json!({ "op": "delete", "layer_id": "9999" }))?;
    assert_eq!(unknown.details, Some(json!({ "layer": "9999" })));
    Ok(())
}

/// Le texte et la position se jugent avant qu'un identifiant ne se tire :
/// refusé pour eux, un `create` laisse là où il était le générateur, que le
/// fichier de projet écrit. La référence est la même timeline sans les deux
/// refus, jamais un littéral que le générateur fixerait.
#[test]
fn a_create_refused_for_its_text_or_position_draws_no_identifier() -> TestResult {
    let mut untouched = editing()?;
    let mut refusing = editing()?;
    let text = written(track_of(&untouched, TrackKind::Text)?)?;
    let too_long = json!({ "content": too_long() });
    let out_of_image = json!({ "position": { "x": "1/2", "y": "3/2" } });
    for more in [&too_long, &out_of_image] {
        refused(&mut refusing, create_on(&text, "5/1", more))?;
    }
    let expected = edit(&mut untouched, create_on(&text, "5/1", &json!({})))?;
    let after_refusals = edit(&mut refusing, create_on(&text, "5/1", &json!({})))?;
    assert_eq!(
        after_refusals["created_layer_ids"],
        expected["created_layer_ids"]
    );
    Ok(())
}

/// Tout est jugé avant d'écrire : le texte et la couleur, valides, ne sont
/// pas posés quand la position, dans le même appel, est refusée.
#[test]
fn a_refused_update_leaves_even_the_valid_fields_it_named_unwritten() -> TestResult {
    let mut editor = editing()?;
    let before = layer_saying(&editor, "Titre")?;
    let refusal = refused(
        &mut editor,
        json!({
            "op": "update",
            "layer_id": written(before.id)?,
            "content": "Nouveau",
            "style": { "color": "#ff0000ff" },
            "position": { "x": "2/1", "y": "1/2" },
        }),
    )?;
    assert_eq!(refusal.code, "position_out_of_image", "{refusal:?}");
    assert_eq!(layer(&editor, before.id)?, before);
    Ok(())
}

/// La borne du texte, de part et d'autre : deux mille caractères passent,
/// deux mille un sont refusés (au-dessus, dans le tableau des refus).
#[test]
fn a_text_of_two_thousand_characters_is_accepted() -> TestResult {
    let mut editor = editing()?;
    let title = layer_saying(&editor, "Titre")?;
    // Des caractères de deux octets : la borne compte des caractères.
    let longest = "é".repeat(2_000);
    edit(
        &mut editor,
        json!({ "op": "update", "layer_id": written(title.id)?, "content": longest }),
    )?;
    assert_eq!(layer(&editor, title.id)?.content(), longest);
    Ok(())
}

/// La cadence de la timeline de référence est 25 i/s : une borne entre
/// deux trames est refusée à la pose comme au déplacement, et `update` ne
/// contourne pas la règle que `create` tient (SV-266).
#[test]
fn a_bound_off_the_frame_is_refused_by_create_and_by_update() -> TestResult {
    let mut editor = editing()?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let moved = |range: Value| json!({ "op": "update", "layer_id": title, "range": range });
    refused_by(
        &mut editor,
        vec![
            // [16/3, 19/3) : après tout ce que la piste porte, hors trame.
            (create_on(&text, "16/3", &json!({})), "off_frame"),
            // Le titre occupe [0, 2) : s'y déplacer ne chevauche que lui.
            (
                moved(json!({ "start": "1/3", "duration": "1/1" })),
                "off_frame",
            ),
            // Début sur la trame, fin entre deux : 12,5 trames.
            (
                moved(json!({ "start": "0/1", "duration": "1/2" })),
                "off_frame",
            ),
        ],
    )
}

/// Un caractère de commande autre que la tabulation et le saut de ligne
/// est refusé dans le texte posé comme dans le texte changé (SV-212).
#[test]
fn a_control_character_is_refused_by_create_and_by_update() -> TestResult {
    let mut editor = editing()?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let bell = json!({ "content": "avant\u{7}après" });
    refused_by(
        &mut editor,
        vec![
            (create_on(&text, "5/1", &bell), "text_control_char"),
            (
                json!({ "op": "update", "layer_id": title, "content": "avant\rapres" }),
                "text_control_char",
            ),
        ],
    )
}
