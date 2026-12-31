//! La prévision précoce à l'écran (SV-459) : la pastille « démarre fort »
//! ou « démarre lentement » sur la ligne d'un post, sa prévision à J+7 et
//! sa fourchette sur sa fiche, et la justesse des prévisions rejouées sur
//! les posts du créateur, dite en fréquences : « 8 fois sur 10 ».

use std::fmt::Write as _;

use egui::{Color32, Frame, Grid, Margin, RichText, Stroke, Ui};

use super::super::figures::count;
use super::super::view::{BAD, GOOD};
use super::named::times;
use crate::insight::engine::{Basis, Check, Forecast, Foresight, Sample, Start, Study};
use crate::window::style;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// La pastille d'un post qui démarre fort ou lentement ; rien sinon.
pub(super) fn badge(ui: &mut Ui, sample: &Sample) {
    let Some(forecast) = &sample.forecast else {
        return;
    };
    let Some(start) = forecast.start else {
        return;
    };
    let ink = tint(start);
    let shown = Frame::new()
        .stroke(Stroke::new(1.0, ink))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(6, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(start.name()).size(style::DETAIL).color(ink));
        });
    shown.response.on_hover_text(why(forecast));
}

/// La teinte d'une pastille : celle d'une hausse, ou d'une baisse.
const fn tint(start: Start) -> Color32 {
    match start {
        Start::Strong => GOOD,
        Start::Slow => BAD,
    }
}

/// Pourquoi la pastille : le centile, l'âge, la vitesse.
fn why(forecast: &Forecast) -> String {
    let base = format!(
        "{} ({}).",
        place(forecast.centile.unwrap_or_default()),
        age(forecast.age)
    );
    match forecast.start {
        Some(Start::Strong) => format!("{base} Sa vitesse des dernières heures tient."),
        _ => base,
    }
}

/// Un âge : « 6 h », « 3 j ».
pub(super) fn age(seconds: i64) -> String {
    if seconds >= 2 * DAY {
        format!("{} j", seconds / DAY)
    } else {
        format!("{} h", (seconds / HOUR).max(1))
    }
}

/// La prévision d'un post sur sa fiche : les vues à J+7, la fourchette, la
/// place au même âge, et la justesse rejouée à l'âge le plus proche.
pub(super) fn fiche(ui: &mut Ui, sample: &Sample, foresight: &Foresight) {
    let Some(forecast) = &sample.forecast else {
        return;
    };
    ui.add_space(8.0);
    style::heading(ui, "Prévision à J+7");
    ui.horizontal(|ui| {
        let views = format!("≈ {} vues", count(forecast.views));
        ui.label(RichText::new(views).strong().color(style::BRIGHT));
        ui.label(RichText::new(range(forecast)).color(style::MUTED));
        badge(ui, sample);
    });
    let mut said = vec![format!("Prévue à {}", age(forecast.age))];
    if let Some(centile) = forecast.centile {
        said.push(place(centile));
    }
    if let Some(check) = nearest(foresight, forecast.age) {
        said.push(justness(&check));
    }
    ui.label(
        RichText::new(said.join(" · "))
            .size(style::DETAIL)
            .color(style::MUTED),
    );
}

/// Sa place au même âge : au-dessus ou au-dessous de tous, ou son centile.
fn place(centile: f64) -> String {
    if centile >= 99.5 {
        "au-dessus de tous les posts d'avant de son compte au même âge".to_owned()
    } else if centile < 0.5 {
        "au-dessous de tous les posts d'avant de son compte au même âge".to_owned()
    } else {
        format!("{centile:.0}e centile de son compte au même âge")
    }
}

/// La fourchette, ou pourquoi elle reste large.
fn range(forecast: &Forecast) -> String {
    match (forecast.range, forecast.basis) {
        (Some((low, high)), basis) => {
            let whose = if basis == Basis::Account {
                "de ce compte"
            } else {
                "du réseau"
            };
            format!(
                "8 fois sur 10 entre {} et {}, d'après les erreurs passées {whose}",
                count(low),
                count(high)
            )
        }
        (None, _) => "fourchette large : moins de 20 prévisions passées à comparer".to_owned(),
    }
}

