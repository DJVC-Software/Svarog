//! La prévision du brouillon (SV-463) dans la réponse du contrôle, sous
//! `forecast`. Un levier dont l'instant ne se relit pas garde sa phrase
//! sans endroit : il dit encore ce qui va avec plus de vues. Un levier
//! du créneau porte le créneau où aller (SV-480).

use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use crate::domain::{Forecast, ItemId, Lever, Outlook, Slot};

/// Les jours, du lundi au dimanche, comme le serveur les écrit.
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// La prévision, telle que le serveur l'écrit.
#[derive(Deserialize)]
pub(super) struct Raw {
    silent: Option<String>,
    posts: Option<usize>,
    median: Option<f64>,
    interval: Option<(f64, f64)>,
    explained: Option<f64>,
    #[serde(default)]
    levers: Vec<RawLever>,
}

/// Un levier, tel que le serveur l'écrit.
#[derive(Deserialize)]
pub(super) struct RawLever {
    factor: String,
    from: Option<String>,
    to: String,
    effect: f64,
    interval: (f64, f64),
    word: String,
    at: Option<String>,
    #[serde(default)]
    clip_ids: Vec<ItemId>,
    slot: Option<RawSlot>,
}

/// Un créneau, tel que le serveur l'écrit.
#[derive(Deserialize)]
pub(super) struct RawSlot {
    day: String,
    hour: u8,
}

/// Le créneau `slot` dans les arguments : `{ day, hour }`.
pub(super) fn written(slot: Slot) -> Option<Value> {
    let day = DAYS.get(slot.day)?;
    Some(json!({ "day": day, "hour": slot.hour.min(23) }))
}

/// Le créneau `raw` ; rien pour un jour inconnu.
fn read_slot(raw: &RawSlot) -> Option<Slot> {
    let day = DAYS.iter().position(|day| *day == raw.day)?;
    Some(Slot {
        day,
        hour: raw.hour.min(23),
    })
}

/// La prévision `raw` ; `None` si elle ne dit ni silence ni chiffres.
pub(super) fn forecast(raw: Raw, read: impl Fn(&str) -> Option<Timecode>) -> Option<Forecast> {
    if let Some(reason) = raw.silent {
        return Some(Forecast::Silent {
            reason,
            posts: raw.posts,
        });
    }
    let (low, high) = raw.interval?;
    let levers = raw.levers.into_iter().map(|lever| Lever {
        factor: lever.factor,
        from: lever.from,
        to: lever.to,
        effect: hundredths(lever.effect),
        interval: (hundredths(lever.interval.0), hundredths(lever.interval.1)),
        word: lever.word,
        at: lever.at.as_deref().and_then(&read),
        items: lever.clip_ids,
        slot: lever.slot.as_ref().and_then(read_slot),
    });
    Some(Forecast::Told(Outlook {
        median: hundredths(raw.median?),
        interval: (hundredths(low), hundredths(high)),
        posts: raw.posts.unwrap_or_default(),
        explained: signed(raw.explained.unwrap_or_default()),
        levers: levers.collect(),
    }))
}

/// Un rapport positif, en centièmes.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "un rapport de vues arrondi au centième, borné à zéro, tient dans un u32"
)]
fn hundredths(value: f64) -> u32 {
    (value.max(0.0) * 100.0).round().min(f64::from(u32::MAX)) as u32
}

/// Une part, en centièmes signés.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une part arrondie au centième et bornée tient dans un i32"
)]
fn signed(value: f64) -> i32 {
    (value * 100.0).round().clamp(-1e6, 1e6) as i32
}
