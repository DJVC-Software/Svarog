//! Les entités de Mastodon que le connecteur lit (documentation lue le
//! 25/12/2026, <https://docs.joinmastodon.org/entities/>) : `Account`
//! (`verify_credentials`), `Status`, `ScheduledStatus` et
//! `MediaAttachment`, réduites aux champs dont il se sert.

use serde::Deserialize;

/// `Account`, le compte du jeton.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Credential {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub avatar: String,
    pub followers_count: f64,
}

/// `Status`, un post publié.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Status {
    pub id: String,
    pub created_at: String,
    /// Le texte, en HTML.
    pub content: String,
    pub url: Option<String>,
    pub favourites_count: f64,
    pub reblogs_count: f64,
    pub replies_count: f64,
    pub media_attachments: Vec<Attachment>,
}

/// `MediaAttachment`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Attachment {
    pub id: String,
    /// `image`, `gifv`, `video`, `audio`, `unknown`.
    #[serde(rename = "type")]
    pub kind: String,
}

/// `ScheduledStatus`, un post programmé.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Scheduled {
    pub id: String,
    /// L'heure dite.
    #[serde(rename = "scheduled_at")]
    pub at: String,
    pub params: Params,
}

/// Les paramètres d'un post programmé.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Params {
    pub text: String,
}

/// Ce que `POST /api/v1/statuses` rend : un `Status`, ou un
/// `ScheduledStatus` quand `scheduled_at` est donné. Les deux ont un
/// `id`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct Created {
    pub id: String,
}

/// Le texte d'un `content` HTML : les paragraphes et les retours à la
/// ligne gardés, les balises retirées, les entités courantes rendues.
pub(super) fn text_of(html: &str) -> String {
    let spaced = html
        .replace("</p><p>", "\n\n")
        .replace("<br>", "\n")
        .replace("<br />", "\n");
    let mut text = String::with_capacity(spaced.len());
    let mut inside = false;
    for c in spaced.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => text.push(c),
            _ => {}
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
