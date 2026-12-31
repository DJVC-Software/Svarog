//! Le contrôle du mix (SV-450) : `timeline_inspect` avec `checks` et les
//! seuils du panneau. En attache enfant, l'échange ouvre le projet puis
//! le referme, comme les silences (`hush.rs`) ; sur le serveur partagé,
//! il lit ce que le processus tient.
//!
//! **Un temps s'écrit en secondes décimales ou en `num/den`** : la
//! réponse est compacte, et l'un ou l'autre se relit exactement. Une
//! alerte d'un code que la fenêtre ne connaît pas est passée — un serveur
//! plus récent —, mais `count` la compte encore.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};
use svarog_timeline::{MixThresholds, TimeRange, Timecode};

use super::decode::Failure;
use super::read::{self, call, close, opened};
use super::{advice, forecast};
use crate::domain::{Aim, Checked, Concern, Delivery, Flag, ItemId, ProjectPath, TrackId};

/// La réponse, telle que le serveur l'écrit.
#[derive(Deserialize)]
struct Answer {
    alerts: Vec<Raw>,
    count: usize,
    integrated_lufs: Option<f64>,
    true_peak_dbtp: Option<f64>,
    network: Option<String>,
    #[serde(default)]
    advice: Vec<advice::Raw>,
    forecast: Option<forecast::Raw>,
}

/// Ce que le contrôle demande : les seuils du mix, et le réseau visé
/// s'il y en a un (SV-439).
type Asked<'a> = (&'a MixThresholds, Option<&'a Aim>);

/// Une alerte, telle que le serveur l'écrit.
#[derive(Deserialize)]
struct Raw {
    code: String,
    start: String,
    end: String,
    #[serde(default)]
    track_ids: Vec<TrackId>,
    #[serde(default)]
    clip_ids: Vec<ItemId>,
    drop_db: Option<i32>,
    offset: Option<String>,
    lufs: Option<f64>,
    dbtp: Option<f64>,
}

/// Le contrôle, sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, asked: Asked<'_>) -> Delivery {
    match checks(peer, asked).await {
        Ok(checked) => Delivery::Checked(checked),
        Err(failure) => failure.into(),
    }
}

/// Le projet de `path` ouvert, contrôlé, puis refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, asked: Asked<'_>) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        Err(failure) => return failure.into(),
    }
    let found = checks(peer, asked).await;
    if let Err(Failure::Lost) = found {
        return Delivery::Lost;
    }
    match (found, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => failure.into(),
        (Ok(checked), Ok(IgnoredAny)) => Delivery::Checked(checked),
    }
}

/// `timeline_inspect` avec `checks`, et ce qu'il rend.
async fn checks(peer: &Peer<RoleClient>, (thresholds, aim): Asked<'_>) -> Result<Checked, Failure> {
    let mut arguments = JsonObject::from_iter([
        ("checks".to_owned(), Value::from(true)),
        ("thresholds".to_owned(), written(thresholds)),
    ]);
    if let Some(aim) = aim {
        advice::aimed(&mut arguments, aim);
    }
    let request = CallToolRequestParams::new("timeline_inspect").with_arguments(arguments);
    let answer: Answer = call(peer, request).await?;
    let mut flags = Vec::new();
    for raw in answer.alerts {
        if let Some(flag) = flag(raw)? {
            flags.push(flag);
        }
    }
    let levels = (
        answer.integrated_lufs.map(tenths),
        answer.true_peak_dbtp.map(tenths),
    );
    let checked = Checked::new(flags, answer.count, levels);
    let tips = answer.advice.into_iter();
    let tips = tips.filter_map(|raw| advice::tip(raw, instant)).collect();
    let foreseen = answer
        .forecast
        .and_then(|raw| forecast::forecast(raw, instant));
    Ok(match answer.network {
        Some(network) => checked.advised(network, tips).foreseen(foreseen),
        None => checked,
    })
}

