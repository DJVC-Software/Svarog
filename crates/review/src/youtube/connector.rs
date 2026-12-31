//! `YouTube` derrière le port de Diffusion (SV-497) : un client OAuth que
//! l'utilisateur crée lui-même (`docs/diffusion/youtube.md`), un
//! consentement dans le navigateur, le jeton de rafraîchissement au
//! trousseau. Il sait tout ce que le port demande : la chaîne, envoyer
//! une vidéo ou un Short avec sa miniature, programmer (`publishAt`),
//! l'état des envois, la suppression, les chiffres des vidéos et les
//! abonnés.

use std::sync::Arc;

use reqwest::Method;
use svarog_platform::secret::SecretString;

use super::api::{Ask, Google, call};
use super::key::client;
use super::oauth::{self, Tokens};
use super::{read, upload};
use crate::buffer::{Account, Post};
use crate::connector::{
    Audience, Call, Capability, Card, Connector, ConnectorError, Draft, Fault, Opener, Roster,
};
use crate::publish::{Kind, Queued};
use crate::web::Web;

/// Son nom d'usage.
const NAME: &str = "YouTube";

/// Le connecteur `YouTube`.
pub(crate) struct YouTube {
    web: Arc<Web>,
    google: Google,
    tokens: Tokens,
}

impl YouTube {
    /// Le connecteur, qui joint `google` par `web`.
    pub(crate) fn new(web: Arc<Web>, google: Google) -> Self {
        Self {
            web,
            google,
            tokens: Tokens::default(),
        }
    }

    /// Un jeton d'accès pour `key`.
    async fn access(&self, key: &SecretString) -> Result<SecretString, ConnectorError> {
        self.tokens
            .access(&self.web, &self.google, key)
            .await
            .map_err(failed)
    }

    /// Envoie `draft`, sa couverture en miniature si elle existe.
    async fn send(&self, access: &SecretString, draft: Draft<'_>) -> Result<String, Fault> {
        let request = draft.request;
        let video = matches!(request.kind, Kind::Reel | Kind::Post) && request.files.len() == 1;
        let file = request.files.first().filter(|_| video);
        let file =
            file.ok_or_else(|| Fault::Refused("YouTube ne prend qu'une vidéo par envoi".into()))?;
        let sheet = upload::sheet(request, file);
        let id = upload::video((&self.web, &self.google), access, file, &sheet).await?;
        if let Some(cover) = upload::cover(file) {
            // La vidéo est en ligne : une miniature refusée (une chaîne
            // pas encore vérifiée par téléphone) ne la dit pas en échec.
            let _refused = upload::thumbnail((&self.web, &self.google), access, &id, &cover).await;
        }
        Ok(id)
    }
}

/// Un échec de `YouTube`.
fn failed(fault: Fault) -> ConnectorError {
    ConnectorError::new(NAME, fault)
}

/// La fiche : tout ce que le port demande, la clé par consentement.
fn card() -> Card {
    Card {
        id: "youtube".to_owned(),
        name: NAME.to_owned(),
        glyph: ('Y', [255, 0, 0]),
        key_page: "https://console.cloud.google.com/apis/credentials".to_owned(),
        can: Capability::ALL.to_vec(),
        network: "youtube".to_owned(),
        key_hint: "identifiant client:secret (console Google Cloud)".to_owned(),
        reads_files: true,
        consent: true,
        ..Card::default()
    }
}

impl Connector for YouTube {
    fn card(&self) -> Card {
        card()
    }

    fn roster<'a>(&'a self, key: &'a SecretString) -> Call<'a, Roster> {
        Box::pin(async move {
            let access = self.access(key).await?;
            let channel = read::channel(&self.web, &self.google, &access)
                .await
                .map_err(failed)?;
            let snippet = &channel.snippet;
            let account = Account {
                id: format!("youtube:{}", channel.id),
                name: snippet.title.clone(),
                network: "youtube".to_owned(),
                handle: snippet.custom_url.clone(),
                avatar: snippet.thumbnails.default.url.clone(),
                ..Account::default()
            };
            Ok(Roster {
                owner: Some(snippet.title.clone()),
                accounts: vec![account],
                scopes: vec![channel.content_details.related_playlists.uploads],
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
            let (Some(uploads), Some(account)) = (roster.scopes.first(), roster.accounts.first())
            else {
                return Ok(Vec::new());
            };
            let access = self.access(key).await?;
            let videos = read::videos(&self.web, &self.google, &access, uploads)
                .await
                .map_err(failed)?;
            Ok(read::posts(&videos, &account.id, since))
        })
    }

    fn queue<'a>(&'a self, key: &'a SecretString, roster: &'a Roster) -> Call<'a, Vec<Queued>> {
        Box::pin(async move {
            let (Some(uploads), Some(account)) = (roster.scopes.first(), roster.accounts.first())
            else {
                return Ok(Vec::new());
            };
            let access = self.access(key).await?;
            let videos = read::videos(&self.web, &self.google, &access, uploads)
                .await
                .map_err(failed)?;
            Ok(read::queue(&videos, &account.id))
        })
    }

    fn publish<'a>(&'a self, key: &'a SecretString, draft: Draft<'a>) -> Call<'a, String> {
        Box::pin(async move {
            let access = self.access(key).await?;
            self.send(&access, draft).await.map_err(failed)
        })
    }

    fn delete<'a>(&'a self, key: &'a SecretString, id: &'a str) -> Call<'a, ()> {
        Box::pin(async move {
            let access = self.access(key).await?;
            let mut ask =
                Ask::get(&format!("{}/videos", self.google.api), &[("id", id)]).map_err(failed)?;
            ask.method = Method::DELETE;
            call(&self.web, Some(&access), ask)
                .await
                .map(|_| ())
                .map_err(failed)
        })
    }

    fn audience<'a>(&'a self, key: &'a SecretString, _account: &'a Account) -> Call<'a, Audience> {
        Box::pin(async move {
            let access = self.access(key).await?;
            let channel = read::channel(&self.web, &self.google, &access)
                .await
                .map_err(failed)?;
            let followers = super::wire::count(&channel.statistics.subscribers);
            Ok(Audience { followers })
        })
    }

    fn authorize<'a>(&'a self, pasted: &'a SecretString, open: Opener) -> Call<'a, SecretString> {
        Box::pin(async move {
            let client = client(pasted).map_err(failed)?;
            oauth::authorize(&self.web, &self.google, client, open)
                .await
                .map_err(failed)
        })
    }
}
