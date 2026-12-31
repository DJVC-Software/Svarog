//! Upload-Post sur le faux serveur (`web/fake.rs`), qui rejoue les
//! réponses que sa documentation donne (lue le 26/12/2026) : succès, clé
//! refusée, limite du mois, réseau fermé à l'offre gratuite. Aucune
//! requête ne sort du poste.

mod post;
mod read;

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::UploadPost;
use crate::buffer::Account;
use crate::web::Web;
use crate::web::fake::Fake;

/// La clé des épreuves : elle n'ouvre rien ailleurs.
pub(super) const KEY: &str = "cle-epreuve";

/// `GET /api/uploadposts/users`, d'après l'exemple de la documentation :
/// un profil relié à Facebook et Instagram, un autre dont `TikTok` n'est
/// pas fini de relier.
pub(super) const USERS: &str = r#"{
  "limit": 2, "plan": "default",
  "profiles": [
    {"created_at": "2025-04-02T17:44:33.229755",
     "social_accounts": {
       "facebook": {"display_name": "FB User", "social_images": "url_to_fb_image"},
       "instagram": {"display_name": "IG User", "handle": "ig_user", "username": "17841400000000001",
                     "social_images": "url_to_ig_image"},
       "x": {"display_name": "Le X", "handle": "lex", "reauth_required": true}},
     "username": "your_platform_user_id_1", "display_name": "Acme Corp"},
    {"created_at": "Fri, 02 May 2025 21:43:14 GMT",
     "social_accounts": {"tiktok": ""},
     "username": "your_platform_user_id_2", "display_name": null}
  ],
  "success": true
}"#;

/// Le compte `platform` du premier profil, tel que le roster le rend.
pub(super) fn account(platform: &str, network: &str) -> Account {
    Account {
        id: format!("uploadpost:your_platform_user_id_1:{platform}"),
        network: network.into(),
        ..Account::default()
    }
}

/// Le faux serveur, le connecteur qui le joint, et la clé.
pub(super) async fn served() -> std::io::Result<(Fake, UploadPost, SecretString)> {
    let fake = Fake::start().await?;
    let upload = UploadPost::at(Arc::new(Web::new()), &fake.address);
    Ok((fake, upload, SecretString::new(KEY)))
}
