//! « Ce qui a changé » (SV-461) : les comptes dont l'ordinaire a changé,
//! et les formats, accroches et séries qui s'usent à force d'être répétés
//! de près. Une rupture dit sa date et l'écart (« depuis le 05/12, ton
//! ordinaire a changé (×2,2) ») ; une usure, son effet par répétition, son
//! mot et sa barre d'incertitude. Rien quand rien n'a changé.

use std::fmt::Write as _;

use egui::{Label, RichText, Ui};

use super::super::view::{BAD, GOOD};
use super::interval::{badge, strip};
use super::named::{self, times};
use crate::buffer::{Account, paris};
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Cause, Shift, Study, Wear};
use crate::tabs::network;
use crate::window::style;

/// Les usures montrées, au plus ; le rapport les donne toutes.
const WEAR: usize = 3;

/// Le jour `at`, à Paris : « 05/12 », l'année en plus si elle n'est pas
/// celle de `now`.
pub(super) fn date(at: i64, now: i64) -> String {
    let (day, year) = (paris::to_paris(at), paris::to_paris(now).year);
    if day.year == year {
        format!("{:02}/{:02}", day.day, day.month)
    } else {
        format!("{:02}/{:02}/{}", day.day, day.month, day.year)
    }
}

/// « depuis le 05/12, ton ordinaire a changé (×2,2) ».
pub(super) fn sentence(shift: &Shift, now: i64) -> String {
    format!(
        "depuis le {}, ton ordinaire a changé ({})",
        date(shift.at, now),
        times(shift.factor)
    )
}

/// Ce qui explique une rupture, en une ligne.
fn why(shift: &Shift) -> String {
    match shift.cause {
        Cause::Measure => format!(
            "{} compte les vues des Shorts autrement depuis le 31/03/2025 · {} posts depuis · \
             tes posts se comparent à ceux d'après",
            network::name(&shift.network),
            shift.posts
        ),
        Cause::Detected => format!(
            "rupture repérée dans tes vues à J+7 · {} posts depuis · tes posts se comparent \
             maintenant à ce nouvel ordinaire",
            shift.posts
        ),
    }
}

/// « Format : Avant / Après s'use », ou « pourrait s'user » pour une piste.
fn worn(catalog: &Catalog, wear: &Wear) -> String {
    let verb = if wear.holds {
        "s'use"
    } else {
        "pourrait s'user"
    };
    let level = named::level(catalog, &wear.found);
    format!("{} : {level} {verb}", wear.found.factor.name())
}

/// La carte, si quelque chose a changé.
pub(super) fn card(ui: &mut Ui, study: &Study, names: (&Catalog, &[Account]), now: i64) {
    if study.shifts.is_empty() && study.wear.is_empty() {
        return;
    }
    let (catalog, accounts) = names;
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Ce qui a changé");
        for shift in &study.shifts {
            shifted(ui, shift, accounts, now);
        }
        // Un niveau une fois, à sa ligne la plus sûre : la même usure vue
        // sur tous les réseaux et sur l'un d'eux ne se dit pas deux fois.
        let mut seen = Vec::new();
        let distinct = study.wear.iter().filter(|wear| {
            let fresh = !seen.contains(&&wear.found);
            seen.push(&wear.found);
            fresh
        });
        for wear in distinct.take(WEAR) {
            used(ui, catalog, wear);
        }
    });
    ui.add_space(16.0);
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(style::DETAIL).color(style::MUTED)
}

/// La ligne d'une rupture.
fn shifted(ui: &mut Ui, shift: &Shift, accounts: &[Account], now: i64) {
    let ink = if shift.factor >= 1.0 { GOOD } else { BAD };
    let name = accounts
        .iter()
        .find(|account| account.id == shift.account)
        .map_or(shift.account.as_str(), |account| account.name.as_str());
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(times(shift.factor))
                .size(18.0)
                .strong()
                .color(ink),
        );
        ui.add_space(4.0);
        network::badge(ui, &shift.network);
        ui.label(RichText::new(name).strong().color(style::BRIGHT));
        ui.label(RichText::new(sentence(shift, now)).color(style::BRIGHT));
    });
    ui.add(Label::new(small(&why(shift))).truncate());
    ui.add_space(10.0);
}

/// La ligne d'une usure.
fn used(ui: &mut Ui, catalog: &Catalog, wear: &Wear) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(times(wear.ratio.effect))
                .size(18.0)
                .strong()
                .color(BAD),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(worn(catalog, wear))
                .strong()
                .color(style::BRIGHT),
        );
    });
    ui.horizontal(|ui| {
        strip(ui, &wear.ratio, BAD);
        if let Some(word) = wear.word {
            ui.add_space(4.0);
            badge(ui, word, BAD);
        }
        ui.add_space(6.0);
        ui.add(Label::new(small(&proof(catalog, wear))).truncate());
    });
    ui.add_space(10.0);
}

/// « 27 répétitions · à chaque répétition rapprochée (30 jours) · sur
/// `TikTok` ».
fn proof(catalog: &Catalog, wear: &Wear) -> String {
    let scope = named::scope(catalog, &wear.scope);
    let mut said = format!(
        "{} répétitions · {} à chaque répétition dans les 30 jours",
        wear.posts,
        times(wear.ratio.effect)
    );
    if !scope.is_empty() {
        let _ = write!(said, " · {scope}");
    }
    said
}

/// Les ruptures et les usures, pour le rapport de l'agent.
/// Les dates y portent leur année : le rapport se relit plus tard.
pub(super) fn report(text: &mut String, study: &Study, catalog: &Catalog) {
    if study.shifts.is_empty() && study.wear.is_empty() {
        return;
    }
    // Écrire dans une `String` n'échoue pas.
    let _ = writeln!(text, "## Ce qui a changé\n");
    for shift in &study.shifts {
        let _ = writeln!(
            text,
            "- Compte {} ({}) : {} — {}.",
            shift.account,
            network::name(&shift.network),
            // Comparé à 1970, le jour porte son année.
            sentence(shift, 0),
            why(shift)
        );
    }
    for wear in &study.wear {
        let word = wear.word.map_or("", |word| word.name());
        let _ = writeln!(
            text,
            "- {} ({word}, {} à {} à 95 %) : {}.",
            worn(catalog, wear),
            times(wear.ratio.low),
            times(wear.ratio.high),
            proof(catalog, wear)
        );
    }
    let _ = writeln!(text);
}