/// La justesse rejouée à l'âge rapporté le plus proche en deçà de `age`.
fn nearest(foresight: &Foresight, age: i64) -> Option<Check> {
    foresight
        .checks
        .iter()
        .rev()
        .find(|check| check.hours * HOUR <= age && check.framed > 0)
        .copied()
}

/// « à +6 h, justes 8 fois sur 10 sur tes posts (33 sur 41) ».
fn justness(check: &Check) -> String {
    format!(
        "à +{} h, ces prévisions ont été justes {} fois sur 10 sur tes posts ({} sur {})",
        check.hours,
        tenths(check),
        check.inside,
        check.framed
    )
}

/// La part des fourchettes tenues, en dixièmes arrondis.
#[expect(clippy::cast_precision_loss, reason = "des comptes de posts")]
fn tenths(check: &Check) -> String {
    format!(
        "{:.0}",
        (10.0 * check.inside as f64 / check.framed.max(1) as f64).round()
    )
}

/// La carte de la justesse des prévisions, rejouée sur l'histoire.
pub(super) fn card(ui: &mut Ui, foresight: &Foresight) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Prévisions précoces");
        let best = foresight
            .checks
            .iter()
            .filter(|c| c.framed > 0)
            .max_by_key(|c| c.framed);
        let said = best.map_or_else(
            || {
                "Pas encore assez de posts suivis depuis leur première heure pour juger les \
                 prévisions."
                    .to_owned()
            },
            |check| format!("Rejouées sur l'histoire : {}.", justness(check)),
        );
        ui.label(RichText::new(said).color(style::MUTED));
        ui.add_space(6.0);
        Grid::new("analyse-previsions")
            .num_columns(4)
            .spacing([24.0, 6.0])
            .show(ui, |ui| {
                for head in [
                    "Prévue à",
                    "Posts rejoués",
                    "Erreur médiane",
                    "Dans la fourchette",
                ] {
                    ui.label(RichText::new(head).size(style::DETAIL).color(style::MUTED));
                }
                ui.end_row();
                for check in &foresight.checks {
                    row(ui, check);
                }
            });
    });
}

/// La ligne d'un âge rejoué.
fn row(ui: &mut Ui, check: &Check) {
    ui.label(format!("+{} h", check.hours));
    ui.label(check.posts.to_string());
    let error = check.error.map_or_else(
        || "—".to_owned(),
        |error| format!("à {} près", times(error.exp())),
    );
    ui.label(error).on_hover_text(
        "La moitié des prévisions tombaient plus près que ce rapport des vraies vues à J+7.",
    );
    let inside = if check.framed == 0 {
        "—".to_owned()
    } else {
        format!(
            "{} fois sur 10 ({} sur {})",
            tenths(check),
            check.inside,
            check.framed
        )
    };
    ui.label(RichText::new(inside).strong());
    ui.end_row();
}

/// La section du rapport pour l'agent : la justesse rejouée, puis chaque
/// post jeune et sa prévision.
pub(super) fn report(text: &mut String, study: &Study) {
    // Écrire dans une `String` n'échoue pas.
    let _ = writeln!(
        text,
        "\n## Prévisions précoces (vues à J+7)\n\nRejouées sur les posts terminés, chacun \
         prévu avec ce qu'on savait alors :\n"
    );
    for check in &study.foresight.checks {
        let error = check
            .error
            .map_or_else(|| "—".to_owned(), |error| times(error.exp()));
        let _ = writeln!(
            text,
            "- +{} h : {} posts, erreur médiane {error}, dans la fourchette {} sur {}",
            check.hours, check.posts, check.inside, check.framed
        );
    }
    let young = study
        .samples
        .iter()
        .filter_map(|s| Some((s, s.forecast.as_ref()?)));
    for (sample, forecast) in young {
        let start = forecast.start.map_or("", Start::name);
        let _ = writeln!(
            text,
            "- {} à {} : {} vues, ≈ {} à J+7 ({}) {start}",
            sample.key,
            age(forecast.age),
            count(sample.views),
            count(forecast.views),
            range(forecast),
        );
    }
}
