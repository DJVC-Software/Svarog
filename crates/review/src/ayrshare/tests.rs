//! Ayrshare sur le faux serveur (`web/fake.rs`), qui rejoue les réponses
//! que sa documentation donne (lue le 26/12/2026) : succès, clé refusée,
//! limite de requêtes, réseau non relié, historique vide. Aucune requête
//! ne sort du poste.

mod post;
mod read;

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::Ayrshare;
use crate::buffer::Account;
use crate::web::Web;
use crate::web::fake::Fake;

/// La clé des épreuves : elle n'ouvre rien ailleurs.
pub(super) const KEY: &str = "CLE-EPREUVE";

/// `GET /user`, d'après l'exemple de la documentation, réduit à Facebook
/// et aux deux comptes Instagram d'un même profil.
pub(super) const USER: &str = r#"{
  "accounts": [
    {"linkedAccountId": "x7QmA2bC9dEfG4hJkL1n", "displayName": "Ayrshare",
     "externalId": "106638148652329", "platform": "facebook"},
    {"linkedAccountId": "p3RtU8vWx1YzA5bC7dEf", "displayName": "ayrshare",
     "externalId": "17841400000000001", "platform": "instagram"},
    {"linkedAccountId": "k9LmN2oPq4RsT6uV8wXy", "displayName": "ayrshare_labs",
     "externalId": "17841400000000002", "platform": "instagram"}
  ],
  "activeSocialAccounts": ["facebook", "instagram"],
  "displayNames": [
    {"created": "2022-11-14T16:18:49.110Z", "displayName": "Ayrshare", "id": "106638148652329",
     "platform": "facebook", "profileUrl": "https://www.facebook.com/ayrshare",
     "userImage": "https://img.ayrshare.com/ndfdfJ239s/social/facebook.jpeg"},
    {"created": "2022-11-09T20:36:58.659Z", "displayName": "Ayrshare", "id": "17841400000000001",
     "platform": "instagram", "profileUrl": "https://www.instagram.com/ayrshare",
     "userImage": "https://img.ayrshare.com/ndfdfJ239s/social/instagram.jpeg",
     "username": "ayrshare"}
  ],
  "email": "createur@example.com",
  "monthlyPostCount": 49,
  "monthlyPostQuota": 500
}"#;

/// Un compte `platform` d'Ayrshare, de `linked` s'il est dit.
pub(super) fn account(platform: &str, linked: Option<&str>) -> Account {
    let id = linked.map_or_else(
        || format!("ayrshare:{platform}"),
        |linked| format!("ayrshare:{platform}:{linked}"),
    );
    Account {
        id,
        network: platform.into(),
        ..Account::default()
    }
}

/// Le faux serveur, le connecteur qui le joint, et la clé.
pub(super) async fn served() -> std::io::Result<(Fake, Ayrshare, SecretString)> {
    let fake = Fake::start().await?;
    let ayrshare = Ayrshare::at(Arc::new(Web::new()), &fake.address);
    Ok((fake, ayrshare, SecretString::new(KEY)))
}
