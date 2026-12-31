//! Le message d'un refus du service, dans la forme qu'il documente.
//!
//! Le service décrit un refus dans un JSON `{"detail": …}` : un objet avec
//! `message` et `status` pour ses propres refus (voix inconnue, quota), une
//! liste de `{loc, msg, type}` pour un corps mal formé (422), parfois une
//! chaîne. Sans cette forme, le transport garde le début du corps.

use serde_json::Value;

/// Le message que le service met dans `detail`, s'il y est.
pub(super) fn detail(body: &[u8]) -> Option<String> {
    let json = serde_json::from_slice::<Value>(body).ok()?;
    let message = match &json["detail"] {
        Value::Object(fields) => fields.get("message"),
        Value::Array(items) => items.first().and_then(|item| item.get("msg")),
        detail @ Value::String(_) => Some(detail),
        _ => None,
    };
    message.and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_is_read_from_an_object_a_list_or_a_string() {
        let object = br#"{"detail":{"status":"voice_not_found","message":"Voix inconnue"}}"#;
        assert_eq!(detail(object).as_deref(), Some("Voix inconnue"));
        let list = br#"{"detail":[{"loc":["body","text"],"msg":"field required","type":"x"}]}"#;
        assert_eq!(detail(list).as_deref(), Some("field required"));
        assert_eq!(
            detail(br#"{"detail":"Not Found"}"#).as_deref(),
            Some("Not Found")
        );
    }

    #[test]
    fn without_the_documented_shape_there_is_no_message() {
        assert_eq!(detail(b"  <html>panne</html>\n"), None);
        assert_eq!(detail(br#"{"error":"autre"}"#), None);
        assert_eq!(detail(br#"{"detail":42}"#), None);
        assert_eq!(detail(b""), None);
    }
}
