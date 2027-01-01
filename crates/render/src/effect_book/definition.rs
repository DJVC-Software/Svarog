//! Un effet d'extension tel que son manifeste le décrit (SV-510) : son
//! identifiant, son titre, la nature du flux qu'il travaille, ses
//! paramètres, et la chaîne de filtres qui le rend. Jugé entier au
//! chargement : un effet construit est un effet qu'on peut rendre.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use svarog_timeline::EffectToken;

use super::filters::{allowed, filed, key_allowed};
use super::param::{Param, ParamError, Shape};
use super::template::{Piece, Template, TemplateError};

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
    /// Un fichier du paquet hors de l'option de fichier de son filtre, ou
    /// un filtre qui lit un fichier sans lui ou avec une option de trop.
    #[error(
        "effet « {effect} », option « {option} » : un paramètre `file` remplit seul l'option de fichier de son filtre (`model` d'`arnndn`, qui n'admet que `mix` en plus)"
    )]
    File {
        /// L'effet.
        effect: String,
        /// L'option refusée, ou celle qui manque.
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
        let files: BTreeSet<&str> = written
            .params
            .iter()
            .filter(|param| matches!(param.shape, Shape::File { .. }))
            .map(|param| param.name.as_str())
            .collect();
        let filters = written
            .filters
            .into_iter()
            .map(|filter| judged(filter, (&effect, written.kind), &names, &files))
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
/// emplacements pris parmi `names`, dont `files` sont des fichiers du
/// paquet.
fn judged(
    written: WrittenFilter,
    (effect, kind): (&str, EffectKind),
    names: &BTreeSet<&str>,
    files: &BTreeSet<&str>,
) -> Result<Filter, DefinitionError> {
    admitted(&written, (effect, kind))?;
    let refused = |option: &str| DefinitionError::Option {
        effect: effect.to_owned(),
        option: option.to_owned(),
    };
    let filing = |option: &str| DefinitionError::File {
        effect: effect.to_owned(),
        option: option.to_owned(),
    };
    let reads = filed(&written.name);
    if let Some((option, _)) = reads.filter(|(option, _)| !written.options.contains_key(*option)) {
        return Err(filing(option));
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
        if !filed_fine(reads, &key, &template, files) {
            return Err(filing(&key));
        }
        options.push((key, template));
    }
    Ok(Filter {
        name: written.name,
        options,
    })
}

/// Le filtre `written` admis : dans la liste blanche de sa nature, et
/// sans trop d'options.
fn admitted(
    written: &WrittenFilter,
    (effect, kind): (&str, EffectKind),
) -> Result<(), DefinitionError> {
    if !allowed(kind, &written.name) {
        return Err(DefinitionError::Filter {
            effect: effect.to_owned(),
            filter: written.name.clone(),
        });
    }
    if written.options.len() > OPTIONS_MAX {
        return Err(DefinitionError::Option {
            effect: effect.to_owned(),
            option: written.name.clone(),
        });
    }
    Ok(())
}

/// Vrai si l'option `key`, au gabarit `template`, respecte les fichiers
/// du paquet : l'option de fichier d'un filtre qui en lit un (`reads`)
/// est un seul emplacement d'un paramètre de `files` ; toute autre option
/// n'en nomme aucun, et un tel filtre n'admet que ses options listées.
fn filed_fine(
    reads: Option<(&str, &[&str])>,
    key: &str,
    template: &Template,
    files: &BTreeSet<&str>,
) -> bool {
    let names_file =
        |piece: &Piece| matches!(piece, Piece::Slot(name) if files.contains(name.as_str()));
    match reads {
        Some((option, _)) if key == option => {
            matches!(template.0.as_slice(), [piece] if names_file(piece))
        }
        Some((_, others)) if !others.contains(&key) => false,
        _ => !template.0.iter().any(names_file),
    }
}
