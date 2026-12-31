//! Les mots dans une réponse, au moins de tokens possible : des tableaux
//! parallèles et non un objet par mot, comme les temps de `beats` — une
//! clé par mot doublerait la réponse. Chaque instant s'écrit deux fois
//! (ADR 0007), `starts` à recopier et `starts_display` à lire ; la
//! confiance au centième, ce qu'un agent compare ; le texte sans l'espace
//! que whisper met devant chaque mot.

use serde_json::{Map, Value, json};
use svarog_speech::Word;
use svarog_timeline::{Ratio, Timecode};

use crate::tools::media::column;

/// `words` en colonnes dans `answer` : `words` (leur nombre), `text`,
/// `starts`, `ends` et leurs `_display`, `confidence`.
pub(in crate::tools) fn columns(answer: &mut Map<String, Value>, words: &[Word]) {
    answer.insert("words".to_owned(), json!(words.len()));
    answer.insert(
        "text".to_owned(),
        words.iter().map(|word| json!(word.text.trim())).collect(),
    );
    let starts: Vec<Timecode> = words.iter().map(|word| word.range.start()).collect();
    let ends: Vec<Timecode> = words.iter().map(|word| word.range.end()).collect();
    column(answer, "starts", starts.iter());
    column(answer, "ends", ends.iter());
    answer.insert(
        "confidence".to_owned(),
        words
            .iter()
            .map(|word| hundredths(word.confidence.get()))
            .collect(),
    );
}

/// Une confiance au centième.
#[expect(clippy::cast_precision_loss, reason = "une valeur affichée")]
fn hundredths(ratio: Ratio) -> Value {
    let hundredths =
        (ratio.num() * 100 + i64::from(ratio.den().get()) / 2) / i64::from(ratio.den().get());
    json!(hundredths as f64 / 100.0)
}
