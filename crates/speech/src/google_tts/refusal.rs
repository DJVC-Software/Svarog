//! Le message d'un refus du service, dans la forme qu'il documente.
//!
//! Google décrit un refus dans un JSON `{"error": {"code", "message",
//! "status"}}` : `message` dit ce qui est refusé (voix inconnue, vitesse
//! hors bornes, clé mal formée — celle-ci en 400, pas en 401), `status`
//! le nomme (`INVALID_ARGUMENT`, `RESOURCE_EXHAUSTED`). Le message est
//! gardé ; sans cette forme, le transport garde le début du corps.

use serde_json::Value;

/// Le message que le service met dans `error.message`, s'il y est.
pub(super) fn detail(body: &[u8]) -> Option<String> {
    let json = serde_json::from_slice::<Value>(body).ok()?;
    json["error"]["message"].as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_is_read_from_the_error_object() {
        let refused = br#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#;
        assert_eq!(
            detail(refused).as_deref(),
            Some("API key not valid. Please pass a valid API key.")
        );
    }

    #[test]
    fn without_the_documented_shape_there_is_no_message() {
        assert_eq!(detail(b"<html>panne</html>"), None);
        assert_eq!(detail(br#"{"detail":"autre"}"#), None);
        assert_eq!(detail(br#"{"error":"plat"}"#), None);
        assert_eq!(detail(br#"{"error":{"message":42}}"#), None);
        assert_eq!(detail(b""), None);
    }
}
