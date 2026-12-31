//! Les niveaux qu'un brouillon peut prendre (SV-463, SV-480), facteur
//! par facteur, et leurs poids sur les colonnes du modèle : chaque
//! tranche de durée et de cadence, avec ou sans sous-titres, musique,
//! texte, voix et coupe avant 3 s, chaque accroche et chaque série
//! connues, chacun des 56 créneaux, et pour chacun « inconnu », la
//! moyenne du réseau.

use super::terms::{self, Net};
use super::{Level, Steer};
use crate::insight::engine::bands::{CUTS, DURATIONS, upper};
use crate::insight::engine::clock::{BANDS, DAYS};
use crate::insight::engine::model::design::Role;
use crate::insight::engine::sample::{Factor, Trait};

/// Un niveau, ses poids, et ce qu'on peut en faire.
pub(super) struct Choice {
    /// Comment le serveur le reconnaît ; `mean` et `lever` posés plus tard.
    pub level: Level,
    /// Son nom, dans un levier.
    pub label: String,
    pub weights: Vec<f64>,
    /// Vrai s'il a sa colonne : seul un niveau qui a la sienne est un but.
    pub own: bool,
    /// Vrai si un brouillon peut le porter, et part donc au serveur.
    pub draftable: bool,
}

/// Un facteur que le montage fixe, et ses niveaux.
pub(super) struct Steered {
    pub steer: Steer,
    pub choices: Vec<Choice>,
}

/// Les niveaux de chaque facteur que le montage fixe, pour `net`.
pub(super) fn all(net: &Net<'_>) -> Vec<Steered> {
    [
        Steer::Duration,
        Steer::Cuts,
        Steer::Subtitles,
        Steer::Music,
        Steer::Hook,
        Steer::OpeningText,
        Steer::OpeningVoice,
        Steer::OpeningCut,
        Steer::Slot,
        Steer::Series,
    ]
    .into_iter()
    .map(|steer| {
        let mut choices = match steer {
            Steer::Duration => banded(net, Factor::Duration, &DURATIONS),
            Steer::Cuts => banded(net, Factor::Cuts, &CUTS),
            Steer::Slot => slots(net),
            Steer::Hook => labelled(net, Factor::Hook),
            Steer::Series => labelled(net, Factor::Series),
            Steer::Subtitles
            | Steer::Music
            | Steer::OpeningText
            | Steer::OpeningVoice
            | Steer::OpeningCut => (steer.factors().iter())
                .flat_map(|factor| either(net, *factor))
                .collect(),
        };
        choices.push(unknown(net, steer));
        Steered { steer, choices }
    })
    .collect()
}

/// Un niveau de `factor` nommé `name`, décrit par `level`.
fn named(net: &Net<'_>, factor: Factor, name: &str, level: Level) -> Choice {
    let mut weights = net.zeros();
    let found = Trait {
        factor,
        level: name.to_owned(),
    };
    let own = terms::level(net, &found, &mut weights);
    Choice {
        level: Level {
            name: Some(name.to_owned()),
            ..level
        },
        label: name.to_owned(),
        weights,
        own,
        draftable: true,
    }
}

/// Les tranches de `table`, chacune avec ses bornes.
fn banded(net: &Net<'_>, factor: Factor, table: &[(f64, &'static str)]) -> Vec<Choice> {
    (table.iter().enumerate())
        .map(|(rank, (low, name))| {
            let level = Level {
                min: Some(*low),
                max: upper(table, rank),
                ..Level::default()
            };
            named(net, factor, name, level)
        })
        .collect()
}

/// « avec » et « sans ».
fn either(net: &Net<'_>, factor: Factor) -> Vec<Choice> {
    [("avec", true), ("sans", false)]
        .into_iter()
        .map(|(name, value)| {
            let level = Level {
                value: Some(value),
                ..Level::default()
            };
            named(net, factor, name, level)
        })
        .collect()
}

/// Les 56 créneaux, chacun avec son jour et ses heures : le créneau
/// prévu en est un, et un but s'il a une colonne, de son jour, de sa
/// tranche ou de lui-même.
fn slots(net: &Net<'_>) -> Vec<Choice> {
    let mut found = Vec::new();
    for (day, named) in DAYS.iter().enumerate() {
        for (band, hours) in BANDS.iter().enumerate() {
            let slot = format!("{named} {hours}");
            let mut weights = net.zeros();
            let mut own = false;
            let whole = (Factor::Slot, slot.as_str());
            for (factor, level) in [(Factor::Weekday, *named), (Factor::Hour, *hours), whole] {
                let level = Trait {
                    factor,
                    level: level.to_owned(),
                };
                own |= terms::level(net, &level, &mut weights);
            }
            let start = band_hours(band);
            let level = Level {
                day: Some(day),
                min: Some(start),
                max: Some(start + 3.0),
                ..Level::default()
            };
            let mut choice = named_level(slot, level, weights);
            choice.own = own;
            found.push(choice);
        }
    }
    found
}

/// L'heure où commence la tranche `band`, de trois heures.
fn band_hours(band: usize) -> f64 {
    f64::from(u8::try_from(band * 3).unwrap_or(u8::MAX))
}

/// Un niveau nommé `name`, ses poids déjà posés.
fn named_level(name: String, level: Level, weights: Vec<f64>) -> Choice {
    Choice {
        level: Level {
            name: Some(name.clone()),
            ..level
        },
        label: name,
        weights,
        own: false,
        draftable: true,
    }
}

/// Les niveaux de `factor` qui ont leur colonne, puis les autres
/// ensemble ; pour l'accroche, aussi aucune accroche.
fn labelled(net: &Net<'_>, factor: Factor) -> Vec<Choice> {
    let columns = &net.fit.design.columns;
    let mut found: Vec<Choice> = (columns.iter())
        .filter_map(|column| match &column.role {
            Role::Level(level) if level.factor == factor => Some(level.level.clone()),
            _ => None,
        })
        .map(|name| named(net, factor, &name, Level::default()))
        .collect();
    let mut hidden = |role: Role, level: Level| {
        if let Some(at) = columns.iter().position(|column| column.role == role) {
            let mut weights = net.zeros();
            weights[at] = 1.0;
            found.push(Choice {
                level,
                label: String::new(),
                weights,
                own: false,
                draftable: true,
            });
        }
    };
    let rest = Level {
        rest: true,
        ..Level::default()
    };
    hidden(Role::Rare(factor), rest);
    if factor == Factor::Hook {
        let absent = Level {
            absent: true,
            ..Level::default()
        };
        hidden(Role::Absent(factor), absent);
    }
    found
}

/// « Inconnu » : la moyenne du réseau sur les colonnes du facteur.
fn unknown(net: &Net<'_>, steer: Steer) -> Choice {
    let mut weights = net.zeros();
    for factor in steer.factors() {
        terms::marginal(net, *factor, &mut weights);
    }
    Choice {
        level: Level::default(),
        label: String::new(),
        weights,
        own: false,
        draftable: true,
    }
}
