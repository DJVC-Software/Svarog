//! L'export (SV-352) : `render_start`, `render_status` et `render_cancel`,
//! et ce que leurs réponses disent d'un rendu.
//!
//! **`render_start` rend la timeline du projet ouvert, et en fige
//! l'instantané** (`crates/mcp/src/tools/render.rs`). En attache enfant,
//! l'échange ouvre donc le projet puis le referme autour de l'appel, aux
//! règles de la lecture (`read.rs`) : le rendu continue après la
//! fermeture, sur son instantané. Une fermeture qui échoue l'emporte,
//! comme après une lecture : la fenêtre ne sait plus que le verrou est
//! rendu, et ne le laisse pas croire ; le rendu lancé n'est alors pas
//! suivi. Sur le serveur partagé, `render_start` rend le projet que le
//! processus tient, sans rien ouvrir.
//!
//! **Le suivi et l'arrêt n'ouvrent rien** : la file des rendus est celle
//! du processus, projet ouvert ou non.
//!
//! **Aucun fichier déjà là n'est demandé** ([`taken`]). Le serveur ne juge
//! de la sortie que ses racines, ffmpeg reçoit `-y`, et un rendu échoué ou
//! arrêté efface la sortie, que ffmpeg l'ait ouverte ou non
//! (`crates/render/src/ffmpeg/follow.rs`) : un chemin mal tapé, celui du
//! `.svarog` ou d'un média rangé sous la même racine, perdrait le fichier.
//! Le chemin se regarde donc ici, avant que l'échange n'ouvre quoi que ce
//! soit, hors du fil de la fenêtre ; occupé, rien ne part, et l'export le
//! dit ([`Said::Exists`](crate::domain::Said::Exists)). Le disque regardé
//! est celui du poste de la fenêtre : celui de son serveur en attache
//! enfant, et du serveur partagé quand il tourne à côté d'elle. Il peut
//! changer entre ce regard et l'ouverture de la sortie par ffmpeg ; le
//! refus d'une sortie présente, au serveur, reste à SV-088.
//!
//! **Ce qu'un rendu dit de lui** : l'objet que `render_status` rend dans sa
//! page, et `render_cancel` seul (`crates/mcp/src/tools/render/report.rs`)
//! — son état, son avancement une fois mesuré, la durée rendue, ou son
//! refus tel que le serveur l'écrit. Un objet qui ne nomme pas le rendu
//! demandé, un état inconnu, ou un état sans ce qu'il porte, est une
//! réponse qui ne se lit pas.

use std::fs;

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::Timecode;

use super::decode::Failure;
use super::read::{call, close, opened};
use crate::domain::{
    CoverOrder, Delivery, Exported, Launched, Order, ProjectPath, Refusal, RenderId, Report, Sound,
    preset_name,
};

/// La réponse de `render_start`, ses avertissements absents quand aucun
/// réseau n'est dépassé, et ses pistes séparées quand aucune n'est
/// demandée.
#[derive(Deserialize)]
struct Started {
    render_id: String,
    #[serde(default)]
    warnings: Vec<Warning>,
    #[serde(default)]
    stems: Vec<Written>,
    #[serde(default)]
    cover: Option<Written>,
}

/// Une piste séparée que le rendu écrit (SV-484), ou sa couverture
/// (SV-488), dont seul le fichier se montre.
#[derive(Deserialize)]
struct Written {
    output: String,
}

/// Un avertissement de `render_start` : son code et son message.
#[derive(Deserialize)]
struct Warning {
    #[serde(default)]
    code: String,
    message: String,
}

/// La phrase que l'export montre pour `warning`. Le message de
/// `no_master` s'adresse à l'agent (le nom de l'outil, son JSON) : la
/// fenêtre dit le sien, en une phrase claire, sans code (SV-546).
fn told(warning: Warning) -> String {
    if warning.code == "no_master" {
        return UNMASTERED.to_owned();
    }
    warning.message
}

