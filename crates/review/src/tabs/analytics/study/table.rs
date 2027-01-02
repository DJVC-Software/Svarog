//! Le tableau des posts de l'Analyse (SV-437) : triable par date, vues,
//! performance relative ou engagement ; filtrable par réseau, compte,
//! série et période. Un clic sur un post ouvre son détail.

use egui::{Grid, RichText, Ui};

use super::super::figures::{count, percent};
use super::super::view::{BAD, GOOD};
use super::early;
use super::filters;
use super::named::{self, times};
use crate::buffer::{Account, stamp};
use crate::insight::catalog::Catalog;
use crate::insight::engine::{Factor, Maturity, OVER, Sample, Trait, UNDER};
use crate::tabs::network;
use crate::window::style;

const DAY: i64 = 86_400;
/// Les lignes montrées, au plus.
const ROWS: usize = 40;
/// Le texte d'un post dans le tableau, en caractères.
const TEXT: usize = 48;

/// L'ordre du tableau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Sort {
    #[default]
    Date,
    Views,
    Relative,
    Engagement,
}

/// Les filtres et l'ordre du tableau, et le post ouvert.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Look {
    pub network: Option<String>,
    pub account: Option<String>,
    pub series: Option<String>,
    /// Les derniers jours ; tout sans.
    pub days: Option<i64>,
    pub sort: Sort,
    pub open: Option<String>,
}

/// Ce que le tableau montre.
pub(super) struct Rows<'a> {
    pub samples: &'a [Sample],
    pub accounts: &'a [Account],
    pub catalog: &'a Catalog,
    pub text: &'a dyn Fn(&str) -> String,
}

/// Les filtres, puis le tableau.
pub(super) fn show(ui: &mut Ui, rows: &Rows<'_>, look: &mut Look, now: i64) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Posts");
        filters::show(ui, rows, look);
        ui.add_space(8.0);
        let mut shown: Vec<&Sample> = rows.samples.iter().filter(|s| kept(s, look, now)).collect();
        order(&mut shown, look.sort);
        if shown.is_empty() {
            ui.label(RichText::new("Aucun post avec ces filtres.").color(style::MUTED));
            return;
        }
        table(ui, rows, &shown, look);
        if shown.len() > ROWS {
            let more = format!(
                "Et {} posts de plus : affine les filtres.",
                shown.len() - ROWS
            );
            ui.label(RichText::new(more).size(style::DETAIL).color(style::MUTED));
        }
    });
}

/// Vrai si `sample` passe les filtres de `look`.
fn kept(sample: &Sample, look: &Look, now: i64) -> bool {
    let series = sample.level(Factor::Series);
    look.network.as_ref().is_none_or(|n| *n == sample.network)
        && look.account.as_ref().is_none_or(|a| *a == sample.account)
        && look.series.as_deref().is_none_or(|s| series == Some(s))
        && look.days.is_none_or(|days| sample.at >= now - days * DAY)
}

fn order(shown: &mut [&Sample], sort: Sort) {
    let key = |sample: &Sample| match sort {
        // Une date tient dans un f64 à la seconde près jusqu'en l'an 285 millions.
        #[allow(clippy::cast_precision_loss)]
        Sort::Date => sample.at as f64,
        Sort::Views => sample.views,
        Sort::Relative => sample.relative.unwrap_or(-1.0),
        Sort::Engagement => sample.engagement,
    };
    shown.sort_by(|a, b| key(b).total_cmp(&key(a)));
}

/// Le tableau lui-même ; un clic sur le texte d'un post l'ouvre.
fn table(ui: &mut Ui, rows: &Rows<'_>, shown: &[&Sample], look: &mut Look) {
    const HEADS: [&str; 8] = [
        "Date",
        "Réseau",
        "Texte",
        "Vues",
        "×",
        "Engagement",
        "Accroche",
        "Format",
    ];
    Grid::new("analyse-posts")
        .num_columns(HEADS.len())
        .spacing([20.0, 8.0])
        .striped(true)
        .show(ui, |ui| {
            for head in HEADS {
                ui.label(RichText::new(head).color(style::MUTED));
            }
            ui.end_row();
            for sample in shown.iter().take(ROWS) {
                row(ui, rows, sample, look);
                ui.end_row();
            }
        });
}

/// Une ligne du tableau.
fn row(ui: &mut Ui, rows: &Rows<'_>, sample: &Sample, look: &mut Look) {
    ui.label(
        RichText::new(stamp(sample.at))
            .size(style::DETAIL)
            .color(style::MUTED),
    );
    network::badge(ui, &sample.network);
    let whole = (rows.text)(&sample.key);
    let text = if whole.is_empty() {
        "(sans texte)".to_owned()
    } else {
        abridged(&whole, TEXT)
    };
    let open = look.open.as_deref() == Some(sample.key.as_str());
    let label = ui.selectable_label(open, &text);
    // Un texte abrégé se lit entier au survol (guide de design, § 1).
    let label = if text == whole {
        label
    } else {
        label.on_hover_text(whole)
    };
    if label.clicked() {
        look.open = (!open).then(|| sample.key.clone());
    }
    ui.label(count(sample.views));
    ui.horizontal(|ui| {
        relative(ui, sample);
        early::badge(ui, sample);
    });
    ui.label(percent(sample.engagement));
    for factor in [Factor::Hook, Factor::Format] {
        let level = sample.level(factor).map(|level| Trait {
            factor,
            level: level.to_owned(),
        });
        let name = level.map_or_else(
            || "—".to_owned(),
            |found| named::level(rows.catalog, &found),
        );
        ui.label(RichText::new(name).color(style::MUTED));
    }
}

/// `text` tenu en `most` caractères, « … » compris quand il est coupé.
pub(super) fn abridged(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// La performance relative, teintée quand le post sort de l'ordinaire ;
/// « trop récent » avant 72 h, « ≈ » quand ses vues à J+7 sont prolongées.
pub(super) fn relative(ui: &mut Ui, sample: &Sample) {
    if sample.maturity == Maturity::TooRecent {
        ui.label(RichText::new("trop récent").color(style::MUTED))
            .on_hover_text("Moins de 72 h : un post se compare par ses vues à J+7.");
        return;
    }
    let Some(value) = sample.relative else {
        ui.label(RichText::new("—").color(style::MUTED));
        return;
    };
    let ink = if value > OVER {
        GOOD
    } else if value < UNDER {
        BAD
    } else {
        style::BRIGHT
    };
    let (mark, why) = match sample.maturity {
        Maturity::Projected => (
            "≈",
            Some("Vues à J+7 prolongées par la pente de ses derniers relevés."),
        ),
        Maturity::Late => (
            "",
            Some(
                "Vu pour la première fois après J+7 : ses vues à J+7 sont ramenées par ses premiers relevés.",
            ),
        ),
        Maturity::Measured | Maturity::TooRecent => ("", None),
    };
    let shown = ui.label(
        RichText::new(format!("{mark}{}", times(value)))
            .strong()
            .color(ink),
    );
    if let Some(why) = why {
        shown.on_hover_text(why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_post_text_is_abridged_with_an_ellipsis() {
        let long = "POV : tu découvres enfin la bonne méthode #pov #fyp";
        assert_eq!(
            abridged(long, 48),
            "POV : tu découvres enfin la bonne méthode #pov…"
        );
        assert_eq!(abridged(long, 20), "POV : tu découvres…");
    }

    #[test]
    fn a_short_post_text_is_shown_whole() {
        assert_eq!(abridged("Nouvelle vidéo", 14), "Nouvelle vidéo");
    }
}
