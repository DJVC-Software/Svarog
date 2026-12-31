//! Un effet d'extension tel que son manifeste le décrit (SV-510) : son
//! identifiant, son titre, la nature du flux qu'il travaille, ses
//! paramètres, et la chaîne de filtres qui le rend. Jugé entier au
//! chargement : un effet construit est un effet qu'on peut rendre.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use svarog_timeline::EffectToken;

use super::filters::{allowed, key_allowed};
use super::param::{Param, ParamError};
use super::template::{Template, TemplateError};

/// Le plus long titre admis.
const TITLE_MAX: usize = 80;
/// Le plus de paramètres admis.
const PARAMS_MAX: usize = 12;
/// Le plus de filtres admis dans une chaîne.
const FILTERS_MAX: usize = 8;
/// Le plus d'options admises sur un filtre.
const OPTIONS_MAX: usize = 16;

/// La nature du flux qu'un effet travaille.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectKind {
    /// L'image.
    Video,
    /// Le son.
    Audio,
}

/// Un filtre de la chaîne, ses options en gabarits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Filter {
    pub(super) name: String,
    pub(super) options: Vec<(String, Template)>,
}

/// Un effet jugé.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Written")]
pub struct EffectDef {
    /// Son identifiant dans le manifeste.
    pub id: EffectToken,
    /// Son nom affiché.
    pub title: String,
    /// Le flux qu'il travaille.
    pub kind: EffectKind,
    /// Ses paramètres, dans l'ordre de l'inspecteur.
    pub params: Vec<Param>,
    pub(super) filters: Vec<Filter>,
}

/// Pourquoi un effet est refusé : ce que Réglages montre.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DefinitionError {
    /// Le titre est vide ou trop long.
    #[error("effet « {0} » : titre vide ou de plus de 80 caractères")]
    Title(String),
    /// Trop de paramètres, ou deux du même nom.
    #[error("effet « {0} » : au plus 12 paramètres, aux noms distincts")]
    Params(String),
    /// Un paramètre refusé.
    #[error("effet « {effect} » : {source}")]
    Param {
        /// L'effet.
        effect: String,
        /// Le refus du paramètre.
        source: ParamError,
    },
    /// Aucun filtre, ou trop.
    #[error("effet « {0} » : de 1 à 8 filtres")]
    Filters(String),
    /// Un filtre hors de la liste blanche de sa nature.
    #[error("effet « {effect} » : le filtre « {filter} » n'est pas admis")]
    Filter {
        /// L'effet.
        effect: String,
        /// Le filtre refusé.
        filter: String,
    },
    /// Un nom d'option refusé, ou trop d'options.
    #[error("effet « {effect} » : option « {option} » refusée")]
    Option {
        /// L'effet.
        effect: String,
        /// L'option refusée.
        option: String,
    },
    /// Le gabarit d'une option refusé.
    #[error("effet « {effect} », option « {option} » : {source}")]
    Template {
        /// L'effet.
        effect: String,
        /// L'option.
        option: String,
        /// Le refus du gabarit.
        source: TemplateError,
    },
}

/// Ce que le manifeste écrit d'un effet.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: EffectToken,
    title: String,
    kind: EffectKind,
    #[serde(default)]
    params: Vec<Param>,
    filters: Vec<WrittenFilter>,
}

/// Ce que le manifeste écrit d'un filtre.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenFilter {
    name: String,
    #[serde(default)]
    options: BTreeMap<String, String>,
}

impl TryFrom<Written> for EffectDef {
    type Error = DefinitionError;

    fn try_from(written: Written) -> Result<Self, DefinitionError> {
        let effect = written.id.to_string();
        let title = &written.title;
        if title.trim().is_empty() || title.chars().count() > TITLE_MAX {
            return Err(DefinitionError::Title(effect));
        }
        let names: BTreeSet<&str> = written.params.iter().map(|p| p.name.as_str()).collect();
        if written.params.len() > PARAMS_MAX || names.len() != written.params.len() {
            return Err(DefinitionError::Params(effect));
        }
        if written.filters.is_empty() || written.filters.len() > FILTERS_MAX {
            return Err(DefinitionError::Filters(effect));
        }
        let filters = written
            .filters
            .into_iter()
            .map(|filter| judged(filter, (&effect, written.kind), &names))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            id: written.id,
            title: written.title,
            kind: written.kind,
            params: written.params,
            filters,
        })
    }
}

/// Le filtre `written` de l'effet `effect`, de nature `kind`, ses
/// emplacements pris parmi `names`.
fn judged(
    written: WrittenFilter,
    (effect, kind): (&str, EffectKind),
    names: &BTreeSet<&str>,
) -> Result<Filter, DefinitionError> {
    if !allowed(kind, &written.name) {
        return Err(DefinitionError::Filter {
            effect: effect.to_owned(),
            filter: written.name,
        });
    }
    let refused = |option: &str| DefinitionError::Option {
        effect: effect.to_owned(),
        option: option.to_owned(),
    };
    if written.options.len() > OPTIONS_MAX {
        return Err(refused(&written.name));
    }
    let mut options = Vec::with_capacity(written.options.len());
    for (key, text) in written.options {
        if !key_allowed(&key) {
            return Err(refused(&key));
        }
        let template =
            Template::parse(&text, names).map_err(|source| DefinitionError::Template {
                effect: effect.to_owned(),
                option: key.clone(),
                source,
            })?;
        options.push((key, template));
    }
    Ok(Filter {
        name: written.name,
        options,
    })
}
