//! La rétention au-dessus des pistes (SV-464) : pour le projet d'un post
//! publié depuis Svarog dont Diffusion a la courbe seconde par seconde,
//! une bande au-dessus de la règle, au même temps que les pistes. Les
//! décrochages, les départs au-delà de la pente attendue, y sont marqués
//! à leur instant ; un clic pose la tête de lecture dessus.
//!
//! **Au-dessus des pistes plutôt que dans Diffusion** : c'est en montant
//! qu'on veut voir ce qui a fait partir, sous le plan et le titre qui
//! tombent à cet instant. Diffusion garde l'import de la courbe et
//! l'étude sur tous les posts. Sans courbe pour le projet, la bande ne
//! prend aucune place.

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use egui::{
    Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, WidgetInfo, WidgetType, pos2,
    vec2,
};
use svarog_timeline::Timecode;

use super::Window;
use super::timeline::{GUTTER, PAD, Sight, font};
use crate::domain::{ProjectPath, Scene};
use crate::insight::Curves;
use crate::insight::curves::{Overlay, clock, gesture};
use crate::insight::engine::drops::hazard::Spike;
use crate::look::ACCENT;
use crate::window::style;

/// La hauteur d'une bande.
pub(super) const BAND: f32 = 40.0;
/// Les bandes montrées, au plus : un post par réseau, d'ordinaire.
const SHOWN: usize = 2;
/// La largeur où un clic prend un décrochage.
const REACH: f32 = 10.0;

/// Le projet de la fenêtre et les courbes de ses posts.
#[derive(Debug, Default)]
pub(super) struct Retention {
    project: Option<PathBuf>,
    pub(super) shown: Vec<Overlay>,
}

impl Window {
    /// Le projet que la fenêtre montre, dont Diffusion peut avoir les
    /// courbes de rétention (SV-464).
    pub fn know_project(&mut self, project: &ProjectPath) {
        self.retention.project = Some(PathBuf::from(project.as_str()));
    }

    /// Les courbes de rétention que Diffusion tient à jour ; la fenêtre
    /// garde celles de son projet.
    pub fn know_curves(&mut self, curves: &Curves) {
        self.retention.shown = (self.retention.project.as_deref())
            .map(|project| curves.of(project))
            .unwrap_or_default();
    }
}

/// La vue de `sight` amenée à ce qu'elle doit montrer de `scene` (`free` :
/// rien n'est tenu), puis une bande par courbe de `overlays`, au temps de
/// cette vue, celui des pistes de la même image ; un clic sur un
/// décrochage y pose la tête de lecture, sur une trame de `scene`.
pub(super) fn band(
    ui: &mut Ui,
    overlays: &[Overlay],
    (scene, free): (&Scene, bool),
    sight: &mut Sight,
) {
    sight.reveal(scene, free);
    for overlay in overlays.iter().take(SHOWN) {
        let (whole, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAND), Sense::hover());
        let left = (whole.left() + GUTTER).round();
        let area = Rect::from_x_y_ranges(left..=whole.right().max(left), whole.y_range());
        name(ui, overlay, whole);
        ui.painter_at(area)
            .rect_filled(area, 0.0, Color32::from_gray(20));
        trace(ui, overlay, area, sight);
        if let Some(at) = spikes(ui, overlay, area, sight) {
            sight.playhead = on_frame(scene, at);
        }
    }
}

/// Le nom de la bande, dans la colonne des noms de piste.
fn name(ui: &Ui, overlay: &Overlay, whole: Rect) {
    let corner = pos2(whole.left() + PAD, whole.top() + PAD);
    let painter = ui.painter_at(whole);
    let title = format!("Rétention · {}", overlay.network);
    painter.text(corner, Align2::LEFT_TOP, title, font(), style::BRIGHT);
    let said = match overlay.spikes.len() {
        0 => "aucun décrochage".to_owned(),
        1 => "1 décrochage marqué".to_owned(),
        count => format!("{count} décrochages marqués"),
    };
    let under = corner + vec2(0.0, 16.0);
    painter.text(under, Align2::LEFT_TOP, said, font(), style::MUTED);
}

