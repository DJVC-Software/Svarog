//! La lecture d'une étiquette de langue à la frontière (ADR 0007) : une
//! chaîne BCP 47 du sous-ensemble que le domaine admet.
//!
//! Le domaine seul lit l'étiquette, par sa propre grammaire —
//! `langue[-écriture][-région]` — et la rend dans sa graphie
//! conventionnelle : `"SR-latn"` et `"sr-Latn"` sont deux écritures d'une
//! même valeur, donc une de trop. La casse est donc corrigée, pas refusée,
//! et deux outils qui nomment la même piste la nomment de la même façon.
//!
//! Écrit ici et non chez l'outil qui la lit, comme `ids.rs` pour les
//! identifiants : `subtitles_set`, `subtitles_get` et `render_start`
//! désignent tous une piste par sa langue, et une seconde grammaire chez
//! l'un des trois finirait par diverger des autres. Le nom du paramètre,
//! lui, change d'un outil à l'autre, et c'est l'appelant qui le donne :
//! `details.parameter` doit nommer le champ que l'agent a écrit, pas un
//! champ homonyme d'un autre outil.

use serde_json::{Value, json};
use svarog_project::LanguageTag;

use crate::error::adapter::INVALID_LANGUAGE;
use crate::error::{ToolError, tool_error};

/// L'étiquette qu'écrit `text`, sous le nom de paramètre `parameter`.
///
/// Le message est celui du domaine, qui dit ce que la chaîne n'est pas ;
/// le code appartient à l'adaptateur, la langue étant un paramètre que le
/// schéma déclare `string` et qu'il ne sait pas valider.
///
/// # Errors
///
/// `invalid_language` si `text` n'est pas une étiquette du sous-ensemble
/// admis, avec le nom du paramètre fautif en détails.
pub(crate) fn read(text: &str, parameter: &'static str) -> Result<LanguageTag, ToolError> {
    serde_json::from_value(Value::String(text.to_owned())).map_err(|refusal| {
        tool_error(INVALID_LANGUAGE, refusal.to_string())
            .with_details(json!({ "parameter": parameter }))
    })
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    /// La casse est corrigée par le domaine, et le nom du paramètre est
    /// celui qu'on donne : c'est tout ce que cette porte promet.
    ///
    /// La mutation : nommer `"language"` en dur dans les détails. Le refus
    /// d'un `subtitle_language` de `render_start` désignerait alors un
    /// champ que son schéma n'a pas, et l'agent corrigerait ailleurs.
    #[test]
    fn a_tag_is_read_in_its_conventional_spelling_and_a_refusal_names_its_parameter()
    -> Result<(), Box<dyn StdError>> {
        let corrected = read("SR-latn-rs", "language");
        assert_eq!(
            corrected.as_ref().map(LanguageTag::as_str),
            Ok("sr-Latn-RS"),
            "{corrected:?}"
        );
        let refused = read("sr_Latn", "subtitle_language")
            .err()
            .ok_or("un tiret bas n'est pas un séparateur d'étiquette")?;
        assert_eq!(refused.code, INVALID_LANGUAGE);
        assert_eq!(
            refused.details,
            Some(json!({ "parameter": "subtitle_language" }))
        );
        Ok(())
    }
}
