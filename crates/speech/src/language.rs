//! Étiquette de langue BCP 47, validée : `fr`, `sr-Latn`, `en-US`.
//!
//! Le sous-ensemble admis est `langue[-écriture][-région]` (RFC 5646
//! § 2.2.1 à § 2.2.4) : une langue ISO 639 de deux ou trois lettres, une
//! écriture ISO 15924 de quatre lettres, une région ISO 3166-1 de deux
//! lettres ou M.49 de trois chiffres, dans cet ordre. Ni « extlang », ni
//! variante, ni extension, ni usage privé : aucun moteur de parole n'en lit,
//! et `xx-YY-zz` est refusé plutôt que deviné.
//!
//! La casse est corrigée, pas refusée. RFC 5646 § 2.1.1 déclare les
//! étiquettes insensibles à la casse et recommande une seule graphie —
//! langue en minuscules, écriture en capitale initiale, région en majuscules
//! — que ce type garde : `SR-latn-rs` et `sr-Latn-RS` sont une même valeur,
//! égale et hachée pareil, écrite `sr-Latn-RS`. C'est l'inverse du choix de
//! `timeline` pour `"num/den"`, où une valeur n'a qu'une écriture admise :
//! là, l'écriture est celle du domaine ; ici, elle vient d'un humain, d'un
//! fichier de configuration ou d'un moteur, et chacun a la sienne.
//!
//! Une étiquette en raffine une autre quand elle garde ce que l'autre dit
//! ([`LanguageTag::refines`], `refine.rs`) : c'est ainsi qu'un catalogue
//! de voix répond à une langue demandée.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::Error;

mod refine;

/// Étiquette `langue[-écriture][-région]`, dans sa graphie conventionnelle.
///
/// Sérialisée, c'est la chaîne `"sr-Latn-RS"` ; relue, elle est validée et
/// remise en forme par [`LanguageTag::parse`].
///
/// Ordonnée par sa graphie conventionnelle, ce qui en fait une clé de
/// carte triée : deux écritures d'une même étiquette — `SR-latn` et
/// `sr-Latn` — portent le même texte, donc le même rang, et un index par
/// langue s'écrit dans un ordre qui ne dépend pas de ses insertions.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(extend("pattern" = r"^[A-Za-z]{2,3}(-[A-Za-z]{4})?(-([A-Za-z]{2}|[0-9]{3}))?$")))]
pub struct LanguageTag(String);

impl LanguageTag {
    /// Valide `text` et le met dans la graphie conventionnelle.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidLanguageTag`] si `text` n'est pas
    /// `langue[-écriture][-région]`.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let invalid = || Error::InvalidLanguageTag {
            text: text.to_owned(),
        };
        let mut subtags = text.split('-');
        let language = subtags
            .next()
            .filter(|subtag| is_language(subtag))
            .ok_or_else(invalid)?;
        let mut tag = language.to_ascii_lowercase();
        let mut next = subtags.next();
        if let Some(script) = next.filter(|subtag| is_script(subtag)) {
            tag.push('-');
            tag.push_str(&titlecase(script));
            next = subtags.next();
        }
        if let Some(region) = next.filter(|subtag| is_region(subtag)) {
            tag.push('-');
            tag.push_str(&region.to_ascii_uppercase());
            next = subtags.next();
        }
        // Ce qui reste — variante, extension, usage privé, ou un sous-tag qui
        // n'est ni écriture ni région — sort du sous-ensemble admis.
        if next.is_some() {
            return Err(invalid());
        }
        Ok(Self(tag))
    }

    /// Langue, en minuscules : `sr` pour `sr-Latn-RS`.
    #[must_use]
    pub fn language(&self) -> &str {
        self.0
            .split_once('-')
            .map_or(&self.0, |(language, _)| language)
    }

    /// Écriture, en capitale initiale : `Latn` pour `sr-Latn-RS` ; `None`
    /// si l'étiquette n'en porte pas.
    #[must_use]
    pub fn script(&self) -> Option<&str> {
        // Seule une écriture a quatre caractères : une langue en a deux ou
        // trois, une région aussi.
        self.0.split('-').nth(1).filter(|subtag| subtag.len() == 4)
    }

    /// Région, en majuscules : `RS` pour `sr-Latn-RS`, `419` pour `es-419` ;
    /// `None` si l'étiquette n'en porte pas.
    #[must_use]
    pub fn region(&self) -> Option<&str> {
        self.0
            .rsplit_once('-')
            .map(|(_, last)| last)
            .filter(|subtag| subtag.len() != 4)
    }

    /// L'étiquette entière : `sr-Latn-RS`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Langue ISO 639 : deux ou trois lettres.
fn is_language(subtag: &str) -> bool {
    matches!(subtag.len(), 2 | 3) && subtag.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// Écriture ISO 15924 : quatre lettres.
fn is_script(subtag: &str) -> bool {
    subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// Région : deux lettres ISO 3166-1, ou trois chiffres M.49 (`419`,
/// l'Amérique latine).
fn is_region(subtag: &str) -> bool {
    match subtag.len() {
        2 => subtag.bytes().all(|byte| byte.is_ascii_alphabetic()),
        3 => subtag.bytes().all(|byte| byte.is_ascii_digit()),
        _ => false,
    }
}

/// `latn` → `Latn` : capitale initiale, le reste en minuscules.
fn titlecase(subtag: &str) -> String {
    subtag
        .char_indices()
        .map(|(index, letter)| {
            if index == 0 {
                letter.to_ascii_uppercase()
            } else {
                letter.to_ascii_lowercase()
            }
        })
        .collect()
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for LanguageTag {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        Self::parse(text)
    }
}

impl TryFrom<String> for LanguageTag {
    type Error = Error;

    fn try_from(text: String) -> Result<Self, Error> {
        Self::parse(&text)
    }
}

impl From<LanguageTag> for String {
    fn from(tag: LanguageTag) -> Self {
        tag.0
    }
}

#[cfg(test)]
mod tests;
