//! Le formulaire d'un outil d'extension, tiré de son schéma JSON (SV-408).
//!
//! **Les types simples ont leur champ** : texte, nombre, entier, case,
//! liste pour une énumération de chaînes. Le reste — objet, tableau — se
//! tape en JSON : un formulaire complet de JSON Schema serait un chantier
//! à lui seul, et l'outil qui en a besoin reste appelable.
//!
//! **`svarog` n'est pas un champ** : la fenêtre le remplit à chaque appel
//! (`extension/session.rs`), et l'écrase si l'extension l'a déclaré.

use std::collections::BTreeMap;

use egui::{Checkbox, ComboBox, Response, RichText, TextEdit, Ui};
use serde_json::{Map, Number, Value};

use crate::extension::KEY;
use crate::window::style::MUTED;

/// Ce qu'un champ accepte.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Text,
    Number,
    Integer,
    Flag,
    Choice(Vec<String>),
    Json,
}

/// Un paramètre de l'outil.
#[derive(Debug, Clone)]
pub(super) struct Field {
    name: String,
    label: String,
    hint: String,
    kind: Kind,
    required: bool,
    default: Option<Value>,
}

/// Le texte tapé de chaque champ, par nom ; une case y est `"true"` ou
/// `"false"`.
pub(super) type Values = BTreeMap<String, String>;

/// Les champs du schéma `schema`, dans l'ordre `order` où l'extension
/// déclare ses propriétés ; celles qu'il ne nomme pas viennent après, par
/// nom, dans l'ordre de `schema`.
pub(super) fn fields(schema: &Map<String, Value>, order: &[String]) -> Vec<Field> {
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut fields: Vec<Field> = properties
        .iter()
        .filter(|(name, _)| name.as_str() != KEY)
        .map(|(name, property)| Field {
            name: name.clone(),
            label: text(property, "title").unwrap_or_else(|| name.clone()),
            hint: text(property, "description").unwrap_or_default(),
            kind: kind(property),
            required: required.contains(&name.as_str()),
            default: property
                .get("default")
                .filter(|value| !value.is_null())
                .cloned(),
        })
        .collect();
    // Un tri stable : ce que `order` ne nomme pas garde l'ordre des noms.
    fields.sort_by_key(|field| {
        order
            .iter()
            .position(|name| *name == field.name)
            .unwrap_or(usize::MAX)
    });
    fields
}

fn text(property: &Value, key: &str) -> Option<String> {
    property.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Le genre de `property` ; une option (`anyOf` avec `null`) prend celui
/// de sa variante non nulle.
fn kind(property: &Value) -> Kind {
    if let Some(choices) = property.get("enum").and_then(Value::as_array) {
        let words: Option<Vec<String>> = choices
            .iter()
            .map(|choice| choice.as_str().map(str::to_owned))
            .collect();
        return words.map_or(Kind::Json, Kind::Choice);
    }
    let variant = property
        .get("anyOf")
        .and_then(Value::as_array)
        .and_then(|variants| {
            variants
                .iter()
                .find(|variant| variant.get("type") != Some(&Value::from("null")))
        });
    if let Some(variant) = variant {
        return kind(variant);
    }
    match property.get("type").and_then(Value::as_str) {
        Some("string") => Kind::Text,
        Some("number") => Kind::Number,
        Some("integer") => Kind::Integer,
        Some("boolean") => Kind::Flag,
        _ => Kind::Json,
    }
}

/// Les valeurs de départ : le défaut du schéma, ou rien.
pub(super) fn initial(fields: &[Field]) -> Values {
    fields
        .iter()
        .map(|field| {
            let shown = match &field.default {
                Some(Value::String(word)) => word.clone(),
                // Virgule décimale, comme tout nombre de la fenêtre (guide
                // de design, § 4).
                Some(Value::Number(number)) if field.kind == Kind::Number => {
                    number.to_string().replace('.', ",")
                }
                Some(value) => value.to_string(),
                None if field.kind == Kind::Flag => "false".to_owned(),
                None => String::new(),
            };
            (field.name.clone(), shown)
        })
        .collect()
}

/// Dessine les champs de `fields` sur `values`.
pub(super) fn draw(ui: &mut Ui, id: &str, fields: &[Field], values: &mut Values) {
    for field in fields {
        let value = values.entry(field.name.clone()).or_default();
        let mark = if field.required { " *" } else { "" };
        let label = ui.label(RichText::new(format!("{}{mark}", field.label)).size(12.0));
        // Le champ se nomme par son libellé : un lecteur d'écran le dit,
        // et une épreuve le trouve.
        input(ui, (id, field), value).labelled_by(label.id);
        if !field.hint.is_empty() {
            ui.label(RichText::new(&field.hint).size(11.0).color(MUTED));
        }
        ui.add_space(4.0);
    }
}

fn input(ui: &mut Ui, (id, field): (&str, &Field), value: &mut String) -> Response {
    match &field.kind {
        Kind::Flag => {
            let mut on = value == "true";
            let response = ui.add(Checkbox::without_text(&mut on));
            *value = on.to_string();
            response
        }
        Kind::Choice(choices) => {
            ComboBox::from_id_salt((id, &field.name))
                .selected_text(value.as_str())
                .show_ui(ui, |ui| {
                    for choice in choices {
                        ui.selectable_value(value, choice.clone(), choice);
                    }
                })
                .response
        }
        Kind::Json => ui.add(TextEdit::multiline(value).code_editor().desired_rows(2)),
        Kind::Text | Kind::Number | Kind::Integer => {
            ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY))
        }
    }
}

/// Les arguments de l'appel, ou ce qui ne va pas, champ nommé. Un champ
/// laissé vide et facultatif n'est pas envoyé : l'extension prend son
/// défaut.
pub(super) fn arguments(fields: &[Field], values: &Values) -> Result<Map<String, Value>, String> {
    let mut arguments = Map::new();
    for field in fields {
        let typed = values.get(&field.name).map_or("", String::as_str).trim();
        if typed.is_empty() {
            if field.required {
                return Err(format!("« {} » est requis", field.label));
            }
            continue;
        }
        let value = parsed(&field.kind, typed)
            .ok_or_else(|| format!("« {} » : valeur illisible", field.label))?;
        arguments.insert(field.name.clone(), value);
    }
    Ok(arguments)
}

fn parsed(kind: &Kind, typed: &str) -> Option<Value> {
    match kind {
        Kind::Text | Kind::Choice(_) => Some(Value::from(typed)),
        Kind::Flag => Some(Value::from(typed == "true")),
        Kind::Integer => typed.parse::<i64>().ok().map(Value::from),
        // La virgule comme le point, comme la Durée de Générer (SV-546).
        Kind::Number => typed
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number),
        Kind::Json => serde_json::from_str(typed).ok(),
    }
}