/// Ce que l'export dit d'un projet sans master, sur un préréglage de
/// réseau.
const UNMASTERED: &str = "Aucun master : le réseau renormalisera le son à sa façon. Le bouton \
                          « Réseaux » de la carte Master pose celui qu'il attend.";

/// La page de `render_status` qui nomme un rendu.
#[derive(Deserialize)]
struct Page {
    renders: Vec<Render>,
}

/// L'objet d'un rendu ; ce qui ne s'applique pas à son état vaut `null`.
#[derive(Deserialize)]
struct Render {
    id: String,
    status: String,
    progress: Option<Measured>,
    result: Option<Rendered>,
    error: Option<Refusal>,
}

/// L'avancement d'un rendu en cours, `null` tant que ffmpeg ne l'a pas
/// mesuré.
#[derive(Deserialize)]
struct Measured {
    percent: Option<u8>,
}

/// Ce qu'un rendu fini a laissé, dont seule la durée se lit.
#[derive(Deserialize)]
struct Rendered {
    duration: Timecode,
}

/// Vrai si une entrée occupe déjà le chemin de `order` : un fichier, un
/// dossier, ou un lien, même brisé, que ffmpeg suivrait.
pub(super) fn taken(order: &Order) -> bool {
    fs::symlink_metadata(order.output.as_str()).is_ok()
}

/// `order` lancé sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, order: &Order) -> Delivery {
    delivered(start(peer, order).await)
}

/// Le projet de `path` ouvert, `order` lancé, puis le projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, order: &Order) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        // Illisible, l'ouverture a peut-être ouvert : le projet est refermé.
        Err(Failure::Unexpected) => {
            let failure = match call::<IgnoredAny>(peer, close()).await {
                Err(Failure::Lost) => Failure::Lost,
                _ => Failure::Unexpected,
            };
            return delivered(Err(failure));
        }
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return delivered(Err(failure)),
    }
    let started = start(peer, order).await;
    if let Err(Failure::Lost) = started {
        return Delivery::Lost;
    }
    match (started, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => delivered(Err(failure)),
        (Ok(started), Ok(IgnoredAny)) => delivered(Ok(started)),
    }
}

/// `render_status` sur `id`, et ce qu'il en dit.
pub(super) async fn track(peer: &Peer<RoleClient>, id: &RenderId) -> Delivery {
    let page = call::<Page>(peer, named("render_status", id)).await;
    let render = page.and_then(|Page { renders }| match <[Render; 1]>::try_from(renders) {
        Ok([render]) => Ok(render),
        Err(_) => Err(Failure::Unexpected),
    });
    delivered(render.and_then(|render| reported(render, id)))
}

/// `render_cancel` sur `id`, et ce qu'il en dit.
pub(super) async fn halt(peer: &Peer<RoleClient>, id: &RenderId) -> Delivery {
    let render = call::<Render>(peer, named("render_cancel", id)).await;
    delivered(render.and_then(|render| reported(render, id)))
}

/// `render_start` sur `order`, et le rendu mis en file.
async fn start(peer: &Peer<RoleClient>, order: &Order) -> Result<Exported, Failure> {
    let mut arguments = JsonObject::from_iter([
        ("output".to_owned(), Value::from(order.output.as_str())),
        ("preset".to_owned(), Value::from(order.preset.as_str())),
    ]);
    // Écrit seulement quand il est demandé : faux est le défaut du schéma.
    if order.letterbox {
        arguments.insert("letterbox".to_owned(), Value::from(true));
    }
    sounded(&mut arguments, &order.sound);
    if let Some(cover) = &order.cover {
        arguments.insert("cover".to_owned(), covered(cover));
    }
    let request = CallToolRequestParams::new("render_start").with_arguments(arguments);
    let Started {
        render_id,
        warnings,
        stems,
        cover,
    } = call(peer, request).await?;
    let launched = Launched {
        warnings: warnings.into_iter().map(told).collect(),
        stems: stems.into_iter().map(|stem| stem.output).collect(),
        cover: cover.map(|cover| cover.output),
    };
    Ok(Exported::Started(RenderId(render_id), launched))
}