/// Les seuils, dans la forme du paramètre.
fn written(thresholds: &MixThresholds) -> Value {
    let time = |at: Timecode| Value::from(format!("{}/{}", at.num(), at.den()));
    json!({
        "gap": time(thresholds.gap),
        "loudness_lufs": thresholds.loudness_target / 10,
        "loudness_tolerance_lu": thresholds.loudness_tolerance / 10,
        "true_peak_dbtp": thresholds.true_peak_ceiling / 10,
        "music_drop_db": thresholds.music_drop,
        "effect_offset": time(thresholds.effect_offset),
        "effect_reach": time(thresholds.effect_reach),
    })
}

/// L'alerte `raw` ; `None` pour un code inconnu, une erreur pour un
/// temps illisible.
fn flag(raw: Raw) -> Result<Option<Flag>, Failure> {
    let start = instant(&raw.start).ok_or(Failure::Unexpected)?;
    let end = instant(&raw.end).ok_or(Failure::Unexpected)?;
    let length = end.checked_sub(start).map_err(|_| Failure::Unexpected)?;
    let span = TimeRange::new(start, length).map_err(|_| Failure::Unexpected)?;
    let concern = match raw.code.as_str() {
        "voice_overlap" => Concern::VoiceOverlap,
        "dialogue_gap" => Concern::DialogueGap,
        "music_not_ducked" => Concern::MusicNotDucked(raw.drop_db.unwrap_or(0)),
        "effect_off_marker" => {
            let offset = raw.offset.as_deref().and_then(instant);
            Concern::EffectOffMarker(offset.ok_or(Failure::Unexpected)?)
        }
        "loudness" => Concern::Loudness(tenths(raw.lufs.ok_or(Failure::Unexpected)?)),
        "true_peak" => Concern::TruePeak(tenths(raw.dbtp.ok_or(Failure::Unexpected)?)),
        _ => return Ok(None),
    };
    Ok(Some(Flag {
        concern,
        span,
        tracks: raw.track_ids,
        clips: raw.clip_ids,
    }))
}

/// Un temps de la réponse : `"2.12"`, `"-0.08"` ou `"1/3"`.
fn instant(text: &str) -> Option<Timecode> {
    if let Some((num, den)) = text.split_once('/') {
        return Timecode::new(num.parse().ok()?, den.parse().ok()?).ok();
    }
    match text.strip_prefix('-') {
        Some(digits) => Timecode::ZERO
            .checked_sub(Timecode::from_decimal(digits).ok()?)
            .ok(),
        None => Timecode::from_decimal(text).ok(),
    }
}

/// `value` en dixièmes entiers.
#[expect(
    clippy::cast_possible_truncation,
    reason = "un niveau en décibels, arrondi au dixième, tient dans un i32"
)]
fn tenths(value: f64) -> i32 {
    (value * 10.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compact_time_reads_back_exactly_whatever_its_form()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(instant("2.12"), Some(Timecode::new(53, 25)?));
        assert_eq!(instant("-0.08"), Some(Timecode::new(-2, 25)?));
        assert_eq!(instant("1/3"), Some(Timecode::new(1, 3)?));
        assert_eq!(instant("deux"), None);
        Ok(())
    }

    #[test]
    fn an_unknown_code_is_passed_and_a_known_one_keeps_its_value()
    -> Result<(), Box<dyn std::error::Error>> {
        let raw = |code: &str| -> Result<Raw, serde_json::Error> {
            serde_json::from_value(json!({
                "code": code, "start": "0.48", "end": "5", "clip_ids": ["9"], "drop_db": 3,
            }))
        };
        assert_eq!(flag(raw("plus_tard")?).ok().flatten(), None);
        let known = flag(raw("music_not_ducked")?)
            .ok()
            .flatten()
            .ok_or("alerte")?;
        assert_eq!(known.concern, Concern::MusicNotDucked(3));
        assert_eq!(known.clips, [ItemId("9".to_owned())]);
        assert_eq!(known.span.end(), Timecode::new(5, 1)?);
        Ok(())
    }
}
