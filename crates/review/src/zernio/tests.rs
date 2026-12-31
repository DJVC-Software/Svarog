//! Zernio sur le faux serveur (`web/fake.rs`), qui rejoue les réponses que
//! sa spécification `OpenAPI` donne en exemple (lue le 26/12/2026) : succès,
//! clé refusée, quota, paiement manquant. Aucune requête ne sort du poste.

mod post;
mod read;

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::Zernio;
use crate::web::Web;
use crate::web::fake::Fake;

/// La clé des épreuves : elle n'ouvre rien ailleurs.
pub(super) const KEY: &str = "sk_epreuve";

/// `GET /accounts`, d'après l'exemple de la spécification, et un compte
/// créé en passant (`isEnabled: false`) qui ne se publie pas.
pub(super) const ACCOUNTS: &str = r#"{"data": [
  {"id": "64e1f0a9e2b5af0012ab34cd", "platform": "twitter", "profileId": "64f0a1b2c3d4e5f6a7b8c9d0",
   "platformUserId": "1234567890", "username": "acme", "displayName": "Acme",
   "profilePicture": "https://pbs.twimg.com/profile_images/1234567890/acme.jpg",
   "profileUrl": "https://x.com/acme", "status": "connected", "parkedAt": null,
   "platformStatus": "active", "parentAccountId": null, "isActive": true,
   "needsReconnection": false, "tokenExpiresAt": "2026-12-11T10:00:00.000Z", "isEnabled": true,
   "managedByZernio": false, "requestedScopeAreas": null, "oauthAppId": null,
   "rateLimitedUntil": null, "createdAt": "2026-10-01T09:00:00.000Z",
   "updatedAt": "2026-12-03T16:42:10.000Z"},
  {"id": "64e1f0a9e2b5af0012ab34ce", "platform": "facebook", "username": "acme-ads",
   "displayName": null, "profilePicture": null, "status": "connected",
   "needsReconnection": false, "isEnabled": false}
], "pagination": {"nextCursor": null, "hasMore": false}}"#;

/// L'erreur de Zernio, dans la forme de son schéma `Error`.
pub(super) fn error(code: &str, message: &str) -> String {
    format!(
        r#"{{"error": {{"code": "{code}", "type": "invalid_request", "message": "{message}",
        "param": null, "issues": [], "requestId": "req_1", "retryable": false,
        "docUrl": "https://docs.zernio.com/errors"}}}}"#
    )
}

/// Le faux serveur, le connecteur qui le joint, et la clé.
pub(super) async fn served() -> std::io::Result<(Fake, Zernio, SecretString)> {
    let fake = Fake::start().await?;
    let zernio = Zernio::at(Arc::new(Web::new()), &fake.address);
    Ok((fake, zernio, SecretString::new(KEY)))
}
