//! Une vidéo du poste envoyée sur `YouTube` (documentation lue le
//! 25/12/2026 :
//! <https://developers.google.com/youtube/v3/guides/using_resumable_upload_protocol>)
//! : une session d'envoi résumable ouverte avec la fiche de la vidéo
//! (titre, description, visibilité, heure de mise en ligne), puis le
//! fichier par morceaux de 8 Mio, multiples de 256 Kio comme l'envoi le
//! demande ; 308 dit qu'un morceau est reçu, 200 ou 201 que la vidéo
//! l'est. La couverture de l'export (`<stem>.cover.png`, SV-488) devient
//! sa miniature (`thumbnails.set`).

use std::path::{Path, PathBuf};

use reqwest::Method;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use tokio::io::AsyncReadExt;

use super::api::{Ask, Google, call, read};
use crate::buffer::rfc3339;
use crate::connector::Fault;
use crate::publish::{Kind, Request};
use crate::web::{Web, mime_of};

/// La taille d'un morceau : 32 fois 256 Kio.
const CHUNK: usize = 32 * 256 * 1024;
/// Le titre le plus long que `YouTube` accepte.
const TITLE_MAX: usize = 100;

/// La fiche de la vidéo de `request` : la première ligne de la légende
/// pour titre (le nom du fichier si elle est vide), le reste pour
/// description ; privée jusqu'à son heure si elle est programmée.
pub(super) fn sheet(request: &Request, file: &Path) -> Value {
    let caption = request.caption.trim();
    let (first, rest) = caption.split_once('\n').unwrap_or((caption, ""));
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned());
    let title: String = match first.trim() {
        "" => stem.unwrap_or_default(),
        first => first.to_owned(),
    };
    let shorts = request.kind == Kind::Reel && !caption.contains("#Shorts");
    let description = if shorts {
        format!("{}\n\n#Shorts", rest.trim()).trim().to_owned()
    } else {
        rest.trim().to_owned()
    };
    let mut status = json!({
        "privacyStatus": "public",
        "selfDeclaredMadeForKids": false,
        "containsSyntheticMedia": request.ai,
    });
    if let Some(when) = request.when {
        status["privacyStatus"] = json!("private");
        status["publishAt"] = json!(rfc3339(when));
    }
    let title: String = title.chars().take(TITLE_MAX).collect();
    json!({ "snippet": { "title": title, "description": description }, "status": status })
}

/// Envoie `file` avec sa fiche `sheet` ; l'identifiant de la vidéo.
pub(super) async fn video(
    (web, google): (&Web, &Google),
    access: &SecretString,
    file: &Path,
    sheet: &Value,
) -> Result<String, Fault> {
    let unread = |error: std::io::Error| Fault::Refused(format!("{} : {error}", file.display()));
    let mut opened = tokio::fs::File::open(file).await.map_err(unread)?;
    let total = opened.metadata().await.map_err(unread)?.len();
    let session = session((web, google), access, (file, total), sheet).await?;
    let mut sent: u64 = 0;
    loop {
        let mut chunk = Vec::with_capacity(CHUNK);
        (&mut opened)
            .take(CHUNK as u64)
            .read_to_end(&mut chunk)
            .await
            .map_err(unread)?;
        let end = sent + chunk.len() as u64;
        let range = format!("bytes {sent}-{}/{total}", end.saturating_sub(1));
        let put = Ask {
            method: Method::PUT,
            url: session.clone(),
            headers: vec![("content-range", range)],
            body: Some((chunk, mime_of(file).to_owned())),
            long: true,
        };
        let answer = call(web, Some(access), put).await?;
        if answer.status != 308 {
            let made: Value = read(&answer)?;
            let id = made["id"].as_str().unwrap_or_default();
            return Ok(id.to_owned());
        }
        if end >= total {
            return Err(Fault::Unreadable("YouTube attend encore des octets".into()));
        }
        sent = end;
    }
}

/// L'adresse de la session d'envoi de `file`, de `total` octets.
async fn session(
    (web, google): (&Web, &Google),
    access: &SecretString,
    (file, total): (&Path, u64),
    sheet: &Value,
) -> Result<String, Fault> {
    let start = Ask {
        method: Method::POST,
        url: format!(
            "{}/videos?uploadType=resumable&part=snippet,status",
            google.upload
        ),
        headers: vec![
            ("x-upload-content-length", total.to_string()),
            ("x-upload-content-type", mime_of(file).to_owned()),
        ],
        body: Some((
            sheet.to_string().into_bytes(),
            "application/json; charset=UTF-8".into(),
        )),
        long: false,
    };
    let session = call(web, Some(access), start).await?.location;
    session.ok_or_else(|| Fault::Unreadable("aucune session d'envoi".into()))
}

/// La couverture de l'export `file`, si elle existe : `<stem>.cover.png`
/// à côté de lui.
pub(super) fn cover(file: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy();
    let cover = file.with_file_name(format!("{stem}.cover.png"));
    cover.is_file().then_some(cover)
}

/// Pose `cover` en miniature de la vidéo `id`.
pub(super) async fn thumbnail(
    (web, google): (&Web, &Google),
    access: &SecretString,
    id: &str,
    cover: &Path,
) -> Result<(), Fault> {
    let bytes = tokio::fs::read(cover)
        .await
        .map_err(|error| Fault::Refused(format!("{} : {error}", cover.display())))?;
    let set = Ask {
        method: Method::POST,
        url: format!("{}/thumbnails/set?videoId={id}", google.upload),
        headers: Vec::new(),
        body: Some((bytes, "image/png".into())),
        long: true,
    };
    call(web, Some(access), set).await.map(|_| ())
}
