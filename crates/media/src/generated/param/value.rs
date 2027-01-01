//! Une valeur jugée contre le genre de son paramètre, sous sa seule
//! écriture (voir `param.rs`).

use std::path::Path;

use serde_json::Value;
use svarog_timeline::Rgba;

use super::ParamKind;

/// `value` jugée contre `kind`, sous sa seule écriture.
pub(super) fn judge(kind: &ParamKind, value: &Value) -> Result<Value, String> {
    match kind {
        ParamKind::Number { min, max, step } => {
            let number = value.as_f64().ok_or("un nombre est attendu")?;
            if !(*min..=*max).contains(&number) {
                return Err(format!("{number} hors de {min} à {max}"));
            }
            if let Some(step) = step {
                let steps = (number - min) / step;
                if (steps - steps.round()).abs() > 1e-9 {
                    return Err(format!("{number} hors du pas de {step} depuis {min}"));
                }
            }
            Ok(written(number))
        }
        ParamKind::Bool => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| "vrai ou faux est attendu".to_owned()),
        ParamKind::Color => color(value),
        ParamKind::Text { max_length } => {
            let text = value.as_str().ok_or("un texte est attendu")?;
            if text.chars().count() > *max_length || text.contains('\0') {
                return Err(format!(
                    "au plus {max_length} caractères, sans caractère nul"
                ));
            }
            Ok(Value::String(text.to_owned()))
        }
        ParamKind::Choice { choices } => match value.as_str() {
            Some(text) if choices.iter().any(|choice| choice == text) => Ok(value.clone()),
            _ => Err(format!("l'un de : {}", choices.join(", "))),
        },
        ParamKind::File { extensions } => file(extensions, value),
    }
}

/// La valeur de départ d'un genre qui en a une sans que le manifeste la
/// dise : faux, le texte vide, le premier choix.
pub(super) fn fallback(kind: &ParamKind) -> Option<Value> {
    match kind {
        ParamKind::Bool => Some(Value::Bool(false)),
        ParamKind::Text { .. } => Some(Value::String(String::new())),
        ParamKind::Choice { choices } => choices.first().cloned().map(Value::String),
        ParamKind::Number { .. } | ParamKind::Color | ParamKind::File { .. } => None,
    }
}

/// Un nombre sous son écriture : sans décimale s'il est entier.
fn written(number: f64) -> Value {
    // Un entier que `f64` représente exactement s'écrit sans `.0` : sous
    // 2^53, la conversion est exacte, et c'est ce qu'on vérifie.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "la valeur est entière et sous 2^53, la conversion est exacte"
    )]
    let whole = number as i64;
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        Value::from(whole)
    } else {
        Value::from(number)
    }
}

fn color(value: &Value) -> Result<Value, String> {
    let text = value.as_str().ok_or("une couleur #rrggbb est attendue")?;
    // `#rrggbb` reçoit une opacité pleine : une couleur n'a qu'une
    // écriture, celle des calques (`svarog_timeline::Rgba`).
    let full = if text.len() == 7 {
        format!("{text}ff")
    } else {
        text.to_owned()
    };
    let parsed: Rgba = full
        .parse()
        .map_err(|_| format!("« {text} » : #rrggbb ou #rrggbbaa"))?;
    Ok(Value::String(parsed.to_string()))
}

fn file(extensions: &[String], value: &Value) -> Result<Value, String> {
    let Some(text) = value.as_str() else {
        return match value {
            Value::Null => Ok(Value::Null),
            _ => Err("un chemin de fichier est attendu".into()),
        };
    };
    let path = Path::new(text);
    let extension = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase());
    // Un chemin relatif l'est au dossier du projet (SV-518, `anchor.rs`) :
    // il n'en sort pas, et ce qu'il désigne est jugé sous les racines
    // une fois résolu.
    if !path.is_absolute() && !super::super::anchor::stays_inside(path) {
        return Err(
            "un chemin absolu, ou relatif au dossier du projet sans « .. », est attendu".into(),
        );
    }
    match extension {
        Some(ext) if extensions.contains(&ext) => Ok(Value::String(text.to_owned())),
        _ => Err(format!("un fichier .{}", extensions.join(", ."))),
    }
}
