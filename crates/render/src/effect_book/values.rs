//! Les valeurs d'un effet posé, jugées contre sa définition (le serveur,
//! à la frontière) ou écrites dans sa chaîne de filtres (le compilateur).
//!
//! **Le compilateur ne refuse rien** : une valeur qui ne va plus au
//! manifeste — l'extension a changé ses bornes depuis — prend le défaut
//! du paramètre, et un paramètre inconnu est ignoré. Un projet s'ouvre et
//! se rend toujours ; c'est l'écriture qui juge (`judge`).

use std::collections::BTreeMap;

use svarog_timeline::{EffectToken, EffectValue};

use super::definition::EffectDef;
use super::param::{Param, Shape};
use super::template::Piece;

/// Un filtre écrit : son nom et ses options remplies.
pub(crate) type Written = (String, Vec<(String, String)>);

/// Pourquoi une valeur est refusée.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValueError {
    /// Aucun paramètre de ce nom.
    #[error("paramètre « {0} » inconnu de l'effet")]
    Unknown(String),
    /// Une valeur d'une autre nature, hors bornes, ou un choix inconnu.
    #[error("paramètre « {name} » : {expected}")]
    Mismatch {
        /// Le paramètre.
        name: String,
        /// Ce qu'il attend, en clair.
        expected: String,
    },
}

impl EffectDef {
    /// Juge `values` : chaque nom est un paramètre, chaque valeur de sa
    /// nature et dans ses bornes.
    ///
    /// # Errors
    ///
    /// [`ValueError`] pour la première valeur refusée, son paramètre nommé.
    pub fn judge(&self, values: &BTreeMap<EffectToken, EffectValue>) -> Result<(), ValueError> {
        for (name, value) in values {
            let param = self
                .params
                .iter()
                .find(|param| param.name == *name)
                .ok_or_else(|| ValueError::Unknown(name.to_string()))?;
            if !fits(&param.shape, value) {
                return Err(ValueError::Mismatch {
                    name: name.to_string(),
                    expected: expected(&param.shape),
                });
            }
        }
        Ok(())
    }

    /// La chaîne de filtres, chaque emplacement rempli de la valeur
    /// donnée si elle va, du défaut sinon ; vide si un fichier du paquet
    /// n'a pas été résolu (`file.rs`) : l'effet n'est alors pas rendu.
    pub(crate) fn chain(&self, values: &BTreeMap<EffectToken, EffectValue>) -> Vec<Written> {
        let rendered: Option<BTreeMap<&str, String>> = self
            .params
            .iter()
            .map(|param| {
                let text = rendered(param, values.get(&param.name))?;
                Some((param.name.as_str(), text))
            })
            .collect();
        let Some(rendered) = rendered else {
            return Vec::new();
        };
        self.filters
            .iter()
            .map(|filter| {
                let options = filter.options.iter().map(|(key, template)| {
                    let text = template.0.iter().fold(String::new(), |mut text, piece| {
                        match piece {
                            Piece::Fixed(fixed) => text.push_str(fixed),
                            Piece::Slot(name) => text
                                .push_str(rendered.get(name.as_str()).map_or("", String::as_str)),
                        }
                        text
                    });
                    (key.clone(), text)
                });
                (filter.name.clone(), options.collect())
            })
            .collect()
    }
}

/// Vrai si `value` est de la nature de `shape` et dans ses bornes.
fn fits(shape: &Shape, value: &EffectValue) -> bool {
    match (shape, value) {
        (Shape::Number { min, max, .. }, EffectValue::Number(number)) => {
            (*min..=*max).contains(number)
        }
        (Shape::Switch { .. }, EffectValue::Switch(_))
        | (Shape::Color { .. }, EffectValue::Color(_)) => true,
        (Shape::Choice { options, .. }, EffectValue::Choice(id)) => {
            options.iter().any(|choice| choice.id == *id)
        }
        (Shape::File { options, .. }, EffectValue::Choice(id)) => {
            options.iter().any(|file| file.id == *id)
        }
        _ => false,
    }
}

/// Ce que `shape` attend, en clair.
fn expected(shape: &Shape) -> String {
    match shape {
        Shape::Number { min, max, .. } => format!("un entier de {min} à {max}"),
        Shape::Switch { .. } => "true ou false".to_owned(),
        Shape::Color { .. } => "une couleur #rrggbb".to_owned(),
        Shape::Choice { options, .. } => {
            let ids: Vec<&str> = options.iter().map(|choice| choice.id.as_str()).collect();
            format!("l'un de {}", ids.join(", "))
        }
        Shape::File { options, .. } => {
            let ids: Vec<&str> = options.iter().map(|file| file.id.as_str()).collect();
            format!("l'un de {}", ids.join(", "))
        }
    }
}

/// Ce que `param` écrit dans le filtre pour `given`, ou pour son défaut
/// si `given` manque ou ne va pas ; `None` pour un fichier non résolu.
fn rendered(param: &Param, given: Option<&EffectValue>) -> Option<String> {
    let given = given.filter(|value| fits(&param.shape, value));
    match &param.shape {
        Shape::Number { default, scale, .. } => {
            let number = match given {
                Some(EffectValue::Number(number)) => *number,
                _ => *default,
            };
            Some(decimal(number, *scale))
        }
        Shape::Switch { default, on, off } => {
            let lit = match given {
                Some(EffectValue::Switch(lit)) => *lit,
                _ => *default,
            };
            Some(if lit { on.clone() } else { off.clone() })
        }
        Shape::Color { default } => {
            let color = match given {
                Some(EffectValue::Color(color)) => *color,
                _ => *default,
            };
            Some(format!("0x{:02x}{:02x}{:02x}", color.r, color.g, color.b))
        }
        Shape::Choice { default, options } => {
            let id = match given {
                Some(EffectValue::Choice(id)) => id,
                _ => default,
            };
            let chosen = options.iter().find(|choice| choice.id == *id);
            Some(chosen.map_or_else(String::new, |choice| choice.value.clone()))
        }
        Shape::File { default, options } => {
            let id = match given {
                Some(EffectValue::Choice(id)) => id,
                _ => default,
            };
            let chosen = options.iter().find(|file| file.id == *id)?;
            chosen.resolved.clone()
        }
    }
}

/// `number ÷ scale` en décimal exact : `scale` est 1, 10, 100 ou 1000.
fn decimal(number: i32, scale: u32) -> String {
    let digits = scale.ilog10() as usize;
    if digits == 0 {
        return number.to_string();
    }
    let sign = if number < 0 { "-" } else { "" };
    let magnitude = number.unsigned_abs();
    let (whole, part) = (magnitude / scale, magnitude % scale);
    format!("{sign}{whole}.{part:0digits$}")
}

#[cfg(test)]
mod tests {
    use super::decimal;

    #[test]
    fn a_scaled_number_is_written_as_an_exact_decimal() {
        assert_eq!(decimal(40, 100), "0.40");
        assert_eq!(decimal(-5, 10), "-0.5");
        assert_eq!(decimal(1234, 1000), "1.234");
        assert_eq!(decimal(-7, 1), "-7");
    }
}
