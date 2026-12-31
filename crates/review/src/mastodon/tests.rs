//! Mastodon sur le faux serveur (`web/fake.rs`), qui rejoue les réponses
//! que la documentation de l'API donne (lue le 25/12/2026) : succès,
//! jeton refusé, quota, média trop gros. Aucune requête ne sort du poste.

mod post;
mod read;

use std::sync::Arc;
use std::time::Duration;

use svarog_platform::secret::SecretString;

use super::Mastodon;
use crate::web::Web;
use crate::web::fake::Fake;

/// Le jeton des épreuves : il n'ouvre rien ailleurs.
pub(super) const TOKEN: &str = "jeton-epreuve";

/// `verify_credentials`, d'après l'exemple de la documentation.
pub(super) const ME: &str = r#"{
  "id": "14715",
  "username": "trwnh",
  "acct": "trwnh",
  "display_name": "infinite love ⴳ",
  "avatar": "https://files.mastodon.social/accounts/avatars/000/014/715/original/34aa222f4ae2e0a9.png",
  "followers_count": 821,
  "url": "https://mastodon.social/@trwnh"
}"#;

/// Le faux serveur, le connecteur qui le joint sans attendre, et la clé.
pub(super) async fn served() -> std::io::Result<(Fake, Mastodon, SecretString)> {
    let fake = Fake::start().await?;
    let mastodon = Mastodon::pausing(Arc::new(Web::new()), Duration::ZERO);
    let key = SecretString::new(format!("{TOKEN}@{}", fake.address));
    Ok((fake, mastodon, key))
}
