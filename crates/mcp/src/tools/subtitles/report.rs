//! Ce que les deux outils rendent d'une piste de sous-titres.
//!
//! **Les mêmes champs des deux côtés**, `srt` et `languages` exceptés :
//! `subtitles_set` dit ce qu'il vient d'attacher et ce que le projet porte
//! désormais, `subtitles_get` dit la piste et son texte. Un mode ou un
//! style qui changerait de forme d'un outil à l'autre serait deux formes à
//! lire.
//!
//! **Le mode et le style s'écrivent dans les mots de l'outil**, pas dans
//! ceux du domaine : une énumération est une chaîne `snake_case` (ADR
//! 0007), et `Sidecar` est le nom d'une variante Rust. L'agent recopie
//! donc `mode` d'une réponse dans un paramètre sans conversion.
//!
//! **Aucun chemin ne sort d'ici.** Le `.srt` attaché vit à un chemin
//! dérivé de celui du projet (`svarog_project`, `io/sibling.rs`) : l'agent
//! nomme une langue, jamais un fichier, et il n'a donc rien à apprendre du
//! disque du serveur.

use serde_json::{Value, json};
use svarog_project::{LanguageTag, SubtitleMode, SubtitleStyle, SubtitleTrack};

use crate::tools::text_layer::preset_name;

use super::{heights, karaoke};

/// Ce que `subtitles_set` rend : la piste attachée, et toutes les langues
/// que le projet porte désormais.
///
/// Les langues, parce que c'est le seul état que l'attache change et que
/// l'agent ne peut pas deviner : une langue de plus, ou la même remplacée.
/// L'état du projet reste par ailleurs une ressource (ADR 0007), pas une
/// réponse d'outil.
pub(super) fn attached(
    language: &LanguageTag,
    track: &SubtitleTrack,
    languages: &[&LanguageTag],
) -> Value {
    let mut fields = piste(language, track);
    fields.insert(
        "languages".to_owned(),
        Value::Array(
            languages
                .iter()
                .map(|tag| Value::String(tag.as_str().to_owned()))
                .collect(),
        ),
    );
    Value::Object(fields)
}

/// Ce que `subtitles_get` rend : la piste, et son texte tel qu'il a été
/// attaché — octet pour octet, jamais renormalisé.
pub(super) fn read(language: &LanguageTag, track: &SubtitleTrack, srt: &str) -> Value {
    let mut fields = piste(language, track);
    fields.insert("srt".to_owned(), Value::String(srt.to_owned()));
    Value::Object(fields)
}

/// Ce que [`read`] pèserait, en octets d'UTF-8 sérialisé.
///
/// Formée pour être mesurée, puis jetée : c'est la seule façon de compter
/// ce que l'agent recevra vraiment — l'échappement des fins de ligne, la
/// marque d'ordre d'octets, l'étiquette et les trois champs du style
/// compris. Une borne calculée sur le seul texte se tromperait de l'exacte
/// quantité que l'enveloppe ajoute, et c'est elle qui décide du cas limite.
pub(super) fn size(language: &LanguageTag, track: &SubtitleTrack, srt: &str) -> usize {
    read(language, track, srt).to_string().len()
}

/// La piste elle-même : sa langue, son mode, et son style quand elle en a
/// un.
///
/// `style` est toujours là, à `null` sous `sidecar` : un champ qui
/// apparaît et disparaît est un champ que l'agent teste deux fois
/// (`tools/render/report.rs`).
fn piste(language: &LanguageTag, track: &SubtitleTrack) -> serde_json::Map<String, Value> {
    let (mode, style) = match &track.mode {
        SubtitleMode::Sidecar => ("sidecar", Value::Null),
        SubtitleMode::BurnIn { style } => ("burn_in", written(style)),
    };
    let mut fields = serde_json::Map::new();
    fields.insert("language".to_owned(), json!(language.as_str()));
    fields.insert("mode".to_owned(), json!(mode));
    fields.insert("style".to_owned(), style);
    fields
}

/// Le style tel que l'agent l'a donné, et tel qu'il le redonnerait ; le
/// modèle à `null` quand il n'y en a pas (SV-423).
fn written(style: &SubtitleStyle) -> Value {
    json!({
        "font": style.font,
        "size": style.size.get(),
        "margin": style.margin,
        "preset": style.preset.map(preset_name),
        "karaoke": style.karaoke.as_ref().map(karaoke::written),
        "positions": heights::written(&style.positions),
    })
}