/// La courbe : la part restée à chaque seconde, étirée de sa plus basse à
/// sa plus haute après la première seconde, pour que les décrochages se
/// voient sur 40 points ; le départ du défilement sort par le haut.
fn trace(ui: &Ui, overlay: &Overlay, area: Rect, sight: &Sight) {
    let after = overlay.curve.get(1..).unwrap_or_default();
    let top = after.iter().copied().fold(f64::MIN, f64::max);
    let low = after.iter().copied().fold(f64::MAX, f64::min);
    let span = (top - low).max(f64::EPSILON);
    let line: Vec<Pos2> = (overlay.curve.iter().enumerate())
        .filter_map(|(second, share)| {
            let at = Timecode::new(i64::try_from(second).ok()?, 1).ok()?;
            Some(pos2(x(area, sight, at), y(area, (share - low) / span)))
        })
        .collect();
    ui.painter_at(area)
        .add(Shape::line(line, Stroke::new(1.5, ACCENT)));
}

/// Les décrochages, chacun un repère qu'on survole et qu'on clique ;
/// l'instant de celui qu'un clic a pris.
fn spikes(ui: &Ui, overlay: &Overlay, area: Rect, sight: &Sight) -> Option<Timecode> {
    let mut chosen = None;
    let painter = ui.painter_at(area);
    for spike in &overlay.spikes {
        let at = instant(spike.at)?;
        let left = x(area, sight, at);
        let rect = Rect::from_x_y_ranges(left - REACH / 2.0..=left + REACH / 2.0, area.y_range());
        painter.vline(left, area.y_range(), Stroke::new(1.0, style::METER_CLIP));
        painter.circle_filled(pos2(left, area.top() + 6.0), 3.5, style::METER_CLIP);
        let label = format!("Décrochage à {}", clock(spike.at));
        let id = ui.id().with(("decrochage", overlay.at, spike.at.to_bits()));
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        let response = response.on_hover_ui(|ui| {
            ui.label(RichText::new(said(spike)).color(style::BRIGHT));
        });
        if response.clicked() {
            chosen = Some(at);
        }
    }
    chosen
}

/// Ce que le survol dit d'un décrochage.
fn said(spike: &Spike) -> String {
    let points = (spike.lost * 100.0).round();
    let after: Vec<&str> = spike.after.iter().map(|kind| gesture(*kind)).collect();
    let near = if after.is_empty() {
        String::new()
    } else {
        format!(", juste après {}", after.join(" et "))
    };
    let excess = format!("{:.1}", spike.excess).replace('.', ",");
    format!(
        "{} : {points} points de spectateurs partis en une seconde, ×{excess} la pente \
         attendue{near}. Clique pour y aller.",
        clock(spike.at)
    )
}

/// L'abscisse de `at` dans `area`.
fn x(area: Rect, sight: &Sight, at: Timecode) -> f32 {
    area.left() + sight.view.x_of(at)
}

/// L'ordonnée d'une part `share` de la hauteur de la courbe.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une part entre 0 et 1, pour l'écran"
)]
fn y(area: Rect, share: f64) -> f32 {
    area.bottom() - 4.0 - (area.height() - 8.0) * share.clamp(0.0, 1.0) as f32
}

/// Une seconde de la courbe, au millième, en instant de timeline.
fn instant(seconds: f64) -> Option<Timecode> {
    let millis = (seconds * 1_000.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "un instant de vidéo, en millièmes, tient dans un i64"
    )]
    let millis = millis as i64;
    Timecode::new(millis, 1_000).ok()
}

/// La trame de `scene` qui contient `at`.
fn on_frame(scene: &Scene, at: Timecode) -> Timecode {
    let rate = scene.frame_rate();
    (at.frame_containing(rate))
        .and_then(|frame| Timecode::from_frames(frame, rate))
        .unwrap_or(at)
}
