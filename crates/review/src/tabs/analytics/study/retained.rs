//! La rétention seconde par seconde d'un post (SV-464), sous sa fiche :
//! l'import de sa courbe, la courbe, et ses décrochages, les départs
//! au-delà de la pente attendue, avec le geste du montage qui les précède.
//!
//! **La courbe se donne post par post.** Aucun réseau ne l'exporte en
//! fichier depuis son interface (`docs/analyse/exports-reseaux.md`) : un
//! fichier de courbe ne dit pas de quel post il s'agit, il se relie au
//! post dont la fiche est ouverte. Le fichier se lit ici, la courbe dans
//! `insight/export/curve.rs`, qui n'en reçoit que les octets.

use std::fs;
use std::path::Path;

use egui::{Button, Pos2, RichText, Sense, Shape, Stroke, Ui, vec2};

use super::super::Analytics;
use super::detail;
use crate::insight::Archive;
use crate::insight::curves::{clock, gesture};
use crate::insight::engine::drops::hazard::{Spike, spikes};
use crate::insight::engine::{Sample, Study};
use crate::insight::export::curve;
use crate::look::ACCENT;
use crate::picker::{Pick, Picker};
use crate::window::style;

/// Le titre de la carte, et son bouton.
pub(super) const TITLE: &str = "Rétention seconde par seconde";
pub(super) const IMPORT: &str = "Importer la courbe…";
/// Le plus gros fichier de courbe lu : quelques milliers de lignes.
const MAX_FILE: u64 = 4 << 20;
/// La hauteur de la courbe.
const HIGH: f32 = 90.0;

/// Le sélecteur, le post pour qui il est ouvert, et ce que le dernier
/// fichier a donné.
#[derive(Debug, Default)]
pub(super) struct Import {
    picker: Picker<()>,
    asked: Option<String>,
    said: Option<(String, Result<usize, String>)>,
}

#[cfg(all(test, unix))]
impl Analytics {
    /// Le sélecteur de « Importer la courbe… » remplacé par `program`.
    pub(in crate::tabs) fn pick_curves_with(&mut self, program: std::path::PathBuf) {
        self.shown.retained.picker = Picker::new(program);
    }
}

/// La fiche du post ouvert, puis sa courbe.
pub(super) fn opened(ui: &mut Ui, analytics: &mut Analytics, study: &Study) {
    let open = analytics.shown.look.open.clone();
    if let Some(sample) = open.and_then(|key| study.samples.iter().find(|s| s.key == key)) {
        ui.add_space(12.0);
        let post = (sample, &study.foresight);
        detail::show(ui, &mut analytics.archive, &analytics.lab.catalog, post);
        card(ui, analytics, sample);
    }
}

/// La carte du post `sample` : le fichier que le sélecteur rend se relie
/// à lui, puis la courbe et ses décrochages se montrent.
fn card(ui: &mut Ui, analytics: &mut Analytics, sample: &Sample) {
    let (archive, import) = (&mut analytics.archive, &mut analytics.shown.retained);
    take(archive, import, sample);
    ui.add_space(12.0);
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, TITLE);
        ui.horizontal(|ui| {
            let free = !import.picker.open();
            if ui.add_enabled(free, Button::new(IMPORT)).clicked() {
                import.asked = Some(sample.key.clone());
                import.picker.ask((), Pick::Export, ui.ctx());
            }
            let said = "Un CSV à deux colonnes, « seconde » et « restants (%) ». Aucun réseau \
                        ne l'exporte : recopie-la depuis l'écran du réseau, ou depuis son API.";
            ui.label(small(said));
        });
        if let Some((name, read)) = &import.said {
            said(ui, name, read);
        }
        let Some(curve) = archive.curves.get(&sample.key) else {
            return;
        };
        let video = archive.video_of(&sample.key);
        let moments = video
            .map(|video| video.moments.as_slice())
            .unwrap_or_default();
        let found = spikes(curve, moments);
        ui.add_space(6.0);
        drawn(ui, curve, &found);
        listed(ui, &found, video.is_some());
    });
}

