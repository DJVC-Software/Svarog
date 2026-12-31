//! Le détail d'un post (SV-437) : sa courbe de vues dans le temps, sa
//! fiche, sa place face à la médiane de son compte, les liens vers le
//! post et son projet, ses statistiques importées des réseaux (SV-440),
//! et ses étiquettes, que la main corrige.

use egui::{Align2, ComboBox, FontId, Grid, Pos2, RichText, Sense, Shape, Stroke, Ui, vec2};

use super::super::figures::count;
use super::early;
use super::named::times;
use super::report::facts;
use super::table::relative;
use super::watched;
use crate::buffer::stamp;
use crate::insight::Archive;
use crate::insight::archive::Entry;
use crate::insight::catalog::{Catalog, Entry as Named};
use crate::insight::engine::{Foresight, Maturity, Sample};
use crate::insight::guess::resolved;
use crate::insight::labels::Axis;
use crate::look::ACCENT;
use crate::tabs::network;
use crate::window::style;

/// La hauteur de la courbe.
const CURVE: f32 = 120.0;
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

/// La carte du post `sample`, et sa prévision d'après `foresight`.
pub(super) fn show(
    ui: &mut Ui,
    archive: &mut Archive,
    catalog: &Catalog,
    (sample, foresight): (&Sample, &Foresight),
) {
    let Some(entry) = archive
        .entries
        .iter()
        .find(|entry| entry.key == sample.key)
        .cloned()
    else {
        return;
    };
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            network::badge(ui, &sample.network);
            ui.label(RichText::new(stamp(sample.at)).color(style::MUTED));
            relative(ui, sample);
        });
        ui.add_space(6.0);
        let text = if entry.post.sheet.text.is_empty() {
            "(sans texte)"
        } else {
            &entry.post.sheet.text
        };
        ui.label(RichText::new(text).color(style::BRIGHT));
        ui.add_space(8.0);
        standing(ui, sample);
        early::fiche(ui, sample, foresight);
        links(ui, archive, &entry);
        ui.add_space(10.0);
        ui.columns(2, |columns| {
            if let [left, right] = columns {
                curve(left, &entry);
                left.add_space(12.0);
                let watch = archive.watch.get(&entry.key);
                watched::show(left, watch, sample);
                labels(right, archive, catalog, &entry);
            }
        });
    });
}

/// La place du post face à son compte, à âge égal.
fn standing(ui: &mut Ui, sample: &Sample) {
    let week = sample.week.unwrap_or(sample.views);
    let how = match sample.maturity {
        Maturity::Projected => " (prolongées par la pente de ses derniers relevés)",
        Maturity::Late => " (ramenées depuis ses premiers relevés, après J+7)",
        Maturity::Measured | Maturity::TooRecent => "",
    };
    let said = match (sample.maturity, sample.relative.filter(|r| *r > 0.0)) {
        (Maturity::TooRecent, _) => format!(
            "{} vues. Trop récent pour se comparer : un post se compare par ses vues à J+7, \
             à partir de 72 h.",
            count(sample.views)
        ),
        (_, Some(relative)) => format!(
            "{} vues à J+7{how} : {} la médiane des 20 posts d'avant de son compte ({} vues à \
             J+7).",
            count(week),
            times(relative),
            count(week / relative),
        ),
        (_, None) => format!(
            "{} vues. Pas encore de comparaison : il faut 3 posts avant lui sur son compte.",
            count(sample.views)
        ),
    };
    ui.label(RichText::new(said).color(style::MUTED));
}

/// Le lien vers le post, et le projet de la vidéo quand elle vient de
/// Svarog.
fn links(ui: &mut Ui, archive: &Archive, entry: &Entry) {
    let tags = entry.post.sheet.hashtags();
    if !tags.is_empty() {
        let tags: Vec<String> = tags.iter().map(|tag| format!("#{tag}")).collect();
        ui.label(
            RichText::new(tags.join(" "))
                .size(style::DETAIL)
                .color(style::MUTED),
        );
    }
    let link = &entry.post.sheet.link;
    if !link.is_empty() {
        ui.hyperlink_to("Voir le post", link);
    }
    if let Some(video) = archive.video_of(&entry.key) {
        let project = format!("Projet : {}", video.project.display());
        ui.label(
            RichText::new(project)
                .size(style::DETAIL)
                .color(style::MUTED),
        );
        ui.label(
            RichText::new(facts(video))
                .size(style::DETAIL)
                .color(style::MUTED),
        );
    }
}

/// Les vues relevées depuis la publication, au pinceau.
fn curve(ui: &mut Ui, entry: &Entry) {
    style::heading(ui, "Vues depuis la publication");
    if entry.points.len() < 2 {
        let said = "Une seule relève pour l'instant : la courbe se dessine au fil des visites.";
        ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), CURVE), Sense::hover());
    let painter = ui.painter_at(rect);
    let start = entry.post.at;
    let span = entry
        .points
        .iter()
        .map(|p| p.at - start)
        .max()
        .unwrap_or(HOUR)
        .max(HOUR);
    let top = entry.points.iter().map(|p| p.views).fold(1.0, f64::max);
    let line: Vec<Pos2> = entry
        .points
        .iter()
        .map(|point| {
            let x = rect.left() + rect.width() * share(point.at - start, span);
            let y = rect.bottom() - 14.0 - (rect.height() - 24.0) * ratio(point.views, top);
            Pos2::new(x, y)
        })
        .collect();
    painter.add(Shape::line(line.clone(), Stroke::new(2.0, ACCENT)));
    for dot in &line {
        painter.circle_filled(*dot, 2.5, ACCENT);
    }
    marks(&painter, rect, top, span);
    velocity(ui, entry);
}

