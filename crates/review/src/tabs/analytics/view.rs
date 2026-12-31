//! La Vue d'ensemble de Diffusion (SV-370, SV-409) : la période, l'heure
//! des chiffres et le bouton Actualiser ; ce qui a échoué ; les totaux en
//! tuiles ; les graphiques (`charts.rs`) ; une carte par compte
//! (`cards.rs`) ; le classement.

use egui::{Button, Color32, Grid, RichText, Ui};

use super::Analytics;
use super::{cards, charts, figures, study};
use crate::buffer::{Board, Line, Period, compute, stamp};
use crate::tabs::network;
use crate::window::style;

/// Une hausse, et un score au-dessus du compte médian : la teinte de la
/// barre des onglets.
pub(super) const GOOD: Color32 = Color32::from_rgb(79, 209, 165);
/// Une baisse.
pub(super) const BAD: Color32 = Color32::from_rgb(235, 110, 100);

/// La vue.
pub(super) fn show(ui: &mut Ui, analytics: &mut Analytics) {
    head(ui, analytics);
    ui.add_space(12.0);
    told(ui, analytics);
    let Some(board) = analytics
        .survey
        .as_ref()
        .map(|s| compute(s, analytics.period))
    else {
        return;
    };
    totals(ui, &board);
    ui.add_space(16.0);
    study::starting(ui, analytics);
    let marks = study::marks(analytics);
    if let Some(survey) = &analytics.survey {
        let shown = (survey, analytics.period);
        charts::show(ui, shown, &mut analytics.choice, &marks);
        ui.add_space(16.0);
        cards::show(ui, &board);
        ui.add_space(16.0);
        ranking(ui, &board);
    }
}

/// La période, l'heure des chiffres et Actualiser.
fn head(ui: &mut Ui, analytics: &mut Analytics) {
    ui.horizontal(|ui| {
        for (period, name) in [(Period::Week, "7 jours"), (Period::Month, "30 jours")] {
            if ui
                .selectable_label(analytics.period == period, name)
                .clicked()
            {
                analytics.period = period;
            }
        }
        ui.add_space(16.0);
        let idle = analytics.pending.is_none() && !analytics.keys.is_empty();
        if ui.add_enabled(idle, Button::new("Actualiser")).clicked() {
            analytics.refresh();
        }
        // Les chiffres gardés restent datés pendant qu'ils se mettent à
        // jour (SV-416).
        let shown = analytics.survey.as_ref();
        let when = match (shown, analytics.pending.is_some()) {
            (None, true) => "Relève en cours…".to_owned(),
            (None, false) => String::new(),
            (Some(survey), running) => {
                let update = if running { " · mise à jour…" } else { "" };
                format!("Chiffres relevés {}{update}", stamp(survey.at))
            }
        };
        ui.label(RichText::new(when).color(style::MUTED));
    });
}

/// Ce que la dernière relève n'a pas rendu.
fn told(ui: &mut Ui, analytics: &Analytics) {
    let mut said: Vec<String> = analytics
        .survey
        .iter()
        .flat_map(|survey| survey.failures.iter().map(ToString::to_string))
        .collect();
    if analytics.lost {
        said.push("la relève s'est arrêtée sans réponse".to_owned());
    }
    for line in &said {
        ui.label(RichText::new(line).color(style::TOLD));
    }
    if !said.is_empty() {
        ui.add_space(12.0);
    }
}

/// Les totaux de la période, une tuile par compteur.
fn totals(ui: &mut Ui, board: &Board) {
    let total = &board.total;
    let tiles = [
        ("Vues", figures::count(total.views)),
        ("Réactions", figures::count(total.reactions)),
        ("Commentaires", figures::count(total.comments)),
        ("Partages", figures::count(total.shares)),
        ("Posts", figures::count(f64::from(total.posts))),
        ("Engagement", figures::percent(total.engagement())),
    ];
    let heading = format!("Sur {} jours", board.period.days());
    ui.label(RichText::new(heading).color(style::MUTED));
    ui.add_space(6.0);
    ui.columns(tiles.len(), |columns| {
        for (column, (name, value)) in columns.iter_mut().zip(&tiles) {
            style::card().show(column, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(*name).size(12.0).color(style::MUTED));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(value)
                        .size(26.0)
                        .strong()
                        .color(Color32::WHITE),
                );
            });
        }
    });
}

/// Le classement des comptes.
fn ranking(ui: &mut Ui, board: &Board) {
    const HEADS: [&str; 8] = [
        "Compte",
        "Réseau",
        "Organisation",
        "Posts",
        "Vues par post",
        "Engagement",
        "Score",
        "Tendance",
    ];
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Classement");
        Grid::new("analytique-classement")
            .num_columns(HEADS.len())
            .spacing([28.0, 10.0])
            .striped(true)
            .show(ui, |ui| {
                for head in HEADS {
                    ui.label(RichText::new(head).color(style::MUTED));
                }
                ui.end_row();
                for line in &board.lines {
                    row(ui, line);
                }
            });
    });
}

/// La ligne d'un compte : un compte sans post ou déconnecté en retrait,
/// le score au-dessus du médian et la tendance en couleur.
fn row(ui: &mut Ui, line: &Line) {
    let account = &line.account;
    let quiet = line.rank() > 0;
    let ink = if quiet {
        style::MUTED
    } else {
        Color32::from_gray(230)
    };
    let name = if account.disconnected {
        format!("{} (déconnecté)", account.name)
    } else {
        account.name.clone()
    };
    ui.label(RichText::new(name).strong().color(ink));
    network::badge(ui, &account.network);
    ui.label(RichText::new(&account.pack).color(style::MUTED));
    let harvest = &line.harvest;
    for cell in [
        figures::count(f64::from(harvest.posts)),
        figures::count(harvest.views_per_post()),
        figures::percent(harvest.engagement()),
    ] {
        ui.label(RichText::new(cell).color(ink));
    }
    standing(ui, line, ink);
    ui.end_row();
}

/// Le score et la tendance d'une ligne, en couleur quand ils disent
/// quelque chose ; `ink` sinon.
fn standing(ui: &mut Ui, line: &Line, ink: Color32) {
    let active = line.rank() == 0;
    let score = if active {
        figures::score(line.score)
    } else {
        "—".to_owned()
    };
    let lead = active && line.score >= 100.0;
    ui.label(
        RichText::new(score)
            .strong()
            .color(if lead { GOOD } else { ink }),
    );
    ui.label(RichText::new(figures::trend(line.trend)).color(trend_color(line.trend, ink)));
}

/// La teinte d'une tendance : verte en hausse, rouge en baisse, `ink`
/// quand elle ne dit rien.
pub(super) fn trend_color(trend: Option<f64>, ink: Color32) -> Color32 {
    match trend {
        Some(trend) if trend >= 0.5 => GOOD,
        Some(trend) if trend <= -0.5 => BAD,
        _ => ink,
    }
}
