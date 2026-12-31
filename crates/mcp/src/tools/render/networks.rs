//! Les limites connues des réseaux (SV-445) : ce qu'un rendu pour
//! `TikTok`, Reels ou Shorts dépasse, dit en avertissement dans la réponse
//! de `render_start`, jamais en refus.
//!
//! **Les limites sont des données datées** (`networks.json`) : chaque
//! réseau y a sa source officielle, la phrase qui la porte, et la date du
//! relevé. Elles changent sans préavis et varient d'un compte à l'autre ;
//! un refus sur une donnée qui périme bloquerait un envoi que le réseau
//! accepterait. Le fichier est lu par le binaire tel qu'il a été compilé,
//! et un test le relit entier : une donnée mal formée ne compile pas
//! jusqu'au poste.
//!
//! **La taille est une estimation** : le débit nominal du préréglage par
//! la durée, que l'encodeur à débit moyen tient à quelques pour cent. Un
//! préréglage en qualité constante n'a pas de débit nominal ; rien ne
//! s'estime alors.

use rmcp::model::ErrorData;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_render::{AudioCodec, Encoding, RateControl, RenderJob, VideoCodec};
use svarog_timeline::Timecode;

use crate::error::ToolFailure;

/// Le relevé, tel que le binaire l'embarque.
const DATA: &str = include_str!("networks.json");

/// Le relevé daté des limites.
#[derive(Deserialize)]
struct Survey {
    checked: String,
    networks: Vec<Network>,
}

/// Les limites d'un réseau, sous le nom de son préréglage dans le schéma.
#[derive(Deserialize)]
struct Network {
    preset: String,
    name: String,
    max_seconds: u32,
    max_bytes: Option<u64>,
}

/// Les avertissements d'un rendu de `job` sous le préréglage `preset`,
/// tel que le schéma de `render_start` le nomme : chacun un code, un
/// message en clair, et le réseau.
///
/// # Errors
///
/// `-32603` si le relevé embarqué ne se lit pas : c'est le serveur qu'il
/// faut réparer, pas l'appel.
pub(super) fn warnings(preset: &str, job: &RenderJob) -> Result<Vec<Value>, ToolFailure> {
    let mut warnings: Vec<Value> = unmastered(job).into_iter().collect();
    let survey: Survey = serde_json::from_str(DATA).map_err(|_| {
        ToolFailure::Broken(ErrorData::internal_error(
            "le relevé des limites des réseaux ne se lit pas",
            None,
        ))
    })?;
    let Some(network) = survey
        .networks
        .iter()
        .find(|network| network.preset == preset)
    else {
        return Ok(warnings);
    };
    let duration = job.timeline.duration();
    warnings.extend(too_long(network, duration, &survey.checked));
    warnings.extend(too_big(
        network,
        job.output.preset.encoding(),
        duration,
        &survey.checked,
    ));
    Ok(warnings)
}

/// La proposition du master des réseaux (SV-475), pour un projet qui
/// n'en a pas : sans lui, le réseau renormalise le son à sa façon, et une
/// crête au-dessus de −1 dBTP sature après son réencodage.
fn unmastered(job: &RenderJob) -> Option<Value> {
    let proposed = job.output.preset.proposed_master()?;
    job.timeline.master().is_off().then(|| {
        let master = crate::tools::audio::written(proposed);
        json!({
            "code": "no_master",
            "message": format!(
                "aucun master : ce préréglage propose audio_edit master_set {master}, que la fenêtre \
                 propose aussi dans sa carte Master"
            ),
            "proposed": master,
        })
    })
}

/// L'avertissement d'une durée au-delà de celle du réseau.
fn too_long(network: &Network, duration: Timecode, checked: &str) -> Option<Value> {
    let limit = Timecode::new(i64::from(network.max_seconds), 1).ok()?;
    (duration > limit).then(|| {
        json!({
            "code": "network_duration",
            "network": network.preset,
            "message": format!(
                "{duration} au-delà de {limit}, la durée indicative de {} (relevée le {checked})",
                network.name
            ),
        })
    })
}

/// L'avertissement d'une taille estimée au-delà de celle du réseau.
fn too_big(
    network: &Network,
    encoding: Encoding,
    duration: Timecode,
    checked: &str,
) -> Option<Value> {
    let limit = network.max_bytes?;
    let estimated = estimated_bytes(encoding, duration)?;
    (estimated > limit).then(|| {
        json!({
            "code": "network_size",
            "network": network.preset,
            "message": format!(
                "{} Mo estimés au-delà de {} Mo, la taille indicative de {} (relevée le {checked})",
                estimated / 1_000_000,
                limit / 1_000_000,
                network.name
            ),
        })
    })
}

/// Le poids d'un fichier de `duration` au débit nominal d'`encoding`, en
/// octets ; `None` sans débit nominal. En entiers : `kbit/s × 125` fait
/// des octets par seconde, multipliés par la durée rationnelle.
fn estimated_bytes(encoding: Encoding, duration: Timecode) -> Option<u64> {
    let VideoCodec::H264(RateControl::BitrateKbps(video)) = encoding.video() else {
        return None;
    };
    let AudioCodec::Aac { kbps: audio } = encoding.audio() else {
        return None;
    };
    let per_second = (u64::from(video.get()) + u64::from(audio.get())) * 125;
    let num = u64::try_from(duration.num()).ok()?;
    let bytes = u128::from(per_second) * u128::from(num) / u128::from(duration.den().get());
    u64::try_from(bytes).ok()
}

#[cfg(test)]
mod tests;
