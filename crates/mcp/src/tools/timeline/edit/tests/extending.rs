//! Les effets d'extension d'un clip par `set_clip { extension_effects }`
//! (SV-510) : la liste entière en un pas, relue par la page ; chaque effet
//! jugé contre le livre des extensions actives avant la commande, sauf
//! celui que le clip porte déjà.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_render::{EffectBook, EffectDef};
use svarog_timeline::{EditKind, Editor, EffectToken, MediaCatalog};

use super::super::added;
use super::super::params::{Edit, EditParams};
use super::{TestResult, apply, cut, editing, first_clip, page};
use crate::error::ToolError;

/// Le livre de l'extension « retro » : un grain borné de 0 à 100.
fn book() -> Result<EffectBook, Box<dyn StdError>> {
    let grain: EffectDef = serde_json::from_value(json!({
        "id": "grain", "title": "Grain", "kind": "video",
        "params": [{"name": "amount", "title": "Force", "type": "number",
                    "min": 0, "max": 100, "default": 30}],
        "filters": [{"name": "noise", "options": {"alls": "{amount}"}}],
    }))?;
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("retro")?, [grain]);
    Ok(book)
}

/// `effects` posés sur le premier clip comme `timeline_edit` les pose :
/// jugés contre `book`, puis la commande.
fn play(
    (editor, catalog): (&mut Editor, &MediaCatalog),
    book: &EffectBook,
    effects: &Value,
) -> Result<Result<(), ToolError>, Box<dyn StdError>> {
    let clip = serde_json::to_value(first_clip(editor)?)?.to_string();
    let arguments = json!({ "op": "set_clip", "clip_id": clip, "extension_effects": effects });
    let params: EditParams = serde_json::from_value(arguments)?;
    let edit = match params.edit() {
        Ok(edit) => edit,
        Err(refused) => return Ok(Err(refused)),
    };
    if let Err(refused) = added::checked(&edit, editor.timeline(), book) {
        return Ok(Err(refused));
    }
    let Edit::One(op) = edit else {
        return Err("un lot".into());
    };
    apply(editor, catalog, op)?;
    Ok(Ok(()))
}

/// Ce que la page dit des effets d'extension du premier clip.
fn listed(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    Ok(page(editor)?["clips"][0]["extension_effects"].clone())
}

#[test]
fn a_known_effect_is_set_in_one_step_and_read_back_by_the_page() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let rank = editor.history_position();
    let grain = json!([{ "extension": "retro", "effect": "grain", "values": { "amount": 40 } }]);
    play((&mut editor, &catalog), &book()?, &grain)?.map_err(|why| why.message)?;
    assert_eq!(editor.history_position(), rank + 1);
    assert_eq!(listed(&editor)?, grain);
    assert_eq!(editor.undo()?, EditKind::SetExtensionEffects);
    assert_eq!(listed(&editor)?, Value::Null, "sans effet, la page se tait");
    Ok(())
}

#[test]
fn an_unknown_effect_or_a_value_out_of_bounds_is_refused_naming_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let book = book()?;
    let cases = [
        (
            json!([{ "extension": "absente", "effect": "grain" }]),
            "aucune extension active",
        ),
        (
            json!([{ "extension": "retro", "effect": "grain", "values": { "amount": 101 } }]),
            "paramètre « amount » : un entier de 0 à 100",
        ),
        (
            json!([{ "extension": "retro", "effect": "grain", "values": { "amount": "1;movie=x" } }]),
            "extension_effects[0]",
        ),
    ];
    for (effects, said) in cases {
        let refused = play((&mut editor, &catalog), &book, &effects)?
            .err()
            .ok_or("effet accepté")?;
        assert_eq!(refused.code, "invalid_params", "{effects}");
        assert!(refused.message.contains(said), "{}", refused.message);
    }
    assert_eq!(listed(&editor)?, Value::Null, "rien n'est écrit");
    Ok(())
}

/// Un projet ouvert sans l'extension d'un effet le garde : la fenêtre qui
/// renvoie la liste entière ne le perd pas, mais ne peut pas le changer.
#[test]
fn an_effect_already_set_is_kept_even_when_its_extension_is_missing() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let missing = json!({ "extension": "partie", "effect": "flou" });
    let placed = serde_json::from_value(json!([missing]))?;
    editor.set_extension_effects(first_clip(&editor)?, placed)?;
    let none = EffectBook::new();
    let off = json!({ "extension": "partie", "effect": "flou", "enabled": false });
    let changed = play((&mut editor, &catalog), &none, &json!([missing, off]))?;
    assert!(changed.is_err(), "un effet changé se juge");
    let kept = play((&mut editor, &catalog), &none, &json!([missing]))?;
    assert!(kept.is_ok(), "{kept:?}");
    assert_eq!(listed(&editor)?, json!([missing]));
    Ok(())
}
