//! Les transitions d'extension par `set_transition` (SV-552) : la
//! référence posée en un pas et relue par la page, sous la forme même
//! qu'elle a été reçue ; jugée contre le livre des extensions actives
//! avant la commande, sauf celle que le projet porte déjà.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_render::{EffectBook, TransitionDef};
use svarog_timeline::{Editor, EffectToken, MediaCatalog};

use super::super::params::{Edit, EditParams};
use super::super::passage;
use super::{TestResult, apply, cut, editing, page};
use crate::error::ToolError;

/// Le livre de l'extension « transitions-plus » : le vent depuis la
/// droite.
fn book() -> Result<EffectBook, Box<dyn StdError>> {
    let wind: TransitionDef = serde_json::from_value(json!({
        "id": "vent-droite", "title": "Vent droit", "xfade": "hlwind",
    }))?;
    let mut book = EffectBook::new();
    book.add_transitions(&EffectToken::new("transitions-plus")?, [wind]);
    Ok(book)
}

/// La transition `kind` posée sur la coupe de 2 s comme `timeline_edit`
/// la pose : jugée contre `book`, puis la commande.
fn play(
    (editor, catalog): (&mut Editor, &MediaCatalog),
    book: &EffectBook,
    kind: &Value,
) -> Result<Result<(), ToolError>, Box<dyn StdError>> {
    let arguments = json!({ "op": "set_transition", "track": "V1", "at": "2/1",
                            "kind": kind, "duration": "1/2" });
    let params: EditParams = serde_json::from_value(arguments)?;
    let edit = match params.edit() {
        Ok(edit) => edit,
        Err(refused) => return Ok(Err(refused)),
    };
    if let Err(refused) = passage::checked(&edit, editor.timeline(), book) {
        return Ok(Err(refused));
    }
    let Edit::One(op) = edit else {
        return Err("un lot".into());
    };
    apply(editor, catalog, op)?;
    Ok(Ok(()))
}

/// Ce que la page dit de la forme de la transition de la coupe de 2 s.
fn listed(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    Ok(page(editor)?["transitions"][0]["kind"].clone())
}

#[test]
fn a_known_extension_transition_is_set_and_read_back_as_sent() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let wind = json!({ "extension": "transitions-plus", "transition": "vent-droite" });
    play((&mut editor, &catalog), &book()?, &wind)?.map_err(|why| why.message)?;
    assert_eq!(listed(&editor)?, wind);
    Ok(())
}

#[test]
fn a_transition_no_active_extension_brings_is_refused_naming_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let gone = json!({ "extension": "transitions-plus", "transition": "vent-gauche" });
    let refused = play((&mut editor, &catalog), &book()?, &gone)?
        .err()
        .ok_or("transition acceptée")?;
    assert_eq!(refused.code, "unknown_transition_shape");
    assert!(
        refused.message.contains("transitions-plus/vent-gauche"),
        "{}",
        refused.message
    );
    assert_eq!(listed(&editor)?, Value::Null, "rien n'est écrit");
    Ok(())
}

#[test]
fn a_word_that_could_cut_the_graph_is_refused_before_the_book() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let forged = json!({ "extension": "transitions-plus", "transition": "a;movie=x" });
    let refused = play((&mut editor, &catalog), &book()?, &forged)?
        .err()
        .ok_or("mot accepté")?;
    assert_eq!(refused.code, "invalid_params");
    Ok(())
}

/// Le paquet désinstallé : la transition que le projet porte garde sa
/// référence quand sa durée change.
#[test]
fn a_transition_the_project_already_carries_passes_without_its_package() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let wind = json!({ "extension": "transitions-plus", "transition": "vent-droite" });
    play((&mut editor, &catalog), &book()?, &wind)?.map_err(|why| why.message)?;
    play((&mut editor, &catalog), &EffectBook::new(), &wind)?.map_err(|why| why.message)?;
    assert_eq!(listed(&editor)?, wind);
    Ok(())
}
