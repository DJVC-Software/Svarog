//! L'enveloppe GraphQL (SV-370) : la requête et ses variables en JSON, et
//! la réponse, dont on lit `data`, ou la première de ses `errors`.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::port::BufferError;

/// La plus longue réponse lue : cinquante posts et leurs compteurs tiennent
/// en quelques dizaines de kilo-octets.
pub(crate) const MAX_REPLY: usize = 4 << 20;

/// Le corps de `query` avec `variables`.
pub(crate) fn body(query: &str, variables: &Value) -> Vec<u8> {
    json!({ "query": query, "variables": variables })
        .to_string()
        .into_bytes()
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    data: Option<Value>,
    #[serde(default)]
    errors: Option<Vec<Message>>,
}

/// Le `data` de la réponse `bytes`, dans la forme `T`.
///
/// # Errors
///
/// [`BufferError::Refused`] si Buffer y dit une erreur GraphQL,
/// [`BufferError::Unreadable`] si elle est trop longue ou mal formée.
pub(crate) fn data<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, BufferError> {
    if bytes.len() > MAX_REPLY {
        return Err(BufferError::Unreadable("réponse trop longue".into()));
    }
    let unreadable = |error: serde_json::Error| BufferError::Unreadable(error.to_string());
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(unreadable)?;
    if let Some(error) = envelope.errors.and_then(|errors| errors.into_iter().next()) {
        return Err(BufferError::Refused(error.message));
    }
    serde_json::from_value(envelope.data.unwrap_or(Value::Null)).map_err(unreadable)
}