/// Le plus haut des vues, et le temps couvert.
fn marks(painter: &egui::Painter, rect: egui::Rect, top: f64, span: i64) {
    let small = FontId::proportional(11.0);
    let end = format!("{} vues", count(top));
    let (corner, under) = (rect.left_top(), rect.right_bottom());
    painter.text(corner, Align2::LEFT_TOP, end, small.clone(), style::MUTED);
    let base = rect.bottom() - 14.0;
    let floor = [
        egui::pos2(rect.left(), base),
        egui::pos2(rect.right(), base),
    ];
    painter.line_segment(floor, Stroke::new(1.0, style::EDGE));
    let width = if span >= DAY { span / DAY } else { span / HOUR };
    let unit = if span >= DAY { "j" } else { "h" };
    let width = format!("{width} {unit}");
    painter.text(under, Align2::RIGHT_BOTTOM, width, small, style::MUTED);
}

/// La part `part` de `whole`, deux durées en secondes.
#[allow(clippy::cast_precision_loss)] // une histoire tient en 90 jours
fn share(part: i64, whole: i64) -> f32 {
    part as f32 / whole as f32
}

#[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
fn ratio(part: f64, whole: f64) -> f32 {
    (part / whole) as f32
}

/// Les vues à +1 h, +24 h et +7 j, quand elles ont été vues.
fn velocity(ui: &mut Ui, entry: &Entry) {
    let speed = entry.velocity();
    let said: Vec<String> = [
        ("+1 h", speed.hour),
        ("+24 h", speed.day),
        ("+7 j", speed.week),
    ]
    .into_iter()
    .filter_map(|(name, views)| Some(format!("{name} : {}", count(views?))))
    .collect();
    if !said.is_empty() {
        ui.label(
            RichText::new(said.join(" · "))
                .size(style::DETAIL)
                .color(style::MUTED),
        );
    }
}

/// Une ligne par axe : l'étiquette retenue, sa source, et le choix à la
/// main.
fn labels(ui: &mut Ui, archive: &mut Archive, catalog: &Catalog, entry: &Entry) {
    style::heading(ui, "Étiquettes");
    let found = resolved(archive, catalog, entry);
    let niche = archive.labels.niches.get(&entry.post.account).cloned();
    let mut picked = None;
    Grid::new(("analyse-etiquettes", &entry.key))
        .num_columns(3)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for axis in Axis::ALL {
                let label = found
                    .iter()
                    .find(|(kept, _)| *kept == axis)
                    .map(|(_, label)| label);
                ui.label(RichText::new(axis.name()).color(style::MUTED));
                let choices = options(catalog, axis, niche.as_deref());
                let shown = label.map_or("—", |label| name_of(&choices, &label.id));
                let mut chosen = label.map(|label| label.id.clone());
                ComboBox::from_id_salt(("analyse-main", &entry.key, axis.field()))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in &choices {
                            ui.selectable_value(&mut chosen, Some(id.clone()), name.as_str());
                        }
                    });
                ui.label(
                    RichText::new(label.map_or("", |label| label.source.said()))
                        .size(style::DETAIL)
                        .color(style::MUTED),
                );
                ui.end_row();
                if chosen != label.map(|label| label.id.clone()) {
                    picked = Some((axis, chosen));
                }
            }
        });
    if let Some((axis, chosen)) = picked {
        archive.relabel(|labels| labels.hand_set(&entry.key, axis, chosen));
    }
}

/// Les identifiants et noms qu'un axe offre, la niche du compte d'abord.
fn options(catalog: &Catalog, axis: Axis, niche: Option<&str>) -> Vec<(String, String)> {
    let named = |entries: Vec<&Named>| {
        entries
            .into_iter()
            .map(|e| (e.id.clone(), e.fr.name.clone()))
            .collect()
    };
    match axis {
        Axis::Hook => named(catalog.hooks_of(niche)),
        Axis::Format => named(catalog.formats.iter().collect()),
        Axis::Tone => named(catalog.tones.iter().collect()),
        Axis::Cta => named(catalog.ctas.iter().collect()),
        Axis::Structure => named(catalog.structures.iter().collect()),
        Axis::Topic => {
            let niches = catalog
                .niches
                .iter()
                .filter(|n| niche.is_none_or(|id| n.id == id));
            niches
                .flat_map(|n| &n.topics)
                .map(|t| (t.id.clone(), t.fr.clone()))
                .collect()
        }
    }
}

fn name_of<'a>(choices: &'a [(String, String)], id: &'a str) -> &'a str {
    choices
        .iter()
        .find(|(key, _)| key == id)
        .map_or(id, |(_, name)| name.as_str())
}
