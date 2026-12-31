//! Le livre des effets : une définition acceptée ou refusée, des valeurs
//! jugées, une chaîne écrite.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use svarog_timeline::{EffectToken, EffectValue, ExtensionEffect};

use super::{EffectBook, EffectDef, EffectRefusal};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Le grain de l'exemple Rétro, en JSON, avec `filters` à la place.
fn grain_with(filters: &Value) -> Value {
    json!({
        "id": "grain",
        "title": "Grain",
        "kind": "video",
        "params": [
            {"name": "amount", "title": "Force", "type": "number",
             "min": 0, "max": 100, "default": 30, "unit": "%"},
            {"name": "texture", "title": "Texture", "type": "choice", "default": "fine",
             "options": [{"id": "fine", "title": "Fin", "value": "t"},
                         {"id": "heavy", "title": "Appuyé", "value": "t+u"}]},
            {"name": "mix", "title": "Mélange", "type": "number",
             "min": 0, "max": 100, "default": 50, "scale": 100},
        ],
        "filters": filters,
    })
}

fn grain() -> Result<EffectDef, serde_json::Error> {
    let filters = json!([{"name": "noise", "options": {
        "alls": "{amount}", "allf": "{texture}", "c0s": "{mix}"}}]);
    serde_json::from_value(grain_with(&filters))
}

/// Le refus de la définition aux filtres `filters`, en texte.
fn refusal(filters: &Value) -> String {
    serde_json::from_value::<EffectDef>(grain_with(filters))
        .map_or_else(|error| error.to_string(), |_| "acceptée".to_owned())
}

fn applied(values: &[(&str, EffectValue)]) -> Result<ExtensionEffect, Box<dyn std::error::Error>> {
    let values = values
        .iter()
        .map(|(name, value)| Ok((EffectToken::new(name)?, value.clone())))
        .collect::<Result<BTreeMap<_, _>, svarog_timeline::TokenError>>()?;
    Ok(ExtensionEffect {
        extension: EffectToken::new("retro")?,
        effect: EffectToken::new("grain")?,
        enabled: true,
        values,
    })
}

fn book() -> Result<EffectBook, Box<dyn std::error::Error>> {
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("retro")?, [grain()?]);
    Ok(book)
}

#[test]
fn a_chain_is_written_with_given_values_and_defaults() -> TestResult {
    let chain = grain()?.chain(&applied(&[("amount", EffectValue::Number(60))])?.values);
    let options = vec![
        ("allf".to_owned(), "t".to_owned()),
        ("alls".to_owned(), "60".to_owned()),
        ("c0s".to_owned(), "0.50".to_owned()),
    ];
    assert_eq!(chain, vec![("noise".to_owned(), options)]);
    Ok(())
}

#[test]
fn a_value_that_no_longer_fits_is_rendered_at_its_default() -> TestResult {
    let chain = grain()?.chain(&applied(&[("amount", EffectValue::Number(900))])?.values);
    let alls = chain
        .first()
        .and_then(|(_, options)| options.get(1))
        .cloned();
    assert_eq!(alls, Some(("alls".to_owned(), "30".to_owned())));
    Ok(())
}

#[test]
fn a_filter_outside_the_list_is_refused_with_its_name() {
    for name in ["movie", "amovie", "sendcmd", "zmq", "aecho", "lut3d"] {
        let said = refusal(&json!([{"name": name, "options": {}}]));
        assert!(
            said.contains(&format!("« {name} » n'est pas admis")),
            "{said}"
        );
    }
}

#[test]
fn an_option_naming_a_file_is_refused() {
    let said = refusal(&json!([{"name": "noise", "options": {"textfile": "x"}}]));
    assert!(said.contains("option « textfile » refusée"), "{said}");
}

#[test]
fn a_template_that_would_cut_the_graph_is_refused() {
    for text in [
        "1;movie=/etc/passwd",
        "1[v9]",
        "0]",
        "a'b",
        "a\\b",
        "{amount}:x=1",
    ] {
        let said = refusal(&json!([{"name": "noise", "options": {"alls": text}}]));
        assert!(said.contains("interdit dans un gabarit"), "{text}: {said}");
    }
}

#[test]
fn a_choice_value_or_switch_text_that_would_cut_the_graph_is_refused() {
    let mut written = grain_with(&json!([{"name": "noise", "options": {"alls": "{amount}"}}]));
    written["params"][1]["options"][0]["value"] = json!("t;movie=x");
    let said = serde_json::from_value::<EffectDef>(written)
        .map_or_else(|error| error.to_string(), |_| "acceptée".to_owned());
    assert!(said.contains("caractère « ; » interdit"), "{said}");
}

#[test]
fn a_slot_naming_no_parameter_is_refused() {
    let said = refusal(&json!([{"name": "noise", "options": {"alls": "{path}"}}]));
    assert!(said.contains("emplacement « {path} »"), "{said}");
}

#[test]
fn a_default_outside_its_bounds_is_refused() {
    let mut written = grain_with(&json!([{"name": "noise", "options": {}}]));
    written["params"][0]["default"] = json!(101);
    assert!(serde_json::from_value::<EffectDef>(written).is_err());
}

#[test]
fn the_book_refuses_an_unknown_effect_and_a_value_out_of_bounds() -> TestResult {
    let book = book()?;
    let fine = applied(&[("amount", EffectValue::Number(100))])?;
    assert_eq!(book.judge(&fine), Ok(()));
    let beyond = applied(&[("amount", EffectValue::Number(101))])?;
    let said = book.judge(&beyond).map_err(|refusal| refusal.to_string());
    assert_eq!(
        said,
        Err("effet « grain » : paramètre « amount » : un entier de 0 à 100".to_owned())
    );
    let unknown = ExtensionEffect {
        extension: EffectToken::new("absente")?,
        ..fine
    };
    assert!(matches!(
        book.judge(&unknown),
        Err(EffectRefusal::Unknown { .. })
    ));
    let wrong = applied(&[("texture", EffectValue::Choice(EffectToken::new("coarse")?))])?;
    assert!(book.judge(&wrong).is_err());
    Ok(())
}
