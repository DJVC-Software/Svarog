//! La valeur d'une option de filtre écrite par une extension : un gabarit
//! fait de texte fixe et d'emplacements `{nom}`, que les valeurs typées
//! d'un paramètre remplissent au rendu.
//!
//! **Le texte fixe est jugé au chargement**, caractère par caractère, sur
//! une liste blanche : lettres et chiffres ASCII, `.` `_` `+` `-` `*` `/`
//! `(` `)` `@` `|` `,`. Ce qui découpe un graphe (`;` `[` `]`), ce qui
//! sépare ou échappe une option (`:` `=` `'` `\`), les blancs et tout le
//! reste refusent le gabarit. L'écriture du graphe (`graph/escape.rs`)
//! échappe encore chaque valeur : la liste blanche est une deuxième
//! garde, pas la seule.

use std::collections::BTreeSet;

/// Le plus long gabarit admis.
const TEMPLATE_MAX: usize = 200;

/// Les caractères admis hors des emplacements, en plus de `[A-Za-z0-9]`.
const ALLOWED: &[char] = &['.', '_', '+', '-', '*', '/', '(', ')', '@', '|', ','];

/// Un morceau de gabarit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Piece {
    /// Du texte écrit tel quel.
    Fixed(String),
    /// La valeur rendue du paramètre de ce nom.
    Slot(String),
}

/// Un gabarit jugé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Template(pub(super) Vec<Piece>);

/// Pourquoi un gabarit est refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    /// Vide ou plus long que 200 caractères.
    #[error("gabarit vide ou de plus de 200 caractères")]
    Length,
    /// Un caractère hors de la liste blanche.
    #[error("caractère « {0} » interdit dans un gabarit")]
    Forbidden(char),
    /// Une accolade ouverte sans fermer, ou fermée sans ouvrir.
    #[error("accolade sans sa paire dans un gabarit")]
    Brace,
    /// Un emplacement qui ne nomme aucun paramètre de l'effet.
    #[error("emplacement « {{{0}}} » : aucun paramètre de ce nom")]
    UnknownSlot(String),
}

impl Template {
    /// Le gabarit `text`, ses emplacements pris parmi `params`.
    pub(super) fn parse(text: &str, params: &BTreeSet<&str>) -> Result<Self, TemplateError> {
        if text.is_empty() || text.chars().count() > TEMPLATE_MAX {
            return Err(TemplateError::Length);
        }
        let mut pieces = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find(['{', '}']) {
            if rest[open..].starts_with('}') {
                return Err(TemplateError::Brace);
            }
            push_fixed(&mut pieces, &rest[..open])?;
            let after = &rest[open + 1..];
            let close = after.find('}').ok_or(TemplateError::Brace)?;
            let name = &after[..close];
            if !params.contains(name) {
                return Err(TemplateError::UnknownSlot(name.to_owned()));
            }
            pieces.push(Piece::Slot(name.to_owned()));
            rest = &after[close + 1..];
        }
        push_fixed(&mut pieces, rest)?;
        Ok(Self(pieces))
    }
}

/// Juge un texte fixe : chaque caractère dans la liste blanche.
///
/// # Errors
///
/// [`TemplateError::Forbidden`] au premier caractère hors liste.
pub(super) fn fixed(text: &str) -> Result<(), TemplateError> {
    match text
        .chars()
        .find(|c| !c.is_ascii_alphanumeric() && !ALLOWED.contains(c))
    {
        Some(c) => Err(TemplateError::Forbidden(c)),
        None => Ok(()),
    }
}

/// Range `text` en texte fixe s'il n'est pas vide, une fois jugé.
fn push_fixed(pieces: &mut Vec<Piece>, text: &str) -> Result<(), TemplateError> {
    fixed(text)?;
    if !text.is_empty() {
        pieces.push(Piece::Fixed(text.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> BTreeSet<&'static str> {
        BTreeSet::from(["amount", "tint"])
    }

    #[test]
    fn a_template_is_cut_into_fixed_text_and_slots() -> Result<(), TemplateError> {
        let read = Template::parse("{tint}@0.5*{amount}", &names())?;
        let expected = vec![
            Piece::Slot("tint".into()),
            Piece::Fixed("@0.5*".into()),
            Piece::Slot("amount".into()),
        ];
        assert_eq!(read.0, expected);
        Ok(())
    }

    #[test]
    fn a_graph_or_option_separator_in_a_template_is_refused() {
        for (text, c) in [
            ("1;movie=x", ';'),
            ("1[v9]", '['),
            ("1]", ']'),
            ("a:b", ':'),
            ("a=b", '='),
            ("it's", '\''),
            ("a\\b", '\\'),
            ("a b", ' '),
            ("a\nb", '\n'),
            ("%{pts}", '%'),
        ] {
            let read = Template::parse(text, &names());
            assert_eq!(read, Err(TemplateError::Forbidden(c)), "{text:?}");
        }
    }

    #[test]
    fn an_unknown_or_unclosed_slot_is_refused() {
        let unknown = Template::parse("{file}", &names());
        assert_eq!(unknown, Err(TemplateError::UnknownSlot("file".into())));
        assert_eq!(
            Template::parse("{amount", &names()),
            Err(TemplateError::Brace)
        );
        assert_eq!(
            Template::parse("amount}", &names()),
            Err(TemplateError::Brace)
        );
        assert_eq!(Template::parse("", &names()), Err(TemplateError::Length));
    }
}