/// `mute` et `stems` de `sound` écrits dans `arguments`, seulement quand
/// ils demandent quelque chose (SV-484) : vides et faux sont les défauts
/// du schéma.
fn sounded(arguments: &mut JsonObject, sound: &Sound) {
    if !sound.mute.is_empty() {
        let ids = sound.mute.iter().map(|id| Value::from(id.0.as_str()));
        arguments.insert("mute".to_owned(), Value::Array(ids.collect()));
    }
    if sound.stems {
        arguments.insert("stems".to_owned(), Value::from(true));
    }
}

/// La couverture de `cover` (SV-488), le titre tu quand il est vide :
/// l'image seule.
fn covered(cover: &CoverOrder) -> Value {
    let mut asked = serde_json::Map::from_iter([(
        "at".to_owned(),
        // Le rationnel exact, et non l'horloge au millième : la trame
        // demandée est celle de la tête de lecture, pas sa voisine.
        Value::from(format!("{}/{}", cover.at.num(), cover.at.den())),
    )]);
    if !cover.title.trim().is_empty() {
        asked.insert("title".to_owned(), Value::from(cover.title.as_str()));
        asked.insert("preset".to_owned(), Value::from(preset_name(cover.preset)));
    }
    Value::Object(asked)
}

/// L'appel de `tool` sur le seul rendu `id`.
fn named(tool: &'static str, id: &RenderId) -> CallToolRequestParams {
    let arguments = JsonObject::from_iter([("render_id".to_owned(), Value::from(id.0.as_str()))]);
    CallToolRequestParams::new(tool).with_arguments(arguments)
}

/// Ce que `render` dit du rendu `id`.
fn reported(render: Render, id: &RenderId) -> Result<Exported, Failure> {
    if render.id != id.0 {
        return Err(Failure::Unexpected);
    }
    let report = match render.status.as_str() {
        "queued" => Report::Queued,
        "running" => Report::Running(render.progress.and_then(|measured| measured.percent)),
        "done" => Report::Done(render.result.ok_or(Failure::Unexpected)?.duration),
        "failed" => Report::Failed(render.error.ok_or(Failure::Unexpected)?),
        "cancelled" => Report::Cancelled,
        _ => return Err(Failure::Unexpected),
    };
    Ok(Exported::Reported(report))
}

/// La réponse remise à l'export : un serveur perdu l'est pour tout le
/// modèle, le reste ne regarde que l'export.
fn delivered(answer: Result<Exported, Failure>) -> Delivery {
    match answer {
        Ok(exported) => Delivery::Exported(Ok(exported)),
        Err(failure) => failure
            .said()
            .map_or(Delivery::Lost, |said| Delivery::Exported(Err(said))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_master_is_told_without_the_tool_call() -> Result<(), serde_json::Error> {
        let warning = serde_json::from_value(serde_json::json!({
            "code": "no_master",
            "message": "aucun master : ce préréglage propose audio_edit master_set {}",
        }))?;
        let shown = told(warning);
        assert!(shown.starts_with("Aucun master : le réseau"), "{shown}");
        assert!(
            !shown.contains("audio_edit") && !shown.contains('{'),
            "{shown}"
        );
        Ok(())
    }

    #[test]
    fn another_warning_is_shown_as_the_server_writes_it() -> Result<(), serde_json::Error> {
        let message = "00:02:00 au-delà de 00:01:00, la durée indicative de TikTok";
        let warning = serde_json::json!({ "code": "network_duration", "message": message });
        assert_eq!(told(serde_json::from_value(warning)?), message);
        Ok(())
    }
}
