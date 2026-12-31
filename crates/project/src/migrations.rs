//! Les migrations de schéma (ADR 0005) : ce qui amène un fichier d'un
//! schéma passé à la forme du schéma courant, une étape par incrément, sur
//! la valeur JSON brute, avant que rien ne soit typé.
//!
//! Le schéma changera ; chaque changement est une [`Migration`] écrite et
//! testée, jamais un « on verra ». Une migration lit le schéma `from` et
//! écrit le suivant, `to == from + 1` — deux changements de forme font deux
//! migrations —, et ne touche pas à `schema_version` : la chaîne l'écrit
//! après chaque étape, pour qu'une valeur migrée ne porte jamais la version
//! d'une forme qu'elle n'a plus. La chaîne, [`CHAIN`], va du premier schéma
//! au courant sans trou ni saut ; un test le garde, et une montée de
//! [`CURRENT_SCHEMA`](crate::CURRENT_SCHEMA) sans sa migration le fait
//! échouer, comme une montée sans la fixture du nouveau schéma dans
//! `tests/fixtures/` (`tests/migrations.rs` en exige une par schéma, du
//! premier au courant). Elle porte aujourd'hui deux étapes : celle du
//! schéma 2 (`subtitles.rs`, SV-147), l'index des pistes de sous-titres,
//! vide, posé sur un fichier qui n'en avait pas ; celle du schéma 3
//! (`generated.rs`, SV-512), la table des médias générés, vide. Sa mécanique, elle, se prouve
//! sur des migrations d'essai qui n'existent que dans les tests
//! (`samples.rs`) : une vraie étape est écrite pour un schéma donné, et
//! elle ne sait pas jouer les cas qu'un garde-fou doit voir tomber.
//!
//! Le lecteur (`format.rs`) la joue après avoir jugé la version, seule — un
//! fichier trop récent ou d'avant le premier schéma est refusé avant qu'une
//! migration ne le voie — et avant de typer : une migration ne connaît pas
//! les types d'aujourd'hui, elle connaît deux formes écrites. Sans étape à
//! jouer, il ne passe pas par la valeur brute : le texte se type tel quel.

use serde_json::Value;

use crate::error::Error;

mod generated;
#[cfg(test)]
pub(crate) mod samples;
mod subtitles;
#[cfg(test)]
mod tests;

/// La clé que la chaîne réécrit après chaque étape : celle que le lecteur
/// a jugée avant de la jouer.
const SCHEMA_VERSION: &str = "schema_version";

/// Ce qui amène une valeur du schéma [`from`](Migration::from) au schéma
/// [`to`](Migration::to), `to == from + 1`.
///
/// La valeur reçue est un objet à la racine, au schéma `from` ; celle
/// rendue a la forme du schéma `to`, `schema_version` exceptée, que la
/// chaîne écrit. Les schémas sont des méthodes, pas des constantes
/// associées : la chaîne tient ses migrations derrière `dyn Migration`.
pub(crate) trait Migration {
    /// Le schéma que la migration lit.
    fn from(&self) -> u32;

    /// Le schéma qu'elle écrit : `from + 1`.
    fn to(&self) -> u32;

    /// La valeur au schéma `to`, `schema_version` exceptée.
    ///
    /// # Errors
    ///
    /// [`Error::Migration`] si la valeur n'a pas la forme du schéma `from` :
    /// ce que la migration devait transformer manque, ou n'a pas le type
    /// attendu.
    fn apply(&self, value: Value) -> Result<Value, Error>;
}

/// La chaîne des migrations, du premier schéma au courant, une par
/// incrément et dans l'ordre.
pub(crate) const CHAIN: &[&dyn Migration] = &[&subtitles::AddSubtitles, &generated::AddGenerated];

/// Les étapes de `chain` devant une valeur au schéma `from` : chacune à
/// partir de `from`, dans l'ordre de la chaîne. Aucune si `from` est au
/// bout de la chaîne ou au-delà.
fn ahead<'a>(
    chain: &'a [&'a dyn Migration],
    from: u32,
) -> impl Iterator<Item = &'a dyn Migration> + 'a {
    chain
        .iter()
        .copied()
        .filter(move |step| step.from() >= from)
}

/// `chain` a-t-elle une étape à jouer sur une valeur au schéma `from` ?
/// Sans étape, le lecteur type le texte sans passer par la valeur brute.
pub(crate) fn pending(chain: &[&dyn Migration], from: u32) -> bool {
    ahead(chain, from).next().is_some()
}

/// `value`, lue au schéma `from`, amenée au bout de `chain` : chaque étape
/// à partir de `from`, dans l'ordre, puis `schema_version` à la version
/// qu'elle écrit. Rien n'est touché si `from` est au bout de la chaîne ou
/// au-delà.
///
/// `from` est déjà jugé par le lecteur : au moins le premier schéma, au
/// plus le courant.
///
/// # Errors
///
/// Ce qu'une étape rend ; la chaîne s'arrête là.
pub(crate) fn migrate(
    mut value: Value,
    from: u32,
    chain: &[&dyn Migration],
) -> Result<Value, Error> {
    for step in ahead(chain, from) {
        value = step.apply(value)?;
        stamp(&mut value, step.to());
    }
    Ok(value)
}

/// `schema_version` à `version`, à la racine. Une étape qui ne rend pas un
/// objet n'a rien où l'écrire ; le typage le refusera.
fn stamp(value: &mut Value, version: u32) {
    if let Value::Object(fields) = value {
        fields.insert(SCHEMA_VERSION.to_owned(), Value::from(version));
    }
}
