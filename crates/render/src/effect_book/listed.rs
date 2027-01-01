//! Les options d'un paramètre `choice` ou `file`, telles que le manifeste
//! les écrit : `value` pour un choix, le texte que le filtre reçoit ;
//! `path` pour un fichier du paquet (SV-541), que Svarog résout lui-même.

use serde::Deserialize;
use svarog_timeline::EffectToken;

use super::file::{FileChoice, shaped};
use super::param::{Choice, ParamError, Shape, TITLE_MAX, written_text};

/// Le plus de choix admis pour un paramètre.
const CHOICES_MAX: usize = 12;

/// Ce que le manifeste écrit d'un choix ou d'un fichier : `value` pour
/// l'un, `path` pour l'autre.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WrittenOption {
    id: EffectToken,
    title: String,
    value: Option<String>,
    path: Option<String>,
}

/// Des options jugées : de 1 à 12 aux identifiants distincts, `default`
/// parmi elles, chaque titre non vide et borné.
fn listed(default: &EffectToken, options: &[WrittenOption], name: &str) -> Result<(), ParamError> {
    let mut ids: Vec<&EffectToken> = options.iter().map(|option| &option.id).collect();
    ids.sort();
    ids.dedup();
    let distinct = ids.len() == options.len() && (1..=CHOICES_MAX).contains(&ids.len());
    if !distinct || !ids.contains(&default) {
        return Err(ParamError::Choices(name.to_owned()));
    }
    let titled = |option: &WrittenOption| {
        !option.title.trim().is_empty() && option.title.chars().count() <= TITLE_MAX
    };
    if !options.iter().all(titled) {
        return Err(ParamError::Title(name.to_owned()));
    }
    Ok(())
}

/// Un choix jugé : chaque option écrit une `value` admise, aucun `path`.
pub(super) fn chosen(
    default: EffectToken,
    options: Vec<WrittenOption>,
    name: &str,
) -> Result<Shape, ParamError> {
    listed(&default, &options, name)?;
    let mut choices = Vec::with_capacity(options.len());
    for option in options {
        let (Some(value), None) = (option.value, option.path) else {
            return Err(ParamError::Path(name.to_owned()));
        };
        written_text(&value, name)?;
        choices.push(Choice {
            id: option.id,
            title: option.title,
            value,
        });
    }
    Ok(Shape::Choice {
        default,
        options: choices,
    })
}

/// Un fichier jugé : chaque option écrit un `path` relatif au paquet,
/// aucune `value` ; encore à résoudre (`file.rs`).
pub(super) fn filed(
    default: EffectToken,
    options: Vec<WrittenOption>,
    name: &str,
) -> Result<Shape, ParamError> {
    listed(&default, &options, name)?;
    let mut files = Vec::with_capacity(options.len());
    for option in options {
        let (None, Some(path)) = (option.value, option.path) else {
            return Err(ParamError::Path(name.to_owned()));
        };
        if !shaped(&path) {
            return Err(ParamError::Path(name.to_owned()));
        }
        files.push(FileChoice {
            id: option.id,
            title: option.title,
            path,
            resolved: None,
        });
    }
    Ok(Shape::File {
        default,
        options: files,
    })
}
