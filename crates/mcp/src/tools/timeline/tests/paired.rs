//! La règle des temps appariés de l'ADR 0007 § Temps, cherchée dans
//! toute une réponse : un temps rationnel porte son `_display`, un
//! `_display` son rationnel, et un rapport n'en porte aucun.

use serde_json::{Map, Value};

/// Les champs qui portent un rapport et non un temps : une cadence, une
/// vitesse et les deux fractions de la position d'un calque (SV-423)
/// s'écrivent `"num/den"` seulement, sans `_display` (ADR 0007 § Temps).
const RATIOS: [&str; 4] = ["frame_rate", "speed", "x", "y"];

/// Les champs de temps d'une réponse qui n'ont pas leur paire : un
/// rationnel sans son `_display`, un `_display` sans son rationnel ; et un
/// rapport qui en aurait un.
pub(super) fn unpaired_times(response: &Value) -> Vec<String> {
    let mut unpaired = Vec::new();
    walk(response, &mut unpaired);
    unpaired
}

fn walk(value: &Value, unpaired: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                if is_unpaired(name, field, fields) {
                    unpaired.push(name.clone());
                }
                walk(field, unpaired);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, unpaired);
            }
        }
        _ => {}
    }
}

/// Le champ `name` de `fields`, s'il manque à la règle de l'ADR 0007 : un
/// temps sans sa paire, ou un rapport écrit comme un temps.
fn is_unpaired(name: &str, field: &Value, fields: &Map<String, Value>) -> bool {
    if let Some(base) = name.strip_suffix("_display") {
        return !fields.contains_key(base) || RATIOS.contains(&base);
    }
    is_rational(field)
        && !RATIOS.contains(&name)
        && !fields.contains_key(&format!("{name}_display"))
}

/// `"num/den"` : la forme que le domaine écrit d'un temps.
fn is_rational(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        text.split_once('/')
            .is_some_and(|(num, den)| num.parse::<i64>().is_ok() && den.parse::<u32>().is_ok())
    })
}
