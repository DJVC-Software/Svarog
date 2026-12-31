//! `YouTube` sur le faux serveur (`web/fake.rs`), qui rejoue les réponses
//! que la documentation de Google donne (lue le 25/12/2026) : jetons,
//! chaîne, vidéos, envoi résumable, consentement retiré, quota, fichier
//! trop gros. Aucune requête ne sort du poste, aucun vrai client OAuth.

mod consent;
mod read;
mod send;

use std::sync::Arc;

use svarog_platform::secret::SecretString;

use super::{Google, YouTube};
use crate::web::Web;
use crate::web::fake::{Fake, json};

/// Le client d'épreuve, son secret et son jeton de rafraîchissement.
pub(super) const KEY: &str = "123-abc.apps.googleusercontent.com:GOCSPX-epreuve:1//0g-jeton";
/// Le jeton d'accès que le faux Google rend.
pub(super) const ACCESS: &str = "ya29.epreuve";

/// `channels.list` de la chaîne du jeton.
pub(super) const CHANNEL: &str = r#"{"kind": "youtube#channelListResponse", "items": [{
  "id": "UC_x5XG1OV2P6uZZ5FSM9Ttw",
  "snippet": {"title": "DJVC", "customUrl": "@djvc",
    "thumbnails": {"default": {"url": "https://yt3.ggpht.com/a.jpg"}}},
  "statistics": {"subscriberCount": "1234", "viewCount": "56789"},
  "contentDetails": {"relatedPlaylists": {"uploads": "UU_x5XG1OV2P6uZZ5FSM9Ttw"}}
}]}"#;

/// Le faux Google, le connecteur qui le joint, la clé, et un jeton
/// d'accès prêt à être rendu.
pub(super) async fn served() -> std::io::Result<(Fake, YouTube, SecretString)> {
    let fake = Fake::start().await?;
    let base = &fake.address;
    let google = Google {
        consent: format!("{base}/auth"),
        token: format!("{base}/token"),
        api: format!("{base}/youtube/v3"),
        upload: format!("{base}/upload/youtube/v3"),
    };
    let granted =
        format!(r#"{{"access_token": "{ACCESS}", "expires_in": 3599, "token_type": "Bearer"}}"#);
    fake.route("POST", "/token", vec![json(200, &granted)]);
    let youtube = YouTube::new(Arc::new(Web::new()), google);
    Ok((fake, youtube, SecretString::new(KEY)))
}