/// Le fichier que le sélecteur vient de rendre, lu et relié au post pour
/// qui il a été ouvert.
fn take(archive: &mut Archive, import: &mut Import, sample: &Sample) {
    let Some(((), file)) = import.picker.take() else {
        return;
    };
    let Some(key) = import.asked.take() else {
        return;
    };
    let own = (key == sample.key).then_some(sample.seen.length).flatten();
    let length = archive.video_of(&key).map(|video| video.seconds).or(own);
    let read = read(&file, length).map(|points| {
        let seconds = points.len().saturating_sub(1);
        archive.curved(&key, points);
        seconds
    });
    let name = file.file_name().map_or_else(
        || file.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    import.said = Some((name, read));
}

/// La courbe que porte `file`, `length` la durée de la vidéo si elle est
/// connue.
fn read(file: &Path, length: Option<f64>) -> Result<Vec<f64>, String> {
    let size = fs::metadata(file).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE {
        return Err("le fichier dépasse 4 Mo : ce n'est pas une courbe de rétention.".into());
    }
    let bytes = fs::read(file).map_err(|error| error.to_string())?;
    curve(&bytes, length).map_err(|refusal| refusal.to_string())
}

/// Ce que le dernier fichier a donné.
fn said(ui: &mut Ui, name: &str, read: &Result<usize, String>) {
    let (text, ink) = match read {
        Ok(seconds) => (format!("{name} : {seconds} secondes lues."), style::BRIGHT),
        Err(why) => (format!("{name} : {why}"), style::TOLD),
    };
    ui.label(RichText::new(text).size(style::DETAIL).color(ink));
}

/// La courbe, et un repère rouge à chaque décrochage.
fn drawn(ui: &mut Ui, curve: &[f64], found: &[Spike]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HIGH), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, egui::Color32::from_gray(20));
    let last = to_f32(curve.len().saturating_sub(1)).max(1.0);
    let top = curve.iter().copied().fold(f64::EPSILON, f64::max);
    let at = |second: f32, share: f64| {
        let x = rect.left() + rect.width() * second / last;
        let y = rect.bottom() - 6.0 - (rect.height() - 12.0) * narrow(share / top);
        Pos2::new(x, y)
    };
    let line = (curve.iter().enumerate()).map(|(second, share)| at(to_f32(second), *share));
    painter.add(Shape::line(line.collect(), Stroke::new(2.0, ACCENT)));
    for spike in found {
        let x = at(narrow(spike.at), 0.0).x;
        painter.vline(x, rect.y_range(), Stroke::new(1.0, style::METER_CLIP));
    }
}

/// Les décrochages en mots, ou pourquoi il n'y en a pas.
fn listed(ui: &mut Ui, found: &[Spike], from_svarog: bool) {
    if found.is_empty() {
        ui.label(small(
            "Aucun décrochage au-delà de la pente que suit la courbe.",
        ));
    }
    for spike in found {
        let points = (spike.lost * 100.0).round();
        let after: Vec<&str> = spike.after.iter().map(|kind| gesture(*kind)).collect();
        let near = if after.is_empty() {
            String::new()
        } else {
            format!(" · juste après {}", after.join(" et "))
        };
        let line = format!(
            "{} · −{points} points en une seconde{near}",
            clock(spike.at)
        );
        ui.label(RichText::new(line).color(style::BRIGHT));
    }
    let hint = if from_svarog {
        "Ouvre son projet dans le montage : la courbe se superpose à la timeline, et un clic \
         sur un décrochage y pose la tête de lecture."
    } else {
        "Ce post ne vient pas de Svarog : ses départs ne se croisent avec aucun montage."
    };
    ui.label(small(hint));
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(style::DETAIL).color(style::MUTED)
}

#[expect(clippy::cast_precision_loss, reason = "une seconde de vidéo")]
const fn to_f32(value: usize) -> f32 {
    value as f32
}

#[expect(clippy::cast_possible_truncation, reason = "pour l'écran")]
const fn narrow(value: f64) -> f32 {
    value as f32
}
