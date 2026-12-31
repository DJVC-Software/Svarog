//! Ce que le lecteur de vignettes rend : le plafond de 32 Kio, le type
//! MIME annoncé, et le refus d'une vignette disparue.
//!
//! Ces trois chemins sont livrés et annoncés, et aucune fixture ne les
//! donne : un encodeur ne produit pas une vignette de 32 Kio sur commande,
//! et n'en perd pas une entre sa production et sa lecture. Ils se jugent
//! donc sur [`thumbnail::read`] appelé en direct, sur des fichiers écrits
//! ici — ce qui les fait tourner sur un poste sans ffmpeg aussi, là où la
//! description d'un média réel (`describing.rs`) ne tourne pas.

use std::fs;

use svarog_media::{Thumbnail as MediaThumbnail, ThumbnailFormat};
use svarog_timeline::MediaId;

use super::super::thumbnail;
use super::*;

/// Le plafond d'une vignette (ADR 0007, « Taille de réponse »), écrit ici
/// et non importé de `thumbnail` : asserter contre la constante que le
/// code lit laisserait passer un plafond déplacé.
const CEILING: usize = 32 * 1024;

/// Un fichier de `bytes` octets nuls, là où le cache tiendrait une
/// vignette. Ce qu'il contient n'importe qu'au test du type MIME, qui
/// dit pourquoi.
fn written(workspace: &Workspace, name: &str, bytes: usize) -> Result<PathBuf, Box<dyn StdError>> {
    let path = workspace.path().join(name);
    fs::write(&path, vec![0; bytes])?;
    Ok(path)
}

/// La vignette `format` que le cache tiendrait en `path`.
fn cached(path: PathBuf, format: ThumbnailFormat) -> MediaThumbnail {
    MediaThumbnail { path, format }
}

/// Le bloc image que `read` joint, en JSON — la forme où le test lit ce
/// que le client lira.
fn attached(id: MediaId, thumbnail: MediaThumbnail) -> Result<Value, Box<dyn StdError>> {
    let block = thumbnail::read(id, Some(thumbnail))?
        .block()
        .ok_or("aucun bloc image")?;
    Ok(serde_json::to_value(block)?)
}

/// Une vignette au-delà du plafond ne part pas, et la réponse le dit :
/// l'agent lit `too_large` plutôt que de payer au prix d'une page entière
/// une image qu'il n'a pas demandée si grosse. Le plafond est un maximum,
/// pas un seuil : une vignette pile dessus part.
#[test]
fn a_thumbnail_beyond_the_ceiling_is_not_attached() -> TestResult {
    let workspace = Workspace::new()?;
    let heavy = written(&workspace, "lourde.png", CEILING + 1)?;
    let exact = written(&workspace, "juste.png", CEILING)?;

    let refused = thumbnail::read(id(7)?, Some(cached(heavy, ThumbnailFormat::Png)))?;
    assert_eq!(refused.state(), "too_large");
    assert!(refused.block().is_none(), "rien ne part");

    let sent = thumbnail::read(id(7)?, Some(cached(exact, ThumbnailFormat::Png)))?;
    assert_eq!(sent.state(), "attached");
    assert!(sent.block().is_some(), "le plafond est un maximum");
    Ok(())
}

/// Le type MIME annoncé est celui du format que le port a écrit, jamais
/// celui que l'extension suggère. Les deux formats sont joués sur les
/// mêmes octets et sous le même nom de fichier : seule la table peut les
/// distinguer, et l'intervertir se voit ici. Que ces octets ne soient
/// l'image d'aucun des deux formats est le sujet : rien n'est lu du
/// contenu.
#[test]
fn the_announced_media_type_is_the_format_the_port_wrote() -> TestResult {
    let workspace = Workspace::new()?;
    let path = written(&workspace, "vignette.bin", 64)?;

    let png = attached(id(7)?, cached(path.clone(), ThumbnailFormat::Png))?;
    let webp = attached(id(7)?, cached(path, ThumbnailFormat::WebP))?;

    assert_eq!(png["mimeType"], json!("image/png"), "{png}");
    assert_eq!(webp["mimeType"], json!("image/webp"), "{webp}");
    Ok(())
}

/// Une vignette que le cache a rendue puis perdue est un refus de
/// l'adaptateur, sous son propre code : l'agent rappelle l'outil et la
/// voit refaite, ce que le doc-comment de `read` lui promet. Le
/// `media_unreadable` du domaine dirait un fichier **source** illisible,
/// dont il faudrait changer — deux suites différentes pour un même mot
/// (ADR 0007, « Erreurs »).
#[test]
fn a_thumbnail_lost_between_its_making_and_its_reading_is_refused_by_the_adapter() -> TestResult {
    let workspace = Workspace::new()?;
    let evicted = workspace.path().join("evincee.png");
    let refused = thumbnail::read(id(7)?, Some(cached(evicted, ThumbnailFormat::Png)))
        .err()
        .ok_or("refus attendu")?;

    assert_eq!(refused.code, "thumbnail_unreadable");
    assert_eq!(refused.details, Some(json!({ "id": "7" })), "{refused}");
    Ok(())
}

/// Un média sans image n'est pas un refus, et rien ne part : c'est l'état
/// que la réponse nomme.
#[test]
fn a_medium_without_a_thumbnail_is_not_a_refusal() -> TestResult {
    let read = thumbnail::read(id(7)?, None)?;
    assert_eq!(read.state(), "no_image");
    assert!(read.block().is_none());
    Ok(())
}
