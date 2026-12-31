//! Zernio (ex-Late) derrière le port de Diffusion (SV-496) : une clé d'API
//! que l'utilisateur crée dans son tableau de bord, deux comptes gratuits.
//! Il sait tout ce que le port demande : les comptes reliés, publier ou
//! programmer (`scheduledFor`) avec les fichiers que le site Svarog sert,
//! la file, la suppression d'un post qui n'est pas parti, les chiffres des
//! publications et les abonnés.

use std::sync::Arc;

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;

use super::api::{Api, BASE};
use super::read::{self, ZERNIO, theirs};
use super::wire::Linked;
use crate::buffer::{Account, Post, rfc3339};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Roster,
};
use crate::publish::{Kind, Media, Queued};
use crate::web::{Ask, Web};

/// Son nom d'usage.
const NAME: &str = "Zernio";

/// Le connecteur Zernio.
pub(crate) struct Zernio {
    api: Api,
}

impl Zernio {
    /// Le connecteur, ses requêtes par `web`.
    pub(crate) fn new(web: Arc<Web>) -> Self {
        Self::at(web, BASE)
    }

    /// Le connecteur qui joint l'API sous `base`.
    pub(crate) fn at(web: Arc<Web>, base: &str) -> Self {
        Self {
            api: Api::new(web, base),
        }
    }
}

/// Un échec de Zernio.
fn failed(fault: Fault) -> ConnectorError {
    ConnectorError::new(NAME, fault)
}

/// La fiche : tout ce que le port demande.
fn card() -> Card {
    Card {
        id: ZERNIO.to_owned(),
        name: NAME.to_owned(),
        glyph: ('Z', [124, 92, 255]),
        key_page: "https://zernio.com/dashboard/api-keys".to_owned(),
        can: Capability::ALL.to_vec(),
        ..Card::default()
    }
}

/// Le corps de `POST /posts` pour `draft`.
fn body(draft: Draft<'_>) -> Result<Value, Fault> {
    let request = draft.request;
    let network = draft.account.network.as_str();
    let story = request.kind == Kind::Story;
    if story && !matches!(network, "instagram" | "facebook") {
        return Err(Fault::Refused(format!(
            "pas de story sur {}",
            draft.account.network
        )));
    }
    let media: Vec<Value> = draft
        .assets
        .iter()
        .map(|(media, url)| {
            let kind = if *media == Media::Video {
                "video"
            } else {
                "image"
            };
            json!({ "type": kind, "url": url })
        })
        .collect();
    let mut destination = json!({
        "platform": draft.account.network,
        "accountId": theirs(&draft.account.id),
    });
    if story {
        destination["platformOptions"] = json!({ "contentType": "story" });
    } else if request.ai && network == "youtube" {
        destination["platformOptions"] = json!({ "containsSyntheticMedia": true });
    }
    let mut body = json!({
        "content": request.caption,
        "mediaItems": media,
        "platforms": [destination],
    });
    match request.when {
        Some(when) => body["scheduledFor"] = json!(rfc3339(when)),
        None => body["publishNow"] = json!(true),
    }
    Ok(body)
}

/// Une clé d'idempotence neuve : Zernio l'exige sur `POST /posts`, et un
/// envoi répété après une coupure ne publie pas deux fois.
fn idempotency() -> Result<String, Fault> {
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|error| Fault::Unreachable(error.to_string()))?;
    let hex = |nibble: u8| char::from_digit(u32::from(nibble), 16).unwrap_or('0');
    Ok(random
        .iter()
        .flat_map(|byte| [hex(byte >> 4), hex(byte & 15)])
        .collect())
}

impl Connector for Zernio {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let accounts = read::accounts(&self.api, key).await.map_err(failed)?;
            Ok(Roster {
                accounts,
                ..Roster::default()
            })
        })
    }

    fn harvest<'a>(
        &'a self,
        key: &'a SecretString,
        roster: &'a Roster,
        since: i64,
    ) -> Call<'a, Vec<Post>> {
        Box::pin(async move {
            let read = read::posts(&self.api, key, &roster.accounts, since).await;
            read.map_err(failed)
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move {
            let read = read::queue(&self.api, key, &roster.accounts).await;
            read.map_err(failed)
        })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            let mut ask = Ask::json(Method::POST, "/posts", body(draft).map_err(failed)?);
            ask.headers
                .push(("idempotency-key", idempotency().map_err(failed)?));
            let created: Value = self.api.call(key, ask).await.map_err(failed)?;
            Ok(created["id"].as_str().unwrap_or_default().to_owned())
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            let ask = Ask {
                method: Method::DELETE,
                ..Ask::get(format!("/posts/{id}"))
            };
            let deleted: Result<Value, Fault> = self.api.call(key, ask).await;
            deleted.map(|_| ()).map_err(failed)
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, account: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            let path = format!("/accounts/{}", theirs(&account.id));
            let linked: Linked = self.api.call(key, Ask::get(path)).await.map_err(failed)?;
            let followers = linked.followers_count.ok_or_else(|| {
                failed(Fault::Refused(
                    "Zernio n'a pas encore relevé ses abonnés".into(),
                ))
            })?;
            Ok(Audience { followers })
        })
    }
}
