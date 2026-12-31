//! Le type MIME d'un fichier du poste, d'après son extension : celle que
//! Publier a déjà jugée image ou vidéo (`publish/request.rs::media_of`).

use std::path::Path;

/// Le type de `path` ; `application/octet-stream` pour une extension
/// inconnue, que les réseaux acceptent pour une vidéo.
pub(crate) fn mime_of(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|extension| extension.to_str());
    match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("m4v") => "video/x-m4v",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("heic") => "image/heic",
        _ => "application/octet-stream",
    }
}
