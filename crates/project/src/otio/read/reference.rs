//! Ce qu'une référence média désigne : un fichier, rien, ou un générateur.
//!
//! Les trois schémas que notre export écrit — `ExternalReference.1`,
//! `MissingReference.1`, `GeneratorReference.1` — et eux seuls. Un quatrième
//! nom ne se devine pas : l'`ImageSequenceReference.1` d'une suite d'images
//! part dans `dropped` avec son schéma, et le clip se lit sans média plutôt
//! qu'avec un média inventé (SV-332 le portera).
//!
//! Un seul type lit les champs des trois schémas, et la discrimination se
//! fait après, sur le nom du schéma : `serde` ne sait pas dire *où* dans le
//! document un champ manque, et un `target_url` absent doit nommer sa place
//! ([`Error::OtioField`]). Rien n'est `untagged` : chaque objet est jugé sur
//! l'`OTIO_SCHEMA` qu'il déclare, jamais sur la forme qu'il se trouve avoir.
//!
//! Ce qui n'est pas porté, et pourquoi :
//!
//! - `available_image_bounds`, le cadre d'image que la bibliothèque de
//!   référence ajoute, et les `parameters` d'un générateur : nommés dans
//!   `dropped` quand ils portent une valeur (`dropped.rs`) ;
//! - `name`, ici comme sur le clip : **le montage n'a pas de nom de clip** —
//!   `svarog_timeline::Clip` n'en porte pas —, et notre export l'écrit d'après
//!   le média (`otio/track.rs`). Il n'y a donc rien où le mettre. Il n'est pas
//!   nommé dans `dropped` pour autant, et c'est un arbitrage : l'export en
//!   écrit un sur **chaque** clip, si bien qu'une entrée par clip tomberait sur
//!   un aller-retour de nos propres fichiers et noierait les vraies pertes
//!   (règle de `dropped.rs`). Le `A001_C003.mov` d'un fichier tiers est donc
//!   perdu sans un mot, et le porter demande un champ au domaine ;
//! - `available_range` d'un `MissingReference.1` : sans média, l'étendue
//!   disponible ne décrit rien.
//!
//! [`Error::OtioField`]: crate::error::Error::OtioField

use serde::Deserialize;
use serde_json::Value;

use super::dropped::{self, Dropped};
use super::schema::Schema;
use super::time::TimeRange;
use crate::error::Error;

/// La plus haute version des trois schémas de référence que cette lecture
/// lit. La bibliothèque de référence ne les monte pas : mesuré, elle réécrit
/// nos `Clip.1` en `Clip.2` mais laisse leurs références en `.1`.
const READ_VERSION: u32 = 1;

/// Une référence média lue : les champs des trois schémas, avant que son
/// `OTIO_SCHEMA` ne dise lesquels comptent.
#[derive(Debug, Deserialize)]
pub(super) struct Reference {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: String,
    available_range: Option<TimeRange>,
    target_url: Option<String>,
    generator_kind: Option<String>,
    #[serde(default)]
    parameters: Value,
    #[serde(default)]
    available_image_bounds: Value,
}

/// Ce qu'un clip joue, tel que le montage peut le porter.
#[derive(Debug)]
pub(super) enum Source<'a> {
    /// Un fichier, par l'URL que le fichier écrit, et l'étendue que le média
    /// déclare quand il en déclare une.
    File {
        /// `target_url`, tel quel : ce n'est pas encore un chemin.
        url: &'a str,
        /// `available_range`, absent d'une référence que notre export écrit
        /// d'un média dont il ne connaît pas la durée.
        available: Option<&'a TimeRange>,
    },
    /// Une image produite, pas lue, nommée par son générateur —
    /// `svarog.text` pour un calque de ce logiciel.
    Generator {
        /// `generator_kind`.
        kind: &'a str,
    },
    /// Aucun média nommé : un `MissingReference.1`, que le fichier écrit
    /// exprès, ou une référence d'un schéma que cette lecture ne connaît pas
    /// et qui part alors dans `dropped`.
    Nothing,
}

impl Reference {
    /// Le schéma déclaré, pour le nommer dans `dropped` sans le relire.
    pub(super) fn schema(&self) -> &str {
        &self.schema
    }

    /// Ce que cette référence désigne, lue à `at` dans le document.
    ///
    /// # Errors
    ///
    /// [`Error::OtioField`] si l'`OTIO_SCHEMA` n'est pas `Nom.version`, si un
    /// `ExternalReference.1` n'a pas de `target_url` ou un
    /// `GeneratorReference.1` pas de `generator_kind` ;
    /// [`Error::OtioSchemaTooNew`] si l'un des trois schémas se dit d'une
    /// version plus récente que celle qui est lue.
    pub(super) fn source(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Source<'_>, Error> {
        let schema = Schema::read(&self.schema, at)?;
        let known = matches!(
            schema.name,
            "ExternalReference" | "MissingReference" | "GeneratorReference"
        );
        if !known {
            dropped.push(Dropped::reference(at, &self.schema));
            return Ok(Source::Nothing);
        }
        schema.at_most(READ_VERSION, at)?;
        dropped::note_if_set(
            at,
            "available_image_bounds",
            &self.available_image_bounds,
            dropped,
        );
        match schema.name {
            "ExternalReference" => self.file(at),
            "GeneratorReference" => self.generator(at, dropped),
            // `MissingReference.1` : le fichier dit lui-même qu'il ne nomme
            // aucun média, et c'est ce que notre export écrit des trois
            // clips-média de `fixtures::multitrack()`.
            _ => Ok(Source::Nothing),
        }
    }

    /// Le fichier que la référence nomme.
    fn file(&self, at: &str) -> Result<Source<'_>, Error> {
        let url = self
            .target_url
            .as_deref()
            .ok_or_else(|| super::field_refusal(at, "champ « target_url » manquant"))?;
        Ok(Source::File {
            url,
            available: self.available_range.as_ref(),
        })
    }

    /// Le générateur que la référence nomme.
    fn generator(&self, at: &str, dropped: &mut Vec<Dropped>) -> Result<Source<'_>, Error> {
        let kind = self
            .generator_kind
            .as_deref()
            .ok_or_else(|| super::field_refusal(at, "champ « generator_kind » manquant"))?;
        dropped::note_if_set(at, "parameters", &self.parameters, dropped);
        Ok(Source::Generator { kind })
    }
}

#[cfg(test)]
mod tests;
