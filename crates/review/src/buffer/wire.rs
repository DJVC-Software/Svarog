//! Les requêtes GraphQL de la relève (SV-370), et la forme de leurs
//! réponses, reprises du client Buffer du site. Chaque champ est
//! facultatif : Buffer en omet selon le réseau, et un champ absent ne doit
//! pas faire perdre les autres.

use serde::Deserialize;

use super::harvest::Harvest;
use super::paris;
use super::survey::{Account, Media, Post, Sheet};

/// L'adresse du compte, qui nomme son organisation dans le classement, et
/// ses organisations : une clé Buffer les voit toutes.
pub(crate) const ACCOUNT: &str = "query { account { email organizations { id } } }";

/// Les comptes de réseau reliés à une organisation.
pub(crate) const CHANNELS: &str = r"query Channels($o: OrganizationId!) {
  channels(input: { organizationId: $o }) { id name service isDisconnected }
}";

/// Les posts publiés d'une organisation, du plus récent au plus ancien,
/// par pages de cinquante, avec leur fiche (SV-435) : identifiant, texte,
/// lien sur le réseau et nature des médias. Ces champs sont ceux du type
/// `Post` de la référence publique de Buffer (`id`, `text`,
/// `externalLink`, `assets { type mimeType }`), relevés en décembre 2026.
pub(crate) const POSTS: &str = r"query Posts($o: OrganizationId!, $after: String) {
  posts(first: 50, after: $after, input: { organizationId: $o,
    sort: [{ field: dueAt, direction: desc }], filter: { status: [sent] } }) {
    edges { node { id channelId dueAt sentAt text externalLink assets { type mimeType }
      metrics { type value unit } } }
    pageInfo { hasNextPage endCursor }
  }
}";

/// La même requête sans la fiche, celle d'avant SV-435 : si Buffer refuse
/// un champ de la fiche (schéma changé, champ retiré), la relève se
/// rabat sur elle plutôt que de ne rien rendre.
pub(crate) const POSTS_BARE: &str = r"query Posts($o: OrganizationId!, $after: String) {
  posts(first: 50, after: $after, input: { organizationId: $o,
    sort: [{ field: dueAt, direction: desc }], filter: { status: [sent] } }) {
    edges { node { channelId dueAt sentAt metrics { type value unit } } }
    pageInfo { hasNextPage endCursor }
  }
}";

#[derive(Deserialize)]
pub(crate) struct AccountReply {
    #[serde(default)]
    pub account: Option<AccountNode>,
}

#[derive(Deserialize)]
pub(crate) struct AccountNode {
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub organizations: Option<Vec<Organization>>,
}

#[derive(Deserialize)]
pub(crate) struct Organization {
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct ChannelsReply {
    #[serde(default)]
    pub channels: Option<Vec<Channel>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Channel {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    service: Option<String>,
    #[serde(default)]
    is_disconnected: Option<bool>,
}

impl Channel {
    /// Le compte, dans l'organisation `pack` que la clé de rang `key` voit.
    pub(crate) fn account(self, pack: &str, key: usize) -> Account {
        Account {
            id: self.id.unwrap_or_default(),
            name: self.name.unwrap_or_default(),
            network: self.service.unwrap_or_default(),
            disconnected: self.is_disconnected.unwrap_or(false),
            pack: pack.to_owned(),
            key,
            ..Account::default()
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct PostsReply {
    #[serde(default)]
    pub posts: Option<Page>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page {
    #[serde(default)]
    pub edges: Option<Vec<Edge>>,
    #[serde(default)]
    pub page_info: Option<PageInfo>,
}

#[derive(Deserialize)]
pub(crate) struct Edge {
    #[serde(default)]
    pub node: Option<Node>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageInfo {
    #[serde(default)]
    pub has_next_page: Option<bool>,
    #[serde(default)]
    pub end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Node {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    channel_id: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    external_link: Option<String>,
    #[serde(default)]
    assets: Option<Vec<Asset>>,
    #[serde(default)]
    due_at: Option<String>,
    #[serde(default)]
    sent_at: Option<String>,
    #[serde(default)]
    metrics: Option<Vec<Metric>>,
}

/// Un média du post : seule sa nature compte ici.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asset {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    mime_type: Option<String>,
}

impl Asset {
    /// Sa nature, par son type Buffer, sinon par son type MIME.
    fn media(&self) -> Media {
        let said = |text: &Option<String>, what: &str| {
            text.as_deref()
                .is_some_and(|text| text.to_ascii_lowercase().contains(what))
        };
        if said(&self.kind, "video") || said(&self.mime_type, "video") {
            Media::Video
        } else if said(&self.kind, "image") || said(&self.mime_type, "image") {
            Media::Image
        } else {
            Media::Unknown
        }
    }
}

#[derive(Deserialize)]
struct Metric {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    value: Option<f64>,
}

impl Node {
    /// Le post, daté de son envoi, sinon de son échéance ; aucun sans date.
    /// Seuls les compteurs entrent : les pourcentages ne s'additionnent pas.
    pub(crate) fn post(self) -> Option<Post> {
        let date = |text: Option<&String>| text.and_then(|text| paris::parse(text));
        let at = date(self.sent_at.as_ref()).or_else(|| date(self.due_at.as_ref()))?;
        let counts: Vec<(String, f64)> = self
            .metrics
            .unwrap_or_default()
            .into_iter()
            .filter(|metric| metric.unit.as_deref() == Some("count"))
            .map(|metric| (metric.kind.unwrap_or_default(), metric.value.unwrap_or(0.0)))
            .collect();
        let sheet = Sheet {
            id: self.id.unwrap_or_default(),
            text: self.text.unwrap_or_default(),
            link: self.external_link.unwrap_or_default(),
            media: media_of(self.assets.as_deref()),
        };
        Some(Post {
            account: self.channel_id.unwrap_or_default(),
            at,
            harvest: Harvest::of_post(&counts),
            sheet,
        })
    }
}

/// La nature d'un post : une vidéo s'il en porte une, sinon une image ;
/// sans média, un texte. Inconnue quand Buffer n'a rien dit des médias.
fn media_of(assets: Option<&[Asset]>) -> Media {
    let Some(assets) = assets else {
        return Media::Unknown;
    };
    let kinds: Vec<Media> = assets.iter().map(Asset::media).collect();
    if assets.is_empty() {
        Media::Text
    } else if kinds.contains(&Media::Video) {
        Media::Video
    } else if kinds.contains(&Media::Image) {
        Media::Image
    } else {
        Media::Unknown
    }
}
