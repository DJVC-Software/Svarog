//! Le moniteur sur la fenêtre jointe au serveur partagé (SV-357) : l'image
//! qu'il montre est celle que l'agent obtient de `preview` au même instant,
//! pixel pour pixel ; et une écriture de l'agent, relue, la fait
//! redemander. Chaque attendu vient de la session de l'agent.
//!
//! Le projet est celui de `montage.rs` : à zéro, plan1 sous le calque
//! « Titre ».
//!
//! Chaque attente d'image passe par `patiently` (SV-379) : un rendu à froid
//! dépasse les dix secondes du harnais sur un poste chargé.

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use svarog_review::{Phase, Shot};

use super::patience::patiently;
use super::session::Session;
use super::shared::{Shared, open};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// L'image que le moniteur de la fenêtre montre.
fn shot(shown: &Shown) -> Option<Shot> {
    let window = shown.harness.state().as_ref()?;
    let Phase::Attached(desk) = window.review().phase() else {
        return None;
    };
    desk.monitor().shot().map(|(shot, _)| shot.clone())
}

/// Le nombre d'images que le moniteur a reçues.
fn shots(shown: &Shown) -> u64 {
    let Some(window) = shown.harness.state().as_ref() else {
        return 0;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return 0;
    };
    desk.monitor().shot().map_or(0, |(_, rank)| rank)
}

/// L'image que `preview` rend à l'agent à zéro, en `medium`, décodée en
/// RVBA.
fn agent_frame(agent: &mut Session) -> Outcome<Vec<u8>> {
    let arguments = json!({ "op": "frame", "at": "0/1", "size": "medium" });
    let result = agent.call("preview", &arguments)?;
    let blocks = result["content"].as_array().ok_or("aucun contenu")?;
    let image = blocks.iter().find(|block| block["type"] == "image");
    let data = image
        .and_then(|image| image["data"].as_str())
        .ok_or("aucune image")?;
    let bytes = STANDARD.decode(data)?;
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))?;
    let size = decoder.output_buffer_size().ok_or("taille inconnue")?;
    let mut buffer = vec![0; size];
    decoder.read_image(&mut buffer)?;
    if decoder.has_alpha() {
        return Ok(buffer);
    }
    let (pixels, _) = buffer.as_chunks::<3>();
    Ok(pixels
        .iter()
        .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
        .collect())
}

/// Le serveur partagé du projet de test, ouvert par l'agent, et la fenêtre
/// jointe sur un écran large.
fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let shown = shared.wide_window(runtime, site.project())?;
    Ok((shared, agent, shown))
}

/// LE CRITÈRE : l'image que le moniteur montre à la tête de lecture, en
/// zéro, est pixel pour pixel celle que l'agent obtient de `preview` au
/// même instant et à la même taille.
///
/// Les mutations qu'elle tue, dans `crates/review/src/client/frame.rs` : le
/// rouge et le bleu échangés au décodage ; l'image demandée en `small`.
#[test]
fn the_monitor_shows_pixel_for_pixel_the_image_the_agent_gets() -> TestResult {
    let site = Site::new("partage-moniteur")?;
    if !montage::write(&site, "the_monitor_shows_pixel_for_pixel")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (_shared, mut agent, mut shown) = joined(&site, &runtime)?;
    patiently(&mut shown, |shown| shot(shown).is_some())?;
    let window = shot(&shown).ok_or("aucune image")?;
    assert_eq!(window.rgba, agent_frame(&mut agent)?);
    Ok(())
}

/// LE CRITÈRE : une écriture de l'agent, que la fenêtre relit, fait
/// redemander l'image de la tête de lecture : le journal compte une
/// `preview` de plus, et le moniteur une image de plus.
///
/// La mutation qu'elle tue, dans `crates/review/src/domain/desk.rs` : la
/// génération de la scène jamais avancée par une relecture.
#[test]
fn a_write_of_the_agent_reread_asks_for_the_image_again() -> TestResult {
    let site = Site::new("partage-moniteur-relu")?;
    if !montage::write(&site, "a_write_of_the_agent_reread")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    patiently(&mut shown, |shown| shots(shown) == 1)?;
    assert_eq!(shared.received(&["preview"]), [1]);
    let marker = json!({ "op": "set_marker", "at": "1/1", "label": "relu", "color": "red" });
    agent.done("timeline_edit", &marker)?;
    patiently(&mut shown, |shown| shots(shown) == 2)?;
    assert_eq!(shared.received(&["preview"]), [2]);
    Ok(())
}
